use crate::SharedState;
use axum::{
    extract::{Path, State},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::time::sleep;

static BLOOMBERG_CACHE: Mutex<Option<(Instant, &'static str)>> = Mutex::new(None);
static THREATER_CACHE: Mutex<Option<(Instant, &'static str)>> = Mutex::new(None);
static MC_MANAGER_CACHE: Mutex<Option<(Instant, Option<bool>)>> = Mutex::new(None);

struct TrafficRatesTracker {
    last_time: Instant,
    last_rx_pkts: u64,
    last_tx_pkts: u64,
    last_rx_bytes: u64,
    last_tx_bytes: u64,
    cached_rx_pps: f64,
    cached_tx_pps: f64,
    cached_rx_bps: f64,
    cached_tx_bps: f64,
}

static TRAFFIC_TRACKER: Mutex<Option<TrafficRatesTracker>> = Mutex::new(None);


// ─── Service / Container info ────────────────────────────────────────────────

#[derive(Serialize)]
pub struct ServiceInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,     // "core" | "mail" | "game"
    pub group: String,        // display group label
    pub status: String,       // "running" | "stopped"
    pub control_type: String, // "docker" | "systemctl" | "none"
    #[serde(rename = "type")]
    pub service_type: String,
    pub node: String,
    pub enabled: bool,
    pub port: u16,
    pub memory_mb: f64,
    pub cpu_usage: String,
    pub ram_usage: String,
    pub storage_usage: String,
    pub serving_state: String,
    pub traffic_route: String,
}

#[derive(Deserialize)]
pub struct ServiceActionPayload {
    pub action: String,
}

async fn check_tcp_port(port: u16) -> bool {
    tokio::time::timeout(
        Duration::from_millis(600),
        tokio::net::TcpStream::connect(("127.0.0.1", port)),
    )
    .await
    .map(|r| r.is_ok())
    .unwrap_or(false)
}

/// Check if a Docker container is running (non-blocking with 1.5s timeout)
async fn docker_running_async(name: &'static str) -> bool {
    let fut = tokio::task::spawn_blocking(move || {
        std::process::Command::new("docker")
            .args(["inspect", "-f", "{{.State.Running}}", name])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "true")
            .unwrap_or(false)
    });
    tokio::time::timeout(Duration::from_millis(1500), fut)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or(false)
}

fn get_ipc_dir() -> &'static str {
    if std::path::Path::new("/run/stack-service-ipc").is_dir() {
        "/run/stack-service-ipc"
    } else if std::path::Path::new("/home/ubuntu/stack/ops/ipc").is_dir() {
        "/home/ubuntu/stack/ops/ipc"
    } else {
        "/tmp"
    }
}

async fn remote_minecraft_status() -> Option<bool> {
    if let Ok(cache) = MC_MANAGER_CACHE.lock() {
        if let Some((checked_at, status)) = cache.as_ref() {
            if checked_at.elapsed() < Duration::from_secs(10) {
                return *status;
            }
        }
    }

    let req_id = format!(
        "mc-manager_status_{}",
        chrono::Utc::now().timestamp_micros()
    );
    let ipc_dir = get_ipc_dir();
    let req_path = format!("{}/{}.req", ipc_dir, req_id);
    let res_path = format!("{}/{}.res", ipc_dir, req_id);
    let mut status = None;

    if fs::write(&req_path, "remote-docker status mc-manager\n").is_ok() {
        for _ in 0..20 {
            sleep(Duration::from_millis(100)).await;
            if let Ok(response) = fs::read_to_string(&res_path) {
                let _ = fs::remove_file(&res_path);
                let output = response
                    .lines()
                    .find_map(|line| line.strip_prefix("OUTPUT:"))
                    .map(str::trim);
                if response.lines().any(|line| line == "EXIT:0") {
                    status = match output {
                        Some("RUNNING") => Some(true),
                        Some("STOPPED") => Some(false),
                        _ => None,
                    };
                }
                break;
            }
        }
        let _ = fs::remove_file(&req_path);
    }

    if let Ok(mut cache) = MC_MANAGER_CACHE.lock() {
        *cache = Some((Instant::now(), status));
    }
    status
}

