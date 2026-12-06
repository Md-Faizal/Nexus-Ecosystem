use crate::config::AgentConfig;
use crate::modules::{ai_bridge::AiBridge, chat_storage::ChatStorage, mdns_discovery::MdnsDiscoveryManager, quorum, store_runner, survivor, tailscale};
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, State,
    },
    http::{HeaderMap, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use nexus_protocol::QuorumVoteRequestPayload;
use serde::{Deserialize, Serialize};
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc, RwLock};
use tracing::{info, warn};

pub const DEFAULT_LAN_PORT: u16 = 7474;

#[derive(Clone, Serialize, Deserialize)]
pub struct LanChatEntry {
    pub id: u64,
    pub chat_id: String,
    pub sender_id: String,
    pub sender_name: String,
    pub content: String,
    pub created_at: String,
}

#[derive(Clone)]
pub struct LanPeerState {
    pub config: AgentConfig,
    pub mdns: Option<MdnsDiscoveryManager>,
    pub chat_log: Arc<RwLock<Vec<LanChatEntry>>>,
    pub chat_tx: broadcast::Sender<LanChatEntry>,
    pub msg_counter: Arc<std::sync::atomic::AtomicU64>,
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Fail-closed authentication for LAN/Tailscale peer endpoints.
/// Requires an explicit configured node token (`config.token`) or `NEXUS_LAN_SECRET`.
pub fn check_lan_auth(headers: &HeaderMap, config: &AgentConfig) -> bool {
    let expected = config
        .token
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::env::var("NEXUS_LAN_SECRET")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        });

    let Some(expected_tok) = expected else {
        // Fail-closed: never allow unauthenticated access when no secret is configured
        return false;
    };

    let supplied = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().strip_prefix("Bearer ").unwrap_or(s).trim())
        .or_else(|| headers.get("x-admin-pin").and_then(|v| v.to_str().ok()).map(|s| s.trim()))
        .or_else(|| headers.get("x-nexus-token").and_then(|v| v.to_str().ok()).map(|s| s.trim()));

    match supplied {
        Some(tok) if !tok.is_empty() => constant_time_eq(tok.as_bytes(), expected_tok.as_bytes()),
        _ => false,
    }
}

pub async fn start_lan_peer_server(
    config: AgentConfig,
    mdns: Option<MdnsDiscoveryManager>,
    port: u16,
) {
    let (chat_tx, _) = broadcast::channel(128);
    let state = Arc::new(LanPeerState {
        config,
        mdns,
        chat_log: Arc::new(RwLock::new(Vec::new())),
        chat_tx,
        msg_counter: Arc::new(std::sync::atomic::AtomicU64::new(1)),
    });

    let app = Router::new()
        .route("/lan/info", get(lan_info))
        .route("/health", get(lan_health))
        .route("/api/stats", get(lan_stats))
        .route("/api/fleet/nodes", get(lan_nodes))
        .route("/api/services", get(lan_services))
        .route("/api/fleet/chat/messages", get(lan_list_chat).post(lan_send_chat))
        .route("/api/fleet/ai/conversations", get(lan_list_ai_convs))
        .route("/lan/ai/stream", post(lan_ai_stream))
        .route("/api/fleet/nodes/:id/ai/stream", post(lan_ai_stream_node))
        .route("/lan/snapshot/:app_id/:db_name", get(lan_snapshot))
        .route("/api/snapshot/:app_id/:db_name", get(lan_snapshot))
        .route("/lan/quorum/vote", post(lan_quorum_vote))
        .route("/lan/ws", get(lan_ws))
        .route("/api/mesh/ws", get(lan_ws))
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    match tokio::net::TcpListener::bind(addr).await {
        Ok(listener) => {
            info!("🛰️ LAN Peer HTTP/WS Bridge listening on http://{}", addr);
            if let Err(e) = axum::serve(listener, app).await {
                warn!("LAN Peer server stopped: {}", e);
            }
        }
        Err(e) => {
            warn!("Could not bind LAN Peer port {}: {}", port, e);
        }
    }
}

async fn lan_health() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "healthy",
        "healthy": true,
        "service": "nexus-agent",
        "mode": "local_lan"
    }))
}

