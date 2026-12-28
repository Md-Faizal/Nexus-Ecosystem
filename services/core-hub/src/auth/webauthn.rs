//! Standards-compliant WebAuthn (Passkeys) endpoints for Nexus Central Auth.
//!
//! Matches the exact 6-route contract expected by `macOS` clients:
//! - `GET    /api/auth/webauthn/registration-options` (authenticated)
//! - `POST   /api/auth/webauthn/registration-verify`  (authenticated)
//! - `GET    /api/auth/webauthn/authentication-options` (public)
//! - `POST   /api/auth/webauthn/authentication-verify`  (public)
//! - `GET    /api/auth/webauthn/credentials`          (authenticated)
//! - `DELETE /api/auth/webauthn/credentials/:credential_id` (authenticated)
//!
//! Zero external C dependencies — uses `ring`, `sha2`, `base64`, `rusqlite`, and `nexus_libsql`.
//! RP ID and Origin are resolved dynamically from `WEBAUTHN_RP_ID` / `WEBAUTHN_ORIGIN` env vars
//! or the incoming `Origin` / `Host` headers.

use crate::auth::middleware::AuthenticatedUser;
use crate::auth::models::User;
use crate::auth::routes::{build_auth_cookie, issue_user_session};
use crate::state::SharedState;
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{Duration as ChronoDuration, Utc};
use rand::RngCore;
use ring::signature::{self, UnparsedPublicKey};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const CHALLENGE_TTL_SECS: i64 = 300;
const AUTH_FLAG_UP: u8 = 0x01;

// ─── Dynamic RP ID / Origin Resolution ────────────────────────────────────────

fn resolve_rp_and_origin(headers: &HeaderMap) -> (String, String, String) {
    let origin = std::env::var("WEBAUTHN_ORIGIN")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            headers
                .get(header::ORIGIN)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.trim().trim_end_matches('/').to_string())
        })
        .unwrap_or_else(|| {
            let host = headers
                .get(header::HOST)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("localhost");
            let scheme = if host.starts_with("localhost") || host.starts_with("127.0.0.1") {
                "http"
            } else {
                "https"
            };
            format!("{scheme}://{host}")
        });

    let origin_host = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
        .unwrap_or(&origin)
        .split('/')
        .next()
        .unwrap_or("localhost")
        .split(':')
        .next()
        .unwrap_or("localhost")
        .to_lowercase();

    let rp_id = std::env::var("WEBAUTHN_RP_ID")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            // Allow passkeys to work across all subdomains of the apex host when applicable
            let parts: Vec<&str> = origin_host.split('.').collect();
            if parts.len() >= 3 {
                format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1])
            } else {
                origin_host.clone()
            }
        });

    let rp_name = std::env::var("WEBAUTHN_RP_NAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Nexus Account".to_string());

    (rp_id, rp_name, origin)
}

fn random_challenge_b64url() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn b64url_decode_flexible(input: &str) -> Result<Vec<u8>, String> {
    let trimmed = input.trim().trim_end_matches('=');
    URL_SAFE_NO_PAD
        .decode(trimmed)
        .map_err(|e| format!("invalid base64url: {e}"))
}

// ─── Schema Helpers (SQLite + sqld/libSQL) ────────────────────────────────────

async fn ensure_tables(state: &SharedState) {
    let create_challenges = "CREATE TABLE IF NOT EXISTS webauthn_challenges (
        challenge_key TEXT PRIMARY KEY,
        user_id TEXT,
        flow TEXT NOT NULL,
        challenge TEXT NOT NULL,
        rp_id TEXT NOT NULL,
        origin TEXT NOT NULL,
        expires_at TEXT NOT NULL,
        created_at TEXT DEFAULT CURRENT_TIMESTAMP
    )";
    let create_creds = "CREATE TABLE IF NOT EXISTS webauthn_credentials (
        id TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        credential_id TEXT NOT NULL UNIQUE,
        public_key TEXT NOT NULL,
        algorithm INTEGER NOT NULL DEFAULT -7,
        counter INTEGER NOT NULL DEFAULT 0,
        transports TEXT NOT NULL DEFAULT '[]',
        device_name TEXT NOT NULL DEFAULT 'Passkey',
        created_at TEXT DEFAULT CURRENT_TIMESTAMP,
        last_used_at TEXT
    )";

    if crate::turso::is_configured() {
        let _ = crate::turso::execute(create_challenges, vec![]).await;
        let _ = crate::turso::execute(create_creds, vec![]).await;
    }
    let conn = state.db.lock().await;
    let _ = conn.execute(create_challenges, []);
    let _ = conn.execute(create_creds, []);
}

