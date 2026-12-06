use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tokio::time::sleep;
use tracing::{error, info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppTarget {
    pub name: String,
    pub upstream_name: String,
    pub blue_port: u16,
    pub green_port: u16,
    pub health_path: String,
    pub nginx_upstream_conf: String,
    pub compose_file: String,
    pub container_prefix: String,
    #[serde(default)]
    pub bridge_interface: Option<String>,
    #[serde(default)]
    pub bridge_gateway: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchdogConfig {
    #[serde(default = "default_poll_secs")]
    pub poll_interval_secs: u64,
    #[serde(default = "default_failure_threshold")]
    pub failure_threshold: u32,
    #[serde(default = "default_success_threshold")]
    pub success_threshold: u32,
    #[serde(default = "default_recreate_cooldown")]
    pub recreate_cooldown_secs: u64,
    #[serde(default)]
    pub leader_health_url: Option<String>,
    #[serde(default)]
    pub litefs_promote_cmd: Option<String>,
    #[serde(default)]
    pub targets: Vec<AppTarget>,
}

fn default_poll_secs() -> u64 {
    15
}
fn default_failure_threshold() -> u32 {
    3
}
fn default_success_threshold() -> u32 {
    2
}
fn default_recreate_cooldown() -> u64 {
    300
}

impl Default for WatchdogConfig {
    fn default() -> Self {
        Self {
            poll_interval_secs: default_poll_secs(),
            failure_threshold: default_failure_threshold(),
            success_threshold: default_success_threshold(),
            recreate_cooldown_secs: default_recreate_cooldown(),
            leader_health_url: None,
            litefs_promote_cmd: None,
            targets: Vec::new(),
        }
    }
}

impl WatchdogConfig {
    pub fn config_path() -> PathBuf {
        if let Ok(explicit) = std::env::var("NEXUS_WATCHDOG_CONFIG") {
            let trimmed = explicit.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
        #[cfg(target_os = "linux")]
        {
            let sys_path = PathBuf::from("/etc/nexus/watchdog.json");
            if sys_path.exists() {
                return sys_path;
            }
        }
        let home = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join(".nexus").join("watchdog.json")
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

    pub fn save(&self) -> Result<PathBuf, String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&path, body).map_err(|e| e.to_string())?;
        Ok(path)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TargetStatusSnapshot {
    pub name: String,
    pub active_slot: String,
    pub active_port: u16,
    pub standby_slot: String,
    pub standby_port: u16,
    pub consecutive_failures: u32,
    pub consecutive_successes: u32,
    pub circuit_breaker_active: bool,
    pub active_healthy: bool,
    pub standby_healthy: bool,
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub consecutive_failures: u32,
    pub consecutive_successes: u32,
    pub active_slot: String,
    pub last_recreate: Option<Instant>,
    pub circuit_breaker_active: bool,
}

impl AppState {
    pub fn new(initial_slot: String) -> Self {
        Self {
            consecutive_failures: 0,
            consecutive_successes: 0,
            active_slot: initial_slot,
            last_recreate: None,
            circuit_breaker_active: false,
        }
    }
}

pub struct UnifiedWatchdog {
    config: WatchdogConfig,
    client: reqwest::Client,
    states: Arc<Mutex<HashMap<String, AppState>>>,
    leader_failures: Arc<Mutex<u32>>,
}

impl UnifiedWatchdog {
    pub fn new(config: WatchdogConfig) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(4))
            .build()
            .expect("Failed to initialize watchdog HTTP client");

        let mut initial_states = HashMap::new();
        for target in &config.targets {
            let active = detect_active_slot_from_nginx(&target.nginx_upstream_conf, target.green_port);
            initial_states.insert(target.name.clone(), AppState::new(active));
        }

        Self {
            config,
            client,
            states: Arc::new(Mutex::new(initial_states)),
            leader_failures: Arc::new(Mutex::new(0)),
        }
    }

    pub async fn run(&self) {
        let poll = Duration::from_secs(self.config.poll_interval_secs.max(5));
        info!(
            "Unified Rust Watchdog started. Monitoring {} target(s) every {:?}.",
            self.config.targets.len(),
            poll
        );
        let mut cycle: u64 = 0;

        loop {
            for target in &self.config.targets {
                self.process_target(target).await;
            }
            self.check_cluster_leader_health().await;

            cycle += 1;
            if cycle % 120 == 0 {
                run_disk_hygiene_pass();
            }
            sleep(poll).await;
        }
    }

    pub async fn snapshot(&self) -> Vec<TargetStatusSnapshot> {
        let states = self.states.lock().await;
        let mut out = Vec::new();
        for t in &self.config.targets {
            let st = states
                .get(&t.name)
                .cloned()
                .unwrap_or_else(|| AppState::new(detect_active_slot_from_nginx(&t.nginx_upstream_conf, t.green_port)));
            let standby = if st.active_slot == "green" { "blue" } else { "green" }.to_string();
            let active_port = if st.active_slot == "green" { t.green_port } else { t.blue_port };
            let standby_port = if standby == "green" { t.green_port } else { t.blue_port };
            let active_healthy = self.probe_endpoint(active_port, &t.health_path).await;
            let standby_healthy = self.probe_endpoint(standby_port, &t.health_path).await;
            out.push(TargetStatusSnapshot {
                name: t.name.clone(),
                active_slot: st.active_slot,
                active_port,
                standby_slot: standby,
                standby_port,
                consecutive_failures: st.consecutive_failures,
                consecutive_successes: st.consecutive_successes,
                circuit_breaker_active: st.circuit_breaker_active,
                active_healthy,
                standby_healthy,
            });
        }
        out
    }

    pub async fn manual_switch(&self, target_name: &str, target_slot: Option<&str>) -> Result<String, String> {
        let target = self
            .config
            .targets
            .iter()
            .find(|t| t.name == target_name)
            .ok_or_else(|| format!("Target '{}' not found in watchdog config", target_name))?;

        let current = detect_active_slot_from_nginx(&target.nginx_upstream_conf, target.green_port);
        let next_slot = match target_slot {
            Some(s) if s == "blue" || s == "green" => s.to_string(),
            Some(other) => return Err(format!("Invalid slot '{}'; expected 'blue' or 'green'", other)),
            None => {
                if current == "green" {
                    "blue".to_string()
                } else {
                    "green".to_string()
                }
            }
        };
        let next_port = if next_slot == "green" { target.green_port } else { target.blue_port };

        if !self.probe_endpoint(next_port, &target.health_path).await {
            return Err(format!(
                "Refusing switch: target '{}' slot '{}' on :{} failed health check",
                target.name, next_slot, next_port
            ));
        }

        switch_nginx_upstream(target, &next_slot, next_port)?;
        let mut states = self.states.lock().await;
        if let Some(st) = states.get_mut(&target.name) {
            st.active_slot = next_slot.clone();
            st.consecutive_failures = 0;
            st.consecutive_successes = 0;
        }
        Ok(format!(
            "Switched '{}' from '{}' to '{}' (:{})",
            target.name, current, next_slot, next_port
        ))
    }

    async fn check_cluster_leader_health(&self) {
        let Some(ref leader_url) = self.config.leader_health_url else {
            return;
        };
        let ok = match self.client.get(leader_url).send().await {
            Ok(resp) => resp.status().is_success(),
            Err(_) => false,
        };
        let mut fails = self.leader_failures.lock().await;
        if ok {
            *fails = 0;
            return;
        }
        *fails += 1;
        warn!(
            "[Cluster-Quorum] Leader health probe '{}' failed ({}/{})",
            leader_url, *fails, self.config.failure_threshold
        );
        if *fails >= self.config.failure_threshold {
            if let Some(ref cmd) = self.config.litefs_promote_cmd {
                warn!("[Cluster-Quorum] Triggering atomic LiteFS + Quorum promotion command...");
                let _ = Command::new("sh").args(["-c", cmd]).output();
            }
            *fails = 0;
        }
    }

    async fn process_target(&self, target: &AppTarget) {
        if let (Some(bridge), Some(gw)) = (&target.bridge_interface, &target.bridge_gateway) {
            ensure_bridge_network(bridge, gw);
        }

        let mut states_guard = self.states.lock().await;
        let state = states_guard
            .entry(target.name.clone())
            .or_insert_with(|| AppState::new(detect_active_slot_from_nginx(&target.nginx_upstream_conf, target.green_port)));

        let active_slot = state.active_slot.clone();
        let standby_slot = if active_slot == "green" { "blue" } else { "green" }.to_string();
        let active_port = if active_slot == "green" { target.green_port } else { target.blue_port };
        let standby_port = if standby_slot == "green" { target.green_port } else { target.blue_port };

        if self.probe_endpoint(active_port, &target.health_path).await {
            if state.consecutive_failures > 0 {
                info!("[{}] Active slot '{}' on :{} recovered.", target.name, active_slot, active_port);
            }
            state.consecutive_failures = 0;
            state.circuit_breaker_active = false;
            return;
        }

        state.consecutive_failures += 1;
        warn!(
            "[{}] Active slot '{}' on :{} failed health check #{}/{}",
            target.name, active_slot, active_port, state.consecutive_failures, self.config.failure_threshold
        );

        if state.consecutive_failures < self.config.failure_threshold {
            return;
        }

        if self.probe_endpoint(standby_port, &target.health_path).await {
            state.consecutive_successes += 1;
            info!(
                "[{}] Standby slot '{}' on :{} healthy ({}/{}).",
                target.name, standby_slot, standby_port, state.consecutive_successes, self.config.success_threshold
            );
            if state.consecutive_successes >= self.config.success_threshold {
                info!("[{}] Failing over '{}' -> '{}'", target.name, active_slot, standby_slot);
                if let Err(e) = switch_nginx_upstream(target, &standby_slot, standby_port) {
                    error!("[{}] Failed to switch Nginx upstream: {}", target.name, e);
                    return;
                }
                state.active_slot = standby_slot;
                state.consecutive_failures = 0;
                state.consecutive_successes = 0;
                state.circuit_breaker_active = false;
            }
            return;
        }

        state.consecutive_successes = 0;
        let cooldown = Duration::from_secs(self.config.recreate_cooldown_secs);
        let can_recreate = match state.last_recreate {
            None => true,
            Some(last) => last.elapsed() >= cooldown,
        };

        if !can_recreate {
            if !state.circuit_breaker_active {
                error!(
                    "[{}] Circuit breaker TRIP: recreate on cooldown ({:?}).",
                    target.name, cooldown
                );
                state.circuit_breaker_active = true;
            }
            return;
        }

        info!("[{}] Attempting container recreate for '{}-{}'...", target.name, target.container_prefix, active_slot);
        state.last_recreate = Some(Instant::now());
        recreate_container(&target.compose_file, &format!("{}-{}", target.container_prefix, active_slot));

        sleep(Duration::from_secs(4)).await;
        if self.probe_endpoint(active_port, &target.health_path).await {
            info!("[{}] Recovered active slot '{}'.", target.name, active_slot);
            state.consecutive_failures = 0;
            state.circuit_breaker_active = false;
        } else {
            error!("[{}] CRITICAL: Slot '{}' could not be recovered.", target.name, active_slot);
        }
    }

    async fn probe_endpoint(&self, port: u16, path: &str) -> bool {
        let url = format!("http://127.0.0.1:{}{}", port, path);
        match self.client.get(&url).send().await {
            Ok(resp) => {
                if resp.status().is_success() {
                    if let Ok(text) = resp.text().await {
                        return text.contains("healthy")
                            || text.contains("ok")
                            || text.contains("\"status\":\"ok\"")
                            || text.contains("200")
                            || text.trim().is_empty();
                    }
                    return true;
                }
                false
            }
            Err(_) => false,
        }
    }
}

pub fn detect_active_slot_from_nginx(conf_path: &str, green_port: u16) -> String {
    if let Ok(content) = fs::read_to_string(conf_path) {
        if content.contains(&format!("127.0.0.1:{}", green_port)) {
            return "green".to_string();
        }
    }
    "blue".to_string()
}

fn ensure_bridge_network(bridge: &str, gateway: &str) {
    if Path::new(&format!("/sys/class/net/{}", bridge)).exists() {
        if let Ok(out) = Command::new("ip").args(["-4", "addr", "show", "dev", bridge]).output() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if !stdout.contains("inet ") {
                warn!("[Network-Guard] Docker bridge '{}' missing IPv4. Healing to {}...", bridge, gateway);
                let _ = Command::new("ip").args(["addr", "add", gateway, "dev", bridge]).output();
                let _ = Command::new("ip").args(["link", "set", bridge, "up"]).output();
            }
        }
    }
}

fn switch_nginx_upstream(target: &AppTarget, slot: &str, port: u16) -> Result<(), String> {
    let conf = format!(
        "# Nexus Unified Watchdog Managed Upstream\nupstream {} {{\n    server 127.0.0.1:{} max_fails=2 fail_timeout=5s;\n    keepalive 32;\n}}\n",
        target.upstream_name, port
    );
    let tmp_path = std::env::temp_dir().join(format!("upstream_{}.conf", target.name));
    fs::write(&tmp_path, conf).map_err(|e| format!("Failed writing temp nginx conf: {}", e))?;

    let copy_out = Command::new("cp")
        .args([tmp_path.to_string_lossy().as_ref(), &target.nginx_upstream_conf])
        .output()
        .map_err(|e| format!("Failed copying nginx conf: {}", e))?;
    if !copy_out.status.success() {
        return Err(String::from_utf8_lossy(&copy_out.stderr).to_string());
    }

    let test_out = Command::new("nginx").arg("-t").output();
    if let Ok(out) = test_out {
        if !out.status.success() {
            return Err(format!("nginx -t failed: {}", String::from_utf8_lossy(&out.stderr)));
        }
    }
    let _ = Command::new("nginx").args(["-s", "reload"]).output();
    info!("[{}] Switched upstream '{}' to '{}' on :{}", target.name, target.upstream_name, slot, port);
    Ok(())
}

fn recreate_container(compose_file: &str, service_name: &str) {
    let _ = Command::new("docker")
        .args([
            "compose",
            "-f",
            compose_file,
            "up",
            "-d",
            "--force-recreate",
            "--no-deps",
            service_name,
        ])
        .output();
}

fn run_disk_hygiene_pass() {
    #[cfg(target_os = "linux")]
    let usage_pct = Command::new("df")
        .args(["--output=pcent", "/"])
        .output()
        .ok()
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .nth(1)
                .and_then(|l| l.trim().trim_end_matches('%').parse::<u32>().ok())
        })
        .unwrap_or(0);

    #[cfg(not(target_os = "linux"))]
    let usage_pct: u32 = 0;

    if usage_pct >= 85 {
        warn!("[Disk-Hygiene] Root filesystem at {}% (>= 85%). Pruning dangling Docker layers...", usage_pct);
        let _ = Command::new("docker").args(["image", "prune", "-f"]).output();
        let _ = Command::new("docker").args(["builder", "prune", "-f", "--keep-storage=512MB"]).output();
    } else {
        let _ = Command::new("docker").args(["image", "prune", "-f"]).output();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_watchdog_config_roundtrip() {
        let cfg = WatchdogConfig {
            poll_interval_secs: 15,
            failure_threshold: 3,
            success_threshold: 2,
            recreate_cooldown_secs: 300,
            leader_health_url: Some("http://100.64.0.1:3002/health".into()),
            litefs_promote_cmd: None,
            targets: vec![AppTarget {
                name: "demo-app".into(),
                upstream_name: "demo_backend".into(),
                blue_port: 3001,
                green_port: 3004,
                health_path: "/health".into(),
                nginx_upstream_conf: "/etc/nginx/conf.d/upstream_demo.conf".into(),
                compose_file: "/srv/demo/docker-compose.yml".into(),
                container_prefix: "demo-app".into(),
                bridge_interface: None,
                bridge_gateway: None,
            }],
        };
        let raw = serde_json::to_string(&cfg).expect("serialize");
        let back: WatchdogConfig = serde_json::from_str(&raw).expect("deserialize");
        assert_eq!(back.poll_interval_secs, 15);
        assert_eq!(back.targets.len(), 1);
        assert_eq!(back.targets[0].upstream_name, "demo_backend");
    }
}
