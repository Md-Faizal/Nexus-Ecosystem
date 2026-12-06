use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TailscalePeer {
    pub id: String,
    pub hostname: String,
    pub dns_name: String,
    pub tailscale_ips: Vec<String>,
    pub os: String,
    pub online: bool,
    pub tags: Vec<String>,
}

impl TailscalePeer {
    /// Returns the preferred Tailscale address (IPv4 100.x.y.z first, then MagicDNS name).
    pub fn preferred_addr(&self) -> Option<String> {
        if let Some(ipv4) = self.tailscale_ips.iter().find(|ip| !ip.contains(':')) {
            return Some(ipv4.clone());
        }
        let trimmed = self.dns_name.trim_end_matches('.');
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
        self.tailscale_ips.first().cloned()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TailscaleStatus {
    pub backend_state: String,
    pub magic_dns_suffix: String,
    pub self_node: Option<TailscalePeer>,
    pub peers: Vec<TailscalePeer>,
}

impl TailscaleStatus {
    pub fn is_running(&self) -> bool {
        self.backend_state.eq_ignore_ascii_case("Running")
    }
}

#[derive(Debug, Deserialize)]
struct RawTailscaleStatus {
    #[serde(rename = "BackendState", default)]
    backend_state: String,
    #[serde(rename = "MagicDNSSuffix", default)]
    magic_dns_suffix: String,
    #[serde(rename = "Self")]
    self_node: Option<RawTailscalePeer>,
    #[serde(rename = "Peer", default)]
    peer: HashMap<String, RawTailscalePeer>,
}

#[derive(Debug, Deserialize)]
struct RawTailscalePeer {
    #[serde(rename = "ID", default)]
    id: String,
    #[serde(rename = "HostName", default)]
    hostname: String,
    #[serde(rename = "DNSName", default)]
    dns_name: String,
    #[serde(rename = "TailscaleIPs", default)]
    tailscale_ips: Vec<String>,
    #[serde(rename = "OS", default)]
    os: String,
    #[serde(rename = "Online", default)]
    online: bool,
    #[serde(rename = "Tags", default)]
    tags: Option<Vec<String>>,
}

impl From<RawTailscalePeer> for TailscalePeer {
    fn from(raw: RawTailscalePeer) -> Self {
        Self {
            id: raw.id,
            hostname: raw.hostname,
            dns_name: raw.dns_name.trim_end_matches('.').to_string(),
            tailscale_ips: raw.tailscale_ips,
            os: raw.os,
            online: raw.online,
            tags: raw.tags.unwrap_or_default(),
        }
    }
}

pub fn parse_tailscale_status_json(raw_json: &str) -> Result<TailscaleStatus, String> {
    let parsed: RawTailscaleStatus =
        serde_json::from_str(raw_json).map_err(|e| format!("Invalid tailscale status JSON: {}", e))?;
    let mut peers: Vec<TailscalePeer> = parsed.peer.into_values().map(TailscalePeer::from).collect();
    peers.sort_by(|a, b| a.hostname.cmp(&b.hostname));
    Ok(TailscaleStatus {
        backend_state: parsed.backend_state,
        magic_dns_suffix: parsed.magic_dns_suffix,
        self_node: parsed.self_node.map(TailscalePeer::from),
        peers,
    })
}

/// Queries the local Tailscale daemon via `tailscale status --json`.
pub async fn query_tailscale_status() -> Result<TailscaleStatus, String> {
    let output = Command::new("tailscale")
        .args(["status", "--json"])
        .output()
        .await
        .map_err(|e| format!("Tailscale CLI unavailable: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("tailscale status failed: {}", stderr.trim()));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_tailscale_status_json(&stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_tailscale_status() {
        let sample = r#"{
            "BackendState": "Running",
            "MagicDNSSuffix": "tail1234.ts.net",
            "Self": {
                "ID": "nSelf",
                "HostName": "edge-node",
                "DNSName": "edge-node.tail1234.ts.net.",
                "TailscaleIPs": ["100.64.0.10", "fd7a:115c:a1e0::10"],
                "OS": "windows",
                "Online": true
            },
            "Peer": {
                "key1": {
                    "ID": "nPeer1",
                    "HostName": "cloud-hub",
                    "DNSName": "cloud-hub.tail1234.ts.net.",
                    "TailscaleIPs": ["100.64.0.1"],
                    "OS": "linux",
                    "Online": true,
                    "Tags": ["tag:cloud"]
                }
            }
        }"#;
        let st = parse_tailscale_status_json(sample).expect("parse sample");
        assert!(st.is_running());
        assert_eq!(st.peers.len(), 1);
        assert_eq!(st.peers[0].dns_name, "cloud-hub.tail1234.ts.net");
        assert_eq!(st.peers[0].preferred_addr().as_deref(), Some("100.64.0.1"));
    }
}