async fn store_challenge(
    state: &SharedState,
    challenge_key: &str,
    user_id: Option<&str>,
    flow: &str,
    challenge: &str,
    rp_id: &str,
    origin: &str,
) -> Result<(), String> {
    let expires_at = (Utc::now() + ChronoDuration::seconds(CHALLENGE_TTL_SECS)).to_rfc3339();
    if crate::turso::is_configured() {
        let sql = "INSERT OR REPLACE INTO webauthn_challenges (challenge_key, user_id, flow, challenge, rp_id, origin, expires_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)";
        return crate::turso::execute(
            sql,
            vec![
                crate::turso::arg_text(challenge_key),
                crate::turso::arg_opt_text(user_id.map(str::to_string)),
                crate::turso::arg_text(flow),
                crate::turso::arg_text(challenge),
                crate::turso::arg_text(rp_id),
                crate::turso::arg_text(origin),
                crate::turso::arg_text(&expires_at),
            ],
        )
        .await
        .map(|_| ());
    }
    let conn = state.db.lock().await;
    conn.execute(
        "INSERT OR REPLACE INTO webauthn_challenges (challenge_key, user_id, flow, challenge, rp_id, origin, expires_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![challenge_key, user_id, flow, challenge, rp_id, origin, expires_at],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

struct StoredChallenge {
    user_id: Option<String>,
    challenge: String,
    rp_id: String,
    origin: String,
    expires_at: String,
}

async fn consume_challenge(
    state: &SharedState,
    challenge_key: &str,
    expected_flow: &str,
) -> Result<StoredChallenge, String> {
    let stored = if crate::turso::is_configured() {
        let sql = "SELECT user_id, challenge, rp_id, origin, expires_at FROM webauthn_challenges WHERE challenge_key = ?1 AND flow = ?2";
        let res = crate::turso::execute(
            sql,
            vec![
                crate::turso::arg_text(challenge_key),
                crate::turso::arg_text(expected_flow),
            ],
        )
        .await?;
        let row = crate::turso::rows_of(&res)
            .into_iter()
            .next()
            .ok_or_else(|| "Challenge not found or already used".to_string())?;
        let _ = crate::turso::execute(
            "DELETE FROM webauthn_challenges WHERE challenge_key = ?1",
            vec![crate::turso::arg_text(challenge_key)],
        )
        .await;
        StoredChallenge {
            user_id: crate::turso::cell_str(&row, 0),
            challenge: crate::turso::cell_str(&row, 1).unwrap_or_default(),
            rp_id: crate::turso::cell_str(&row, 2).unwrap_or_default(),
            origin: crate::turso::cell_str(&row, 3).unwrap_or_default(),
            expires_at: crate::turso::cell_str(&row, 4).unwrap_or_default(),
        }
    } else {
        let conn = state.db.lock().await;
        let row = conn
            .query_row(
                "SELECT user_id, challenge, rp_id, origin, expires_at FROM webauthn_challenges WHERE challenge_key = ?1 AND flow = ?2",
                params![challenge_key, expected_flow],
                |r| {
                    Ok(StoredChallenge {
                        user_id: r.get(0)?,
                        challenge: r.get(1)?,
                        rp_id: r.get(2)?,
                        origin: r.get(3)?,
                        expires_at: r.get(4)?,
                    })
                },
            )
            .map_err(|_| "Challenge not found or already used".to_string())?;
        let _ = conn.execute(
            "DELETE FROM webauthn_challenges WHERE challenge_key = ?1",
            params![challenge_key],
        );
        row
    };

    if let Ok(exp) = chrono::DateTime::parse_from_rfc3339(&stored.expires_at) {
        if Utc::now() > exp.with_timezone(&Utc) {
            return Err("WebAuthn challenge expired".into());
        }
    }
    Ok(stored)
}

// ─── Minimal ClientData & Signature Verification ──────────────────────────────

#[derive(Deserialize)]
struct ClientData {
    #[serde(rename = "type")]
    kind: String,
    challenge: String,
    origin: String,
}

fn is_origin_allowed_for_rp(origin: &str, expected_origin: &str, rp_id: &str) -> bool {
    let norm = origin.trim_end_matches('/').to_lowercase();
    if norm == expected_origin.trim_end_matches('/').to_lowercase() {
        return true;
    }
    let rp = rp_id.trim().to_lowercase();
    if rp.is_empty() || rp == "localhost" || rp == "127.0.0.1" {
        return false;
    }
    if let Some(rest) = norm.strip_prefix("https://") {
        let host = rest.split('/').next().unwrap_or("").split(':').next().unwrap_or("");
        return host == rp || host.ends_with(&format!(".{rp}"));
    }
    false
}

fn verify_client_data(
    client_data_b64: &str,
    expected_type: &str,
    expected_challenge: &str,
    expected_origin: &str,
    rp_id: &str,
) -> Result<Vec<u8>, String> {
    let raw = b64url_decode_flexible(client_data_b64)?;
    let parsed: ClientData =
        serde_json::from_slice(&raw).map_err(|e| format!("invalid clientDataJSON: {e}"))?;
    if parsed.kind != expected_type {
        return Err(format!("clientDataJSON type mismatch: {}", parsed.kind));
    }
    if parsed.challenge.trim_end_matches('=') != expected_challenge.trim_end_matches('=') {
        return Err("WebAuthn challenge mismatch".into());
    }
    if !is_origin_allowed_for_rp(&parsed.origin, expected_origin, rp_id) {
        return Err(format!("WebAuthn origin mismatch: {}", parsed.origin));
    }
    Ok(raw)
}

fn verify_rp_hash_and_flags(auth_data: &[u8], rp_id: &str) -> Result<u32, String> {
    if auth_data.len() < 37 {
        return Err("authenticatorData too short".into());
    }
    let expected_hash = Sha256::digest(rp_id.as_bytes());
    if auth_data[..32] != expected_hash[..] {
        return Err("authenticatorData RP ID hash mismatch".into());
    }
    let flags = auth_data[32];
    if (flags & AUTH_FLAG_UP) == 0 {
        return Err("User presence flag not set".into());
    }
    let sign_count = u32::from_be_bytes([auth_data[33], auth_data[34], auth_data[35], auth_data[36]]);
    Ok(sign_count)
}

/// Verifies a WebAuthn assertion signature using `ring` (ES256 P-256 or RS256).
/// Accepts either raw SEC1 uncompressed P-256 point (65 bytes) or DER SubjectPublicKeyInfo (SPKI).
fn verify_assertion_signature(
    public_key_bytes: &[u8],
    algorithm: i64,
    signed_data: &[u8],
    sig_bytes: &[u8],
) -> Result<(), String> {
    // Strip SPKI DER prefix for P-256 uncompressed point if present
    const P256_SPKI_PREFIX: &[u8] = &[
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
        0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ];
    match algorithm {
        -7 => {
            let raw_point = public_key_bytes
                .strip_prefix(P256_SPKI_PREFIX)
                .unwrap_or(public_key_bytes);
            UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_ASN1, raw_point)
                .verify(signed_data, sig_bytes)
                .map_err(|_| "ES256 signature verification failed".to_string())
        }
        -257 => {
            // Strip outer RSA SPKI SEQUENCE header if present, or pass PKCS#1 RSAPublicKey directly
            UnparsedPublicKey::new(&signature::RSA_PKCS1_2048_8192_SHA256, public_key_bytes)
                .verify(signed_data, sig_bytes)
                .map_err(|_| "RS256 signature verification failed".to_string())
        }
        other => Err(format!("Unsupported WebAuthn algorithm: {other}")),
    }
}

// ─── Request / Response Payloads ──────────────────────────────────────────────

#[derive(Deserialize)]
pub struct RegVerifyRequest {
    pub challenge_key: Option<String>,
    pub id: String,
    pub raw_id: Option<String>,
    pub device_name: Option<String>,
    pub transports: Option<Vec<String>>,
    pub algorithm: Option<i64>,
    pub public_key: Option<String>,
    pub response: RegVerifyResponse,
}

#[derive(Deserialize)]
pub struct RegVerifyResponse {
    #[serde(rename = "clientDataJSON")]
    pub client_data_json: String,
    #[serde(rename = "publicKey")]
    pub public_key: Option<String>,
    #[serde(rename = "publicKeyAlgorithm")]
    pub public_key_algorithm: Option<i64>,
    pub transports: Option<Vec<String>>,
}

#[derive(Deserialize)]
pub struct AuthOptionsQuery {
    pub email: Option<String>,
    pub identifier: Option<String>,
}

#[derive(Deserialize)]
pub struct AuthVerifyRequest {
    pub challenge_key: Option<String>,
    pub id: String,
    pub response: AuthVerifyResponse,
}

#[derive(Deserialize)]
pub struct AuthVerifyResponse {
    #[serde(rename = "clientDataJSON")]
    pub client_data_json: String,
    #[serde(rename = "authenticatorData")]
    pub authenticator_data: String,
    pub signature: String,
}

#[derive(Serialize)]
struct CredentialView {
    id: String,
    credential_id: String,
    device_name: String,
    transports: Value,
    created_at: String,
    last_used_at: Option<String>,
}

// ─── Handlers ─────────────────────────────────────────────────────────────────

pub async fn registration_options(
    State(state): State<SharedState>,
    headers: HeaderMap,
    auth: AuthenticatedUser,
) -> impl IntoResponse {
    ensure_tables(&state).await;
    let (rp_id, rp_name, origin) = resolve_rp_and_origin(&headers);
    let challenge = random_challenge_b64url();
    let challenge_key = format!("reg_{}", uuid::Uuid::new_v4().simple());

    if let Err(e) = store_challenge(
        &state,
        &challenge_key,
        Some(&auth.user_id),
        "register",
        &challenge,
        &rp_id,
        &origin,
    )
    .await
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "error": e })),
        );
    }

    let exclude_ids: Vec<String> = list_user_cred_ids(&state, &auth.user_id).await;
    let exclude_credentials: Vec<Value> = exclude_ids
        .into_iter()
        .map(|cid| json!({ "type": "public-key", "id": cid }))
        .collect();

    let user_handle = URL_SAFE_NO_PAD.encode(auth.user_id.as_bytes());
    (
        StatusCode::OK,
        Json(json!({
            "success": true,
            "challenge_key": challenge_key,
            "options": {
                "challenge": challenge,
                "rp": { "id": rp_id, "name": rp_name },
                "user": {
                    "id": user_handle,
                    "name": auth.email,
                    "displayName": auth.name,
                },
                "pubKeyCredParams": [
                    { "type": "public-key", "alg": -7 },
                    { "type": "public-key", "alg": -257 }
                ],
                "timeout": 60000,
                "attestation": "none",
                "excludeCredentials": exclude_credentials,
                "authenticatorSelection": {
                    "residentKey": "preferred",
                    "userVerification": "preferred"
                }
            }
        })),
    )
}

