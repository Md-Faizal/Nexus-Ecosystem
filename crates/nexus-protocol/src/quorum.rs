use serde::{Deserialize, Serialize};

/// Infrastructure tier used for deterministic fitness weighting and quorum tie-breaking.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum NodeTier {
    CloudPrimary,    // e.g. my-mac
    CloudStandby,    // e.g. container-of-souls (cos)
    CloudQuorum,     // e.g. prometheus (pro)
    #[default]
    EdgeWorkstation, // e.g. potato-pro, LocalPC2
    MobileAmbient,   // e.g. Android witness voter
}

impl NodeTier {
    pub fn is_cloud(self) -> bool {
        matches!(
            self,
            NodeTier::CloudPrimary | NodeTier::CloudStandby | NodeTier::CloudQuorum
        )
    }

    /// Static preference rank (higher wins ties when db_epoch and fitness match).
    pub fn tie_rank(self) -> u8 {
        match self {
            NodeTier::CloudPrimary => 5,
            NodeTier::CloudStandby => 4,
            NodeTier::CloudQuorum => 3,
            NodeTier::EdgeWorkstation => 2,
            NodeTier::MobileAmbient => 1,
        }
    }

    pub fn from_hostname_and_os(hostname: &str, os: &str, is_cloud_hint: bool) -> Self {
        let h = hostname.trim().to_lowercase();
        let o = os.trim().to_lowercase();
        if o == "android" || h.contains("phone") || h.contains("pixel") {
            return NodeTier::MobileAmbient;
        }
        if h.contains("my-mac") || h == "hub" {
            return NodeTier::CloudPrimary;
        }
        if h.contains("container-of-souls") || h == "cos" || h.starts_with("cos.") {
            return NodeTier::CloudStandby;
        }
        if h.contains("prometheus") || h == "pro" || h.starts_with("pro.") {
            return NodeTier::CloudQuorum;
        }
        if is_cloud_hint {
            NodeTier::CloudStandby
        } else {
            NodeTier::EdgeWorkstation
        }
    }
}

/// Policy controlling when home/edge PCs can absorb Core 3 workloads.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum EdgeOverflowPolicy {
    /// Edge PCs take Core 3 workloads ONLY when all 3 cloud nodes are unreachable.
    #[default]
    OutageOnly,
    /// Edge PCs can also absorb overflow when cloud nodes breach configured load thresholds.
    ThresholdOverflow,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OverflowThresholds {
    pub policy: EdgeOverflowPolicy,
    pub cpu_threshold_pct: f32,
    pub ram_threshold_pct: f32,
    pub fitness_floor_pct: f32,
}

