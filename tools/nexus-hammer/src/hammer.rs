use futures_util::{SinkExt, StreamExt};
use nexus_protocol::{
    AppStatusReportPayload, HeartbeatPayload, MeshEnvelope, MeshMessage, NodeHelloPayload,
    NodeScoreReportPayload, NodeTier, TelemetryReportPayload,
};
use reqwest::Client;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct HammerRunConfig {
    pub target: String,
    pub stage_filter: String,
    pub initial_token: Option<String>,
    pub virtual_users_target: u64,
    pub unlimited_users: bool,
    pub max_concurrency: usize,
    pub ignore_circuit_breaker: bool,
    pub heavy_oom_payloads: bool,
    pub memory_flood_only: bool,
}

#[derive(Clone, Debug)]
pub struct StageConfig {
    pub name: &'static str,
    pub duration_secs: u64,
    pub auth_users: usize,
    pub web_workers: usize,
    pub app_game_workers: usize,
    pub desktop_ws: usize,
    pub mobile_ws: usize,
}

#[derive(Clone, Debug, Default)]
pub struct StageSummary {
    pub stage_name: String,
    pub duration_secs: f64,
    pub total_http: u64,
    pub rps: f64,
    pub ok_2xx: u64,
    pub err_4xx: u64,
    pub err_5xx: u64,
    pub err_net: u64,
    pub p50_ms: u64,
    pub p95_ms: u64,
    pub p99_ms: u64,
    pub max_ms: u64,
    pub ws_attempts: u64,
    pub ws_connected: u64,
    pub ws_failed: u64,
    pub ws_frames_sent: u64,
    pub ws_dropped: u64,
    pub virtual_users_simulated: u64,
    pub circuit_breaker_tripped: bool,
    pub status_counts: BTreeMap<String, u64>,
    pub sample_errors: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct TickPoint {
    pub rps: f64,
    pub err_pct: f64,
}

#[derive(Clone, Debug, Default)]
pub struct LiveSnapshot {
    pub running: bool,
    pub current_stage: String,
    pub elapsed_secs: u64,
    pub total_http: u64,
    pub ok_2xx: u64,
    pub err_4xx: u64,
    pub err_5xx: u64,
    pub err_net: u64,
    pub ws_connected: u64,
    pub ws_failed: u64,
    pub ws_frames_sent: u64,
    pub virtual_users_simulated: u64,
    pub virtual_users_target: u64,
    pub unlimited_users: bool,
    pub rps: f64,
    pub err_pct: f64,
    pub status_message: String,
    pub history: Vec<TickPoint>,
    pub completed_stages: Vec<StageSummary>,
    pub recent_logs: Vec<String>,
}

#[derive(Default)]
struct Metrics {
    total_http: AtomicU64,
    ok_2xx: AtomicU64,
    err_4xx: AtomicU64,
    err_5xx: AtomicU64,
    err_net: AtomicU64,
    ws_attempts: AtomicU64,
    ws_connected: AtomicU64,
    ws_failed: AtomicU64,
    ws_frames_sent: AtomicU64,
    ws_dropped: AtomicU64,
    virtual_users_counter: AtomicU64,
    latencies_ms: Mutex<Vec<u64>>,
    status_counts: Mutex<BTreeMap<String, u64>>,
    sample_errors: Mutex<Vec<String>>,
}

impl Metrics {
    async fn record_http(&self, status: Option<u16>, elapsed_ms: u64, err_msg: Option<String>) {
        self.total_http.fetch_add(1, Ordering::Relaxed);
        match status {
            Some(s) if s < 400 => {
                self.ok_2xx.fetch_add(1, Ordering::Relaxed);
            }
            Some(s) if s < 500 => {
                self.err_4xx.fetch_add(1, Ordering::Relaxed);
            }
            Some(_) => {
                self.err_5xx.fetch_add(1, Ordering::Relaxed);
            }
            None => {
                self.err_net.fetch_add(1, Ordering::Relaxed);
            }
        }
        {
            let mut lats = self.latencies_ms.lock().await;
            if lats.len() < 200_000 {
                lats.push(elapsed_ms);
            }
        }
        let key = status
            .map(|s| format!("HTTP {}", s))
            .unwrap_or_else(|| "NET/TIMEOUT".to_string());
        {
            let mut map = self.status_counts.lock().await;
            *map.entry(key).or_insert(0) += 1;
        }
        if let Some(msg) = err_msg {
            let mut errs = self.sample_errors.lock().await;
            if errs.len() < 15 && !errs.iter().any(|e| e == &msg) {
                errs.push(msg);
            }
        }
    }