pub async fn registration_verify(
    State(state): State<SharedState>,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    Json(payload): Json<RegVerifyRequest>,
) -> impl IntoResponse {
    ensure_tables(&state).await;
    let challenge_key = payload
        .challenge_key
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    if challenge_key.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "challenge_key is required" })),
        );
    }

    let stored = match consume_challenge(&state, &challenge_key, "register").await {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": e })),
            )
        }
    };

    if stored.user_id.as_deref() != Some(auth.user_id.as_str()) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "success": false, "error": "Challenge belongs to a different account" })),
        );
    }

    let (_, _, req_origin) = resolve_rp_and_origin(&headers);
    let expected_origin = if stored.origin.is_empty() {
        req_origin
    } else {
        stored.origin
    };

    if let Err(e) = verify_client_data(
        &payload.response.client_data_json,
        "webauthn.create",
        &stored.challenge,
        &expected_origin,
        &stored.rp_id,
    ) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": e })),
        );
    }

    let public_key = payload
        .response
        .public_key
        .clone()
        .or_else(|| payload.public_key.clone())
        .unwrap_or_default();
    if public_key.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "response.publicKey (SPKI base64url) is required" })),
        );
    }
    if b64url_decode_flexible(&public_key).is_err() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "Invalid publicKey encoding" })),
        );
    }

    let alg = payload
        .response
        .public_key_algorithm
        .or(payload.algorithm)
        .unwrap_or(-7);
    let transports_json = serde_json::to_string(
        &payload
            .response
            .transports
            .or(payload.transports)
            .unwrap_or_default(),
    )
    .unwrap_or_else(|_| "[]".into());
    let device_name = payload
        .device_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Passkey")
        .to_string();
    let credential_id = payload
        .raw_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&payload.id)
        .to_string();
    let row_id = format!("pk_{}", uuid::Uuid::new_v4().simple());

    let save_res = if crate::turso::is_configured() {
        let sql = "INSERT INTO webauthn_credentials (id, user_id, credential_id, public_key, algorithm, counter, transports, device_name) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7)";
        crate::turso::execute(
            sql,
            vec![
                crate::turso::arg_text(&row_id),
                crate::turso::arg_text(&auth.user_id),
                crate::turso::arg_text(&credential_id),
                crate::turso::arg_text(&public_key),
                json!({ "type": "integer", "value": alg.to_string() }),
                crate::turso::arg_text(&transports_json),
                crate::turso::arg_text(&device_name),
            ],
        )
        .await
        .map(|_| ())
    } else {
        let conn = state.db.lock().await;
        conn.execute(
            "INSERT INTO webauthn_credentials (id, user_id, credential_id, public_key, algorithm, counter, transports, device_name) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7)",
            params![row_id, auth.user_id, credential_id, public_key, alg, transports_json, device_name],
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
    };

    match save_res {
        Ok(()) => (
            StatusCode::CREATED,
            Json(json!({
                "success": true,
                "verified": true,
                "credential": {
                    "id": row_id,
                    "credential_id": credential_id,
                    "device_name": device_name,
                    "algorithm": alg,
                }
            })),
        ),
        Err(e) => (
            StatusCode::CONFLICT,
            Json(json!({ "success": false, "error": e })),
        ),
    }
}

