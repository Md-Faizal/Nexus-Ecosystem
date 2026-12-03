use nexus_protocol::TunnelRouteSpec;
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{mpsc, RwLock};
use tokio::time::sleep;
use tokio_rustls::{rustls, TlsAcceptor, TlsConnector};
use tracing::{error, info, warn};

// ─── Binary Protocol Constants ──────────────────────────────────────────────

const MAGIC: [u8; 2] = [0x4E, 0x58]; // 'N', 'X' (Nexus)
const PROTOCOL_VERSION: u8 = 1;
const HEADER_SIZE: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum MsgType {
    Auth = 0x01,
    AuthAck = 0x02,
    Connect = 0x03,
    Data = 0x04,
    Close = 0x05,
    Ping = 0x06,
    Pong = 0x07,
    UdpDatagram = 0x08,
}

impl TryFrom<u8> for MsgType {
    type Error = String;
    fn try_from(val: u8) -> Result<Self, Self::Error> {
        match val {
            0x01 => Ok(MsgType::Auth),
            0x02 => Ok(MsgType::AuthAck),
            0x03 => Ok(MsgType::Connect),
            0x04 => Ok(MsgType::Data),
            0x05 => Ok(MsgType::Close),
            0x06 => Ok(MsgType::Ping),
            0x07 => Ok(MsgType::Pong),
            0x08 => Ok(MsgType::UdpDatagram),
            other => Err(format!("Unknown MsgType: 0x{:02x}", other)),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TunnelAuthPayload {
    pub node_id: String,
    pub token: String,
    #[serde(default)]
    pub routes: Vec<TunnelRouteSpec>,
    #[serde(default = "default_fitness")]
    pub fitness_pct: f32,
}

fn default_fitness() -> f32 {
    75.0
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConnectMeta {
    pub target_port: Option<u16>,
}

#[derive(Debug, Clone)]
pub struct TunnelFrame {
    pub msg_type: MsgType,
    pub stream_id: u32,
    pub payload: Vec<u8>,
}

impl TunnelFrame {
    pub fn new(msg_type: MsgType, stream_id: u32, payload: Vec<u8>) -> Self {
        Self {
            msg_type,
            stream_id,
            payload,
        }
    }

    pub fn encode_udp_payload(target_port: u16, datagram: &[u8]) -> Vec<u8> {
        let mut buf = Vec::with_capacity(2 + datagram.len());
        buf.extend_from_slice(&target_port.to_be_bytes());
        buf.extend_from_slice(datagram);
        buf
    }

    pub fn decode_udp_payload(payload: &[u8]) -> Option<(u16, &[u8])> {
        if payload.len() < 2 {
            return None;
        }
        let port = u16::from_be_bytes([payload[0], payload[1]]);
        Some((port, &payload[2..]))
    }

    pub fn serialize(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(HEADER_SIZE + self.payload.len());
        buf.extend_from_slice(&MAGIC);
        buf.push(PROTOCOL_VERSION);
        buf.push(self.msg_type as u8);
        buf.extend_from_slice(&self.stream_id.to_be_bytes());
        buf.extend_from_slice(&(self.payload.len() as u32).to_be_bytes());
        buf.extend_from_slice(&self.payload);
        buf
    }

    pub async fn read_from<R: AsyncReadExt + Unpin>(
        reader: &mut R,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let mut header = [0u8; HEADER_SIZE];
        reader.read_exact(&mut header).await?;

        if header[0..2] != MAGIC {
            return Err("Invalid frame magic".into());
        }
        if header[2] != PROTOCOL_VERSION {
            return Err(format!("Unsupported protocol version: {}", header[2]).into());
        }

        let msg_type = MsgType::try_from(header[3])?;
        let stream_id = u32::from_be_bytes([header[4], header[5], header[6], header[7]]);
        let length = u32::from_be_bytes([header[8], header[9], header[10], header[11]]) as usize;

        if length > 16 * 1024 * 1024 {
            return Err(format!("Frame payload too large: {} bytes", length).into());
        }

        let mut payload = vec![0u8; length];
        if length > 0 {
            reader.read_exact(&mut payload).await?;
        }

        Ok(Self {
            msg_type,
            stream_id,
            payload,
        })
    }
}

trait AsyncStream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> AsyncStream for T {}

// ─── Multi-Node Peer Registry & Selection ────────────────────────────────────

#[derive(Clone)]
pub struct ControlPeer {
    pub node_id: String,
    pub fitness_pct: f32,
    pub routes: Vec<TunnelRouteSpec>,
    pub tx: mpsc::Sender<TunnelFrame>,
}

/// Picks the best connected peer for `bind_port` (highest fitness, load-balanced across ties).
pub fn select_peer_for_port<'a>(
    peers: &'a HashMap<String, ControlPeer>,
    bind_port: u16,
    rr_index: usize,
) -> Option<(&'a ControlPeer, u16)> {
    let mut matching: Vec<(&ControlPeer, u16)> = Vec::new();
    for peer in peers.values() {
        if let Some(route) = peer.routes.iter().find(|r| r.bind_port == bind_port) {
            matching.push((peer, route.target_port));
        } else if peer.routes.is_empty() {
            matching.push((peer, bind_port));
        }
    }
    if matching.is_empty() {
        return None;
    }
    matching.sort_by(|a, b| {
        b.0.fitness_pct
            .partial_cmp(&a.0.fitness_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.node_id.cmp(&b.0.node_id))
    });

    // Load-balance among top tier peers within 5% fitness of the best node
    let best_score = matching[0].0.fitness_pct;
    let top_tier: Vec<(&ControlPeer, u16)> = matching
        .into_iter()
        .filter(|(p, _)| (best_score - p.fitness_pct) <= 5.0)
        .collect();

    Some(top_tier[rr_index % top_tier.len()])
}

// ─── TLS Helpers (tokio-rustls) ──────────────────────────────────────────────

fn load_tls_acceptor(
    cert_path: &str,
    key_path: &str,
) -> Result<TlsAcceptor, Box<dyn std::error::Error + Send + Sync>> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let certs: Vec<CertificateDer<'static>> =
        CertificateDer::pem_file_iter(cert_path)?.collect::<Result<Vec<_>, _>>()?;
    let key = PrivateKeyDer::from_pem_file(key_path)?;
    let cfg = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)?;
    Ok(TlsAcceptor::from(Arc::new(cfg)))
}

#[derive(Debug)]
struct PermissiveTunnelVerifier;

impl rustls::client::danger::ServerCertVerifier for PermissiveTunnelVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls_pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }
    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        vec![
            rustls::SignatureScheme::RSA_PKCS1_SHA256,
            rustls::SignatureScheme::RSA_PSS_SHA256,
            rustls::SignatureScheme::ECDSA_NISTP256_SHA256,
            rustls::SignatureScheme::ED25519,
        ]
    }
}

