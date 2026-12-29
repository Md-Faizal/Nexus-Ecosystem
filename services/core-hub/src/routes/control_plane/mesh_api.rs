use crate::SharedState;
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::{HeaderMap, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    Json,
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, oneshot, RwLock};
use tracing::{error, info, warn};

// ─── Fleet Node Session ──────────────────────────────────────────────────────

#[derive(Clone, Serialize)]
pub struct NodeInfo {
    pub node_id: String,
    pub hostname: String,
    pub os: String,
    pub os_version: String,
    pub arch: String,
    pub agent_version: String,
    pub source: String,
    pub status: String, // "online" | "offline"
    pub last_seen_secs: u64,
    pub features: HashMap<String, bool>,
    pub models: Vec<String>,
    pub telemetry: Option<serde_json::Value>,
    #[serde(default)]
    pub fitness: Option<serde_json::Value>,
    #[serde(default)]
    pub authenticated: bool,
}

pub struct ActiveSession {
    pub node_id: String,
    pub hostname: String,
    pub os: String,
    pub os_version: String,
    pub arch: String,
    pub agent_version: String,
    pub features: HashMap<String, bool>,
    pub last_seen: Instant,
    pub models: Vec<String>,
    pub latest_telemetry: Option<serde_json::Value>,
    pub ws_tx: mpsc::Sender<String>,
    pub pending_commands: Arc<RwLock<HashMap<String, oneshot::Sender<CommandResult>>>>,
    pub active_ai_streams: Arc<RwLock<HashMap<String, mpsc::Sender<String>>>>,
    pub authenticated: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CommandResult {
    pub command_id: String,
    pub success: bool,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub execution_ms: u64,
}

pub struct FleetHubState {
    pub sessions: RwLock<HashMap<String, ActiveSession>>,
    pub known_nodes: RwLock<HashMap<String, NodeInfo>>,
}

impl FleetHubState {
    pub fn new() -> Self {
        Self {
            sessions: RwLock::new(HashMap::new()),
            known_nodes: RwLock::new(HashMap::new()),
        }
    }
}

// ─── WebSocket Upgrade Handler ───────────────────────────────────────────────

async fn verify_ws_credential(state: &SharedState, raw_token: &str) -> bool {
    let tok = raw_token.trim();
    if tok.is_empty() {
        return false;
    }
    if tok == state.config.admin_pin {
        return true;
    }
    if !state.config.mesh_bootstrap_token.is_empty() && tok == state.config.mesh_bootstrap_token {
        return true;
    }
    if tok.starts_with("nex_live_") {
        let hash = crate::auth::crypto::sha256_hash(tok);
        if crate::turso::is_configured() {
            let sql = "SELECT 1 FROM api_tokens t JOIN users u ON u.id = t.user_id WHERE t.token_hash = ?1 AND u.status = 'active' AND (t.expires_at IS NULL OR t.expires_at > CURRENT_TIMESTAMP)";
            if let Ok(res) = crate::turso::execute(sql, vec![crate::turso::arg_text(&hash)]).await {
                if !crate::turso::rows_of(&res).is_empty() {
                    return true;
                }
            }
        }
        if let Ok(path) = std::env::var("NEXUS_AUTH_DB_PATH") {
            let trimmed = path.trim();
            if !trimmed.is_empty() && std::path::Path::new(trimmed).exists() {
                if let Ok(auth_conn) = rusqlite::Connection::open(trimmed) {
                    let ok = auth_conn
                        .query_row(
                            "SELECT 1 FROM api_tokens t JOIN users u ON u.id = t.user_id WHERE t.token_hash = ?1 AND u.status = 'active' AND (t.expires_at IS NULL OR t.expires_at > CURRENT_TIMESTAMP)",
                            rusqlite::params![hash],
                            |_| Ok(true),
                        )
                        .unwrap_or(false);
                    if ok {
                        return true;
                    }
                }
            }
        }
        let conn = state.db.lock().await;
        return conn
            .query_row(
                "SELECT 1 FROM api_tokens t JOIN users u ON u.id = t.user_id WHERE t.token_hash = ?1 AND u.status = 'active' AND (t.expires_at IS NULL OR t.expires_at > CURRENT_TIMESTAMP)",
                rusqlite::params![hash],
                |_| Ok(true),
            )
            .unwrap_or(false);
    }
    state.verify_jwt_claims(tok).is_ok()
}

pub async fn handle_mesh_ws(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    State(state): State<SharedState>,
) -> Response {
    let raw_token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().strip_prefix("Bearer ").unwrap_or(s).trim().to_string())
        .or_else(|| headers.get("x-admin-pin").and_then(|v| v.to_str().ok()).map(|s| s.trim().to_string()))
        .or_else(|| query.get("token").cloned())
        .unwrap_or_default();

    let is_authenticated = verify_ws_credential(&state, &raw_token).await;
    let strict_pat = crate::db::get_setting(&state.db, "mesh_require_pat")
        .await
        .map(|v| v == "true")
        .unwrap_or(false);

    if strict_pat && !is_authenticated {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "success": false,
                "error": "Mesh WebSocket requires a valid Nexus PAT (nex_live_...) or JWT"
            })),
        )
            .into_response();
    }

    if !is_authenticated {
        warn!("Mesh WS connection accepted in legacy unauthenticated mode (set mesh_require_pat=true after pairing nodes)");
    }

    ws.on_upgrade(move |socket| handle_node_connection(socket, state, is_authenticated))
        .into_response()
}