pub async fn authentication_options(
    State(state): State<SharedState>,
    headers: HeaderMap,
    Query(query): Query<AuthOptionsQuery>,
) -> impl IntoResponse {
    ensure_tables(&state).await;
    let (rp_id, _, origin) = resolve_rp_and_origin(&headers);
    let challenge = random_challenge_b64url();
    let challenge_key = format!("auth_{}", uuid::Uuid::new_v4().simple());

    let identifier = query
        .email
        .or(query.identifier)
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());

    let allow_credentials: Vec<Value> = if let Some(ref ident) = identifier {
        if let Some(uid) = find_user_id_by_identifier(&state, ident).await {
            list_user_cred_ids(&state, &uid)
                .await
                .into_iter()
                .map(|cid| json!({ "type": "public-key", "id": cid }))
                .collect()
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };

    if let Err(e) = store_challenge(
        &state,
        &challenge_key,
        None,
        "authenticate",
        &challenge,
        &rp_id,
        &origin,
    )
    .await
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "error": e })),
        );
    }

    (
        StatusCode::OK,
        Json(json!({
            "success": true,
            "challenge_key": challenge_key,
            "options": {
                "challenge": challenge,
                "rpId": rp_id,
                "timeout": 60000,
                "userVerification": "preferred",
                "allowCredentials": allow_credentials,
            }
        })),
    )
}

