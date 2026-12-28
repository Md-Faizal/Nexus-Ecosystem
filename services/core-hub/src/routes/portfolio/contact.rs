use crate::mailer::send_contact_notification;
use crate::models::{ApiResponse, SaveMessageRequest};
use crate::state::SharedState;
use axum::{
    extract::{ConnectInfo, State},
    http::HeaderMap,
    response::IntoResponse,
    Json,
};
use rusqlite::params;
use std::net::SocketAddr;
use tracing::{error, warn};

pub async fn save_message(
    State(state): State<SharedState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(payload): Json<SaveMessageRequest>,
) -> impl IntoResponse {
    if payload.name.trim().is_empty()
        || payload.email.trim().is_empty()
        || payload.subject.trim().is_empty()
        || payload.message.trim().is_empty()
    {
        return Json(ApiResponse::<()>::err("All fields are required."));
    }

    let ip = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').next().unwrap_or(s).trim().to_string())
        .unwrap_or_else(|| addr.ip().to_string());

    let (name, email, subject, content) = (
        payload.name.clone(),
        payload.email.clone(),
        payload.subject.clone(),
        payload.message.clone(),
    );

    let mut wrote_sqld = false;
    if crate::turso::is_configured() {
        match crate::turso::execute(
            "INSERT INTO messages (name, email, subject, message, ip_address) VALUES (?1, ?2, ?3, ?4, ?5)",
            vec![
                crate::turso::arg_text(&name),
                crate::turso::arg_text(&email),
                crate::turso::arg_text(&subject),
                crate::turso::arg_text(&content),
                crate::turso::arg_text(&ip),
            ],
        )
        .await
        {
            Ok(_) => wrote_sqld = true,
            Err(e) => warn!("sqld insert message failed, falling back to local SQLite: {e}"),
        }
    }

    let insert_result = {
        let conn = state.db.lock().await;
        conn.execute(
            "INSERT INTO messages (name, email, subject, message, ip_address) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![name, email, subject, content, ip],
        )
    };

    if !wrote_sqld {
        if let Err(e) = insert_result {
            error!("Error inserting contact message: {}", e);
            return Json(ApiResponse::<()>::err("Database error"));
        }
    }

    let state_clone = state.clone();
    let ip_clone = ip.clone();
    tokio::spawn(async move {
        send_contact_notification(
            &state_clone.config,
            &state_clone.db,
            &name,
            &email,
            &subject,
            &content,
            &ip_clone,
        )
        .await;
    });

    Json(ApiResponse::ok(()))
}

pub async fn get_messages(State(state): State<SharedState>) -> impl IntoResponse {
    if crate::turso::is_configured() {
        if let Ok(res) = crate::turso::execute(
            "SELECT id, name, email, subject, message, ip_address, created_at FROM messages ORDER BY created_at DESC",
            vec![],
        )
        .await
        {
            let messages = crate::turso::rows_of(&res)
                .into_iter()
                .map(|row| {
                    serde_json::json!({
                        "id": crate::turso::cell_i64(&row, 0).unwrap_or_default(),
                        "name": crate::turso::cell_str(&row, 1).unwrap_or_default(),
                        "email": crate::turso::cell_str(&row, 2).unwrap_or_default(),
                        "subject": crate::turso::cell_str(&row, 3).unwrap_or_default(),
                        "message": crate::turso::cell_str(&row, 4).unwrap_or_default(),
                        "ip_address": crate::turso::cell_str(&row, 5),
                        "created_at": crate::turso::cell_str(&row, 6),
                    })
                })
                .collect::<Vec<_>>();
            return Json(serde_json::json!({
                "success": true,
                "messages": messages
            }));
        }
    }

    let conn = state.db.lock().await;
    let mut stmt = match conn.prepare(
        "SELECT id, name, email, subject, message, ip_address, created_at FROM messages ORDER BY created_at DESC",
    ) {
        Ok(s) => s,
        Err(e) => return Json(serde_json::json!({ "success": false, "error": e.to_string() })),
    };

    let messages = stmt
        .query_map([], |row| {
            Ok(serde_json::json!({
                "id": row.get::<_, i64>(0)?,
                "name": row.get::<_, String>(1)?,
                "email": row.get::<_, String>(2)?,
                "subject": row.get::<_, String>(3)?,
                "message": row.get::<_, String>(4)?,
                "ip_address": row.get::<_, Option<String>>(5)?,
                "created_at": row.get::<_, Option<String>>(6)?,
            }))
        })
        .map(|rows| rows.filter_map(Result::ok).collect::<Vec<_>>())
        .unwrap_or_default();

    Json(serde_json::json!({
        "success": true,
        "messages": messages
    }))
}

pub async fn delete_message(
    State(state): State<SharedState>,
    axum::extract::Path(id): axum::extract::Path<i64>,
) -> impl IntoResponse {
    if crate::turso::is_configured() {
        let _ = crate::turso::execute(
            "DELETE FROM messages WHERE id = ?1",
            vec![serde_json::json!({ "type": "integer", "value": id.to_string() })],
        )
        .await;
    }

    let conn = state.db.lock().await;
    match conn.execute("DELETE FROM messages WHERE id = ?1", params![id]) {
        Ok(_) => Json(serde_json::json!({ "success": true })),
        Err(e) => Json(serde_json::json!({ "success": false, "error": e.to_string() })),
    }
}
