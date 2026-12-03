use crate::config::AgentConfig;
use crate::modules::{fitness::FitnessScore, store_runner};
use nexus_protocol::{
    evaluate_quorum_vote, LeaderLeaseNoticePayload, NodeScoreReportPayload, NodeTier,
    QuorumVoteRequestPayload, QuorumVoteResponsePayload,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static CURRENT_TERM: AtomicU64 = AtomicU64::new(1);
static ACTIVE_CLUSTER_LEADER: OnceLock<Mutex<Option<LeaderLeaseNoticePayload>>> = OnceLock::new();

fn leader_slot() -> &'static Mutex<Option<LeaderLeaseNoticePayload>> {
    ACTIVE_CLUSTER_LEADER.get_or_init(|| Mutex::new(None))
}

pub fn current_leader_snapshot() -> Option<LeaderLeaseNoticePayload> {
    leader_slot().lock().ok().and_then(|g| g.clone())
}

pub fn update_leader_lease(notice: LeaderLeaseNoticePayload) {
    CURRENT_TERM.store(notice.term.max(CURRENT_TERM.load(Ordering::Relaxed)), Ordering::Relaxed);
    if let Ok(mut guard) = leader_slot().lock() {
        *guard = Some(notice);
    }
}

pub fn build_local_score_report(
    config: &AgentConfig,
    cpu_usage_pct: f32,
    total_ram_mb: u64,
    used_ram_mb: u64,
    all_clouds_dark: bool,
    survivor_opt_in: bool,
) -> NodeScoreReportPayload {
    let is_cloud = FitnessScore::detect_is_cloud();
    let score = FitnessScore::calculate(
        total_ram_mb,
        used_ram_mb,
        cpu_usage_pct,
        is_cloud,
        all_clouds_dark,
        true,
    );
    let tier = NodeTier::from_hostname_and_os(&config.hostname, &config.os, is_cloud);
    let installed: Vec<String> = store_runner::load_registry().keys().cloned().collect();
    let max_epoch = store_runner::max_local_db_epoch();

    let mut active_leases = Vec::new();
    if let Some(l) = current_leader_snapshot() {
        if l.leader_id == config.node_id {
            active_leases.push(l.scope);
        }
    }

    NodeScoreReportPayload {
        node_id: config.node_id.clone(),
        term: CURRENT_TERM.load(Ordering::Relaxed),
        fitness_pct: score.fitness_pct,
        tier,
        arch: store_runner::normalize_arch(&config.arch).to_string(),
        installed_apps: installed,
        active_leases,
        max_db_epoch: max_epoch,
        all_clouds_dark,
        survivor_opt_in,
    }
}

pub fn handle_vote_request(
    req: &QuorumVoteRequestPayload,
    config: &AgentConfig,
    local_fitness_pct: f32,
) -> QuorumVoteResponsePayload {
    let term = CURRENT_TERM.load(Ordering::Relaxed);
    if req.term > term {
        CURRENT_TERM.store(req.term, Ordering::Relaxed);
    }
    let known_epoch = if let Some(app_id) = req.scope.strip_prefix("app:") {
        store_runner::load_registry()
            .get(app_id)
            .map(|r| r.db_epoch)
            .unwrap_or(0)
    } else {
        store_runner::max_local_db_epoch()
    };
    evaluate_quorum_vote(req, &config.node_id, local_fitness_pct, known_epoch, term)
}
