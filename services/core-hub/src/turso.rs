//! Lightweight, dependency-free libSQL / `sqld` / Turso HTTP v2 pipeline client.
//!
//! Reads `LIBSQL_URL` (or `TURSO_DATABASE_URL`) and optional `LIBSQL_AUTH_TOKEN`
//! (or `TURSO_AUTH_TOKEN`) from the environment — zero hardcoded URLs or tokens.
//! Works identically against self-hosted `sqld` (`http://127.0.0.1:8080`,
//! `http://<tailscale-ip>:8080`) and managed Turso endpoints (`libsql://...`, `https://...`).

use serde_json::{json, Value};
use std::time::Duration;

#[derive(Clone)]
pub struct TursoConfig {
    pub http_url: String,
    pub auth_token: Option<String>,
}

impl TursoConfig {
    pub fn from_env() -> Option<Self> {
        let raw_url = std::env::var("LIBSQL_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| std::env::var("TURSO_DATABASE_URL").ok().filter(|s| !s.trim().is_empty()))?;
        let trimmed = raw_url.trim();
        let token = std::env::var("LIBSQL_AUTH_TOKEN")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| std::env::var("TURSO_AUTH_TOKEN").ok().filter(|s| !s.trim().is_empty()))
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
    TursoConfig::from_env().is_some()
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

/// Executes a single SQL statement against Turso's `/v2/pipeline` HTTP API.
/// Returns the `result` JSON object containing `cols` and `rows`.
pub async fn execute(sql: &str, args: Vec<Value>) -> Result<Value, String> {
    let cfg = TursoConfig::from_env().ok_or_else(|| "Turso not configured".to_string())?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("http_client_error: {e}"))?;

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
        .map_err(|e| format!("turso_unreachable: {e}"))?;

    let status = resp.status();
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("turso_bad_json (HTTP {status}): {e}"))?;

    if !status.is_success() {
        return Err(format!("turso_http_{status}: {body}"));
    }

    let first = body
        .get("results")
        .and_then(|r| r.as_array())
        .and_then(|a| a.first())
        .ok_or_else(|| "turso_empty_results".to_string())?;

    if first.get("type").and_then(|t| t.as_str()) == Some("error") {
        let msg = first
            .pointer("/error/message")
            .and_then(|m| m.as_str())
            .unwrap_or("unknown turso error");
        return Err(format!("turso_sql_error: {msg}"));
    }

    Ok(first
        .pointer("/response/result")
        .cloned()
        .unwrap_or_else(|| json!({})))
}

/// Helper to read a column value as `Option<String>` from a Turso Hrana row array.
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

pub fn rows_of(result: &Value) -> Vec<Vec<Value>> {
    result
        .get("rows")
        .and_then(|r| r.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|row| row.as_array().cloned())
                .collect()
        })
        .unwrap_or_default()
}
