use crate::auth::crypto::{sha256_hash, sign_jwt, TokenClaims};
use crate::auth::middleware::AuthenticatedUser;
use crate::auth::pages::{nexus_auth_brand, nexus_auth_transition, SHARED_STYLES};
use crate::state::SharedState;
use axum::{
    async_trait,
    extract::{FromRequestParts, Query, State},
    http::{request::Parts, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect},
    Form, Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::Utc;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use rand::rngs::OsRng;
use rsa::{
    pkcs8::{DecodePrivateKey, EncodePrivateKey, LineEnding},
    traits::PublicKeyParts,
    RsaPrivateKey,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;
use tracing::{error, info, warn};

const OIDC_KEY_ID: &str = "nexus-core-rs256-1";
static OIDC_RSA_KEY: OnceLock<RsaPrivateKey> = OnceLock::new();

fn url_encode(s: &str) -> String {
    let mut encoded = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(b as char);
            }
            _ => {
                encoded.push_str(&format!("%{:02X}", b));
            }
        }
    }
    encoded
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn get_or_init_rsa_key(conn: &Connection) -> Result<&'static RsaPrivateKey, String> {
    if let Some(k) = OIDC_RSA_KEY.get() {
        return Ok(k);
    }

    let pem = if let Ok(env_pem) = std::env::var("OIDC_RSA_PRIVATE_PEM") {
        let trimmed = env_pem.trim().to_string();
        if !trimmed.is_empty() {
            trimmed
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    let pem = if !pem.is_empty() {
        pem
    } else {
        let db_pem: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'oidc_rsa_private_pem' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .ok()
            .filter(|s: &String| !s.trim().is_empty());

        if let Some(existing) = db_pem {
            existing
        } else {
            info!("Generating new 2048-bit RSA keypair for OIDC RS256 signing...");
            let private_key = RsaPrivateKey::new(&mut OsRng, 2048)
                .map_err(|e| format!("RSA key generation failed: {}", e))?;
            let generated_pem = private_key
                .to_pkcs8_pem(LineEnding::LF)
                .map_err(|e| format!("RSA PEM export failed: {}", e))?
                .to_string();
            let _ = conn.execute(
                "INSERT INTO settings (key, value) VALUES ('oidc_rsa_private_pem', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![generated_pem],
            );
            generated_pem
        }
    };

    let parsed = RsaPrivateKey::from_pkcs8_pem(&pem)
        .map_err(|e| format!("Invalid OIDC RSA private PEM: {}", e))?;
    let _ = OIDC_RSA_KEY.set(parsed);
    OIDC_RSA_KEY
        .get()
        .ok_or_else(|| "Failed to cache OIDC RSA key".to_string())
}

#[derive(Debug, Serialize)]
struct OidcIdTokenClaims {
    sub: String,
    iss: String,
    aud: String,
    exp: usize,
    iat: usize,
    email: String,
    email_verified: bool,
    name: String,
    preferred_username: String,
}

fn sign_oidc_id_token(conn: &Connection, claims: &OidcIdTokenClaims) -> Result<String, String> {
    let key = get_or_init_rsa_key(conn)?;
    let pem = key
        .to_pkcs8_pem(LineEnding::LF)
        .map_err(|e| format!("PEM encode error: {}", e))?;
    let encoding_key = EncodingKey::from_rsa_pem(pem.as_bytes())
        .map_err(|e| format!("EncodingKey error: {}", e))?;
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some(OIDC_KEY_ID.to_string());
    encode(&header, claims, &encoding_key).map_err(|e| format!("RS256 sign error: {}", e))
}

pub struct OptionalAuth(pub Option<AuthenticatedUser>);

#[async_trait]
impl FromRequestParts<SharedState> for OptionalAuth {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &SharedState,
    ) -> Result<Self, Self::Rejection> {
        Ok(OptionalAuth(
            AuthenticatedUser::from_request_parts(parts, state)
                .await
                .ok(),
        ))
    }
}