fn load_tls_connector(
    ca_pem_path: Option<&str>,
) -> Result<TlsConnector, Box<dyn std::error::Error + Send + Sync>> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    if let Some(ca_path) = ca_pem_path {
        let mut roots = rustls::RootCertStore::empty();
        for cert in CertificateDer::pem_file_iter(ca_path)? {
            roots.add(cert?)?;
        }
        let cfg = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(TlsConnector::from(Arc::new(cfg)))
    } else {
        let cfg = rustls::ClientConfig::builder()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(PermissiveTunnelVerifier))
            .with_no_client_auth();
        Ok(TlsConnector::from(Arc::new(cfg)))
    }
}

async fn validate_nexus_credential(
    presented: &str,
    expected_token: Option<&str>,
    hub_http_url: Option<&str>,
    cache: &Arc<RwLock<HashMap<String, Instant>>>,
) -> bool {
    let token = presented.trim();
    if let Some(exp) = expected_token {
        if !exp.is_empty() && token == exp.trim() {
            return true;
        }
    }

    if let Some(hub) = hub_http_url {
        {
            let guard = cache.read().await;
            if let Some(ts) = guard.get(token) {
                if ts.elapsed() < Duration::from_secs(60) {
                    return true;
                }
            }
        }
        if !token.is_empty() {
            let url = format!("{}/api/auth/me", hub.trim_end_matches('/'));
            if let Ok(client) = reqwest::Client::builder()
                .timeout(Duration::from_secs(4))
                .build()
            {
                if let Ok(resp) = client.get(&url).bearer_auth(token).send().await {
                    if resp.status().is_success() {
                        let mut guard = cache.write().await;
                        guard.insert(token.to_string(), Instant::now());
                        return true;
                    }
                }
            }
        }
    }

    // Only permit open access if neither expected_token nor hub_http_url is configured
    expected_token.is_none() && hub_http_url.is_none()
}

// ─── Tunnel Edge Server Configuration & Gateway ──────────────────────────────

#[derive(Debug, Clone)]
pub struct TunnelIngressBinding {
    pub bind_addr: String,
    pub bind_port: u16,
    /// `"tcp"` or `"udp"`
    pub protocol: String,
}

#[derive(Debug, Clone)]
pub struct TunnelServerConfig {
    pub control_addr: String,
    pub ingress: Vec<TunnelIngressBinding>,
    pub expected_token: Option<String>,
    pub hub_http_url: Option<String>,
    pub tls_cert_path: Option<String>,
    pub tls_key_path: Option<String>,
}

pub struct TunnelServer;

impl TunnelServer {
    /// Legacy single-port TCP entrypoint preserved for CLI compatibility.
    pub async fn run(
        bind_addr: &str,
        control_addr: &str,
        expected_token: Option<String>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let port = bind_addr
            .rsplit(':')
            .next()
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(25565);
        let cfg = TunnelServerConfig {
            control_addr: control_addr.to_string(),
            ingress: vec![TunnelIngressBinding {
                bind_addr: bind_addr.to_string(),
                bind_port: port,
                protocol: "tcp".into(),
            }],
            expected_token,
            hub_http_url: std::env::var("NEXUS_HUB_HTTP").ok(),
            tls_cert_path: std::env::var("NEXUS_TUNNEL_TLS_CERT").ok(),
            tls_key_path: std::env::var("NEXUS_TUNNEL_TLS_KEY").ok(),
        };
        Self::run_multi(cfg).await
    }

