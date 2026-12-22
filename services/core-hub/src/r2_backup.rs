//! Direct Cloudflare R2 SQLite backup addon (zero extra daemon / no Litestream).
//!
//! Uses `rusqlite::backup::Backup` (already bundled) to produce a consistent
//! online snapshot of the live SQLite database and uploads it via HTTPS PUT
//! with AWS Signature Version 4 directly to Cloudflare R2.
//!
//! Enabled only when `ENABLE_R2_BACKUP=true` and all R2 env vars are set:
//!   - `R2_ACCOUNT_ID`
//!   - `R2_BUCKET`
//!   - `R2_ACCESS_KEY_ID`
//!   - `R2_SECRET_ACCESS_KEY`
//! Optional:
//!   - `R2_BACKUP_INTERVAL_SECS` (default: 21600 = 6 hours, min: 300)
//!   - `R2_BACKUP_PREFIX`        (default: `backups/<node_name>`)

use chrono::Utc;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use rusqlite::{backup::Backup, Connection};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::Duration;
use tracing::{info, warn};

use crate::state::SharedState;

#[derive(Debug, Clone)]
pub struct R2Config {
    pub account_id: String,
    pub bucket: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    pub prefix: String,
    pub interval_secs: u64,
}

impl R2Config {
    pub fn from_env(node_name: &str) -> Option<Self> {
        let enabled = matches!(
            std::env::var("ENABLE_R2_BACKUP")
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
                .as_str(),
            "1" | "true" | "yes" | "on"
        );
        if !enabled {
            return None;
        }
        let account_id = std::env::var("R2_ACCOUNT_ID").ok()?.trim().to_string();
        let bucket = std::env::var("R2_BUCKET").ok()?.trim().to_string();
        let access_key_id = std::env::var("R2_ACCESS_KEY_ID").ok()?.trim().to_string();
        let secret_access_key = std::env::var("R2_SECRET_ACCESS_KEY").ok()?.trim().to_string();
        if account_id.is_empty() || bucket.is_empty() || access_key_id.is_empty() || secret_access_key.is_empty() {
            return None;
        }
        let prefix = std::env::var("R2_BACKUP_PREFIX")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("backups/{node_name}"));
        let interval_secs = std::env::var("R2_BACKUP_INTERVAL_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|v| *v >= 300)
            .unwrap_or(21_600);
        Some(Self {
            account_id,
            bucket,
            access_key_id,
            secret_access_key,
            prefix: prefix.trim_matches('/').to_string(),
            interval_secs,
        })
    }
}

/// RFC 2104 HMAC-SHA256 using the already-bundled `sha2` crate (zero extra deps).
fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    const BLOCK_SIZE: usize = 64;
    let mut k_pad = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let digest = Sha256::digest(key);
        k_pad[..32].copy_from_slice(&digest);
    } else {
        k_pad[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; BLOCK_SIZE];
    let mut opad = [0x5cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        ipad[i] ^= k_pad[i];
        opad[i] ^= k_pad[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    let res = outer.finalize();

    let mut out = [0u8; 32];
    out.copy_from_slice(&res);
    out
}

fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

/// Take a consistent online backup of `src_db` into a temp file and return its bytes.
fn snapshot_sqlite_bytes(src_path: &Path) -> Result<Vec<u8>, String> {
    let tmp_path = std::env::temp_dir().join(format!("nexus-r2-snap-{}.db", uuid::Uuid::new_v4()));
    let src = Connection::open(src_path).map_err(|e| format!("open src db failed: {e}"))?;
    let mut dst = Connection::open(&tmp_path).map_err(|e| format!("open tmp db failed: {e}"))?;
    {
        let backup = Backup::new(&src, &mut dst).map_err(|e| format!("backup init failed: {e}"))?;
        backup
            .run_to_completion(100, Duration::from_millis(10), None)
            .map_err(|e| format!("backup run failed: {e}"))?;
    }
    drop(dst);
    let bytes = std::fs::read(&tmp_path).map_err(|e| format!("read tmp snapshot failed: {e}"))?;
    let _ = std::fs::remove_file(&tmp_path);
    Ok(bytes)
}

pub async fn upload_backup_once(cfg: &R2Config, db_path: &Path) -> Result<String, String> {
    let path_owned = db_path.to_path_buf();
    let payload = tokio::task::spawn_blocking(move || snapshot_sqlite_bytes(&path_owned))
        .await
        .map_err(|e| format!("snapshot join error: {e}"))??;

    let now = Utc::now();
    let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date_stamp = now.format("%Y%m%d").to_string();
    let region = "auto";
    let service = "s3";

    let file_name = db_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("cluster_hub.db");
    let object_key = format!(
        "{}/{}-{}.db",
        cfg.prefix,
        now.format("%Y%m%d-%H%M%S"),
        file_name
    );

    let host = format!("{}.r2.cloudflarestorage.com", cfg.account_id);
    let canonical_uri = format!("/{}/{}", cfg.bucket, object_key);
    let payload_hash = sha256_hex(&payload);

    let canonical_headers = format!(
        "host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n"
    );
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";
    let canonical_request = format!(
        "PUT\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );

    let credential_scope = format!("{date_stamp}/{region}/{service}/aws4_request");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );

    let k_date = hmac_sha256(format!("AWS4{}", cfg.secret_access_key).as_bytes(), date_stamp.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, service.as_bytes());
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let signature = hex::encode(hmac_sha256(&k_signing, string_to_sign.as_bytes()));

    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={}/{credential_scope}, SignedHeaders={signed_headers}, Signature={signature}",
        cfg.access_key_id
    );

    let url = format!("https://{host}{canonical_uri}");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("http client error: {e}"))?;

    let resp = client
        .put(&url)
        .header("x-amz-content-sha256", &payload_hash)
        .header("x-amz-date", &amz_date)
        .header(CONTENT_TYPE, "application/x-sqlite3")
        .header(AUTHORIZATION, authorization)
        .body(payload)
        .send()
        .await
        .map_err(|e| format!("R2 upload error: {e}"))?;

    if !resp.status().is_success() {
        let st = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("R2 HTTP {st}: {}", &text[..text.len().min(160)]));
    }

    Ok(object_key)
}

/// Spawn scheduled direct Cloudflare R2 SQLite backups when `ENABLE_R2_BACKUP=true`.
pub fn start_r2_backup_worker(state: SharedState) {
    let Some(cfg) = R2Config::from_env(&state.config.node_name) else {
        info!("Direct Cloudflare R2 backup disabled (set ENABLE_R2_BACKUP=true + R2_* env vars to enable)");
        return;
    };

    info!(
        "Starting direct Cloudflare R2 SQLite backup worker (bucket={}, interval={}s)",
        cfg.bucket, cfg.interval_secs
    );
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(cfg.interval_secs));
        interval.tick().await; // skip immediate boot tick
        loop {
            interval.tick().await;
            match upload_backup_once(&cfg, &state.config.db_path).await {
                Ok(key) => info!("R2 SQLite backup uploaded: {}", key),
                Err(e) => warn!("R2 SQLite backup failed: {}", e),
            }
        }
    });
}