impl Default for OverflowThresholds {
    fn default() -> Self {
        Self {
            policy: EdgeOverflowPolicy::OutageOnly,
            cpu_threshold_pct: 85.0,
            ram_threshold_pct: 85.0,
            fitness_floor_pct: 45.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ComputedFitness {
    pub fitness_pct: f32,
    pub tier: String,
    pub is_cloud: bool,
    pub ram_headroom_pct: f32,
    pub cpu_headroom_pct: f32,
    pub network_health_pct: f32,
    pub services_healthy: bool,
    pub free_ram_mb: u64,
    pub total_ram_mb: u64,
    pub cpu_usage_pct: f32,
    pub role_label: String,
}

/// Shared deterministic fitness score used identically across Hub, Desktop CLI/GUI, and Quorum.
pub fn compute_fitness_score(
    total_ram_mb: u64,
    used_ram_mb: u64,
    cpu_usage_pct: f32,
    is_cloud: bool,
    all_clouds_dark: bool,
    services_healthy: bool,
) -> ComputedFitness {
    let free_ram_mb = total_ram_mb.saturating_sub(used_ram_mb);
    let ram_headroom_pct = if total_ram_mb > 0 {
        ((free_ram_mb as f32 / total_ram_mb as f32) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    let cpu_headroom_pct = (100.0 - cpu_usage_pct).clamp(0.0, 100.0);
    let network_health_pct = if services_healthy { 100.0 } else { 60.0 };

    let resource_score =
        0.40 * ram_headroom_pct + 0.35 * cpu_headroom_pct + 0.25 * network_health_pct;

    let tier_factor = if is_cloud || all_clouds_dark {
        1.0
    } else {
        0.70
    };

    let fitness_pct = (resource_score * tier_factor).clamp(0.0, 100.0);

    let role_label = if is_cloud && fitness_pct >= 85.0 {
        "👑 Active Cloud Coordinator".to_string()
    } else if is_cloud {
        "⚡ Warm Quorum Standby".to_string()
    } else if all_clouds_dark && fitness_pct >= 70.0 {
        "🛡️ Local Emergency Coordinator".to_string()
    } else {
        "🛡️ Edge Worker Standby".to_string()
    };

    ComputedFitness {
        fitness_pct: (fitness_pct * 10.0).round() / 10.0,
        tier: if is_cloud {
            "cloud".into()
        } else {
            "edge".into()
        },
        is_cloud,
        ram_headroom_pct: (ram_headroom_pct * 10.0).round() / 10.0,
        cpu_headroom_pct: (cpu_headroom_pct * 10.0).round() / 10.0,
        network_health_pct,
        services_healthy,
        free_ram_mb,
        total_ram_mb,
        cpu_usage_pct,
        role_label,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NodeScoreReportPayload {
    pub node_id: String,
    pub term: u64,
    pub fitness_pct: f32,
    pub tier: NodeTier,
    pub arch: String,
    #[serde(default)]
    pub installed_apps: Vec<String>,
    #[serde(default)]
    pub active_leases: Vec<String>,
    pub max_db_epoch: u64,
    pub all_clouds_dark: bool,
    pub survivor_opt_in: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QuorumVoteRequestPayload {
    pub election_id: String,
    pub term: u64,
    /// `"cluster_leader"` or `"app:<app_id>"`
    pub scope: String,
    pub candidate_id: String,
    pub candidate_tier: NodeTier,
    pub candidate_score: f32,
    pub db_epoch: u64,
    pub all_clouds_dark: bool,
    #[serde(default)]
    pub overflow_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QuorumVoteResponsePayload {
    pub election_id: String,
    pub term: u64,
    pub scope: String,
    pub candidate_id: String,
    pub voter_id: String,
    pub granted: bool,
    pub voter_score: f32,
    pub voter_known_epoch: u64,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LeaderLeaseNoticePayload {
    pub term: u64,
    pub scope: String,
    pub leader_id: String,
    pub leader_tier: NodeTier,
    pub score: f32,
    pub db_epoch: u64,
    pub lease_ttl_secs: u64,
    pub all_clouds_dark: bool,
}

/// Candidate input evaluated by the score-weighted quorum leader selector.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QuorumCandidate {
    pub node_id: String,
    pub tier: NodeTier,
    pub arch: String,
    pub online: bool,
    pub fitness_pct: f32,
    pub cpu_usage_pct: f32,
    pub ram_used_pct: f32,
    pub db_epoch: u64,
    pub app_installed: bool,
    pub survivor_opt_in: bool,
}

/// Evaluates whether a voter node should grant its vote to a candidate.
/// Prevents split-brain by rejecting candidates whose `db_epoch` lags behind what the voter knows.
pub fn evaluate_quorum_vote(
    req: &QuorumVoteRequestPayload,
    voter_id: &str,
    voter_score: f32,
    voter_known_epoch: u64,
    current_term: u64,
) -> QuorumVoteResponsePayload {
    if req.term < current_term {
        return QuorumVoteResponsePayload {
            election_id: req.election_id.clone(),
            term: current_term,
            scope: req.scope.clone(),
            candidate_id: req.candidate_id.clone(),
            voter_id: voter_id.to_string(),
            granted: false,
            voter_score,
            voter_known_epoch,
            reason: Some(format!("stale_term: {} < {}", req.term, current_term)),
        };
    }

    if req.db_epoch < voter_known_epoch {
        return QuorumVoteResponsePayload {
            election_id: req.election_id.clone(),
            term: req.term,
            scope: req.scope.clone(),
            candidate_id: req.candidate_id.clone(),
            voter_id: voter_id.to_string(),
            granted: false,
            voter_score,
            voter_known_epoch,
            reason: Some(format!(
                "stale_db_epoch: candidate={} < known={}",
                req.db_epoch, voter_known_epoch
            )),
        };
    }

    if !req.candidate_tier.is_cloud()
        && !req.all_clouds_dark
        && !req.overflow_active
        && req.scope == "cluster_leader"
    {
        return QuorumVoteResponsePayload {
            election_id: req.election_id.clone(),
            term: req.term,
            scope: req.scope.clone(),
            candidate_id: req.candidate_id.clone(),
            voter_id: voter_id.to_string(),
            granted: false,
            voter_score,
            voter_known_epoch,
            reason: Some("edge_blocked_while_cloud_alive".into()),
        };
    }

    QuorumVoteResponsePayload {
        election_id: req.election_id.clone(),
        term: req.term,
        scope: req.scope.clone(),
        candidate_id: req.candidate_id.clone(),
        voter_id: voter_id.to_string(),
        granted: true,
        voter_score,
        voter_known_epoch,
        reason: None,
    }
}

/// Checks if online cloud nodes are overloaded enough to trigger `ThresholdOverflow`.
pub fn is_cloud_overloaded(
    candidates: &[QuorumCandidate],
    thresholds: &OverflowThresholds,
) -> bool {
    if thresholds.policy != EdgeOverflowPolicy::ThresholdOverflow {
        return false;
    }
    let online_clouds: Vec<&QuorumCandidate> = candidates
        .iter()
        .filter(|c| c.online && c.tier.is_cloud())
        .collect();
    if online_clouds.is_empty() {
        return true;
    }
    online_clouds.iter().all(|c| {
        c.cpu_usage_pct >= thresholds.cpu_threshold_pct
            || c.ram_used_pct >= thresholds.ram_threshold_pct
            || c.fitness_pct < thresholds.fitness_floor_pct
    })
}

/// Selects the deterministic highest-ranking eligible candidate for a given scope/app.
/// - MobileAmbient nodes never host Docker workloads (they only vote as witnesses).
/// - Requires matching `required_arch` (e.g. `"x86_64"`).
/// - When `is_core_workload` is true and any cloud node is online, edge nodes are excluded unless
///   `thresholds.policy == ThresholdOverflow` and `is_cloud_overloaded` is true.
/// - Ranking priority: `db_epoch` (highest) -> `app_installed` -> `fitness_pct` -> `tier.tie_rank()` -> `node_id`.
pub fn select_best_candidate<'a>(
    candidates: &'a [QuorumCandidate],
    required_arch: Option<&str>,
    is_core_workload: bool,
    thresholds: &OverflowThresholds,
) -> Option<&'a QuorumCandidate> {
    let any_cloud_online = candidates.iter().any(|c| c.online && c.tier.is_cloud());
    let overflow_active = is_cloud_overloaded(candidates, thresholds);

    candidates
        .iter()
        .filter(|c| {
            if !c.online || c.tier == NodeTier::MobileAmbient {
                return false;
            }
            if let Some(arch) = required_arch {
                if !c.arch.is_empty() && !c.arch.eq_ignore_ascii_case(arch) {
                    return false;
                }
            }
            if is_core_workload && !c.tier.is_cloud() {
                if !c.survivor_opt_in {
                    return false;
                }
                if any_cloud_online && !overflow_active {
                    return false;
                }
            }
            true
        })
        .max_by(|a, b| {
            a.db_epoch
                .cmp(&b.db_epoch)
                .then_with(|| a.app_installed.cmp(&b.app_installed))
                .then_with(|| {
                    a.fitness_pct
                        .partial_cmp(&b.fitness_pct)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| a.tier.tie_rank().cmp(&b.tier.tie_rank()))
                .then_with(|| b.node_id.cmp(&a.node_id))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_node(
        id: &str,
        tier: NodeTier,
        online: bool,
        fitness: f32,
        epoch: u64,
        cpu: f32,
    ) -> QuorumCandidate {
        QuorumCandidate {
            node_id: id.into(),
            tier,
            arch: "x86_64".into(),
            online,
            fitness_pct: fitness,
            cpu_usage_pct: cpu,
            ram_used_pct: 40.0,
            db_epoch: epoch,
            app_installed: true,
            survivor_opt_in: true,
        }
    }

    #[test]
    fn cloud_preferred_while_online_in_outage_only_mode() {
        let candidates = vec![
            mk_node("cos", NodeTier::CloudStandby, true, 78.0, 10, 20.0),
            mk_node("potato-pro", NodeTier::EdgeWorkstation, true, 99.0, 10, 5.0),
            mk_node("pixel-9", NodeTier::MobileAmbient, true, 100.0, 10, 5.0),
        ];
        let winner = select_best_candidate(
            &candidates,
            Some("x86_64"),
            true,
            &OverflowThresholds::default(),
        )
        .unwrap();
        assert_eq!(winner.node_id, "cos");
    }

    #[test]
    fn edge_escalates_when_all_clouds_dark() {
        let candidates = vec![
            mk_node("my-mac", NodeTier::CloudPrimary, false, 95.0, 10, 10.0),
            mk_node("cos", NodeTier::CloudStandby, false, 90.0, 10, 10.0),
            mk_node("pro", NodeTier::CloudQuorum, false, 85.0, 10, 10.0),
            mk_node("potato-pro", NodeTier::EdgeWorkstation, true, 88.0, 10, 12.0),
        ];
        let winner = select_best_candidate(
            &candidates,
            Some("x86_64"),
            true,
            &OverflowThresholds::default(),
        )
        .unwrap();
        assert_eq!(winner.node_id, "potato-pro");
    }

    #[test]
    fn edge_absorbs_overflow_when_threshold_overflow_enabled() {
        let candidates = vec![
            mk_node("my-mac", NodeTier::CloudPrimary, true, 35.0, 10, 92.0),
            mk_node("potato-pro", NodeTier::EdgeWorkstation, true, 90.0, 10, 10.0),
        ];
        let thresholds = OverflowThresholds {
            policy: EdgeOverflowPolicy::ThresholdOverflow,
            cpu_threshold_pct: 85.0,
            ram_threshold_pct: 85.0,
            fitness_floor_pct: 45.0,
        };
        let winner =
            select_best_candidate(&candidates, Some("x86_64"), true, &thresholds).unwrap();
        assert_eq!(winner.node_id, "potato-pro");
    }

    #[test]
    fn higher_db_epoch_blocks_stale_candidate() {
        let req = QuorumVoteRequestPayload {
            election_id: "el-1".into(),
            term: 4,
            scope: "cluster_leader".into(),
            candidate_id: "cos".into(),
            candidate_tier: NodeTier::CloudStandby,
            candidate_score: 91.0,
            db_epoch: 41,
            all_clouds_dark: false,
            overflow_active: false,
        };
        let resp = evaluate_quorum_vote(&req, "pro", 80.0, 42, 4);
        assert!(!resp.granted);
        assert!(resp.reason.unwrap().contains("stale_db_epoch"));
    }
}
