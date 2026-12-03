use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AppCategory {
    Core,
    App,
    Game,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AppFailoverPolicy {
    /// Cloud primary/standby while any cloud node is online; edge only during total outage (or overflow).
    CloudFirst,
    /// Eligible to run & balance across any synced node.
    LoadBalance,
    /// Started manually or on-demand for games/fun workloads.
    OnDemand,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PortMapping {
    pub host_port: u16,
    pub container_port: u16,
    /// `"tcp"` | `"udp"` | `"http"`
    pub protocol: String,
    #[serde(default)]
    pub public_tunnel: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TunnelRouteSpec {
    pub service_id: String,
    pub bind_port: u16,
    pub target_port: u16,
    /// `"tcp"` | `"udp"` | `"http"`
    pub protocol: String,
}

/// Unified Store catalog item representing one of Nexus Fleet's Docker + SQLite workloads.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StoreAppSpec {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: AppCategory,
    pub docker_image: String,
    /// Architecture markers (e.g. `["x86_64"]` for all current Docker workloads).
    pub supported_arches: Vec<String>,
    pub ports: Vec<PortMapping>,
    pub sqlite_db_paths: Vec<String>,
    #[serde(default)]
    pub save_dirs: Vec<String>,
    pub min_ram_mb: u64,
    pub requires_public_ip: bool,
    pub oidc_app_id: Option<String>,
    pub failover_policy: AppFailoverPolicy,
    pub version: String,
    #[serde(default)]
    pub is_core_three: bool,
    #[serde(default)]
    pub long_description: String,
    #[serde(default)]
    pub developer: String,
    #[serde(default)]
    pub changelog: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub disk_size_mb: u64,
    #[serde(default)]
    pub launch_url: Option<String>,
    #[serde(default)]
    pub repo_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NodeAppState {
    pub node_id: String,
    pub app_id: String,
    pub installed_version: String,
    /// `"installed"` | `"running"` | `"stopped"` | `"updating"` | `"error"`
    pub container_status: String,
    pub last_synced_epoch: u64,
    pub last_synced_at: Option<String>,
    pub serving_port: Option<u16>,
    pub is_active_writer: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AppLifecycleAction {
    Install,
    Start,
    Stop,
    Restart,
    Uninstall,
    SyncState,
    Upgrade,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppInstallPayload {
    pub command_id: String,
    pub app: StoreAppSpec,
    pub env_secrets: HashMap<String, String>,
    pub snapshot_urls: Vec<String>,
    pub db_epoch: u64,
    pub start_after_install: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppActionPayload {
    pub command_id: String,
    pub app_id: String,
    pub action: AppLifecycleAction,
    pub target_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppStatusReportPayload {
    pub app_id: String,
    pub installed_version: String,
    pub state: String,
    pub container_id: Option<String>,
    pub db_epoch: u64,
    pub db_sha256: Option<String>,
    pub healthy: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DbSyncNoticePayload {
    pub app_id: String,
    pub db_name: String,
    pub epoch: u64,
    pub sha256: String,
    pub size_bytes: u64,
    pub source_node_id: String,
    pub storage_uri: String,
}