/// Standard OpenID Connect Discovery document (.well-known/openid-configuration)
pub async fn get_openid_configuration() -> impl IntoResponse {
    let base_url = std::env::var("NEXUS_PUBLIC_URL").unwrap_or_else(|_| "https://faizal.uk".into());

    Json(serde_json::json!({
        "issuer": base_url,
        "authorization_endpoint": format!("{}/oauth/authorize", base_url),
        "token_endpoint": format!("{}/oauth/token", base_url),
        "userinfo_endpoint": format!("{}/oauth/userinfo", base_url),
        "jwks_uri": format!("{}/.well-known/jwks.json", base_url),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["RS256"],
        "scopes_supported": ["openid", "email", "profile", "mail:send", "offline_access"],
        "token_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post", "none"],
        "code_challenge_methods_supported": ["S256", "plain"],
        "claims_supported": [
            "sub",
            "iss",
            "aud",
            "exp",
            "iat",
            "email",
            "email_verified",
            "name",
            "preferred_username"
        ]
    }))
}

/// Standard JWKS endpoint (.well-known/jwks.json)
pub async fn get_jwks(State(state): State<SharedState>) -> impl IntoResponse {
    let conn = state.db.lock().await;
    match get_or_init_rsa_key(&conn) {
        Ok(key) => {
            let pub_key = key.to_public_key();
            let n = URL_SAFE_NO_PAD.encode(pub_key.n().to_bytes_be());
            let e = URL_SAFE_NO_PAD.encode(pub_key.e().to_bytes_be());
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "keys": [
                        {
                            "kty": "RSA",
                            "use": "sig",
                            "alg": "RS256",
                            "kid": OIDC_KEY_ID,
                            "n": n,
                            "e": e
                        }
                    ]
                })),
            )
                .into_response()
        }
        Err(err) => {
            error!("Failed to load OIDC JWKS key: {}", err);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "jwks_unavailable" })),
            )
                .into_response()
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct OidcAuthorizeQuery {
    pub client_id: Option<String>,
    pub redirect_uri: Option<String>,
    pub response_type: Option<String>,
    pub scope: Option<String>,
    pub state: Option<String>,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
}

fn render_oidc_login_page(app_name: &str) -> Html<String> {
    let safe_name = html_escape(app_name);
    let html = r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <title>Sign in with Nexus — __APP_NAME__</title>
  <style>
    __SHARED_STYLES__
    .card { position: relative; min-height: 300px; padding-top: 32px; transition: min-height .6s ease; }
    .brand { position: absolute; z-index: 1; top: 50%; left: 50%; margin: 0; transform: translate(-50%, -50%); transition: top .65s cubic-bezier(.16,1,.3,1), transform .65s cubic-bezier(.16,1,.3,1); }
    .monogram-frame { width: 160px; transition: width .65s cubic-bezier(.16,1,.3,1); }
    .auth-ready .card { min-height: 480px; }
    .auth-ready .brand { top: 24px; transform: translateX(-50%); }
    .auth-ready .monogram-frame { width: 100px; }
    #authContent { padding-top: 135px; opacity: 0; transform: translateY(12px); transition: opacity .35s ease, transform .35s ease; }
    .auth-ready #authContent { opacity: 1; transform: translateY(0); transition-delay: .32s; }
    #authContent h1 { margin: 0 0 6px; font-size: 20px; }
    #authContent p { margin: 0 0 20px; }
    #authContent button { border-radius: 12px; }
    .auth-ready .card { padding-top: 28px; }
    @media (max-width: 480px) { .auth-ready .card { min-height: 460px; } }
  </style>
</head>
<body>
  <div class="card">
    __BRAND__
    <div id="authContent">
    <h1>Sign in</h1>
    <p>Continue to <strong>__APP_NAME__</strong></p>
    <div id="err" class="err"></div>
    <form id="f">
      <label for="id">Email or username</label>
      <input id="id" name="identifier" autocomplete="username" required />
      <label for="pw">Password</label>
      <input id="pw" name="password" type="password" autocomplete="current-password" required />
      <button id="btn" type="submit">Continue</button>
    </form>
    </div>
  </div>
  __TRANSITION__
  <script>
    window.setTimeout(() => document.body.classList.add('auth-ready'), 850);
    const f = document.getElementById('f');
    const err = document.getElementById('err');
    const btn = document.getElementById('btn');
    f.addEventListener('submit', async (e) => {
      e.preventDefault();
      err.textContent = '';
      btn.disabled = true;
      window.showNexusAuthLoader();
      try {
        const res = await fetch('/api/auth/login', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          credentials: 'same-origin',
          body: JSON.stringify({
            identifier: document.getElementById('id').value.trim(),
            password: document.getElementById('pw').value
          })
        });
        const data = await res.json().catch(() => ({}));
        if (!res.ok || data.success === false) {
          document.getElementById('authLoader').classList.remove('is-active');
          err.textContent = data.error || 'Authentication failed';
          btn.disabled = false;
          return;
        }
        window.showNexusAuthComplete();
        window.setTimeout(() => window.location.reload(), 850);
      } catch (ex) {
        document.getElementById('authLoader').classList.remove('is-active');
        err.textContent = 'Network error';
        btn.disabled = false;
      }
    });
  </script>
