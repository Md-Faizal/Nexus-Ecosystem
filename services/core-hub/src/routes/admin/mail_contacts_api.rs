//! Ecosystem Mail Contact Book backed by `sqld` (`crate::turso`) with local SQLite fallback.
//!
//! Auto-records every incoming email sender seen by the auto-responder and allows
//! admins to view, edit, delete, tag, and set per-contact auto-reply overrides
//! (`auto` | `always` | `never`).

use crate::db::DbPool;
use crate::state::SharedState;
use crate::turso;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tokio::sync::OnceCell;
use tracing::error;

static CONTACTS_SCHEMA_READY: OnceCell<()> = OnceCell::const_new();

/// Canonical check for automated / system / DMARC / bounce senders.
pub fn is_automated_sender(sender: &str) -> bool {
    let lower = sender.trim().to_lowercase();
    if lower.is_empty() {
        return true;
    }

    const PATTERNS: &[&str] = &[
        "noreply",
        "no-reply",
        "no_reply",
        "donotreply",
        "do-not-reply",
        "mailer-daemon",
        "postmaster",
        "bounce",
        "bounces",
        "dmarc",
        "rua",
        "ruf",
        "notifications",
        "notification",
        "cron",
        "reports",
        "alerts",
        "alert",
        "autoreply",
        "auto-reply",
        "automated",
        "daemon",
        "undelivered",
        "newsletter",
        "feedback",
        "abuse",
        "security@",
        "system@",
    ];

    if PATTERNS.iter().any(|p| lower.contains(p)) {
        return true;
    }

    const DOMAINS: &[&str] = &[
        "@stalwart.email",
        "stalwart.email",
        "dmarc-reports.cloudflare.net",
    ];
    DOMAINS.iter().any(|d| lower.ends_with(d) || lower.contains(d))
}

fn normalize_mode(mode: &str) -> &'static str {
    match mode.trim().to_lowercase().as_str() {
        "always" => "always",
        "never" | "block" | "blocked" | "off" => "never",
        _ => "auto",
    }
}