async fn lan_info(State(st): State<Arc<LanPeerState>>, headers: HeaderMap) -> Response {
    if !check_lan_auth(&headers, &st.config) {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "Unauthorized peer request" }))).into_response();
    }
    let ai = AiBridge::new(&st.config.ai_endpoint).check_models().await;
    let apps = store_runner::load_registry();
    let score = quorum::build_local_score_report(
        &st.config,
        10.0,
        8000,
        3000,
        false,
        survivor::SurvivorSupervisor::load_config().opt_in,
    );
    let ts_peers = tailscale::query_tailscale_status()
        .await
        .map(|s| s.peers)
        .unwrap_or_default();
    let mdns_peers = st.mdns.as_ref().map(|m| m.get_peers()).unwrap_or_default();

    Json(serde_json::json!({
        "node_id": st.config.node_id,
        "hostname": st.config.hostname,
        "os": st.config.os,
        "arch": st.config.arch,
        "fitness_pct": score.fitness_pct,
        "tier": score.tier,
        "models": ai.models,
        "installed_apps": apps.keys().cloned().collect::<Vec<_>>(),
        "tailscale_peers": ts_peers,
        "mdns_peers": mdns_peers,
    })).into_response()
}

async fn lan_stats(State(st): State<Arc<LanPeerState>>, headers: HeaderMap) -> Response {
    if !check_lan_auth(&headers, &st.config) {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "Unauthorized peer request" }))).into_response();
    }
    let mut sys = sysinfo::System::new_all();
    sys.refresh_all();
    let total_mem = sys.total_memory();
    let used_mem = sys.used_memory();
    let mem_pct = if total_mem > 0 {
        (used_mem as f64 / total_mem as f64 * 100.0) as u64
    } else {
        0
    };
    Json(serde_json::json!({
        "node": st.config.hostname,
        "role": "Nexus Mesh Peer",
        "ip": "127.0.0.1",
        "status": "online",
        "os": st.config.os,
        "uptime": sysinfo::System::uptime(),
        "cpu": { "loadPercent": sys.global_cpu_usage() as u64, "cores": sys.cpus().len() },
        "memory": { "usedPercent": mem_pct, "usedBytes": used_mem, "totalBytes": total_mem },
        "disk": { "usedPercent": 0, "availBytes": 0, "totalBytes": 0 },
    })).into_response()
}

async fn lan_nodes(State(st): State<Arc<LanPeerState>>, headers: HeaderMap) -> Response {
    if !check_lan_auth(&headers, &st.config) {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "Unauthorized peer request" }))).into_response();
    }
    let ai = AiBridge::new(&st.config.ai_endpoint).check_models().await;
    let mut nodes = vec![serde_json::json!({
        "node_id": st.config.node_id,
        "hostname": st.config.hostname,
        "os": st.config.os,
        "os_version": "",
        "arch": st.config.arch,
        "agent_version": crate::AGENT_VERSION,
        "status": "online",
        "last_seen_secs": 0,
        "models": ai.models,
    })];
    if let Ok(ts) = tailscale::query_tailscale_status().await {
        for p in ts.peers {
            nodes.push(serde_json::json!({
                "node_id": p.id,
                "hostname": p.hostname,
                "dns_name": p.dns_name,
                "tailscale_ips": p.tailscale_ips,
                "os": p.os,
                "status": if p.online { "online" } else { "offline" },
                "transport": "tailscale",
            }));
        }
    }
    if let Some(ref mdns) = st.mdns {
        for p in mdns.get_peers() {
            if p.node_id != st.config.node_id {
                nodes.push(serde_json::json!({
                    "node_id": p.node_id,
                    "hostname": p.hostname,
                    "os": "lan",
                    "os_version": "",
                    "arch": "x86_64",
                    "agent_version": p.version,
                    "status": "online",
                    "last_seen_secs": 0,
                    "models": [],
                    "transport": "mdns_fallback",
                }));
            }
        }
    }
    Json(nodes).into_response()
}

