//! Native Rust OCI Resource Manager Stack Auto-Allocator.
//!
//! Replaces the legacy Python `oci_stack_allocator.py` script with an ultra-lean
//! async background worker embedded in `nexus_core`.
//!
//! Security: Zero hardcoded credentials, OCIDs, or SMTP passwords. Everything is
//! read strictly from environment variables (or `~/.oci/config` if present).
//!
//! Mail alerts: Dispatches via the Stalwart Mail JMAP/HTTP API when
//! `STALWART_API_URL` is configured, falling back to `mailer::send_report_email`.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, DATE, HOST};
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs1v15::SigningKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::{SignatureEncoding, Signer};
use rsa::RsaPrivateKey;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tracing::{info, warn};

use crate::config::AppConfig;
use crate::db::DbPool;
use crate::mailer::send_report_email;
use crate::state::SharedState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttemptEntry {
    pub time: String,
    pub status: String,
    pub message: String,
    pub job_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OciAllocatorState {
    pub stack_ocid: String,
    pub region: String,
    pub status: String,
    pub paused: bool,
    pub enabled: bool,
    pub min_spacing_sec: i64,
    pub total_attempts: u64,
    pub attempts_today: u64,
    pub today_date: String,
    pub last_attempt_at: Option<String>,
    pub last_job_created_at: Option<String>,
    pub last_status: String,
    pub last_message: String,
    pub last_job_ocid: Option<String>,
    pub last_recorded_failed_job_ocid: Option<String>,
    pub consecutive_rate_limits: u32,
    pub rate_limited_until: Option<String>,
    pub last_daily_email_date: Option<String>,
    pub allocated_at: Option<String>,
    pub mail_transport: String,
    pub recent_attempts: Vec<AttemptEntry>,
}

impl Default for OciAllocatorState {
    fn default() -> Self {
        Self {
            stack_ocid: String::new(),
            region: String::new(),
            status: "NOT_CONFIGURED".to_string(),
            paused: false,
            enabled: false,
            min_spacing_sec: 1200,
            total_attempts: 0,
            attempts_today: 0,
            today_date: Utc::now().format("%Y-%m-%d").to_string(),
            last_attempt_at: None,
            last_job_created_at: None,
            last_status: "NONE".to_string(),
            last_message: "Initialized, waiting for configuration or first check.".to_string(),
            last_job_ocid: None,
            last_recorded_failed_job_ocid: None,
            consecutive_rate_limits: 0,
            rate_limited_until: None,
            last_daily_email_date: None,
            allocated_at: None,
            mail_transport: "stalwart".to_string(),
            recent_attempts: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct OciCredentials {
    pub tenancy: String,
    pub user: String,
    pub fingerprint: String,
    pub region: String,
    pub key_file: PathBuf,
    pub stack_ocid: String,
}

#[derive(Debug, Clone)]
pub struct StalwartMailConfig {
    pub api_url: String,
    pub api_token: String,
    pub api_user: String,
    pub api_pass: String,
    pub from_email: String,
    pub to_emails: Vec<String>,
}

impl StalwartMailConfig {
    pub fn from_env() -> Option<Self> {
        let api_url = std::env::var("STALWART_API_URL").ok()?.trim().trim_end_matches('/').to_string();
        if api_url.is_empty() {
            return None;
        }
        let from_email = std::env::var("OCI_ALERT_FROM")
            .or_else(|_| std::env::var("SENDER_EMAIL"))
            .unwrap_or_else(|_| "alerts@localhost".to_string());
        let to_raw = std::env::var("OCI_ALERT_TO")
            .or_else(|_| std::env::var("RECIPIENTS"))
            .unwrap_or_default();
        let to_emails: Vec<String> = to_raw
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s.contains('@'))
            .collect();
        if to_emails.is_empty() {
            return None;
        }
        Some(Self {
            api_url,
            api_token: std::env::var("STALWART_API_TOKEN").unwrap_or_default().trim().to_string(),
            api_user: std::env::var("STALWART_API_USER").unwrap_or_default().trim().to_string(),
            api_pass: std::env::var("STALWART_API_PASS").unwrap_or_default(),
            from_email,
            to_emails,
        })
    }
}

#[derive(Debug, Deserialize)]
struct OciJobSummary {
    id: String,
    #[serde(rename = "lifecycleState")]
    lifecycle_state: String,
    #[serde(rename = "lifecycleDetails")]
    lifecycle_details: Option<String>,
    #[serde(rename = "timeCreated")]
    time_created: Option<String>,
}

static RUN_LOCK: once_cell_shim::RunMutex = once_cell_shim::RunMutex::new();

mod once_cell_shim {
    use std::sync::OnceLock;
    use tokio::sync::Mutex;

    pub struct RunMutex(OnceLock<Mutex<()>>);

    impl RunMutex {
        pub const fn new() -> Self {
            Self(OnceLock::new())
        }

        pub fn get(&self) -> &Mutex<()> {
            self.0.get_or_init(|| Mutex::new(()))
        }
    }
}

pub fn is_enabled_by_env() -> bool {
    matches!(
        std::env::var("ENABLE_OCI_ALLOCATOR")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "1" | "true" | "yes" | "on"
    )
}

pub fn state_file_path() -> PathBuf {
    std::env::var("OCI_STATE_FILE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/home/ubuntu/stack/ops/oci_state.json"))
}

pub fn min_spacing_sec() -> i64 {
    std::env::var("OCI_JOB_MIN_SPACING_SEC")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v >= 60)
        .unwrap_or(1200)
}

pub fn load_state() -> OciAllocatorState {
    let candidates = [
        state_file_path(),
        PathBuf::from("/home/ubuntu/stack/apps/personal-site/public/assets/oci_state.json"),
        PathBuf::from("public/assets/oci_state.json"),
    ];

    for path in candidates {
        if let Ok(content) = std::fs::read_to_string(&path) {
            if let Ok(mut parsed) = serde_json::from_str::<OciAllocatorState>(&content) {
                parsed.enabled = is_enabled_by_env();
                if parsed.min_spacing_sec <= 0 {
                    parsed.min_spacing_sec = min_spacing_sec();
                }
                parsed.mail_transport = if StalwartMailConfig::from_env().is_some() {
                    "stalwart_jmap".to_string()
                } else {
                    "core_mailer".to_string()
                };
                return parsed;
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                let mut st = OciAllocatorState::default();
                st.stack_ocid = val.get("stack_ocid").and_then(|v| v.as_str()).unwrap_or_default().to_string();
                st.region = val.get("region").and_then(|v| v.as_str()).unwrap_or_default().to_string();
                st.status = val.get("status").and_then(|v| v.as_str()).unwrap_or("IDLE").to_string();
                st.paused = val.get("paused").and_then(|v| v.as_bool()).unwrap_or(false);
                st.enabled = is_enabled_by_env();
                st.min_spacing_sec = min_spacing_sec();
                st.total_attempts = val.get("total_attempts").and_then(|v| v.as_u64()).unwrap_or(0);
                st.attempts_today = val.get("attempts_today").and_then(|v| v.as_u64()).unwrap_or(0);
                st.last_attempt_at = val.get("last_attempt_at").and_then(|v| v.as_str()).map(String::from);
                st.last_job_created_at = val.get("last_job_created_at").and_then(|v| v.as_str()).map(String::from);
                st.last_status = val.get("last_status").and_then(|v| v.as_str()).unwrap_or("NONE").to_string();
                st.last_message = val.get("last_message").and_then(|v| v.as_str()).unwrap_or("Loaded legacy state").to_string();
                st.last_job_ocid = val.get("last_job_ocid").and_then(|v| v.as_str()).map(String::from);
                st.rate_limited_until = val.get("rate_limited_until").and_then(|v| v.as_str()).map(String::from);
                st.allocated_at = val.get("allocated_at").and_then(|v| v.as_str()).map(String::from);
                st.mail_transport = if StalwartMailConfig::from_env().is_some() {
                    "stalwart_jmap".to_string()
                } else {
                    "core_mailer".to_string()
                };
                if let Some(arr) = val.get("recent_attempts").and_then(|v| v.as_array()) {
                    st.recent_attempts = arr
                        .iter()
                        .filter_map(|e| serde_json::from_value::<AttemptEntry>(e.clone()).ok())
                        .take(10)
                        .collect();
                }
                return st;
            }
        }
    }

    let mut st = OciAllocatorState::default();
    st.enabled = is_enabled_by_env();
    st.min_spacing_sec = min_spacing_sec();
    st.stack_ocid = std::env::var("OCI_STACK_OCID").unwrap_or_default();
    st.region = std::env::var("OCI_REGION").unwrap_or_default();
    st.mail_transport = if StalwartMailConfig::from_env().is_some() {
        "stalwart_jmap".to_string()
    } else {
        "core_mailer".to_string()
    };
    st
}

pub fn save_state(state: &OciAllocatorState) -> Result<(), String> {
    let target = state_file_path();
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
    }
    let tmp = target.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(state).map_err(|e| format!("serialize failed: {e}"))?;
    std::fs::write(&tmp, json).map_err(|e| format!("write tmp failed: {e}"))?;
    std::fs::rename(&tmp, &target).map_err(|e| format!("rename failed: {e}"))?;
    Ok(())
}