</body>
</html>"#
        .replace("__SHARED_STYLES__", SHARED_STYLES)
        .replace("__BRAND__", &nexus_auth_brand())
        .replace("__TRANSITION__", &nexus_auth_transition())
        .replace("__APP_NAME__", &safe_name);
    Html(html)
}

/// OAuth 2.0 / OIDC Authorization Endpoint (GET /oauth/authorize)
pub async fn oauth_authorize(
    State(state): State<SharedState>,
    OptionalAuth(auth_user): OptionalAuth,
    Query(query): Query<OidcAuthorizeQuery>,
) -> impl IntoResponse {
    let client_id = match &query.client_id {
        Some(cid) => cid.trim(),
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "invalid_request", "error_description": "client_id is required" })),
            )
                .into_response();
        }
    };

    let redirect_uri = match &query.redirect_uri {
        Some(r) => r.trim(),
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "invalid_request", "error_description": "redirect_uri is required" })),
            )
                .into_response();
        }
    };

    let conn = state.db.lock().await;

    // Validate registered app by id or slug
    let app: Option<(String, String, String, String)> = conn
        .query_row(
            "SELECT id, slug, name, allowed_redirect_uris FROM auth_registered_apps WHERE (id = ?1 OR slug = ?1) AND is_enabled = 1 LIMIT 1",
            params![client_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .ok();

    let (app_id, _app_slug, app_name, allowed_uris_raw) = match app {
        Some(a) => a,
        None => {
            warn!("OAuth authorization failed: unknown client_id '{}'", client_id);
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "unauthorized_client", "error_description": "Client app is not registered or disabled" })),
            )
                .into_response();
        }
    };

    // Verify redirect_uri is permitted
    let allowed_uris: Vec<String> = serde_json::from_str(&allowed_uris_raw).unwrap_or_default();
    let is_permitted = !allowed_uris.is_empty()
        && allowed_uris.iter().any(|u| redirect_uri.starts_with(u) || u == "*");

    if !is_permitted {
        warn!("OAuth authorization failed: redirect_uri '{}' not allowed for app '{}'", redirect_uri, app_id);
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "invalid_request", "error_description": "redirect_uri is not authorized for this client" })),
        )
            .into_response();
    }

    // Require an authenticated Nexus session before minting an authorization code
    let user = match auth_user {
        Some(u) => u,
        None => {
            return (StatusCode::OK, render_oidc_login_page(&app_name)).into_response();
        }
    };

    let auth_code = format!("code_{}", uuid::Uuid::new_v4().simple());
    let code_hash = sha256_hash(&auth_code);
    let expires_at = (Utc::now() + chrono::Duration::minutes(10)).to_rfc3339();

    let requested_scope = query.scope.unwrap_or_else(|| "openid profile email".into());
    let grant_scopes: Vec<String> = requested_scope
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let meta = serde_json::json!({
        "client_id": app_id,
        "redirect_uri": redirect_uri,
        "scope": requested_scope,
        "code_challenge": query.code_challenge,
        "code_challenge_method": query.code_challenge_method,
    })
    .to_string();

    let _ = conn.execute(
        r#"
        INSERT INTO auth_codes (id, email, code_hash, code_type, metadata, expires_at)
        VALUES (?1, ?2, ?3, 'oauth_code', ?4, ?5)
        "#,
        params![auth_code, user.email, code_hash, meta, expires_at],
    );

    if let Err(err) = crate::auth::routes::upsert_user_app_grant(&conn, &user.user_id, &app_id, &grant_scopes) {
        warn!("Failed to record OAuth grant for user '{}' -> app '{}': {}", user.user_id, app_id, err);
    }
    drop(conn);

    // Mirror OAuth authorization code to self-hosted sqld so /oauth/token succeeds on any VM.
    if crate::turso::is_configured() {
        let _ = crate::turso::execute(
            "INSERT INTO auth_codes (id, email, code_hash, code_type, metadata, expires_at) VALUES (?1, ?2, ?3, 'oauth_code', ?4, ?5)",
            vec![
                crate::turso::arg_text(&auth_code),
                crate::turso::arg_text(&user.email),
                crate::turso::arg_text(&code_hash),
                crate::turso::arg_text(&meta),
                crate::turso::arg_text(&expires_at),
            ],
        )
        .await;
    }

    let state_param = query.state.map(|s| format!("&state={}", url_encode(&s))).unwrap_or_default();
    let separator = if redirect_uri.contains('?') { "&" } else { "?" };
    let destination = format!("{}{}code={}{}", redirect_uri, separator, auth_code, state_param);

    info!("OAuth authorization code issued for user '{}' -> app '{}'", user.email, app_id);
    Redirect::to(&destination).into_response()
}