async fn ensure_sqld_schema() {
    if !turso::is_configured() {
        return;
    }
    let _ = CONTACTS_SCHEMA_READY
        .get_or_try_init(|| async {
            turso::execute(
                r#"
                CREATE TABLE IF NOT EXISTS mail_contacts (
                    email TEXT PRIMARY KEY,
                    name TEXT NOT NULL DEFAULT '',
                    notes TEXT NOT NULL DEFAULT '',
                    tags TEXT NOT NULL DEFAULT '',
                    auto_reply_mode TEXT NOT NULL DEFAULT 'auto',
                    is_system INTEGER NOT NULL DEFAULT 0,
                    received_count INTEGER NOT NULL DEFAULT 0,
                    replied_count INTEGER NOT NULL DEFAULT 0,
                    last_subject TEXT NOT NULL DEFAULT '',
                    last_seen_at TEXT,
                    last_replied_at TEXT,
                    created_at TEXT DEFAULT CURRENT_TIMESTAMP,
                    updated_at TEXT DEFAULT CURRENT_TIMESTAMP
                )
                "#,
                vec![],
            )
            .await
            .map(|_| ())
        })
        .await;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailContact {
    pub email: String,
    pub name: String,
    pub notes: String,
    pub tags: String,
    pub auto_reply_mode: String,
    pub is_system: bool,
    pub received_count: i64,
    pub replied_count: i64,
    pub last_subject: String,
    pub last_seen_at: Option<String>,
    pub last_replied_at: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

/// Fetches the per-contact `auto_reply_mode` override (`auto` | `always` | `never`).
pub async fn get_contact_reply_mode(db: &DbPool, email: &str) -> Option<String> {
    let email_lower = email.trim().to_lowercase();
    if email_lower.is_empty() {
        return None;
    }
    ensure_sqld_schema().await;
    if turso::is_configured() {
        if let Ok(res) = turso::execute(
            "SELECT auto_reply_mode FROM mail_contacts WHERE email = ?1 LIMIT 1",
            vec![turso::arg_text(&email_lower)],
        )
        .await
        {
            if let Some(row) = turso::rows_of(&res).into_iter().next() {
                return turso::cell_str(&row, 0);
            }
        }
    }
    let conn = db.lock().await;
    conn.query_row(
        "SELECT auto_reply_mode FROM mail_contacts WHERE email = ?1 LIMIT 1",
        params![email_lower],
        |r| r.get::<_, String>(0),
    )
    .ok()
}

/// Auto-records an incoming email sender (without overwriting a manually edited name).
pub async fn record_incoming_contact(
    db: &DbPool,
    email: &str,
    sender_name: &str,
    subject: &str,
) {
    let email_lower = email.trim().to_lowercase();
    if email_lower.is_empty() || !email_lower.contains('@') {
        return;
    }
    let clean_name = sender_name.trim().to_string();
    let clean_subject = subject.trim().to_string();
    let is_sys: i64 = if is_automated_sender(&email_lower) { 1 } else { 0 };
    let now = Utc::now().to_rfc3339();

    ensure_sqld_schema().await;
    let sql = r#"
        INSERT INTO mail_contacts (email, name, is_system, received_count, last_subject, last_seen_at, updated_at)
        VALUES (?1, ?2, ?3, 1, ?4, ?5, ?5)
        ON CONFLICT(email) DO UPDATE SET
            name = CASE WHEN mail_contacts.name = '' THEN excluded.name ELSE mail_contacts.name END,
            is_system = MAX(mail_contacts.is_system, excluded.is_system),
            received_count = mail_contacts.received_count + 1,
            last_subject = excluded.last_subject,
            last_seen_at = excluded.last_seen_at,
            updated_at = excluded.updated_at
    "#;

    if turso::is_configured() {
        let _ = turso::execute(
            sql,
            vec![
                turso::arg_text(&email_lower),
                turso::arg_text(&clean_name),
                serde_json::json!({ "type": "integer", "value": is_sys.to_string() }),
                turso::arg_text(&clean_subject),
                turso::arg_text(&now),
            ],
        )
        .await;
    }

    let conn = db.lock().await;
    let _ = conn.execute(
        sql,
        params![email_lower, clean_name, is_sys, clean_subject, now],
    );
}

/// Records that an auto-reply was successfully dispatched to `email`.
pub async fn record_contact_replied(db: &DbPool, email: &str) {
    let email_lower = email.trim().to_lowercase();
    if email_lower.is_empty() {
        return;
    }
    let now = Utc::now().to_rfc3339();
    ensure_sqld_schema().await;
    let sql = r#"
        UPDATE mail_contacts
        SET replied_count = replied_count + 1,
            last_replied_at = ?2,
            updated_at = ?2
        WHERE email = ?1
    "#;
    if turso::is_configured() {
        let _ = turso::execute(sql, vec![turso::arg_text(&email_lower), turso::arg_text(&now)]).await;
    }
    let conn = db.lock().await;
    let _ = conn.execute(sql, params![email_lower, now]);
}

// ── Admin HTTP Handlers ───────────────────────────────────────────────────────

fn row_to_contact_turso(row: &[serde_json::Value]) -> MailContact {
    MailContact {
        email: turso::cell_str(row, 0).unwrap_or_default(),
        name: turso::cell_str(row, 1).unwrap_or_default(),
        notes: turso::cell_str(row, 2).unwrap_or_default(),
        tags: turso::cell_str(row, 3).unwrap_or_default(),
        auto_reply_mode: turso::cell_str(row, 4).unwrap_or_else(|| "auto".into()),
        is_system: turso::cell_i64(row, 5).unwrap_or(0) != 0,
        received_count: turso::cell_i64(row, 6).unwrap_or(0),
        replied_count: turso::cell_i64(row, 7).unwrap_or(0),
        last_subject: turso::cell_str(row, 8).unwrap_or_default(),
        last_seen_at: turso::cell_str(row, 9),
        last_replied_at: turso::cell_str(row, 10),
        created_at: turso::cell_str(row, 11),
        updated_at: turso::cell_str(row, 12),
    }
}

/// GET /api/admin/auto-responder/contacts?q=&filter=all|people|system|never|always
pub async fn list_contacts(
    State(state): State<SharedState>,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    ensure_sqld_schema().await;
    let q = params.get("q").map(|s| s.trim().to_lowercase()).unwrap_or_default();
    let filter = params.get("filter").map(|s| s.trim().to_lowercase()).unwrap_or_else(|| "all".into());

    let sql = r#"
        SELECT email, name, notes, tags, auto_reply_mode, is_system,
               received_count, replied_count, last_subject, last_seen_at,
               last_replied_at, created_at, updated_at
        FROM mail_contacts
        ORDER BY COALESCE(last_seen_at, updated_at, created_at) DESC
    "#;

    let mut contacts: Vec<MailContact> = Vec::new();
    let mut loaded_from_turso = false;
    if turso::is_configured() {
        if let Ok(res) = turso::execute(sql, vec![]).await {
            contacts = turso::rows_of(&res).iter().map(|r| row_to_contact_turso(r)).collect();
            loaded_from_turso = true;
        }
    }

    if !loaded_from_turso {
        let conn = state.db.lock().await;
        if let Ok(mut stmt) = conn.prepare(sql) {
            contacts = stmt
                .query_map([], |row| {
                    Ok(MailContact {
                        email: row.get(0)?,
                        name: row.get::<_, String>(1).unwrap_or_default(),
                        notes: row.get::<_, String>(2).unwrap_or_default(),
                        tags: row.get::<_, String>(3).unwrap_or_default(),
                        auto_reply_mode: row.get::<_, String>(4).unwrap_or_else(|_| "auto".into()),
                        is_system: row.get::<_, i64>(5).unwrap_or(0) != 0,
                        received_count: row.get::<_, i64>(6).unwrap_or(0),
                        replied_count: row.get::<_, i64>(7).unwrap_or(0),
                        last_subject: row.get::<_, String>(8).unwrap_or_default(),
                        last_seen_at: row.get(9).ok(),
                        last_replied_at: row.get(10).ok(),
                        created_at: row.get(11).ok(),
                        updated_at: row.get(12).ok(),
                    })
                })
                .map(|rows| rows.filter_map(Result::ok).collect())
                .unwrap_or_default();
        };
    }

    contacts.retain(|c| {
        let matches_filter = match filter.as_str() {
            "people" => !c.is_system,
            "system" => c.is_system,
            "never" => c.auto_reply_mode == "never",
            "always" => c.auto_reply_mode == "always",
            _ => true,
        };
        if !matches_filter {
            return false;
        }
        if q.is_empty() {
            return true;
        }
        c.email.to_lowercase().contains(&q)
            || c.name.to_lowercase().contains(&q)
            || c.notes.to_lowercase().contains(&q)
            || c.tags.to_lowercase().contains(&q)
            || c.last_subject.to_lowercase().contains(&q)
    });

    Json(serde_json::json!({ "success": true, "contacts": contacts }))
}

#[derive(Deserialize)]
pub struct UpsertContactRequest {
    pub email: String,
    pub name: Option<String>,
    pub notes: Option<String>,
    pub tags: Option<String>,
    pub auto_reply_mode: Option<String>,
}

/// POST /api/admin/auto-responder/contacts
pub async fn create_contact(
    State(state): State<SharedState>,
    Json(payload): Json<UpsertContactRequest>,
) -> impl IntoResponse {
    let email = payload.email.trim().to_lowercase();
    if email.is_empty() || !email.contains('@') {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": "Valid email address is required." })),
        );
    }
    let name = payload.name.unwrap_or_default().trim().to_string();
    let notes = payload.notes.unwrap_or_default().trim().to_string();
    let tags = payload.tags.unwrap_or_default().trim().to_string();
    let mode = normalize_mode(payload.auto_reply_mode.as_deref().unwrap_or("auto"));
    let is_sys: i64 = if is_automated_sender(&email) { 1 } else { 0 };
    let now = Utc::now().to_rfc3339();

    ensure_sqld_schema().await;
    let sql = r#"
        INSERT INTO mail_contacts (email, name, notes, tags, auto_reply_mode, is_system, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        ON CONFLICT(email) DO UPDATE SET
            name = excluded.name,
            notes = excluded.notes,
            tags = excluded.tags,
            auto_reply_mode = excluded.auto_reply_mode,
            updated_at = excluded.updated_at
    "#;

    if turso::is_configured() {
        let _ = turso::execute(
            sql,
            vec![
                turso::arg_text(&email),
                turso::arg_text(&name),
                turso::arg_text(&notes),
                turso::arg_text(&tags),
                turso::arg_text(mode),
                serde_json::json!({ "type": "integer", "value": is_sys.to_string() }),
                turso::arg_text(&now),
            ],
        )
        .await;
    }

    let conn = state.db.lock().await;
    if let Err(e) = conn.execute(sql, params![email, name, notes, tags, mode, is_sys, now]) {
        error!("Failed to save mail contact '{}': {}", email, e);
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "success": false, "error": e.to_string() })),
        );
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({ "success": true, "email": email, "auto_reply_mode": mode })),
    )
}

