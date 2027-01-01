//! Shared `auth_codes` storage backed exclusively by self-hosted libSQL / `sqld` (`crate::turso`).
//!
//! There is intentionally NO local SQLite fallback here: OTP codes, magic links,
//! password reset tokens, and OAuth authorization codes must be visible across
//! every cluster node (`my-mac`, `cos`, `pro`) to prevent split-brain failures.

use crate::turso;
use tokio::sync::OnceCell;

static SCHEMA_READY: OnceCell<()> = OnceCell::const_new();

fn require_configured() -> Result<(), String> {
    if !turso::is_configured() {
        return Err(
            "auth_codes requires LIBSQL_URL (or TURSO_DATABASE_URL) pointing to sqld; local SQLite fallback is disabled"
                .to_string(),
        );
    }
    Ok(())
}

pub async fn ensure_schema() -> Result<(), String> {
    require_configured()?;
    SCHEMA_READY
        .get_or_try_init(|| async {
            turso::execute(
                r#"
                CREATE TABLE IF NOT EXISTS auth_codes (
                    id TEXT PRIMARY KEY,
                    email TEXT NOT NULL,
                    code_hash TEXT NOT NULL,
                    code_type TEXT NOT NULL,
                    metadata TEXT,
                    attempts INTEGER DEFAULT 0,
                    expires_at DATETIME NOT NULL,
                    used_at DATETIME,
                    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
                )
                "#,
                vec![],
            )
            .await?;
            turso::execute(
                "CREATE INDEX IF NOT EXISTS idx_auth_codes_lookup ON auth_codes(email, code_type, used_at)",
                vec![],
            )
            .await?;
            Ok::<(), String>(())
        })
        .await
        .map(|_| ())
}

pub async fn insert_code(
    id: &str,
    email: &str,
    code_hash: &str,
    code_type: &str,
    metadata: Option<&str>,
    expires_at: &str,
) -> Result<(), String> {
    ensure_schema().await?;
    turso::execute(
        r#"
        INSERT INTO auth_codes (id, email, code_hash, code_type, metadata, expires_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6)
        "#,
        vec![
            turso::arg_text(id),
            turso::arg_text(email),
            turso::arg_text(code_hash),
            turso::arg_text(code_type),
            turso::arg_opt_text(metadata.map(str::to_string)),
            turso::arg_text(expires_at),
        ],
    )
    .await?;
    Ok(())
}

pub async fn replace_pending_otp(
    id: &str,
    email: &str,
    code_hash: &str,
    expires_at: &str,
) -> Result<(), String> {
    ensure_schema().await?;
    turso::execute(
        "DELETE FROM auth_codes WHERE email = ?1 AND code_type = 'otp' AND used_at IS NULL",
        vec![turso::arg_text(email)],
    )
    .await?;
    insert_code(id, email, code_hash, "otp", None, expires_at).await
}

pub async fn delete_unused_by_id(id: &str, code_type: &str) -> Result<(), String> {
    ensure_schema().await?;
    turso::execute(
        "DELETE FROM auth_codes WHERE id = ?1 AND code_type = ?2 AND used_at IS NULL",
        vec![turso::arg_text(id), turso::arg_text(code_type)],
    )
    .await?;
    Ok(())
}

/// Returns `(email, expires_at, used_at)`.
pub async fn find_by_hash(
    code_hash: &str,
    code_type: &str,
) -> Result<Option<(String, String, Option<String>)>, String> {
    ensure_schema().await?;
    let res = turso::execute(
        r#"
        SELECT email, expires_at, used_at FROM auth_codes
        WHERE code_hash = ?1 AND code_type = ?2
        LIMIT 1
        "#,
        vec![turso::arg_text(code_hash), turso::arg_text(code_type)],
    )
    .await?;
    Ok(turso::rows_of(&res).into_iter().next().map(|row| {
        (
            turso::cell_str(&row, 0).unwrap_or_default(),
            turso::cell_str(&row, 1).unwrap_or_default(),
            turso::cell_str(&row, 2),
        )
    }))
}

