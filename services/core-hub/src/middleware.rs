use crate::db::{is_ip_banned, track_visitor};
use crate::state::SharedState;
use axum::{
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use std::net::SocketAddr;

pub fn extract_client_ip(headers: &HeaderMap, addr: &SocketAddr) -> String {
    if let Some(forwarded) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        if let Some(first) = forwarded.split(',').next() {
            let trimmed = first.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    addr.ip().to_string()
}


pub async fn ip_blacklist_middleware(
    State(state): State<SharedState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    req: Request,
    next: Next,
) -> Response {
    let ip = extract_client_ip(req.headers(), &addr);

    if is_ip_banned(&state.db, &ip).await {
        return (StatusCode::FORBIDDEN, "Your IP is banned.").into_response();
    }

    // Auto visitor tracking for page views (GET, non-API, non-asset)
    if req.method() == axum::http::Method::GET {
        let path = req.uri().path();
        if !path.starts_with("/api") && !path.contains('.') {
            let ua = req
                .headers()
                .get("user-agent")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let db = state.db.clone();
            let ip_clone = ip.clone();
            let path_clone = path.to_string();
            tokio::spawn(async move {
                track_visitor(&db, &ip_clone, &ua, &path_clone).await;
            });
        }
    }

    next.run(req).await
}

fn admin_credential(req: &Request, allow_legacy: bool) -> String {
    let auth_header = req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(|s| {
            let trimmed = s.trim();
            if let Some(stripped) = trimmed.strip_prefix("Bearer ") {
                stripped.trim().to_string()
            } else {
                trimmed.to_string()
            }
        });

    let cookie_token = req
        .headers()
        .get("cookie")
        .and_then(|v| v.to_str().ok())
        .and_then(|cookie_str| {
            cookie_str.split(';').find_map(|s| {
                let mut parts = s.trim().splitn(2, '=');
                let name = parts.next()?.trim();
                let val = parts.next()?.trim();
                if name == "auth_token" && !val.is_empty() {
                    Some(val.to_string())
                } else {
                    None
                }
            })
        });

    let token = auth_header.or(cookie_token);
    if !allow_legacy {
        return token.unwrap_or_default();
    }

    token
        .or_else(|| {
            req.headers()
                .get("x-admin-pin")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.trim().to_string())
        })
        .or_else(|| {
            req.uri().query().and_then(|q| {
                q.split('&')
                    .find(|pair| pair.starts_with("pin="))
                    .map(|pair| pair.trim_start_matches("pin=").to_string())
            })
        })
        .unwrap_or_default()
}

fn open_separate_auth_db() -> Option<rusqlite::Connection> {
    let path = std::env::var("NEXUS_AUTH_DB_PATH").ok()?;
    let trimmed = path.trim();
    if trimmed.is_empty() || !std::path::Path::new(trimmed).exists() {
        return None;
    }
    rusqlite::Connection::open(trimmed).ok()
}

async fn is_admin_credential_valid(state: &SharedState, raw_token: &str, allow_pin: bool) -> bool {
    if allow_pin && !raw_token.is_empty() && raw_token == state.config.admin_pin {
        return true;
    }

    if raw_token.starts_with("nex_live_") {
        let token_hash = crate::auth::crypto::sha256_hash(raw_token);

        if crate::turso::is_configured() {
            let sql = "SELECT 1 FROM api_tokens t JOIN users u ON u.id = t.user_id WHERE t.token_hash = ?1 AND u.status = 'active' AND (u.role = 'owner' OR u.role = 'admin') AND (t.expires_at IS NULL OR t.expires_at > CURRENT_TIMESTAMP)";
            if let Ok(res) = crate::turso::execute(sql, vec![crate::turso::arg_text(&token_hash)]).await {
                if !crate::turso::rows_of(&res).is_empty() {
                    let _ = crate::turso::execute(
                        "UPDATE api_tokens SET last_used_at = CURRENT_TIMESTAMP WHERE token_hash = ?1",
                        vec![crate::turso::arg_text(&token_hash)],
                    )
                    .await;
                    return true;
                }
            }
        }

        if let Some(auth_conn) = open_separate_auth_db() {
            let is_valid: bool = auth_conn
                .query_row(
                    r#"
                    SELECT 1 FROM api_tokens t
                    JOIN users u ON u.id = t.user_id
                    WHERE t.token_hash = ?1
                      AND u.status = 'active'
                      AND (u.role = 'owner' OR u.role = 'admin')
                      AND (t.expires_at IS NULL OR t.expires_at > CURRENT_TIMESTAMP)
                    "#,
                    rusqlite::params![token_hash],
                    |_| Ok(true),
                )
                .unwrap_or(false);
            if is_valid {
                let _ = auth_conn.execute(
                    "UPDATE api_tokens SET last_used_at = CURRENT_TIMESTAMP WHERE token_hash = ?1",
                    rusqlite::params![token_hash],
                );
                return true;
            }
        }

        let conn = state.db.lock().await;
        let is_valid: bool = conn
            .query_row(
                r#"
                SELECT 1 FROM api_tokens t
                JOIN users u ON u.id = t.user_id
                WHERE t.token_hash = ?1
                  AND u.status = 'active'
                  AND (u.role = 'owner' OR u.role = 'admin')
                  AND (t.expires_at IS NULL OR t.expires_at > CURRENT_TIMESTAMP)
                "#,
                rusqlite::params![token_hash],
                |_| Ok(true),
            )
            .unwrap_or(false);

        if is_valid {
            let _ = conn.execute(
                "UPDATE api_tokens SET last_used_at = CURRENT_TIMESTAMP WHERE token_hash = ?1",
                rusqlite::params![token_hash],
            );
            return true;
        }
    }

    if let Ok(claims) = state.verify_jwt_claims(raw_token) {
        if let Some(auth_conn) = open_separate_auth_db() {
            let ok = auth_conn
                .query_row(
                    "SELECT 1 FROM users WHERE id = ?1 AND status = 'active' AND token_version = ?2 AND (role = 'owner' OR role = 'admin')",
                    rusqlite::params![claims.sub, claims.token_version],
                    |_| Ok(true),
                )
                .unwrap_or(false);
            if ok {
                return true;
            }
        }
        let conn = state.db.lock().await;
        return conn
            .query_row(
                "SELECT 1 FROM users WHERE id = ?1 AND status = 'active' AND token_version = ?2 AND (role = 'owner' OR role = 'admin')",
                rusqlite::params![claims.sub, claims.token_version],
                |_| Ok(true),
            )
            .unwrap_or(false);
    }

    false
}

fn unauthorized_admin_response() -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "success": false,
            "error": "Unauthorized. Valid Nexus session token or active admin credential required."
        })),
    )
        .into_response()
}

