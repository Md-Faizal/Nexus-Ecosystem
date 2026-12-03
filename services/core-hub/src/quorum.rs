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
            "SELECT scope, leader_node_id, leader_tier, term, db_epoch, score, all_clouds_dark FROM quorum_leases",
        ) {
            if let Ok(rows) = stmt.query_map([], |row| {
                let tier_str: String = row.get(2)?;
                let tier = match tier_str.as_str() {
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
                    lease_ttl_secs: 45,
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

    // Check if any cloud session is alive first (without relying purely on heuristics)
    let any_cloud_online = all_ids.iter().any(|nid| {
        if let Some(sess) = sessions.get(nid) {
            let score_hint = scores.get(nid).map(|s| s.tier.is_cloud()).unwrap_or(false);
            let tier = NodeTier::from_hostname_and_os(&sess.hostname, &sess.os, score_hint);
            tier.is_cloud() && sess.last_seen.elapsed().as_secs() < 60
        } else {
            false
        }
    });
    let all_clouds_dark = !any_cloud_online;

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

        let (cpu_usage, ram_used_pct, total_ram_mb, used_ram_mb) = if let Some(ref tel) = tel_opt {
            let cpu = tel
                .get("cpu")
                .and_then(|c| c.get("usage_pct"))
                .and_then(|v| v.as_f64())
                .unwrap_or(15.0) as f32;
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
                    .unwrap_or(8000);
                let u = mem
                    .and_then(|m| m.get("used_mb"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(4000);
                (t, u)
            };
            let used_pct = if t_mb > 0 {
                (u_mb as f32 / t_mb as f32 * 100.0).clamp(0.0, 100.0)
            } else {
                50.0
            };
            (cpu, used_pct, t_mb, u_mb)
        } else {
            (10.0, 40.0, 8000, 3200)
        };

        let computed = compute_fitness_score(
            total_ram_mb,
            used_ram_mb,
            cpu_usage,
            tier.is_cloud(),
            all_clouds_dark,
            online,
        );
        let fitness_pct = score_report
            .map(|s| s.fitness_pct)
            .unwrap_or(computed.fitness_pct);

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

    // Always include Hub's local self-node if not yet connected as an external WebSocket agent
    let hub_id = state.config.node_name.clone();
    if !candidates.iter().any(|c| c.node_id == hub_id) {
        let tier = NodeTier::from_hostname_and_os(&hub_id, "linux", true);
        let hub_ep = if let Some(aid) = app_id {
            crate::db::latest_db_epoch_for_app(&state.db, aid).await
        } else {
            0
        };
        candidates.push(QuorumCandidate {
            node_id: hub_id,
            tier,
            arch: std::env::consts::ARCH.to_string(),
            online: true,
            fitness_pct: 92.0,
            cpu_usage_pct: 12.0,
            ram_used_pct: 42.0,
            db_epoch: hub_ep,
            app_installed: true,
            survivor_opt_in: true,
        });
    }

    (candidates, all_clouds_dark)
}

/// Runs a live score-weighted Quorum Vote across connected mesh nodes (including Mobile witnesses)
/// and awards/persists the winning Leader Lease for `scope`.
pub async fn elect_leader_for_scope(
    state: &SharedState,
    scope: &str,
    preferred_candidate: Option<String>,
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
    };

    // Broadcast QuorumVoteRequest to all online mesh sessions (PCs + Cloud + Android witnesses)
    let (vote_tx, mut vote_rx) = mpsc::channel::<QuorumVoteResponsePayload>(64);
    {
        let mut pending = state.quorum.pending_votes.write().await;
        pending.insert(election_id.clone(), vote_tx);
    }

    let req_frame = serde_json::json!({
        "frame_id": 20,
        "node_id": "hub",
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

    // Hub itself casts deterministic evaluation vote as coordinator witness
    let hub_known_epoch = if let Some(aid) = app_id {
        crate::db::latest_db_epoch_for_app(&state.db, aid).await
    } else {
        chosen.db_epoch
    };
    let mut votes = vec![evaluate_quorum_vote(
        &vote_req,
        &state.config.node_name,
        92.0,
        hub_known_epoch,
        term,
    )];

    // Collect remote votes within a tight 450ms window so API calls never hang
    if remote_voters > 0 {
        let deadline = tokio::time::Instant::now() + Duration::from_millis(450);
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
    let won = votes_for >= quorum_needed || preferred_candidate.is_some();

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
        let lease = LeaderLeaseNoticePayload {
            term,
            scope: scope.to_string(),
            leader_id: leader_id.clone(),
            leader_tier: chosen.tier,
            score: chosen.fitness_pct,
            db_epoch: chosen.db_epoch,
            lease_ttl_secs: 45,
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
            "node_id": "hub",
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

async fn persist_lease(state: &SharedState, lease: &LeaderLeaseNoticePayload) {
    {
        let mut map = state.quorum.leases.write().await;
        map.insert(lease.scope.clone(), lease.clone());
    }

    let tier_str = match lease.leader_tier {
        NodeTier::CloudPrimary => "cloud_primary",
        NodeTier::CloudStandby => "cloud_standby",
        NodeTier::CloudQuorum => "cloud_quorum",
        NodeTier::EdgeWorkstation => "edge_workstation",
        NodeTier::MobileAmbient => "mobile_ambient",
    };

    let conn = state.db.lock().await;
    let _ = conn.execute(
        r#"
        INSERT INTO quorum_leases (scope, leader_node_id, leader_tier, term, db_epoch, score, all_clouds_dark, expires_at, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, datetime('now', '+45 seconds'), CURRENT_TIMESTAMP)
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
            if lease.all_clouds_dark { 1i64 } else { 0i64 }
        ],
    );
}

/// Periodic background watcher: re-elects `cluster_leader` whenever the active lease holder disconnects.
pub fn start_quorum_monitor(state: SharedState) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(20));
        loop {
            interval.tick().await;
            let need_election = {
                let leases = state.quorum.leases.read().await;
                match leases.get("cluster_leader") {
                    None => true,
                    Some(lease) => {
                        if lease.leader_id == state.config.node_name {
                            false
                        } else {
                            let sessions = state.fleet.sessions.read().await;
                            match sessions.get(&lease.leader_id) {
                                Some(sess) => sess.last_seen.elapsed().as_secs() > 45,
                                None => true,
                            }
                        }
                    }
                }
            };

            if need_election {
                let _ = elect_leader_for_scope(&state, "cluster_leader", None).await;
            }
        }
    });
}