#[derive(Debug, Deserialize)]
pub struct OidcTokenRequest {
    pub grant_type: String,
    pub code: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub redirect_uri: Option<String>,
    pub code_verifier: Option<String>,
    pub refresh_token: Option<String>,
}

fn verify_pkce(code_challenge: &str, method: &str, verifier: &str) -> bool {
    match method {
        "S256" => {
            let digest = Sha256::digest(verifier.as_bytes());
            URL_SAFE_NO_PAD.encode(digest) == code_challenge
        }
        "plain" => verifier == code_challenge,
        _ => false,
    }
}

/// OAuth 2.0 / OIDC Token Endpoint (POST /oauth/token)
pub async fn oauth_token(
    State(state): State<SharedState>,
    _headers: HeaderMap,
    Form(payload): Form<OidcTokenRequest>,
) -> impl IntoResponse {
    let grant_type = payload.grant_type.trim();
    let issuer = std::env::var("NEXUS_PUBLIC_URL").unwrap_or_else(|_| "https://faizal.uk".into());

    if grant_type == "authorization_code" {
        let code = match &payload.code {
            Some(c) => c.trim(),
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "invalid_request", "error_description": "code is required" })),
                )
                    .into_response();
            }
        };

        // Check self-hosted sqld first so cross-VM OAuth code exchanges always succeed.
        let mut code_record: Option<(String, String, String, String)> = None;
        if crate::turso::is_configured() {
            if let Ok(res) = crate::turso::execute(
                "SELECT id, email, metadata, expires_at FROM auth_codes WHERE id = ?1 AND code_type = 'oauth_code' AND used_at IS NULL AND datetime(expires_at) > datetime('now') LIMIT 1",
                vec![crate::turso::arg_text(code)],
            )
            .await
            {
                if let Some(row) = crate::turso::rows_of(&res).into_iter().next() {
                    code_record = Some((
                        crate::turso::cell_str(&row, 0).unwrap_or_default(),
                        crate::turso::cell_str(&row, 1).unwrap_or_default(),
                        crate::turso::cell_str(&row, 2).unwrap_or_default(),
                        crate::turso::cell_str(&row, 3).unwrap_or_default(),
                    ));
                }
            }
        }

        let conn = state.db.lock().await;

        if code_record.is_none() {
            code_record = conn
                .query_row(
                    r#"
                    SELECT id, email, metadata, expires_at
                    FROM auth_codes
                    WHERE id = ?1 AND code_type = 'oauth_code' AND used_at IS NULL AND datetime(expires_at) > datetime('now')
                    LIMIT 1
                    "#,
                    params![code],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .ok();
        }

        let (code_id, user_email, metadata_raw, _) = match code_record {
            Some(rec) => rec,
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "invalid_grant", "error_description": "Code is invalid, expired, or already used" })),
                )
                    .into_response();
            }
        };

        let meta: serde_json::Value = serde_json::from_str(&metadata_raw).unwrap_or_default();
        let expected_client = meta.get("client_id").and_then(|v| v.as_str()).unwrap_or("");
        let expected_redirect = meta.get("redirect_uri").and_then(|v| v.as_str()).unwrap_or("");

        if let Some(req_redirect) = payload.redirect_uri.as_deref() {
            if !expected_redirect.is_empty() && req_redirect.trim() != expected_redirect {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "invalid_grant", "error_description": "redirect_uri mismatch" })),
                )
                    .into_response();
            }
        }

        if let Some(challenge) = meta.get("code_challenge").and_then(|v| v.as_str()) {
            let method = meta
                .get("code_challenge_method")
                .and_then(|v| v.as_str())
                .unwrap_or("plain");
            let verifier = payload.code_verifier.as_deref().unwrap_or("");
            if !verify_pkce(challenge, method, verifier) {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "invalid_grant", "error_description": "PKCE code_verifier mismatch" })),
                )
                    .into_response();
            }
        }

        // Mark code as used (local SQLite + sqld)
        let _ = conn.execute(
            "UPDATE auth_codes SET used_at = CURRENT_TIMESTAMP WHERE id = ?1",
            params![code_id],
        );
        drop(conn);
        if crate::turso::is_configured() {
            let _ = crate::turso::execute(
                "UPDATE auth_codes SET used_at = CURRENT_TIMESTAMP WHERE id = ?1",
                vec![crate::turso::arg_text(&code_id)],
            )
            .await;
        }

        // Fetch user record (sqld first, local SQLite fallback)
        let mut user: Option<(String, String, Option<String>, String, String, i64)> = None;
        if crate::turso::is_configured() {
            if let Ok(res) = crate::turso::execute(
                "SELECT id, email, username, full_name, role, token_version FROM users WHERE LOWER(email) = LOWER(?1) AND status = 'active' LIMIT 1",
                vec![crate::turso::arg_text(&user_email)],
            )
            .await
            {
                if let Some(row) = crate::turso::rows_of(&res).into_iter().next() {
                    user = Some((
                        crate::turso::cell_str(&row, 0).unwrap_or_default(),
                        crate::turso::cell_str(&row, 1).unwrap_or_default(),
                        crate::turso::cell_str(&row, 2),
                        crate::turso::cell_str(&row, 3).unwrap_or_default(),
                        crate::turso::cell_str(&row, 4).unwrap_or_else(|| "member".into()),
                        crate::turso::cell_i64(&row, 5).unwrap_or(1),
                    ));
                }
            }
        }
        if user.is_none() {
            let conn = state.db.lock().await;
            user = conn
                .query_row(
                    "SELECT id, email, username, full_name, role, token_version FROM users WHERE LOWER(email) = LOWER(?1) AND status = 'active' LIMIT 1",
                    params![user_email],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
                )
                .ok();
        }

        let (user_id, email, username, full_name, role, token_version) = match user {
            Some(u) => u,
            None => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": "server_error", "error_description": "User associated with code not found" })),
                )
                    .into_response();
            }
        };

        let now = Utc::now().timestamp() as usize;
        let claims = TokenClaims {
            sub: user_id.clone(),
            email: email.clone(),
            name: full_name.clone(),
            roles: vec![role],
            token_version,
            device_id: Some("oidc_sso".into()),
            exp: now + (30 * 86400),
            iat: now,
            jti: uuid::Uuid::new_v4().to_string(),
        };

        let secret = state.jwt_signing_secret();
        let access_token = match sign_jwt(&claims, secret) {
            Ok(t) => t,
            Err(e) => {
                error!("Failed to sign OIDC access token: {}", e);
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": "server_error", "error_description": "JWT signing failed" })),
                )
                    .into_response();
            }
        };

        let aud = payload
            .client_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(expected_client)
            .to_string();

        let id_claims = OidcIdTokenClaims {
            sub: user_id.clone(),
            iss: issuer,
            aud,
            exp: now + 3600,
            iat: now,
            email: email.clone(),
            email_verified: true,
            name: full_name,
            preferred_username: username.unwrap_or(email),
        };

        let id_token = {
            let conn = state.db.lock().await;
            match sign_oidc_id_token(&conn, &id_claims) {
                Ok(t) => t,
                Err(e) => {
                    error!("Failed to sign OIDC RS256 id_token: {}", e);
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(serde_json::json!({ "error": "server_error", "error_description": "ID token signing failed" })),
                    )
                        .into_response();
                }
            }
        };

        let refresh_token = format!("rt_sso_{}", uuid::Uuid::new_v4().simple());
        let family_id = uuid::Uuid::new_v4().to_string();

        // Save refresh token (local SQLite + sqld)
        {
            let conn = state.db.lock().await;
            let _ = conn.execute(
                r#"
                INSERT INTO refresh_tokens (id, user_id, device_id, family_id)
                VALUES (?1, ?2, 'oidc_sso', ?3)
                "#,
                params![refresh_token, user_id, family_id],
            );
        }
        if crate::turso::is_configured() {
            let _ = crate::turso::execute(
                "INSERT INTO refresh_tokens (id, user_id, device_id, family_id) VALUES (?1, ?2, 'oidc_sso', ?3)",
                vec![
                    crate::turso::arg_text(&refresh_token),
                    crate::turso::arg_text(&user_id),
                    crate::turso::arg_text(&family_id),
                ],
            )
            .await;
        }

        return (
            StatusCode::OK,
            Json(serde_json::json!({
                "access_token": access_token,
                "token_type": "Bearer",
                "expires_in": 30 * 86400,
                "id_token": id_token,
                "refresh_token": refresh_token,
                "scope": "openid email profile mail:send"
            })),
        )
            .into_response();
    }

    if grant_type == "refresh_token" {
        let refresh_token = match &payload.refresh_token {
            Some(rt) => rt.trim(),
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "invalid_request", "error_description": "refresh_token is required" })),
                )
                    .into_response();
            }
        };

        let conn = state.db.lock().await;
        let user_id: Option<String> = conn
            .query_row(
                "SELECT user_id FROM refresh_tokens WHERE id = ?1 LIMIT 1",
                params![refresh_token],
                |r| r.get(0),
            )
            .ok();

        let uid = match user_id {
            Some(u) => u,
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "invalid_grant", "error_description": "Invalid refresh token" })),
                )
                    .into_response();
            }
        };

        let user: Option<(String, String, String, i64)> = conn
            .query_row(
                "SELECT email, full_name, role, token_version FROM users WHERE id = ?1 AND status = 'active' LIMIT 1",
                params![uid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .ok();

        if let Some((email, full_name, role, token_version)) = user {
            let now = Utc::now().timestamp() as usize;
            let claims = TokenClaims {
                sub: uid.clone(),
                email,
                name: full_name,
                roles: vec![role],
                token_version,
                device_id: Some("oidc_sso".into()),
                exp: now + (30 * 86400),
                iat: now,
                jti: uuid::Uuid::new_v4().to_string(),
            };

            let secret = state.jwt_signing_secret();
            if let Ok(new_token) = sign_jwt(&claims, secret) {
                return (
                    StatusCode::OK,
                    Json(serde_json::json!({
                        "access_token": new_token,
                        "token_type": "Bearer",
                        "expires_in": 30 * 86400,
                        "scope": "openid email profile mail:send"
                    })),
                )
                    .into_response();
            }
        }
    }

    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({ "error": "unsupported_grant_type", "error_description": "Grant type not supported" })),
    )
        .into_response()
}

