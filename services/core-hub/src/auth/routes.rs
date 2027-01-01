use crate::auth::crypto::{
    generate_otp_code, generate_pat_token, generate_random_token, hash_password,
    hash_password_async, hash_security_answer, sha256_hash, sign_jwt, verify_password,
    verify_password_async, verify_security_answer, TokenClaims,
};
use crate::auth::device_flow::{generate_user_code, normalize_user_code};
use crate::auth::email_flows::{
    send_login_alert_email, send_magic_link_email, send_otp_email, send_reset_password_email,
};
use crate::auth::middleware::AuthenticatedUser;
use crate::auth::models::*;
use crate::auth::oauth::{verify_google_id_token, verify_meta_access_token, verify_x_access_token};
use crate::auth::security_questions::{is_valid_question_key, STANDARD_SECURITY_QUESTIONS};
use crate::state::SharedState;
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, Uri},
    response::IntoResponse,
    routing::{delete, get, post, put},
    Json, Router,
};
use chrono::Utc;
use rusqlite::params;
use serde::Deserialize;
use serde_json::json;
use tracing::{error, info, warn};

fn record_auth_event(
    conn: &rusqlite::Connection,
    user_id: &str,
    event: &str,
    status: &str,
    details: Option<&str>,
) {
    if let Err(error) = conn.execute(
        "INSERT INTO auth_audit_log (user_id, event, status, details) VALUES (?1, ?2, ?3, ?4)",
        params![user_id, event, status, details],
    ) {
        warn!("Failed to record auth activity for user {}: {}", user_id, error);
    }
}

fn describe_user_agent(user_agent: Option<&str>, platform_version: Option<&str>) -> String {
    let Some(user_agent) = user_agent.map(str::trim).filter(|value| !value.is_empty()) else {
        return "Browser or device not identified".to_string();
    };
    let user_agent: String = user_agent.chars().take(512).collect();
    let Some(parsed) = woothee::parser::Parser::new().parse(&user_agent) else {
        return "Browser or device not identified".to_string();
    };

    let browser = match (parsed.name, parsed.version) {
        ("UNKNOWN", _) | ("", _) => "Browser".to_string(),
        (name, "UNKNOWN") | (name, "") => name.to_string(),
        (name, version) => format!("{} {}", name, version),
    };
    let operating_system = if parsed.os == "Windows 10"
        && platform_version
            .and_then(|version| version.split('.').next())
            .and_then(|major| major.parse::<u32>().ok())
            .is_some_and(|major| major >= 13)
    {
        "Windows 11"
    } else {
        parsed.os
    };
    match operating_system {
        "UNKNOWN" | "" => browser,
        operating_system => format!("{} on {}", browser, operating_system),
    }
}

fn friendly_product_from_host(host: &str) -> Option<String> {
    let h = host.trim().to_ascii_lowercase();
    if h.is_empty() || h == "faizal.uk" || h == "www.faizal.uk" {
        return None;
    }
    let known = match h.as_str() {
        "mail.faizal.uk" => Some("Stalwart Mail"),
        "docs.faizal.uk" => Some("Nexus Docs Hub"),
        "mac.faizal.uk" => Some("MacOS Business Suite"),
        "uca.faizal.uk" => Some("Customer Portal"),
        "utkal.faizal.uk" => Some("Utkal Chemical"),
        "cockpit.faizal.uk" => Some("Server Cockpit"),
        _ => None,
    };
    if let Some(name) = known {
        return Some(name.to_string());
    }
    if let Some(sub) = h.strip_suffix(".faizal.uk") {
        let titled = sub
            .split(|c: char| c == '-' || c == '_' || c == '.')
            .filter(|part| !part.is_empty())
            .map(|part| {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        if !titled.is_empty() {
            return Some(format!("Nexus {}", titled));
        }
    }
    None
}

fn percent_decode_simple(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn describe_client_product(headers: &HeaderMap, legacy_device_name: Option<&str>) -> String {
    // 1. Dynamically resolve SSO target from Referer/Origin `next=` query parameter or host
    if let Some(referer) = headers
        .get(axum::http::header::REFERER)
        .or_else(|| headers.get(axum::http::header::ORIGIN))
        .and_then(|value| value.to_str().ok())
    {
        if let Ok(uri) = referer.parse::<Uri>() {
            if let Some(query) = uri.query() {
                for pair in query.split('&') {
                    if let Some(raw_next) = pair.strip_prefix("next=") {
                        let decoded = percent_decode_simple(raw_next);
                        if let Ok(next_uri) = decoded.parse::<Uri>() {
                            if let Some(host) = next_uri.host() {
                                if let Some(name) = friendly_product_from_host(host) {
                                    return name;
                                }
                            }
                        }
                    }
                }
            }
            if let Some(host) = uri.host() {
                if let Some(name) = friendly_product_from_host(host) {
                    return name;
                }
            }
        }
    }

    if let Some(product) = headers
        .get("x-nexus-product")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return product
            .chars()
            .filter(|character| !character.is_control())
            .take(80)
            .collect();
    }

    if let Some(referer) = headers
        .get(axum::http::header::REFERER)
        .or_else(|| headers.get(axum::http::header::ORIGIN))
        .and_then(|value| value.to_str().ok())
    {
        if let Ok(uri) = referer.parse::<Uri>() {
            if uri.path().to_ascii_lowercase().contains("admin") {
                return "Nexus Admin Console".to_string();
            }
            if let Some(host) = uri.host().filter(|host| !host.is_empty()) {
                return format!("{} website", host);
            }
        }
    }

    match legacy_device_name.map(str::trim) {
        Some("Web Admin") => "Nexus Admin Console".to_string(),
        Some(name) if !name.is_empty() => name.chars().take(80).collect(),
        _ => "Nexus application".to_string(),
    }
}

#[cfg(test)]
mod login_metadata_tests {
    use super::{describe_client_product, describe_user_agent};
    use axum::http::{HeaderMap, HeaderValue};

    #[test]
    fn identifies_browser_and_platform_from_user_agent() {
        let label = describe_user_agent(Some(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/121.0.0.0 Safari/537.36",
        ), None);

        assert!(label.contains("Chrome"));
        assert!(label.contains("Windows"));
    }

    #[test]
    fn client_hint_distinguishes_windows_11_from_legacy_ua() {
        let user_agent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36";

        assert!(describe_user_agent(Some(user_agent), Some("13.0.0")).contains("Windows 11"));
        assert!(describe_user_agent(Some(user_agent), Some("10.0.0")).contains("Windows 10"));
    }

    #[test]
    fn resolves_product_from_explicit_header_or_admin_referer() {
        let mut headers = HeaderMap::new();
        headers.insert("x-nexus-product", HeaderValue::from_static("Nexus Admin Console"));
        assert_eq!(
            describe_client_product(&headers, None),
            "Nexus Admin Console"
        );

        headers.insert("x-nexus-product", HeaderValue::from_static("Nexus Account"));
        assert_eq!(describe_client_product(&headers, None), "Nexus Account");

        headers.remove("x-nexus-product");
        headers.insert(
            axum::http::header::REFERER,
            HeaderValue::from_static("https://faizal.uk/admin.html"),
        );
        assert_eq!(
            describe_client_product(&headers, None),
            "Nexus Admin Console"
        );

        headers.insert(
            axum::http::header::REFERER,
            HeaderValue::from_static(
                "https://faizal.uk/admin?next=https%3A%2F%2Fmail.faizal.uk%2Fadmin%2F",
            ),
        );
        assert_eq!(describe_client_product(&headers, None), "Stalwart Mail");
    }
}

pub fn auth_router() -> Router<SharedState> {
    Router::new()
        // Core Identity
        .route("/register", post(register))
        .route("/login", post(login))
        .route("/me", get(get_current_user))
        .route("/activity", get(list_account_activity))
        .route("/logout", post(logout))
        .route("/verify-admin", get(verify_admin_session))
        .route("/sso-login", get(sso_login_page))
        .route("/sso-logout", get(sso_logout))
        .route("/sso-session", post(create_sso_session))
        .route("/keys", get(crate::auth::oidc::get_jwks))
        .route("/openid-configuration", get(crate::auth::oidc::get_openid_configuration))
        .route("/authorize", get(crate::auth::oidc::oauth_authorize).post(crate::auth::oidc::oauth_authorize))
        .route("/token", post(crate::auth::oidc::oauth_token))
        .route("/userinfo", get(crate::auth::oidc::oauth_userinfo).post(crate::auth::oidc::oauth_userinfo))
        // Passwordless Flows
        .route("/magic-link", post(request_magic_link))
        .route("/verify-magic-link", get(verify_magic_link))
        .route("/otp/send", post(send_otp))
        .route("/otp/verify", post(verify_otp))
        // Password Reset & Recovery
        .route("/password-reset/request", post(request_password_reset))
        .route("/password-reset/confirm", post(confirm_password_reset))
        // Security Questions
        .route("/security-questions", get(get_security_questions))
        .route("/security-questions/setup", post(setup_security_question))
        .route("/security-questions/recover", post(recover_with_security_question))
        // Social OAuth
        .route("/google", post(google_auth))
        .route("/meta", post(meta_auth))
        .route("/x", post(x_auth))
        // Central Synced 4-Digit PIN
        .route("/pin/setup", post(setup_pin))
        .route("/pin/verify", post(verify_pin))
        .route("/pin/update", post(update_pin))
        // RFC 8628 Device Flow (CLI)
        .route("/device/code", post(request_device_code))
        .route("/device/token", post(poll_device_token))
        .route("/device/approve", post(approve_device_code))
        // Personal Access Tokens (PATs)
        .route("/tokens", post(create_pat).get(list_pats))
        .route("/tokens/:id", delete(revoke_pat))
        .route("/tokens/:id/reveal", get(reveal_pat))
        // WebAuthn / Passkeys (matches macOS contract)
        .route("/webauthn/registration-options", get(crate::auth::webauthn::registration_options))
        .route("/webauthn/registration-verify", post(crate::auth::webauthn::registration_verify))
        .route("/webauthn/authentication-options", get(crate::auth::webauthn::authentication_options))
        .route("/webauthn/authentication-verify", post(crate::auth::webauthn::authentication_verify))
        .route("/webauthn/credentials", get(crate::auth::webauthn::list_credentials))
        .route("/webauthn/credentials/:credential_id", delete(crate::auth::webauthn::delete_credential))
        // Ecosystem Applications Registry ("Where Nexus Account can be used")
        .route("/apps", get(list_registered_apps).post(register_app))
        .route("/apps/:id", put(update_registered_app).delete(delete_registered_app))
        // Connected Sessions & Devices ("Where you're signed in")
        .route("/sessions", get(list_user_sessions).delete(revoke_all_sessions))
        .route("/sessions/:id", delete(revoke_user_session))
        // User App Grants & Delegated Permissions
        .route("/grants", get(list_user_grants))
        .route("/grants/:app_id", post(grant_user_app).delete(revoke_user_grant))
        // Zero-Downtime JIT Account Migration & Device Sync (Internal)
        .route("/internal/migrate-user", post(crate::auth::migration::migrate_user))
        .route("/internal/sync-device", post(crate::auth::migration::sync_device))
        .route("/internal/sessions", get(crate::auth::migration::list_sessions_internal).delete(crate::auth::migration::revoke_all_sessions_internal))
        .route("/internal/sessions/:id", delete(crate::auth::migration::revoke_session_internal))
        .route("/internal/update-security", post(crate::auth::migration::update_security_internal))
        .route("/internal/security-question", get(crate::auth::migration::get_security_question_internal))
        .route("/internal/verify-security-answer", post(crate::auth::migration::verify_security_answer_internal))
        .route("/internal/device/approve", post(crate::auth::migration::approve_device_code_internal))
}

// ─── Token Issuance Helper ────────────────────────────────────────────────────

pub(crate) fn issue_user_session(
    user: &User,
    device_id: Option<String>,
    secret: &[u8],
) -> Result<String, String> {
    let now = Utc::now().timestamp() as usize;
    let claims = TokenClaims {
        sub: user.id.clone(),
        email: user.email.clone(),
        name: user.full_name.clone(),
        roles: vec![user.role.clone()],
        token_version: user.token_version,
        device_id,
        exp: now + (30 * 24 * 3600), // 30-day session
        iat: now,
        jti: uuid::Uuid::new_v4().to_string(),
    };
    sign_jwt(&claims, secret)
}

// ─── Core Authentication Handlers ─────────────────────────────────────────────

async fn register(
    State(state): State<SharedState>,
    Json(payload): Json<RegisterRequest>,
) -> impl IntoResponse {
    let email = payload.email.trim().to_lowercase();
    if !email.contains('@') {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "Invalid email address format" })),
        );
    }

    let password_hash = if let Some(pass) = payload.password {
        if pass.len() < 8 {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "Password must be at least 8 characters long" })),
            );
        }
        match hash_password_async(pass).await {
            Ok(h) => Some(h),
            Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "success": false, "error": e }))),
        }
    } else {
        None
    };

    let user_id = format!("usr_{}", uuid::Uuid::new_v4().simple());
    let username = payload.username.map(|u| u.trim().to_lowercase());
    let full_name = payload.full_name.trim().to_string();

    let conn = state.db.lock().await;

    // Check if this is the very first user registered in system -> assign 'owner' role
    let existing_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM users", [], |row| row.get(0))
        .unwrap_or(0);
    let role = if existing_count == 0 { "owner" } else { "admin" };

    let res = conn.execute(
        r#"
        INSERT INTO users (id, email, username, full_name, password_hash, role, status)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'active')
        "#,
        params![user_id, email, username, full_name, password_hash, role],
    );

    match res {
        Ok(_) => {
            record_auth_event(&conn, &user_id, "account_created", "success", None);
            info!("Registered new Nexus user: {} ({}) with role {}", email, user_id, role);
            let user = User {
                id: user_id.clone(),
                email: email.clone(),
                username,
                full_name,
                avatar_url: None,
                password_hash,
                pin_hash: None,
                security_question: None,
                security_answer_hash: None,
                role: role.to_string(),
                status: "active".to_string(),
                token_version: 1,
                created_at: Utc::now().to_rfc3339(),
                updated_at: Utc::now().to_rfc3339(),
            };

            let jwt_secret = state.jwt_signing_secret();
            let token = issue_user_session(&user, None, jwt_secret).ok();

            (
                StatusCode::CREATED,
                Json(json!({
                    "success": true,
                    "token": token,
                    "user": PublicUserProfile::from(&user)
                })),
            )
        }
        Err(e) => {
            warn!("Registration failed: {}", e);
            (
                StatusCode::CONFLICT,
                Json(json!({
                    "success": false,
                    "error": "A user with this email or username already exists"
                })),
            )
        }
    }
}

