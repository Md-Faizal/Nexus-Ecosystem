//! Lightweight, dependency-free libSQL / `sqld` / Turso HTTP v2 pipeline client.
//!
//! Reads `LIBSQL_URL` (or `TURSO_DATABASE_URL`) and optional `LIBSQL_AUTH_TOKEN`
//! (or `TURSO_AUTH_TOKEN`) from the environment — zero hardcoded URLs or tokens.
//! Shared by both `nexus-auth` and `nexus-core`.

use serde_json::{json, Value};
use std::sync::OnceLock;
use std::time::Duration;

static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn http_client() -> Result<&'static reqwest::Client, String> {
    if let Some(client) = HTTP_CLIENT.get() {
        return Ok(client);
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .pool_max_idle_per_host(8)
        .build()
        .map_err(|e| format!("http_client_error: {e}"))?;
    let _ = HTTP_CLIENT.set(client);
    HTTP_CLIENT
        .get()
        .ok_or_else(|| "http_client_error: uninitialized".to_string())
}

#[derive(Clone)]
pub struct LibsqlConfig {
    pub http_url: String,
    pub auth_token: Option<String>,
}

impl LibsqlConfig {
    pub fn from_env() -> Option<Self> {
        let raw_url = std::env::var("LIBSQL_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                std::env::var("TURSO_DATABASE_URL")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            })?;
        let trimmed = raw_url.trim();
        let token = std::env::var("LIBSQL_AUTH_TOKEN")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                std::env::var("TURSO_AUTH_TOKEN")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            })
            .map(|s| s.trim().to_string());
        let http_url = trimmed
            .replace("libsql://", "https://")
            .replace("turso://", "https://")
            .trim_end_matches('/')
            .to_string();
        Some(Self {
            http_url,
            auth_token: token,
        })
    }
}

pub fn is_configured() -> bool {
    LibsqlConfig::from_env().is_some()
}

pub fn arg_text(s: impl Into<String>) -> Value {
    json!({ "type": "text", "value": s.into() })
}

pub fn arg_opt_text(s: Option<String>) -> Value {
    match s {
        Some(v) => arg_text(v),
        None => json!({ "type": "null" }),
    }
}

/// Executes a single SQL statement against the libSQL / `sqld` `/v2/pipeline` HTTP API.
pub async fn execute(sql: &str, args: Vec<Value>) -> Result<Value, String> {
    let cfg = LibsqlConfig::from_env().ok_or_else(|| "libSQL not configured".to_string())?;
    let client = http_client()?;

    let payload = json!({
        "requests": [
            {
                "type": "execute",
                "stmt": {
                    "sql": sql,
                    "args": args,
                }
            },
            { "type": "close" }
        ]
    });

    let endpoint = format!("{}/v2/pipeline", cfg.http_url);
    let mut req = client.post(&endpoint).json(&payload);
    if let Some(ref tok) = cfg.auth_token {
        req = req.bearer_auth(tok);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("libsql_unreachable: {e}"))?;

    let status = resp.status();
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("libsql_bad_json (HTTP {status}): {e}"))?;

    if !status.is_success() {
        return Err(format!("libsql_http_{status}: {body}"));
    }

    let first = body
        .get("results")
        .and_then(|r| r.as_array())
        .and_then(|a| a.first())
        .ok_or_else(|| "libsql_empty_results".to_string())?;

    if first.get("type").and_then(|t| t.as_str()) == Some("error") {
        let msg = first
            .pointer("/error/message")
            .and_then(|m| m.as_str())
            .unwrap_or("unknown libsql error");
        return Err(format!("libsql_sql_error: {msg}"));
    }

    Ok(first
        .pointer("/response/result")
        .cloned()
        .unwrap_or_else(|| json!({})))
}

pub fn cell_str(row: &[Value], idx: usize) -> Option<String> {
    let cell = row.get(idx)?;
    match cell.get("type").and_then(|t| t.as_str()) {
        Some("null") | None => None,
        Some(_) => cell.get("value").and_then(|v| {
            if let Some(s) = v.as_str() {
                Some(s.to_string())
            } else {
                Some(v.to_string())
            }
        }),
    }
}

pub fn cell_i64(row: &[Value], idx: usize) -> Option<i64> {
    cell_str(row, idx).and_then(|s| s.parse::<i64>().ok())
}

pub fn arg_blob(bytes: &[u8]) -> Value {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    json!({ "type": "blob", "base64": STANDARD.encode(bytes) })
}

pub fn cell_bytes(row: &[Value], idx: usize) -> Option<Vec<u8>> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let cell = row.get(idx)?;
    if cell.get("type").and_then(|t| t.as_str()) != Some("blob") {
        return None;
    }
    cell.get("base64")
        .and_then(|v| v.as_str())
        .and_then(|b64| STANDARD.decode(b64).ok())
}

pub fn rows_of(result: &Value) -> Vec<Vec<Value>> {
    result
        .get("rows")
        .and_then(|r| r.as_array())
        .map(|arr| arr.iter().filter_map(|row| row.as_array().cloned()).collect())
        .unwrap_or_default()
}
