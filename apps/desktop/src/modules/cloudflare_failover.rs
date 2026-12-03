use serde::{Deserialize, Serialize};
use std::fs;
use std::net::{IpAddr, UdpSocket};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::Mutex;
use tracing::{info, warn};

static CLOUDFLARED_CHILD: Mutex<Option<Child>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CloudflareDnsTarget {
    pub record_id: String,
    pub name: String,
    /// `"CNAME"` (for cloudflared tunnel) or `"AAAA"` (for dynamic global IPv6)
    pub record_type: String,
    pub proxied: bool,
    pub ttl: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudflareFailoverConfig {
    pub api_token: String,
    pub zone_id: String,
    /// `<tunnel_uuid>.cfargotunnel.com` target for CNAME records
    pub tunnel_cname_target: Option<String>,
    /// Cloudflared connector token
    pub cloudflared_token: Option<String>,
    /// Optional explicit IPv6 override; auto-detected when None
    pub enable_ipv6_ddns: bool,
    pub records: Vec<CloudflareDnsTarget>,
}

impl Default for CloudflareFailoverConfig {
    fn default() -> Self {
        Self {
            api_token: std::env::var("CF_API_TOKEN").unwrap_or_default(),
            zone_id: std::env::var("CF_ZONE_ID").unwrap_or_default(),
            tunnel_cname_target: std::env::var("CF_TUNNEL_CNAME").ok(),
            cloudflared_token: std::env::var("CF_TUNNEL_TOKEN").ok(),
            enable_ipv6_ddns: true,
            records: Vec::new(),
        }
    }
}

impl CloudflareFailoverConfig {
    pub fn config_path() -> PathBuf {
        let home = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join(".nexus").join("cloudflare.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if path.exists() {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(cfg) = serde_json::from_str::<Self>(&raw) {
                    return cfg;
                }
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let body = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&path, body).map_err(|e| e.to_string())
    }
}

/// Detects the machine's active globally routable IPv6 address without shelling out.
/// Works seamlessly across sessions even when ISP rotates dynamic /64 prefixes on reboot.
pub fn detect_global_ipv6() -> Option<String> {
    let sock = UdpSocket::bind("[::]:0").ok()?;
    sock.connect("[2606:4700:4700::1111]:80").ok()?;
    let local = sock.local_addr().ok()?;
    match local.ip() {
        IpAddr::V6(v6) => {
            if v6.is_loopback() || v6.is_unspecified() || v6.is_unicast_link_local() {
                None
            } else {
                Some(v6.to_string())
            }
        }
        _ => None,
    }
}

pub fn ensure_cloudflared_running(token: &str) -> Result<(), String> {
    if token.trim().is_empty() {
        return Err("Empty cloudflared token".into());
    }
    let mut guard = CLOUDFLARED_CHILD.lock().map_err(|e| e.to_string())?;
    if let Some(ref mut child) = *guard {
        if let Ok(None) = child.try_wait() {
            return Ok(());
        }
    }
    let child = Command::new("cloudflared")
        .args(["tunnel", "--no-autoupdate", "run", "--token", token.trim()])
        .spawn()
        .map_err(|e| format!("Failed to launch cloudflared: {}", e))?;
    info!("Started standby cloudflared tunnel connector (PID: {})", child.id());
    *guard = Some(child);
    Ok(())
}

pub fn stop_cloudflared() {
    if let Ok(mut guard) = CLOUDFLARED_CHILD.lock() {
        if let Some(mut child) = guard.take() {
            let _ = child.kill();
            info!("Stopped standby cloudflared connector");
        }
    }
}

/// Invoked ONLY by the elected Quorum Leader during failover (or on IPv6 session change).
pub async fn apply_failover_routing(cfg: &CloudflareFailoverConfig) -> Result<Vec<String>, String> {
    if let Some(ref tok) = cfg.cloudflared_token {
        if !tok.trim().is_empty() {
            if let Err(e) = ensure_cloudflared_running(tok) {
                warn!("cloudflared startup notice: {}", e);
            }
        }
    }

    if cfg.api_token.trim().is_empty() || cfg.zone_id.trim().is_empty() {
        return Err("Cloudflare API token or zone_id not configured".into());
    }

    let ipv6_now = if cfg.enable_ipv6_ddns {
        detect_global_ipv6()
    } else {
        None
    };

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    let mut updated_records = Vec::new();

    for rec in &cfg.records {
        let content = match rec.record_type.to_uppercase().as_str() {
            "CNAME" => match cfg.tunnel_cname_target {
                Some(ref cname) if !cname.trim().is_empty() => cname.clone(),
                _ => continue,
            },
            "AAAA" => match ipv6_now {
                Some(ref ip6) => ip6.clone(),
                None => continue,
            },
            _ => continue,
        };

        let url = format!(
            "https://api.cloudflare.com/client/v4/zones/{}/dns_records/{}",
            cfg.zone_id.trim(),
            rec.record_id.trim()
        );
        let body = serde_json::json!({
            "type": rec.record_type.to_uppercase(),
            "name": rec.name,
            "content": content,
            "ttl": rec.ttl.max(60),
            "proxied": rec.proxied,
        });

        let resp = client
            .patch(&url)
            .bearer_auth(cfg.api_token.trim())
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Cloudflare PATCH {} failed: {}", rec.name, e))?;

        if resp.status().is_success() {
            info!("Cloudflare DNS updated: {} ({}) -> {}", rec.name, rec.record_type, content);
            updated_records.push(format!("{} -> {}", rec.name, content));
        } else {
            let txt = resp.text().await.unwrap_or_default();
            warn!("Cloudflare DNS error for {}: {}", rec.name, txt);
        }
    }

    Ok(updated_records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloudflare_config_defaults_load_cleanly() {
        let cfg = CloudflareFailoverConfig::default();
        assert!(cfg.enable_ipv6_ddns);
    }
}
