use crate::models::{AccessLogItem, BanIpRequest, BannedIpItem, ChangePinRequest, VerifyPinRequest};
use crate::state::SharedState;
use axum::{
    extract::{ConnectInfo, Path, State},
    http::HeaderMap,
    response::IntoResponse,
    Json,
};
use rusqlite::params;
use std::net::SocketAddr;
use tracing::{info, warn};

async fn fetch_effective_pin(state: &SharedState) -> String {
    if crate::turso::is_configured() {
        if let Ok(res) = crate::turso::execute(
            "SELECT value FROM settings WHERE key = 'admin_pin' AND length(value) = 4",
            vec![],
        )
        .await
        {
            if let Some(pin) = crate::turso::rows_of(&res)
                .into_iter()
                .next()
                .and_then(|row| crate::turso::cell_str(&row, 0))
            {
                return pin;
            }
        }
    }

    let conn = state.db.lock().await;
    conn.query_row(
        "SELECT value FROM settings WHERE key = 'admin_pin' AND length(value) = 4",
        [],
        |row| row.get(0),
    )
    .unwrap_or_else(|_| state.config.admin_pin.clone())
}

pub async fn get_access_logs(State(state): State<SharedState>) -> impl IntoResponse {
    if crate::turso::is_configured() {
        if let Ok(res) = crate::turso::execute(
            "SELECT id, ip, status, timestamp FROM access_logs ORDER BY timestamp DESC LIMIT 50",
            vec![],
        )
        .await
        {
            let logs = crate::turso::rows_of(&res)
                .into_iter()
                .map(|row| AccessLogItem {
                    id: crate::turso::cell_i64(&row, 0).unwrap_or_default(),
                    ip: crate::turso::cell_str(&row, 1),
                    status: crate::turso::cell_str(&row, 2),
                    timestamp: crate::turso::cell_str(&row, 3),
                })
                .collect::<Vec<_>>();
            return Json(serde_json::json!({
                "success": true,
                "logs": logs
            }));
        }
    }

    let conn = state.db.lock().await;
    let mut stmt = match conn.prepare(
        "SELECT id, ip, status, timestamp FROM access_logs ORDER BY timestamp DESC LIMIT 50",
    ) {
        Ok(s) => s,
        Err(e) => {
            return Json(serde_json::json!({ "success": false, "error": e.to_string(), "logs": [] }))
        }
    };

    let logs = stmt
        .query_map([], |row| {
            Ok(AccessLogItem {
                id: row.get(0)?,
                ip: row.get(1)?,
                status: row.get(2)?,
                timestamp: row.get(3)?,
            })
        })
        .map(|rows| rows.filter_map(Result::ok).collect::<Vec<_>>())
        .unwrap_or_default();

    Json(serde_json::json!({
        "success": true,
        "logs": logs
    }))
}

pub async fn get_banned_ips(State(state): State<SharedState>) -> impl IntoResponse {
    if crate::turso::is_configured() {
        if let Ok(res) =
            crate::turso::execute("SELECT ip, reason, timestamp FROM banned_ips", vec![]).await
        {
            let ips = crate::turso::rows_of(&res)
                .into_iter()
                .map(|row| BannedIpItem {
                    ip: crate::turso::cell_str(&row, 0).unwrap_or_default(),
                    reason: crate::turso::cell_str(&row, 1),
                    timestamp: crate::turso::cell_str(&row, 2),
                })
                .collect::<Vec<_>>();
            return Json(serde_json::json!({
                "success": true,
                "ips": ips
            }));
        }
    }

    let conn = state.db.lock().await;
    let mut stmt = match conn.prepare("SELECT ip, reason, timestamp FROM banned_ips") {
        Ok(s) => s,
        Err(e) => {
            return Json(serde_json::json!({ "success": false, "error": e.to_string(), "ips": [] }))
        }
    };

    let ips = stmt
        .query_map([], |row| {
            Ok(BannedIpItem {
                ip: row.get(0)?,
                reason: row.get(1)?,
                timestamp: row.get(2)?,
            })
        })
        .map(|rows| rows.filter_map(Result::ok).collect::<Vec<_>>())
        .unwrap_or_default();

    Json(serde_json::json!({
        "success": true,
        "ips": ips
    }))
}