/// Look up a user by lowercase email or username from self-hosted `sqld` first,
/// falling back to local SQLite only if `sqld` is unconfigured or unreachable.
async fn find_user_by_identifier(state: &SharedState, identifier: &str) -> Option<User> {
    if crate::turso::is_configured() {
        let sql = r#"
            SELECT id, email, username, full_name, avatar_url, password_hash,
                   security_question, security_answer_hash, role, status, token_version,
                   created_at, updated_at, pin_hash
            FROM users
            WHERE LOWER(email) = ?1 OR LOWER(username) = ?1
            LIMIT 1
        "#;
        match crate::turso::execute(sql, vec![crate::turso::arg_text(identifier)]).await {
            Ok(res) => {
                if let Some(row) = crate::turso::rows_of(&res).into_iter().next() {
                    return Some(User {
                        id: crate::turso::cell_str(&row, 0).unwrap_or_default(),
                        email: crate::turso::cell_str(&row, 1).unwrap_or_default(),
                        username: crate::turso::cell_str(&row, 2),
                        full_name: crate::turso::cell_str(&row, 3).unwrap_or_default(),
                        avatar_url: crate::turso::cell_str(&row, 4),
                        password_hash: crate::turso::cell_str(&row, 5),
                        security_question: crate::turso::cell_str(&row, 6),
                        security_answer_hash: crate::turso::cell_str(&row, 7),
                        role: crate::turso::cell_str(&row, 8).unwrap_or_else(|| "member".to_string()),
                        status: crate::turso::cell_str(&row, 9).unwrap_or_else(|| "active".to_string()),
                        token_version: crate::turso::cell_i64(&row, 10).unwrap_or(1),
                        created_at: crate::turso::cell_str(&row, 11).unwrap_or_default(),
                        updated_at: crate::turso::cell_str(&row, 12).unwrap_or_default(),
                        pin_hash: crate::turso::cell_str(&row, 13),
                    });
                }
            }
            Err(e) => warn!("sqld lookup failed for login, falling back to local SQLite: {e}"),
        }
    }

    let conn = state.db.lock().await;
    conn.query_row(
        r#"
        SELECT id, email, username, full_name, avatar_url, password_hash,
               security_question, security_answer_hash, role, status, token_version,
               created_at, updated_at, pin_hash
        FROM users
        WHERE LOWER(email) = ?1 OR LOWER(username) = ?1
        LIMIT 1
        "#,
        params![identifier],
        |row| {
            Ok(User {
                id: row.get(0)?,
                email: row.get(1)?,
                username: row.get(2)?,
                full_name: row.get(3)?,
                avatar_url: row.get(4)?,
                password_hash: row.get(5)?,
                security_question: row.get(6)?,
                security_answer_hash: row.get(7)?,
                role: row.get(8)?,
                status: row.get(9)?,
                token_version: row.get(10)?,
                created_at: row.get(11)?,
                updated_at: row.get(12)?,
                pin_hash: row.get(13)?,
            })
        },
    )
    .ok()
}

async fn login(
    State(state): State<SharedState>,
    headers: HeaderMap,
    Json(payload): Json<LoginRequest>,
) -> impl IntoResponse {
    let identifier = payload.identifier.trim().to_lowercase();
    let alert_device_name = describe_user_agent(
        headers
            .get(axum::http::header::USER_AGENT)
            .and_then(|value| value.to_str().ok()),
        headers
            .get("x-nexus-platform-version")
            .or_else(|| headers.get("sec-ch-ua-platform-version"))
            .and_then(|value| value.to_str().ok()),
    );
    let alert_product_name = describe_client_product(&headers, payload.device_name.as_deref());

    let user = match find_user_by_identifier(&state, &identifier).await {
        Some(u) => u,
        None => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "success": false, "error": "Invalid username/email or password" })),
            )
                .into_response();
        }
    };

    if user.status != "active" {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "success": false, "error": "Account is inactive or suspended" })),
        )
            .into_response();
    }

    let password_hash = match &user.password_hash {
        Some(h) => h.clone(),
        None => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({
                    "success": false,
                    "error": "This account uses passwordless or social login. Please use Magic Link or Google to sign in."
                })),
            )
                .into_response();
        }
    };

    if !verify_password_async(payload.password.clone(), password_hash).await {
        let conn = state.db.lock().await;
        record_auth_event(&conn, &user.id, "sign_in", "failed", Some("Password"));
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": "Invalid username/email or password" })),
        )
            .into_response();
    }

    let conn = state.db.lock().await;

    let device_id = if let Some(dname) = payload.device_name {
        let dev_id = format!("dev_{}", uuid::Uuid::new_v4().simple());
        let _ = conn.execute(
            r#"
            INSERT OR REPLACE INTO user_devices (id, user_id, device_name, device_type, client_app)
            VALUES (?1, ?2, ?3, 'web', 'nexus-suite')
            "#,
            params![dev_id, user.id, dname],
        );
        Some(dev_id)
    } else {
        None
    };

    let jwt_secret = state.jwt_signing_secret();
    let token = match issue_user_session(&user, device_id.clone(), jwt_secret) {
        Ok(t) => t,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "success": false, "error": e })),
            )
                .into_response()
        }
    };

    let mut profile = PublicUserProfile::from(&user);
    profile.active_device_id = device_id;

    record_auth_event(&conn, &user.id, "sign_in", "success", Some(&alert_product_name));
    drop(conn);

    let config = state.config.clone();
    let db = state.db.clone();
    let recipient = user.email.clone();
    let name = user.full_name.clone();
    let login_time = Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string();
    tokio::spawn(async move {
        if let Err(e) = send_login_alert_email(
            &config,
            &db,
            &recipient,
            &name,
            &alert_device_name,
            &alert_product_name,
            &login_time,
        )
        .await
        {
            warn!("Failed to send login alert email: {}", e);
        }
    });

    (
        StatusCode::OK,
        [(axum::http::header::SET_COOKIE, build_auth_cookie(&token))],
        Json(json!({
            "success": true,
            "token": token,
            "user": profile
        })),
    )
        .into_response()
}

async fn get_current_user(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
) -> impl IntoResponse {
    let conn = state.db.lock().await;
    let user_row = conn.query_row(
        r#"
        SELECT id, email, username, full_name, avatar_url, password_hash,
               security_question, security_answer_hash, role, status, token_version,
               created_at, updated_at, pin_hash
        FROM users
        WHERE id = ?1
        "#,
        params![auth.user_id],
        |row| {
            Ok(User {
                id: row.get(0)?,
                email: row.get(1)?,
                username: row.get(2)?,
                full_name: row.get(3)?,
                avatar_url: row.get(4)?,
                password_hash: row.get(5)?,
                security_question: row.get(6)?,
                security_answer_hash: row.get(7)?,
                role: row.get(8)?,
                status: row.get(9)?,
                token_version: row.get(10)?,
                created_at: row.get(11)?,
                updated_at: row.get(12)?,
                pin_hash: row.get(13)?,
            })
        },
    );

    match user_row {
        Ok(u) => {
            let mut profile = PublicUserProfile::from(&u);
            profile.active_device_id = auth.device_id;
            (StatusCode::OK, Json(json!({ "success": true, "user": profile })))
        }
        Err(_) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "success": false, "error": "User not found" })),
        ),
    }
}