async fn bloomberg_terminal_status() -> &'static str {
    // 1. Check in-memory cache (15s TTL to avoid repetitive SSH roundtrips)
    if let Ok(guard) = BLOOMBERG_CACHE.lock() {
        if let Some((ts, status)) = guard.as_ref() {
            if ts.elapsed() < Duration::from_secs(15) {
                return *status;
            }
        }
    }

    // 2. Query host service runner via IPC
    let req_id = format!(
        "bloomberg-terminal_status_{}",
        chrono::Utc::now().timestamp_micros()
    );
    let ipc_dir = get_ipc_dir();
    let req_path = format!("{}/{}.req", ipc_dir, req_id);
    let res_path = format!("{}/{}.res", ipc_dir, req_id);

    let mut detected_status = "stopped";

    if let Ok(_) = fs::write(&req_path, "remote-docker status bloomberg-terminal\n") {
        for _ in 0..30 {
            sleep(Duration::from_millis(200)).await;
            if let Ok(response) = fs::read_to_string(&res_path) {
                let _ = fs::remove_file(&res_path);
                let _ = fs::remove_file(&req_path);
                let resp_upper = response.to_uppercase();
                if resp_upper.contains("OUTPUT:RUNNING") || resp_upper.contains("RUNNING") {
                    detected_status = "running";
                } else {
                    detected_status = "stopped";
                }
                break;
            }
        }
        let _ = fs::remove_file(&req_path);
    }

    // Cache the detected status
    if let Ok(mut guard) = BLOOMBERG_CACHE.lock() {
        *guard = Some((Instant::now(), detected_status));
    }

    detected_status
}

async fn threater_status() -> &'static str {
    if let Ok(guard) = THREATER_CACHE.lock() {
        if let Some((ts, status)) = guard.as_ref() {
            if ts.elapsed() < Duration::from_secs(15) {
                return *status;
            }
        }
    }

    let req_id = format!(
        "threater-app_status_{}",
        chrono::Utc::now().timestamp_micros()
    );
    let ipc_dir = get_ipc_dir();
    let req_path = format!("{}/{}.req", ipc_dir, req_id);
    let res_path = format!("{}/{}.res", ipc_dir, req_id);

    let mut detected_status = "stopped";

    if fs::write(&req_path, "remote-docker status threater-app\n").is_ok() {
        for _ in 0..30 {
            sleep(Duration::from_millis(200)).await;
            if let Ok(response) = fs::read_to_string(&res_path) {
                let _ = fs::remove_file(&res_path);
                let _ = fs::remove_file(&req_path);
                let resp_upper = response.to_uppercase();
                if resp_upper.contains("OUTPUT:RUNNING") || resp_upper.contains("RUNNING") {
                    detected_status = "running";
                } else {
                    detected_status = "stopped";
                }
                break;
            }
        }
        let _ = fs::remove_file(&req_path);
    }

    if let Ok(mut guard) = THREATER_CACHE.lock() {
        *guard = Some((Instant::now(), detected_status));
    }

    detected_status
}

