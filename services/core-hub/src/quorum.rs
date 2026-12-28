use crate::state::SharedState;
use nexus_protocol::{
    compute_fitness_score, evaluate_quorum_vote, is_cloud_overloaded, select_best_candidate,
    LeaderLeaseNoticePayload, NodeScoreReportPayload, NodeTier, OverflowThresholds,
    QuorumCandidate, QuorumVoteRequestPayload, QuorumVoteResponsePayload,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, RwLock};
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElectionRecord {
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
    pub votes: Vec<QuorumVoteResponsePayload>,
    pub decided_at: u64,
}

pub struct QuorumState {
    pub current_term: AtomicU64,
    pub leases: RwLock<HashMap<String, LeaderLeaseNoticePayload>>,
    pub node_scores: RwLock<HashMap<String, NodeScoreReportPayload>>,
    pub pending_votes: RwLock<HashMap<String, mpsc::Sender<QuorumVoteResponsePayload>>>,
    pub recent_elections: RwLock<Vec<ElectionRecord>>,
}

impl QuorumState {
    pub fn new() -> Self {
        Self {
            current_term: AtomicU64::new(1),
            leases: RwLock::new(HashMap::new()),
            node_scores: RwLock::new(HashMap::new()),
            pending_votes: RwLock::new(HashMap::new()),
            recent_elections: RwLock::new(Vec::new()),
        }
    }

