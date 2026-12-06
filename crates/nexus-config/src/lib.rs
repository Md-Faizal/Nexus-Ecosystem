//! Unified Nexus Node Configuration Schema.
//! Consolidates node identity, Tailscale/mDNS fallback, Watchdog targets, and Survivor settings
//! into one single-source-of-truth config contract (`/etc/nexus/agent.json` or `~/.nexus/agent.json`).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedNodeConfig {
    pub node_id: String,
    pub hostname: String,
    pub role: String,
    pub tier: String,
    #[serde(default)]
    pub hubs: Vec<String>,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub lan_secret: Option<String>,
    #[serde(default = "default_true")]
    pub prefer_tailscale: bool,
    #[serde(default)]
    pub force_mdns_fallback: bool,
    #[serde(default)]
    pub features: HashMap<String, bool>,
}

fn default_true() -> bool {
    true
}

impl Default for UnifiedNodeConfig {
    fn default() -> Self {
        Self {
            node_id: String::new(),
            hostname: String::new(),
            role: "peer".to_string(),
            tier: "edge".to_string(),
            hubs: Vec::new(),
            token: None,
            lan_secret: None,
            prefer_tailscale: true,
            force_mdns_fallback: false,
            features: HashMap::new(),
        }
    }
}

impl UnifiedNodeConfig {
    pub fn default_path() -> PathBuf {
        #[cfg(target_os = "linux")]
        {
            let sys = PathBuf::from("/etc/nexus/agent.json");
            if sys.exists() {
                return sys;
            }
        }
        let home = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join(".nexus").join("agent.json")
    }

    pub fn load_from(path: &PathBuf) -> Result<Self, String> {
        let raw = fs::read_to_string(path).map_err(|e| format!("Failed reading config: {}", e))?;
        serde_json::from_str(&raw).map_err(|e| format!("Invalid config JSON: {}", e))
    }

    pub fn save_to(&self, path: &PathBuf) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, body).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_config_roundtrip() {
        let cfg = UnifiedNodeConfig {
            node_id: "node-1".into(),
            hostname: "host-1".into(),
            role: "peer".into(),
            tier: "cloud".into(),
            hubs: vec!["wss://faizal.uk/api/mesh/ws".into()],
            token: None,
            lan_secret: Some("secret".into()),
            prefer_tailscale: true,
            force_mdns_fallback: false,
            features: HashMap::new(),
        };
        let json = serde_json::to_string(&cfg).unwrap();
        let back: UnifiedNodeConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.node_id, "node-1");
        assert!(back.prefer_tailscale);
    }
}