    pub async fn run_multi(
        cfg: TunnelServerConfig,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let tls_acceptor = match (&cfg.tls_cert_path, &cfg.tls_key_path) {
            (Some(c), Some(k)) => Some(load_tls_acceptor(c, k)?),
            _ => None,
        };

        info!("============================================================");
        info!("   NEXUS MULTI-NODE TUNNEL GATEWAY (TCP + UDP)");
        info!("   Control Link:    {} (TLS: {})", cfg.control_addr, tls_acceptor.is_some());
        info!(
            "   Auth Mode:       {}",
            if cfg.hub_http_url.is_some() {
                "Nexus Central Auth + Token"
            } else if cfg.expected_token.is_some() {
                "Token Protected"
            } else {
                "Local Open"
            }
        );
        for b in &cfg.ingress {
            info!("   Ingress Binding: {} ({})", b.bind_addr, b.protocol.to_uppercase());
        }
        info!("============================================================");

        let control_listener = TcpListener::bind(&cfg.control_addr).await?;
        let peers: Arc<RwLock<HashMap<String, ControlPeer>>> = Arc::new(RwLock::new(HashMap::new()));
        let active_streams: Arc<RwLock<HashMap<u32, mpsc::Sender<Vec<u8>>>>> =
            Arc::new(RwLock::new(HashMap::new()));
        let udp_reply_channels: Arc<RwLock<HashMap<u32, (SocketAddr, Arc<UdpSocket>)>>> =
            Arc::new(RwLock::new(HashMap::new()));
        let stream_counter = Arc::new(AtomicU32::new(1));
        let rr_counter = Arc::new(AtomicUsize::new(0));
        let total_bytes_forwarded = Arc::new(AtomicU64::new(0));
        let token_cache: Arc<RwLock<HashMap<String, Instant>>> = Arc::new(RwLock::new(HashMap::new()));

        // Control Accept Loop (Multi-Node + TLS + Nexus Auth)
        let peers_ctrl = peers.clone();
        let streams_ctrl = active_streams.clone();
        let udp_replies_ctrl = udp_reply_channels.clone();
        let bytes_ctrl = total_bytes_forwarded.clone();
        let expected_tok = cfg.expected_token.clone();
        let hub_http = cfg.hub_http_url.clone();
        let cache_ctrl = token_cache.clone();

        tokio::spawn(async move {
            loop {
                match control_listener.accept().await {
                    Ok((raw_socket, peer_addr)) => {
                        let _ = raw_socket.set_nodelay(true);
                        let acceptor = tls_acceptor.clone();
                        let peers_ref = peers_ctrl.clone();
                        let streams_ref = streams_ctrl.clone();
                        let udp_ref = udp_replies_ctrl.clone();
                        let bytes_ref = bytes_ctrl.clone();
                        let exp_tok = expected_tok.clone();
                        let hub_ref = hub_http.clone();
                        let cache_ref = cache_ctrl.clone();

                        tokio::spawn(async move {
                            let mut stream: Box<dyn AsyncStream> = if let Some(acc) = acceptor {
                                match acc.accept(raw_socket).await {
                                    Ok(tls) => Box::new(tls),
                                    Err(e) => {
                                        warn!("TLS handshake failed from {}: {}", peer_addr, e);
                                        return;
                                    }
                                }
                            } else {
                                Box::new(raw_socket)
                            };

                            let frame = match TunnelFrame::read_from(&mut stream).await {
                                Ok(f) if f.msg_type == MsgType::Auth => f,
                                _ => {
                                    warn!("Control peer {} did not send valid Auth frame", peer_addr);
                                    return;
                                }
                            };

                            let auth_str = String::from_utf8_lossy(&frame.payload);
                            let auth_payload = if let Ok(p) = serde_json::from_str::<TunnelAuthPayload>(&auth_str) {
                                p
                            } else {
                                TunnelAuthPayload {
                                    node_id: format!("peer-{}", peer_addr.ip()),
                                    token: auth_str.trim().to_string(),
                                    routes: Vec::new(),
                                    fitness_pct: 75.0,
                                }
                            };

                            if !validate_nexus_credential(
                                &auth_payload.token,
                                exp_tok.as_deref(),
                                hub_ref.as_deref(),
                                &cache_ref,
                            )
                            .await
                            {
                                warn!("Rejected tunnel peer '{}' from {} (invalid Nexus Auth credential)", auth_payload.node_id, peer_addr);
                                return;
                            }

                            let ack = TunnelFrame::new(MsgType::AuthAck, 0, b"OK".to_vec());
                            if stream.write_all(&ack.serialize()).await.is_err() {
                                return;
                            }

                            info!(
                                "Tunnel peer '{}' authenticated from {} (fitness={:.1}%, routes={})",
                                auth_payload.node_id,
                                peer_addr,
                                auth_payload.fitness_pct,
                                auth_payload.routes.len()
                            );

                            let (mut reader, mut writer) = tokio::io::split(stream);
                            let (tx, mut rx) = mpsc::channel::<TunnelFrame>(2048);

                            {
                                let mut map = peers_ref.write().await;
                                map.insert(
                                    auth_payload.node_id.clone(),
                                    ControlPeer {
                                        node_id: auth_payload.node_id.clone(),
                                        fitness_pct: auth_payload.fitness_pct,
                                        routes: auth_payload.routes.clone(),
                                        tx: tx.clone(),
                                    },
                                );
                            }

                            let writer_task = tokio::spawn(async move {
                                while let Some(f) = rx.recv().await {
                                    if writer.write_all(&f.serialize()).await.is_err() {
                                        break;
                                    }
                                }
                            });

                            loop {
                                match TunnelFrame::read_from(&mut reader).await {
                                    Ok(f) => match f.msg_type {
                                        MsgType::Data => {
                                            bytes_ref.fetch_add(f.payload.len() as u64, Ordering::Relaxed);
                                            let map = streams_ref.read().await;
                                            if let Some(ch) = map.get(&f.stream_id) {
                                                let _ = ch.send(f.payload).await;
                                            }
                                        }
                                        MsgType::UdpDatagram => {
                                            if let Some((_, dgram)) = TunnelFrame::decode_udp_payload(&f.payload) {
                                                bytes_ref.fetch_add(dgram.len() as u64, Ordering::Relaxed);
                                                let umap = udp_ref.read().await;
                                                if let Some((client_addr, sock)) = umap.get(&f.stream_id) {
                                                    let _ = sock.send_to(dgram, client_addr).await;
                                                }
                                            }
                                        }
                                        MsgType::Close => {
                                            streams_ref.write().await.remove(&f.stream_id);
                                        }
                                        MsgType::Ping => {
                                            let _ = tx.send(TunnelFrame::new(MsgType::Pong, 0, vec![])).await;
                                        }
                                        _ => {}
                                    },
                                    Err(_) => break,
                                }
                            }

                            let _ = writer_task.abort();
                            peers_ref.write().await.remove(&auth_payload.node_id);
                            info!("Tunnel peer '{}' disconnected", auth_payload.node_id);
                        });
                    }
                    Err(e) => {
                        error!("Control accept error: {}", e);
                        sleep(Duration::from_millis(300)).await;
                    }
                }
            }
        });

        // Spawn Public TCP and UDP Ingress Loops
        let mut join_handles = Vec::new();
        for binding in cfg.ingress {
            if binding.protocol.eq_ignore_ascii_case("udp") {
                let peers_u = peers.clone();
                let udp_replies = udp_reply_channels.clone();
                let counter = stream_counter.clone();
                let rr = rr_counter.clone();
                let bytes_u = total_bytes_forwarded.clone();
                let bind_addr = binding.bind_addr.clone();
                let bind_port = binding.bind_port;

                join_handles.push(tokio::spawn(async move {
                    let sock = match UdpSocket::bind(&bind_addr).await {
                        Ok(s) => Arc::new(s),
                        Err(e) => {
                            error!("Failed to bind UDP ingress {}: {}", bind_addr, e);
                            return;
                        }
                    };
                    info!("UDP Ingress active on {} (port {})", bind_addr, bind_port);
                    let mut nat_map: HashMap<SocketAddr, (u32, Instant)> = HashMap::new();
                    let mut buf = vec![0u8; 65507];

                    loop {
                        match sock.recv_from(&mut buf).await {
                            Ok((n, src_addr)) => {
                                let now = Instant::now();
                                let session_id = if let Some((sid, seen)) = nat_map.get_mut(&src_addr) {
                                    *seen = now;
                                    *sid
                                } else {
                                    let sid = counter.fetch_add(1, Ordering::SeqCst);
                                    nat_map.insert(src_addr, (sid, now));
                                    udp_replies.write().await.insert(sid, (src_addr, sock.clone()));
                                    sid
                                };

                                // Prune stale NAT sessions occasionally
                                if nat_map.len() > 256 {
                                    let mut expired = Vec::new();
                                    nat_map.retain(|_, (sid, seen)| {
                                        let keep = seen.elapsed() < Duration::from_secs(60);
                                        if !keep {
                                            expired.push(*sid);
                                        }
                                        keep
                                    });
                                    if !expired.is_empty() {
                                        let mut umap = udp_replies.write().await;
                                        for sid in expired {
                                            umap.remove(&sid);
                                        }
                                    }
                                }

                                let idx = rr.fetch_add(1, Ordering::Relaxed);
                                let chosen = {
                                    let guard = peers_u.read().await;
                                    select_peer_for_port(&guard, bind_port, idx)
                                        .map(|(p, tport)| (p.tx.clone(), tport))
                                };

                                if let Some((ctrl_tx, target_port)) = chosen {
                                    bytes_u.fetch_add(n as u64, Ordering::Relaxed);
                                    let payload = TunnelFrame::encode_udp_payload(target_port, &buf[..n]);
                                    let frame = TunnelFrame::new(MsgType::UdpDatagram, session_id, payload);
                                    let _ = ctrl_tx.send(frame).await;
                                }
                            }
                            Err(e) => {
                                warn!("UDP recv error on {}: {}", bind_addr, e);
                                sleep(Duration::from_millis(50)).await;
                            }
                        }
                    }
                }));
            } else {
                let peers_t = peers.clone();
                let streams_t = active_streams.clone();
                let counter = stream_counter.clone();
                let rr = rr_counter.clone();
                let bytes_t = total_bytes_forwarded.clone();
                let bind_addr = binding.bind_addr.clone();
                let bind_port = binding.bind_port;

                join_handles.push(tokio::spawn(async move {
                    let listener = match TcpListener::bind(&bind_addr).await {
                        Ok(l) => l,
                        Err(e) => {
                            error!("Failed to bind TCP ingress {}: {}", bind_addr, e);
                            return;
                        }
                    };
                    info!("TCP Ingress active on {} (port {})", bind_addr, bind_port);
                    loop {
                        match listener.accept().await {
                            Ok((socket, player_addr)) => {
                                let _ = socket.set_nodelay(true);
                                let idx = rr.fetch_add(1, Ordering::Relaxed);
                                let chosen = {
                                    let guard = peers_t.read().await;
                                    select_peer_for_port(&guard, bind_port, idx)
                                        .map(|(p, tport)| (p.tx.clone(), tport))
                                };

                                let Some((ctrl, target_port)) = chosen else {
                                    warn!("No backend peer tunneled for port {} (client {})", bind_port, player_addr);
                                    continue;
                                };

                                let stream_id = counter.fetch_add(1, Ordering::SeqCst);
                                let meta = serde_json::to_vec(&ConnectMeta {
                                    target_port: Some(target_port),
                                })
                                .unwrap_or_default();

                                if ctrl.send(TunnelFrame::new(MsgType::Connect, stream_id, meta)).await.is_err() {
                                    continue;
                                }

                                let (rx_sock, tx_sock) = socket.into_split();
                                let (stream_tx, mut stream_rx) = mpsc::channel::<Vec<u8>>(1024);
                                streams_t.write().await.insert(stream_id, stream_tx);

                                let ctrl_fwd = ctrl.clone();
                                let streams_clean = streams_t.clone();
                                let bytes_c = bytes_t.clone();
                                tokio::spawn(async move {
                                    let mut buf = vec![0u8; 8192];
                                    let mut r = rx_sock;
                                    while let Ok(n) = r.read(&mut buf).await {
                                        if n == 0 {
                                            break;
                                        }
                                        bytes_c.fetch_add(n as u64, Ordering::Relaxed);
                                        if ctrl_fwd
                                            .send(TunnelFrame::new(MsgType::Data, stream_id, buf[..n].to_vec()))
                                            .await
                                            .is_err()
                                        {
                                            break;
                                        }
                                    }
                                    let _ = ctrl_fwd.send(TunnelFrame::new(MsgType::Close, stream_id, vec![])).await;
                                    streams_clean.write().await.remove(&stream_id);
                                });

                                let streams_clean2 = streams_t.clone();
                                tokio::spawn(async move {
                                    let mut w = tx_sock;
                                    while let Some(chunk) = stream_rx.recv().await {
                                        if w.write_all(&chunk).await.is_err() {
                                            break;
                                        }
                                    }
                                    streams_clean2.write().await.remove(&stream_id);
                                });
                            }
                            Err(e) => {
                                error!("TCP ingress accept error on {}: {}", bind_addr, e);
                                sleep(Duration::from_millis(100)).await;
                            }
                        }
                    }
                }));
            }
        }

        for h in join_handles {
            let _ = h.await;
        }
        Ok(())
    }
}