fn record_attempt(state: &mut OciAllocatorState, status: &str, message: &str, job_ocid: Option<&str>) {
    let now = Utc::now();
    let ts = now.format("%Y-%m-%d %H:%M:%S UTC").to_string();
    let short_job = job_ocid
        .map(|s| {
            let len = s.len();
            if len > 10 { s[len - 10..].to_string() } else { s.to_string() }
        })
        .unwrap_or_else(|| "N/A".to_string());

    if let Some(latest) = state.recent_attempts.first_mut() {
        if latest.status == status && latest.job_id == short_job {
            latest.time = ts;
            latest.message = message.to_string();
            return;
        }
    }

    state.recent_attempts.insert(
        0,
        AttemptEntry {
            time: ts,
            status: status.to_string(),
            message: message.to_string(),
            job_id: short_job,
        },
    );
    state.recent_attempts.truncate(10);
}

fn parse_ini_default_section(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(content) = std::fs::read_to_string(path) else {
        return map;
    };
    let mut in_default = false;
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_default = line.eq_ignore_ascii_case("[DEFAULT]");
            continue;
        }
        if in_default {
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
            }
        }
    }
    map
}

fn expand_tilde(path_str: &str) -> PathBuf {
    if let Some(rest) = path_str.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(path_str)
}