#[derive(Deserialize)]
pub struct UpdateContactRequest {
    pub name: Option<String>,
    pub notes: Option<String>,
    pub tags: Option<String>,
    pub auto_reply_mode: Option<String>,
}

/// PUT /api/admin/auto-responder/contacts/:email
pub async fn update_contact(
    State(state): State<SharedState>,
    Path(raw_email): Path<String>,
    Json(payload): Json<UpdateContactRequest>,
) -> impl IntoResponse {
    let email = raw_email.trim().to_lowercase();
    if email.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": "Invalid email" })),
        );
    }
    let name = payload.name.unwrap_or_default().trim().to_string();
    let notes = payload.notes.unwrap_or_default().trim().to_string();
    let tags = payload.tags.unwrap_or_default().trim().to_string();
    let mode = normalize_mode(payload.auto_reply_mode.as_deref().unwrap_or("auto"));
    let now = Utc::now().to_rfc3339();

    ensure_sqld_schema().await;
    let sql = r#"
        UPDATE mail_contacts
        SET name = ?2, notes = ?3, tags = ?4, auto_reply_mode = ?5, updated_at = ?6
        WHERE email = ?1
    "#;
    if turso::is_configured() {
        let _ = turso::execute(
            sql,
            vec![
                turso::arg_text(&email),
                turso::arg_text(&name),
                turso::arg_text(&notes),
                turso::arg_text(&tags),
                turso::arg_text(mode),
                turso::arg_text(&now),
            ],
        )
        .await;
    }

    let conn = state.db.lock().await;
    if let Err(e) = conn.execute(sql, params![email, name, notes, tags, mode, now]) {
        error!("Failed to update mail contact '{}': {}", email, e);
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "success": false, "error": e.to_string() })),
        );
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({ "success": true, "email": email, "auto_reply_mode": mode })),
    )
}