async fn list_account_activity(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
) -> impl IntoResponse {
    let conn = state.db.lock().await;
    let mut stmt = match conn.prepare(
        "SELECT id, event, status, details, timestamp FROM auth_audit_log WHERE user_id = ?1 ORDER BY timestamp DESC, id DESC LIMIT 100",
    ) {
        Ok(stmt) => stmt,
        Err(error) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "success": false, "error": error.to_string() })),
            );
        }
    };

    let activity = match stmt.query_map(params![auth.user_id], |row| {
        Ok(json!({
            "id": row.get::<_, i64>(0)?,
            "event": row.get::<_, String>(1)?,
            "status": row.get::<_, String>(2)?,
            "details": row.get::<_, Option<String>>(3)?,
            "timestamp": row.get::<_, String>(4)?,
        }))
    }) {
        Ok(rows) => match rows.collect::<Result<Vec<_>, _>>() {
            Ok(activity) => activity,
            Err(error) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "success": false, "error": error.to_string() })),
                );
            }
        },
        Err(error) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "success": false, "error": error.to_string() })),
            );
        }
    };

    (StatusCode::OK, Json(json!({ "success": true, "activity": activity })))
}

async fn logout(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
) -> impl IntoResponse {
    // Dual-write token_version bump to sqld first, then local SQLite, so all VMs revoke consistently.
    if crate::turso::is_configured() {
        let _ = crate::turso::execute(
            "UPDATE users SET token_version = token_version + 1 WHERE id = ?1",
            vec![crate::turso::arg_text(&auth.user_id)],
        )
        .await;
    }
    let conn = state.db.lock().await;
    let _ = conn.execute(
        "UPDATE users SET token_version = token_version + 1 WHERE id = ?1",
        params![auth.user_id],
    );
    record_auth_event(&conn, &auth.user_id, "sign_out", "success", None);

    (
        StatusCode::OK,
        [(
            axum::http::header::SET_COOKIE,
            format!("auth_token=; {}Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=0", cookie_domain_attr()),
        )],
        Json(json!({ "success": true, "message": "Logged out successfully" })),
    )
}

fn auth_json_response(token: Option<String>, user: PublicUserProfile) -> axum::response::Response {
    let body = Json(json!({
        "success": true,
        "token": token,
        "user": user
    }));
    if let Some(ref tok) = token {
        (
            StatusCode::OK,
            [(axum::http::header::SET_COOKIE, build_auth_cookie(tok))],
            body,
        )
            .into_response()
    } else {
        (StatusCode::OK, body).into_response()
    }
}

pub(crate) fn build_auth_cookie(token: &str) -> String {
    format!(
        "auth_token={}; {}Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=2592000",
        token,
        cookie_domain_attr()
    )
}

fn is_safe_sso_redirect(next: &str) -> bool {
    let trimmed = next.trim();
    if trimmed.starts_with('/') && !trimmed.starts_with("//") {
        return true;
    }
    if let Some(rest) = trimmed.strip_prefix("https://") {
        let host = rest.split('/').next().unwrap_or("");
        return host == "faizal.uk" || host.ends_with(".faizal.uk");
    }
    false
}

/// Internal Nginx auth_request endpoint (GET /api/auth/verify-admin)
async fn verify_admin_session(auth: AuthenticatedUser) -> impl IntoResponse {
    if !auth.is_admin {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "success": false, "error": "Admin privileges required" })),
        )
            .into_response();
    }
    (
        StatusCode::OK,
        [("X-Nexus-User", auth.email)],
        Json(json!({ "success": true })),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
struct SsoLoginQuery {
    next: Option<String>,
}

/// Exchange a valid admin Bearer token for an HttpOnly .faizal.uk SSO cookie (POST /api/auth/sso-session)
async fn create_sso_session(
    auth: AuthenticatedUser,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    if !auth.is_admin {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "success": false, "error": "Admin privileges required" })),
        )
            .into_response();
    }

    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .unwrap_or("");

    if token.is_empty() {
        return (
            StatusCode::OK,
            Json(json!({ "success": true })),
        )
            .into_response();
    }

    (
        StatusCode::OK,
        [(axum::http::header::SET_COOKIE, build_auth_cookie(token))],
        Json(json!({ "success": true })),
    )
        .into_response()
}

fn url_encode_param(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Nexus SSO login redirect for Nginx-gated admin panels (GET /api/auth/sso-login)
async fn sso_login_page(
    crate::auth::oidc::OptionalAuth(auth_user): crate::auth::oidc::OptionalAuth,
    axum::extract::Query(query): axum::extract::Query<SsoLoginQuery>,
) -> impl IntoResponse {
    let next_url = query
        .next
        .as_deref()
        .filter(|u| is_safe_sso_redirect(u))
        .unwrap_or("https://admin.faizal.uk/")
        .to_string();

    if let Some(user) = auth_user {
        if user.is_admin {
            return axum::response::Redirect::to(&next_url).into_response();
        }
    }

    let dest = format!("https://auth.faizal.uk/?next={}", url_encode_param(&next_url));
    axum::response::Redirect::to(&dest).into_response()
}

/// Clear .faizal.uk SSO cookie and redirect to Nexus login (GET /api/auth/sso-logout)
async fn sso_logout(
    State(state): State<SharedState>,
    crate::auth::oidc::OptionalAuth(auth_user): crate::auth::oidc::OptionalAuth,
    axum::extract::Query(query): axum::extract::Query<SsoLoginQuery>,
) -> impl IntoResponse {
    if let Some(user) = auth_user {
        let conn = state.db.lock().await;
        let _ = conn.execute(
            "UPDATE users SET token_version = token_version + 1 WHERE id = ?1",
            params![user.user_id],
        );
    }

    let next_url = query
        .next
        .as_deref()
        .filter(|u| is_safe_sso_redirect(u))
        .unwrap_or("https://auth.faizal.uk/account")
        .to_string();

    let dest = format!("https://auth.faizal.uk/?logged_out=1&next={}", url_encode_param(&next_url));
    (
        [(
            axum::http::header::SET_COOKIE,
            format!("auth_token=; {}Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=0", cookie_domain_attr()),
        )],
        axum::response::Redirect::to(&dest),
    )
        .into_response()
}

fn auth_public_url() -> String {
    std::env::var("NEXUS_AUTH_PUBLIC_URL")
        .or_else(|_| std::env::var("NEXUS_PUBLIC_URL"))
        .unwrap_or_else(|_| "https://auth.faizal.uk".to_string())
        .trim_end_matches('/')
        .to_string()
}

fn cookie_domain_attr() -> String {
    let dom = std::env::var("NEXUS_COOKIE_DOMAIN").unwrap_or_else(|_| ".faizal.uk".to_string());
    if dom.trim().is_empty() {
        String::new()
    } else {
        format!("Domain={}; ", dom.trim())
    }
}

async fn get_public_keys(_state: State<SharedState>) -> impl IntoResponse {
    // Expose public metadata for fleet token verification
    let base = auth_public_url();
    Json(json!({
        "issuer": format!("{base}/api/auth"),
        "algorithms_supported": ["HS256"],
        "token_endpoint": format!("{base}/api/auth/login"),
        "userinfo_endpoint": format!("{base}/api/auth/me"),
        "jwks_uri": format!("{base}/api/auth/keys")
    }))
}

// ─── Passwordless: Magic Link & 6-Digit OTP ───────────────────────────────────

async fn request_magic_link(
    State(state): State<SharedState>,
    headers: HeaderMap,
    Json(payload): Json<MagicLinkRequest>,
) -> impl IntoResponse {
    let product_name = describe_client_product(&headers, None);
    let email = payload.email.trim().to_lowercase();
    let conn = state.db.lock().await;
    if payload.allow_create == Some(false) {
        let exists: bool = conn
            .query_row("SELECT 1 FROM users WHERE LOWER(email) = ?1", params![email], |_| Ok(true))
            .unwrap_or(false);
        if !exists {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({
                    "success": false,
                    "account_exists": false,
                    "error": "No Nexus account found for this email. Create an account first."
                })),
            );
        }
    }

    let raw_token = generate_random_token(32);
    let token_hash = sha256_hash(&raw_token);
    let code_id = format!("code_{}", uuid::Uuid::new_v4().simple());
    let expires_at = (Utc::now() + chrono::Duration::minutes(15)).to_rfc3339();

    drop(conn);

    if let Err(e) = crate::auth::codes::insert_code(
        &code_id,
        &email,
        &token_hash,
        "magic_link",
        None,
        &expires_at,
    )
    .await
    {
        error!("Failed to save magic link in sqld: {}", e);
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "success": false,
                "error": "Unable to create a sign-in link. Verification store unavailable."
            })),
        );
    }

    let verify_url = format!("{}/admin/auth/verify?token={}", auth_public_url(), raw_token);
    if let Err(e) = send_magic_link_email(
        &state.config,
        &state.db,
        &email,
        &verify_url,
        &product_name,
    )
    .await
    {
        error!("Failed to send magic link email: {}", e);
        if let Err(cleanup_error) = crate::auth::codes::delete_unused_by_id(&code_id, "magic_link").await {
            error!("Failed to remove undelivered magic link from sqld: {}", cleanup_error);
        }
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({
                "success": false,
                "error": "Unable to deliver the sign-in link. Please try again."
            })),
        );
    }

    (
        StatusCode::OK,
        Json(json!({
            "success": true,
            "message": "If an account exists, a magic link has been sent to your email."
        })),
    )
}

#[derive(Debug, Deserialize)]
pub struct MagicLinkVerifyQuery {
    pub token: String,
}

async fn verify_magic_link(
    State(state): State<SharedState>,
    Query(query): Query<MagicLinkVerifyQuery>,
) -> impl IntoResponse {
    let token_hash = sha256_hash(query.token.trim());

    let code_check = match crate::auth::codes::find_by_hash(&token_hash, "magic_link").await {
        Ok(res) => res,
        Err(e) => {
            error!("Failed to read magic link from sqld: {}", e);
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "success": false, "error": "Verification store unavailable" })),
            )
                .into_response();
        }
    };

    let (email, expires_at_str, used_at) = match code_check {
        Some(res) => res,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "Invalid or expired magic link" })),
            )
                .into_response();
        }
    };

    if used_at.is_some() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "This magic link has already been used" })),
        ).into_response();
    }

    if let Ok(exp) = chrono::DateTime::parse_from_rfc3339(&expires_at_str) {
        if exp < Utc::now() {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "Magic link has expired" })),
            ).into_response();
        }
    }

    // Mark as used in sqld
    if let Err(e) = crate::auth::codes::mark_used_by_hash(&token_hash).await {
        error!("Failed to mark magic link used in sqld: {}", e);
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "success": false, "error": "Verification store unavailable" })),
        )
            .into_response();
    }

    // Look up or auto-create user
    let conn = state.db.lock().await;
    let user = get_or_create_user_by_email(&conn, &email);
    record_auth_event(&conn, &user.id, "sign_in", "success", Some("Magic link"));
    let jwt_secret = state.jwt_signing_secret();
    let token = issue_user_session(&user, None, jwt_secret).ok();

    auth_json_response(token, PublicUserProfile::from(&user))
}