async fn handle_node_connection(socket: WebSocket, state: SharedState, authenticated: bool) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::channel::<String>(100);

    // Forward outgoing messages over WebSocket
    let sink_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if sink.send(Message::Text(msg.into())).await.is_err() {
                break;
            }
        }
    });

    let mut current_node_id: Option<String> = None;
    let pending_commands = Arc::new(RwLock::new(HashMap::<String, oneshot::Sender<CommandResult>>::new()));
    let active_ai_streams = Arc::new(RwLock::new(HashMap::<String, mpsc::Sender<String>>::new()));

    while let Some(Ok(msg)) = stream.next().await {
        match msg {
            Message::Text(text) => {
                if let Ok(frame) = serde_json::from_str::<serde_json::Value>(&text) {
                    let node_id = frame.get("node_id").and_then(|v| v.as_str()).unwrap_or("unknown").to_string();
                    let msg_obj = frame.get("msg").cloned().unwrap_or_default();
                    let msg_type = msg_obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    let payload = msg_obj.get("payload").cloned().unwrap_or_default();

                    current_node_id = Some(node_id.clone());

                    match msg_type {
                        "node_hello" => {
                            let hostname = payload.get("hostname").and_then(|v| v.as_str()).unwrap_or("unknown").to_string();
                            let os = payload.get("os").and_then(|v| v.as_str()).unwrap_or("unknown").to_string();
                            let os_ver = payload.get("os_version").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let arch = payload.get("arch").and_then(|v| v.as_str()).unwrap_or("unknown").to_string();
                            let agent_ver = payload.get("agent_version").and_then(|v| v.as_str()).unwrap_or("0.1.0").to_string();
                            let features: HashMap<String, bool> = serde_json::from_value(payload.get("features").cloned().unwrap_or(serde_json::json!({}))).unwrap_or_default();
                            let source = if features.get("mobile") == Some(&true) || os.eq_ignore_ascii_case("android") {
                                "android"
                            } else {
                                "agent"
                            };

                            info!("Fleet Node Connected: {} ({}, {})", node_id, hostname, os);

                            let session = ActiveSession {
                                node_id: node_id.clone(),
                                hostname: hostname.clone(),
                                os: os.clone(),
                                os_version: os_ver.clone(),
                                arch: arch.clone(),
                                agent_version: agent_ver.clone(),
                                features: features.clone(),
                                last_seen: Instant::now(),
                                models: vec![],
                                latest_telemetry: None,
                                ws_tx: tx.clone(),
                                pending_commands: pending_commands.clone(),
                                active_ai_streams: active_ai_streams.clone(),
                                authenticated,
                            };

                            let mut sessions = state.fleet.sessions.write().await;
                            sessions.insert(node_id.clone(), session);

                            let db = state.db.clone();
                            let nid_db = node_id.clone();
                            let host_db = hostname.clone();
                            let os_db = os.clone();
                            let os_ver_db = os_ver.clone();
                            let arch_db = arch.clone();
                            let agent_ver_db = agent_ver.clone();
                            tokio::spawn(async move {
                                let conn = db.lock().await;
                                let _ = conn.execute(
                                    r#"INSERT INTO fleet_nodes_history (node_id, hostname, os, os_version, arch, agent_version, source, status, last_seen)
                                       VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'online', CURRENT_TIMESTAMP)
                                       ON CONFLICT(node_id) DO UPDATE SET
                                           hostname = excluded.hostname,
                                           os = excluded.os,
                                           os_version = excluded.os_version,
                                           arch = excluded.arch,
                                           agent_version = excluded.agent_version,
                                           source = excluded.source,
                                           status = 'online',
                                           last_seen = CURRENT_TIMESTAMP"#,
                                    rusqlite::params![nid_db, host_db, os_db, os_ver_db, arch_db, agent_ver_db, source],
                                );
                            });

                            let mut known = state.fleet.known_nodes.write().await;
                            known.insert(
                                node_id.clone(),
                                NodeInfo {
                                    node_id: node_id.clone(),
                                    hostname,
                                    os,
                                    os_version: os_ver,
                                    arch,
                                    agent_version: agent_ver,
                                    source: source.into(),
                                    status: "online".into(),
                                    last_seen_secs: 0,
                                    features,
                                    models: vec![],
                                    telemetry: None,
                                    fitness: None,
                                    authenticated,
                                },
                            );

                            // Anticipation Hook: Node connected, attempt immediate mail spool drain
                            let state_drain = state.clone();
                            tokio::spawn(async move {
                                drain_spool_to_best_node(&state_drain).await;
                            });

                            // Push any pending Store CI/CD upgrades queued while node was offline
                            if authenticated {
                                let state_upgrade = state.clone();
                                let nid_up = node_id.clone();
                                tokio::spawn(async move {
                                    let pending_apps: Vec<String> = {
                                        let conn = state_upgrade.db.lock().await;
                                        let mut out = Vec::new();
                                        if let Ok(mut stmt) = conn.prepare(
                                            "SELECT app_id FROM node_installed_apps WHERE node_id = ?1 AND pending_upgrade_version IS NOT NULL",
                                        ) {
                                            if let Ok(rows) = stmt.query_map(rusqlite::params![nid_up], |r| r.get::<_, String>(0)) {
                                                for a in rows.flatten() {
                                                    out.push(a);
                                                }
                                            }
                                        }
                                        out
                                    };
                                    for aid in pending_apps {
                                        if let Some(app) = crate::db::get_store_app(&state_upgrade.db, &aid).await {
                                            let _ = crate::routes::store_api::dispatch_install_to_node(&state_upgrade, &app, &nid_up, true).await;
                                        }
                                    }
                                });
                            }
                        }

                        "heartbeat" => {
                            let mut sessions = state.fleet.sessions.write().await;
                            if let Some(session) = sessions.get_mut(&node_id) {
                                session.last_seen = Instant::now();
                            }

                            // Reply HeartbeatAck
                            let ack = serde_json::json!({
                                "frame_id": 0,
                                "node_id": "hub",
                                "timestamp": SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64,
                                "msg": {
                                    "type": "heartbeat_ack",
                                    "payload": {
                                        "live_mode": false,
                                        "server_time": SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
                                    }
                                }
                            });
                            let _ = tx.send(ack.to_string()).await;
                        }

                        "telemetry_report" => {
                            let mut models_for_db = Vec::new();
                            let mut sessions = state.fleet.sessions.write().await;
                            if let Some(session) = sessions.get_mut(&node_id) {
                                session.last_seen = Instant::now();
                                session.latest_telemetry = Some(payload.clone());

                                if let Some(ai) = payload.get("ai_engine") {
                                    if let Some(models) = ai.get("models").and_then(|m| m.as_array()) {
                                        session.models = models.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect();
                                        models_for_db = session.models.clone();
                                    }
                                }
                            }

                            let db = state.db.clone();
                            let nid_db = node_id.clone();
                            let tel_str = payload.to_string();
                            let models_str = serde_json::to_string(&models_for_db).unwrap_or_default();
                            tokio::spawn(async move {
                                let conn = db.lock().await;
                                let _ = conn.execute(
                                    "UPDATE fleet_nodes_history SET last_telemetry = ?1, last_models = ?2, status = 'online', last_seen = CURRENT_TIMESTAMP WHERE node_id = ?3",
                                    rusqlite::params![tel_str, models_str, nid_db],
                                );
                            });

                            let mut known = state.fleet.known_nodes.write().await;
                            if let Some(k) = known.get_mut(&node_id) {
                                k.telemetry = Some(payload);
                                k.status = "online".into();
                                k.last_seen_secs = 0;
                            }
                        }

                        "command_ack" => {
                            if let Ok(ack) = serde_json::from_value::<CommandResult>(payload) {
                                let mut pending = pending_commands.write().await;
                                if let Some(sender) = pending.remove(&ack.command_id) {
                                    let _ = sender.send(ack);
                                }
                            }
                        }

                        "mail_dispatch_ack" => {
                            let task_id = payload.get("task_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let success = payload.get("success").and_then(|v| v.as_bool()).unwrap_or(false);
                            let error_msg = payload.get("error").and_then(|v| v.as_str()).map(|s| s.to_string());
                            if !task_id.is_empty() {
                                let db = state.db.clone();
                                let nid = node_id.clone();
                                tokio::spawn(async move {
                                    if success {
                                        info!("Mail task {} successfully dispatched by node {}", task_id, nid);
                                        let _ = crate::db::mark_mail_spool_sent(&db, &task_id, &nid).await;
                                    } else {
                                        let err = error_msg.unwrap_or_else(|| "Local worker reported failure".into());
                                        error!("Mail task {} failed on node {}: {}", task_id, nid, err);
                                        let _ = crate::db::mark_mail_spool_failed(&db, &task_id, &err).await;
                                    }
                                });
                            }
                        }

                        "crash_report" => {
                            let crash_id = payload.get("crash_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            if !crash_id.is_empty() {
                                let hostname = payload.get("hostname").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let agent_version = payload.get("agent_version").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let os = payload.get("os").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let arch = payload.get("arch").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let component = payload.get("component").and_then(|v| v.as_str()).unwrap_or("unknown").to_string();
                                let kind = payload.get("kind").and_then(|v| v.as_str()).unwrap_or("panic").to_string();
                                let message = payload.get("message").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let location = payload.get("location").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let backtrace = payload.get("backtrace").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let occurred_at = payload.get("occurred_at").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let recovered = if payload.get("recovered").and_then(|v| v.as_bool()).unwrap_or(false) { 1i64 } else { 0i64 };
                                let restart_attempt = payload.get("restart_attempt").and_then(|v| v.as_i64()).unwrap_or(0);

                                let db = state.db.clone();
                                let nid_db = node_id.clone();
                                tokio::spawn(async move {
                                    let conn = db.lock().await;
                                    let _ = conn.execute(
                                        "INSERT OR IGNORE INTO fleet_crash_reports (crash_id, node_id, hostname, agent_version, os, arch, component, kind, message, location, backtrace, recovered, restart_attempt, occurred_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                                        rusqlite::params![
                                            crash_id, nid_db, hostname, agent_version, os, arch, component, kind, message, location, backtrace, recovered, restart_attempt, occurred_at
                                        ],
                                    );
                                });
                            }
                        }

                        "ai_stream_chunk" => {
                            let req_id = payload.get("request_id").and_then(|v| v.as_str()).unwrap_or("");
                            let token = payload.get("token").and_then(|v| v.as_str()).unwrap_or("");
                            let done = payload.get("done").and_then(|v| v.as_bool()).unwrap_or(false);

                            let streams = active_ai_streams.read().await;
                            if let Some(stream_tx) = streams.get(req_id) {
                                let _ = stream_tx.send(token.to_string()).await;
                                if done {
                                    drop(streams);
                                    let mut streams_mut = active_ai_streams.write().await;
                                    streams_mut.remove(req_id);
                                }
                            }
                        }

                        "node_score_report" => {
                            if let Ok(report) = serde_json::from_value::<nexus_protocol::NodeScoreReportPayload>(payload) {
                                let mut scores = state.quorum.node_scores.write().await;
                                scores.insert(node_id.clone(), report);
                            }
                        }

                        "quorum_vote_response" => {
                            if let Ok(resp) = serde_json::from_value::<nexus_protocol::QuorumVoteResponsePayload>(payload) {
                                let pending = state.quorum.pending_votes.read().await;
                                if let Some(vtx) = pending.get(&resp.election_id) {
                                    let _ = vtx.send(resp).await;
                                }
                            }
                        }

                        "app_status_report" => {
                            if let Ok(report) = serde_json::from_value::<nexus_protocol::AppStatusReportPayload>(payload) {
                                let _ = crate::db::upsert_node_installed_app(&state.db, &node_id, &report).await;
                            }
                        }

                        "db_sync_notice" => {
                            if authenticated {
                                if let Ok(notice) = serde_json::from_value::<nexus_protocol::DbSyncNoticePayload>(payload) {
                                    let current_ep = crate::db::latest_db_epoch_for_app(&state.db, &notice.app_id).await;
                                    if notice.epoch >= current_ep {
                                        let _ = crate::db::record_db_snapshot(&state.db, &notice).await;
                                    }
                                }
                            }
                        }

                        _ => {}
                    }
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }

    if let Some(node_id) = current_node_id {
        info!("Fleet Node Disconnected: {}", node_id);
        let mut sessions = state.fleet.sessions.write().await;
        sessions.remove(&node_id);

        let mut known = state.fleet.known_nodes.write().await;
        if let Some(k) = known.get_mut(&node_id) {
            k.status = "offline".into();
        }

        let db = state.db.clone();
        let nid_db = node_id.clone();
        tokio::spawn(async move {
            let conn = db.lock().await;
            let _ = conn.execute(
                "UPDATE fleet_nodes_history SET status = 'offline', last_seen = CURRENT_TIMESTAMP WHERE node_id = ?1",
                rusqlite::params![nid_db],
            );
        });
    }

    sink_task.abort();
}

// ─── REST Endpoints for Admin Panel ──────────────────────────────────────────

pub async fn list_nodes(State(state): State<SharedState>) -> Json<Vec<NodeInfo>> {
    let sessions = state.fleet.sessions.read().await;
    let mut node_map: HashMap<String, NodeInfo> = HashMap::new();

    // 1. Fetch persisted node history from SQLite
    let conn = state.db.lock().await;
    if let Ok(mut stmt) = conn.prepare("SELECT node_id, hostname, os, os_version, arch, agent_version, status, last_seen, last_telemetry, last_models, source FROM fleet_nodes_history") {
        if let Ok(rows) = stmt.query_map([], |row| {
            let nid: String = row.get(0)?;
            let host: String = row.get(1)?;
            let os: String = row.get(2)?;
            let os_ver: String = row.get(3)?;
            let arch: String = row.get(4)?;
            let agent_ver: String = row.get(5)?;
            let _status: String = row.get(6)?;
            let _last_seen_str: String = row.get(7)?;
            let last_tel_str: Option<String> = row.get(8)?;
            let last_models_str: Option<String> = row.get(9)?;
            let source: String = row.get(10)?;

            let telemetry: Option<serde_json::Value> = last_tel_str.and_then(|s| serde_json::from_str(&s).ok());
            let models: Vec<String> = last_models_str.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();

            Ok(NodeInfo {
                node_id: nid,
                hostname: host,
                os,
                os_version: os_ver,
                arch,
                agent_version: agent_ver,
                source,
                status: "offline".into(),
                last_seen_secs: 999999,
                features: HashMap::new(),
                models,
                telemetry,
                fitness: None,
                authenticated: false,
            })
        }) {
            for r in rows.flatten() {
                node_map.insert(r.node_id.clone(), r);
            }
        }
    }
    drop(conn);

    // 2. Overlay live sessions from in-memory mesh state
    let known = state.fleet.known_nodes.read().await.clone();
    for (id, mut node) in known {
        if let Some(sess) = sessions.get(&id) {
            node.status = "online".into();
            node.last_seen_secs = sess.last_seen.elapsed().as_secs();
            node.source = if sess.features.get("mobile") == Some(&true) || sess.os.eq_ignore_ascii_case("android") {
                "android".into()
            } else {
                "agent".into()
            };
            node.features = sess.features.clone();
            node.models = sess.models.clone();
            node.telemetry = sess.latest_telemetry.clone();
            node.authenticated = sess.authenticated;
        } else {
            node.status = "offline".into();
        }
        node_map.insert(id, node);
    }

    let backend_id = state.config.node_name.trim().to_string();
    if !backend_id.is_empty() && !node_map.contains_key(&backend_id) {
        let mut sys = sysinfo::System::new();
        sys.refresh_cpu_all();
        sys.refresh_memory();
        let total_bytes = sys.total_memory();
        let used_bytes = sys.used_memory();
        let used_pct = if total_bytes > 0 {
            used_bytes as f32 / total_bytes as f32 * 100.0
        } else {
            0.0
        };
        let backend_hostname = sysinfo::System::host_name().unwrap_or_else(|| backend_id.clone());
        let cpu_model = sys.cpus().first().map(|cpu| cpu.brand().to_string()).unwrap_or_default();
        node_map.insert(
            backend_id.clone(),
            NodeInfo {
                node_id: backend_id.clone(),
                hostname: backend_hostname.clone(),
                os: sysinfo::System::name().unwrap_or_else(|| "Unknown".into()),
                os_version: sysinfo::System::os_version().unwrap_or_default(),
                arch: std::env::consts::ARCH.into(),
                agent_version: env!("CARGO_PKG_VERSION").into(),
                source: "backend".into(),
                status: "online".into(),
                last_seen_secs: 0,
                features: HashMap::from([("backend".into(), true)]),
                models: Vec::new(),
                telemetry: Some(serde_json::json!({
                    "hostname": backend_hostname,
                    "os_label": format!(
                        "{} {}",
                        sysinfo::System::name().unwrap_or_else(|| "Unknown".into()),
                        sysinfo::System::os_version().unwrap_or_default()
                    ),
                    "uptime_secs": sysinfo::System::uptime(),
                    "cpu": {
                        "model": cpu_model,
                        "logical_cores": sys.cpus().len(),
                        "usage_pct": sys.global_cpu_usage()
                    },
                    "memory": {
                        "total_bytes": total_bytes,
                        "used_bytes": used_bytes,
                        "used_pct": used_pct
                    }
                })),
                fitness: None,
                authenticated: false,
            },
        );
    }

    let mut result: Vec<NodeInfo> = node_map.into_values().collect();

    // Only calculate fitness when the node has real, current resource telemetry.
    for node in &mut result {
        node.fitness = if node.status == "online" {
            node.telemetry.as_ref().and_then(|telemetry| {
                let cpu_usage = telemetry
                    .get("cpu")
                    .and_then(|cpu| cpu.get("usage_pct"))
                    .and_then(|value| value.as_f64())? as f32;
                let memory = telemetry.get("memory")?;
                let total_bytes = memory.get("total_bytes").and_then(|value| value.as_u64())?;
                let used_bytes = memory.get("used_bytes").and_then(|value| value.as_u64())?;
                if total_bytes == 0 {
                    return None;
                }

                let ram_headroom_pct =
                    (100.0 - used_bytes as f32 / total_bytes as f32 * 100.0).clamp(0.0, 100.0);
                let cpu_headroom_pct = (100.0 - cpu_usage).clamp(0.0, 100.0);
                let fitness_pct = (0.55 * ram_headroom_pct + 0.45 * cpu_headroom_pct)
                    .clamp(0.0, 100.0);
                Some(serde_json::json!({
                    "fitness_pct": (fitness_pct * 10.0).round() / 10.0,
                    "tier": node.source,
                    "ram_headroom_pct": (ram_headroom_pct * 10.0).round() / 10.0,
                    "cpu_headroom_pct": (cpu_headroom_pct * 10.0).round() / 10.0,
                    "role_label": format!("{} node", node.source),
                    "metrics_available": true
                }))
            })
        } else {
            None
        };
    }

    // Sort: online first, then by highest fitness percentage score
    result.sort_by(|a, b| {
        let score_a = a.fitness.as_ref().and_then(|f| f.get("fitness_pct")).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let score_b = b.fitness.as_ref().and_then(|f| f.get("fitness_pct")).and_then(|v| v.as_f64()).unwrap_or(0.0);
        b.status.cmp(&a.status).then_with(|| score_b.partial_cmp(&score_a).unwrap_or(std::cmp::Ordering::Equal))
    });

    Json(result)
}

#[derive(Deserialize)]
pub struct RegisterManualNodePayload {
    pub node_id: String,
    pub hostname: String,
    pub os: String,
    #[serde(default)]
    pub os_version: String,
    #[serde(default)]
    pub arch: String,
}

#[derive(Deserialize)]
pub struct UpdateNodeMetadataPayload {
    pub hostname: String,
    pub os: String,
    #[serde(default)]
    pub os_version: String,
    #[serde(default)]
    pub arch: String,
}

fn validate_node_metadata(hostname: &str, os: &str, os_version: &str, arch: &str) -> Result<(), &'static str> {
    if hostname.trim().is_empty() || hostname.len() > 255 {
        return Err("Hostname is required and must be at most 255 characters.");
    }
    if os.trim().is_empty() || os.len() > 64 {
        return Err("Operating system is required and must be at most 64 characters.");
    }
    if os_version.len() > 128 || arch.len() > 64 {
        return Err("OS version or architecture is too long.");
    }
    Ok(())
}