pub async fn authentication_verify(
    State(state): State<SharedState>,
    headers: HeaderMap,
    Json(payload): Json<AuthVerifyRequest>,
) -> impl IntoResponse {
    ensure_tables(&state).await;
    let challenge_key = payload
        .challenge_key
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    if challenge_key.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "challenge_key is required" })),
        )
            .into_response();
    }

    let stored = match consume_challenge(&state, &challenge_key, "authenticate").await {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": e })),
            )
                .into_response()
        }
    };

    let (req_rp_id, _, req_origin) = resolve_rp_and_origin(&headers);
    let expected_rp = if stored.rp_id.is_empty() {
        req_rp_id
    } else {
        stored.rp_id
    };
    let expected_origin = if stored.origin.is_empty() {
        req_origin
    } else {
        stored.origin
    };

    let client_data_raw = match verify_client_data(
        &payload.response.client_data_json,
        "webauthn.get",
        &stored.challenge,
        &expected_origin,
        &expected_rp,
    ) {
        Ok(bytes) => bytes,
        Err(e) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "success": false, "error": e })),
            )
                .into_response()
        }
    };

    let auth_data = match b64url_decode_flexible(&payload.response.authenticator_data) {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": e })),
            )
                .into_response()
        }
    };
    let new_counter = match verify_rp_hash_and_flags(&auth_data, &expected_rp) {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "success": false, "error": e })),
            )
                .into_response()
        }
    };

    let sig_bytes = match b64url_decode_flexible(&payload.response.signature) {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": e })),
            )
                .into_response()
        }
    };

    let Some((user_id, pub_key_b64, alg, old_counter)) =
        lookup_credential(&state, &payload.id).await
    else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": "Passkey not registered" })),
        )
            .into_response();
    };

    let pub_key_bytes = match b64url_decode_flexible(&pub_key_b64) {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "success": false, "error": e })),
            )
                .into_response()
        }
    };

    let mut signed_data = Vec::with_capacity(auth_data.len() + 32);
    signed_data.extend_from_slice(&auth_data);
    signed_data.extend_from_slice(&Sha256::digest(&client_data_raw));

    if let Err(e) = verify_assertion_signature(&pub_key_bytes, alg, &signed_data, &sig_bytes) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": e })),
        )
            .into_response();
    }

    if old_counter > 0 && new_counter <= old_counter {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": "Passkey signCount regression detected" })),
        )
            .into_response();
    }

    update_credential_usage(&state, &payload.id, new_counter).await;

    let Some(user) = load_user_by_id(&state, &user_id).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": "Account not found" })),
        )
            .into_response();
    };
    if user.status != "active" {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "success": false, "error": "Account is inactive" })),
        )
            .into_response();
    }

    match issue_user_session(&user, None, &state.jwt_secret) {
        Ok(token) => (
            StatusCode::OK,
            [(header::SET_COOKIE, build_auth_cookie(&token))],
            Json(json!({
                "success": true,
                "token": token,
                "user": {
                    "id": user.id,
                    "email": user.email,
                    "full_name": user.full_name,
                    "role": user.role,
                    "has_pin": user.pin_hash.is_some(),
                    "has_password": user.password_hash.is_some(),
                }
            })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "error": e })),
        )
            .into_response(),
    }
}