async fn send_otp(
    State(state): State<SharedState>,
    headers: HeaderMap,
    Json(payload): Json<OtpSendRequest>,
) -> impl IntoResponse {
    let product_name = describe_client_product(&headers, None);
    let email = payload.email.trim().to_lowercase();
    let conn = state.db.lock().await;
    if payload.allow_create == Some(false) {
        let exists: bool = conn
            .query_row("SELECT 1 FROM users WHERE LOWER(email) = ?1", params![email], |_| Ok(true))
            .unwrap_or(false);
        if !exists {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({
                    "success": false,
                    "account_exists": false,
                    "error": "No Nexus account found for this email. Create an account first."
                })),
            );
        }
    }

    let otp_code = generate_otp_code();
    let code_hash = sha256_hash(&otp_code);
    let code_id = format!("otp_{}", uuid::Uuid::new_v4().simple());
    let expires_at = (Utc::now() + chrono::Duration::minutes(10)).to_rfc3339();
    drop(conn);

    if let Err(e) = crate::auth::codes::replace_pending_otp(
        &code_id,
        &email,
        &code_hash,
        &expires_at,
    )
    .await
    {
        error!("Failed to save OTP verification code in sqld: {}", e);
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "success": false,
                "error": "Unable to create a verification code. Verification store unavailable."
            })),
        );
    }

    if let Err(e) = send_otp_email(
        &state.config,
        &state.db,
        &email,
        &otp_code,
        &product_name,
    )
    .await
    {
        error!("Failed to send OTP verification email: {}", e);
        if let Err(cleanup_error) = crate::auth::codes::delete_unused_by_id(&code_id, "otp").await {
            error!("Failed to remove undelivered OTP verification code from sqld: {}", cleanup_error);
        }
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({
                "success": false,
                "error": "Unable to deliver the verification code. Please try again."
            })),
        );
    }

    (
        StatusCode::OK,
        Json(json!({
            "success": true,
            "message": "A 6-digit verification code is being delivered to your email."
        })),
    )
}

async fn verify_otp(
    State(state): State<SharedState>,
    Json(payload): Json<OtpVerifyRequest>,
) -> impl IntoResponse {
    let email = payload.email.trim().to_lowercase();
    let code_hash = sha256_hash(payload.code.trim());

    let otp_row = match crate::auth::codes::find_latest_pending_otp(&email).await {
        Ok(res) => res,
        Err(e) => {
            error!("Failed to read OTP verification code from sqld: {}", e);
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "success": false, "error": "Verification store unavailable" })),
            )
                .into_response();
        }
    };

    let (code_id, expires_at_str, attempts) = match otp_row {
        Some(res) => res,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "No pending verification code found" })),
            )
                .into_response();
        }
    };

    if attempts >= 5 {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({ "success": false, "error": "Too many failed attempts. Please request a new code." })),
        ).into_response();
    }

    if let Ok(exp) = chrono::DateTime::parse_from_rfc3339(&expires_at_str) {
        if exp < Utc::now() {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "Verification code has expired" })),
            ).into_response();
        }
    }

    // Verify hash match in sqld
    let match_exists = match crate::auth::codes::otp_hash_matches(&code_id, &code_hash).await {
        Ok(m) => m,
        Err(e) => {
            error!("Failed to verify OTP hash in sqld: {}", e);
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "success": false, "error": "Verification store unavailable" })),
            )
                .into_response();
        }
    };

    if !match_exists {
        if let Err(e) = crate::auth::codes::increment_attempts(&code_id).await {
            error!("Failed to increment OTP attempts in sqld: {}", e);
        }
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": "Invalid 6-digit code" })),
        ).into_response();
    }

    // Mark as used in sqld
    if let Err(e) = crate::auth::codes::mark_used_by_id(&code_id).await {
        error!("Failed to mark OTP code used in sqld: {}", e);
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "success": false, "error": "Verification store unavailable" })),
        )
            .into_response();
    }

    let conn = state.db.lock().await;
    let user = get_or_create_user_by_email(&conn, &email);
    record_auth_event(&conn, &user.id, "sign_in", "success", Some("Email OTP"));
    let device_id = if let Some(dname) = payload.device_name {
        let dev_id = format!("dev_{}", uuid::Uuid::new_v4().simple());
        let _ = conn.execute(
            r#"
            INSERT OR REPLACE INTO user_devices (id, user_id, device_name, device_type, client_app)
            VALUES (?1, ?2, ?3, 'web', 'nexus-suite')
            "#,
            params![dev_id, user.id, dname],
        );
        Some(dev_id)
    } else {
        None
    };

    let jwt_secret = state.jwt_signing_secret();
    let token = issue_user_session(&user, device_id.clone(), jwt_secret).ok();

    let mut profile = PublicUserProfile::from(&user);
    profile.active_device_id = device_id;

    auth_json_response(token, profile)
}

// ─── Password Reset & Security Questions ──────────────────────────────────────

async fn request_password_reset(
    State(state): State<SharedState>,
    headers: HeaderMap,
    Json(payload): Json<PasswordResetRequest>,
) -> impl IntoResponse {
    let product_name = describe_client_product(&headers, None);
    let email = payload.email.trim().to_lowercase();
    let conn = state.db.lock().await;

    let user_exists: bool = conn
        .query_row("SELECT 1 FROM users WHERE LOWER(email) = ?1", params![email], |_| Ok(true))
        .unwrap_or(false);

    drop(conn);
    if user_exists {
        let raw_token = generate_random_token(32);
        let token_hash = sha256_hash(&raw_token);
        let code_id = format!("reset_{}", uuid::Uuid::new_v4().simple());
        let expires_at = (Utc::now() + chrono::Duration::hours(1)).to_rfc3339();

        if let Err(e) = crate::auth::codes::insert_code(
            &code_id,
            &email,
            &token_hash,
            "password_reset",
            None,
            &expires_at,
        )
        .await
        {
            error!("Failed to save password reset token in sqld: {}", e);
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({
                    "success": false,
                    "error": "Verification store unavailable"
                })),
            );
        }

        let reset_url = format!("{}/admin/auth/reset?token={}", auth_public_url(), raw_token);

        // Also generate a single-use 15m Magic Link for Spotify-style immediate sign-in
        let magic_raw_token = generate_random_token(32);
        let magic_token_hash = sha256_hash(&magic_raw_token);
        let magic_code_id = format!("code_{}", uuid::Uuid::new_v4().simple());
        let magic_expires_at = (Utc::now() + chrono::Duration::minutes(15)).to_rfc3339();
        if let Err(e) = crate::auth::codes::insert_code(
            &magic_code_id,
            &email,
            &magic_token_hash,
            "magic_link",
            None,
            &magic_expires_at,
        )
        .await
        {
            error!("Failed to save reset magic link in sqld: {}", e);
        }
        let magic_login_url = format!("{}/admin/auth/verify?token={}", auth_public_url(), magic_raw_token);

        let config = state.config.clone();
        let db = state.db.clone();
        let recipient = email.clone();
        tokio::spawn(async move {
            if let Err(e) = send_reset_password_email(
                &config,
                &db,
                &recipient,
                &reset_url,
                &magic_login_url,
                &product_name,
            )
            .await
            {
                error!("Failed to send password reset email: {}", e);
            }
        });
    }

    (
        StatusCode::OK,
        Json(json!({
            "success": true,
            "message": "If an account exists, we sent an instant login and password reset link to your email."
        })),
    )
}

async fn confirm_password_reset(
    State(state): State<SharedState>,
    Json(payload): Json<PasswordResetConfirmRequest>,
) -> impl IntoResponse {
    if payload.new_password.len() < 8 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "New password must be at least 8 characters long" })),
        ).into_response();
    }

    let token_hash = sha256_hash(payload.token.trim());

    let code_row = match crate::auth::codes::find_by_hash(&token_hash, "password_reset").await {
        Ok(res) => res,
        Err(e) => {
            error!("Failed to read password reset token from sqld: {}", e);
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "success": false, "error": "Verification store unavailable" })),
            )
                .into_response();
        }
    };

    let (email, expires_at_str, used_at) = match code_row {
        Some(res) => res,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "Invalid or expired reset token" })),
            )
                .into_response();
        }
    };

    if used_at.is_some() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "Reset token has already been used" })),
        ).into_response();
    }

    if let Ok(exp) = chrono::DateTime::parse_from_rfc3339(&expires_at_str) {
        if exp < Utc::now() {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "Reset token has expired" })),
            ).into_response();
        }
    }

    let new_hash = match hash_password(&payload.new_password) {
        Ok(h) => h,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "success": false, "error": e }))).into_response(),
    };

    if let Err(e) = crate::auth::codes::mark_used_by_hash(&token_hash).await {
        error!("Failed to mark password reset token used in sqld: {}", e);
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "success": false, "error": "Verification store unavailable" })),
        )
            .into_response();
    }
    let conn = state.db.lock().await;
    let _ = conn.execute(
        "UPDATE users SET password_hash = ?1, token_version = token_version + 1 WHERE LOWER(email) = ?2",
        params![new_hash, email],
    );
    drop(conn);
    if crate::turso::is_configured() {
        let _ = crate::turso::execute(
            "UPDATE users SET password_hash = ?1, token_version = token_version + 1 WHERE LOWER(email) = ?2",
            vec![crate::turso::arg_text(&new_hash), crate::turso::arg_text(&email)],
        )
        .await;
    }

    (
        StatusCode::OK,
        Json(json!({ "success": true, "message": "Password updated successfully. You can now log in." })),
    ).into_response()
}

async fn get_security_questions() -> impl IntoResponse {
    Json(json!({
        "success": true,
        "questions": STANDARD_SECURITY_QUESTIONS
    }))
}