pub async fn require_admin_middleware(
    State(state): State<SharedState>,
    req: Request,
    next: Next,
) -> Response {
    let raw_token = admin_credential(&req, true);
    if is_admin_credential_valid(&state, &raw_token, true).await {
        return next.run(req).await;
    }
    unauthorized_admin_response()
}

pub async fn require_admin_session_middleware(
    State(state): State<SharedState>,
    req: Request,
    next: Next,
) -> Response {
    let raw_token = admin_credential(&req, false);
    if is_admin_credential_valid(&state, &raw_token, false).await {
        return next.run(req).await;
    }
    unauthorized_admin_response()
}

/// Per-IP sliding-window rate limiter for auth, PIN, and visitor/contact write endpoints.
pub async fn rate_limit_middleware(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    req: Request,
    next: Next,
) -> Response {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};
    use tokio::sync::Mutex;

    static BUCKETS: OnceLock<Mutex<HashMap<String, (u32, Instant)>>> = OnceLock::new();
    let path = req.uri().path();
    let is_limited_route = path.starts_with("/api/auth/")
        || path == "/api/verify-pin"
        || path == "/api/track-visit"
        || path == "/save-message";

    if !is_limited_route {
        return next.run(req).await;
    }

    let max_reqs: u32 = std::env::var("RATE_LIMIT_MAX")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    let window_secs: u64 = std::env::var("RATE_LIMIT_WINDOW_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);

    let ip = extract_client_ip(req.headers(), &addr);
    let buckets = BUCKETS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = buckets.lock().await;
    let now = Instant::now();
    if map.len() > 20_000 {
        map.retain(|_, (_, ts)| now.duration_since(*ts) < Duration::from_secs(window_secs));
    }

    let entry = map.entry(ip).or_insert((0, now));
    if now.duration_since(entry.1) >= Duration::from_secs(window_secs) {
        *entry = (1, now);
    } else if entry.0 >= max_reqs {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [("retry-after", window_secs.to_string())],
            Json(serde_json::json!({
                "success": false,
                "error": "Rate limit exceeded. Please retry shortly."
            })),
        )
            .into_response();
    } else {
        entry.0 += 1;
    }
    drop(map);

    next.run(req).await
}