pub fn load_oci_credentials() -> Result<OciCredentials, String> {
    let stack_ocid = std::env::var("OCI_STACK_OCID")
        .unwrap_or_default()
        .trim()
        .to_string();
    if stack_ocid.is_empty() {
        return Err("OCI_STACK_OCID environment variable is not set".to_string());
    }

    let config_path = std::env::var("OCI_CONFIG_FILE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(|s| expand_tilde(&s))
        .unwrap_or_else(|| expand_tilde("~/.oci/config"));
    let ini = parse_ini_default_section(&config_path);

    let get_val = |env_k: &str, ini_k: &str| -> String {
        std::env::var(env_k)
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| ini.get(ini_k).cloned())
            .unwrap_or_default()
            .trim()
            .to_string()
    };

    let tenancy = get_val("OCI_TENANCY_OCID", "tenancy");
    let user = get_val("OCI_USER_OCID", "user");
    let fingerprint = get_val("OCI_KEY_FINGERPRINT", "fingerprint");
    let region = get_val("OCI_REGION", "region");
    let key_file_str = get_val("OCI_PRIVATE_KEY_PATH", "key_file");

    if tenancy.is_empty() || user.is_empty() || fingerprint.is_empty() || region.is_empty() || key_file_str.is_empty() {
        return Err("Incomplete OCI credentials. Set OCI_TENANCY_OCID, OCI_USER_OCID, OCI_KEY_FINGERPRINT, OCI_REGION, OCI_PRIVATE_KEY_PATH (or ~/.oci/config) and OCI_STACK_OCID.".to_string());
    }

    let key_file = expand_tilde(&key_file_str);
    if !key_file.exists() {
        return Err(format!("OCI private key file not found: {}", key_file.display()));
    }

    Ok(OciCredentials {
        tenancy,
        user,
        fingerprint,
        region,
        key_file,
        stack_ocid,
    })
}

fn load_rsa_key(path: &Path) -> Result<RsaPrivateKey, String> {
    let pem = std::fs::read_to_string(path).map_err(|e| format!("read key failed: {e}"))?;
    RsaPrivateKey::from_pkcs8_pem(&pem)
        .or_else(|_| RsaPrivateKey::from_pkcs1_pem(&pem))
        .map_err(|e| format!("invalid RSA private key PEM: {e}"))
}