async fn setup_security_question(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Json(payload): Json<SecurityQuestionSetupRequest>,
) -> impl IntoResponse {
    if !is_valid_question_key(&payload.question_key) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "Invalid security question key" })),
        ).into_response();
    }
    if payload.answer.trim().len() < 2 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "Answer is too short" })),
        ).into_response();
    }

    let answer_hash = match hash_security_answer(&payload.answer) {
        Ok(h) => h,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "success": false, "error": e }))).into_response(),
    };

    let conn = state.db.lock().await;
    let _ = conn.execute(
        "UPDATE users SET security_question = ?1, security_answer_hash = ?2 WHERE id = ?3",
        params![payload.question_key, answer_hash, auth.user_id],
    );

    (
        StatusCode::OK,
        Json(json!({ "success": true, "message": "Security question successfully configured." })),
    ).into_response()
}

async fn recover_with_security_question(
    State(state): State<SharedState>,
    Json(payload): Json<SecurityQuestionVerifyRequest>,
) -> impl IntoResponse {
    let identifier = payload.identifier.trim().to_lowercase();
    let conn = state.db.lock().await;

    let user_row = conn.query_row(
        r#"
        SELECT id, email, username, full_name, avatar_url, password_hash,
               security_question, security_answer_hash, role, status, token_version,
               created_at, updated_at, pin_hash
        FROM users
        WHERE LOWER(email) = ?1 OR LOWER(username) = ?1
        LIMIT 1
        "#,
        params![identifier],
        |row| {
            Ok(User {
                id: row.get(0)?,
                email: row.get(1)?,
                username: row.get(2)?,
                full_name: row.get(3)?,
                avatar_url: row.get(4)?,
                password_hash: row.get(5)?,
                security_question: row.get(6)?,
                security_answer_hash: row.get(7)?,
                role: row.get(8)?,
                status: row.get(9)?,
                token_version: row.get(10)?,
                created_at: row.get(11)?,
                updated_at: row.get(12)?,
                pin_hash: row.get(13)?,
            })
        },
    );

    let user = match user_row {
        Ok(u) => u,
        Err(_) => return (StatusCode::NOT_FOUND, Json(json!({ "success": false, "error": "Account not found" }))).into_response(),
    };

    let answer_hash = match &user.security_answer_hash {
        Some(h) => h,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "No security question set up on this account" })),
            ).into_response();
        }
    };

    if !verify_security_answer(&payload.answer, answer_hash) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": "Security answer is incorrect" })),
        ).into_response();
    }

    // If new password provided, update it immediately
    if let Some(new_pass) = payload.new_password {
        if new_pass.len() >= 8 {
            if let Ok(new_hash) = hash_password(&new_pass) {
                let _ = conn.execute(
                    "UPDATE users SET password_hash = ?1, token_version = token_version + 1 WHERE id = ?2",
                    params![new_hash, user.id],
                );
                if crate::turso::is_configured() {
                    let _ = crate::turso::execute(
                        "UPDATE users SET password_hash = ?1, token_version = token_version + 1 WHERE id = ?2",
                        vec![crate::turso::arg_text(&new_hash), crate::turso::arg_text(&user.id)],
                    )
                    .await;
                }
            }
        }
    }

    let jwt_secret = state.jwt_signing_secret();
    let token = issue_user_session(&user, None, jwt_secret).ok();

    auth_json_response(token, PublicUserProfile::from(&user))
}

// ─── Social OAuth Handlers ────────────────────────────────────────────────────

async fn google_auth(
    State(state): State<SharedState>,
    Json(payload): Json<GoogleAuthRequest>,
) -> impl IntoResponse {
    let id_token = match payload.credential {
        Some(t) => t,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "Missing Google ID token" })),
            ).into_response();
        }
    };

    let client = reqwest::Client::new();
    let expected_client_ids = [
        "540487611333-t0i54c3b0k07nuoaljkdr68otst89se5.apps.googleusercontent.com",
        "540487611333-2sknab3189vnh0f4dm6ftnsnddsl447f.apps.googleusercontent.com",
    ];

    let identity = match verify_google_id_token(&client, &id_token, &expected_client_ids).await {
        Ok(id) => id,
        Err(e) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "success": false, "error": e })),
            ).into_response();
        }
    };

    let conn = state.db.lock().await;
    let mut user = get_or_create_social_user(&conn, &identity);
    record_auth_event(&conn, &user.id, "sign_in", "success", Some("Google"));

    let device_id = if let Some(dname) = payload.device_name {
        let dev_id = format!("dev_{}", uuid::Uuid::new_v4().simple());
        let _ = conn.execute(
            r#"
            INSERT OR REPLACE INTO user_devices (id, user_id, device_name, device_type, client_app)
            VALUES (?1, ?2, ?3, 'web', 'nexus-suite')
            "#,
            params![dev_id, user.id, dname],
        );
        Some(dev_id)
    } else {
        None
    };
    drop(conn);

    // Sync id, token_version, role, and status from sqld so Google-issued JWTs match middleware checks across all VMs.
    if crate::turso::is_configured() {
        if let Ok(res) = crate::turso::execute(
            "SELECT id, token_version, role, status FROM users WHERE LOWER(email) = ?1 LIMIT 1",
            vec![crate::turso::arg_text(&user.email.to_lowercase())],
        )
        .await
        {
            if let Some(row) = crate::turso::rows_of(&res).into_iter().next() {
                if let Some(id) = crate::turso::cell_str(&row, 0) {
                    user.id = id;
                }
                if let Some(tv) = crate::turso::cell_i64(&row, 1) {
                    user.token_version = tv;
                }
                if let Some(r) = crate::turso::cell_str(&row, 2) {
                    user.role = r;
                }
                if let Some(s) = crate::turso::cell_str(&row, 3) {
                    user.status = s;
                }
            }
        }
    }

    let jwt_secret = state.jwt_signing_secret();
    let token = issue_user_session(&user, device_id.clone(), jwt_secret).ok();

    let mut profile = PublicUserProfile::from(&user);
    profile.active_device_id = device_id;

    auth_json_response(token, profile)
}

async fn meta_auth(
    State(state): State<SharedState>,
    Json(payload): Json<GoogleAuthRequest>, // Reuses credential field for access token
) -> impl IntoResponse {
    let access_token = match payload.credential {
        Some(t) => t,
        None => return (StatusCode::BAD_REQUEST, Json(json!({ "success": false, "error": "Missing Meta token" }))).into_response(),
    };

    let client = reqwest::Client::new();
    let identity = match verify_meta_access_token(&client, &access_token).await {
        Ok(id) => id,
        Err(e) => return (StatusCode::UNAUTHORIZED, Json(json!({ "success": false, "error": e }))).into_response(),
    };

    let conn = state.db.lock().await;
    let user = get_or_create_social_user(&conn, &identity);
    record_auth_event(&conn, &user.id, "sign_in", "success", Some("Meta"));

    let jwt_secret = state.jwt_signing_secret();
    let token = issue_user_session(&user, None, jwt_secret).ok();

    auth_json_response(token, PublicUserProfile::from(&user))
}

async fn x_auth(
    State(state): State<SharedState>,
    Json(payload): Json<GoogleAuthRequest>,
) -> impl IntoResponse {
    let access_token = match payload.credential {
        Some(t) => t,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "Missing X access token" })),
            ).into_response();
        }
    };

    let client = reqwest::Client::new();
    let identity = match verify_x_access_token(&client, &access_token).await {
        Ok(id) => id,
        Err(e) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "success": false, "error": e })),
            ).into_response();
        }
    };

    let conn = state.db.lock().await;
    let user = get_or_create_social_user(&conn, &identity);
    record_auth_event(&conn, &user.id, "sign_in", "success", Some("X"));

    let jwt_secret = state.jwt_signing_secret();
    let token = issue_user_session(&user, None, jwt_secret).ok();

    auth_json_response(token, PublicUserProfile::from(&user))
}

// ─── Central Synced 4-Digit PIN ───────────────────────────────────────────────

fn is_valid_pin(pin: &str) -> bool {
    let p = pin.trim();
    p.len() == 4 && p.chars().all(|c| c.is_ascii_digit())
}

async fn setup_pin(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Json(payload): Json<PinSetupRequest>,
) -> impl IntoResponse {
    let pin = payload.pin.trim();
    if !is_valid_pin(pin) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "PIN must be exactly 4 digits" })),
        );
    }

    let pin_hash = match hash_password(pin) {
        Ok(h) => h,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "success": false, "error": e })),
            );
        }
    };

    let conn = state.db.lock().await;
    let _ = conn.execute(
        "UPDATE users SET pin_hash = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![pin_hash, auth.user_id],
    );

    (
        StatusCode::OK,
        Json(json!({ "success": true, "has_pin": true, "message": "Central PIN saved" })),
    )
}

async fn verify_pin(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Json(payload): Json<PinVerifyRequest>,
) -> impl IntoResponse {
    let pin = payload.pin.trim();
    let conn = state.db.lock().await;
    let pin_hash_opt: Option<String> = conn
        .query_row(
            "SELECT pin_hash FROM users WHERE id = ?1",
            params![auth.user_id],
            |r| r.get(0),
        )
        .ok()
        .flatten();

    let Some(pin_hash) = pin_hash_opt else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "No central PIN is configured for this account" })),
        );
    };

    if verify_password(pin, &pin_hash) {
        (StatusCode::OK, Json(json!({ "success": true })))
    } else {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": "Incorrect PIN" })),
        )
    }
}

async fn update_pin(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Json(payload): Json<PinUpdateRequest>,
) -> impl IntoResponse {
    let mut conn = state.db.lock().await;
    let user_row = conn.query_row(
        "SELECT email, password_hash, security_answer_hash FROM users WHERE id = ?1",
        params![auth.user_id],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        },
    );

    let (email, password_hash_opt, sec_answer_hash_opt) = match user_row {
        Ok(r) => r,
        Err(_) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "success": false, "error": "User not found" })),
            );
        }
    };

    let mut verified = false;

    if let Some(pw) = payload.password.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(ref pw_hash) = password_hash_opt {
            if verify_password(pw, pw_hash) {
                verified = true;
            }
        }
    }

    if !verified {
        if let Some(ans) = payload.security_answer.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(ref ans_hash) = sec_answer_hash_opt {
                if verify_security_answer(ans, ans_hash) {
                    verified = true;
                }
            }
        }
    }

    if !verified {
        if let Some(code) = payload.otp_code.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let code_hash = sha256_hash(code);
            let email_lower = email.to_lowercase();
            drop(conn);
            match crate::auth::codes::find_pending_otp_by_hash(&email_lower, &code_hash).await {
                Ok(Some((code_id, expires_at_str))) => {
                    let not_expired = chrono::DateTime::parse_from_rfc3339(&expires_at_str)
                        .map(|exp| exp >= Utc::now())
                        .unwrap_or(true);
                    if not_expired {
                        if let Err(e) = crate::auth::codes::mark_used_by_id(&code_id).await {
                            error!("Failed to mark re-auth OTP used in sqld: {}", e);
                            return (
                                StatusCode::SERVICE_UNAVAILABLE,
                                Json(json!({
                                    "success": false,
                                    "error": "Verification store unavailable"
                                })),
                            );
                        }
                        verified = true;
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    error!("Failed to verify re-auth OTP in sqld: {}", e);
                    return (
                        StatusCode::SERVICE_UNAVAILABLE,
                        Json(json!({
                            "success": false,
                            "error": "Verification store unavailable"
                        })),
                    );
                }
            }
            conn = state.db.lock().await;
        }
    }

    if !verified {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "success": false,
                "error": "Re-authentication failed. Provide a valid password, 6-digit email OTP, or security answer."
            })),
        );
    }

    if payload.remove.unwrap_or(false) {
        let _ = conn.execute(
            "UPDATE users SET pin_hash = NULL, updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
            params![auth.user_id],
        );
        return (
            StatusCode::OK,
            Json(json!({ "success": true, "has_pin": false, "message": "Central PIN removed" })),
        );
    }

    let Some(new_pin) = payload.new_pin.as_deref().map(str::trim).filter(|p| is_valid_pin(p)) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "New PIN must be exactly 4 digits" })),
        );
    };

    let pin_hash = match hash_password(new_pin) {
        Ok(h) => h,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "success": false, "error": e })),
            );
        }
    };

    let _ = conn.execute(
        "UPDATE users SET pin_hash = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![pin_hash, auth.user_id],
    );

    (
        StatusCode::OK,
        Json(json!({ "success": true, "has_pin": true, "message": "Central PIN updated" })),
    )
}

