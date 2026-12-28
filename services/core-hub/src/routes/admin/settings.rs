use crate::models::{SettingItem, UpdateSettingRequest};
use crate::state::SharedState;
use axum::{
    extract::State,
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
use rusqlite::params;
use serde::Deserialize;
use tracing::{error, info, warn};

fn is_sensitive_setting(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k.contains("password")
        || k.contains("secret")
        || k.contains("key")
        || k.contains("token")
        || k.contains("pin")
}

pub async fn get_settings(State(state): State<SharedState>) -> impl IntoResponse {
    if crate::turso::is_configured() {
        if let Ok(res) = crate::turso::execute("SELECT key, value FROM settings", vec![]).await {
            let settings = crate::turso::rows_of(&res)
                .into_iter()
                .map(|row| {
                    let key = crate::turso::cell_str(&row, 0).unwrap_or_default();
                    let raw_val = crate::turso::cell_str(&row, 1).unwrap_or_default();
                    let value = if is_sensitive_setting(&key) && !raw_val.is_empty() {
                        "********".to_string()
                    } else {
                        raw_val
                    };
                    SettingItem { key, value }
                })
                .collect::<Vec<_>>();
            return Json(serde_json::json!({
                "success": true,
                "settings": settings
            }));
        }
    }

    let conn = state.db.lock().await;
    let mut stmt = match conn.prepare("SELECT key, value FROM settings") {
        Ok(s) => s,
        Err(e) => return Json(serde_json::json!({ "success": false, "error": e.to_string() })),
    };

    let settings = stmt
        .query_map([], |row| {
            let key: String = row.get(0)?;
            let raw_val: String = row.get(1)?;
            let value = if is_sensitive_setting(&key) && !raw_val.is_empty() {
                "********".to_string()
            } else {
                raw_val
            };
            Ok(SettingItem { key, value })
        })
        .map(|rows| rows.filter_map(Result::ok).collect::<Vec<_>>())
        .unwrap_or_default();

    Json(serde_json::json!({
        "success": true,
        "settings": settings
    }))
}

pub async fn update_setting(
    State(state): State<SharedState>,
    Json(payload): Json<UpdateSettingRequest>,
) -> impl IntoResponse {
    if payload.key.eq_ignore_ascii_case("resend_api_key")
        || payload.key.eq_ignore_ascii_case("resend_api_key_encrypted")
    {
        return Json(serde_json::json!({
            "success": false,
            "error": "Use the dedicated Resend API key control"
        }));
    }

    info!(
        "Updating setting: {} = {}",
        payload.key,
        if is_sensitive_setting(&payload.key) {
            "********"
        } else {
            &payload.value
        }
    );

    let mut wrote_sqld = false;
    if crate::turso::is_configured() {
        match crate::turso::execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            vec![
                crate::turso::arg_text(&payload.key),
                crate::turso::arg_text(&payload.value),
            ],
        )
        .await
        {
            Ok(_) => wrote_sqld = true,
            Err(e) => warn!("sqld update_setting failed, falling back to local SQLite: {e}"),
        }
    }

    let conn = state.db.lock().await;
    match conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
        params![payload.key, payload.value],
    ) {
        Ok(_) => Json(serde_json::json!({ "success": true })),
        Err(_) if wrote_sqld => Json(serde_json::json!({ "success": true })),
        Err(e) => Json(serde_json::json!({ "success": false, "error": e.to_string() })),
    }
}

#[derive(Deserialize)]
pub struct ResendApiKeyUpdateRequest {
    api_key: String,
}

pub async fn update_resend_api_key(
    State(state): State<SharedState>,
    Json(payload): Json<ResendApiKeyUpdateRequest>,
) -> impl IntoResponse {
    let api_key = payload.api_key.trim();
    if !api_key.starts_with("re_")
        || !(10..=512).contains(&api_key.len())
        || api_key.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return (
            StatusCode::BAD_REQUEST,
            [(header::CACHE_CONTROL, "no-store")],
            Json(serde_json::json!({
                "success": false,
                "error": "Resend API key format is invalid"
            })),
        )
            .into_response();
    }

    let encrypted_key = match crate::secrets::encrypt_resend_api_key(api_key) {
        Ok(value) => value,
        Err(reason) => {
            error!("Resend API key update unavailable: {}", reason);
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                [(header::CACHE_CONTROL, "no-store")],
                Json(serde_json::json!({
                    "success": false,
                    "error": "Resend key encryption is not configured"
                })),
            )
                .into_response();
        }
    };

    if crate::turso::is_configured() {
        let _ = crate::turso::execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('resend_api_key_encrypted', ?1)",
            vec![crate::turso::arg_text(&encrypted_key)],
        )
        .await;
        let _ = crate::turso::execute(
            "DELETE FROM settings WHERE key = 'resend_api_key'",
            vec![],
        )
        .await;
    }

    let mut conn = state.db.lock().await;
    let result = (|| {
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('resend_api_key_encrypted', ?1)",
            params![encrypted_key],
        )?;
        tx.execute("DELETE FROM settings WHERE key = 'resend_api_key'", [])?;
        tx.commit()
    })();

    match result {
        Ok(_) => (
            StatusCode::OK,
            [(header::CACHE_CONTROL, "no-store")],
            Json(serde_json::json!({
                "success": true,
                "configured": true,
                "source": "encrypted_admin_override"
            })),
        )
            .into_response(),
        Err(e) => {
            error!("Failed to persist encrypted Resend API key: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                [(header::CACHE_CONTROL, "no-store")],
                Json(serde_json::json!({
                    "success": false,
                    "error": "Failed to save Resend API key"
                })),
            )
                .into_response()
        }
    }
}

pub async fn get_maintenance_status(State(state): State<SharedState>) -> impl IntoResponse {
    if crate::turso::is_configured() {
        if let Ok(res) = crate::turso::execute(
            "SELECT value FROM settings WHERE key = 'maintenance_mode'",
            vec![],
        )
        .await
        {
            let is_maintenance = crate::turso::rows_of(&res)
                .into_iter()
                .next()
                .and_then(|row| crate::turso::cell_str(&row, 0))
                .map(|v| v == "true")
                .unwrap_or(false);
            return Json(serde_json::json!({ "maintenance": is_maintenance }));
        }
    }

    let conn = state.db.lock().await;
    let val: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'maintenance_mode'",
            [],
            |r| r.get(0),
        )
        .ok();

    let is_maintenance = val.map(|v| v == "true").unwrap_or(false);
    Json(serde_json::json!({ "maintenance": is_maintenance }))
}

pub async fn get_theme_config(State(state): State<SharedState>) -> impl IntoResponse {
    if crate::turso::is_configured() {
        if let Ok(res) = crate::turso::execute(
            "SELECT value FROM settings WHERE key = 'site_theme'",
            vec![],
        )
        .await
        {
            let theme = crate::turso::rows_of(&res)
                .into_iter()
                .next()
                .and_then(|row| crate::turso::cell_str(&row, 0))
                .unwrap_or_else(|| "classic".into());
            return Json(serde_json::json!({ "theme": theme }));
        }
    }

    let conn = state.db.lock().await;
    let val: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'site_theme'",
            [],
            |r| r.get(0),
        )
        .ok();

    let theme = val.unwrap_or_else(|| "classic".into());
    Json(serde_json::json!({ "theme": theme }))
}