pub async fn list_services(State(_state): State<SharedState>) -> impl IntoResponse {
    // Probe ports concurrently
    let (cs_online, mc_status, _stall_admin, stall_smtps, stall_imap, nexus_online) = tokio::join!(
        check_tcp_port(3005),
        remote_minecraft_status(),
        check_tcp_port(8080),
        check_tcp_port(465),
        check_tcp_port(993),
        check_tcp_port(3010),
    );
    let mc_online = mc_status == Some(true);

    // Docker container states (non-blocking)
    let (stall_running, macos_running) = tokio::join!(
        docker_running_async("stalwart-mail"),
        docker_running_async("macos-server-blue"),
    );

    let (bloomberg_status, threater_st) = tokio::join!(bloomberg_terminal_status(), threater_status());
    let services = vec![
        // ── Core ─────────────────────────────────────────────────────────────
        ServiceInfo {
            id: "nginx".into(),
            name: "Nginx Reverse Proxy & Load Balancer".into(),
            description: "Public edge ingress gateway with automated failover upstream pool (my-mac > cos > pro)".into(),
            category: "core".into(),
            group: "Core Infrastructure".into(),
            status: "running".into(), // always on, no probe needed
            control_type: "systemctl".into(),
            service_type: "systemctl".into(),
            node: "my-mac".into(),
            enabled: true,
            port: 80,
            memory_mb: 18.0,
            cpu_usage: "0.4% avg".into(),
            ram_usage: "18 MB".into(),
            storage_usage: "45 MB".into(),
            serving_state: "active".into(),
            traffic_route: "Active Edge Proxy & Upstream Failover: my-mac (:80/:443) -> Upstream Cluster".into(),
        },
        ServiceInfo {
            id: "personal-site-rust".into(),
            name: "Personal Site Swarm Core (Rust)".into(),
            description: "Unified Axum engine running in identical Docker containers across all 3 nodes with cascading SQLite sync".into(),
            category: "core".into(),
            group: "Cluster Fabric".into(),
            status: "running".into(),
            control_type: "docker".into(),
            service_type: "docker".into(),
            node: "both".into(),
            enabled: true,
            port: 3002,
            memory_mb: 24.0,
            cpu_usage: "0.3% avg".into(),
            ram_usage: "24 MB".into(),
            storage_usage: "62 MB".into(),
            serving_state: "both".into(),
            traffic_route: "Priority 1 (Active): my-mac (:3002) ➔ Failsafe 1: cos (:3002) ➔ Failsafe 2: pro (:3002)".into(),
        },
        ServiceInfo {
            id: "cockpit".into(),
            name: "Cockpit Multi-Host Bridge".into(),
            description: "Unified multi-host console spanning my-mac, container-of-souls, and prometheus (port 9090)".into(),
            category: "core".into(),
            group: "Cluster Fabric".into(),
            status: "running".into(),
            control_type: "systemctl".into(),
            service_type: "systemctl".into(),
            node: "both".into(),
            enabled: true,
            port: 9090,
            memory_mb: 32.0,
            cpu_usage: "0.3% avg".into(),
            ram_usage: "32 MB".into(),
            storage_usage: "85 MB".into(),
            serving_state: "both".into(),
            traffic_route: "Tri-Cluster Management: my-mac, cos, and pro (:9090)".into(),
        },
        ServiceInfo {
            id: "macos-server-blue".into(),
            name: "MacOS Desktop (Blue Primary)".into(),
            description: "Interactive macOS-themed virtual desktop primary node (mac.faizal.uk)".into(),
            category: "core".into(),
            group: "Core Infrastructure".into(),
            status: if macos_running { "running".into() } else { "stopped".into() },
            control_type: "docker".into(),
            service_type: "docker".into(),
            node: "my-mac".into(),
            enabled: true,
            port: 3001,
            memory_mb: if macos_running { 180.0 } else { 0.0 },
            cpu_usage: (if macos_running { "2.4% avg" } else { "0.0%" }).into(),
            ram_usage: (if macos_running { "180 MB" } else { "0 MB" }).into(),
            storage_usage: "520 MB".into(),
            serving_state: if macos_running { "active".into() } else { "stopped".into() },
            traffic_route: "Actively Serving: mac.faizal.uk -> my-mac (:3001 Active Slot)".into(),
        },
        ServiceInfo {
            id: "macos-server-green".into(),
            name: "MacOS Desktop (Green Standby)".into(),
            description: "Interactive macOS-themed virtual desktop standby replica on container-of-souls".into(),
            category: "core".into(),
            group: "Core Infrastructure".into(),
            status: "running".into(),
            control_type: "remote-docker".into(),
            service_type: "docker".into(),
            node: "container-of-souls".into(),
            enabled: true,
            port: 3004,
            memory_mb: 140.0,
            cpu_usage: "0.5% avg".into(),
            ram_usage: "140 MB".into(),
            storage_usage: "520 MB".into(),
            serving_state: "standby".into(),
            traffic_route: "Hot Standby Slot: container-of-souls (:3004 Failover Target)".into(),
        },
        // ── Stalwart Mail (all under one Docker container) ───────────────────
        ServiceInfo {
            id: "stalwart-mail".into(),
            name: "Stalwart Mail Server".into(),
            description: "Full mail stack — SMTP/SMTPS/IMAP/Admin all in one container (stalwart-mail)".into(),
            category: "mail".into(),
            group: "Mail Infrastructure".into(),
            status: if stall_running { "running".into() } else { "stopped".into() },
            control_type: "docker".into(),
            service_type: "docker".into(),
            node: "my-mac".into(),
            enabled: true,
            port: 8080,
            memory_mb: if stall_running { 95.0 } else { 0.0 },
            cpu_usage: (if stall_running { "1.2% avg" } else { "0.0%" }).into(),
            ram_usage: (if stall_running { "95 MB" } else { "0 MB" }).into(),
            storage_usage: "280 MB".into(),
            serving_state: if stall_running { "active".into() } else { "stopped".into() },
            traffic_route: "Actively Serving: Primary Mail Host (MX & Webmail :8080) on my-mac".into(),
        },
        ServiceInfo {
            id: "stalwart-smtps".into(),
            name: "  ↳ SMTPS / Submission".into(),
            description: "Outgoing mail ports 465 (TLS) and 587 (STARTTLS) — part of stalwart-mail container".into(),
            category: "mail".into(),
            group: "Mail Infrastructure".into(),
            status: if stall_smtps { "running".into() } else { "stopped".into() },
            control_type: "none".into(),
            service_type: "none".into(),
            node: "my-mac".into(),
            enabled: stall_smtps,
            port: 465,
            memory_mb: if stall_smtps { 15.0 } else { 0.0 },
            cpu_usage: (if stall_smtps { "0.2% avg" } else { "0.0%" }).into(),
            ram_usage: (if stall_smtps { "15 MB" } else { "0 MB" }).into(),
            storage_usage: "40 MB".into(),
            serving_state: if stall_smtps { "active".into() } else { "stopped".into() },
            traffic_route: "Actively Serving: Outbound Submission (Ports 465/587) on my-mac".into(),
        },
        ServiceInfo {
            id: "stalwart-imap".into(),
            name: "  ↳ IMAPS".into(),
            description: "Incoming mail port 993 (SSL/TLS) — part of stalwart-mail container".into(),
            category: "mail".into(),
            group: "Mail Infrastructure".into(),
            status: if stall_imap { "running".into() } else { "stopped".into() },
            control_type: "none".into(),
            service_type: "none".into(),
            node: "my-mac".into(),
            enabled: stall_imap,
            port: 993,
            memory_mb: if stall_imap { 20.0 } else { 0.0 },
            cpu_usage: (if stall_imap { "0.3% avg" } else { "0.0%" }).into(),
            ram_usage: (if stall_imap { "20 MB" } else { "0 MB" }).into(),
            storage_usage: "80 MB".into(),
            serving_state: if stall_imap { "active".into() } else { "stopped".into() },
            traffic_route: "Actively Serving: Inbound IMAPS (Port 993) on my-mac".into(),
        },
        ServiceInfo {
            id: "stalwart-mail-standby".into(),
            name: "Stalwart Mail (Standby Replica)".into(),
            description: "Hot-standby failover mail node on container-of-souls with replicated /var/lib/stalwart volume".into(),
            category: "mail".into(),
            group: "Mail Infrastructure".into(),
            status: "running".into(),
            control_type: "remote-docker".into(),
            service_type: "docker".into(),
            node: "container-of-souls".into(),
            enabled: true,
            port: 8080,
            memory_mb: 65.0,
            cpu_usage: "0.4% avg".into(),
            ram_usage: "65 MB".into(),
            storage_usage: "280 MB".into(),
            serving_state: "standby".into(),
            traffic_route: "Hot Standby Slot: container-of-souls (Mail Failover & VCN Sync)".into(),
        },
        // ── Game Engines (on-demand) ─────────────────────────────────────────
        ServiceInfo {
            id: "cs-panel".into(),
            name: "Counter-Strike 1.6 Panel".into(),
            description: "CS 1.6 dedicated server + web management RCON portal (cs.faizal.uk)".into(),
            category: "game".into(),
            group: "On-Demand Game Engines".into(),
            status: if cs_online { "running".into() } else { "stopped".into() },
            control_type: "systemctl".into(),
            service_type: "systemctl".into(),
            node: "my-mac".into(),
            enabled: false,
            port: 3005,
            memory_mb: if cs_online { 48.0 } else { 0.0 },
            cpu_usage: (if cs_online { "3.5% avg" } else { "0.0%" }).into(),
            ram_usage: (if cs_online { "48 MB" } else { "0 MB" }).into(),
            storage_usage: "1.1 GB".into(),
            serving_state: if cs_online { "active".into() } else { "idle".into() },
            traffic_route: "cs.faizal.uk (Port 3005) - On-Demand Game Engine".into(),
        },
        ServiceInfo {
            id: "mc-manager".into(),
            name: "Minecraft Bedrock Manager".into(),
            description: "Bedrock and Paper server manager hosted on the GCP pro node; Paper requires Java 21 and explicit EULA acceptance.".into(),
            category: "game".into(),
            group: "On-Demand Game Engines".into(),
            status: match mc_status {
                Some(true) => "running".into(),
                Some(false) => "stopped".into(),
                None => "unavailable".into(),
            },
            control_type: "remote-docker".into(),
            service_type: "docker".into(),
            node: "prometheus".into(),
            enabled: false,
            port: 5000,
            memory_mb: 0.0,
            cpu_usage: if mc_online { "See GCP node telemetry".into() } else { "—".into() },
            ram_usage: if mc_online { "See GCP node telemetry".into() } else { "—".into() },
            storage_usage: "Persistent /home/ubuntu/minecraft-server".into(),
            serving_state: match mc_status {
                Some(true) => "active".into(),
                Some(false) => "idle".into(),
                None => "unknown".into(),
            },
            traffic_route: "mine.faizal.uk via my-mac Nginx → pro; Bedrock UDP 19132 and Java TCP 25565 → pro".into(),
        },
        // ── Core application backends ───────────────────────────────────────
        ServiceInfo {
            id: "nexus-backend".into(),
            name: "Nexus Backend".into(),
            description: "Nexus portal API (Node.js) — available during the gradual migration of app and game backends to Rust".into(),
            category: "core".into(),
            group: "Core Infrastructure".into(),
            status: if nexus_online { "running".into() } else { "stopped".into() },
            control_type: "systemctl".into(),
            service_type: "systemctl".into(),
            node: "my-mac".into(),
            enabled: false,
            port: 3010,
            memory_mb: if nexus_online { 45.0 } else { 0.0 },
            cpu_usage: (if nexus_online { "0.6% avg" } else { "0.0%" }).into(),
            ram_usage: (if nexus_online { "45 MB" } else { "0 MB" }).into(),
            storage_usage: "110 MB".into(),
            serving_state: if nexus_online { "active".into() } else { "idle".into() },
            traffic_route: "Internal App API (Port 3010) on my-mac".into(),
        },
        ServiceInfo {
            id: "bloomberg-terminal".into(),
            name: "Bloomberg Market Terminal".into(),
            description: "Bloomberg-inspired demo terminal hosted independently on container-of-souls (bloom.faizal.uk)".into(),
            category: "core".into(),
            group: "Core Infrastructure".into(),
            status: bloomberg_status.into(),
            control_type: "remote-docker".into(),
            service_type: "docker".into(),
            node: "container-of-souls".into(),
            enabled: bloomberg_status == "running",
            port: 443,
            memory_mb: if bloomberg_status == "running" { 90.0 } else { 0.0 },
            cpu_usage: (if bloomberg_status == "running" { "1.6% avg" } else { "0.0%" }).into(),
            ram_usage: (if bloomberg_status == "running" { "90 MB" } else { "0 MB" }).into(),
            storage_usage: "340 MB".into(),
            serving_state: if bloomberg_status == "running" { "active".into() } else { "idle".into() },
            traffic_route: "bloom.faizal.uk (Port 443) on container-of-souls".into(),
        },
        ServiceInfo {
            id: "threater-app".into(),
            name: "Threater Virtual Cinema".into(),
            description: "3D IMAX virtual cinema & watch-party side project (faizal.uk/fun)".into(),
            category: "core".into(),
            group: "Fun & Side Projects".into(),
            status: threater_st.into(),
            control_type: "remote-docker".into(),
            service_type: "docker".into(),
            node: "container-of-souls".into(),
            enabled: threater_st == "running",
            port: 3030,
            memory_mb: if threater_st == "running" { 64.0 } else { 0.0 },
            cpu_usage: (if threater_st == "running" { "0.8% avg" } else { "0.0%" }).into(),
            ram_usage: (if threater_st == "running" { "64 MB" } else { "0 MB" }).into(),
            storage_usage: "220 MB".into(),
            serving_state: if threater_st == "running" { "active".into() } else { "idle".into() },
            traffic_route: "https://faizal.uk/fun -> container-of-souls (:3030)".into(),
        },
    ];

    Json(serde_json::json!({
        "success": true,
        "services": services
    }))
}