async fn lan_services(State(st): State<Arc<LanPeerState>>, headers: HeaderMap) -> Response {
    if !check_lan_auth(&headers, &st.config) {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "Unauthorized peer request" }))).into_response();
    }
    let reg = store_runner::load_registry();
    let services: Vec<serde_json::Value> = reg
        .values()
        .map(|r| {
            let port = r.spec.ports.first().map(|p| p.host_port).unwrap_or(0);
            serde_json::json!({
                "id": r.spec.id,
                "name": r.spec.name,
                "status": r.status,
                "node": "local-lan",
                "port": port,
                "serving_state": if r.status == "running" { "active" } else { "idle" },
                "traffic_route": format!("Tailscale/LAN Peer (:{} • epoch {})", port, r.db_epoch),
            })
        })
        .collect();
    Json(serde_json::json!({ "success": true, "services": services })).into_response()
}

async fn lan_list_chat(State(st): State<Arc<LanPeerState>>, headers: HeaderMap) -> Response {
    if !check_lan_auth(&headers, &st.config) {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "Unauthorized peer request" }))).into_response();
    }
    Json(st.chat_log.read().await.clone()).into_response()
}

#[derive(Deserialize)]
struct LanChatSend {
    chat_id: Option<String>,
    sender_id: Option<String>,
    sender_name: Option<String>,
    content: String,
}

async fn lan_send_chat(
    State(st): State<Arc<LanPeerState>>,
    headers: HeaderMap,
    Json(payload): Json<LanChatSend>,
) -> impl IntoResponse {
    if !check_lan_auth(&headers, &st.config) {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "Unauthorized LAN request" }))).into_response();
    }
    let id = st.msg_counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let entry = LanChatEntry {
        id,
        chat_id: payload.chat_id.unwrap_or_else(|| "global".into()),
        sender_id: payload.sender_id.unwrap_or_else(|| st.config.node_id.clone()),
        sender_name: payload.sender_name.unwrap_or_else(|| st.config.hostname.clone()),
        content: payload.content,
        created_at: chrono::Local::now().format("%H:%M:%S").to_string(),
    };
    {
        let mut log = st.chat_log.write().await;
        log.push(entry.clone());
        if log.len() > 200 {
            log.remove(0);
        }
    }
    let _ = st.chat_tx.send(entry.clone());
    (StatusCode::CREATED, Json(serde_json::json!({ "success": true, "id": entry.id }))).into_response()
}

async fn lan_list_ai_convs(State(st): State<Arc<LanPeerState>>, headers: HeaderMap) -> Response {
    if !check_lan_auth(&headers, &st.config) {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "Unauthorized peer request" }))).into_response();
    }
    let sessions = ChatStorage::list_sessions();
    let list: Vec<serde_json::Value> = sessions
        .into_iter()
        .map(|s| {
            serde_json::json!({
                "id": s.id,
                "title": s.title,
                "target_node_id": st.config.node_id,
                "model": s.model,
                "message_count": s.message_count,
                "updated_at": s.updated_at,
            })
        })
        .collect();
    Json(list).into_response()
}

#[derive(Deserialize)]
struct LanAiPrompt {
    model: Option<String>,
    prompt: String,
    system_prompt: Option<String>,
    temperature: Option<f32>,
}

async fn lan_ai_stream_node(
    State(st): State<Arc<LanPeerState>>,
    Path(_node_id): Path<String>,
    headers: HeaderMap,
    Json(payload): Json<LanAiPrompt>,
) -> Response {
    lan_ai_stream(State(st), headers, Json(payload)).await
}

async fn lan_ai_stream(
    State(st): State<Arc<LanPeerState>>,
    headers: HeaderMap,
    Json(payload): Json<LanAiPrompt>,
) -> Response {
    if !check_lan_auth(&headers, &st.config) {
        return (StatusCode::UNAUTHORIZED, "Unauthorized LAN AI stream").into_response();
    }
    let ai = AiBridge::new(&st.config.ai_endpoint);
    let model = payload.model.unwrap_or_else(|| "llama3.2:3b".into());
    let req_id = uuid::Uuid::new_v4().to_string();
    let (tx, mut rx) = mpsc::channel::<crate::mesh::protocol::MeshMessage>(64);

    tokio::spawn(async move {
        ai.stream_prompt(
            req_id,
            model,
            payload.prompt,
            payload.system_prompt,
            payload.temperature,
            tx,
        )
        .await;
    });

    let (sse_tx, sse_rx) = mpsc::channel::<String>(64);
    tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if let crate::mesh::protocol::MeshMessage::AiStreamChunk { token, done, .. } = msg {
                if !token.is_empty() {
                    let _ = sse_tx.send(token).await;
                }
                if done {
                    break;
                }
            }
        }
    });

    let stream = futures_util::stream::unfold(sse_rx, |mut rx| async move {
        rx.recv()
            .await
            .map(|chunk| (Ok::<_, Infallible>(Event::default().data(chunk)), rx))
    });
    Sse::new(stream).keep_alive(KeepAlive::default()).into_response()
}