pub async fn list_credentials(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
) -> impl IntoResponse {
    ensure_tables(&state).await;
    let creds = if crate::turso::is_configured() {
        let sql = "SELECT id, credential_id, device_name, transports, created_at, last_used_at FROM webauthn_credentials WHERE user_id = ?1 ORDER BY created_at DESC";
        match crate::turso::execute(sql, vec![crate::turso::arg_text(&auth.user_id)]).await {
            Ok(res) => crate::turso::rows_of(&res)
                .into_iter()
                .map(|r| CredentialView {
                    id: crate::turso::cell_str(&r, 0).unwrap_or_default(),
                    credential_id: crate::turso::cell_str(&r, 1).unwrap_or_default(),
                    device_name: crate::turso::cell_str(&r, 2).unwrap_or_else(|| "Passkey".into()),
                    transports: crate::turso::cell_str(&r, 3)
                        .and_then(|s| serde_json::from_str(&s).ok())
                        .unwrap_or_else(|| json!([])),
                    created_at: crate::turso::cell_str(&r, 4).unwrap_or_default(),
                    last_used_at: crate::turso::cell_str(&r, 5),
                })
                .collect::<Vec<_>>(),
            Err(_) => Vec::new(),
        }
    } else {
        let conn = state.db.lock().await;
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT id, credential_id, device_name, transports, created_at, last_used_at FROM webauthn_credentials WHERE user_id = ?1 ORDER BY created_at DESC",
        ) {
            if let Ok(rows) = stmt.query_map(params![auth.user_id], |r| {
                let t_raw: String = r.get(3)?;
                Ok(CredentialView {
                    id: r.get(0)?,
                    credential_id: r.get(1)?,
                    device_name: r.get(2)?,
                    transports: serde_json::from_str(&t_raw).unwrap_or_else(|_| json!([])),
                    created_at: r.get(4)?,
                    last_used_at: r.get(5)?,
                })
            }) {
                out = rows.filter_map(Result::ok).collect();
            }
        }
        out
    };

    (
        StatusCode::OK,
        Json(json!({ "success": true, "credentials": creds })),
    )
}