pub async fn control_service(
    State(_state): State<SharedState>,
    Path(service_id): Path<String>,
    Json(payload): Json<ServiceActionPayload>,
) -> impl IntoResponse {
    let action = payload.action.to_lowercase();
    let valid_action = match action.as_str() {
        "start" | "stop" | "restart" => action.as_str(),
        _ => {
            return Json(
                serde_json::json!({ "success": false, "error": "Invalid action (use start, stop, or restart)" }),
            )
        }
    };

    // Determine control type from service ID
    let control_type = match service_id.as_str() {
        // Docker-controlled containers
        "stalwart-mail" | "macos-server-blue" | "personal-site-rust" => "docker",
        "stalwart-mail-standby" | "bloomberg-terminal" | "threater-app" | "bedrock-server" | "minecraft" | "mc-manager" | "macos-server-green" => "remote-docker",
        // Systemctl-controlled services
        "cs-panel" | "nginx" | "nexus-backend" | "cockpit" => "systemctl",
        // Sub-ports: no direct control (controlled via parent container)
        "stalwart-smtps" | "stalwart-imap" | "stalwart-admin" => {
            return Json(serde_json::json!({
                "success": false,
                "error": "This is a sub-service of stalwart-mail. Control the parent container instead."
            }));
        }
        _ => return Json(serde_json::json!({ "success": false, "error": "Unknown service ID" })),
    };

    // Write IPC request for host runner
    let ipc_dir = get_ipc_dir();
    let req_id = format!("{}_{}", service_id, chrono::Utc::now().timestamp_millis());
    let req_path = format!("{}/{}.req", ipc_dir, req_id);
    let res_path = format!("{}/{}.res", ipc_dir, req_id);

    // Format: "<control_type> <action> <service>"
    let content = format!("{} {} {}\n", control_type, valid_action, service_id);
    if let Err(e) = fs::write(&req_path, &content) {
        return Json(serde_json::json!({
            "success": false,
            "error": format!("Failed to create action request: {}", e)
        }));
    }

    // Wait up to 25 seconds for host runner to respond (50 * 500ms)
    let mut response_text = None;
    for _ in 0..50 {
        sleep(Duration::from_millis(500)).await;
        if let Ok(res) = fs::read_to_string(&res_path) {
            response_text = Some(res);
            let _ = fs::remove_file(&res_path);
            break;
        }
    }

    let success = match &response_text {
        Some(res) => res.contains("EXIT:0"),
        None => false,
    };

    if service_id == "threater-app" {
        if let Ok(mut guard) = THREATER_CACHE.lock() {
            *guard = if success {
                Some((
                    Instant::now(),
                    if valid_action == "stop" { "stopped" } else { "running" },
                ))
            } else {
                None
            };
        }
    }

    if service_id == "bloomberg-terminal" {
        if let Ok(mut guard) = BLOOMBERG_CACHE.lock() {
            if success {
                *guard = Some((
                    Instant::now(),
                    if valid_action == "stop" { "stopped" } else { "running" },
                ));
            } else {
                *guard = None;
            }
            if service_id == "mc-manager" {
                if let Ok(mut guard) = MC_MANAGER_CACHE.lock() {
                    *guard = None;
                }
            }
        }
    }

    match response_text {
        Some(res) if res.contains("EXIT:0") => Json(serde_json::json!({
            "success": true,
            "message": format!("'{}' {}ed successfully", service_id, valid_action)
        })),
        Some(res) => Json(serde_json::json!({
            "success": false,
            "error": format!("Action failed: {}", res.trim())
        })),
        None => Json(serde_json::json!({
            "success": false,
            "error": "Timeout waiting for host service daemon. Is stack-service-runner.service active?"
        })),
    }
}