#[derive(Deserialize)]
pub struct ToggleReplyRequest {
    pub mode: Option<String>,
}

/// POST /api/admin/auto-responder/contacts/:email/toggle-reply
pub async fn toggle_contact_reply(
    State(state): State<SharedState>,
    Path(raw_email): Path<String>,
    Json(payload): Json<ToggleReplyRequest>,
) -> impl IntoResponse {
    let email = raw_email.trim().to_lowercase();
    let next_mode = if let Some(ref m) = payload.mode {
        normalize_mode(m)
    } else {
        match get_contact_reply_mode(&state.db, &email).await.as_deref() {
            Some("auto") => "never",
            Some("never") => "always",
            _ => "auto",
        }
    };
    let now = Utc::now().to_rfc3339();
    ensure_sqld_schema().await;
    let sql = "UPDATE mail_contacts SET auto_reply_mode = ?2, updated_at = ?3 WHERE email = ?1";
    if turso::is_configured() {
        let _ = turso::execute(
            sql,
            vec![
                turso::arg_text(&email),
                turso::arg_text(next_mode),
                turso::arg_text(&now),
            ],
        )
        .await;
    }
    let conn = state.db.lock().await;
    let _ = conn.execute(sql, params![email, next_mode, now]);

    Json(serde_json::json!({ "success": true, "email": email, "auto_reply_mode": next_mode }))
}

/// DELETE /api/admin/auto-responder/contacts/:email
pub async fn delete_contact(
    State(state): State<SharedState>,
    Path(raw_email): Path<String>,
) -> impl IntoResponse {
    let email = raw_email.trim().to_lowercase();
    ensure_sqld_schema().await;
    let sql = "DELETE FROM mail_contacts WHERE email = ?1";
    if turso::is_configured() {
        let _ = turso::execute(sql, vec![turso::arg_text(&email)]).await;
    }
    let conn = state.db.lock().await;
    if let Err(e) = conn.execute(sql, params![email]) {
        error!("Failed to delete mail contact '{}': {}", email, e);
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "success": false, "error": e.to_string() })),
        );
    }
    (StatusCode::OK, Json(serde_json::json!({ "success": true })))
}

#[cfg(test)]
mod tests {
    use super::is_automated_sender;

    #[test]
    fn ignores_automated_dmarc_and_system_senders() {
        assert!(is_automated_sender("noreply-dmarc-support@google.com"));
        assert!(is_automated_sender("reports@faizal.uk"));
        assert!(is_automated_sender("no-reply@stalwart.email"));
        assert!(is_automated_sender("mailer-daemon@faizal.uk"));
        assert!(is_automated_sender("postmaster@example.com"));
        assert!(is_automated_sender("bounce-123@example.org"));
    }

    #[test]
    fn allows_real_human_senders() {
        assert!(!is_automated_sender("fazztronic@gmail.com"));
        assert!(!is_automated_sender("alex.chen@company.com"));
        assert!(!is_automated_sender("hello@friend.dev"));
    }
}