fn build_oci_auth_header(
    creds: &OciCredentials,
    method: &str,
    host: &str,
    target_path_and_query: &str,
    date_hdr: &str,
    body_bytes: Option<&[u8]>,
) -> Result<(String, Option<String>), String> {
    let key = load_rsa_key(&creds.key_file)?;
    let signing_key = SigningKey::<Sha256>::new(key);

    let key_id = format!("{}/{}/{}", creds.tenancy, creds.user, creds.fingerprint);
    let method_lower = method.to_ascii_lowercase();

    let (headers_list, signing_string, content_sha256) = if let Some(body) = body_bytes {
        let hash = Sha256::digest(body);
        let sha_b64 = B64.encode(hash);
        let s = format!(
            "date: {}\n(request-target): {} {}\nhost: {}\ncontent-length: {}\ncontent-type: application/json\nx-content-sha256: {}",
            date_hdr,
            method_lower,
            target_path_and_query,
            host,
            body.len(),
            sha_b64
        );
        (
            "date (request-target) host content-length content-type x-content-sha256",
            s,
            Some(sha_b64),
        )
    } else {
        let s = format!(
            "date: {}\n(request-target): {} {}\nhost: {}",
            date_hdr, method_lower, target_path_and_query, host
        );
        ("date (request-target) host", s, None)
    };

    let sig = signing_key.sign(signing_string.as_bytes());
    let sig_b64 = B64.encode(sig.to_bytes());
    let auth = format!(
        r#"Signature version="1",keyId="{}",algorithm="rsa-sha256",headers="{}",signature="{}""#,
        key_id, headers_list, sig_b64
    );
    Ok((auth, content_sha256))
}

/// Dispatch email alert through Stalwart Mail JMAP/HTTP API (`STALWART_API_URL`),
/// falling back to `mailer::send_report_email` when Stalwart API env vars are unset.
pub async fn send_alert_email(
    config: &AppConfig,
    db: &DbPool,
    subject: &str,
    html_body: &str,
) -> Result<String, String> {
    if let Some(stalwart) = StalwartMailConfig::from_env() {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| format!("http client error: {e}"))?;

        // Step 1: Resolve primary accountId via JMAP session endpoint
        let session_url = format!("{}/.well-known/jmap", stalwart.api_url);
        let mut sess_req = client.get(&session_url);
        if !stalwart.api_token.is_empty() {
            sess_req = sess_req.bearer_auth(&stalwart.api_token);
        } else if !stalwart.api_user.is_empty() {
            sess_req = sess_req.basic_auth(&stalwart.api_user, Some(&stalwart.api_pass));
        }
        let sess_resp = sess_req
            .send()
            .await
            .map_err(|e| format!("Stalwart JMAP session error: {e}"))?;
        if !sess_resp.status().is_success() {
            return Err(format!("Stalwart JMAP session HTTP {}", sess_resp.status()));
        }
        let sess_json: serde_json::Value = sess_resp
            .json()
            .await
            .map_err(|e| format!("Stalwart JMAP session parse error: {e}"))?;
        let account_id = sess_json
            .get("primaryAccounts")
            .and_then(|p| p.get("urn:ietf:params:jmap:mail"))
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Stalwart JMAP session missing primary mail accountId".to_string())?;
        let api_endpoint = sess_json
            .get("apiUrl")
            .and_then(|v| v.as_str())
            .map(String::from)
            .unwrap_or_else(|| format!("{}/jmap/", stalwart.api_url));

        let to_list: Vec<serde_json::Value> = stalwart
            .to_emails
            .iter()
            .map(|e| serde_json::json!({ "email": e }))
            .collect();

        // Step 2: Create draft email + submit via JMAP Email/set + EmailSubmission/set
        let payload = serde_json::json!({
            "using": [
                "urn:ietf:params:jmap:core",
                "urn:ietf:params:jmap:mail",
                "urn:ietf:params:jmap:submission"
            ],
            "methodCalls": [
                ["Email/set", {
                    "accountId": account_id,
                    "create": {
                        "draft1": {
                            "from": [{ "name": "Nexus OCI Allocator", "email": stalwart.from_email }],
                            "to": to_list,
                            "subject": subject,
                            "bodyValues": {
                                "html": { "value": html_body }
                            },
                            "htmlBody": [{ "partId": "html", "type": "text/html" }]
                        }
                    }
                }, "c1"],
                ["EmailSubmission/set", {
                    "accountId": account_id,
                    "create": {
                        "sub1": {
                            "emailId": "#draft1",
                            "envelope": {
                                "mailFrom": { "email": stalwart.from_email },
                                "rcptTo": stalwart.to_emails.iter().map(|e| serde_json::json!({ "email": e })).collect::<Vec<_>>()
                            }
                        }
                    }
                }, "c2"]
            ]
        });

        let mut req = client.post(&api_endpoint).json(&payload);
        if !stalwart.api_token.is_empty() {
            req = req.bearer_auth(&stalwart.api_token);
        } else if !stalwart.api_user.is_empty() {
            req = req.basic_auth(&stalwart.api_user, Some(&stalwart.api_pass));
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("Stalwart JMAP send error: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Stalwart JMAP HTTP {status}: {text}"));
        }
        return Ok("stalwart_jmap".to_string());
    }

    let recipient = std::env::var("OCI_ALERT_TO")
        .or_else(|_| std::env::var("RECIPIENTS"))
        .unwrap_or_else(|_| "me@faizal.uk".to_string());
    send_report_email(config, db, &recipient, subject, html_body.to_string()).await?;
    Ok("core_mailer".to_string())
}