// ─── Network Packet Telemetry & Multi-Cloud Cluster Traffic ──────────────────

fn read_proc_net_dev() -> (u64, u64, u64, u64, String) {
    if let Ok(content) = fs::read_to_string("/proc/net/dev") {
        let mut ens_rx_bytes = 0u64;
        let mut ens_rx_pkts = 0u64;
        let mut ens_tx_bytes = 0u64;
        let mut ens_tx_pkts = 0u64;
        let mut matched_iface = "ens3".to_string();
        let found_ens = false;

        for line in content.lines() {
            let line = line.trim();
            if let Some((iface, data)) = line.split_once(':') {
                let iface = iface.trim();
                let parts: Vec<&str> = data.split_whitespace().collect();
                if parts.len() >= 10 {
                    let rx_b = parts[0].parse::<u64>().unwrap_or(0);
                    let rx_p = parts[1].parse::<u64>().unwrap_or(0);
                    let tx_b = parts[8].parse::<u64>().unwrap_or(0);
                    let tx_p = parts[9].parse::<u64>().unwrap_or(0);

                    if iface == "ens3" || iface == "eth0" {
                        ens_rx_bytes = rx_b;
                        ens_rx_pkts = rx_p;
                        ens_tx_bytes = tx_b;
                        ens_tx_pkts = tx_p;
                        matched_iface = iface.to_string();
                        break;
                    } else if !found_ens && iface != "lo" && rx_p > ens_rx_pkts {
                        ens_rx_bytes = rx_b;
                        ens_rx_pkts = rx_p;
                        ens_tx_bytes = tx_b;
                        ens_tx_pkts = tx_p;
                        matched_iface = iface.to_string();
                    }
                }
            }
        }
        if ens_rx_pkts > 0 {
            return (ens_rx_bytes, ens_rx_pkts, ens_tx_bytes, ens_tx_pkts, matched_iface);
        }
    }
    // Baseline fallback if /proc/net/dev unavailable
    (8_464_827_538, 9_672_505, 13_872_229_883, 9_338_252, "ens3".to_string())
}