/// OIDC UserInfo Endpoint (GET/POST /oauth/userinfo)
pub async fn oauth_userinfo(
    State(state): State<SharedState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let auth_header = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));

    let token = match auth_header {
        Some(t) => t.trim(),
        None => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "invalid_token", "error_description": "Bearer token required" })),
            )
                .into_response();
        }
    };

    let claims = match state.verify_jwt_claims(token) {
        Ok(c) => c,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "invalid_token", "error_description": "Invalid or expired access token" })),
            )
                .into_response();
        }
    };

    let conn = state.db.lock().await;
    let user_row: Option<(String, String, Option<String>, String)> = conn
        .query_row(
            "SELECT id, email, username, full_name FROM users WHERE id = ?1 LIMIT 1",
            params![claims.sub],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .ok();

    match user_row {
        Some((id, email, username, full_name)) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "sub": id,
                "email": email,
                "email_verified": true,
                "name": full_name,
                "preferred_username": username.unwrap_or_else(|| email.clone())
            })),
        )
            .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "user_not_found" })),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{decode, DecodingKey, Validation};

    #[test]
    fn pkce_s256_and_plain_verify_correctly() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        assert!(verify_pkce(&challenge, "S256", verifier));
        assert!(!verify_pkce(&challenge, "S256", "wrong_verifier"));
        assert!(verify_pkce("abc123", "plain", "abc123"));
        assert!(!verify_pkce("abc123", "unknown", "abc123"));
    }

    #[test]
    fn rsa_key_persists_in_settings_and_verifies_rs256_id_token() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        conn.execute(
            "CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
            [],
        )
        .expect("create settings");

        let claims = OidcIdTokenClaims {
            sub: "user_1".into(),
            iss: "https://faizal.uk".into(),
            aud: "stalwart-mail".into(),
            exp: (Utc::now().timestamp() + 3600) as usize,
            iat: Utc::now().timestamp() as usize,
            email: "me@faizal.uk".into(),
            email_verified: true,
            name: "Mohammad Faizal".into(),
            preferred_username: "me@faizal.uk".into(),
        };

        let token = sign_oidc_id_token(&conn, &claims).expect("sign id_token");
        let key = get_or_init_rsa_key(&conn).expect("load rsa key");
        let pub_key = key.to_public_key();
        let n = URL_SAFE_NO_PAD.encode(pub_key.n().to_bytes_be());
        let e = URL_SAFE_NO_PAD.encode(pub_key.e().to_bytes_be());
        let decoding_key = DecodingKey::from_rsa_components(&n, &e).expect("decoding key");
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&["stalwart-mail"]);

        let decoded = decode::<serde_json::Value>(&token, &decoding_key, &validation)
            .expect("verify RS256 id_token");
        assert_eq!(decoded.claims["email"], "me@faizal.uk");
        assert_eq!(decoded.header.kid.as_deref(), Some(OIDC_KEY_ID));
    }
}