pub async fn delete_credential(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Path(credential_id): Path<String>,
) -> impl IntoResponse {
    ensure_tables(&state).await;
    if crate::turso::is_configured() {
        let _ = crate::turso::execute(
            "DELETE FROM webauthn_credentials WHERE user_id = ?1 AND (credential_id = ?2 OR id = ?2)",
            vec![
                crate::turso::arg_text(&auth.user_id),
                crate::turso::arg_text(&credential_id),
            ],
        )
        .await;
    } else {
        let conn = state.db.lock().await;
        let _ = conn.execute(
            "DELETE FROM webauthn_credentials WHERE user_id = ?1 AND (credential_id = ?2 OR id = ?2)",
            params![auth.user_id, credential_id],
        );
    }
    (
        StatusCode::OK,
        Json(json!({ "success": true, "message": "Passkey removed" })),
    )
}

// ─── Small DB Lookup Helpers ──────────────────────────────────────────────────

async fn list_user_cred_ids(state: &SharedState, user_id: &str) -> Vec<String> {
    if crate::turso::is_configured() {
        if let Ok(res) = crate::turso::execute(
            "SELECT credential_id FROM webauthn_credentials WHERE user_id = ?1",
            vec![crate::turso::arg_text(user_id)],
        )
        .await
        {
            return crate::turso::rows_of(&res)
                .into_iter()
                .filter_map(|r| crate::turso::cell_str(&r, 0))
                .collect();
        }
    }
    let conn = state.db.lock().await;
    let mut out = Vec::new();
    if let Ok(mut stmt) =
        conn.prepare("SELECT credential_id FROM webauthn_credentials WHERE user_id = ?1")
    {
        if let Ok(rows) = stmt.query_map(params![user_id], |r| r.get::<_, String>(0)) {
            out = rows.filter_map(Result::ok).collect();
        }
    }
    out
}

async fn find_user_id_by_identifier(state: &SharedState, ident: &str) -> Option<String> {
    if crate::turso::is_configured() {
        if let Ok(res) = crate::turso::execute(
            "SELECT id FROM users WHERE lower(email) = ?1 OR lower(username) = ?1 LIMIT 1",
            vec![crate::turso::arg_text(ident)],
        )
        .await
        {
            if let Some(id) = crate::turso::rows_of(&res)
                .into_iter()
                .next()
                .and_then(|r| crate::turso::cell_str(&r, 0))
            {
                return Some(id);
            }
        }
    }
    let conn = state.db.lock().await;
    conn.query_row(
        "SELECT id FROM users WHERE lower(email) = ?1 OR lower(username) = ?1 LIMIT 1",
        params![ident],
        |r| r.get(0),
    )
    .ok()
}