fn valid_node_id(node_id: &str) -> bool {
    !node_id.trim().is_empty()
        && node_id.len() <= 128
        && node_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || "-_.:".contains(ch))
}

pub async fn register_manual_node(
    State(state): State<SharedState>,
    Json(payload): Json<RegisterManualNodePayload>,
) -> impl IntoResponse {
    let node_id = payload.node_id.trim();
    if !valid_node_id(node_id) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"success": false, "error": "Node ID may contain only letters, numbers, '.', '_', ':' or '-' (max 128 characters)."})),
        )
            .into_response();
    }
    if node_id == state.config.node_name.trim() {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({"success": false, "error": "The serving backend is registered automatically and cannot be added manually."})),
        )
            .into_response();
    }
    if let Err(message) = validate_node_metadata(&payload.hostname, &payload.os, &payload.os_version, &payload.arch) {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"success": false, "error": message}))).into_response();
    }

    let sessions = state.fleet.sessions.read().await;
    if sessions.contains_key(node_id) {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({"success": false, "error": "This node is already connected and was discovered automatically."})),
        )
            .into_response();
    }

    let conn = state.db.lock().await;
    let inserted = match conn.execute(
        "INSERT OR IGNORE INTO fleet_nodes_history (node_id, hostname, os, os_version, arch, agent_version, source, status, last_seen) VALUES (?1, ?2, ?3, ?4, ?5, '', 'manual', 'offline', CURRENT_TIMESTAMP)",
        rusqlite::params![node_id, payload.hostname.trim(), payload.os.trim(), payload.os_version.trim(), payload.arch.trim()],
    ) {
        Ok(rows) => rows,
        Err(error) => {
            error!("Failed to register manual fleet node {}: {}", node_id, error);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"success": false, "error": "Could not save node registration."}))).into_response();
        }
    };
    if inserted == 0 {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({"success": false, "error": "A node with this ID already exists."})),
        )
            .into_response();
    }
    drop(conn);

    let node = NodeInfo {
        node_id: node_id.into(),
        hostname: payload.hostname.trim().into(),
        os: payload.os.trim().into(),
        os_version: payload.os_version.trim().into(),
        arch: payload.arch.trim().into(),
        agent_version: String::new(),
        source: "manual".into(),
        status: "offline".into(),
        last_seen_secs: 999999,
        features: HashMap::new(),
        models: Vec::new(),
        telemetry: None,
        fitness: None,
        authenticated: false,
    };
    state.fleet.known_nodes.write().await.insert(node_id.into(), node.clone());
    (StatusCode::CREATED, Json(serde_json::json!({"success": true, "node": node}))).into_response()
}

pub async fn update_node_metadata(
    State(state): State<SharedState>,
    Path(node_id): Path<String>,
    Json(payload): Json<UpdateNodeMetadataPayload>,
) -> impl IntoResponse {
    if node_id == state.config.node_name.trim() {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({"success": false, "error": "The serving backend is managed automatically."})),
        )
            .into_response();
    }
    if let Err(message) = validate_node_metadata(&payload.hostname, &payload.os, &payload.os_version, &payload.arch) {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"success": false, "error": message}))).into_response();
    }

    let sessions = state.fleet.sessions.read().await;
    if sessions.contains_key(&node_id) {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({"success": false, "error": "Disconnect the node before editing its reported identity."})),
        )
            .into_response();
    }
    let conn = state.db.lock().await;
    let updated = match conn.execute(
        "UPDATE fleet_nodes_history SET hostname = ?1, os = ?2, os_version = ?3, arch = ?4 WHERE node_id = ?5 AND source != 'backend'",
        rusqlite::params![payload.hostname.trim(), payload.os.trim(), payload.os_version.trim(), payload.arch.trim(), node_id],
    ) {
        Ok(rows) => rows,
        Err(error) => {
            error!("Failed to update fleet node {}: {}", node_id, error);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"success": false, "error": "Could not update node metadata."}))).into_response();
        }
    };
    drop(conn);
    if updated == 0 {
        return (StatusCode::NOT_FOUND, Json(serde_json::json!({"success": false, "error": "Node not found."}))).into_response();
    }

    if let Some(node) = state.fleet.known_nodes.write().await.get_mut(&node_id) {
        node.hostname = payload.hostname.trim().into();
        node.os = payload.os.trim().into();
        node.os_version = payload.os_version.trim().into();
        node.arch = payload.arch.trim().into();
    }
    (StatusCode::OK, Json(serde_json::json!({"success": true, "status": "updated"}))).into_response()
}