async fn request_device_code(
    State(state): State<SharedState>,
    Json(_payload): Json<DeviceCodeRequest>,
) -> impl IntoResponse {
    let device_code = generate_random_token(32);
    let user_code = generate_user_code();
    let expires_in: u64 = 600; // 10 minutes
    let expires_at = (Utc::now() + chrono::Duration::seconds(expires_in as i64)).to_rfc3339();

    let conn = state.db.lock().await;
    let _ = conn.execute(
        r#"
        INSERT INTO device_codes (device_code, user_code, status, expires_at)
        VALUES (?1, ?2, 'pending', ?3)
        "#,
        params![device_code, user_code, expires_at],
    );

    (
        StatusCode::OK,
        Json(DeviceCodeResponse {
            device_code,
            user_code,
            verification_uri: format!("{}/auth/device", auth_public_url()),
            expires_in,
            interval: 5,
        }),
    )
}

async fn poll_device_token(
    State(state): State<SharedState>,
    Json(payload): Json<DeviceTokenPollRequest>,
) -> impl IntoResponse {
    let conn = state.db.lock().await;

    let row = conn.query_row(
        "SELECT user_id, status, expires_at FROM device_codes WHERE device_code = ?1",
        params![payload.device_code],
        |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
    );

    let (user_id_opt, status, expires_at_str) = match row {
        Ok(res) => res,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "invalid_grant", "error_description": "Unknown device code" })),
            );
        }
    };

    if let Ok(exp) = chrono::DateTime::parse_from_rfc3339(&expires_at_str) {
        if exp < Utc::now() {
            let _ = conn.execute("DELETE FROM device_codes WHERE device_code = ?1", params![payload.device_code]);
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "expired_token", "error_description": "Device authorization code expired" })),
            );
        }
    }

    if status == "pending" {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "authorization_pending", "error_description": "User has not approved yet" })),
        );
    }

    if status == "denied" {
        let _ = conn.execute("DELETE FROM device_codes WHERE device_code = ?1", params![payload.device_code]);
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "access_denied", "error_description": "User denied authorization" })),
        );
    }

    if status == "approved" {
        if let Some(uid) = user_id_opt {
            let user = conn.query_row(
                "SELECT id, email, username, full_name, avatar_url, password_hash, security_question, security_answer_hash, role, status, token_version, created_at, updated_at, pin_hash FROM users WHERE id = ?1",
                params![uid],
                |r| {
                    Ok(User {
                        id: r.get(0)?,
                        email: r.get(1)?,
                        username: r.get(2)?,
                        full_name: r.get(3)?,
                        avatar_url: r.get(4)?,
                        password_hash: r.get(5)?,
                        security_question: r.get(6)?,
                        security_answer_hash: r.get(7)?,
                        role: r.get(8)?,
                        status: r.get(9)?,
                        token_version: r.get(10)?,
                        created_at: r.get(11)?,
                        updated_at: r.get(12)?,
                        pin_hash: r.get(13)?,
                    })
                },
            );

            if let Ok(u) = user {
                let _ = conn.execute("DELETE FROM device_codes WHERE device_code = ?1", params![payload.device_code]);
                let jwt_secret = state.jwt_signing_secret();
                let token = issue_user_session(&u, Some("cli_device".to_string()), jwt_secret).ok();
                return (
                    StatusCode::OK,
                    Json(json!({
                        "success": true,
                        "token": token,
                        "user": PublicUserProfile::from(&u)
                    })),
                );
            }
        }
    }

    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": "server_error" })),
    )
}

async fn approve_device_code(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Json(payload): Json<DeviceApproveRequest>,
) -> impl IntoResponse {
    let normalized = normalize_user_code(&payload.user_code);
    let conn = state.db.lock().await;

    let res = conn.execute(
        r#"
        UPDATE device_codes
        SET status = 'approved', user_id = ?1
        WHERE user_code = ?2 AND status = 'pending' AND expires_at > CURRENT_TIMESTAMP
        "#,
        params![auth.user_id, normalized],
    );

    match res {
        Ok(rows) if rows > 0 => {
            info!("User {} approved CLI device code {}", auth.user_id, normalized);
            (
                StatusCode::OK,
                Json(json!({ "success": true, "message": "Device successfully authorized!" })),
            )
        }
        _ => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "Invalid or expired user code" })),
        ),
    }
}

// ─── Machine Personal Access Tokens (PATs) ────────────────────────────────────

async fn create_pat(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Json(payload): Json<CreatePatRequest>,
) -> impl IntoResponse {
    let (raw_token, prefix, token_hash) = generate_pat_token();
    let pat_id = format!("pat_{}", uuid::Uuid::new_v4().simple());
    let scopes_json = serde_json::to_string(&payload.scopes.unwrap_or_else(|| vec!["*".to_string()]))
        .unwrap_or_else(|_| "[\"*\"]".to_string());

    let expires_at = payload.expires_in_days.map(|days| {
        (Utc::now() + chrono::Duration::days(days)).to_rfc3339()
    });

    let encrypted_token: Option<String> = if auth.is_admin {
        crate::secrets::encrypt_pat_token(&raw_token, &state.jwt_secret).ok()
    } else {
        None
    };

    if crate::turso::is_configured() {
        let sql = "INSERT INTO api_tokens (id, user_id, name, token_prefix, token_hash, scopes, expires_at, encrypted_token) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)";
        let args = vec![
            crate::turso::arg_text(&pat_id),
            crate::turso::arg_text(&auth.user_id),
            crate::turso::arg_text(&payload.name),
            crate::turso::arg_text(&prefix),
            crate::turso::arg_text(&token_hash),
            crate::turso::arg_text(&scopes_json),
            crate::turso::arg_opt_text(expires_at.clone()),
            crate::turso::arg_opt_text(encrypted_token.clone()),
        ];
        return match crate::turso::execute(sql, args).await {
            Ok(_) => {
                // Best-effort local audit log (ignore read-only replica error)
                let conn = state.db.lock().await;
                record_auth_event(&conn, &auth.user_id, "access_token_created", "success", Some(&payload.name));
                (
                    StatusCode::CREATED,
                    Json(json!({
                        "success": true,
                        "token": raw_token,
                        "prefix": prefix,
                        "id": pat_id,
                        "name": payload.name,
                        "can_reveal": encrypted_token.is_some(),
                        "message": if auth.is_admin {
                            "Token created. You can copy it now or view it anytime from this account."
                        } else {
                            "Copy this token now! You will not be able to see it again."
                        }
                    })),
                )
            }
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "success": false, "error": e })),
            ),
        };
    }

    let conn = state.db.lock().await;
    let _ = conn.execute("ALTER TABLE api_tokens ADD COLUMN encrypted_token TEXT", []);
    let res = conn.execute(
        r#"
        INSERT INTO api_tokens (id, user_id, name, token_prefix, token_hash, scopes, expires_at, encrypted_token)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
        "#,
        params![pat_id, auth.user_id, payload.name, prefix, token_hash, scopes_json, expires_at, encrypted_token],
    );

    match res {
        Ok(_) => {
            record_auth_event(&conn, &auth.user_id, "access_token_created", "success", Some(&payload.name));
            (
                StatusCode::CREATED,
                Json(json!({
                    "success": true,
                    "token": raw_token,
                    "prefix": prefix,
                    "id": pat_id,
                    "name": payload.name,
                    "can_reveal": encrypted_token.is_some(),
                    "message": if auth.is_admin {
                        "Token created. You can copy it now or view it anytime from this account."
                    } else {
                        "Copy this token now! You will not be able to see it again."
                    }
                })),
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "error": e.to_string() })),
        ),
    }
}

async fn list_pats(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
) -> impl IntoResponse {
    if crate::turso::is_configured() {
        let sql = "SELECT id, name, token_prefix, scopes, last_used_at, expires_at, created_at, encrypted_token FROM api_tokens WHERE user_id = ?1 ORDER BY created_at DESC";
        return match crate::turso::execute(sql, vec![crate::turso::arg_text(&auth.user_id)]).await {
            Ok(res) => {
                let pats: Vec<_> = crate::turso::rows_of(&res)
                    .into_iter()
                    .map(|row| {
                        let has_enc = crate::turso::cell_str(&row, 7).is_some();
                        json!({
                            "id": crate::turso::cell_str(&row, 0).unwrap_or_default(),
                            "name": crate::turso::cell_str(&row, 1).unwrap_or_default(),
                            "prefix": crate::turso::cell_str(&row, 2).unwrap_or_default(),
                            "scopes": crate::turso::cell_str(&row, 3).unwrap_or_else(|| "[\"*\"]".into()),
                            "last_used_at": crate::turso::cell_str(&row, 4),
                            "expires_at": crate::turso::cell_str(&row, 5),
                            "created_at": crate::turso::cell_str(&row, 6).unwrap_or_default(),
                            "can_reveal": auth.is_admin && has_enc,
                        })
                    })
                    .collect();
                (StatusCode::OK, Json(json!({ "success": true, "tokens": pats })))
            }
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "success": false, "error": e }))),
        };
    }

    let conn = state.db.lock().await;
    let _ = conn.execute("ALTER TABLE api_tokens ADD COLUMN encrypted_token TEXT", []);
    let mut stmt = match conn.prepare(
        "SELECT id, name, token_prefix, scopes, last_used_at, expires_at, created_at, encrypted_token FROM api_tokens WHERE user_id = ?1 ORDER BY created_at DESC"
    ) {
        Ok(s) => s,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "success": false, "error": e.to_string() }))),
    };

    let pats = stmt
        .query_map(params![auth.user_id], |row| {
            let has_enc = row.get::<_, Option<String>>(7)?.is_some();
            Ok(json!({
                "id": row.get::<_, String>(0)?,
                "name": row.get::<_, String>(1)?,
                "prefix": row.get::<_, String>(2)?,
                "scopes": row.get::<_, String>(3)?,
                "last_used_at": row.get::<_, Option<String>>(4)?,
                "expires_at": row.get::<_, Option<String>>(5)?,
                "created_at": row.get::<_, String>(6)?,
                "can_reveal": auth.is_admin && has_enc,
            }))
        })
        .map(|rows| rows.filter_map(Result::ok).collect::<Vec<_>>())
        .unwrap_or_default();

    (StatusCode::OK, Json(json!({ "success": true, "tokens": pats })))
}