pub async fn send_digest_email(config: &AppConfig, db: &DbPool) -> Result<String, String> {
    let state = load_state();
    let subject = format!(
        "[OCI Allocator] Status Digest: {} ({})",
        state.status,
        Utc::now().format("%Y-%m-%d %H:%M UTC")
    );
    let html = format!(
        r#"<div style="font-family:sans-serif;padding:24px;background:#0b0c10;color:#f0f0f0;border-radius:12px;">
            <h2 style="color:#89ff00;margin-top:0;">OCI Capacity Allocator Digest</h2>
            <p>Status: <strong>{}</strong> | Paused: <strong>{}</strong></p>
            <p>Region: <code>{}</code></p>
            <p>Total Attempts: <strong>{}</strong> | Today: <strong>{}</strong></p>
            <p>Latest: {}</p>
            <p>Last Attempt: {}</p>
        </div>"#,
        state.status,
        state.paused,
        if state.region.is_empty() { "unset" } else { &state.region },
        state.total_attempts,
        state.attempts_today,
        state.last_message,
        state.last_attempt_at.as_deref().unwrap_or("N/A"),
    );
    send_alert_email(config, db, &subject, &html).await
}

pub async fn set_paused(paused: bool, spacing_sec: Option<i64>) -> Result<OciAllocatorState, String> {
    let mut state = load_state();
    state.paused = paused;
    if let Some(sec) = spacing_sec {
        if sec >= 60 {
            state.min_spacing_sec = sec;
        }
    }
    if paused {
        if state.status != "ALLOCATED" {
            state.status = "PAUSED".to_string();
            state.last_message = "Paused from Admin UI.".to_string();
        }
    } else if state.status == "PAUSED" {
        state.status = "SEARCHING".to_string();
        state.last_message = "Resumed from Admin UI.".to_string();
    }
    save_state(&state)?;
    Ok(state)
}