    pub async fn load_persisted_leases(&self, db: &crate::db::DbPool) {
        let conn = db.lock().await;
        if let Ok(mut stmt) = conn.prepare(
            "SELECT scope, leader_node_id, leader_tier, term, db_epoch, score, all_clouds_dark, CAST(strftime('%s', expires_at) AS INTEGER) FROM quorum_leases",
        ) {
            if let Ok(rows) = stmt.query_map([], |row| {
                let tier_str: String = row.get(2)?;
                let tier = match tier_str.as_str() {
                    "cloud_peer" => NodeTier::CloudPeer,
                    "cloud_primary" => NodeTier::CloudPrimary,
                    "cloud_standby" => NodeTier::CloudStandby,
                    "cloud_quorum" => NodeTier::CloudQuorum,
                    "mobile_ambient" => NodeTier::MobileAmbient,
                    _ => NodeTier::EdgeWorkstation,
                };
                Ok(LeaderLeaseNoticePayload {
                    scope: row.get(0)?,
                    leader_id: row.get(1)?,
                    leader_tier: tier,
                    term: row.get::<_, i64>(3)?.max(1) as u64,
                    db_epoch: row.get::<_, i64>(4)?.max(0) as u64,
                    score: row.get::<_, f64>(5)? as f32,
                    lease_ttl_secs: lease_ttl_secs(),
                    expires_at_unix: row.get::<_, Option<i64>>(7)?.unwrap_or(0).max(0) as u64,
                    all_clouds_dark: row.get::<_, i64>(6)? != 0,
                })
            }) {
                let mut leases = self.leases.write().await;
                let mut max_term = 1u64;
                for lease in rows.flatten() {
                    max_term = max_term.max(lease.term);
                    leases.insert(lease.scope.clone(), lease);
                }
                self.current_term.store(max_term, Ordering::SeqCst);
            }
        };
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn lease_ttl_secs() -> u64 {
    std::env::var("QUORUM_LEASE_TTL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|v| *v >= 15)
        .unwrap_or(60)
}

fn vote_timeout_ms() -> u64 {
    std::env::var("QUORUM_VOTE_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|v| *v >= 100)
        .unwrap_or(450)
}

fn poll_interval_secs() -> u64 {
    std::env::var("QUORUM_POLL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|v| *v >= 5)
        .unwrap_or(20)
}

pub fn is_lease_valid(lease: &LeaderLeaseNoticePayload) -> bool {
    if lease.expires_at_unix == 0 {
        return false;
    }
    now_secs() < lease.expires_at_unix
}

/// Returns the currently valid (non-expired) leader lease for `scope`, if any.
pub async fn active_leader(state: &SharedState, scope: &str) -> Option<LeaderLeaseNoticePayload> {
    let leases = state.quorum.leases.read().await;
    leases.get(scope).filter(|l| is_lease_valid(l)).cloned()
}

/// Returns true only if this node holds a valid (non-expired) lease for `scope`.
pub async fn is_local_leader(state: &SharedState, scope: &str) -> bool {
    active_leader(state, scope)
        .await
        .map(|l| l.leader_id == state.config.node_name)
        .unwrap_or(false)
}

fn measure_local_fitness(is_cloud: bool, all_clouds_dark: bool) -> (f32, f32, f32, u64, u64) {
    let mut sys = sysinfo::System::new();
    sys.refresh_cpu_all();
    sys.refresh_memory();
    let cpu_usage = sys.global_cpu_usage();
    let total_mb = (sys.total_memory() / (1024 * 1024)).max(1);
    let used_mb = sys.used_memory() / (1024 * 1024);
    let ram_used_pct = (used_mb as f32 / total_mb as f32 * 100.0).clamp(0.0, 100.0);
    let fitness = compute_fitness_score(
        total_mb,
        used_mb,
        cpu_usage,
        is_cloud,
        all_clouds_dark,
        true,
    );
    (fitness.fitness_pct, cpu_usage, ram_used_pct, total_mb, used_mb)
}

pub async fn collect_candidates(
    state: &SharedState,
    app_id: Option<&str>,
) -> (Vec<QuorumCandidate>, bool) {
    let sessions = state.fleet.sessions.read().await;
    let known = state.fleet.known_nodes.read().await;
    let scores = state.quorum.node_scores.read().await;
    let installed_states = crate::db::list_node_app_states(&state.db).await;

    let mut all_ids: Vec<String> = sessions.keys().cloned().collect();
    for k in known.keys() {
        if !all_ids.contains(k) {
            all_ids.push(k.clone());
        }
    }

    let any_cloud_ws_online = all_ids.iter().any(|nid| {
        if let Some(sess) = sessions.get(nid) {
            let score_hint = scores.get(nid).map(|s| s.tier.is_cloud()).unwrap_or(false);
            let tier = NodeTier::from_hostname_and_os(&sess.hostname, &sess.os, score_hint);
            tier.is_cloud() && sess.last_seen.elapsed().as_secs() < 60
        } else {
            false
        }
    });
    let hub_is_cloud_online = !state.config.node_role.eq_ignore_ascii_case("survivor")
        && !state.config.node_role.eq_ignore_ascii_case("edge")
        && NodeTier::from_hostname_and_os(&state.config.node_name, "linux", true).is_cloud();
    let all_clouds_dark = !(any_cloud_ws_online || hub_is_cloud_online);

    let mut candidates = Vec::new();
    for nid in all_ids {
        let (hostname, os, arch, online, tel_opt, features) = if let Some(sess) = sessions.get(&nid) {
            (
                sess.hostname.clone(),
                sess.os.clone(),
                sess.arch.clone(),
                sess.last_seen.elapsed().as_secs() < 60,
                sess.latest_telemetry.clone(),
                sess.features.clone(),
            )
        } else if let Some(k) = known.get(&nid) {
            (
                k.hostname.clone(),
                k.os.clone(),
                k.arch.clone(),
                false,
                k.telemetry.clone(),
                k.features.clone(),
            )
        } else {
            continue;
        };

        let score_report = scores.get(&nid);
        let tier = score_report
            .map(|s| s.tier)
            .unwrap_or_else(|| NodeTier::from_hostname_and_os(&hostname, &os, false));

        let (cpu_usage, ram_used_pct, total_ram_mb, used_ram_mb, has_real_telemetry) =
            if let Some(ref tel) = tel_opt {
                let cpu = tel
                    .get("cpu")
                    .and_then(|c| c.get("usage_pct"))
                    .and_then(|v| v.as_f64())
                    .map(|v| v as f32);
                let mem = tel.get("memory");
                let total_bytes = mem
                    .and_then(|m| m.get("total_bytes"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let used_bytes = mem
                    .and_then(|m| m.get("used_bytes"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let (t_mb, u_mb) = if total_bytes > 0 {
                    (total_bytes / (1024 * 1024), used_bytes / (1024 * 1024))
                } else {
                    let t = mem
                        .and_then(|m| m.get("total_mb"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    let u = mem
                        .and_then(|m| m.get("used_mb"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    (t, u)
                };
                if t_mb > 0 {
                    let used_pct = (u_mb as f32 / t_mb as f32 * 100.0).clamp(0.0, 100.0);
                    (cpu.unwrap_or(0.0), used_pct, t_mb, u_mb, true)
                } else {
                    (0.0, 100.0, 0, 0, false)
                }
            } else {
                (0.0, 100.0, 0, 0, false)
            };

        let fitness_pct = if let Some(s) = score_report {
            s.fitness_pct
        } else if has_real_telemetry {
            compute_fitness_score(
                total_ram_mb,
                used_ram_mb,
                cpu_usage,
                tier.is_cloud(),
                all_clouds_dark,
                online,
            )
            .fitness_pct
        } else {
            0.0
        };

        let (app_installed, db_epoch) = if let Some(aid) = app_id {
            let st = installed_states
                .iter()
                .find(|s| s.node_id == nid && s.app_id == aid);
            let installed = st.is_some()
                || score_report
                    .map(|r| r.installed_apps.iter().any(|a| a == aid))
                    .unwrap_or(false);
            let ep = st.map(|s| s.last_synced_epoch).unwrap_or(0);
            (installed, ep)
        } else {
            let max_ep = installed_states
                .iter()
                .filter(|s| s.node_id == nid)
                .map(|s| s.last_synced_epoch)
                .max()
                .or_else(|| score_report.map(|r| r.max_db_epoch))
                .unwrap_or(0);
            (true, max_ep)
        };

        let survivor_opt_in = score_report
            .map(|s| s.survivor_opt_in)
            .unwrap_or_else(|| features.get("survivor").copied().unwrap_or(tier.is_cloud()));

        candidates.push(QuorumCandidate {
            node_id: nid,
            tier,
            arch,
            online,
            fitness_pct,
            cpu_usage_pct: cpu_usage,
            ram_used_pct,
            db_epoch,
            app_installed,
            survivor_opt_in,
        });
    }

    // Always include Hub's local self-node for cluster_leader quorum awareness using real sysinfo metrics,
    // but for Store app deployments (`app_id.is_some()`), only real connected WebSocket agents can run containers.
    // Skip adding self if an online Nexus Agent already represents this same physical host (prevents double-voting).
    let hub_id = state.config.node_name.clone();
    let hub_represented_by_agent = candidates.iter().any(|c| c.node_id == hub_id)
        || sessions.values().any(|s| {
            s.last_seen.elapsed().as_secs() < 60
                && !hub_id.is_empty()
                && s.hostname.eq_ignore_ascii_case(&hub_id)
        });
    if app_id.is_none() && !hub_represented_by_agent {
        let is_cloud_hub = !state.config.node_role.eq_ignore_ascii_case("survivor")
            && !state.config.node_role.eq_ignore_ascii_case("edge");
        let tier = NodeTier::from_hostname_and_os(&hub_id, "linux", is_cloud_hub);
        let hub_ep = if let Some(aid) = app_id {
            crate::db::latest_db_epoch_for_app(&state.db, aid).await
        } else {
            0
        };
        let (fitness_pct, cpu_usage, ram_used_pct, _total_mb, _used_mb) =
            measure_local_fitness(is_cloud_hub, all_clouds_dark);
        candidates.push(QuorumCandidate {
            node_id: hub_id,
            tier,
            arch: std::env::consts::ARCH.to_string(),
            online: true,
            fitness_pct,
            cpu_usage_pct: cpu_usage,
            ram_used_pct,
            db_epoch: hub_ep,
            app_installed: true,
            survivor_opt_in: true,
        });
    }

    (candidates, all_clouds_dark)
}

/// Runs a live score-weighted Quorum Vote across connected mesh nodes (requiring a strict majority).
pub async fn elect_leader_for_scope(
    state: &SharedState,
    scope: &str,
    preferred_candidate: Option<String>,
) -> Result<ElectionRecord, String> {
    elect_leader_for_scope_with_options(state, scope, preferred_candidate, false).await
}

/// Runs a live score-weighted Quorum Vote with optional break-glass `force_unsafe` override.
pub async fn elect_leader_for_scope_with_options(
    state: &SharedState,
    scope: &str,
    preferred_candidate: Option<String>,
    force_unsafe: bool,
) -> Result<ElectionRecord, String> {
    let app_id = scope.strip_prefix("app:");
    let thresholds: OverflowThresholds = crate::db::get_overflow_thresholds(&state.db).await;

    let (required_arch, is_core) = if let Some(aid) = app_id {
        if let Some(app) = crate::db::get_store_app(&state.db, aid).await {
            (app.supported_arches.first().cloned(), app.is_core_three)
        } else {
            (Some("x86_64".to_string()), false)
        }
    } else {
        (Some("x86_64".to_string()), true)
    };

    let (candidates, all_clouds_dark) = collect_candidates(state, app_id).await;
    let overflow_active = is_cloud_overloaded(&candidates, &thresholds);

    let chosen = if let Some(ref pref) = preferred_candidate {
        candidates
            .iter()
            .find(|c| c.node_id == *pref && c.online && c.tier != NodeTier::MobileAmbient)
            .ok_or_else(|| format!("Preferred candidate '{}' is not eligible or offline", pref))?
    } else {
        select_best_candidate(
            &candidates,
            required_arch.as_deref(),
            is_core,
            &thresholds,
        )
        .ok_or_else(|| format!("No eligible online nodes available for scope '{}'", scope))?
    };

    let term = state.quorum.current_term.fetch_add(1, Ordering::SeqCst) + 1;
    let election_id = format!("el_{}_{}", term, now_millis());

    let vote_req = QuorumVoteRequestPayload {
        election_id: election_id.clone(),
        term,
        scope: scope.to_string(),
        candidate_id: chosen.node_id.clone(),
        candidate_tier: chosen.tier,
        candidate_score: chosen.fitness_pct,
        db_epoch: chosen.db_epoch,
        all_clouds_dark,
        overflow_active,
    };

    // Broadcast QuorumVoteRequest to all online mesh sessions (PCs + Cloud + Android witnesses)
    let (vote_tx, mut vote_rx) = mpsc::channel::<QuorumVoteResponsePayload>(64);
    {
        let mut pending = state.quorum.pending_votes.write().await;
        pending.insert(election_id.clone(), vote_tx);
    }

    let req_frame = serde_json::json!({
        "frame_id": 20,
        "node_id": state.config.node_name,
        "timestamp": now_millis(),
        "msg": {
            "type": "quorum_vote_request",
            "payload": vote_req
        }
    })
    .to_string();

    let mut remote_voters = 0usize;
    {
        let sessions = state.fleet.sessions.read().await;
        for sess in sessions.values() {
            if sess.ws_tx.send(req_frame.clone()).await.is_ok() {
                remote_voters += 1;
            }
        }
    }

    // Hub itself casts deterministic evaluation vote using its real sysinfo fitness score
    let hub_known_epoch = if let Some(aid) = app_id {
        crate::db::latest_db_epoch_for_app(&state.db, aid).await
    } else {
        chosen.db_epoch
    };
    let is_cloud_hub = !state.config.node_role.eq_ignore_ascii_case("survivor")
        && !state.config.node_role.eq_ignore_ascii_case("edge");
    let (hub_fitness_score, _, _, _, _) = measure_local_fitness(is_cloud_hub, all_clouds_dark);
    let mut votes = vec![evaluate_quorum_vote(
        &vote_req,
        &state.config.node_name,
        hub_fitness_score,
        hub_known_epoch,
        term,
    )];

    // Collect remote votes within configured window so API calls never hang
    if remote_voters > 0 {
        let deadline = tokio::time::Instant::now() + Duration::from_millis(vote_timeout_ms());
        while votes.len() <= remote_voters {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            match tokio::time::timeout(remaining, vote_rx.recv()).await {
                Ok(Some(v)) => votes.push(v),
                _ => break,
            }
        }
    }

    {
        let mut pending = state.quorum.pending_votes.write().await;
        pending.remove(&election_id);
    }

    let votes_for = votes.iter().filter(|v| v.granted).count();
    let votes_against = votes.len().saturating_sub(votes_for);
    let quorum_needed = (votes.len() / 2) + 1;
    let ttl = lease_ttl_secs();
    let local_won = if votes_for >= quorum_needed {
        true
    } else if force_unsafe {
        warn!(
            "BREAK-GLASS force_unsafe enabled for election {} ('{}'): overriding failed quorum ({}/{})",
            election_id, scope, votes_for, votes.len()
        );
        true
    } else {
        false
    };

    // Optional external 3rd-cloud witness (Cloudflare Worker + Durable Object).
    // When QUORUM_WITNESS_URL + QUORUM_WITNESS_TOKEN are set, the witness must grant
    // the lease before this node can promote (1 vote per cloud: Oracle + GCP + Cloudflare).
    let won = if local_won && !force_unsafe {
        match acquire_external_witness_lease(scope, &chosen.node_id, term, chosen.db_epoch, ttl).await {
            WitnessOutcome::NotConfigured => true,
            WitnessOutcome::Granted => true,
            WitnessOutcome::Denied(reason) => {
                // If our term fell behind the witness (e.g. after restoring an older SQLite backup),
                // fast-forward immediately so the next election succeeds instead of creeping by +1.
                if let Some(pos) = reason.find("stale_term:") {
                    let tail = &reason[pos + "stale_term:".len()..];
                    if let Some((_, remote_str)) = tail.split_once('<') {
                        let digits: String = remote_str
                            .chars()
                            .take_while(|c| c.is_ascii_digit())
                            .collect();
                        if let Ok(remote_term) = digits.parse::<u64>() {
                            state.quorum.current_term.fetch_max(remote_term, Ordering::SeqCst);
                            warn!(
                                "Fast-forwarded quorum term to witness term {} after stale_term denial",
                                remote_term
                            );
                        }
                    }
                }
                warn!(
                    "External witness denied lease for election {} ('{}', candidate='{}'): {}",
                    election_id, scope, chosen.node_id, reason
                );
                false
            }
        }
    } else {
        local_won
    };

    let winner_id = if won {
        Some(chosen.node_id.clone())
    } else {
        warn!(
            "Quorum election {} for '{}' failed ({}/{} granted)",
            election_id, scope, votes_for, votes.len()
        );
        None
    };

    if let Some(ref leader_id) = winner_id {
        let expires_at_unix = now_secs() + ttl;
        let lease = LeaderLeaseNoticePayload {
            term,
            scope: scope.to_string(),
            leader_id: leader_id.clone(),
            leader_tier: chosen.tier,
            score: chosen.fitness_pct,
            db_epoch: chosen.db_epoch,
            lease_ttl_secs: ttl,
            expires_at_unix,
            all_clouds_dark,
        };
        persist_lease(state, &lease).await;

        if let Some(aid) = app_id {
            let conn = state.db.lock().await;
            let _ = conn.execute(
                "UPDATE node_installed_apps SET is_active_writer = CASE WHEN node_id = ?1 THEN 1 ELSE 0 END WHERE app_id = ?2",
                rusqlite::params![leader_id, aid],
            );
        }

        let notice_frame = serde_json::json!({
            "frame_id": 21,
            "node_id": state.config.node_name,
            "timestamp": now_millis(),
            "msg": {
                "type": "leader_lease_notice",
                "payload": lease
            }
        })
        .to_string();

        let sessions = state.fleet.sessions.read().await;
        for sess in sessions.values() {
            let _ = sess.ws_tx.send(notice_frame.clone()).await;
        }
        info!(
            "Quorum Election Won: scope='{}' leader='{}' term={} score={:.1} ({}/{} votes)",
            scope, leader_id, term, chosen.fitness_pct, votes_for, votes.len()
        );
    }

    let record = ElectionRecord {
        election_id,
        scope: scope.to_string(),
        term,
        candidate_id: chosen.node_id.clone(),
        winner_id,
        votes_for,
        votes_against,
        total_voters: votes.len(),
        all_clouds_dark,
        overflow_active,
        votes,
        decided_at: now_secs(),
    };

    {
        let mut history = state.quorum.recent_elections.write().await;
        history.insert(0, record.clone());
        history.truncate(25);
    }

    Ok(record)
}

enum WitnessOutcome {
    NotConfigured,
    Granted,
    Denied(String),
}

/// Calls the optional Cloudflare Worker + Durable Object witness (`QUORUM_WITNESS_URL` +
/// `QUORUM_WITNESS_TOKEN`) to acquire an atomic lease across independent cloud failure domains.
async fn acquire_external_witness_lease(
    scope: &str,
    node_id: &str,
    term: u64,
    db_epoch: u64,
    ttl_secs: u64,
) -> WitnessOutcome {
    let url = match std::env::var("QUORUM_WITNESS_URL") {
        Ok(u) if !u.trim().is_empty() => u.trim().trim_end_matches('/').to_string(),
        _ => return WitnessOutcome::NotConfigured,
    };
    let token = match std::env::var("QUORUM_WITNESS_TOKEN") {
        Ok(t) if !t.trim().is_empty() => t.trim().to_string(),
        _ => return WitnessOutcome::Denied("QUORUM_WITNESS_TOKEN missing".into()),
    };
    let provider = std::env::var("CLOUD_PROVIDER")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "unknown".into());

    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()
    {
        Ok(c) => c,
        Err(e) => return WitnessOutcome::Denied(format!("http_client_error: {e}")),
    };

    let endpoint = format!("{url}/lease/acquire?scope={scope}");
    let body = serde_json::json!({
        "scope": scope,
        "node_id": node_id,
        "provider": provider,
        "term": term,
        "db_epoch": db_epoch,
        "ttl_secs": ttl_secs,
    });

    match client.post(&endpoint).bearer_auth(&token).json(&body).send().await {
        Ok(resp) if resp.status().is_success() => WitnessOutcome::Granted,
        Ok(resp) => {
            let st = resp.status();
            let text = resp.text().await.unwrap_or_default();
            let snippet: String = text.chars().take(120).collect();
            WitnessOutcome::Denied(format!("HTTP {st}: {snippet}"))
        }
        Err(e) => WitnessOutcome::Denied(format!("unreachable: {e}")),
    }
}

async fn persist_lease(state: &SharedState, lease: &LeaderLeaseNoticePayload) {
    let previous_leader = {
        let mut map = state.quorum.leases.write().await;
        let prev = map.get(&lease.scope).map(|l| l.leader_id.clone());
        map.insert(lease.scope.clone(), lease.clone());
        prev
    };

    let tier_str = match lease.leader_tier {
        NodeTier::CloudPeer => "cloud_peer",
        NodeTier::CloudPrimary => "cloud_primary",
        NodeTier::CloudStandby => "cloud_standby",
        NodeTier::CloudQuorum => "cloud_quorum",
        NodeTier::EdgeWorkstation => "edge_workstation",
        NodeTier::MobileAmbient => "mobile_ambient",
    };

    let ttl_expr = format!("+{} seconds", lease.lease_ttl_secs.max(15));
    let conn = state.db.lock().await;
    let _ = conn.execute(
        r#"
        INSERT INTO quorum_leases (scope, leader_node_id, leader_tier, term, db_epoch, score, all_clouds_dark, expires_at, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, datetime('now', ?8), CURRENT_TIMESTAMP)
        ON CONFLICT(scope) DO UPDATE SET
            leader_node_id = excluded.leader_node_id,
            leader_tier = excluded.leader_tier,
            term = excluded.term,
            db_epoch = excluded.db_epoch,
            score = excluded.score,
            all_clouds_dark = excluded.all_clouds_dark,
            expires_at = excluded.expires_at,
            updated_at = CURRENT_TIMESTAMP
        "#,
        rusqlite::params![
            lease.scope,
            lease.leader_id,
            tier_str,
            lease.term as i64,
            lease.db_epoch as i64,
            lease.score as f64,
            if lease.all_clouds_dark { 1i64 } else { 0i64 },
            ttl_expr
        ],
    );
    drop(conn);

    // Mirror lease to self-hosted sqld so every equal peer sees the same leader & term immediately.
    if crate::turso::is_configured() {
        let sql = r#"
            INSERT INTO quorum_leases (scope, leader_node_id, leader_tier, term, db_epoch, score, all_clouds_dark, expires_at, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, datetime('now', ?8), CURRENT_TIMESTAMP)
            ON CONFLICT(scope) DO UPDATE SET
                leader_node_id = excluded.leader_node_id,
                leader_tier = excluded.leader_tier,
                term = excluded.term,
                db_epoch = excluded.db_epoch,
                score = excluded.score,
                all_clouds_dark = excluded.all_clouds_dark,
                expires_at = excluded.expires_at,
                updated_at = CURRENT_TIMESTAMP
        "#;
        let _ = crate::turso::execute(
            sql,
            vec![
                crate::turso::arg_text(&lease.scope),
                crate::turso::arg_text(&lease.leader_id),
                crate::turso::arg_text(tier_str),
                serde_json::json!({ "type": "integer", "value": lease.term.to_string() }),
                serde_json::json!({ "type": "integer", "value": lease.db_epoch.to_string() }),
                serde_json::json!({ "type": "float", "value": lease.score }),
                serde_json::json!({ "type": "integer", "value": if lease.all_clouds_dark { "1" } else { "0" } }),
                crate::turso::arg_text(&ttl_expr),
            ],
        )
        .await;
    }

    // Trigger dynamic sqld + Stalwart Mail promotion/demotion hooks when cluster leadership changes.
    if lease.scope == "cluster_leader" && previous_leader.as_deref() != Some(lease.leader_id.as_str()) {
        let is_self_leader = lease.leader_id == state.config.node_name;
        let db_hook = if is_self_leader {
            std::env::var("DB_PROMOTE_CMD").ok()
        } else {
            std::env::var("DB_DEMOTE_CMD").ok()
        };
        let mail_hook = if is_self_leader {
            std::env::var("MAIL_PROMOTE_CMD").ok()
        } else {
            std::env::var("MAIL_DEMOTE_CMD").ok()
        };

        for (label, hook_opt) in [("db", db_hook), ("mail", mail_hook)] {
            if let Some(cmd_str) = hook_opt.filter(|s| !s.trim().is_empty()) {
                let leader_id = lease.leader_id.clone();
                let term = lease.term;
                tokio::spawn(async move {
                    info!(
                        "Running quorum {label} hook (leader='{leader_id}', term={term}): {cmd_str}"
                    );
                    let status = tokio::process::Command::new("sh")
                        .arg("-c")
                        .arg(&cmd_str)
                        .env("QUORUM_LEADER_ID", &leader_id)
                        .env("QUORUM_TERM", term.to_string())
                        .status()
                        .await;
                    match status {
                        Ok(s) if s.success() => info!("Quorum {label} hook succeeded"),
                        Ok(s) => warn!("Quorum {label} hook exited with {s}"),
                        Err(e) => warn!("Quorum {label} hook failed to spawn: {e}"),
                    }
                });
            }
        }
    }
}

/// Periodic background watcher: re-elects `cluster_leader` whenever the active lease expires or disconnects.
pub fn start_quorum_monitor(state: SharedState) {
    tokio::spawn(async move {
        // Give peer WebSocket agents a moment to connect before the first election tick.
        tokio::time::sleep(Duration::from_secs(10)).await;
        let mut interval = tokio::time::interval(Duration::from_secs(poll_interval_secs()));
        loop {
            interval.tick().await;
            let (need_election, renew_lease) = {
                let leases = state.quorum.leases.read().await;
                match leases.get("cluster_leader") {
                    None => (true, None),
                    Some(lease) => {
                        if !is_lease_valid(lease) {
                            (true, None)
                        } else if lease.leader_id == state.config.node_name {
                            // Renew local leader lease + external witness before expiry (same term, no flapping)
                            let remaining = lease.expires_at_unix.saturating_sub(now_secs());
                            let ttl = lease_ttl_secs();
                            if remaining <= ttl / 2 {
                                (false, Some(lease.clone()))
                            } else {
                                (false, None)
                            }
                        } else {
                            let sessions = state.fleet.sessions.read().await;
                            let stale = match sessions.get(&lease.leader_id) {
                                Some(sess) => sess.last_seen.elapsed().as_secs() > lease.lease_ttl_secs,
                                None => true,
                            };
                            (stale, None)
                        }
                    }
                }
            };

            if let Some(mut lease) = renew_lease {
                let ttl = lease_ttl_secs();
                match acquire_external_witness_lease(
                    "cluster_leader",
                    &lease.leader_id,
                    lease.term,
                    lease.db_epoch,
                    ttl,
                )
                .await
                {
                    WitnessOutcome::NotConfigured | WitnessOutcome::Granted => {
                        lease.lease_ttl_secs = ttl;
                        lease.expires_at_unix = now_secs() + ttl;
                        persist_lease(&state, &lease).await;
                    }
                    WitnessOutcome::Denied(reason) => {
                        warn!(
                            "External witness denied lease renewal for '{}' (term={}): {}",
                            lease.leader_id, lease.term, reason
                        );
                    }
                }
            } else if need_election {
                let _ = elect_leader_for_scope(&state, "cluster_leader", None).await;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crate::db;
    use crate::routes::mesh_api::{ActiveSession, FleetHubState};
    use nexus_protocol::{EdgeOverflowPolicy, MeshEnvelope, MeshMessage};
    use std::sync::Arc;

    fn temp_test_state(node_name: &str, node_role: &str) -> SharedState {
        let nanos = now_millis();
        let base_dir = std::env::temp_dir().join(format!("nexus_failover_emu_{}_{}", node_name, nanos));
        std::fs::create_dir_all(&base_dir).unwrap();
        let db_path = base_dir.join("hub.db");
        let snap_dir = base_dir.join("snapshots");
        std::fs::create_dir_all(&snap_dir).unwrap();

        let cfg = AppConfig {
            port: 0,
            db_path: db_path.clone(),
            static_dir: base_dir.join("dist"),
            public_dir: base_dir.join("public"),
            admin_pin: "2004".into(),
            jwt_secret: "cluster-shared-jwt-secret-test".into(),
            mesh_bootstrap_token: "boot-tok".into(),
            snapshot_dir: snap_dir,
            smtp_host: "127.0.0.1".into(),
            smtp_port: 2525,
            smtp_user: String::new(),
            smtp_pass: String::new(),
            smtp_tls: "none".into(),
            sender_name: "Test".into(),
            sender_email: "test@faizal.uk".into(),
            auth_sender_email: "nexus-auth@faizal.uk".into(),
            resend_api_key: "re_test_key".into(),
            node_role: node_role.into(),
            node_name: node_name.into(),
            peer_endpoints: vec![],
            bootstrap_hub_url: String::new(),
        };

        let db = db::open_database(&db_path).unwrap();
        let jwt_secret = cfg.jwt_secret.as_bytes().to_vec();

        Arc::new(crate::state::AppStateInner {
            config: cfg,
            db,
            fleet: Arc::new(FleetHubState::new()),
            quorum: Arc::new(QuorumState::new()),
            jwt_secret,
        })
    }

    /// Spawns an emulated live node responder that receives `QuorumVoteRequest` and
    /// `LeaderLeaseNotice` frames over its WebSocket channel, casting real `evaluate_quorum_vote` votes.
    async fn spawn_emulated_node(
        state: &SharedState,
        node_id: &str,
        os: &str,
        tier: NodeTier,
        fitness_pct: f32,
        cpu_pct: f32,
        ram_pct: f32,
        db_epoch: u64,
        installed_apps: Vec<String>,
        survivor_opt_in: bool,
    ) -> tokio::sync::broadcast::Sender<()> {
        let (ws_tx, mut ws_rx) = mpsc::channel::<String>(32);
        let (stop_tx, _) = tokio::sync::broadcast::channel::<()>(1);
        let mut stop_rx = stop_tx.subscribe();

        let session = ActiveSession {
            node_id: node_id.into(),
            hostname: node_id.into(),
            os: os.into(),
            os_version: "24.04".into(),
            arch: if tier == NodeTier::MobileAmbient {
                "aarch64".into()
            } else {
                "x86_64".into()
            },
            agent_version: "2.0.0".into(),
            features: HashMap::from([("survivor".into(), survivor_opt_in)]),
            last_seen: std::time::Instant::now(),
            models: vec![],
            latest_telemetry: Some(serde_json::json!({
                "cpu": { "usage_pct": cpu_pct },
                "memory": {
                    "total_bytes": 8_000_000_000u64,
                    "used_bytes": ((ram_pct as f64 / 100.0) * 8_000_000_000.0) as u64
                }
            })),
            ws_tx,
            pending_commands: Arc::new(RwLock::new(HashMap::new())),
            active_ai_streams: Arc::new(RwLock::new(HashMap::new())),
            authenticated: true,
        };

        let report = NodeScoreReportPayload {
            node_id: node_id.into(),
            term: 1,
            fitness_pct,
            tier,
            arch: if tier == NodeTier::MobileAmbient {
                "aarch64".into()
            } else {
                "x86_64".into()
            },
            installed_apps: installed_apps.clone(),
            active_leases: vec![],
            max_db_epoch: db_epoch,
            all_clouds_dark: false,
            survivor_opt_in,
        };

        let st = state.clone();
        let nid = node_id.to_string();
        tokio::spawn(async move {
            let mut local_term = 1u64;
            loop {
                tokio::select! {
                    _ = stop_rx.recv() => break,
                    maybe_msg = ws_rx.recv() => {
                        let Some(raw) = maybe_msg else { break; };
                        if let Ok(env) = serde_json::from_str::<MeshEnvelope>(&raw) {
                            match env.msg {
                                MeshMessage::QuorumVoteRequest(req) => {
                                    let resp = evaluate_quorum_vote(&req, &nid, fitness_pct, db_epoch, local_term);
                                    if req.term > local_term { local_term = req.term; }
                                    let pending = st.quorum.pending_votes.read().await;
                                    if let Some(tx) = pending.get(&resp.election_id) {
                                        let _ = tx.send(resp).await;
                                    }
                                }
                                MeshMessage::LeaderLeaseNotice(lease) => {
                                    if lease.term > local_term { local_term = lease.term; }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        });

        let state_ref = state.clone();
        let nid_owned = node_id.to_string();
        state_ref.fleet.sessions.write().await.insert(nid_owned.clone(), session);
        state_ref.quorum.node_scores.write().await.insert(nid_owned.clone(), report);
        for app in installed_apps {
            db::upsert_node_installed_app(
                &state_ref.db,
                &nid_owned,
                &nexus_protocol::AppStatusReportPayload {
                    app_id: app,
                    installed_version: "2.0.0".into(),
                    state: "installed".into(),
                    container_id: None,
                    db_epoch,
                    db_sha256: None,
                    healthy: true,
                    message: None,
                },
            )
            .await;
        }

        stop_tx
    }

    #[tokio::test]
    async fn emulate_multi_node_failures_overflow_split_brain_and_recovery() {
        let state = temp_test_state("my-mac", "primary");

        // 1. Connect healthy fleet: 3 Cloud nodes + 1 Home PC (potato-pro) + 1 Android witness (pixel-9)
        let stop_mymac = spawn_emulated_node(
            &state, "my-mac", "linux", NodeTier::CloudPrimary, 94.0, 14.0, 38.0, 12,
            vec!["personal-site-rust".into(), "macos-server".into(), "stalwart-mail".into()], true,
        ).await;
        let _stop_cos = spawn_emulated_node(
            &state, "container-of-souls", "linux", NodeTier::CloudStandby, 89.0, 18.0, 42.0, 12,
            vec!["personal-site-rust".into(), "macos-server".into(), "stalwart-mail".into()], true,
        ).await;
        let _stop_pro = spawn_emulated_node(
            &state, "prometheus", "linux", NodeTier::CloudQuorum, 83.0, 22.0, 45.0, 7, // lagging epoch!
            vec!["personal-site-rust".into()], true,
        ).await;
        let _stop_potato = spawn_emulated_node(
            &state, "potato-pro", "windows", NodeTier::EdgeWorkstation, 67.2, 8.0, 24.0, 12,
            vec!["personal-site-rust".into(), "macos-server".into()], true,
        ).await;
        let _stop_phone = spawn_emulated_node(
            &state, "pixel-9", "android", NodeTier::MobileAmbient, 15.0, 12.0, 50.0, 0,
            vec![], false,
        ).await;

        // Scenario A: Healthy baseline -> my-mac (CloudPrimary) wins with majority witness votes
        let rec_a = elect_leader_for_scope(&state, "cluster_leader", None).await.unwrap();
        assert_eq!(rec_a.winner_id.as_deref(), Some("my-mac"));
        assert!(!rec_a.all_clouds_dark);
        assert!(rec_a.total_voters >= 4, "expected all live peers + phone witness to vote");

        // Scenario B: Simulate my-mac hardware failure (disconnect WebSocket & remove session + move hub view to cos)
        let _ = stop_mymac.send(());
        let cos_state = temp_test_state("container-of-souls", "standby");
        let _c1 = spawn_emulated_node(
            &cos_state, "container-of-souls", "linux", NodeTier::CloudStandby, 89.0, 18.0, 42.0, 12,
            vec!["personal-site-rust".into(), "macos-server".into()], true,
        ).await;
        let _c2 = spawn_emulated_node(
            &cos_state, "prometheus", "linux", NodeTier::CloudQuorum, 83.0, 22.0, 45.0, 7,
            vec!["personal-site-rust".into()], true,
        ).await;
        let _c3 = spawn_emulated_node(
            &cos_state, "potato-pro", "windows", NodeTier::EdgeWorkstation, 67.2, 8.0, 24.0, 12,
            vec!["personal-site-rust".into(), "macos-server".into()], true,
        ).await;
        let _c4 = spawn_emulated_node(
            &cos_state, "pixel-9", "android", NodeTier::MobileAmbient, 15.0, 12.0, 50.0, 0,
            vec![], false,
        ).await;

        let rec_b = elect_leader_for_scope(&cos_state, "cluster_leader", None).await.unwrap();
        assert_eq!(rec_b.winner_id.as_deref(), Some("container-of-souls"));
        assert!(!rec_b.all_clouds_dark);

        // Scenario C: Split-brain stale-epoch guard — lagging prometheus (epoch 7) challenges epoch 12 voter
        let stale_req = QuorumVoteRequestPayload {
            election_id: "stale_probe".into(),
            term: 99,
            scope: "app:personal-site-rust".into(),
            candidate_id: "prometheus".into(),
            candidate_tier: NodeTier::CloudQuorum,
            candidate_score: 99.0,
            db_epoch: 7,
            all_clouds_dark: false,
            overflow_active: false,
        };
        let reject_resp = evaluate_quorum_vote(&stale_req, "potato-pro", 67.2, 12, 1);
        assert!(!reject_resp.granted);
        assert!(reject_resp.reason.unwrap_or_default().contains("stale_db_epoch"));

        // Scenario D: Cloud CPU/RAM overload under OutageOnly vs ThresholdOverflow
        {
            let mut sessions = cos_state.fleet.sessions.write().await;
            for cid in ["container-of-souls", "prometheus"] {
                if let Some(s) = sessions.get_mut(cid) {
                    s.latest_telemetry = Some(serde_json::json!({
                        "cpu": { "usage_pct": 93.0 },
                        "memory": { "total_bytes": 1_000_000_000u64, "used_bytes": 910_000_000u64 }
                    }));
                }
            }
            let mut scores = cos_state.quorum.node_scores.write().await;
            if let Some(sc) = scores.get_mut("container-of-souls") { sc.fitness_pct = 18.0; }
            if let Some(sc) = scores.get_mut("prometheus") { sc.fitness_pct = 15.0; }
        }
        // Under default OutageOnly policy, potato-pro stays standby (does NOT take Core-3 while cloud is alive)
        let rec_d1 = elect_leader_for_scope(&cos_state, "cluster_leader", None).await.unwrap();
        assert_ne!(rec_d1.winner_id.as_deref(), Some("potato-pro"));
        assert!(!rec_d1.overflow_active);

        // Admin toggles policy to ThresholdOverflow -> potato-pro absorbs peak overflow immediately!
        db::set_overflow_thresholds(
            &cos_state.db,
            &OverflowThresholds {
                policy: EdgeOverflowPolicy::ThresholdOverflow,
                cpu_threshold_pct: 85.0,
                ram_threshold_pct: 85.0,
                fitness_floor_pct: 45.0,
            },
        )
        .await
        .unwrap();
        let rec_d2 = elect_leader_for_scope(&cos_state, "cluster_leader", None).await.unwrap();
        assert!(rec_d2.overflow_active);
        assert_eq!(rec_d2.winner_id.as_deref(), Some("potato-pro"));

        // Scenario E: Total 3-Cloud Blackout (all cloud nodes dark under strict OutageOnly)
        let edge_state = temp_test_state("potato-pro", "survivor");
        let _e1 = spawn_emulated_node(
            &edge_state, "potato-pro", "windows", NodeTier::EdgeWorkstation, 95.0, 9.0, 22.0, 12,
            vec!["personal-site-rust".into(), "macos-server".into(), "stalwart-mail".into()], true,
        ).await;
        let _e2 = spawn_emulated_node(
            &edge_state, "pixel-9", "android", NodeTier::MobileAmbient, 15.0, 10.0, 45.0, 0,
            vec![], false,
        ).await;
        let rec_e = elect_leader_for_scope(&edge_state, "app:macos-server", None).await.unwrap();
        assert!(rec_e.all_clouds_dark);
        assert_eq!(rec_e.winner_id.as_deref(), Some("potato-pro"));

        // Scenario F: CI/CD Store Rollout queues offline nodes & dispatches live to online nodes
        let mut live_rx = {
            let (tx, rx) = mpsc::channel::<String>(8);
            let mut sessions = cos_state.fleet.sessions.write().await;
            if let Some(s) = sessions.get_mut("container-of-souls") {
                s.ws_tx = tx;
            }
            rx
        };
        let app = db::get_store_app(&cos_state.db, "macos-server").await.unwrap();
        let dispatched_cos = crate::routes::store_api::dispatch_install_to_node(&cos_state, &app, "container-of-souls", true)
            .await
            .unwrap();
        assert!(dispatched_cos);
        let pushed_frame = live_rx.try_recv().expect("online node receives AppInstall immediately");
        assert!(pushed_frame.contains("JWT_SECRET"), "authed Core-3 node receives JWT continuity secret");

        let dispatched_offline = crate::routes::store_api::dispatch_install_to_node(&cos_state, &app, "offline-gaming-pc", true)
            .await
            .unwrap();
        assert!(!dispatched_offline, "offline node must queue install cleanly instead of failing");
        let pending = db::list_node_app_states(&cos_state.db).await;
        assert!(pending.iter().any(|s| s.node_id == "offline-gaming-pc" && s.container_status == "queued"));
    }

    #[tokio::test]
    async fn expired_lease_is_rejected() {
        let state = temp_test_state("node-a", "peer");
        let expired = LeaderLeaseNoticePayload {
            term: 5,
            scope: "cluster_leader".into(),
            leader_id: "node-a".into(),
            leader_tier: NodeTier::CloudPeer,
            score: 80.0,
            db_epoch: 1,
            lease_ttl_secs: 45,
            expires_at_unix: now_secs().saturating_sub(10),
            all_clouds_dark: false,
        };
        assert!(!is_lease_valid(&expired));
        {
            let mut leases = state.quorum.leases.write().await;
            leases.insert("cluster_leader".into(), expired);
        }
        assert!(active_leader(&state, "cluster_leader").await.is_none());
        assert!(!is_local_leader(&state, "cluster_leader").await);
    }

    #[tokio::test]
    async fn singleton_job_claim_allows_only_one_winner() {
        let state = temp_test_state("node-a", "peer");
        let w1 = db::try_claim_singleton_job(&state.db, "daily_health_digest", "2026-12-25", "node-a", 3).await;
        let w2 = db::try_claim_singleton_job(&state.db, "daily_health_digest", "2026-12-25", "node-b", 3).await;
        let w3 = db::try_claim_singleton_job(&state.db, "daily_health_digest", "2026-12-25", "node-c", 4).await;
        let winners = [w1, w2, w3].into_iter().filter(|b| *b).count();
        assert_eq!(winners, 1, "exactly one node may claim the daily digest per date");
        // Next day is independently claimable
        assert!(db::try_claim_singleton_job(&state.db, "daily_health_digest", "2026-12-26", "node-b", 5).await);
    }
}