async fn lan_snapshot(
    State(st): State<Arc<LanPeerState>>,
    headers: HeaderMap,
    Path((app_id, db_name)): Path<(String, String)>,
) -> Response {
    if !check_lan_auth(&headers, &st.config) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if app_id.contains("..") || db_name.contains("..") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let path = store_runner::apps_root_dir()
        .join(&app_id)
        .join("data")
        .join(&db_name);
    if !path.exists() {
        return StatusCode::NOT_FOUND.into_response();
    }
    match tokio::fs::read(&path).await {
        Ok(bytes) => {
            let epoch = store_runner::load_registry()
                .get(&app_id)
                .map(|r| r.db_epoch)
                .unwrap_or(1);
            (
                StatusCode::OK,
                [
                    ("content-type", "application/octet-stream".to_string()),
                    ("x-nexus-db-epoch", epoch.to_string()),
                ],
                bytes,
            )
                .into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn lan_quorum_vote(
    State(st): State<Arc<LanPeerState>>,
    headers: HeaderMap,
    Json(req): Json<QuorumVoteRequestPayload>,
) -> Response {
    if !check_lan_auth(&headers, &st.config) {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "Unauthorized quorum vote" }))).into_response();
    }
    let resp = quorum::handle_vote_request(&req, &st.config, 80.0);
    Json(serde_json::to_value(resp).unwrap_or_default()).into_response()
}

async fn lan_ws(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    State(st): State<Arc<LanPeerState>>,
) -> Response {
    if !check_lan_auth(&headers, &st.config) {
        return (StatusCode::UNAUTHORIZED, "Unauthorized peer WebSocket").into_response();
    }
    ws.on_upgrade(move |socket| handle_lan_ws_conn(socket, st)).into_response()
}

async fn handle_lan_ws_conn(socket: WebSocket, st: Arc<LanPeerState>) {
    let (mut sink, mut stream) = socket.split();
    let mut chat_rx = st.chat_tx.subscribe();

    let writer = tokio::spawn(async move {
        while let Ok(entry) = chat_rx.recv().await {
            let frame = serde_json::json!({
                "frame_id": 10,
                "node_id": "lan-peer",
                "timestamp": 0,
                "msg": {
                    "type": "fleet_chat_message",
                    "payload": entry
                }
            });
            if sink.send(Message::Text(frame.to_string().into())).await.is_err() {
                break;
            }
        }
    });

    while let Some(Ok(msg)) = stream.next().await {
        if let Message::Text(txt) = msg {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                if let Some(m) = v.get("msg") {
                    if m.get("type").and_then(|t| t.as_str()) == Some("quorum_vote_request") {
                        if let Some(p) = m.get("payload") {
                            if let Ok(req) = serde_json::from_value::<QuorumVoteRequestPayload>(p.clone()) {
                                let _ = quorum::handle_vote_request(&req, &st.config, 80.0);
                            }
                        }
                    }
                }
            }
        }
    }
    writer.abort();
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn test_check_lan_auth_fails_closed_and_rejects_prefix_spoof() {
        let mut cfg = AgentConfig::default();
        cfg.token = None;
        let mut headers = HeaderMap::new();
        assert!(!check_lan_auth(&headers, &cfg), "Must fail closed when no token is configured");

        cfg.token = Some("super_secret_token_123".to_string());
        headers.insert("authorization", HeaderValue::from_static("Bearer nex_live_spoofed"));
        assert!(!check_lan_auth(&headers, &cfg), "Must reject nex_live_ prefix bypass");

        headers.insert("authorization", HeaderValue::from_static("Bearer eyJspoofed_jwt"));
        assert!(!check_lan_auth(&headers, &cfg), "Must reject eyJ prefix bypass");

        headers.insert("authorization", HeaderValue::from_static("Bearer super_secret_token_123"));
        assert!(check_lan_auth(&headers, &cfg), "Must accept exact configured token");
    }
}