pub async fn run_check_once(
    config: &AppConfig,
    db: &DbPool,
    force_manual: bool,
) -> Result<OciAllocatorState, String> {
    let _guard = RUN_LOCK.get().lock().await;
    let mut state = load_state();
    let now = Utc::now();
    let today = now.format("%Y-%m-%d").to_string();

    if state.today_date != today {
        state.today_date = today.clone();
        state.attempts_today = 0;
    }

    if state.status == "ALLOCATED" {
        return Ok(state);
    }
    if state.paused && !force_manual {
        state.status = "PAUSED".to_string();
        let _ = save_state(&state);
        return Ok(state);
    }

    if let Some(rl_until_str) = state.rate_limited_until.clone() {
        if let Ok(rl_until) = DateTime::parse_from_rfc3339(&rl_until_str) {
            let rl_utc = rl_until.with_timezone(&Utc);
            if now < rl_utc && !force_manual {
                let rem = (rl_utc - now).num_seconds();
                state.status = "RATE_LIMIT".to_string();
                state.last_message = format!("OCI 429 cooldown ({rem}s remaining)");
                let _ = save_state(&state);
                return Ok(state);
            } else if now >= rl_utc {
                state.rate_limited_until = None;
            }
        }
    }

    let creds = match load_oci_credentials() {
        Ok(c) => c,
        Err(e) => {
            state.status = "AUTH_ERROR".to_string();
            state.last_message = e.clone();
            let _ = save_state(&state);
            return Err(e);
        }
    };

    state.stack_ocid = creds.stack_ocid.clone();
    state.region = creds.region.clone();

    let host = format!("orm.{}.oraclecloud.com", creds.region);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("http client error: {e}"))?;

    // 1. List recent jobs
    let list_path = format!(
        "/20180917/jobs?stackId={}&sortBy=TIMECREATED&sortOrder=DESC&limit=5",
        creds.stack_ocid
    );
    let date_hdr = now.format("%a, %d %b %Y %H:%M:%S GMT").to_string();
    let (auth_hdr, _) = build_oci_auth_header(&creds, "GET", &host, &list_path, &date_hdr, None)?;
    let list_url = format!("https://{host}{list_path}");

    let resp = client
        .get(&list_url)
        .header(DATE, &date_hdr)
        .header(HOST, &host)
        .header(AUTHORIZATION, auth_hdr)
        .send()
        .await
        .map_err(|e| format!("OCI list_jobs failed: {e}"))?;

    state.last_attempt_at = Some(now.format("%Y-%m-%d %H:%M:%S UTC").to_string());

    if resp.status().as_u16() == 429 {
        state.consecutive_rate_limits += 1;
        let backoff = (300 * state.consecutive_rate_limits as i64).min(1200) + 25;
        state.rate_limited_until = Some((now + ChronoDuration::seconds(backoff)).to_rfc3339());
        let msg = format!("OCI 429 Too Many Requests (cooling down {}m)", backoff / 60);
        state.status = "RATE_LIMIT".to_string();
        state.last_message = msg.clone();
        record_attempt(&mut state, "RATE_LIMIT", &msg, None);
        let _ = save_state(&state);
        return Ok(state);
    }

    if !resp.status().is_success() {
        let st = resp.status();
        let body = resp.text().await.unwrap_or_default();
        let msg = format!("OCI list_jobs HTTP {st}: {}", &body[..body.len().min(140)]);
        state.status = "API_ERROR".to_string();
        state.last_message = msg.clone();
        record_attempt(&mut state, "ERROR", &msg, None);
        let _ = save_state(&state);
        return Err(msg);
    }

    let jobs: Vec<OciJobSummary> = resp
        .json()
        .await
        .map_err(|e| format!("OCI list_jobs parse error: {e}"))?;

    if let Some(active) = jobs
        .iter()
        .find(|j| matches!(j.lifecycle_state.as_str(), "ACCEPTED" | "IN_PROGRESS" | "CANCELING"))
    {
        state.status = "JOB_IN_PROGRESS".to_string();
        state.last_job_ocid = Some(active.id.clone());
        state.last_message = format!(
            "Job {} is {}",
            &active.id[active.id.len().saturating_sub(8)..],
            active.lifecycle_state
        );
        let _ = save_state(&state);
        return Ok(state);
    }

    if let Some(latest) = jobs.first() {
        state.last_job_ocid = Some(latest.id.clone());
        if latest.lifecycle_state == "SUCCEEDED" {
            state.status = "ALLOCATED".to_string();
            state.allocated_at = Some(now.format("%Y-%m-%d %H:%M:%S UTC").to_string());
            state.last_status = "SUCCEEDED".to_string();
            let ok_msg = "Capacity acquired! Stack applied successfully.".to_string();
            state.last_message = ok_msg.clone();
            record_attempt(&mut state, "SUCCEEDED", &ok_msg, Some(&latest.id));
            let _ = save_state(&state);
            let _ = send_digest_email(config, db).await;
            return Ok(state);
        }
        if latest.lifecycle_state == "FAILED" {
            state.last_status = "FAILED".to_string();
            let detail = latest
                .lifecycle_details
                .clone()
                .unwrap_or_else(|| "Out of host capacity".to_string());
            state.last_message = detail.clone();
            if state.last_recorded_failed_job_ocid.as_deref() != Some(latest.id.as_str()) {
                record_attempt(&mut state, "FAILED", &detail, Some(&latest.id));
                state.last_recorded_failed_job_ocid = Some(latest.id.clone());
            }
        }
    }

    // 2. Pacing guard
    let min_spacing = state.min_spacing_sec.max(60);
    if !force_manual {
        if let Some(latest) = jobs.first() {
            if let Some(tc) = &latest.time_created {
                if let Ok(dt) = DateTime::parse_from_rfc3339(tc) {
                    let elapsed = (now - dt.with_timezone(&Utc)).num_seconds();
                    if elapsed < min_spacing {
                        let rem = min_spacing - elapsed;
                        state.status = "PACING".to_string();
                        state.last_message = format!("Next check in {}m {}s (429 pacing guard)", rem / 60, rem % 60);
                        let _ = save_state(&state);
                        return Ok(state);
                    }
                }
            }
        }
    }

    // 3. Create new APPLY job
    let create_path = "/20180917/jobs";
    let payload = serde_json::json!({
        "stackId": creds.stack_ocid,
        "displayName": format!("auto-alloc-{}", now.timestamp()),
        "operation": "APPLY",
        "jobOperationDetails": {
            "operation": "APPLY",
            "executionPlanStrategy": "AUTO_APPROVED"
        }
    });
    let body_bytes = serde_json::to_vec(&payload).map_err(|e| format!("payload error: {e}"))?;
    let date_hdr2 = Utc::now().format("%a, %d %b %Y %H:%M:%S GMT").to_string();
    let (auth_hdr2, sha_b64) = build_oci_auth_header(
        &creds,
        "POST",
        &host,
        create_path,
        &date_hdr2,
        Some(&body_bytes),
    )?;
    let mut create_req = client
        .post(format!("https://{host}{create_path}"))
        .header(DATE, &date_hdr2)
        .header(HOST, &host)
        .header(CONTENT_TYPE, "application/json")
        .header(AUTHORIZATION, auth_hdr2)
        .body(body_bytes);
    if let Some(sha) = sha_b64 {
        create_req = create_req.header("x-content-sha256", sha);
    }

    let create_resp = create_req
        .send()
        .await
        .map_err(|e| format!("OCI create_job failed: {e}"))?;

    if create_resp.status().as_u16() == 429 {
        state.consecutive_rate_limits += 1;
        let backoff = (300 * state.consecutive_rate_limits as i64).min(1200) + 25;
        state.rate_limited_until = Some((now + ChronoDuration::seconds(backoff)).to_rfc3339());
        let msg = format!("OCI 429 Too Many Requests (waiting {}m)", backoff / 60);
        state.status = "RATE_LIMIT".to_string();
        state.last_message = msg.clone();
        record_attempt(&mut state, "RATE_LIMIT", &msg, None);
    } else if create_resp.status().is_success() {
        let job_json: serde_json::Value = create_resp.json().await.unwrap_or_default();
        let job_id = job_json.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        state.total_attempts += 1;
        state.attempts_today += 1;
        state.consecutive_rate_limits = 0;
        state.rate_limited_until = None;
        state.last_job_created_at = Some(now.to_rfc3339());
        state.last_job_ocid = Some(job_id.clone());
        let short = if job_id.len() > 8 { &job_id[job_id.len() - 8..] } else { &job_id };
        state.status = "SEARCHING".to_string();
        state.last_message = format!("Created apply job {short}");
        record_attempt(&mut state, "TRIGGERED", "Apply job created, waiting for OCI capacity", Some(&job_id));
    } else {
        let st = create_resp.status();
        let body = create_resp.text().await.unwrap_or_default();
        let msg = if body.contains("Out of host capacity") {
            "Out of host capacity".to_string()
        } else {
            format!("OCI create_job HTTP {st}: {}", &body[..body.len().min(120)])
        };
        let err_status = if body.contains("Out of host capacity") {
            "FAILED".to_string()
        } else {
            "API_ERROR".to_string()
        };
        state.status = err_status.clone();
        state.last_message = msg.clone();
        record_attempt(&mut state, &err_status, &msg, None);
    }

    let _ = save_state(&state);
    Ok(state)
}

/// Spawn the background OCI allocator loop when `ENABLE_OCI_ALLOCATOR=true`.
pub fn start_oci_allocator(state: SharedState) {
    if !is_enabled_by_env() {
        info!("OCI Allocator addon disabled (set ENABLE_OCI_ALLOCATOR=true to activate)");
        return;
    }

    info!("Starting native Rust OCI Allocator background addon");
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(300));
        // Skip immediate burst on boot so server warmup finishes first
        interval.tick().await;
        loop {
            interval.tick().await;
            if let Err(e) = run_check_once(&state.config, &state.db, false).await {
                warn!("OCI Allocator cycle error: {}", e);
            }
        }
    });
}