    async fn record_ws_error(&self, msg: String) {
        self.ws_failed.fetch_add(1, Ordering::Relaxed);
        let mut errs = self.sample_errors.lock().await;
        if errs.len() < 15 && !errs.iter().any(|e| e == &msg) {
            errs.push(msg);
        }
    }
}

pub fn default_stages(max_conc: usize) -> Vec<StageConfig> {
    let scale = (max_conc as f64 / 1000.0).max(0.2);
    let s = |v: usize| -> usize { ((v as f64) * scale).round().max(1.0) as usize };
    vec![
        StageConfig {
            name: "baseline",
            duration_secs: 10,
            auth_users: 4,
            web_workers: 6,
            app_game_workers: 4,
            desktop_ws: 5,
            mobile_ws: 5,
        },
        StageConfig {
            name: "ramp",
            duration_secs: 15,
            auth_users: 30,
            web_workers: 40,
            app_game_workers: 30,
            desktop_ws: 30,
            mobile_ws: 30,
        },
        StageConfig {
            name: "hammer",
            duration_secs: 20,
            auth_users: 100,
            web_workers: 160,
            app_game_workers: 100,
            desktop_ws: 80,
            mobile_ws: 80,
        },
        StageConfig {
            name: "500k_apocalypse",
            duration_secs: 45,
            auth_users: s(200),
            web_workers: s(320),
            app_game_workers: s(220),
            desktop_ws: s(130),
            mobile_ws: s(130),
        },
    ]
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn to_ws_url(base: &str) -> String {
    if let Some(rest) = base.strip_prefix("https://") {
        format!("wss://{}/api/mesh/ws", rest.trim_end_matches('/'))
    } else if let Some(rest) = base.strip_prefix("http://") {
        format!("ws://{}/api/mesh/ws", rest.trim_end_matches('/'))
    } else {
        format!("wss://{}/api/mesh/ws", base.trim_end_matches('/'))
    }
}

fn fake_ip_for(user_idx: u64) -> String {
    format!(
        "{}.{}.{}.{}",
        ((user_idx >> 24) % 200) + 11,
        ((user_idx >> 16) % 250) + 1,
        ((user_idx >> 8) % 250) + 1,
        (user_idx % 250) + 1
    )
}

fn next_virtual_uid(metrics: &Metrics, user_target: u64, unlimited: bool) -> u64 {
    let raw = metrics.virtual_users_counter.fetch_add(1, Ordering::Relaxed);
    if unlimited {
        raw
    } else {
        raw % user_target.max(1)
    }
}

async fn fetch_single_jwt(base: &str, client: &Client) -> Option<String> {
    let uid = &Uuid::new_v4().simple().to_string()[..8];
    let email = format!("hammer_mem_{}@invalid.local", uid);
    let res = client
        .post(format!("{}/api/auth/register", base.trim_end_matches('/')))
        .json(&json!({
            "email": email,
            "password": "HammerPassword123!",
            "full_name": "Hammer Memory Probe",
            "username": format!("hammer_mem_{}", uid)
        }))
        .send()
        .await
        .ok()?;
    let body = res.text().await.ok()?;
    let v: serde_json::Value = serde_json::from_str(&body).ok()?;
    v.get("token").and_then(|t| t.as_str()).map(|s| s.to_string())
}

async fn run_memory_flood_worker(
    id: usize,
    base: String,
    client: Client,
    metrics: Arc<Metrics>,
    stop: Arc<AtomicBool>,
    shared_token: Arc<Mutex<Option<String>>>,
    user_target: u64,
    unlimited: bool,
) {
    // Pre-serialize ONE 1.5 MiB JSON payload shared across all workers (O(1) refcount clone -> <2 MB client RAM!)
    let payload_str = format!(
        "{{\"path\":\"/mem-probe\",\"referrer\":\"{}\"}}",
        "M".repeat(1_500_000)
    );
    let shared_body = bytes::Bytes::from(payload_str);
    let mut seq = 0u64;
    while !stop.load(Ordering::Relaxed) {
        seq += 1;
        let v_uid = next_virtual_uid(&metrics, user_target, unlimited);
        let fake_ip = fake_ip_for(v_uid + id as u64);
        let tok_opt = { shared_token.lock().await.clone() };

        let t0 = Instant::now();
        let req = if let (0, Some(tok)) = (seq % 2, tok_opt) {
            client
                .post(format!("{}/api/fleet/chat/messages", base))
                .header("Authorization", format!("Bearer {}", tok))
                .header("Content-Type", "application/json")
                .header("X-Forwarded-For", &fake_ip)
                .body(shared_body.clone())
        } else {
            client
                .post(format!("{}/api/track-visit", base))
                .header("Content-Type", "application/json")
                .header("X-Forwarded-For", &fake_ip)
                .body(shared_body.clone())
        };

        match req.send().await {
            Ok(resp) => {
                let code = resp.status().as_u16();
                let err = if code >= 500 {
                    Some(format!("mem_flood -> HTTP {}", code))
                } else {
                    None
                };
                drop(resp);
                metrics.record_http(Some(code), t0.elapsed().as_millis() as u64, err).await;
            }
            Err(e) => {
                metrics
                    .record_http(None, t0.elapsed().as_millis() as u64, Some(format!("mem_flood net: {}", e)))
                    .await;
            }
        }
    }
}

async fn run_auth_worker(
    id: usize,
    base: String,
    client: Client,
    metrics: Arc<Metrics>,
    stop: Arc<AtomicBool>,
    shared_token: Arc<Mutex<Option<String>>>,
    user_target: u64,
    unlimited: bool,
) {
    let mut seq = 0u64;
    while !stop.load(Ordering::Relaxed) {
        seq += 1;
        let v_uid = next_virtual_uid(&metrics, user_target, unlimited);
        let fake_ip = fake_ip_for(v_uid + seq);
        let uid = &Uuid::new_v4().simple().to_string()[..8];
        let email = format!("hammer_u{}_{}_{}@invalid.local", v_uid, id, uid);
        let username = format!("hammer_{}_{}_{}", v_uid, id, uid);
        let password = "HammerPassword123!";

        let t0 = Instant::now();
        let res = client
            .post(format!("{}/api/auth/register", base))
            .header("X-Forwarded-For", &fake_ip)
            .json(&json!({
                "email": email,
                "password": password,
                "full_name": format!("Nexus User #{}", v_uid),
                "username": username
            }))
            .send()
            .await;

        let elapsed = t0.elapsed().as_millis() as u64;
        match res {
            Ok(resp) => {
                let code = resp.status().as_u16();
                let body = resp.text().await.unwrap_or_default();
                let err = if code >= 400 {
                    Some(format!("register {}: {}", code, &body[..body.len().min(120)]))
                } else {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                        if let Some(tok) = v.get("token").and_then(|t| t.as_str()) {
                            let mut guard = shared_token.lock().await;
                            if guard.is_none() {
                                *guard = Some(tok.to_string());
                            }
                        }
                    }
                    None
                };
                metrics.record_http(Some(code), elapsed, err).await;
            }
            Err(e) => {
                metrics.record_http(None, elapsed, Some(format!("register net: {}", e))).await;
                continue;
            }
        }

        if stop.load(Ordering::Relaxed) {
            break;
        }

        // OIDC discovery + Login + Device Code mix
        let t1 = Instant::now();
        let res2 = if seq % 3 == 0 {
            client
                .get(format!("{}/.well-known/openid-configuration", base))
                .header("X-Forwarded-For", &fake_ip)
                .send()
                .await
        } else {
            client
                .post(format!("{}/api/auth/login", base))
                .header("X-Forwarded-For", &fake_ip)
                .json(&json!({
                    "identifier": email,
                    "password": password,
                    "device_name": format!("NexusClient-{}", v_uid),
                    "device_type": if v_uid % 2 == 0 { "desktop" } else { "mobile" }
                }))
                .send()
                .await
        };
        let elapsed2 = t1.elapsed().as_millis() as u64;
        match res2 {
            Ok(resp) => {
                let code = resp.status().as_u16();
                let body = resp.text().await.unwrap_or_default();
                let err = if code >= 500 {
                    Some(format!("auth {}: {}", code, &body[..body.len().min(120)]))
                } else {
                    None
                };
                metrics.record_http(Some(code), elapsed2, err).await;
            }
            Err(e) => {
                metrics.record_http(None, elapsed2, Some(format!("auth net: {}", e))).await;
            }
        }
    }
}

async fn run_web_worker(
    id: usize,
    base: String,
    client: Client,
    metrics: Arc<Metrics>,
    stop: Arc<AtomicBool>,
    user_target: u64,
    unlimited: bool,
    heavy_oom: bool,
) {
    let mut seq = 0u64;
    let big_body = if heavy_oom {
        Some(bytes::Bytes::from(format!(
            "{{\"path\":\"/oom\",\"referrer\":\"{}\"}}",
            "X".repeat(48 * 1024)
        )))
    } else {
        None
    };
    while !stop.load(Ordering::Relaxed) {
        seq += 1;
        let v_uid = next_virtual_uid(&metrics, user_target, unlimited);
        let fake_ip = fake_ip_for(v_uid + id as u64);

        let endpoints = [
            ("GET", "/"),
            ("GET", "/api/projects"),
            ("GET", "/api/profile-pic"),
            ("GET", "/api/maintenance-status"),
            ("GET", "/api/theme-config"),
            ("GET", "/install.sh"),
            ("GET", "/install.ps1"),
            ("POST", "/api/track-visit"),
        ];
        let (method, path) = endpoints[(seq as usize + id) % endpoints.len()];
        let t0 = Instant::now();
        let req = match (method, path) {
            ("POST", _) => {
                if let Some(ref b) = big_body {
                    client
                        .post(format!("{}{}", base, path))
                        .header("Content-Type", "application/json")
                        .header("X-Forwarded-For", &fake_ip)
                        .body(b.clone())
                } else {
                    client
                        .post(format!("{}{}", base, path))
                        .header("X-Forwarded-For", &fake_ip)
                        .json(&json!({ "path": format!("/app/{}", v_uid % 10), "referrer": "nexus-hammer" }))
                }
            }
            _ => client
                .get(format!("{}{}", base, path))
                .header("X-Forwarded-For", &fake_ip),
        };

        match req.send().await {
            Ok(resp) => {
                let code = resp.status().as_u16();
                let err = if code >= 500 {
                    Some(format!("{} {} -> {}", method, path, code))
                } else {
                    None
                };
                drop(resp);
                metrics.record_http(Some(code), t0.elapsed().as_millis() as u64, err).await;
            }
            Err(e) => {
                metrics.record_http(None, t0.elapsed().as_millis() as u64, Some(format!("web {}: {}", path, e))).await;
            }
        }
    }
}

async fn run_apps_games_worker(
    id: usize,
    base: String,
    client: Client,
    metrics: Arc<Metrics>,
    stop: Arc<AtomicBool>,
    shared_token: Arc<Mutex<Option<String>>>,
    user_target: u64,
    unlimited: bool,
    heavy_oom: bool,
) {
    let mut seq = 0u64;
    let chat_payload = if heavy_oom { "G".repeat(32 * 1024) } else { "GGWP Nexus!".to_string() };
    while !stop.load(Ordering::Relaxed) {
        seq += 1;
        let v_uid = next_virtual_uid(&metrics, user_target, unlimited);
        let fake_ip = fake_ip_for(v_uid + id as u64);
        let tok_opt = { shared_token.lock().await.clone() };

        if let Some(tok) = tok_opt {
            let routes = [
                ("GET", "/api/store/apps"),
                ("GET", "/api/quorum/status"),
                ("GET", "/api/fleet/nodes"),
                ("GET", "/api/system-stats"),
                ("GET", "/api/cluster/traffic"),
                ("GET", "/api/services"),
                ("GET", "/api/fleet/telemetry/bedrock"),
                ("GET", "/api/fleet/chat/messages"),
                ("POST", "/api/fleet/chat/messages"),
                ("GET", "/api/fleet/ai/conversations"),
                ("POST", "/api/fleet/ai/conversations"),
                ("POST", "/api/fleet/nodes/macos-desktop/ai/stream"),
                ("GET", "/api/fleet/nodes/macos-desktop/ai/ps"),
                ("POST", "/api/fleet/nodes/macos-desktop/command"),
                ("GET", "/api/mesh/crashes"),
            ];
            let (method, path) = routes[(seq as usize + id) % routes.len()];
            let t0 = Instant::now();
            let req = if method == "POST" && path == "/api/fleet/chat/messages" {
                client
                    .post(format!("{}{}", base, path))
                    .header("Authorization", format!("Bearer {}", tok))
                    .header("X-Forwarded-For", &fake_ip)
                    .json(&json!({ "sender": format!("player_{}", v_uid), "message": chat_payload }))
            } else if method == "POST" && path.ends_with("/ai/stream") {
                client
                    .post(format!("{}{}", base, path))
                    .header("Authorization", format!("Bearer {}", tok))
                    .header("X-Forwarded-For", &fake_ip)
                    .json(&json!({
                        "model": "llama3",
                        "prompt": format!("Heavy MacOS compute benchmark #{}", v_uid),
                        "temperature": 0.7
                    }))
            } else if method == "POST" && path.ends_with("/command") {
                client
                    .post(format!("{}{}", base, path))
                    .header("Authorization", format!("Bearer {}", tok))
                    .header("X-Forwarded-For", &fake_ip)
                    .json(&json!({
                        "action": "sys_info",
                        "args": ["--heavy-compute"]
                    }))
            } else if method == "POST" {
                client
                    .post(format!("{}{}", base, path))
                    .header("Authorization", format!("Bearer {}", tok))
                    .header("X-Forwarded-For", &fake_ip)
                    .json(&json!({ "title": format!("GameSession-{}", v_uid), "model": "llama3" }))
            } else {
                client
                    .get(format!("{}{}", base, path))
                    .header("Authorization", format!("Bearer {}", tok))
                    .header("X-Forwarded-For", &fake_ip)
            };

            match req.send().await {
                Ok(resp) => {
                    let code = resp.status().as_u16();
                    let err = if code >= 500 {
                        Some(format!("apps {} {} -> {}", method, path, code))
                    } else {
                        None
                    };
                    let _ = resp.bytes().await;
                    metrics.record_http(Some(code), t0.elapsed().as_millis() as u64, err).await;
                }
                Err(e) => {
                    metrics
                        .record_http(None, t0.elapsed().as_millis() as u64, Some(format!("apps {}: {}", path, e)))
                        .await;
                }
            }
        } else {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
}

async fn run_mesh_ws_worker(
    id: usize,
    os_kind: &'static str,
    ws_base: String,
    base_http: String,
    client: Client,
    metrics: Arc<Metrics>,
    stop: Arc<AtomicBool>,
    shared_token: Arc<Mutex<Option<String>>>,
    churn: bool,
) {
    let mut seq = 0u64;
    while !stop.load(Ordering::Relaxed) {
        seq += 1;
        if os_kind == "android" && seq % 5 == 1 {
            let t0 = Instant::now();
            if let Ok(resp) = client
                .post(format!("{}/api/auth/device/code", base_http))
                .json(&json!({ "client_name": format!("hammer-mobile-{}", id) }))
                .send()
                .await
            {
                let code = resp.status().as_u16();
                let _ = resp.bytes().await;
                metrics.record_http(Some(code), t0.elapsed().as_millis() as u64, None).await;
            }
        }

        let tok = { shared_token.lock().await.clone() };
        let ws_url = match tok {
            Some(ref t) => format!("{}?token={}", ws_base, t),
            None => ws_base.clone(),
        };

        metrics.ws_attempts.fetch_add(1, Ordering::Relaxed);
        match tokio::time::timeout(Duration::from_secs(8), connect_async(&ws_url)).await {
            Ok(Ok((ws_stream, _))) => {
                metrics.ws_connected.fetch_add(1, Ordering::Relaxed);
                let (mut sink, mut stream) = ws_stream.split();
                let node_id = format!("hammer-{}-{}", os_kind, id);
                let hello = MeshEnvelope {
                    frame_id: 1,
                    node_id: node_id.clone(),
                    timestamp: now_millis(),
                    msg: MeshMessage::NodeHello(NodeHelloPayload {
                        hostname: format!("hammer-host-{}-{}", os_kind, id),
                        os: os_kind.to_string(),
                        os_version: "14.0".to_string(),
                        arch: "x86_64".to_string(),
                        agent_version: "0.1.82-hammer".to_string(),
                        features: HashMap::from([
                            ("mesh_node".to_string(), true),
                            ("tunneling".to_string(), true),
                            ("games_relay".to_string(), true),
                        ]),
                    }),
                };
                if let Ok(txt) = serde_json::to_string(&hello) {
                    if sink.send(Message::Text(txt)).await.is_ok() {
                        metrics.ws_frames_sent.fetch_add(1, Ordering::Relaxed);
                    }
                }

                let drain = tokio::spawn(async move {
                    while let Some(Ok(_)) = stream.next().await {}
                });

                let burst_count = if churn { 4 } else { 30 };
                for frame_idx in 2..=burst_count {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let msg = match frame_idx % 4 {
                        0 => MeshMessage::Heartbeat(HeartbeatPayload { uptime_secs: frame_idx * 10 }),
                        1 => MeshMessage::TelemetryReport(TelemetryReportPayload {
                            battery_pct: Some(85),
                            is_charging: Some(false),
                            network_type: Some("5g-tunnel".to_string()),
                            mem_used_mb: Some(7168),
                            mem_total_mb: Some(8192),
                        }),
                        2 => MeshMessage::NodeScoreReport(NodeScoreReportPayload {
                            node_id: node_id.clone(),
                            term: 1,
                            fitness_pct: 91.5,
                            tier: if os_kind == "android" {
                                NodeTier::MobileAmbient
                            } else {
                                NodeTier::EdgeWorkstation
                            },
                            arch: "x86_64".to_string(),
                            installed_apps: vec!["nexus-game-relay".to_string(), "nexus-tunnel".to_string()],
                            active_leases: vec![],
                            max_db_epoch: 1,
                            all_clouds_dark: false,
                            survivor_opt_in: false,
                        }),
                        _ => MeshMessage::AppStatusReport(AppStatusReportPayload {
                            app_id: "nexus-game-relay".to_string(),
                            installed_version: "1.0.0-hammer".to_string(),
                            state: "running".to_string(),
                            container_id: Some(format!("ctr-{}", id)),
                            db_epoch: 1,
                            db_sha256: None,
                            healthy: true,
                            message: Some("Simulated tunnel & game traffic".to_string()),
                        }),
                    };
                    let env = MeshEnvelope {
                        frame_id: frame_idx,
                        node_id: node_id.clone(),
                        timestamp: now_millis(),
                        msg,
                    };
                    if let Ok(txt) = serde_json::to_string(&env) {
                        if sink.send(Message::Text(txt)).await.is_err() {
                            metrics.ws_dropped.fetch_add(1, Ordering::Relaxed);
                            break;
                        }
                        metrics.ws_frames_sent.fetch_add(1, Ordering::Relaxed);
                    }
                    tokio::time::sleep(Duration::from_millis(if churn { 80 } else { 150 })).await;
                }
                let _ = sink.close().await;
                drain.abort();
            }
            Ok(Err(e)) => {
                metrics.record_ws_error(format!("ws({}) err: {}", os_kind, e)).await;
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            Err(_) => {
                metrics.record_ws_error(format!("ws({}) handshake timeout (8s)", os_kind)).await;
            }
        }
    }
}

pub async fn purge_dummy_nodes(base: &str, token: &str) -> Result<String, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("{}/api/fleet/purge-dummy", base.trim_end_matches('/'));
    let resp = client
        .post(url)
        .header("Authorization", format!("Bearer {}", token))
        .send()
        .await
        .map_err(|e| format!("Network error: {}", e))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if status.is_success() {
        Ok(body)
    } else {
        Err(format!("HTTP {}: {}", status, body))
    }
}

pub async fn run_hammer_suite(
    run_cfg: HammerRunConfig,
    snapshot: Arc<std::sync::Mutex<LiveSnapshot>>,
    cancel_flag: Arc<AtomicBool>,
) {
    let stages = default_stages(run_cfg.max_concurrency);
    {
        let mut s = snapshot.lock().unwrap();
        s.running = true;
        s.completed_stages.clear();
        s.history.clear();
        s.recent_logs.clear();
        s.virtual_users_simulated = 0;
        s.virtual_users_target = run_cfg.virtual_users_target;
        s.unlimited_users = run_cfg.unlimited_users;
        let target_label = if run_cfg.unlimited_users {
            "UNLIMITED".to_string()
        } else {
            run_cfg.virtual_users_target.to_string()
        };
        let msg = format!(
            "Starting Nexus Hammer against {} (Target: {} virtual users, max conc: {})",
            run_cfg.target, target_label, run_cfg.max_concurrency
        );
        s.status_message = msg.clone();
        s.recent_logs.push(msg);
    }

    for cfg in &stages {
        if cancel_flag.load(Ordering::Relaxed) {
            break;
        }
        if run_cfg.stage_filter != "all" && run_cfg.stage_filter != cfg.name {
            continue;
        }

        let summary = run_single_stage(cfg, &run_cfg, snapshot.clone(), cancel_flag.clone()).await;

        let tripped = summary.circuit_breaker_tripped;
        {
            let mut s = snapshot.lock().unwrap();
            s.recent_logs.push(format!(
                "Stage '{}' done: {:.1} req/s | users={} | 2xx={} err={} | p95={}ms | WS {}/{}",
                summary.stage_name,
                summary.rps,
                summary.virtual_users_simulated,
                summary.ok_2xx,
                summary.err_5xx + summary.err_net,
                summary.p95_ms,
                summary.ws_connected,
                summary.ws_attempts
            ));
            s.completed_stages.push(summary);
        }

        if tripped && !run_cfg.ignore_circuit_breaker && run_cfg.stage_filter == "all" {
            let mut s = snapshot.lock().unwrap();
            let msg = format!("CIRCUIT BREAKER TRIPPED in '{}' — Breaking point found!", cfg.name);
            s.status_message = msg.clone();
            s.recent_logs.push(msg);
            break;
        }
    }

    let mut s = snapshot.lock().unwrap();
    s.running = false;
    if cancel_flag.load(Ordering::Relaxed) {
        s.status_message = "Stopped by user.".to_string();
    } else if s.completed_stages.iter().all(|c| !c.circuit_breaker_tripped) {
        s.status_message = "All selected stages completed.".to_string();
    }
}

async fn run_single_stage(
    cfg: &StageConfig,
    run_cfg: &HammerRunConfig,
    snapshot: Arc<std::sync::Mutex<LiveSnapshot>>,
    global_cancel: Arc<AtomicBool>,
) -> StageSummary {
    let client = Client::builder()
        .timeout(Duration::from_secs(12))
        .pool_max_idle_per_host(run_cfg.max_concurrency.min(512))
        .build()
        .expect("reqwest client");

    let metrics = Arc::new(Metrics::default());
    let stop = Arc::new(AtomicBool::new(false));
    let targets: Vec<String> = run_cfg
        .target
        .split(',')
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let targets = if targets.is_empty() {
        vec!["https://faizal.uk".to_string()]
    } else {
        targets
    };

    let shared_token = Arc::new(Mutex::new(run_cfg.initial_token.clone()));
    if run_cfg.memory_flood_only && shared_token.lock().await.is_none() {
        if let Some(tok) = fetch_single_jwt(&targets[0], &client).await {
            *shared_token.lock().await = Some(tok);
        }
    }

    let mut handles = Vec::new();
    if run_cfg.memory_flood_only {
        let flood_workers = (cfg.auth_users + cfg.web_workers + cfg.app_game_workers).max(50);
        for i in 0..flood_workers {
            let base = targets[i % targets.len()].clone();
            handles.push(tokio::spawn(run_memory_flood_worker(
                i,
                base,
                client.clone(),
                metrics.clone(),
                stop.clone(),
                shared_token.clone(),
                run_cfg.virtual_users_target,
                run_cfg.unlimited_users,
            )));
        }
    } else {
        for i in 0..cfg.auth_users {
            let base = targets[i % targets.len()].clone();
            handles.push(tokio::spawn(run_auth_worker(
                i,
                base,
                client.clone(),
                metrics.clone(),
                stop.clone(),
                shared_token.clone(),
                run_cfg.virtual_users_target,
                run_cfg.unlimited_users,
            )));
        }
        for i in 0..cfg.web_workers {
            let base = targets[i % targets.len()].clone();
            handles.push(tokio::spawn(run_web_worker(
                i,
                base,
                client.clone(),
                metrics.clone(),
                stop.clone(),
                run_cfg.virtual_users_target,
                run_cfg.unlimited_users,
                run_cfg.heavy_oom_payloads,
            )));
        }
        for i in 0..cfg.app_game_workers {
            let base = targets[i % targets.len()].clone();
            handles.push(tokio::spawn(run_apps_games_worker(
                i,
                base,
                client.clone(),
                metrics.clone(),
                stop.clone(),
                shared_token.clone(),
                run_cfg.virtual_users_target,
                run_cfg.unlimited_users,
                run_cfg.heavy_oom_payloads,
            )));
        }
    }
    for i in 0..cfg.desktop_ws {
        let base = targets[i % targets.len()].clone();
        let ws_b = to_ws_url(&base);
        handles.push(tokio::spawn(run_mesh_ws_worker(
            i,
            "linux",
            ws_b,
            base,
            client.clone(),
            metrics.clone(),
            stop.clone(),
            shared_token.clone(),
            false,
        )));
    }
    for i in 0..cfg.mobile_ws {
        let base = targets[i % targets.len()].clone();
        let ws_b = to_ws_url(&base);
        handles.push(tokio::spawn(run_mesh_ws_worker(
            i,
            "android",
            ws_b,
            base,
            client.clone(),
            metrics.clone(),
            stop.clone(),
            shared_token.clone(),
            true,
        )));
    }

    let start = Instant::now();
    let mut prev_tot = 0u64;
    let mut tripped = false;

    while start.elapsed().as_secs() < cfg.duration_secs {
        if global_cancel.load(Ordering::Relaxed) {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
        let elapsed = start.elapsed().as_secs().max(1);
        let tot = metrics.total_http.load(Ordering::Relaxed);
        let ok = metrics.ok_2xx.load(Ordering::Relaxed);
        let e4 = metrics.err_4xx.load(Ordering::Relaxed);
        let e5 = metrics.err_5xx.load(Ordering::Relaxed);
        let en = metrics.err_net.load(Ordering::Relaxed);
        let ws_ok = metrics.ws_connected.load(Ordering::Relaxed);
        let ws_fail = metrics.ws_failed.load(Ordering::Relaxed);
        let ws_frames = metrics.ws_frames_sent.load(Ordering::Relaxed);
        let v_users = metrics.virtual_users_counter.load(Ordering::Relaxed);

        let delta_rps = (tot - prev_tot) as f64;
        prev_tot = tot;
        let err_pct = if tot > 0 {
            ((e5 + en) as f64 * 100.0) / tot as f64
        } else {
            0.0
        };

        {
            let mut s = snapshot.lock().unwrap();
            s.current_stage = cfg.name.to_string();
            s.elapsed_secs = elapsed;
            s.total_http = tot;
            s.ok_2xx = ok;
            s.err_4xx = e4;
            s.err_5xx = e5;
            s.err_net = en;
            s.ws_connected = ws_ok;
            s.ws_failed = ws_fail;
            s.ws_frames_sent = ws_frames;
            s.virtual_users_simulated = v_users;
            s.rps = delta_rps;
            s.err_pct = err_pct;
            s.status_message = format!("Hammering '{}' ({}/{}s)", cfg.name, elapsed, cfg.duration_secs);
            s.history.push(TickPoint {
                rps: delta_rps,
                err_pct,
            });
            if s.history.len() > 60 {
                s.history.remove(0);
            }
        }

        if !run_cfg.ignore_circuit_breaker && tot >= 50 && (e5 + en) * 100 / tot >= 60 {
            tripped = true;
            break;
        }
    }

    stop.store(true, Ordering::Relaxed);
    for h in handles {
        let _ = tokio::time::timeout(Duration::from_secs(2), h).await;
    }

    let dur = start.elapsed().as_secs_f64().max(0.1);
    let tot = metrics.total_http.load(Ordering::Relaxed);
    let mut lats = metrics.latencies_ms.lock().await.clone();
    lats.sort_unstable();
    let pct = |p: f64| -> u64 {
        if lats.is_empty() {
            0
        } else {
            let idx = ((lats.len() as f64) * p).min((lats.len() - 1) as f64) as usize;
            lats[idx]
        }
    };

    let status_counts = metrics.status_counts.lock().await.clone();
    let sample_errors = metrics.sample_errors.lock().await.clone();

    StageSummary {
        stage_name: cfg.name.to_string(),
        duration_secs: dur,
        total_http: tot,
        rps: tot as f64 / dur,
        ok_2xx: metrics.ok_2xx.load(Ordering::Relaxed),
        err_4xx: metrics.err_4xx.load(Ordering::Relaxed),
        err_5xx: metrics.err_5xx.load(Ordering::Relaxed),
        err_net: metrics.err_net.load(Ordering::Relaxed),
        p50_ms: pct(0.50),
        p95_ms: pct(0.95),
        p99_ms: pct(0.99),
        max_ms: lats.last().copied().unwrap_or(0),
        ws_attempts: metrics.ws_attempts.load(Ordering::Relaxed),
        ws_connected: metrics.ws_connected.load(Ordering::Relaxed),
        ws_failed: metrics.ws_failed.load(Ordering::Relaxed),
        ws_frames_sent: metrics.ws_frames_sent.load(Ordering::Relaxed),
        ws_dropped: metrics.ws_dropped.load(Ordering::Relaxed),
        virtual_users_simulated: metrics.virtual_users_counter.load(Ordering::Relaxed),
        circuit_breaker_tripped: tripped,
        status_counts,
        sample_errors,
    }
}