/// Transparently forwards mutating DB writes to the dynamically elected Quorum Leader
/// when this node is acting as a follower in a multi-ingress deployment.
pub async fn leader_write_forward_middleware(
    State(state): State<SharedState>,
    req: Request,
    next: Next,
) -> Response {
    let method = req.method().clone();
    let is_mutating = method == axum::http::Method::POST
        || method == axum::http::Method::PUT
        || method == axum::http::Method::DELETE;

    if !is_mutating || req.headers().contains_key("x-nexus-forwarded") {
        return next.run(req).await;
    }

    let path = req.uri().path().to_string();
    if path.starts_with("/api/mesh/ws")
        || path.starts_with("/api/quorum/")
        || path.starts_with("/api/auth/internal/")
    {
        return next.run(req).await;
    }

    if let Some(incoming_term) = req
        .headers()
        .get("x-nexus-term")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
    {
        let current = state
            .quorum
            .current_term
            .load(std::sync::atomic::Ordering::SeqCst);
        if incoming_term > current {
            state
                .quorum
                .current_term
                .store(incoming_term, std::sync::atomic::Ordering::SeqCst);
            let mut leases = state.quorum.leases.write().await;
            if let Some(local) = leases.get("cluster_leader") {
                if local.leader_id == state.config.node_name && local.term < incoming_term {
                    leases.remove("cluster_leader");
                }
            }
        }
    }

    let leader_opt = crate::quorum::active_leader(&state, "cluster_leader").await;

    if let Some(leader) = leader_opt {
        if !node_id_matches(&state.config.node_name, &leader.leader_id) {
            if let Some((_, leader_url)) = state
                .config
                .peer_endpoints
                .iter()
                .find(|(id, _)| node_id_matches(id, &leader.leader_id))
            {
                let pq = req
                    .uri()
                    .path_and_query()
                    .map(|p| p.as_str())
                    .unwrap_or(&path);
                let target_url = format!("{}{}", leader_url.trim_end_matches('/'), pq);
                let headers_copy = req.headers().clone();
                if let Ok(body_bytes) = axum::body::to_bytes(req.into_body(), 16 * 1024 * 1024).await {
                    let client = reqwest::Client::builder()
                        .timeout(std::time::Duration::from_secs(30))
                        .build();
                    if let Ok(cli) = client {
                        let mut fwd = cli
                            .request(method, target_url)
                            .header("x-nexus-forwarded", "1")
                            .header("x-nexus-term", leader.term.to_string())
                            .body(body_bytes);
                        for (k, v) in headers_copy.iter() {
                            if k != "host" && k != "content-length" {
                                fwd = fwd.header(k, v);
                            }
                        }
                        if let Ok(resp) = fwd.send().await {
                            let status = StatusCode::from_u16(resp.status().as_u16())
                                .unwrap_or(StatusCode::BAD_GATEWAY);
                            let content_type = resp
                                .headers()
                                .get(reqwest::header::CONTENT_TYPE)
                                .and_then(|v| v.to_str().ok())
                                .map(str::to_string);
                            let resp_bytes = resp.bytes().await.unwrap_or_default();
                            return match content_type {
                                Some(ct) => (
                                    status,
                                    [(axum::http::header::CONTENT_TYPE, ct)],
                                    resp_bytes,
                                )
                                    .into_response(),
                                None => (status, resp_bytes).into_response(),
                            };
                        }
                    }
                }
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(serde_json::json!({
                        "success": false,
                        "error": "Failed to forward write to elected Quorum Leader"
                    })),
                )
                    .into_response();
            }
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({
                    "success": false,
                    "error": format!(
                        "Quorum leader '{}' is active but missing from PEER_ENDPOINTS; refusing local write to prevent split-brain",
                        leader.leader_id
                    )
                })),
            )
                .into_response();
        }
    }

    next.run(req).await
}

/// Matches a configured short node name (e.g. `"macos"`) against either an exact
/// leader ID or a runtime node ID of the form `"<os>-<node_name>-<hash>"`
/// (e.g. `"linux-macos-d5f7ea7a"`).
fn node_id_matches(name: &str, leader_id: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    let l = leader_id.trim().to_ascii_lowercase();
    if n.is_empty() || l.is_empty() {
        return false;
    }
    if n == l {
        return true;
    }
    for prefix in ["linux-", "macos-", "windows-"] {
        if let Some(rest) = l.strip_prefix(prefix) {
            if rest == n || rest.starts_with(&format!("{n}-")) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::node_id_matches;

    #[test]
    fn matches_exact_and_prefixed_leader_ids() {
        assert!(node_id_matches("macos", "macos"));
        assert!(node_id_matches("macos", "linux-macos-d5f7ea7a"));
        assert!(node_id_matches("container-of-souls", "linux-container-of-souls-8aba82b4"));
        assert!(node_id_matches("prometheus", "linux-prometheus-21727930"));
        assert!(!node_id_matches("macos", "linux-prometheus-21727930"));
        assert!(!node_id_matches("mac", "linux-macos-d5f7ea7a"));
    }
}