pub async fn ban_ip(
    State(state): State<SharedState>,
    Json(payload): Json<BanIpRequest>,
) -> impl IntoResponse {
    let mut wrote_sqld = false;
    if crate::turso::is_configured() {
        match crate::turso::execute(
            "INSERT OR REPLACE INTO banned_ips (ip, reason) VALUES (?1, ?2)",
            vec![
                crate::turso::arg_text(&payload.ip),
                crate::turso::arg_opt_text(payload.reason.clone()),
            ],
        )
        .await
        {
            Ok(_) => wrote_sqld = true,
            Err(e) => warn!("sqld ban_ip failed: {e}"),
        }
    }

    let conn = state.db.lock().await;
    match conn.execute(
        "INSERT OR REPLACE INTO banned_ips (ip, reason) VALUES (?1, ?2)",
        params![payload.ip, payload.reason],
    ) {
        Ok(_) => Json(serde_json::json!({ "success": true })),
        Err(_) if wrote_sqld => Json(serde_json::json!({ "success": true })),
        Err(e) => Json(serde_json::json!({ "success": false, "error": e.to_string() })),
    }
}

pub async fn unban_ip(
    State(state): State<SharedState>,
    Path(ip): Path<String>,
) -> impl IntoResponse {
    if crate::turso::is_configured() {
        let _ = crate::turso::execute(
            "DELETE FROM banned_ips WHERE ip = ?1",
            vec![crate::turso::arg_text(&ip)],
        )
        .await;
    }

    let conn = state.db.lock().await;
    match conn.execute("DELETE FROM banned_ips WHERE ip = ?1", params![ip]) {
        Ok(_) => Json(serde_json::json!({ "success": true })),
        Err(e) => Json(serde_json::json!({ "success": false, "error": e.to_string() })),
    }
}

pub async fn verify_pin(
    State(state): State<SharedState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(payload): Json<VerifyPinRequest>,
) -> impl IntoResponse {
    let ip = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').next().unwrap_or(s).trim().to_string())
        .unwrap_or_else(|| addr.ip().to_string());

    let effective_pin = fetch_effective_pin(&state).await;
    let is_valid = payload.pin.trim() == effective_pin;
    let status_str = if is_valid { "SUCCESS" } else { "FAILURE" };

    info!("PIN verification from {} - {}", ip, status_str);

    if crate::turso::is_configured() {
        let _ = crate::turso::execute(
            "INSERT INTO access_logs (ip, status) VALUES (?1, ?2)",
            vec![crate::turso::arg_text(&ip), crate::turso::arg_text(status_str)],
        )
        .await;
    }

    let conn = state.db.lock().await;
    let _ = conn.execute(
        "INSERT INTO access_logs (ip, status) VALUES (?1, ?2)",
        params![ip, status_str],
    );

    Json(serde_json::json!({ "success": is_valid }))
}

pub async fn change_pin(
    State(state): State<SharedState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(payload): Json<ChangePinRequest>,
) -> impl IntoResponse {
    let ip = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').next().unwrap_or(s).trim().to_string())
        .unwrap_or_else(|| addr.ip().to_string());

    let effective_pin = fetch_effective_pin(&state).await;

    if payload.current_pin.trim() != effective_pin {
        info!("Failed PIN change attempt from {} - incorrect current PIN", ip);
        return (
            axum::http::StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "success": false,
                "error": "Current 4-digit PIN is incorrect."
            })),
        );
    }

    let new_pin = payload.new_pin.trim();
    if new_pin.len() != 4 || !new_pin.chars().all(|c| c.is_ascii_digit()) {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "success": false,
                "error": "New PIN must be exactly 4 numeric digits."
            })),
        );
    }

    let mut wrote_sqld = false;
    if crate::turso::is_configured() {
        if crate::turso::execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('admin_pin', ?1)",
            vec![crate::turso::arg_text(new_pin)],
        )
        .await
        .is_ok()
        {
            wrote_sqld = true;
            let _ = crate::turso::execute(
                "INSERT INTO access_logs (ip, status) VALUES (?1, 'PIN_CHANGED')",
                vec![crate::turso::arg_text(&ip)],
            )
            .await;
        }
    }

    let conn = state.db.lock().await;
    match conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES ('admin_pin', ?1)",
        params![new_pin],
    ) {
        Ok(_) => {
            info!("Admin PIN successfully changed from {}", ip);
            let _ = conn.execute(
                "INSERT INTO access_logs (ip, status) VALUES (?1, 'PIN_CHANGED')",
                params![ip],
            );
            (
                axum::http::StatusCode::OK,
                Json(serde_json::json!({
                    "success": true,
                    "message": "Admin PIN updated successfully."
                })),
            )
        }
        Err(_) if wrote_sqld => (
            axum::http::StatusCode::OK,
            Json(serde_json::json!({
                "success": true,
                "message": "Admin PIN updated successfully."
            })),
        ),
        Err(e) => (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "success": false,
                "error": format!("Database error: {}", e)
            })),
        ),
    }
}