async fn reveal_pat(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if !auth.is_admin {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "success": false, "error": "Only admin accounts can re-view saved tokens" })),
        );
    }

    let encrypted_opt: Option<String> = if crate::turso::is_configured() {
        let sql = "SELECT encrypted_token FROM api_tokens WHERE id = ?1 AND user_id = ?2";
        match crate::turso::execute(
            sql,
            vec![crate::turso::arg_text(&id), crate::turso::arg_text(&auth.user_id)],
        )
        .await
        {
            Ok(res) => crate::turso::rows_of(&res)
                .into_iter()
                .next()
                .and_then(|row| crate::turso::cell_str(&row, 0)),
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "success": false, "error": e })),
                )
            }
        }
    } else {
        let conn = state.db.lock().await;
        let _ = conn.execute("ALTER TABLE api_tokens ADD COLUMN encrypted_token TEXT", []);
        conn.query_row(
            "SELECT encrypted_token FROM api_tokens WHERE id = ?1 AND user_id = ?2",
            params![id, auth.user_id],
            |row| row.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten()
    };

    let Some(ciphertext) = encrypted_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "success": false, "error": "Token cannot be revealed (created before admin reveal was enabled)" })),
        );
    };

    match crate::secrets::decrypt_pat_token(&ciphertext, &state.jwt_secret) {
        Ok(token) => (StatusCode::OK, Json(json!({ "success": true, "token": token }))),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "error": e })),
        ),
    }
}

async fn revoke_pat(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if crate::turso::is_configured() {
        let _ = crate::turso::execute(
            "DELETE FROM api_tokens WHERE id = ?1 AND user_id = ?2",
            vec![crate::turso::arg_text(&id), crate::turso::arg_text(&auth.user_id)],
        )
        .await;
        let conn = state.db.lock().await;
        record_auth_event(&conn, &auth.user_id, "access_token_revoked", "success", Some(&id));
        return (StatusCode::OK, Json(json!({ "success": true, "message": "Token revoked" })));
    }

    let conn = state.db.lock().await;
    let _ = conn.execute(
        "DELETE FROM api_tokens WHERE id = ?1 AND user_id = ?2",
        params![id, auth.user_id],
    );
    record_auth_event(&conn, &auth.user_id, "access_token_revoked", "success", Some(&id));

    (StatusCode::OK, Json(json!({ "success": true, "message": "Token revoked" })))
}

// ─── Helpers: User Upsert ─────────────────────────────────────────────────────

fn get_or_create_user_by_email(conn: &rusqlite::Connection, email: &str) -> User {
    let existing = conn.query_row(
        r#"
        SELECT id, email, username, full_name, avatar_url, password_hash,
               security_question, security_answer_hash, role, status, token_version,
               created_at, updated_at, pin_hash
        FROM users WHERE LOWER(email) = ?1 LIMIT 1
        "#,
        params![email],
        |r| {
            Ok(User {
                id: r.get(0)?,
                email: r.get(1)?,
                username: r.get(2)?,
                full_name: r.get(3)?,
                avatar_url: r.get(4)?,
                password_hash: r.get(5)?,
                security_question: r.get(6)?,
                security_answer_hash: r.get(7)?,
                role: r.get(8)?,
                status: r.get(9)?,
                token_version: r.get(10)?,
                created_at: r.get(11)?,
                updated_at: r.get(12)?,
                pin_hash: r.get(13)?,
            })
        },
    );

    if let Ok(u) = existing {
        return u;
    }

    let user_id = format!("usr_{}", uuid::Uuid::new_v4().simple());
    let default_name = email.split('@').next().unwrap_or("User").to_string();
    let existing_count: i64 = conn.query_row("SELECT COUNT(*) FROM users", [], |row| row.get(0)).unwrap_or(0);
    let role = if existing_count == 0 { "owner" } else { "admin" };

    let _ = conn.execute(
        "INSERT INTO users (id, email, full_name, role, status) VALUES (?1, ?2, ?3, ?4, 'active')",
        params![user_id, email, default_name, role],
    );

    User {
        id: user_id,
        email: email.to_string(),
        username: None,
        full_name: default_name,
        avatar_url: None,
        password_hash: None,
        pin_hash: None,
        security_question: None,
        security_answer_hash: None,
        role: role.to_string(),
        status: "active".to_string(),
        token_version: 1,
        created_at: Utc::now().to_rfc3339(),
        updated_at: Utc::now().to_rfc3339(),
    }
}

fn get_or_create_social_user(
    conn: &rusqlite::Connection,
    identity: &crate::auth::oauth::NormalizedOAuthIdentity,
) -> User {
    // Check if oauth account is already linked
    let linked = conn.query_row(
        r#"
        SELECT u.id, u.email, u.username, u.full_name, u.avatar_url, u.password_hash,
               u.security_question, u.security_answer_hash, u.role, u.status, u.token_version,
               u.created_at, u.updated_at, u.pin_hash
        FROM user_oauth_accounts oa
        JOIN users u ON u.id = oa.user_id
        WHERE oa.provider = ?1 AND oa.provider_user_id = ?2
        LIMIT 1
        "#,
        params![identity.provider, identity.provider_user_id],
        |r| {
            Ok(User {
                id: r.get(0)?,
                email: r.get(1)?,
                username: r.get(2)?,
                full_name: r.get(3)?,
                avatar_url: r.get(4)?,
                password_hash: r.get(5)?,
                security_question: r.get(6)?,
                security_answer_hash: r.get(7)?,
                role: r.get(8)?,
                status: r.get(9)?,
                token_version: r.get(10)?,
                created_at: r.get(11)?,
                updated_at: r.get(12)?,
                pin_hash: r.get(13)?,
            })
        },
    );

    if let Ok(u) = linked {
        return u;
    }

    // Otherwise check if a user with this email already exists
    let mut user = get_or_create_user_by_email(conn, &identity.email);

    // Update avatar if provided by social provider
    if user.avatar_url.is_none() && identity.avatar_url.is_some() {
        let _ = conn.execute(
            "UPDATE users SET avatar_url = ?1 WHERE id = ?2",
            params![identity.avatar_url, user.id],
        );
        user.avatar_url = identity.avatar_url.clone();
    }

    // Link social account
    let link_id = format!("oa_{}", uuid::Uuid::new_v4().simple());
    let _ = conn.execute(
        r#"
        INSERT OR IGNORE INTO user_oauth_accounts (id, user_id, provider, provider_user_id, provider_email, provider_picture)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6)
        "#,
        params![link_id, user.id, identity.provider, identity.provider_user_id, identity.email, identity.avatar_url],
    );

    user
}

// ─── Ecosystem Applications Governance ────────────────────────────────────────

async fn list_registered_apps(State(state): State<SharedState>) -> impl IntoResponse {
    let conn = state.db.lock().await;
    let mut stmt = match conn.prepare(
        r#"
        SELECT id, name, slug, description, allowed_redirect_uris, allowed_scopes,
               icon_url, is_first_party, is_enabled, created_at
        FROM auth_registered_apps
        ORDER BY is_first_party DESC, name ASC
        "#,
    ) {
        Ok(s) => s,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "success": false, "error": e.to_string() }))),
    };

    let apps = stmt
        .query_map([], |row| {
            let uris_raw: String = row.get(4)?;
            let scopes_raw: String = row.get(5)?;
            let allowed_redirect_uris = serde_json::from_str(&uris_raw).unwrap_or_default();
            let allowed_scopes = serde_json::from_str(&scopes_raw).unwrap_or_default();

            Ok(RegisteredApp {
                id: row.get(0)?,
                name: row.get(1)?,
                slug: row.get(2)?,
                description: row.get(3)?,
                allowed_redirect_uris,
                allowed_scopes,
                icon_url: row.get(6)?,
                is_first_party: row.get::<_, i64>(7)? != 0,
                is_enabled: row.get::<_, i64>(8)? != 0,
                created_at: row.get(9)?,
            })
        })
        .map(|rows| rows.filter_map(Result::ok).collect::<Vec<_>>())
        .unwrap_or_default();

    (StatusCode::OK, Json(json!({ "success": true, "apps": apps })))
}

async fn register_app(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Json(payload): Json<CreateAppRequest>,
) -> impl IntoResponse {
    if !auth.is_admin {
        return (StatusCode::FORBIDDEN, Json(json!({ "success": false, "error": "Admin required" })));
    }

    let app_id = format!("app_{}", uuid::Uuid::new_v4().simple());
    let raw_slug = payload.slug.unwrap_or_else(|| payload.name.to_lowercase().replace(' ', "-"));
    let slug: String = raw_slug.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    let uris_json = serde_json::to_string(&payload.allowed_redirect_uris.unwrap_or_default()).unwrap_or_else(|_| "[]".into());
    let scopes_json = serde_json::to_string(&payload.allowed_scopes.unwrap_or_else(|| vec!["profile:read".into()])).unwrap_or_else(|_| "[]".into());
    let is_first_party = if payload.is_first_party.unwrap_or(true) { 1 } else { 0 };

    let conn = state.db.lock().await;
    let res = conn.execute(
        r#"
        INSERT INTO auth_registered_apps (id, name, slug, description, allowed_redirect_uris, allowed_scopes, is_first_party, is_enabled)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1)
        "#,
        params![app_id, payload.name, slug, payload.description, uris_json, scopes_json, is_first_party],
    );

    match res {
        Ok(_) => {
            info!("Registered new ecosystem app: {} ({})", payload.name, slug);
            (StatusCode::CREATED, Json(json!({ "success": true, "id": app_id, "slug": slug })))
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "success": false, "error": e.to_string() }))),
    }
}