// ─── Tunnel Client Worker (Local Node / Game Host) ───────────────────────────

#[derive(Debug, Clone)]
pub struct TunnelClientConfig {
    pub edge_addr: String,
    pub node_id: String,
    pub token: String,
    pub default_target: String,
    pub routes: Vec<TunnelRouteSpec>,
    pub fitness_pct: f32,
    pub use_tls: bool,
    pub ca_pem_path: Option<String>,
}

pub struct TunnelClient;

impl TunnelClient {
    pub async fn run(
        edge_addr: &str,
        target_addr: &str,
        token: Option<String>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let port = target_addr
            .rsplit(':')
            .next()
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(25565);
        let cfg = TunnelClientConfig {
            edge_addr: edge_addr.to_string(),
            node_id: sysinfo::System::host_name().unwrap_or_else(|| "nexus-worker".into()),
            token: token.unwrap_or_else(|| "nexus-fleet".into()),
            default_target: target_addr.to_string(),
            routes: vec![TunnelRouteSpec {
                service_id: "default".into(),
                bind_port: port,
                target_port: port,
                protocol: "tcp".into(),
            }],
            fitness_pct: 80.0,
            use_tls: std::env::var("NEXUS_TUNNEL_TLS").map(|v| v == "1" || v == "true").unwrap_or(false),
            ca_pem_path: std::env::var("NEXUS_TUNNEL_CA").ok(),
        };
        Self::run_multi(cfg).await
    }