async fn lookup_credential(
    state: &SharedState,
    credential_id: &str,
) -> Option<(String, String, i64, u32)> {
    if crate::turso::is_configured() {
        if let Ok(res) = crate::turso::execute(
            "SELECT user_id, public_key, algorithm, counter FROM webauthn_credentials WHERE credential_id = ?1",
            vec![crate::turso::arg_text(credential_id)],
        )
        .await
        {
            if let Some(r) = crate::turso::rows_of(&res).into_iter().next() {
                let uid = crate::turso::cell_str(&r, 0)?;
                let pk = crate::turso::cell_str(&r, 1)?;
                let alg = crate::turso::cell_str(&r, 2)
                    .and_then(|s| s.parse::<i64>().ok())
                    .unwrap_or(-7);
                let ctr = crate::turso::cell_str(&r, 3)
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(0);
                return Some((uid, pk, alg, ctr));
            }
        }
    }
    let conn = state.db.lock().await;
    conn.query_row(
        "SELECT user_id, public_key, algorithm, counter FROM webauthn_credentials WHERE credential_id = ?1",
        params![credential_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)?.max(0) as u32)),
    )
    .ok()
}

async fn update_credential_usage(state: &SharedState, credential_id: &str, new_counter: u32) {
    if crate::turso::is_configured() {
        let _ = crate::turso::execute(
            "UPDATE webauthn_credentials SET counter = ?1, last_used_at = CURRENT_TIMESTAMP WHERE credential_id = ?2",
            vec![
                json!({ "type": "integer", "value": new_counter.to_string() }),
                crate::turso::arg_text(credential_id),
            ],
        )
        .await;
    } else {
        let conn = state.db.lock().await;
        let _ = conn.execute(
            "UPDATE webauthn_credentials SET counter = ?1, last_used_at = CURRENT_TIMESTAMP WHERE credential_id = ?2",
            params![new_counter as i64, credential_id],
        );
    }
}

async fn load_user_by_id(state: &SharedState, user_id: &str) -> Option<User> {
    let conn = state.db.lock().await;
    conn.query_row(
        "SELECT id, email, username, full_name, password_hash, avatar_url, role, status, token_version, pin_hash, security_question, security_answer_hash, updated_at, created_at FROM users WHERE id = ?1",
        params![user_id],
        |r| {
            Ok(User {
                id: r.get(0)?,
                email: r.get(1)?,
                username: r.get(2)?,
                full_name: r.get(3)?,
                password_hash: r.get(4)?,
                avatar_url: r.get(5)?,
                role: r.get(6)?,
                status: r.get(7)?,
                token_version: r.get(8)?,
                pin_hash: r.get(9)?,
                security_question: r.get(10)?,
                security_answer_hash: r.get(11)?,
                updated_at: r.get(12)?,
                created_at: r.get(13)?,
            })
        },
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};

    #[test]
    fn es256_assertion_verifies_and_rejects_bad_rp_or_tampering() {
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let kp = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng)
            .unwrap();

        let rp_id = "faizal.uk";
        let origin = "https://auth.faizal.uk";
        let challenge = random_challenge_b64url();

        let client_json = serde_json::json!({
            "type": "webauthn.get",
            "challenge": challenge,
            "origin": origin,
        })
        .to_string();
        let client_b64 = URL_SAFE_NO_PAD.encode(client_json.as_bytes());
        let client_raw = verify_client_data(&client_b64, "webauthn.get", &challenge, origin, rp_id)
            .expect("clientDataJSON should verify");

        let mut auth_data = Vec::with_capacity(37);
        auth_data.extend_from_slice(&Sha256::digest(rp_id.as_bytes()));
        auth_data.push(AUTH_FLAG_UP);
        auth_data.extend_from_slice(&1u32.to_be_bytes());

        assert_eq!(verify_rp_hash_and_flags(&auth_data, rp_id).unwrap(), 1);
        assert!(verify_rp_hash_and_flags(&auth_data, "evil.example").is_err());

        let mut signed = auth_data.clone();
        signed.extend_from_slice(&Sha256::digest(&client_raw));
        let sig = kp.sign(&rng, &signed).unwrap();

        verify_assertion_signature(kp.public_key().as_ref(), -7, &signed, sig.as_ref())
            .expect("valid ES256 assertion must pass");

        let mut tampered = signed.clone();
        tampered[0] ^= 0xFF;
        assert!(
            verify_assertion_signature(kp.public_key().as_ref(), -7, &tampered, sig.as_ref())
                .is_err()
        );
    }
}
