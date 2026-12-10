use crate::models::{SettingItem, UpdateSettingRequest};
use crate::state::SharedState;
use axum::{extract::State, response::IntoResponse, Json};
use rusqlite::params;
use tracing::info;

fn is_sensitive_setting(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k.contains("password") || k.contains("secret") || k.contains("key") || k.contains("token") || k.contains("pin")
}

pub async fn get_settings(
    State(state): State<SharedState>,
) -> impl IntoResponse {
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
    info!(
        "Updating setting: {} = {}",
        payload.key,
        if is_sensitive_setting(&payload.key) {
            "********"
        } else {
            &payload.value
        }
    );

    let conn = state.db.lock().await;
    match conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
        params![payload.key, payload.value],
    ) {
        Ok(_) => Json(serde_json::json!({ "success": true })),
        Err(e) => Json(serde_json::json!({ "success": false, "error": e.to_string() })),
    }
}

pub async fn get_maintenance_status(
    State(state): State<SharedState>,
) -> impl IntoResponse {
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

pub async fn get_theme_config(
    State(state): State<SharedState>,
) -> impl IntoResponse {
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