    pub async fn run_multi(
        cfg: TunnelClientConfig,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        info!("============================================================");
        info!("   NEXUS MULTI-ROUTE TUNNEL CLIENT (TLS: {})", cfg.use_tls);
        info!("   Edge Gateway:    {}", cfg.edge_addr);
        info!("   Node Identity:   {}", cfg.node_id);
        info!("   Default Target:  {}", cfg.default_target);
        info!("============================================================");

        let tls_connector = if cfg.use_tls {
            Some(load_tls_connector(cfg.ca_pem_path.as_deref())?)
        } else {
            None
        };

        let mut backoff = Duration::from_secs(1);
        let max_backoff = Duration::from_secs(15);

        loop {
            match TcpStream::connect(&cfg.edge_addr).await {
                Ok(raw) => {
                    let _ = raw.set_nodelay(true);
                    let mut stream: Box<dyn AsyncStream> = if let Some(ref conn) = tls_connector {
                        let host = cfg.edge_addr.split(':').next().unwrap_or("localhost").to_string();
                        let sname = ServerName::try_from(host)
                            .unwrap_or_else(|_| ServerName::try_from("localhost".to_string()).unwrap());
                        match conn.connect(sname, raw).await {
                            Ok(tls) => Box::new(tls),
                            Err(e) => {
                                warn!("TLS connect to {} failed: {}", cfg.edge_addr, e);
                                sleep(backoff).await;
                                backoff = (backoff * 2).min(max_backoff);
                                continue;
                            }
                        }
                    } else {
                        Box::new(raw)
                    };

                    let auth_payload = TunnelAuthPayload {
                        node_id: cfg.node_id.clone(),
                        token: cfg.token.clone(),
                        routes: cfg.routes.clone(),
                        fitness_pct: cfg.fitness_pct,
                    };
                    let auth_bytes = serde_json::to_vec(&auth_payload).unwrap_or_else(|_| cfg.token.as_bytes().to_vec());
                    if stream
                        .write_all(&TunnelFrame::new(MsgType::Auth, 0, auth_bytes).serialize())
                        .await
                        .is_err()
                    {
                        sleep(backoff).await;
                        continue;
                    }

                    match TunnelFrame::read_from(&mut stream).await {
                        Ok(ack) if ack.msg_type == MsgType::AuthAck => {
                            info!("✅ Tunnel authenticated with {}", cfg.edge_addr);
                            backoff = Duration::from_secs(1);
                        }
                        _ => {
                            warn!("Tunnel auth rejected by {}", cfg.edge_addr);
                            sleep(backoff).await;
                            backoff = (backoff * 2).min(max_backoff);
                            continue;
                        }
                    }

                    let (mut reader, mut writer) = tokio::io::split(stream);
                    let (tx_to_edge, mut rx_from_local) = mpsc::channel::<TunnelFrame>(2048);
                    let local_tcp_streams: Arc<RwLock<HashMap<u32, mpsc::Sender<Vec<u8>>>>> =
                        Arc::new(RwLock::new(HashMap::new()));
                    let local_udp_sockets: Arc<RwLock<HashMap<u32, Arc<UdpSocket>>>> =
                        Arc::new(RwLock::new(HashMap::new()));

                    let writer_task = tokio::spawn(async move {
                        while let Some(frame) = rx_from_local.recv().await {
                            if writer.write_all(&frame.serialize()).await.is_err() {
                                break;
                            }
                        }
                    });

                    let tx_ping = tx_to_edge.clone();
                    let is_active = Arc::new(AtomicBool::new(true));
                    let is_active_flag = is_active.clone();
                    let pinger_task = tokio::spawn(async move {
                        while is_active_flag.load(Ordering::Relaxed) {
                            sleep(Duration::from_secs(10)).await;
                            if tx_ping.send(TunnelFrame::new(MsgType::Ping, 0, vec![])).await.is_err() {
                                break;
                            }
                        }
                    });

                    let target_host = cfg
                        .default_target
                        .rsplit_once(':')
                        .map(|(h, _)| h.to_string())
                        .unwrap_or_else(|| "127.0.0.1".to_string());

                    loop {
                        match TunnelFrame::read_from(&mut reader).await {
                            Ok(frame) => match frame.msg_type {
                                MsgType::Connect => {
                                    let stream_id = frame.stream_id;
                                    let target_addr = serde_json::from_slice::<ConnectMeta>(&frame.payload)
                                        .ok()
                                        .and_then(|m| m.target_port)
                                        .map(|p| format!("{}:{}", target_host, p))
                                        .unwrap_or_else(|| cfg.default_target.clone());
                                    let tx_fwd = tx_to_edge.clone();
                                    let streams_ref = local_tcp_streams.clone();

                                    // Register stream channel synchronously BEFORE spawning connect so immediate
                                    // `MsgType::Data` frames buffer in the channel instead of being dropped.
                                    let (chan_tx, mut chan_rx) = mpsc::channel::<Vec<u8>>(1024);
                                    streams_ref.write().await.insert(stream_id, chan_tx);

                                    tokio::spawn(async move {
                                        match TcpStream::connect(&target_addr).await {
                                            Ok(sock) => {
                                                let _ = sock.set_nodelay(true);
                                                let (local_rx, local_tx) = sock.into_split();

                                                let tx_inner = tx_fwd.clone();
                                                let streams_clean = streams_ref.clone();
                                                tokio::spawn(async move {
                                                    let mut buf = vec![0u8; 8192];
                                                    let mut r = local_rx;
                                                    while let Ok(n) = r.read(&mut buf).await {
                                                        if n == 0 {
                                                            break;
                                                        }
                                                        if tx_inner
                                                            .send(TunnelFrame::new(MsgType::Data, stream_id, buf[..n].to_vec()))
                                                            .await
                                                            .is_err()
                                                        {
                                                            break;
                                                        }
                                                    }
                                                    let _ = tx_inner.send(TunnelFrame::new(MsgType::Close, stream_id, vec![])).await;
                                                    streams_clean.write().await.remove(&stream_id);
                                                });

                                                let streams_clean2 = streams_ref.clone();
                                                tokio::spawn(async move {
                                                    let mut w = local_tx;
                                                    while let Some(chunk) = chan_rx.recv().await {
                                                        if w.write_all(&chunk).await.is_err() {
                                                            break;
                                                        }
                                                    }
                                                    streams_clean2.write().await.remove(&stream_id);
                                                });
                                            }
                                            Err(e) => {
                                                error!("Local target {} connect error: {}", target_addr, e);
                                                streams_ref.write().await.remove(&stream_id);
                                                let _ = tx_fwd.send(TunnelFrame::new(MsgType::Close, stream_id, vec![])).await;
                                            }
                                        }
                                    });
                                }
                                MsgType::Data => {
                                    if let Some(ch) = local_tcp_streams.read().await.get(&frame.stream_id) {
                                        let _ = ch.send(frame.payload).await;
                                    }
                                }
                                MsgType::UdpDatagram => {
                                    if let Some((target_port, dgram)) = TunnelFrame::decode_udp_payload(&frame.payload) {
                                        let sid = frame.stream_id;
                                        let existing = local_udp_sockets.read().await.get(&sid).cloned();
                                        let sock = if let Some(s) = existing {
                                            s
                                        } else {
                                            let dest = format!("{}:{}", target_host, target_port);
                                            if let Ok(new_sock) = UdpSocket::bind("0.0.0.0:0").await {
                                                if new_sock.connect(&dest).await.is_ok() {
                                                    let arc_s = Arc::new(new_sock);
                                                    local_udp_sockets.write().await.insert(sid, arc_s.clone());
                                                    let s_reader = arc_s.clone();
                                                    let tx_edge = tx_to_edge.clone();
                                                    let map_clean = local_udp_sockets.clone();
                                                    tokio::spawn(async move {
                                                        let mut rbuf = vec![0u8; 65507];
                                                        loop {
                                                            match tokio::time::timeout(
                                                                Duration::from_secs(60),
                                                                s_reader.recv(&mut rbuf),
                                                            )
                                                            .await
                                                            {
                                                                Ok(Ok(n)) => {
                                                                    let p = TunnelFrame::encode_udp_payload(target_port, &rbuf[..n]);
                                                                    if tx_edge
                                                                        .send(TunnelFrame::new(MsgType::UdpDatagram, sid, p))
                                                                        .await
                                                                        .is_err()
                                                                    {
                                                                        break;
                                                                    }
                                                                }
                                                                _ => break,
                                                            }
                                                        }
                                                        map_clean.write().await.remove(&sid);
                                                    });
                                                    arc_s
                                                } else {
                                                    continue;
                                                }
                                            } else {
                                                continue;
                                            }
                                        };
                                        let _ = sock.send(dgram).await;
                                    }
                                }
                                MsgType::Close => {
                                    local_tcp_streams.write().await.remove(&frame.stream_id);
                                }
                                MsgType::Pong => {}
                                _ => {}
                            },
                            Err(_) => break,
                        }
                    }

                    is_active.store(false, Ordering::Relaxed);
                    let _ = writer_task.await;
                    let _ = pinger_task.await;
                }
                Err(e) => {
                    warn!("Tunnel connect {} failed: {}. Retry in {:?}", cfg.edge_addr, e, backoff);
                    sleep(backoff).await;
                    backoff = (backoff * 2).min(max_backoff);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn udp_payload_encode_decode_roundtrip() {
        let payload = TunnelFrame::encode_udp_payload(27015, b"CS16_QUERY");
        let (port, body) = TunnelFrame::decode_udp_payload(&payload).unwrap();
        assert_eq!(port, 27015);
        assert_eq!(body, b"CS16_QUERY");

        let frame = TunnelFrame::new(MsgType::UdpDatagram, 42, payload);
        let bytes = frame.serialize();
        assert_eq!(&bytes[0..2], &MAGIC);
        assert_eq!(bytes[3], MsgType::UdpDatagram as u8);
    }

    #[test]
    fn peer_selection_prefers_highest_fitness() {
        let (tx1, _rx1) = mpsc::channel(4);
        let (tx2, _rx2) = mpsc::channel(4);
        let mut peers = HashMap::new();
        peers.insert(
            "low-node".into(),
            ControlPeer {
                node_id: "low-node".into(),
                fitness_pct: 55.0,
                routes: vec![TunnelRouteSpec {
                    service_id: "mc".into(),
                    bind_port: 25565,
                    target_port: 25565,
                    protocol: "tcp".into(),
                }],
                tx: tx1,
            },
        );
        peers.insert(
            "high-node".into(),
            ControlPeer {
                node_id: "high-node".into(),
                fitness_pct: 94.0,
                routes: vec![TunnelRouteSpec {
                    service_id: "mc".into(),
                    bind_port: 25565,
                    target_port: 25566,
                    protocol: "tcp".into(),
                }],
                tx: tx2,
            },
        );

        let (best, tport) = select_peer_for_port(&peers, 25565, 0).unwrap();
        assert_eq!(best.node_id, "high-node");
        assert_eq!(tport, 25566);
    }

    #[tokio::test]
    async fn tcp_and_udp_tunnel_end_to_end() {
        // Bind ephemeral local echo targets (TCP + UDP)
        let echo_tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tcp_target_port = echo_tcp.local_addr().unwrap().port();
        tokio::spawn(async move {
            if let Ok((mut s, _)) = echo_tcp.accept().await {
                let mut buf = [0u8; 64];
                if let Ok(n) = s.read(&mut buf).await {
                    let _ = s.write_all(&buf[..n]).await;
                }
            }
        });

        let echo_udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let udp_target_port = echo_udp.local_addr().unwrap().port();
        tokio::spawn(async move {
            let mut buf = [0u8; 128];
            if let Ok((n, from)) = echo_udp.recv_from(&mut buf).await {
                let _ = echo_udp.send_to(&buf[..n], from).await;
            }
        });

        // Reserve ephemeral gateway ports
        let probe_ctrl = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ctrl_addr = probe_ctrl.local_addr().unwrap().to_string();
        drop(probe_ctrl);

        let probe_tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let pub_tcp_addr = probe_tcp.local_addr().unwrap();
        drop(probe_tcp);

        let probe_udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let pub_udp_addr = probe_udp.local_addr().unwrap();
        drop(probe_udp);

        let srv_cfg = TunnelServerConfig {
            control_addr: ctrl_addr.clone(),
            ingress: vec![
                TunnelIngressBinding {
                    bind_addr: pub_tcp_addr.to_string(),
                    bind_port: pub_tcp_addr.port(),
                    protocol: "tcp".into(),
                },
                TunnelIngressBinding {
                    bind_addr: pub_udp_addr.to_string(),
                    bind_port: pub_udp_addr.port(),
                    protocol: "udp".into(),
                },
            ],
            expected_token: Some("nex_live_test_tunnel".into()),
            hub_http_url: None,
            tls_cert_path: None,
            tls_key_path: None,
        };
        let srv_handle = tokio::spawn(async move {
            let _ = TunnelServer::run_multi(srv_cfg).await;
        });

        sleep(Duration::from_millis(80)).await;

        let cli_cfg = TunnelClientConfig {
            edge_addr: ctrl_addr,
            node_id: "potato-test".into(),
            token: "nex_live_test_tunnel".into(),
            default_target: format!("127.0.0.1:{}", tcp_target_port),
            routes: vec![
                TunnelRouteSpec {
                    service_id: "mc".into(),
                    bind_port: pub_tcp_addr.port(),
                    target_port: tcp_target_port,
                    protocol: "tcp".into(),
                },
                TunnelRouteSpec {
                    service_id: "cs16".into(),
                    bind_port: pub_udp_addr.port(),
                    target_port: udp_target_port,
                    protocol: "udp".into(),
                },
            ],
            fitness_pct: 90.0,
            use_tls: false,
            ca_pem_path: None,
        };
        let cli_handle = tokio::spawn(async move {
            let _ = TunnelClient::run_multi(cli_cfg).await;
        });

        sleep(Duration::from_millis(250)).await;

        // 1. Verify TCP echo through tunnel with explicit timeout
        let mut client_tcp = TcpStream::connect(pub_tcp_addr).await.unwrap();
        client_tcp.write_all(b"PING_MC").await.unwrap();
        let mut tbuf = [0u8; 7];
        tokio::time::timeout(Duration::from_secs(3), client_tcp.read_exact(&mut tbuf))
            .await
            .expect("tcp reply timeout")
            .unwrap();
        assert_eq!(&tbuf, b"PING_MC");

        // 2. Verify UDP echo through tunnel (CS 1.6 style datagram)
        let client_udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        client_udp.send_to(b"PING_CS16", pub_udp_addr).await.unwrap();
        let mut ubuf = [0u8; 32];
        let (n, _) = tokio::time::timeout(Duration::from_secs(3), client_udp.recv_from(&mut ubuf))
            .await
            .expect("udp reply timeout")
            .unwrap();
        assert_eq!(&ubuf[..n], b"PING_CS16");

        srv_handle.abort();
        cli_handle.abort();
    }
}