pub async fn forget_node(
    State(state): State<SharedState>,
    Path(node_id): Path<String>,
) -> impl IntoResponse {
    if node_id == state.config.node_name.trim() {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({"success": false, "error": "The serving backend is managed automatically."})),
        )
            .into_response();
    }
    let sessions = state.fleet.sessions.read().await;
    if sessions.contains_key(&node_id) {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({"success": false, "error": "Disconnect the node before forgetting it. A reconnecting authenticated agent will register again."})),
        )
            .into_response();
    }

    let removal: Result<bool, rusqlite::Error> = {
        let mut conn = state.db.lock().await;
        (|| {
            let transaction = conn.transaction()?;
            let deleted = transaction.execute(
                "DELETE FROM fleet_nodes_history WHERE node_id = ?1 AND source != 'backend'",
                [&node_id],
            )?;
            if deleted == 0 {
                return Ok(false);
            }
            transaction.execute(
                "DELETE FROM node_installed_apps WHERE node_id = ?1",
                [&node_id],
            )?;
            transaction.commit()?;
            Ok(true)
        })()
    };
    match removal {
        Ok(true) => {}
        Ok(false) => {
            return (StatusCode::NOT_FOUND, Json(serde_json::json!({"success": false, "error": "Node not found."}))).into_response();
        }
        Err(error) => {
            error!("Failed to remove fleet node {}: {}", node_id, error);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"success": false, "error": "Could not remove node."}))).into_response();
        }
    }

    state.fleet.known_nodes.write().await.remove(&node_id);
    state.quorum.node_scores.write().await.remove(&node_id);
    (StatusCode::OK, Json(serde_json::json!({"success": true, "status": "forgotten"}))).into_response()
}

#[derive(Deserialize)]
pub struct CommandPayload {
    pub action: String,
    #[serde(default)]
    pub args: Vec<String>,
}

pub async fn dispatch_command(
    State(state): State<SharedState>,
    Path(node_id): Path<String>,
    Json(payload): Json<CommandPayload>,
) -> impl IntoResponse {
    let sessions = state.fleet.sessions.read().await;
    let session = match sessions.get(&node_id) {
        Some(s) => s,
        None => return (StatusCode::NOT_FOUND, Json(serde_json::json!({"error": "Node not connected"}))),
    };

    let command_id = uuid::Uuid::new_v4().to_string();
    let (tx, rx) = oneshot::channel();

    {
        let mut pending = session.pending_commands.write().await;
        pending.insert(command_id.clone(), tx);
    }

    let frame = serde_json::json!({
        "frame_id": 1,
        "node_id": "hub",
        "timestamp": SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64,
        "msg": {
            "type": "command_dispatch",
            "payload": {
                "command_id": command_id.clone(),
                "action": payload.action,
                "args": payload.args,
                "nonce": uuid::Uuid::new_v4().to_string(),
            }
        }
    });

    if session.ws_tx.send(frame.to_string()).await.is_err() {
        return (StatusCode::BAD_GATEWAY, Json(serde_json::json!({"error": "Failed to dispatch command"})));
    }

    match tokio::time::timeout(Duration::from_secs(8), rx).await {
        Ok(Ok(res)) => (StatusCode::OK, Json(serde_json::to_value(res).unwrap())),
        _ => (StatusCode::GATEWAY_TIMEOUT, Json(serde_json::json!({"error": "Command execution timed out"}))),
    }
}

#[derive(Deserialize)]
pub struct FeatureUpdatePayload {
    pub features: HashMap<String, bool>,
    pub poll_interval_secs: Option<u64>,
}

pub async fn update_node_features(
    State(state): State<SharedState>,
    Path(node_id): Path<String>,
    Json(payload): Json<FeatureUpdatePayload>,
) -> impl IntoResponse {
    let mut sessions = state.fleet.sessions.write().await;
    let session = match sessions.get_mut(&node_id) {
        Some(s) => s,
        None => return (StatusCode::NOT_FOUND, Json(serde_json::json!({"error": "Node not connected"}))),
    };

    let features = payload.features;
    let frame = serde_json::json!({
        "frame_id": 2,
        "node_id": "hub",
        "timestamp": SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64,
        "msg": {
            "type": "config_sync",
            "payload": {
                "features": features.clone(),
                "poll_interval_secs": payload.poll_interval_secs
            }
        }
    });

    if session.ws_tx.send(frame.to_string()).await.is_err() {
        return (StatusCode::BAD_GATEWAY, Json(serde_json::json!({"error": "Failed to send feature configuration"})));
    }
    session.features = features;
    (StatusCode::OK, Json(serde_json::json!({"status": "updated"})))
}

// ─── AI Streaming Endpoint (SSE) ─────────────────────────────────────────────

#[derive(Deserialize)]
pub struct AiPromptRequest {
    pub model: String,
    pub prompt: String,
    pub system_prompt: Option<String>,
    pub temperature: Option<f32>,
}

pub async fn stream_ai_prompt(
    State(state): State<SharedState>,
    Path(node_id): Path<String>,
    Json(payload): Json<AiPromptRequest>,
) -> Response {
    let sessions = state.fleet.sessions.read().await;
    let session = match sessions.get(&node_id) {
        Some(s) => s,
        None => return (StatusCode::NOT_FOUND, "Node offline").into_response(),
    };

    let request_id = uuid::Uuid::new_v4().to_string();
    let (tx, rx) = mpsc::channel::<String>(100);

    {
        let mut streams = session.active_ai_streams.write().await;
        streams.insert(request_id.clone(), tx);
    }

    let frame = serde_json::json!({
        "frame_id": 3,
        "node_id": "hub",
        "timestamp": SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64,
        "msg": {
            "type": "ai_prompt",
            "payload": {
                "request_id": request_id,
                "model": payload.model,
                "prompt": payload.prompt,
                "system_prompt": payload.system_prompt,
                "temperature": payload.temperature,
            }
        }
    });

    if session.ws_tx.send(frame.to_string()).await.is_err() {
        return (StatusCode::BAD_GATEWAY, "Failed to send prompt to node").into_response();
    }

    let stream = tokio_stream::wrappers::ReceiverStream::new(rx)
        .map(|chunk| Ok::<_, Infallible>(Event::default().data(chunk)));

    Sse::new(stream).keep_alive(KeepAlive::default()).into_response()
}

#[derive(Deserialize)]
pub struct ModelVramActionPayload {
    pub model: String,
    pub keep_alive: Option<String>,
}

pub async fn load_model_vram(
    State(state): State<SharedState>,
    Path(node_id): Path<String>,
    Json(payload): Json<ModelVramActionPayload>,
) -> impl IntoResponse {
    let dur = payload.keep_alive.unwrap_or_else(|| "15m".into());
    let cmd = CommandPayload {
        action: "ollama_load".into(),
        args: vec![payload.model, dur],
    };
    dispatch_command(State(state), Path(node_id), Json(cmd)).await
}

pub async fn unload_model_vram(
    State(state): State<SharedState>,
    Path(node_id): Path<String>,
    Json(payload): Json<ModelVramActionPayload>,
) -> impl IntoResponse {
    let cmd = CommandPayload {
        action: "ollama_unload".into(),
        args: vec![payload.model],
    };
    dispatch_command(State(state), Path(node_id), Json(cmd)).await
}

pub async fn get_vram_processes(
    State(state): State<SharedState>,
    Path(node_id): Path<String>,
) -> impl IntoResponse {
    let cmd = CommandPayload {
        action: "ollama_ps".into(),
        args: vec![],
    };
    dispatch_command(State(state), Path(node_id), Json(cmd)).await
}

// ─── Remote Model Pull ────────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct ModelPullPayload {
    pub model: String,
}

pub async fn pull_model(
    State(state): State<SharedState>,
    Path(node_id): Path<String>,
    Json(payload): Json<ModelPullPayload>,
) -> impl IntoResponse {
    let cmd = CommandPayload {
        action: "ollama_pull".into(),
        args: vec![payload.model],
    };
    dispatch_command(State(state), Path(node_id), Json(cmd)).await
}

// ─── Fleet Chat Messages (Device-to-Device & Global) ──────────────────────────

