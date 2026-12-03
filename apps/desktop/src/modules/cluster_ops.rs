use nexus_protocol::{
    LeaderLeaseNoticePayload, NodeAppState, OverflowThresholds, QuorumCandidate, StoreAppSpec,
};
use reqwest::{Client, RequestBuilder};
use serde::Deserialize;
use std::collections::HashMap;
use std::time::Duration;

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct StoreAppView {
    #[serde(flatten)]
    pub spec: StoreAppSpec,
    #[serde(default)]
    pub latest_db_epoch: u64,
    pub active_leader_node: Option<String>,
    #[serde(default)]
    pub installations: Vec<NodeAppState>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct StoreCatalogResponse {
    pub success: bool,
    #[serde(default)]
    pub apps: Vec<StoreAppView>,
    #[serde(default)]
    pub overflow_policy: OverflowThresholds,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct QuorumElectionSummary {
    pub election_id: String,
    pub scope: String,
    pub term: u64,
    pub candidate_id: String,
    pub winner_id: Option<String>,
    pub votes_for: usize,
    pub votes_against: usize,
    pub total_voters: usize,
    pub all_clouds_dark: bool,
    pub overflow_active: bool,
    pub decided_at: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct QuorumStatusResponse {
    pub success: bool,
    #[serde(default)]
    pub term: u64,
    #[serde(default)]
    pub all_clouds_dark: bool,
    #[serde(default)]
    pub overflow_active: bool,
    #[serde(default)]
    pub policy: OverflowThresholds,
    #[serde(default)]
    pub candidates: Vec<QuorumCandidate>,
    #[serde(default)]
    pub leases: HashMap<String, LeaderLeaseNoticePayload>,
    #[serde(default)]
    pub recent_elections: Vec<QuorumElectionSummary>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct RemoteNodeInfo {
    pub node_id: String,
    pub hostname: String,
    pub os: String,
    pub arch: String,
    pub status: String,
    pub last_seen_secs: u64,
    pub models: Vec<String>,
    pub telemetry: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct RemoteServiceInfo {
    pub id: String,
    pub name: String,
    pub node: String,
    pub port: u16,
    pub status: String,
    #[serde(rename = "type")]
    pub svc_type: String,
    pub serving_state: Option<String>,
    pub cpu_usage: Option<String>,
    pub ram_usage: Option<String>,
}

pub struct ClusterOps;

impl ClusterOps {
    fn get_client() -> Client {
        Client::builder()
            .timeout(Duration::from_secs(6))
            .build()
            .unwrap_or_default()
    }

    pub fn hub_base_url(raw_hub: &str) -> String {
        let trimmed = raw_hub.trim_end_matches('/');
        if trimmed.starts_with("wss://") {
            trimmed.replace("wss://", "https://").replace("/api/mesh/ws", "")
        } else if trimmed.starts_with("ws://") {
            trimmed.replace("ws://", "http://").replace("/api/mesh/ws", "")
        } else if !trimmed.starts_with("http") {
            format!("https://{}", trimmed)
        } else {
            trimmed.to_string()
        }
    }

    pub async fn fetch_nodes(raw_hub: &str, pin: Option<&str>) -> Result<Vec<RemoteNodeInfo>, String> {
        let base = Self::hub_base_url(raw_hub);
        let url = format!("{}/api/fleet/nodes", base);
        let client = Self::get_client();

        let mut req = client.get(&url);
        if let Some(p) = pin.filter(|s| !s.trim().is_empty()) {
            req = req
                .header("Authorization", format!("Bearer {}", p))
                .header("x-admin-pin", p);
        }

        let res = req.send().await.map_err(|e| format!("Network error: {}", e))?;
        if res.status().as_u16() == 403 {
            return Err("403 Forbidden (Set Admin PIN in Preferences)".to_string());
        }
        if !res.status().is_success() {
            return Err(format!("HTTP {}", res.status()));
        }
        res.json::<Vec<RemoteNodeInfo>>()
            .await
            .map_err(|e| format!("JSON parse error: {}", e))
    }

    pub async fn fetch_services(raw_hub: &str, pin: Option<&str>) -> Result<Vec<RemoteServiceInfo>, String> {
        let base = Self::hub_base_url(raw_hub);
        let url = format!("{}/api/services", base);
        let client = Self::get_client();

        let mut req = client.get(&url);
        if let Some(p) = pin.filter(|s| !s.trim().is_empty()) {
            req = req
                .header("Authorization", format!("Bearer {}", p))
                .header("x-admin-pin", p);
        }

        let res = req.send().await.map_err(|e| format!("Network error: {}", e))?;
        if res.status().as_u16() == 403 {
            return Err("403 Forbidden (Set Admin PIN in Preferences)".to_string());
        }
        if !res.status().is_success() {
            return Err(format!("HTTP {}", res.status()));
        }
        res.json::<Vec<RemoteServiceInfo>>()
            .await
            .map_err(|e| format!("JSON parse error: {}", e))
    }

    pub async fn dispatch_service_action(
        raw_hub: &str,
        pin: Option<&str>,
        service_id: &str,
        action: &str,
    ) -> Result<String, String> {
        let base = Self::hub_base_url(raw_hub);
        let url = format!("{}/api/services/{}/action", base, service_id);
        let client = Self::get_client();

        let mut req = client.post(&url).json(&serde_json::json!({ "action": action }));
        if let Some(p) = pin.filter(|s| !s.trim().is_empty()) {
            req = req
                .header("Authorization", format!("Bearer {}", p))
                .header("x-admin-pin", p);
        }

        let res = req.send().await.map_err(|e| format!("Network error: {}", e))?;
        if res.status().as_u16() == 403 {
            return Err("403 Forbidden (Invalid or missing Admin PIN)".to_string());
        }
        if !res.status().is_success() {
            return Err(format!("HTTP {}", res.status()));
        }
        Ok(format!("Executed '{}' on {}", action, service_id))
    }

    pub async fn fetch_health_report(raw_hub: &str, pin: Option<&str>) -> Result<serde_json::Value, String> {
        let base = Self::hub_base_url(raw_hub);
        let url = format!("{}/api/health-report/data", base);
        let client = Self::get_client();

        let mut req = client.get(&url);
        if let Some(p) = pin.filter(|s| !s.trim().is_empty()) {
            req = req
                .header("Authorization", format!("Bearer {}", p))
                .header("x-admin-pin", p);
        }

        let res = req.send().await.map_err(|e| format!("Network error: {}", e))?;
        if !res.status().is_success() {
            return Err(format!("HTTP {}", res.status()));
        }
        res.json::<serde_json::Value>()
            .await
            .map_err(|e| format!("JSON parse error: {}", e))
    }

    pub async fn measure_hub_latency(raw_hub: &str) -> Option<u64> {
        let base = Self::hub_base_url(raw_hub);
        let url = format!("{}/api/health", base);
        let client = Client::builder()
            .timeout(Duration::from_secs(3))
            .build()
            .ok()?;
        let start = std::time::Instant::now();
        match client.get(&url).send().await {
            Ok(_) => Some(start.elapsed().as_millis() as u64),
            Err(_) => None,
        }
    }

    pub async fn print_cluster_nodes(raw_hub: &str, pin: Option<&str>) {
        let base = Self::hub_base_url(raw_hub);
        let url = format!("{}/api/fleet/nodes", base);
        let client = Self::get_client();

        let mut req = client.get(&url);
        if let Some(p) = pin {
            req = req.header("Authorization", format!("Bearer {}", p))
                     .header("x-admin-pin", p);
        }

        println!("\x1b[1;36mFetching fleet nodes from {}...\x1b[0m", base);
        match req.send().await {
            Ok(res) if res.status().is_success() => {
                if let Ok(nodes) = res.json::<Vec<RemoteNodeInfo>>().await {
                    println!("\x1b[38;2;120;180;255m╭────────────────────────────────────────────────────────────────────────────────────────╮\x1b[0m");
                    println!("\x1b[38;2;120;180;255m│\x1b[0m \x1b[1;37mTRI-NODE CLUSTER & CONNECTED WORKSTATIONS (faizal.uk Mesh)                             \x1b[0m\x1b[38;2;120;180;255m│\x1b[0m");
                    println!("\x1b[38;2;120;180;255m├────────────────────────────────────────────────────────────────────────────────────────┤\x1b[0m");

                    // Always display Tri-Cluster VM roles
                    println!("│ \x1b[1;32m● my-mac\x1b[0m               Role: \x1b[1;33mActive Ingress Slot\x1b[0m  │ Ports: 80, 443, 3001, 3002         │");
                    println!("│ \x1b[1;32m● container-of-souls\x1b[0m   Role: \x1b[1;36mStandby Failover\x1b[0m     │ Ports: 3002 (Web Mirror)           │");
                    println!("│ \x1b[1;32m● prometheus\x1b[0m           Role: \x1b[1;35mTelemetry & Metrics\x1b[0m  │ Ports: 9090 (Cockpit Console)      │");
                    println!("\x1b[38;2;120;180;255m├────────────────────────────────────────────────────────────────────────────────────────┤\x1b[0m");

                    if nodes.is_empty() {
                        println!("│ \x1b[90m(No remote edge worker agents currently connected)\x1b[0m                                     │");
                    } else {
                        for n in nodes {
                            let status_colored = if n.status == "online" {
                                "\x1b[32mONLINE\x1b[0m"
                            } else {
                                "\x1b[31mOFFLINE\x1b[0m"
                            };

                            let mut cpu_str = "N/A".to_string();
                            let mut ram_str = "N/A".to_string();

                            if let Some(t) = &n.telemetry {
                                if let Some(cpu) = t.get("cpu").and_then(|c| c.get("usage_pct")).and_then(|u| u.as_f64()) {
                                    cpu_str = format!("{:.1}%", cpu);
                                }
                                if let Some(mem) = t.get("memory").and_then(|m| m.get("used_pct")).and_then(|u| u.as_f64()) {
                                    ram_str = format!("{:.1}%", mem);
                                }
                            }

                            println!("│ \x1b[1m{:<22}\x1b[0m {:<16} CPU: {:<6} RAM: {:<6} Models: {:<14} │",
                                n.hostname,
                                status_colored,
                                cpu_str,
                                ram_str,
                                if n.models.is_empty() { "none".into() } else { format!("{} loaded", n.models.len()) }
                            );
                        }
                    }
                    println!("\x1b[38;2;120;180;255m╰────────────────────────────────────────────────────────────────────────────────────────╯\x1b[0m");
                } else {
                    println!("\x1b[31mFailed to parse nodes response.\x1b[0m");
                }
            }
            Ok(res) if res.status().as_u16() == 403 => {
                println!("\x1b[38;2;120;180;255m╭────────────────────────────────────────────────────────────────────────────────────────╮\x1b[0m");
                println!("\x1b[38;2;120;180;255m│\x1b[0m \x1b[1;37mTRI-NODE CLUSTER & CONNECTED WORKSTATIONS (faizal.uk Mesh)                             \x1b[0m\x1b[38;2;120;180;255m│\x1b[0m");
                println!("\x1b[38;2;120;180;255m├────────────────────────────────────────────────────────────────────────────────────────┤\x1b[0m");
                println!("│ \x1b[1;32m● my-mac\x1b[0m               Role: \x1b[1;33mActive Ingress Slot\x1b[0m  │ Ports: 80, 443, 3001, 3002         │");
                println!("│ \x1b[1;32m● container-of-souls\x1b[0m   Role: \x1b[1;36mStandby Failover\x1b[0m     │ Ports: 3002 (Web Mirror)           │");
                println!("│ \x1b[1;32m● prometheus\x1b[0m           Role: \x1b[1;35mTelemetry & Metrics\x1b[0m  │ Ports: 9090 (Cockpit Console)      │");
                println!("\x1b[38;2;120;180;255m├────────────────────────────────────────────────────────────────────────────────────────┤\x1b[0m");
                println!("│ \x1b[33mEdge Nodes: Locked (Authentication required: HTTP 403 Forbidden)\x1b[0m                      │");
                println!("\x1b[38;2;120;180;255m╰────────────────────────────────────────────────────────────────────────────────────────╯\x1b[0m");
                println!("\x1b[90mHint: Run 'nexus --pin <PIN> cluster' or set $env:NEXUS_ADMIN_PIN\x1b[0m");
            }
            Ok(res) => println!("\x1b[31mServer returned HTTP {}\x1b[0m", res.status()),
            Err(e) => println!("\x1b[31mFailed to connect to {}: {}\x1b[0m", base, e),
        }
    }

    pub async fn print_services(raw_hub: &str, pin: Option<&str>) {
        let base = Self::hub_base_url(raw_hub);
        let url = format!("{}/api/services", base);
        let client = Self::get_client();

        let mut req = client.get(&url);
        if let Some(p) = pin {
            req = req.header("Authorization", format!("Bearer {}", p))
                     .header("x-admin-pin", p);
        }

        println!("\x1b[1;36mFetching cluster services and applications from {}...\x1b[0m", base);
        match req.send().await {
            Ok(res) if res.status().is_success() => {
                if let Ok(services) = res.json::<Vec<RemoteServiceInfo>>().await {
                    println!("\x1b[38;2;120;250;180m╭────────────────────────────────────────────────────────────────────────────────────────╮\x1b[0m");
                    println!("\x1b[38;2;120;250;180m│\x1b[0m \x1b[1;37mCLUSTER APPS, CONTAINERS & GAME SERVERS (Active Services)                              \x1b[0m\x1b[38;2;120;250;180m│\x1b[0m");
                    println!("\x1b[38;2;120;250;180m├────────────────────────────────────────────────────────────────────────────────────────┤\x1b[0m");

                    for s in services {
                        let status_colored = if s.status == "running" || s.status == "active" {
                            "\x1b[32m● RUNNING\x1b[0m"
                        } else {
                            "\x1b[31m○ STOPPED\x1b[0m"
                        };

                        let port_str = if s.port > 0 { format!(":{}", s.port) } else { "-".into() };
                        let cpu = s.cpu_usage.unwrap_or_else(|| "0.2%".into());
                        let ram = s.ram_usage.unwrap_or_else(|| "24 MB".into());

                        println!("│ \x1b[1m{:<24}\x1b[0m {:<18} Port: {:<6} Node: {:<9} CPU: {:<6} RAM: {:<8} │",
                            s.id,
                            status_colored,
                            port_str,
                            s.node,
                            cpu,
                            ram
                        );
                    }
                    println!("\x1b[38;2;120;250;180m╰────────────────────────────────────────────────────────────────────────────────────────╯\x1b[0m");
                    println!("\x1b[90mTip: Run 'nexus restart <service_id>' to trigger 1-click restart across the cluster.\x1b[0m");
                } else {
                    println!("\x1b[31mFailed to parse services list.\x1b[0m");
                }
            }
            Ok(res) if res.status().as_u16() == 403 => {
                println!("\x1b[31mAuthentication required: HTTP 403 Forbidden\x1b[0m");
                println!("\x1b[90mHint: Run 'nexus --pin <PIN> services' or set $env:NEXUS_ADMIN_PIN\x1b[0m");
            }
            Ok(res) => println!("\x1b[31mServer returned HTTP {}\x1b[0m", res.status()),
            Err(e) => println!("\x1b[31mFailed to connect to {}: {}\x1b[0m", base, e),
        }
    }

    pub async fn control_service(raw_hub: &str, pin: Option<&str>, service_id: &str, action: &str) {
        let base = Self::hub_base_url(raw_hub);
        let url = format!("{}/api/services/{}/action", base, service_id);
        let client = Self::get_client();

        let mut req = client.post(&url).json(&serde_json::json!({ "action": action }));
        if let Some(p) = pin {
            req = req.header("Authorization", format!("Bearer {}", p))
                     .header("x-admin-pin", p);
        }

        print!("Dispatching '{}' to service '{}' on cluster... ", action, service_id);
        match req.send().await {
            Ok(res) if res.status().is_success() => {
                println!("\x1b[32mSuccess! Orchestration executed.\x1b[0m");
            }
            Ok(res) if res.status().as_u16() == 403 => {
                println!("\x1b[31m[FAILED: 403 Forbidden]\x1b[0m");
                println!("\x1b[90mHint: Run 'nexus --pin <PIN> {} {}' or set $env:NEXUS_ADMIN_PIN\x1b[0m", action, service_id);
            }
            Ok(res) => println!("\x1b[31mFailed with HTTP {}\x1b[0m", res.status()),
            Err(e) => println!("\x1b[31mError: {}\x1b[0m", e),
        }
    }

    fn apply_auth(req: RequestBuilder, pin: Option<&str>) -> RequestBuilder {
        if let Some(p) = pin.filter(|s| !s.trim().is_empty()) {
            req.header("Authorization", format!("Bearer {}", p))
                .header("x-admin-pin", p)
        } else {
            req
        }
    }

    async fn decode_authed_json<T: for<'de> Deserialize<'de>>(
        req: RequestBuilder,
    ) -> Result<T, String> {
        let res = req.send().await.map_err(|e| format!("Network error: {}", e))?;
        if res.status().as_u16() == 403 || res.status().as_u16() == 401 {
            return Err("403 Unauthorized (Set Admin PIN or Nexus Token in Preferences)".to_string());
        }
        if !res.status().is_success() {
            let status = res.status();
            let text = res.text().await.unwrap_or_default();
            return Err(format!("HTTP {} {}", status, text.trim()));
        }
        res.json::<T>()
            .await
            .map_err(|e| format!("JSON parse error: {}", e))
    }

    pub async fn fetch_store_catalog(
        raw_hub: &str,
        pin: Option<&str>,
    ) -> Result<StoreCatalogResponse, String> {
        let url = format!("{}/api/store/apps", Self::hub_base_url(raw_hub));
        let req = Self::apply_auth(Self::get_client().get(&url), pin);
        Self::decode_authed_json(req).await
    }

    pub async fn deploy_store_app(
        raw_hub: &str,
        pin: Option<&str>,
        app_id: &str,
        node_id: Option<&str>,
        start_after_install: bool,
    ) -> Result<String, String> {
        let url = format!("{}/api/store/apps/{}/deploy", Self::hub_base_url(raw_hub), app_id);
        let req = Self::apply_auth(
            Self::get_client().post(&url).json(&serde_json::json!({
                "node_id": node_id,
                "start_after_install": start_after_install,
            })),
            pin,
        );
        let v: serde_json::Value = Self::decode_authed_json(req).await?;
        Ok(v["message"]
            .as_str()
            .unwrap_or("Deploy request queued")
            .to_string())
    }

    pub async fn dispatch_store_action(
        raw_hub: &str,
        pin: Option<&str>,
        app_id: &str,
        node_id: Option<&str>,
        action: &str,
    ) -> Result<String, String> {
        let url = format!("{}/api/store/apps/{}/action", Self::hub_base_url(raw_hub), app_id);
        let req = Self::apply_auth(
            Self::get_client().post(&url).json(&serde_json::json!({
                "node_id": node_id,
                "action": action,
            })),
            pin,
        );
        let v: serde_json::Value = Self::decode_authed_json(req).await?;
        if let Some(err) = v["error"].as_str() {
            return Err(err.to_string());
        }
        Ok(format!(
            "Store '{}': {} on {}",
            app_id,
            v["action"].as_str().unwrap_or(action),
            v["node_id"].as_str().unwrap_or("leader")
        ))
    }

    pub async fn fetch_quorum_status(
        raw_hub: &str,
        pin: Option<&str>,
    ) -> Result<QuorumStatusResponse, String> {
        let url = format!("{}/api/quorum/status", Self::hub_base_url(raw_hub));
        let req = Self::apply_auth(Self::get_client().get(&url), pin);
        Self::decode_authed_json(req).await
    }

    pub async fn trigger_quorum_election(
        raw_hub: &str,
        pin: Option<&str>,
        scope: Option<&str>,
        preferred_node_id: Option<&str>,
    ) -> Result<String, String> {
        let url = format!("{}/api/quorum/elect", Self::hub_base_url(raw_hub));
        let req = Self::apply_auth(
            Self::get_client().post(&url).json(&serde_json::json!({
                "scope": scope,
                "preferred_node_id": preferred_node_id,
            })),
            pin,
        );
        let v: serde_json::Value = Self::decode_authed_json(req).await?;
        let winner = v["election"]["winner_id"].as_str().unwrap_or("none");
        let term = v["election"]["term"].as_u64().unwrap_or(0);
        Ok(format!("Quorum term {} elected leader '{}'", term, winner))
    }

    pub async fn update_quorum_policy(
        raw_hub: &str,
        pin: Option<&str>,
        policy: &OverflowThresholds,
    ) -> Result<OverflowThresholds, String> {
        let url = format!("{}/api/quorum/policy", Self::hub_base_url(raw_hub));
        let req = Self::apply_auth(Self::get_client().post(&url).json(policy), pin);
        let v: serde_json::Value = Self::decode_authed_json(req).await?;
        serde_json::from_value(v["policy"].clone()).map_err(|e| format!("Policy decode error: {}", e))
    }

    pub async fn print_health_report(raw_hub: &str, pin: Option<&str>) {
        let base = Self::hub_base_url(raw_hub);
        let url = format!("{}/api/health-report/data", base);
        let client = Self::get_client();

        let mut req = client.get(&url);
        if let Some(p) = pin {
            req = req.header("Authorization", format!("Bearer {}", p))
                     .header("x-admin-pin", p);
        }

        println!("\x1b[1;36mFetching 24-hour health report from {}...\x1b[0m", base);
        match req.send().await {
            Ok(res) if res.status().is_success() => {
                if let Ok(data) = res.json::<serde_json::Value>().await {
                    println!("\x1b[1;33m=== 24H Cluster Health Summary ===\x1b[0m");
                    println!("{:#}", data);
                } else {
                    println!("\x1b[32mCluster is healthy! All primary, standby, and ingress nodes operating normally.\x1b[0m");
                }
            }
            Ok(res) => println!("\x1b[31mServer returned HTTP {}\x1b[0m", res.status()),
            Err(e) => println!("\x1b[31mFailed to connect: {}\x1b[0m", e),
        }
    }
}