async fn update_registered_app(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Path(id): Path<String>,
    Json(payload): Json<UpdateAppRequest>,
) -> impl IntoResponse {
    if !auth.is_admin {
        return (StatusCode::FORBIDDEN, Json(json!({ "success": false, "error": "Admin required" })));
    }

    let conn = state.db.lock().await;
    let mut updates = Vec::new();

    if let Some(name) = &payload.name {
        let _ = conn.execute("UPDATE auth_registered_apps SET name = ?1 WHERE id = ?2", params![name, id]);
        updates.push("name");
    }
    if let Some(desc) = &payload.description {
        let _ = conn.execute("UPDATE auth_registered_apps SET description = ?1 WHERE id = ?2", params![desc, id]);
        updates.push("description");
    }
    if let Some(uris) = &payload.allowed_redirect_uris {
        let json_str = serde_json::to_string(uris).unwrap_or_else(|_| "[]".into());
        let _ = conn.execute("UPDATE auth_registered_apps SET allowed_redirect_uris = ?1 WHERE id = ?2", params![json_str, id]);
        updates.push("uris");
    }
    if let Some(scopes) = &payload.allowed_scopes {
        let json_str = serde_json::to_string(scopes).unwrap_or_else(|_| "[]".into());
        let _ = conn.execute("UPDATE auth_registered_apps SET allowed_scopes = ?1 WHERE id = ?2", params![json_str, id]);
        updates.push("scopes");
    }
    if let Some(is_enabled) = payload.is_enabled {
        let val = if is_enabled { 1 } else { 0 };
        let _ = conn.execute("UPDATE auth_registered_apps SET is_enabled = ?1 WHERE id = ?2", params![val, id]);
        updates.push("status");
    }

    let _ = conn.execute("UPDATE auth_registered_apps SET updated_at = CURRENT_TIMESTAMP WHERE id = ?1", params![id]);
    (StatusCode::OK, Json(json!({ "success": true, "updated_fields": updates })))
}

async fn delete_registered_app(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if !auth.is_admin {
        return (StatusCode::FORBIDDEN, Json(json!({ "success": false, "error": "Admin required" })));
    }

    let conn = state.db.lock().await;
    let _ = conn.execute("DELETE FROM auth_user_grants WHERE app_id = ?1", params![id]);
    let res = conn.execute("DELETE FROM auth_registered_apps WHERE id = ?1", params![id]);

    match res {
        Ok(rows) if rows > 0 => (StatusCode::OK, Json(json!({ "success": true, "message": "App deleted" }))),
        _ => (StatusCode::NOT_FOUND, Json(json!({ "success": false, "error": "App not found" }))),
    }
}

// ─── Connected Sessions & Devices Governance ─────────────────────────────────

async fn list_user_sessions(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
) -> impl IntoResponse {
    let conn = state.db.lock().await;
    let mut stmt = match conn.prepare(
        r#"
        SELECT id, device_name, device_type, client_app, ip_address, last_seen, created_at
        FROM user_devices
        WHERE user_id = ?1
        ORDER BY last_seen DESC
        "#,
    ) {
        Ok(s) => s,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "success": false, "error": e.to_string() }))),
    };

    let current_dev = auth.device_id.clone();
    let devices = stmt
        .query_map(params![auth.user_id], |row| {
            let id: String = row.get(0)?;
            let is_current = current_dev.as_ref().map(|d| d == &id).unwrap_or(false);

            Ok(ConnectedDeviceSession {
                id,
                device_name: row.get(1)?,
                device_type: row.get(2)?,
                client_app: row.get(3)?,
                ip_address: row.get(4)?,
                last_seen: row.get(5)?,
                created_at: row.get(6)?,
                is_current,
            })
        })
        .map(|rows| rows.filter_map(Result::ok).collect::<Vec<_>>())
        .unwrap_or_default();

    (StatusCode::OK, Json(json!({ "success": true, "sessions": devices })))
}

async fn revoke_user_session(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Path(device_id): Path<String>,
) -> impl IntoResponse {
    let conn = state.db.lock().await;
    let _ = conn.execute(
        "DELETE FROM refresh_tokens WHERE device_id = ?1 AND user_id = ?2",
        params![device_id, auth.user_id],
    );
    let res = conn.execute(
        "DELETE FROM user_devices WHERE id = ?1 AND user_id = ?2",
        params![device_id, auth.user_id],
    );

    match res {
        Ok(rows) if rows > 0 => {
            record_auth_event(&conn, &auth.user_id, "device_session_revoked", "success", Some(&device_id));
            (StatusCode::OK, Json(json!({ "success": true, "message": "Device session terminated" })))
        }
        _ => (StatusCode::NOT_FOUND, Json(json!({ "success": false, "error": "Session not found" }))),
    }
}

async fn revoke_all_sessions(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
) -> impl IntoResponse {
    let conn = state.db.lock().await;
    // Invalidate refresh tokens
    let _ = conn.execute(
        "DELETE FROM refresh_tokens WHERE user_id = ?1",
        params![auth.user_id],
    );
    // Remove all devices except current
    if let Some(cur) = &auth.device_id {
        let _ = conn.execute(
            "DELETE FROM user_devices WHERE user_id = ?1 AND id != ?2",
            params![auth.user_id, cur],
        );
    } else {
        let _ = conn.execute(
            "DELETE FROM user_devices WHERE user_id = ?1",
            params![auth.user_id],
        );
    }
    record_auth_event(&conn, &auth.user_id, "other_sessions_revoked", "success", None);
    // Bump token version to instantly revoke all other active JWTs
    let _ = conn.execute(
        "UPDATE users SET token_version = token_version + 1 WHERE id = ?1",
        params![auth.user_id],
    );

    (StatusCode::OK, Json(json!({ "success": true, "message": "All other sessions signed out" })))
}

// ─── Connected App Grants & Delegated Permissions ─────────────────────────────

#[derive(Debug, Deserialize, Default)]
struct GrantAppRequest {
    scopes: Option<Vec<String>>,
}

pub fn upsert_user_app_grant(
    conn: &rusqlite::Connection,
    user_id: &str,
    app_id: &str,
    scopes: &[String],
) -> Result<(), rusqlite::Error> {
    let grant_id = format!("grt_{}", uuid::Uuid::new_v4().simple());
    let normalized_scopes: Vec<String> = if scopes.is_empty() {
        vec!["profile:read".to_string()]
    } else {
        scopes.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
    };
    let scopes_json = serde_json::to_string(&normalized_scopes)
        .unwrap_or_else(|_| "[\"profile:read\"]".to_string());

    conn.execute(
        r#"
        INSERT INTO auth_user_grants (id, user_id, app_id, granted_scopes, is_revoked, last_used_at)
        VALUES (?1, ?2, ?3, ?4, 0, CURRENT_TIMESTAMP)
        ON CONFLICT(user_id, app_id) DO UPDATE SET
            granted_scopes = excluded.granted_scopes,
            is_revoked = 0,
            last_used_at = CURRENT_TIMESTAMP
        "#,
        params![grant_id, user_id, app_id, scopes_json],
    )?;
    Ok(())
}

async fn list_user_grants(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
) -> impl IntoResponse {
    let conn = state.db.lock().await;
    let mut stmt = match conn.prepare(
        r#"
        SELECT g.id, g.app_id, a.name, a.slug, a.description, a.is_first_party,
               g.granted_scopes, g.created_at, g.last_used_at
        FROM auth_user_grants g
        JOIN auth_registered_apps a ON a.id = g.app_id
        WHERE g.user_id = ?1 AND g.is_revoked = 0
        ORDER BY g.last_used_at DESC
        "#,
    ) {
        Ok(s) => s,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "success": false, "error": e.to_string() }))),
    };

    let grants = stmt
        .query_map(params![auth.user_id], |row| {
            let scopes_raw: String = row.get(6)?;
            let granted_scopes = serde_json::from_str(&scopes_raw).unwrap_or_default();

            Ok(UserAppGrantItem {
                id: row.get(0)?,
                app_id: row.get(1)?,
                app_name: row.get(2)?,
                app_slug: row.get(3)?,
                description: row.get(4)?,
                is_first_party: row.get::<_, i64>(5)? != 0,
                granted_scopes,
                created_at: row.get(7)?,
                last_used_at: row.get(8)?,
            })
        })
        .map(|rows| rows.filter_map(Result::ok).collect::<Vec<_>>())
        .unwrap_or_default();

    (StatusCode::OK, Json(json!({ "success": true, "grants": grants })))
}

async fn grant_user_app(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Path(app_id): Path<String>,
    payload: Option<Json<GrantAppRequest>>,
) -> impl IntoResponse {
    let conn = state.db.lock().await;
    let app_row: Result<(String, String, String, i64), _> = conn.query_row(
        "SELECT id, name, allowed_scopes, is_enabled FROM auth_registered_apps WHERE id = ?1 OR slug = ?1 LIMIT 1",
        params![app_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    );

    let (resolved_id, app_name, allowed_scopes_raw, is_enabled) = match app_row {
        Ok(r) => r,
        Err(_) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "success": false, "error": "Application not found" })),
            );
        }
    };

    if is_enabled == 0 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "Application is currently disabled" })),
        );
    }

    let allowed_scopes: Vec<String> = serde_json::from_str(&allowed_scopes_raw).unwrap_or_default();
    let requested = payload.and_then(|Json(body)| body.scopes).unwrap_or_default();
    let allows_all = allowed_scopes.iter().any(|s| s == "*");

    let granted_scopes: Vec<String> = if requested.is_empty() {
        if allowed_scopes.is_empty() {
            vec!["profile:read".to_string()]
        } else {
            allowed_scopes
        }
    } else if allows_all {
        requested
    } else {
        requested
            .into_iter()
            .filter(|s| allowed_scopes.iter().any(|a| a == s))
            .collect()
    };

    if let Err(e) = upsert_user_app_grant(&conn, &auth.user_id, &resolved_id, &granted_scopes) {
        error!("Failed to upsert app grant for {} -> {}: {}", auth.user_id, resolved_id, e);
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "error": "Failed to save app authorization" })),
        );
    }

    record_auth_event(
        &conn,
        &auth.user_id,
        "app_access_granted",
        "success",
        Some(&app_name),
    );

    (
        StatusCode::OK,
        Json(json!({
            "success": true,
            "app_id": resolved_id,
            "granted_scopes": granted_scopes,
            "message": format!("Authorized {}", app_name)
        })),
    )
}

async fn revoke_user_grant(
    State(state): State<SharedState>,
    auth: AuthenticatedUser,
    Path(app_id): Path<String>,
) -> impl IntoResponse {
    let conn = state.db.lock().await;
    let _ = conn.execute(
        "UPDATE auth_user_grants SET is_revoked = 1 WHERE user_id = ?1 AND app_id = ?2",
        params![auth.user_id, app_id],
    );
    record_auth_event(&conn, &auth.user_id, "app_access_revoked", "success", Some(&app_id));

    (StatusCode::OK, Json(json!({ "success": true, "message": "App access revoked" })))
}