/// Returns `(id, expires_at, attempts)` for the newest unused OTP for `email`.
pub async fn find_latest_pending_otp(
    email: &str,
) -> Result<Option<(String, String, i64)>, String> {
    ensure_schema().await?;
    let res = turso::execute(
        r#"
        SELECT id, expires_at, attempts FROM auth_codes
        WHERE email = ?1 AND code_type = 'otp' AND used_at IS NULL
        ORDER BY created_at DESC LIMIT 1
        "#,
        vec![turso::arg_text(email)],
    )
    .await?;
    Ok(turso::rows_of(&res).into_iter().next().map(|row| {
        (
            turso::cell_str(&row, 0).unwrap_or_default(),
            turso::cell_str(&row, 1).unwrap_or_default(),
            turso::cell_i64(&row, 2).unwrap_or(0),
        )
    }))
}

pub async fn otp_hash_matches(id: &str, code_hash: &str) -> Result<bool, String> {
    ensure_schema().await?;
    let res = turso::execute(
        "SELECT 1 FROM auth_codes WHERE id = ?1 AND code_hash = ?2 LIMIT 1",
        vec![turso::arg_text(id), turso::arg_text(code_hash)],
    )
    .await?;
    Ok(!turso::rows_of(&res).is_empty())
}

pub async fn increment_attempts(id: &str) -> Result<(), String> {
    ensure_schema().await?;
    turso::execute(
        "UPDATE auth_codes SET attempts = attempts + 1 WHERE id = ?1",
        vec![turso::arg_text(id)],
    )
    .await?;
    Ok(())
}

pub async fn mark_used_by_id(id: &str) -> Result<(), String> {
    ensure_schema().await?;
    turso::execute(
        "UPDATE auth_codes SET used_at = CURRENT_TIMESTAMP WHERE id = ?1",
        vec![turso::arg_text(id)],
    )
    .await?;
    Ok(())
}

pub async fn mark_used_by_hash(code_hash: &str) -> Result<(), String> {
    ensure_schema().await?;
    turso::execute(
        "UPDATE auth_codes SET used_at = CURRENT_TIMESTAMP WHERE code_hash = ?1",
        vec![turso::arg_text(code_hash)],
    )
    .await?;
    Ok(())
}

/// Returns `(id, expires_at)` for a matching pending OTP.
pub async fn find_pending_otp_by_hash(
    email: &str,
    code_hash: &str,
) -> Result<Option<(String, String)>, String> {
    ensure_schema().await?;
    let res = turso::execute(
        r#"
        SELECT id, expires_at FROM auth_codes
        WHERE LOWER(email) = ?1 AND code_type = 'otp' AND used_at IS NULL AND code_hash = ?2
        ORDER BY created_at DESC LIMIT 1
        "#,
        vec![turso::arg_text(email), turso::arg_text(code_hash)],
    )
    .await?;
    Ok(turso::rows_of(&res).into_iter().next().map(|row| {
        (
            turso::cell_str(&row, 0).unwrap_or_default(),
            turso::cell_str(&row, 1).unwrap_or_default(),
        )
    }))
}

/// Returns `(id, email, metadata, expires_at)` for an unexpired unused OAuth code.
pub async fn find_pending_oauth_code(
    code: &str,
) -> Result<Option<(String, String, String, String)>, String> {
    ensure_schema().await?;
    let res = turso::execute(
        r#"
        SELECT id, email, metadata, expires_at FROM auth_codes
        WHERE id = ?1 AND code_type = 'oauth_code' AND used_at IS NULL AND datetime(expires_at) > datetime('now')
        LIMIT 1
        "#,
        vec![turso::arg_text(code)],
    )
    .await?;
    Ok(turso::rows_of(&res).into_iter().next().map(|row| {
        (
            turso::cell_str(&row, 0).unwrap_or_default(),
            turso::cell_str(&row, 1).unwrap_or_default(),
            turso::cell_str(&row, 2).unwrap_or_default(),
            turso::cell_str(&row, 3).unwrap_or_default(),
        )
    }))
}