#[derive(Debug, Serialize, Deserialize)]
pub struct ChatMessageRecord {
    pub id: i64,
    pub chat_id: String,
    pub sender_id: String,
    pub sender_name: String,
    pub recipient_id: Option<String>,
    pub content: String,
    pub message_type: String,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct SendChatMessagePayload {
    pub chat_id: Option<String>,
    pub sender_id: Option<String>,
    pub sender_name: Option<String>,
    pub recipient_id: Option<String>,
    pub content: String,
    pub message_type: Option<String>,
}

pub async fn list_chat_messages(
    State(state): State<SharedState>,
    Query(params): Query<HashMap<String, String>>,
) -> Json<Vec<ChatMessageRecord>> {
    let chat_id = params.get("chat_id").cloned().unwrap_or_else(|| "global".into());
    let limit: i64 = params.get("limit").and_then(|v| v.parse().ok()).unwrap_or(50);

    let conn = state.db.lock().await;
    let mut stmt = conn
        .prepare(
            "SELECT id, chat_id, sender_id, sender_name, recipient_id, content, message_type, created_at 
             FROM fleet_chat_messages 
             WHERE chat_id = ?1 
             ORDER BY id DESC LIMIT ?2",
        )
        .unwrap();

    let rows = stmt
        .query_map(rusqlite::params![chat_id, limit], |row| {
            Ok(ChatMessageRecord {
                id: row.get(0)?,
                chat_id: row.get(1)?,
                sender_id: row.get(2)?,
                sender_name: row.get(3)?,
                recipient_id: row.get(4)?,
                content: row.get(5)?,
                message_type: row.get(6)?,
                created_at: row.get(7)?,
            })
        })
        .unwrap();

    let mut list = Vec::new();
    for r in rows.flatten() {
        list.push(r);
    }
    list.reverse();
    Json(list)
}

pub async fn send_chat_message(
    State(state): State<SharedState>,
    Json(payload): Json<SendChatMessagePayload>,
) -> impl IntoResponse {
    let chat_id = payload.chat_id.unwrap_or_else(|| "global".into());
    let sender_id = payload.sender_id.unwrap_or_else(|| "operator".into());
    let sender_name = payload.sender_name.unwrap_or_else(|| "Faizal (Operator)".into());
    let msg_type = payload.message_type.unwrap_or_else(|| "text".into());

    let conn = state.db.lock().await;
    let res = conn.execute(
        "INSERT INTO fleet_chat_messages (chat_id, sender_id, sender_name, recipient_id, content, message_type)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![chat_id, sender_id, sender_name, payload.recipient_id, payload.content, msg_type],
    );
    let msg_id = conn.last_insert_rowid();
    drop(conn);

    if res.is_ok() {
        // Broadcast over WebSocket mesh to all active fleet nodes
        let frame = serde_json::json!({
            "frame_id": 10,
            "node_id": "hub",
            "timestamp": SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64,
            "msg": {
                "type": "fleet_chat_message",
                "payload": {
                    "id": msg_id,
                    "chat_id": chat_id,
                    "sender_id": sender_id,
                    "sender_name": sender_name,
                    "recipient_id": payload.recipient_id,
                    "content": payload.content,
                    "message_type": msg_type
                }
            }
        });
        let frame_str = frame.to_string();
        let sessions = state.fleet.sessions.read().await;
        for session in sessions.values() {
            let _ = session.ws_tx.send(frame_str.clone()).await;
        }

        (StatusCode::CREATED, Json(serde_json::json!({ "success": true, "id": msg_id }))).into_response()
    } else {
        (StatusCode::INTERNAL_SERVER_ERROR, "Failed to persist chat message").into_response()
    }
}

// ─── Fleet AI Conversations (Persistent Sessions) ─────────────────────────────

#[derive(Debug, Serialize, Deserialize)]
pub struct AiConversationRecord {
    pub id: String,
    pub title: String,
    pub target_node_id: String,
    pub model: String,
    pub system_prompt: Option<String>,
    pub temperature: f64,
    pub created_at: String,
    pub updated_at: String,
    pub message_count: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateAiConversationPayload {
    pub title: Option<String>,
    pub target_node_id: String,
    pub model: String,
    pub system_prompt: Option<String>,
    pub temperature: Option<f64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AiMessageRecord {
    pub id: i64,
    pub conversation_id: String,
    pub role: String,
    pub content: String,
    pub node_id: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct SendAiMessagePayload {
    pub content: String,
    pub model: Option<String>,
    pub system_prompt: Option<String>,
    pub temperature: Option<f32>,
}

pub async fn list_ai_conversations(
    State(state): State<SharedState>,
) -> Json<Vec<AiConversationRecord>> {
    let conn = state.db.lock().await;
    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.title, c.target_node_id, c.model, c.system_prompt, c.temperature, c.created_at, c.updated_at,
                    (SELECT COUNT(*) FROM fleet_ai_messages m WHERE m.conversation_id = c.id) as msg_count
             FROM fleet_ai_conversations c 
             ORDER BY c.updated_at DESC",
        )
        .unwrap();

    let rows = stmt
        .query_map([], |row| {
            Ok(AiConversationRecord {
                id: row.get(0)?,
                title: row.get(1)?,
                target_node_id: row.get(2)?,
                model: row.get(3)?,
                system_prompt: row.get(4)?,
                temperature: row.get(5)?,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
                message_count: row.get(8)?,
            })
        })
        .unwrap();

    let mut list = Vec::new();
    for r in rows.flatten() {
        list.push(r);
    }
    Json(list)
}

pub async fn create_ai_conversation(
    State(state): State<SharedState>,
    Json(payload): Json<CreateAiConversationPayload>,
) -> impl IntoResponse {
    let id = uuid::Uuid::new_v4().to_string();
    let title = payload.title.unwrap_or_else(|| "New Conversation".into());
    let temp = payload.temperature.unwrap_or(0.7);

    let conn = state.db.lock().await;
    let res = conn.execute(
        "INSERT INTO fleet_ai_conversations (id, title, target_node_id, model, system_prompt, temperature)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![id, title, payload.target_node_id, payload.model, payload.system_prompt, temp],
    );

    if res.is_ok() {
        (
            StatusCode::CREATED,
            Json(serde_json::json!({
                "id": id,
                "title": title,
                "target_node_id": payload.target_node_id,
                "model": payload.model
            })),
        )
            .into_response()
    } else {
        (StatusCode::INTERNAL_SERVER_ERROR, "Failed to create conversation").into_response()
    }
}

pub async fn get_ai_conversation_messages(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Json<Vec<AiMessageRecord>> {
    let conn = state.db.lock().await;
    let mut stmt = conn
        .prepare(
            "SELECT id, conversation_id, role, content, node_id, created_at 
             FROM fleet_ai_messages 
             WHERE conversation_id = ?1 
             ORDER BY id ASC",
        )
        .unwrap();

    let rows = stmt
        .query_map(rusqlite::params![id], |row| {
            Ok(AiMessageRecord {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                role: row.get(2)?,
                content: row.get(3)?,
                node_id: row.get(4)?,
                created_at: row.get(5)?,
            })
        })
        .unwrap();

    let mut list = Vec::new();
    for r in rows.flatten() {
        list.push(r);
    }
    Json(list)
}

pub async fn send_ai_conversation_message(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(payload): Json<SendAiMessagePayload>,
) -> Response {
    let conn = state.db.lock().await;
    let conv_info: Option<(String, String, Option<String>, f64)> = conn
        .query_row(
            "SELECT target_node_id, model, system_prompt, temperature FROM fleet_ai_conversations WHERE id = ?1",
            rusqlite::params![id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .ok();

    if conv_info.is_none() {
        return (StatusCode::NOT_FOUND, "Conversation not found").into_response();
    }
    let (target_node_id, default_model, default_system, default_temp) = conv_info.unwrap();

    // 1. Insert user message into SQLite
    let _ = conn.execute(
        "INSERT INTO fleet_ai_messages (conversation_id, role, content, node_id) VALUES (?1, 'user', ?2, ?3)",
        rusqlite::params![id, payload.content, target_node_id],
    );
    let _ = conn.execute(
        "UPDATE fleet_ai_conversations SET updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
        rusqlite::params![id],
    );
    drop(conn);

    let model = payload.model.unwrap_or(default_model);
    let sys_prompt = payload.system_prompt.or(default_system);
    let temp = payload.temperature.unwrap_or(default_temp as f32);

    let sessions = state.fleet.sessions.read().await;
    let session = match sessions.get(&target_node_id) {
        Some(s) => s,
        None => return (StatusCode::NOT_FOUND, "Target compute node is offline").into_response(),
    };

    let request_id = uuid::Uuid::new_v4().to_string();
    let (tx, mut rx) = mpsc::channel::<String>(100);

    {
        let mut streams = session.active_ai_streams.write().await;
        streams.insert(request_id.clone(), tx);
    }

    let frame = serde_json::json!({
        "frame_id": 3,
        "node_id": "hub",
        "timestamp": SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64,
        "msg": {
            "type": "ai_prompt",
            "payload": {
                "request_id": request_id,
                "model": model,
                "prompt": payload.content,
                "system_prompt": sys_prompt,
                "temperature": temp,
            }
        }
    });

    if session.ws_tx.send(frame.to_string()).await.is_err() {
        return (StatusCode::BAD_GATEWAY, "Failed to send prompt to target node").into_response();
    }

    // Spawn stream collector that accumulates tokens and writes assistant response to SQLite
    let db = state.db.clone();
    let conv_id = id.clone();
    let node_id_for_db = target_node_id.clone();
    let (sse_tx, sse_rx) = mpsc::channel::<String>(100);

    tokio::spawn(async move {
        let mut full_response = String::new();
        while let Some(chunk) = rx.recv().await {
            full_response.push_str(&chunk);
            let _ = sse_tx.send(chunk).await;
        }

        // When stream terminates, persist accumulated assistant response
        if !full_response.is_empty() {
            let conn = db.lock().await;
            let _ = conn.execute(
                "INSERT INTO fleet_ai_messages (conversation_id, role, content, node_id) VALUES (?1, 'assistant', ?2, ?3)",
                rusqlite::params![conv_id, full_response, node_id_for_db],
            );
            let _ = conn.execute(
                "UPDATE fleet_ai_conversations SET updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
                rusqlite::params![conv_id],
            );
        }
    });

    let stream = tokio_stream::wrappers::ReceiverStream::new(sse_rx)
        .map(|chunk| Ok::<_, Infallible>(Event::default().data(chunk)));

    Sse::new(stream).keep_alive(KeepAlive::default()).into_response()
}

pub async fn delete_ai_conversation(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let conn = state.db.lock().await;
    let _ = conn.execute("DELETE FROM fleet_ai_messages WHERE conversation_id = ?1", rusqlite::params![id]);
    let res = conn.execute("DELETE FROM fleet_ai_conversations WHERE id = ?1", rusqlite::params![id]);

    if res.is_ok() {
        (StatusCode::OK, Json(serde_json::json!({ "success": true }))).into_response()
    } else {
        (StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete conversation").into_response()
    }
}

// ─── Public 1-Command Installers ─────────────────────────────────────────────

pub async fn serve_install_sh() -> impl IntoResponse {
    let script = r#"#!/usr/bin/env bash
# Nexus Fleet Agent — Universal Zero-Token 1-Command Installer (Linux & macOS)
set -euo pipefail

HUB_URL="${NEXUS_HUB:-https://faizal.uk}"
OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"

case "$ARCH" in
  x86_64) ARCH_TAG="amd64" ;;
  aarch64|arm64) ARCH_TAG="arm64" ;;
  *) echo "Unsupported architecture: $ARCH"; exit 1 ;;
esac

BIN_URL="$HUB_URL/releases/nexus-agent-${OS}-${ARCH_TAG}?v=$(date +%s)"
echo "=== Installing Nexus Fleet Agent ($OS-$ARCH_TAG) ==="
echo "Downloading binary from $BIN_URL..."

if [ "$(id -u)" -eq 0 ]; then
  # 1. Ensure Docker & Nginx are installed on blank Linux VMs
  if ! command -v docker >/dev/null 2>&1 && [ "$OS" = "linux" ]; then
    echo "Installing Docker Engine for Storefront containers..."
    curl -fsSL https://get.docker.com | sh || true
    systemctl enable --now docker 2>/dev/null || true
  fi
  if ! command -v nginx >/dev/null 2>&1 && [ "$OS" = "linux" ] && command -v apt-get >/dev/null 2>&1; then
    echo "Installing Nginx reverse proxy..."
    apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq nginx curl >/dev/null || true
    systemctl enable --now nginx 2>/dev/null || true
  fi

  # 2. Configure single-port :80 Nginx reverse proxy if not already configured
  if command -v nginx >/dev/null 2>&1 && [ ! -f /etc/nginx/sites-available/faizal.uk ]; then
    mkdir -p /etc/nginx/conf.d /etc/nginx/sites-available /etc/nginx/sites-enabled
    touch /etc/nginx/conf.d/nexus-peers.inc
    cat << 'NGX' > /etc/nginx/sites-available/faizal.uk
server {
    listen 80 default_server;
    listen [::]:80 default_server;
    server_name _;
    location /api/mesh/ws {
        proxy_pass http://127.0.0.1:3002;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        proxy_set_header Host $host;
        proxy_read_timeout 3600s;
    }
    location / {
        proxy_pass http://127.0.0.1:3002;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    }
}
NGX
    ln -sf /etc/nginx/sites-available/faizal.uk /etc/nginx/sites-enabled/faizal.uk
    rm -f /etc/nginx/sites-enabled/default
    nginx -t && systemctl reload nginx 2>/dev/null || true
  fi

  # 3. Ensure cloudflared is installed & optionally join HA tunnel
  if ! command -v cloudflared >/dev/null 2>&1 && [ "$OS" = "linux" ]; then
    echo "Installing cloudflared ($ARCH_TAG)..."
    curl -fsSL "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-${ARCH_TAG}" -o /usr/local/bin/cloudflared && chmod +x /usr/local/bin/cloudflared || true
  fi
  if [ -n "${CF_TUNNEL_TOKEN:-}" ] && command -v docker >/dev/null 2>&1; then
    docker rm -f cloudflared 2>/dev/null || true
    docker run -d --name cloudflared --restart unless-stopped --network host cloudflare/cloudflared:latest tunnel --no-autoupdate run --token "$CF_TUNNEL_TOKEN" || true
  fi

  # 3b. Automatically install & join Tailscale mesh if TAILSCALE_AUTHKEY is provided
  if [ -n "${TAILSCALE_AUTHKEY:-}" ]; then
    if ! command -v tailscale >/dev/null 2>&1; then
      echo "Installing Tailscale..."
      curl -fsSL https://tailscale.com/install.sh | sh || true
    fi
    if command -v systemctl >/dev/null 2>&1; then
      systemctl enable --now tailscaled 2>/dev/null || true
    fi
    if command -v tailscale >/dev/null 2>&1; then
      TS_ARGS="--authkey=${TAILSCALE_AUTHKEY} --hostname=$(hostname) --accept-dns=true --accept-routes=true"
      if [ -n "${TAILSCALE_TAGS:-}" ]; then
        TS_ARGS="$TS_ARGS --advertise-tags=${TAILSCALE_TAGS}"
      fi
      tailscale up $TS_ARGS || true
    fi
  fi

  # 4. Seed .env for Core Hub container if BOOTSTRAP_HUB_URL / JWT_SECRET provided
  STACK_DIR="/home/ubuntu/stack/apps/personal-site"
  mkdir -p "$STACK_DIR/backend" "$STACK_DIR/public"
  if [ ! -f "$STACK_DIR/.env" ]; then
    cat << ENVF > "$STACK_DIR/.env"
NODE_NAME=$(hostname)
NODE_ROLE=peer
NODE_TIER=cloud
PORT=3002
ADMIN_PIN=${ADMIN_PIN:-2004}
JWT_SECRET=${JWT_SECRET:-}
BOOTSTRAP_HUB_URL=${BOOTSTRAP_HUB_URL:-$HUB_URL}
ENVF
  fi

  # 5. Install Nexus Fleet Agent + CLI
  INSTALL_DIR="/usr/local/bin"
  mkdir -p "$INSTALL_DIR"
  curl -fsSL "$BIN_URL" -o "$INSTALL_DIR/nexus-agent"
  chmod +x "$INSTALL_DIR/nexus-agent"
  ln -sf "$INSTALL_DIR/nexus-agent" "$INSTALL_DIR/nexus"
  ln -sf "$INSTALL_DIR/nexus-agent" "$INSTALL_DIR/nx"
  "$INSTALL_DIR/nexus" service install || "$INSTALL_DIR/nexus" run || true
  echo "Nexus Agent (+ Docker + Nginx + cloudflared) installed and running!"
else
  INSTALL_DIR="$HOME/.local/bin"
  mkdir -p "$INSTALL_DIR"
  curl -fsSL "$BIN_URL" -o "$INSTALL_DIR/nexus-agent"
  chmod +x "$INSTALL_DIR/nexus-agent"
  ln -sf "$INSTALL_DIR/nexus-agent" "$INSTALL_DIR/nexus"
  ln -sf "$INSTALL_DIR/nexus-agent" "$INSTALL_DIR/nx"
  
  # Ensure ~/.local/bin is in PATH for future shells
  for rc in "$HOME/.bashrc" "$HOME/.zshrc" "$HOME/.profile"; do
    if [ -f "$rc" ] && ! grep -q "\.local/bin" "$rc"; then
      echo 'export PATH="$HOME/.local/bin:$PATH"' >> "$rc"
    fi
  done
  export PATH="$INSTALL_DIR:$PATH"

  # On Linux, ensure linger is enabled so user service runs headlessly even after logout
  if [ "$OS" = "linux" ]; then
    loginctl enable-linger "$USER" 2>/dev/null || true
  fi
  
  # Install service or fall back to detached daemon
  "$INSTALL_DIR/nexus" service install --user || "$INSTALL_DIR/nexus" run || true
  echo "Nexus Agent successfully installed and running in User Mode for $USER!"
  echo "Tip: Run 'nexus elevate' or 'sudo nexus service install' anytime to upgrade to a system service."
fi

echo "Telemetry is actively streaming to $HUB_URL."
echo "You can now run 'nexus' or 'nx' directly in your terminal:"
echo "  nexus run       - Start background telemetry daemon (if stopped)"
echo "  nexus status    - View live node health and telemetry"
echo "  nexus cluster   - Inspect 3-VM cluster (my-mac, cos, pro)"
echo "  nexus services  - View running containers, web engines, and games"
echo "  nexus chat      - Start interactive AI chat & slash console"
echo "Your node will automatically appear on https://faizal.uk/admin.html immediately."
"#;

    (
        [("content-type", "application/x-sh")],
        script,
    )
}

pub async fn serve_install_ps1() -> impl IntoResponse {
    let script = r#"# Nexus Fleet Agent - Universal Zero-Token 1-Command Installer (Windows)
$ErrorActionPreference = "Stop"

$HubUrl = if ($env:NEXUS_HUB) { $env:NEXUS_HUB } else { "https://faizal.uk" }
$IsAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)

if ($IsAdmin) {
    $TargetDir = "$env:ProgramFiles\NexusAgent"
    Write-Host "=== Installing Nexus Fleet Agent (System Administrator Mode) ===" -ForegroundColor Cyan
} else {
    $TargetDir = "$env:LOCALAPPDATA\Programs\NexusAgent"
    Write-Host "=== Installing Nexus Fleet Agent (User Mode) ===" -ForegroundColor Yellow
    Write-Host "Note: Installing without admin privileges. Run 'nexus elevate' anytime to upgrade." -ForegroundColor Gray
}

New-Item -ItemType Directory -Force -Path $TargetDir | Out-Null

$CacheBuster = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
$BinUrl = "$HubUrl/releases/nexus-agent-windows-amd64.exe?v=$CacheBuster"
$DestExe = "$TargetDir\nexus-agent.exe"
$NexusAlias = "$TargetDir\nexus.exe"
$NxAlias = "$TargetDir\nx.exe"

Write-Host "Downloading Nexus Agent from $BinUrl..." -ForegroundColor Gray
Stop-Process -Name "nexus-agent" -Force -ErrorAction SilentlyContinue
Stop-Process -Name "nexus" -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 250

if (Get-Command curl.exe -ErrorAction SilentlyContinue) {
    curl.exe -fsSL "$BinUrl" -o "$DestExe"
} else {
    Invoke-WebRequest -Uri $BinUrl -OutFile $DestExe -UseBasicParsing
}

# Unblock downloaded binary from Windows Mark-of-the-Web / Application Control
Unblock-File -Path $DestExe -ErrorAction SilentlyContinue
if (Test-Path "$DestExe:Zone.Identifier") {
    Remove-Item "$DestExe:Zone.Identifier" -ErrorAction SilentlyContinue
}

if (-not (Test-Path $DestExe) -or (Get-Item $DestExe).Length -lt 100000) {
    Write-Error "Downloaded binary appears invalid or incomplete."
    exit 1
}

# Create ergonomic 'nexus.exe' and 'nx.exe' shims/copies
Copy-Item -Path $DestExe -Destination $NexusAlias -Force -ErrorAction SilentlyContinue
Copy-Item -Path $DestExe -Destination $NxAlias -Force -ErrorAction SilentlyContinue
Unblock-File -Path $NexusAlias -ErrorAction SilentlyContinue
Unblock-File -Path $NxAlias -ErrorAction SilentlyContinue

Write-Host "Configuring system PATH environment variable..." -ForegroundColor Gray
if ($IsAdmin) {
    try {
        $MachinePath = [Environment]::GetEnvironmentVariable("Path", [System.EnvironmentVariableTarget]::Machine)
        if ($MachinePath -notlike "*$TargetDir*") {
            [Environment]::SetEnvironmentVariable("Path", "$MachinePath;$TargetDir", [System.EnvironmentVariableTarget]::Machine)
        }
    } catch {}
}

try {
    $UserPath = [Environment]::GetEnvironmentVariable("Path", [System.EnvironmentVariableTarget]::User)
    if ($UserPath -notlike "*$TargetDir*") {
        [Environment]::SetEnvironmentVariable("Path", "$UserPath;$TargetDir", [System.EnvironmentVariableTarget]::User)
    }
} catch {}

if ($env:Path -notlike "*$TargetDir*") {
    $env:Path = "$env:Path;$TargetDir"
}

Write-Host "Registering Nexus background service and startup daemon..." -ForegroundColor Gray
try { cmd /c 'schtasks /delete /tn "NexusAgent" /f >nul 2>&1' } catch {}
if ($IsAdmin) {
    & $DestExe service install
} else {
    # Non-admin startup registry registration
    try {
        Set-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "NexusAgent" -Value "`"$NexusAlias`" run --silent" -Force
    } catch {}
    # Launch hidden background worker immediately so telemetry is active
    Start-Process "$NexusAlias" -ArgumentList "run" -WindowStyle Hidden
}

Write-Host "Nexus Agent successfully installed and running!" -ForegroundColor Green
Write-Host "Telemetry is streaming to $HubUrl." -ForegroundColor Green
Write-Host "You can now run 'nexus' or 'nx' directly in any terminal (CMD / PowerShell):" -ForegroundColor Cyan
Write-Host "  nexus run       - Start background telemetry daemon (if stopped)" -ForegroundColor White
Write-Host "  nexus status    - View live system health and telemetry" -ForegroundColor White
Write-Host "  nexus cluster   - Inspect the 3-VM cluster (my-mac, cos, pro)" -ForegroundColor White
Write-Host "  nexus services  - View running containers, web engines, and games" -ForegroundColor White
Write-Host "  nexus chat      - Interactive local AI session" -ForegroundColor White
if (-not $IsAdmin) {
    Write-Host "  nexus elevate   - Upgrade to Administrator System Service at any time" -ForegroundColor Yellow
}
Write-Host "Your PC will appear on your Personal Site Admin Panel (https://faizal.uk/admin.html) immediately." -ForegroundColor Cyan
"#;

    (
        [("content-type", "text/plain; charset=utf-8")],
        script,
    )
}

#[derive(Deserialize)]
pub struct CrashQuery {
    pub node_id: Option<String>,
    pub limit: Option<usize>,
}

pub async fn get_mesh_crashes(
    State(state): State<SharedState>,
    Query(query): Query<CrashQuery>,
) -> Json<serde_json::Value> {
    let limit = query.limit.unwrap_or(50).min(200) as i64;
    let conn = state.db.lock().await;

    let mut crashes = Vec::new();
    if let Some(ref nid) = query.node_id {
        if let Ok(mut stmt) = conn.prepare(
            "SELECT crash_id, node_id, hostname, agent_version, os, arch, component, kind, message, location, backtrace, recovered, restart_attempt, occurred_at, received_at FROM fleet_crash_reports WHERE node_id = ?1 ORDER BY id DESC LIMIT ?2",
        ) {
            if let Ok(rows) = stmt.query_map(rusqlite::params![nid, limit], map_crash_row) {
                for r in rows.flatten() {
                    crashes.push(r);
                }
            }
        }
    } else if let Ok(mut stmt) = conn.prepare(
        "SELECT crash_id, node_id, hostname, agent_version, os, arch, component, kind, message, location, backtrace, recovered, restart_attempt, occurred_at, received_at FROM fleet_crash_reports ORDER BY id DESC LIMIT ?1",
    ) {
        if let Ok(rows) = stmt.query_map(rusqlite::params![limit], map_crash_row) {
            for r in rows.flatten() {
                crashes.push(r);
            }
        }
    }

    let total = crashes.len();
    Json(serde_json::json!({
        "crashes": crashes,
        "total": total
    }))
}

// ─── Doomsday Mesh Mail Relay Selection & Drain Engine ────────────────────────

#[derive(Serialize)]
pub struct CandidateNodeScore {
    pub node_id: String,
    pub hostname: String,
    pub score: f32,
    pub connection_score: f32,
    pub fitness_score: f32,
    pub history_score: f32,
    pub last_seen_secs: u64,
    pub carrier_tier: String,
    pub egress_ready: bool,
    pub is_preferred: bool,
}

pub async fn compute_candidate_relay_scores(state: &SharedState) -> Vec<CandidateNodeScore> {
    let sessions = state.fleet.sessions.read().await;
    let mut scores = Vec::new();

    for (node_id, session) in sessions.iter() {
        let has_capability = session.features.get("mail_relay").copied().unwrap_or(false)
            || session.features.get("local_agent").copied().unwrap_or(false)
            || !session.hostname.is_empty();

        if !has_capability {
            continue;
        }

        let elapsed = session.last_seen.elapsed().as_secs();
        if elapsed > 45 {
            continue;
        }

        // 1. Connection freshness (30%)
        let s_conn = ((45.0 - elapsed as f32) / 45.0 * 100.0).clamp(0.0, 100.0);

        // 2. Hardware fitness (25%)
        let s_fit = if let Some(ref tel) = session.latest_telemetry {
            let cpu = tel.get("cpu").and_then(|c| c.get("usage_pct")).and_then(|v| v.as_f64()).unwrap_or(15.0) as f32;
            let mem = tel.get("memory");
            let free_pct = if let Some(m) = mem {
                let total = m.get("total_mb").and_then(|v| v.as_f64()).unwrap_or(8000.0) as f32;
                let used = m.get("used_mb").and_then(|v| v.as_f64()).unwrap_or(4000.0) as f32;
                if total > 0.0 { ((total - used) / total * 100.0).clamp(0.0, 100.0) } else { 50.0 }
            } else {
                50.0
            };
            (100.0 - cpu).clamp(0.0, 100.0) * 0.5 + free_pct * 0.5
        } else {
            75.0
        };

        // 3. Historical delivery track record from SQLite (25%)
        let s_hist = crate::db::get_node_relay_success_rate(&state.db, node_id).await;

        // 4. Carrier Tier Bonus: Residential Workstation (+20) vs Cloud Standby VM (+10)
        let is_residential = session.os.eq_ignore_ascii_case("windows")
            || session.os.eq_ignore_ascii_case("macos")
            || session.hostname.to_lowercase().contains("potato")
            || session.node_id.to_lowercase().contains("potato");

        let tier_bonus: f32 = if is_residential { 20.0 } else { 10.0 };

        let carrier_tier = if is_residential {
            "Residential Primary Carrier".to_string()
        } else {
            "Cloud Standby Relay".to_string()
        };

        let egress_ready = session.latest_telemetry
            .as_ref()
            .and_then(|t| t.get("egress_ready"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true);

        let total_score = (0.30 * s_conn + 0.25 * s_fit + 0.25 * s_hist + tier_bonus).clamp(0.0, 100.0);

        scores.push(CandidateNodeScore {
            node_id: node_id.clone(),
            hostname: session.hostname.clone(),
            score: (total_score * 10.0).round() / 10.0,
            connection_score: (s_conn * 10.0).round() / 10.0,
            fitness_score: (s_fit * 10.0).round() / 10.0,
            history_score: (s_hist * 10.0).round() / 10.0,
            last_seen_secs: elapsed,
            carrier_tier,
            egress_ready,
            is_preferred: false, // Marked after sorting
        });
    }

    scores.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    if let Some(first) = scores.first_mut() {
        first.is_preferred = true;
    }
    scores
}

pub fn start_spool_retry_worker(state: SharedState) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(45));
        loop {
            interval.tick().await;
            let dispatched = drain_spool_to_best_node(&state).await;
            if dispatched > 0 {
                info!("Scheduled Spool Worker: Successfully drained {} pending message(s) to mesh", dispatched);
            }
        }
    });
}

pub async fn drain_spool_to_best_node(state: &SharedState) -> usize {
    let pending_items = match crate::db::get_pending_spool(&state.db, 10).await {
        Ok(items) => items,
        Err(_) => return 0,
    };

    if pending_items.is_empty() {
        return 0;
    }

    let candidates = compute_candidate_relay_scores(state).await;
    let best = match candidates.first() {
        Some(b) => b,
        None => {
            warn!("Mail Spool Drain: No online node eligible for relaying. Messages stay buffered.");
            return 0;
        }
    };

    let sessions = state.fleet.sessions.read().await;
    let tx = match sessions.get(&best.node_id) {
        Some(s) => s.ws_tx.clone(),
        None => return 0,
    };
    drop(sessions);

    info!(
        "Mail Spool Drain: Selected optimal node '{}' ({}) with Relay Affinity Score {:.1} for {} message(s)",
        best.node_id, best.hostname, best.score, pending_items.len()
    );

    let mut dispatched = 0;
    for item in pending_items {
        let frame = serde_json::json!({
            "frame_id": 0,
            "node_id": "hub",
            "timestamp": SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64,
            "msg": {
                "type": "mail_dispatch_task",
                "payload": {
                    "task_id": item.id,
                    "recipient": item.recipient,
                    "subject": item.subject,
                    "html_body": item.html_body,
                    "text_body": item.text_body
                }
            }
        });

        if tx.send(frame.to_string()).await.is_ok() {
            let _ = crate::db::mark_mail_spool_relaying(&state.db, &item.id, &best.node_id).await;
            dispatched += 1;
        }
    }

    dispatched
}

pub async fn get_mail_relay_status(State(state): State<SharedState>) -> Response {
    let (pending, sent, failed) = match crate::db::get_spool_stats(&state.db).await {
        Ok(stats) => stats,
        Err(e) => {
            error!("Failed to read mail relay spool status: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "success": false,
                    "error": "Mail relay status is temporarily unavailable"
                })),
            )
                .into_response();
        }
    };
    let candidates = compute_candidate_relay_scores(&state).await;

    let encrypted_resend_configured = crate::db::get_setting(&state.db, "resend_api_key_encrypted")
        .await
        .filter(|key| !key.trim().is_empty())
        .is_some();
    let env_resend_configured = !state.config.resend_api_key.trim().is_empty();
    let legacy_resend_configured = crate::db::get_setting(&state.db, "resend_api_key")
        .await
        .filter(|key| !key.trim().is_empty())
        .is_some();
    let (resend_configured, resend_details) = if encrypted_resend_configured {
        (true, "configured (encrypted admin override)")
    } else if env_resend_configured {
        (true, "configured (environment)")
    } else if legacy_resend_configured {
        (true, "configured (legacy database setting)")
    } else {
        (false, "not configured")
    };

    let smtp_host = &state.config.smtp_host;
    let smtp_user = &state.config.smtp_user;

    let last_spool_error = {
        let conn = state.db.lock().await;
        conn.query_row(
            "SELECT last_error FROM mail_spool WHERE last_error IS NOT NULL ORDER BY created_at DESC LIMIT 1",
            [],
            |r| r.get::<_, Option<String>>(0),
        ).ok().flatten()
    };

    Json(serde_json::json!({
        "success": true,
        "cloud_tier": {
            "resend": {
                "status": if resend_configured { "active_primary" } else { "unconfigured" },
                "configured": resend_configured,
                "details": resend_details,
                "protocol": "HTTPS REST (Port 443)"
            },
            "stalwart": {
                "status": "standby_failover",
                "host": smtp_host,
                "user": smtp_user,
                "protocol": "STARTTLS / JMAP"
            }
        },
        "mail_gateway": {
            "address": "127.0.0.1:2525",
            "status": "active_listening",
            "stalwart_integration": "active_tier2_fallback"
        },
        "spool_queue": {
            "pending": pending,
            "sent": sent,
            "failed": failed,
            "last_error": last_spool_error
        },
        "mesh_nodes": candidates,
        "optimal_node": candidates.first().map(|c| c.node_id.clone())
    }))
    .into_response()
}

pub async fn trigger_mail_spool_drain(State(state): State<SharedState>) -> Json<serde_json::Value> {
    let count = drain_spool_to_best_node(&state).await;
    Json(serde_json::json!({
        "success": true,
        "dispatched_count": count
    }))
}

fn map_crash_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<serde_json::Value> {
    Ok(serde_json::json!({
        "crash_id": row.get::<_, String>(0)?,
        "node_id": row.get::<_, String>(1)?,
        "hostname": row.get::<_, Option<String>>(2)?,
        "agent_version": row.get::<_, Option<String>>(3)?,
        "os": row.get::<_, Option<String>>(4)?,
        "arch": row.get::<_, Option<String>>(5)?,
        "component": row.get::<_, Option<String>>(6)?,
        "kind": row.get::<_, Option<String>>(7)?,
        "message": row.get::<_, String>(8)?,
        "location": row.get::<_, Option<String>>(9)?,
        "backtrace": row.get::<_, Option<String>>(10)?,
        "recovered": row.get::<_, i64>(11)? != 0,
        "restart_attempt": row.get::<_, i64>(12)?,
        "occurred_at": row.get::<_, String>(13)?,
        "received_at": row.get::<_, Option<String>>(14)?,
    }))
}

pub async fn download_snapshot(
    Path(db_name): Path<String>,
) -> Result<Response, StatusCode> {
    let sanitized = db_name.trim();
    let file_path = match sanitized {
        "messages.db" => {
            if std::path::Path::new("/app/messages.db").exists() {
                "/app/messages.db"
            } else {
                "/home/ubuntu/stack/apps/personal-site/backend/messages.db"
            }
        }
        "MacOS.db" => {
            if std::path::Path::new("/home/ubuntu/MacOS-Production/database/MacOS.db").exists() {
                "/home/ubuntu/MacOS-Production/database/MacOS.db"
            } else {
                "/app/database/MacOS.db"
            }
        }
        _ => return Err(StatusCode::NOT_FOUND),
    };

    let bytes = tokio::fs::read(file_path).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok((
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "application/octet-stream")],
        bytes,
    ).into_response())
}

/// Purge synthetic `hammer-%` nodes and `hammer_%@invalid.local` test users created by load tests.
pub async fn purge_dummy_fleet_data(State(state): State<SharedState>) -> impl IntoResponse {
    {
        let mut known = state.fleet.known_nodes.write().await;
        known.retain(|k, _| !k.starts_with("hammer-"));
    }
    let conn = state.db.lock().await;
    let deleted_nodes = conn
        .execute("DELETE FROM fleet_nodes_history WHERE node_id LIKE 'hammer-%'", [])
        .unwrap_or(0);
    let deleted_users = conn
        .execute("DELETE FROM users WHERE email LIKE 'hammer_%@invalid.local'", [])
        .unwrap_or(0);
    Json(serde_json::json!({
        "success": true,
        "deleted_nodes": deleted_nodes,
        "deleted_users": deleted_users
    }))
}

#[derive(Deserialize)]
pub struct ProvisionNodePayload {
    pub host: String,
    #[serde(default = "default_ssh_port")]
    pub port: u16,
    #[serde(default = "default_ssh_user")]
    pub user: String,
    pub ssh_key: Option<String>,
    pub password: Option<String>,
    pub cf_tunnel_token: Option<String>,
    #[serde(default = "default_true")]
    pub deploy_core: bool,
}

fn default_ssh_port() -> u16 {
    22
}
fn default_ssh_user() -> String {
    "ubuntu".into()
}
fn default_true() -> bool {
    true
}

/// 1-Click Bare-Metal VM Provisioner: connects via ephemeral SSH credentials (never persisted),
/// runs /install.sh (Docker + Nginx + cloudflared + nexus-agent), and optionally pulls & starts core-hub.
pub async fn provision_bare_metal_node(
    State(state): State<SharedState>,
    Json(payload): Json<ProvisionNodePayload>,
) -> impl IntoResponse {
    let host = payload.host.trim().to_string();
    let user = payload.user.trim().to_string();
    if host.is_empty() || user.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": "host and user are required" })),
        )
            .into_response();
    }

    let jwt_hex = hex::encode(&state.jwt_secret);
    let admin_pin = state.config.admin_pin.clone();
    let cf_tok = payload.cf_tunnel_token.unwrap_or_default();
    let ts_authkey = std::env::var("TAILSCALE_AUTHKEY").unwrap_or_default();
    let ts_tags = std::env::var("TAILSCALE_TAGS").unwrap_or_default();
    let deploy_core = payload.deploy_core;
    let port_str = payload.port.to_string();
    let target = format!("{}@{}", user, host);

    let remote_cmd = format!(
        "curl -fsSL https://faizal.uk/install.sh | sudo CF_TUNNEL_TOKEN='{}' TAILSCALE_AUTHKEY='{}' TAILSCALE_TAGS='{}' JWT_SECRET='{}' ADMIN_PIN='{}' BOOTSTRAP_HUB_URL='https://faizal.uk' bash{}",
        cf_tok.replace('\'', ""),
        ts_authkey.replace('\'', ""),
        ts_tags.replace('\'', ""),
        jwt_hex,
        admin_pin.replace('\'', ""),
        if deploy_core {
            " && sudo docker pull ghcr.io/md-faizal/personal-site-rust:latest && (sudo docker rm -f personal-site-rust 2>/dev/null || true) && sudo docker run -d --name personal-site-rust --restart unless-stopped --network host --env-file /home/ubuntu/stack/apps/personal-site/.env -v /home/ubuntu/stack/apps/personal-site/backend:/app/backend -e DB_PATH=/app/backend/messages.db ghcr.io/md-faizal/personal-site-rust:latest"
        } else {
            ""
        }
    );

    let ssh_key = payload.ssh_key.clone();
    let password = payload.password.clone();

    let res = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let mut key_path: Option<std::path::PathBuf> = None;
        if let Some(ref k) = ssh_key {
            if !k.trim().is_empty() {
                let kp = std::env::temp_dir().join(format!("nexus_prov_{}", uuid::Uuid::new_v4().simple()));
                std::fs::write(&kp, format!("{}\n", k.trim())).map_err(|e| e.to_string())?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&kp, std::fs::Permissions::from_mode(0o600));
                }
                key_path = Some(kp);
            }
        }

        let output = if let Some(ref kp) = key_path {
            std::process::Command::new("ssh")
                .args([
                    "-o", "StrictHostKeyChecking=no",
                    "-o", "ConnectTimeout=15",
                    "-p", &port_str,
                    "-i", kp.to_str().unwrap_or(""),
                    &target,
                    &remote_cmd,
                ])
                .output()
        } else if let Some(ref pw) = password {
            std::process::Command::new("sshpass")
                .args([
                    "-p", pw,
                    "ssh",
                    "-o", "StrictHostKeyChecking=no",
                    "-o", "ConnectTimeout=15",
                    "-p", &port_str,
                    &target,
                    &remote_cmd,
                ])
                .output()
        } else {
            std::process::Command::new("ssh")
                .args([
                    "-o", "StrictHostKeyChecking=no",
                    "-o", "BatchMode=yes",
                    "-o", "ConnectTimeout=15",
                    "-p", &port_str,
                    &target,
                    &remote_cmd,
                ])
                .output()
        };

        if let Some(kp) = key_path {
            let _ = std::fs::remove_file(kp);
        }

        match output {
            Ok(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).to_string()),
            Ok(o) => Err(format!(
                "SSH exit {:?}: {}",
                o.status.code(),
                String::from_utf8_lossy(&o.stderr)
            )),
            Err(e) => Err(format!("Failed to launch ssh/sshpass: {}", e)),
        }
    })
    .await;

    match res {
        Ok(Ok(stdout)) => Json(serde_json::json!({
            "success": true,
            "message": format!("Node {} provisioned and joined Nexus Fleet!", host),
            "output": stdout
        }))
        .into_response(),
        Ok(Err(err)) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "success": false, "error": err })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "success": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}