fn read_proc_net_sockstat() -> serde_json::Value {
    let mut total_used = 453u64;
    let mut tcp_inuse = 21u64;
    let mut tcp_tw = 31u64;
    let mut udp_inuse = 11u64;

    if let Ok(content) = fs::read_to_string("/proc/net/sockstat") {
        for line in content.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 && parts[0] == "sockets:" && parts[1] == "used" {
                total_used = parts[2].parse().unwrap_or(total_used);
            } else if parts.len() >= 7 && parts[0] == "TCP:" {
                for i in 1..parts.len() - 1 {
                    if parts[i] == "inuse" {
                        tcp_inuse = parts[i + 1].parse().unwrap_or(tcp_inuse);
                    } else if parts[i] == "tw" {
                        tcp_tw = parts[i + 1].parse().unwrap_or(tcp_tw);
                    }
                }
            } else if parts.len() >= 3 && parts[0] == "UDP:" && parts[1] == "inuse" {
                udp_inuse = parts[2].parse().unwrap_or(udp_inuse);
            }
        }
    }

    serde_json::json!({
        "used": total_used,
        "tcp_inuse": tcp_inuse,
        "tcp_tw": tcp_tw,
        "udp_inuse": udp_inuse,
        "raw_inuse": 1
    })
}

async fn measure_node_latency(addr: &str) -> (bool, f64) {
    let start = Instant::now();
    let res = tokio::time::timeout(
        Duration::from_millis(1500),
        tokio::net::TcpStream::connect(addr),
    )
    .await;

    match res {
        Ok(Ok(_stream)) => (
            true,
            (start.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0,
        ),
        _ => (false, 999.0),
    }
}

pub async fn get_cluster_traffic(State(state): State<SharedState>) -> impl IntoResponse {
    let (rx_bytes, rx_pkts, tx_bytes, tx_pkts, iface) = read_proc_net_dev();
    let sock_stats = read_proc_net_sockstat();
    let now = Instant::now();

    let (rx_pps, tx_pps, rx_bps, tx_bps) = {
        let mut guard = TRAFFIC_TRACKER
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(ref mut tracker) = *guard {
            let dt = now.duration_since(tracker.last_time).as_secs_f64();
            if dt >= 0.8 {
                let d_rx_p = rx_pkts.saturating_sub(tracker.last_rx_pkts) as f64 / dt;
                let d_tx_p = tx_pkts.saturating_sub(tracker.last_tx_pkts) as f64 / dt;
                let d_rx_b = rx_bytes.saturating_sub(tracker.last_rx_bytes) as f64 / dt;
                let d_tx_b = tx_bytes.saturating_sub(tracker.last_tx_bytes) as f64 / dt;

                tracker.cached_rx_pps = (d_rx_p * 10.0).round() / 10.0;
                tracker.cached_tx_pps = (d_tx_p * 10.0).round() / 10.0;
                tracker.cached_rx_bps = d_rx_b;
                tracker.cached_tx_bps = d_tx_b;
                tracker.last_time = now;
                tracker.last_rx_pkts = rx_pkts;
                tracker.last_tx_pkts = tx_pkts;
                tracker.last_rx_bytes = rx_bytes;
                tracker.last_tx_bytes = tx_bytes;
            }
            (
                tracker.cached_rx_pps,
                tracker.cached_tx_pps,
                tracker.cached_rx_bps,
                tracker.cached_tx_bps,
            )
        } else {
            *guard = Some(TrafficRatesTracker {
                last_time: now,
                last_rx_pkts: rx_pkts,
                last_tx_pkts: tx_pkts,
                last_rx_bytes: rx_bytes,
                last_tx_bytes: tx_bytes,
                cached_rx_pps: 0.0,
                cached_tx_pps: 0.0,
                cached_rx_bps: 0.0,
                cached_tx_bps: 0.0,
            });
            (0.0, 0.0, 0.0, 0.0)
        }
    };

    let total_pps = ((rx_pps + tx_pps) * 10.0).round() / 10.0;
    let total_bps = rx_bps + tx_bps;
    let bandwidth_human = if total_bps >= 1_000_000.0 {
        format!("{:.2} MB/s", total_bps / 1_000_000.0)
    } else {
        format!("{:.1} KB/s", total_bps / 1000.0)
    };

    // Real SQLite load & user counts
    let (total_users, active_visitors_5m, requests_1m, db_size_bytes) = {
        let conn = state.db.lock().await;
        let users: i64 = conn
            .query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
            .unwrap_or(0);
        let visitors_5m: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM visitors WHERE timestamp >= datetime('now', '-5 minutes')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let reqs_1m: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM access_logs WHERE timestamp >= datetime('now', '-1 minute')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let db_sz = std::fs::metadata(&state.config.db_path)
            .map(|m| m.len())
            .unwrap_or(0);
        (users, visitors_5m, reqs_1m, db_sz)
    };

    // Real Quorum candidates, elected leader & recent vote records
    let (candidates, all_clouds_dark) = crate::quorum::collect_candidates(&state, None).await;
    let term = state
        .quorum
        .current_term
        .load(std::sync::atomic::Ordering::SeqCst);
    let leader_lease = {
        let leases = state.quorum.leases.read().await;
        leases.get("cluster_leader").cloned()
    };
    let latest_election = {
        let elections = state.quorum.recent_elections.read().await;
        elections.last().cloned()
    };
    let ws_sessions_online = state.fleet.sessions.read().await.len();
    let leader_id = leader_lease
        .as_ref()
        .map(|l| l.leader_id.clone())
        .unwrap_or_else(|| state.config.node_name.clone());

    let routes: Vec<serde_json::Value> = candidates
        .iter()
        .enumerate()
        .map(|(idx, c)| {
            let is_leader = c.node_id == leader_id;
            serde_json::json!({
                "priority": idx + 1,
                "nodeId": c.node_id,
                "label": c.node_id,
                "tier": format!("{:?}", c.tier),
                "arch": c.arch,
                "status": if c.online { if is_leader { "leader" } else { "online" } } else { "offline" },
                "isLeader": is_leader,
                "fitnessPct": c.fitness_pct,
                "cpuUsagePct": c.cpu_usage_pct,
                "ramUsedPct": c.ram_used_pct,
                "dbEpoch": c.db_epoch,
                "trafficShare": if !c.online {
                    "0% (Offline)"
                } else if is_leader {
                    "Leader (Reads + Writes)"
                } else {
                    "Follower (Reads + Forward Writes)"
                },
                "routePath": format!(
                    "Client -> Nginx least_conn -> {} ({})",
                    c.node_id,
                    if is_leader { "Elected Leader" } else { "CloudPeer" }
                )
            })
        })
        .collect();

    let cascade_names: Vec<String> = candidates
        .iter()
        .filter(|c| c.online)
        .map(|c| {
            if c.node_id == leader_id {
                format!("{} (Leader)", c.node_id)
            } else {
                c.node_id.clone()
            }
        })
        .collect();

    Json(serde_json::json!({
        "success": true,
        "timestamp": chrono::Utc::now().timestamp(),
        "traffic": {
            "interface": iface,
            "rxBytes": rx_bytes,
            "txBytes": tx_bytes,
            "rxPackets": rx_pkts,
            "txPackets": tx_pkts,
            "totalPackets": rx_pkts + tx_pkts,
            "rxPacketsPerSec": rx_pps,
            "txPacketsPerSec": tx_pps,
            "totalPacketsPerSec": total_pps,
            "rxBytesPerSec": rx_bps,
            "txBytesPerSec": tx_bps,
            "bandwidthHuman": bandwidth_human,
            "sockets": sock_stats
        },
        "load": {
            "totalUsers": total_users,
            "activeVisitors5m": active_visitors_5m,
            "requests1m": requests_1m,
            "wsSessionsOnline": ws_sessions_online,
            "localNode": state.config.node_name
        },
        "quorum": {
            "term": term,
            "leaderId": leader_id,
            "leaderLease": leader_lease,
            "allCloudsDark": all_clouds_dark,
            "latestElection": latest_election,
            "onlinePeers": candidates.iter().filter(|c| c.online).count(),
            "totalPeers": candidates.len()
        },
        "loadBalancing": {
            "strategy": "Nginx least_conn + Leader-Forwarded Writes",
            "activePeers": candidates.iter().filter(|c| c.online).count(),
            "totalPeers": candidates.len()
        },
        "routes": routes,
        "nodes": routes,
        "dbSync": {
            "status": if all_clouds_dark { "degraded" } else { "synchronized" },
            "cascadePath": if cascade_names.is_empty() { state.config.node_name.clone() } else { cascade_names.join(" -> ") },
            "sizeBytes": db_size_bytes
        }
    }))
}

// ─── 1-Click Cluster Fleet Orchestrations ────────────────────────────────────

#[derive(Deserialize)]
pub struct ClusterActionPayload {
    pub action: String,
    pub node: Option<String>,
    pub service: Option<String>,
}

pub async fn execute_cluster_action(
    State(_state): State<SharedState>,
    Json(payload): Json<ClusterActionPayload>,
) -> impl IntoResponse {
    let action = payload.action.to_lowercase();
    let (control_type, action_cmd, target_service) = match action.as_str() {
        "sync_db_cascade" | "sync-db" => ("cluster", "sync-db", "none"),
        "restart_swarm" | "restart-swarm" => ("cluster", "restart-swarm", "none"),
        "restart_node" | "restart-node" => {
            let n = payload.node.as_deref().unwrap_or("my-mac");
            ("cluster", "restart-node", n)
        }
        "flush_dns" | "flush-dns" => ("cluster", "flush-dns", "none"),
        "test_routes" | "test-routes" => ("cluster", "test-routes", "none"),
        _ => {
            return Json(serde_json::json!({
                "success": false,
                "error": format!("Unsupported cluster action: {}", action)
            }));
        }
    };

    let ipc_dir = get_ipc_dir();
    let req_id = format!("cluster_{}_{}", action_cmd, chrono::Utc::now().timestamp_millis());
    let req_path = format!("{}/{}.req", ipc_dir, req_id);
    let res_path = format!("{}/{}.res", ipc_dir, req_id);

    let content = format!("{} {} {}\n", control_type, action_cmd, target_service);
    if let Err(e) = fs::write(&req_path, &content) {
        return Json(serde_json::json!({
            "success": false,
            "error": format!("Failed to create IPC action request: {}", e)
        }));
    }

    // Wait up to 35 seconds (70 * 500ms) for host daemon
    let mut response_text = None;
    for _ in 0..70 {
        sleep(Duration::from_millis(500)).await;
        if let Ok(res) = fs::read_to_string(&res_path) {
            response_text = Some(res);
            let _ = fs::remove_file(&res_path);
            break;
        }
    }

    match response_text {
        Some(res) if res.contains("EXIT:0") => {
            let output = res
                .lines()
                .find_map(|l| l.strip_prefix("OUTPUT:"))
                .unwrap_or("Action succeeded");
            Json(serde_json::json!({
                "success": true,
                "message": format!("Cluster action '{}' executed successfully", action_cmd),
                "output": output
            }))
        }
        Some(res) => Json(serde_json::json!({
            "success": false,
            "error": format!("Cluster action failed: {}", res.trim())
        })),
        None => Json(serde_json::json!({
            "success": false,
            "error": "Timeout waiting for cluster host daemon. Check stack-service-runner.service."
        })),
    }
}

