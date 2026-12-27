use crate::quorum::{collect_candidates, elect_leader_for_scope};
use crate::SharedState;
use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use nexus_protocol::{
    AppActionPayload, AppInstallPayload, AppLifecycleAction, DbSyncNoticePayload,
    OverflowThresholds, StoreAppSpec,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};
use tracing::{info, warn};

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

#[derive(Serialize)]
pub struct StoreAppView {
    #[serde(flatten)]
    pub spec: StoreAppSpec,
    pub latest_db_epoch: u64,
    pub active_leader_node: Option<String>,
    pub installations: Vec<nexus_protocol::NodeAppState>,
}

pub async fn list_store_catalog(State(state): State<SharedState>) -> impl IntoResponse {
    let apps = crate::db::list_store_apps(&state.db).await;
    let states = crate::db::list_node_app_states(&state.db).await;
    let leases = state.quorum.leases.read().await;
    let thresholds = crate::db::get_overflow_thresholds(&state.db).await;

    let mut out = Vec::with_capacity(apps.len());
    for app in apps {
        let ep = crate::db::latest_db_epoch_for_app(&state.db, &app.id).await;
        let scope = format!("app:{}", app.id);
        let leader = leases
            .get(&scope)
            .or_else(|| leases.get("cluster_leader"))
            .map(|l| l.leader_id.clone());
        let installs = states
            .iter()
            .filter(|s| s.app_id == app.id)
            .cloned()
            .collect();
        out.push(StoreAppView {
            spec: app,
            latest_db_epoch: ep,
            active_leader_node: leader,
            installations: installs,
        });
    }

    Json(serde_json::json!({
        "success": true,
        "apps": out,
        "overflow_policy": thresholds,
    }))
}

#[derive(Deserialize, Serialize)]
pub struct DeployAppPayload {
    pub node_id: Option<String>,
    #[serde(default = "default_true")]
    pub start_after_install: bool,
}

fn default_true() -> bool {
    true
}

pub async fn deploy_store_app(
    State(state): State<SharedState>,
    headers: HeaderMap,
    Path(app_id): Path<String>,
    Json(payload): Json<DeployAppPayload>,
) -> impl IntoResponse {
    let app = match crate::db::get_store_app(&state.db, &app_id).await {
        Some(a) => a,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "success": false, "error": "App not found in Nexus Store" })),
            )
        }
    };

    let target_node = match payload.node_id.clone() {
        Some(nid) if !nid.trim().is_empty() => nid,
        _ => {
            let scope = format!("app:{}", app_id);
            match elect_leader_for_scope(&state, &scope, None).await {
                Ok(rec) => match rec.winner_id {
                    Some(w) => w,
                    None => {
                        return (
                            StatusCode::SERVICE_UNAVAILABLE,
                            Json(serde_json::json!({ "success": false, "error": "No eligible node won quorum election" })),
                        )
                    }
                },
                Err(e) => {
                    return (
                        StatusCode::SERVICE_UNAVAILABLE,
                        Json(serde_json::json!({ "success": false, "error": e })),
                    )
                }
            }
        }
    };

    match dispatch_install_to_node(&state, &app, &target_node, payload.start_after_install).await {
        Ok(true) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "success": true,
                "app_id": app.id,
                "node_id": target_node,
                "version": app.version,
                "dispatched_live": true,
                "message": format!("Dispatched {} v{} install to {}", app.id, app.version, target_node)
            })),
        ),
        Ok(false) => {
            if headers.get("x-nexus-forwarded").is_none() && !state.config.peer_endpoints.is_empty() {
                if let Ok(cli) = reqwest::Client::builder()
                    .timeout(std::time::Duration::from_secs(8))
                    .build()
                {
                    for (_, peer_url) in &state.config.peer_endpoints {
                        let url = format!("{}/api/store/apps/{}/deploy", peer_url.trim_end_matches('/'), app_id);
                        let mut req = cli.post(&url).header("x-nexus-forwarded", "1").json(&serde_json::json!({
                            "node_id": target_node,
                            "start_after_install": payload.start_after_install
                        }));
                        for h in ["authorization", "x-admin-pin"] {
                            if let Some(v) = headers.get(h) {
                                req = req.header(h, v);
                            }
                        }
                        if let Ok(resp) = req.send().await {
                            if resp.status().is_success() {
                                if let Ok(val) = resp.json::<serde_json::Value>().await {
                                    if val["dispatched_live"].as_bool() == Some(true) {
                                        return (StatusCode::OK, Json(val));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "success": true,
                    "app_id": app.id,
                    "node_id": target_node,
                    "version": app.version,
                    "dispatched_live": false,
                    "message": format!("Node {} is offline; queued {} v{} for install on reconnect", target_node, app.id, app.version)
                })),
            )
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": e })),
        ),
    }
}

#[derive(Deserialize)]
pub struct RolloutPayload {
    pub version: String,
    pub docker_image: Option<String>,
}

/// CI/CD rollout webhook (`POST /api/store/apps/:id/rollout`):
/// Bumps catalog version and pushes upgrades to ALL nodes where `:id` is installed.
pub async fn rollout_store_app(
    State(state): State<SharedState>,
    Path(app_id): Path<String>,
    Json(payload): Json<RolloutPayload>,
) -> impl IntoResponse {
    let version = payload.version.trim().to_string();
    if version.is_empty() || version.len() > 64 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": "Invalid rollout version (must be 1..64 chars)" })),
        );
    }
    let docker_image = payload.docker_image.as_deref().map(str::trim).filter(|s| !s.is_empty());

    if crate::turso::is_configured() {
        let (sql, args) = if let Some(img) = docker_image {
            (
                "UPDATE store_apps SET version = ?1, docker_image = ?2, updated_at = CURRENT_TIMESTAMP WHERE id = ?3",
                vec![
                    crate::turso::arg_text(&version),
                    crate::turso::arg_text(img),
                    crate::turso::arg_text(&app_id),
                ],
            )
        } else {
            (
                "UPDATE store_apps SET version = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
                vec![crate::turso::arg_text(&version), crate::turso::arg_text(&app_id)],
            )
        };
        match crate::turso::execute(sql, args).await {
            Ok(res) => {
                let affected = res
                    .get("affected_row_count")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                if affected == 0 {
                    return (
                        StatusCode::NOT_FOUND,
                        Json(serde_json::json!({ "success": false, "error": "App not found in Store" })),
                    );
                }
            }
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "success": false, "error": format!("libSQL rollout update failed: {e}") })),
                );
            }
        }
    } else {
        let conn = state.db.lock().await;
        let updated = if let Some(img) = docker_image {
            conn.execute(
                "UPDATE store_apps SET version = ?1, docker_image = ?2, updated_at = CURRENT_TIMESTAMP WHERE id = ?3",
                rusqlite::params![version, img, app_id],
            )
        } else {
            conn.execute(
                "UPDATE store_apps SET version = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
                rusqlite::params![version, app_id],
            )
        };
        match updated {
            Ok(0) => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({ "success": false, "error": "App not found in Store" })),
                );
            }
            Ok(_) => {}
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "success": false, "error": format!("SQLite rollout update failed: {e}") })),
                );
            }
        }
    }

    let app = match crate::db::get_store_app(&state.db, &app_id).await {
        Some(a) => a,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "success": false, "error": "App missing after update" })),
            )
        }
    };

    let installed = crate::db::list_node_app_states(&state.db).await;
    let target_nodes: Vec<String> = installed
        .into_iter()
        .filter(|s| s.app_id == app_id)
        .map(|s| s.node_id)
        .collect();

    let mut online_dispatched = Vec::new();
    let mut queued_offline = Vec::new();
    let mut failed_nodes = Vec::new();

    for nid in target_nodes {
        match dispatch_install_to_node(&state, &app, &nid, true).await {
            Ok(true) => online_dispatched.push(nid),
            Ok(false) => queued_offline.push(nid),
            Err(e) => {
                warn!("Rollout skip for {} on {}: {}", app_id, nid, e);
                failed_nodes.push(serde_json::json!({ "node_id": nid, "error": e }));
            }
        }
    }

    info!(
        "CI/CD Store Rollout '{}'@v{}: live={:?}, queued={:?}, failed={}",
        app_id, app.version, online_dispatched, queued_offline, failed_nodes.len()
    );

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "success": true,
            "app_id": app_id,
            "version": app.version,
            "dispatched_online": online_dispatched,
            "queued_offline": queued_offline,
            "failed_nodes": failed_nodes,
        })),
    )
}

pub async fn dispatch_install_to_node(
    state: &SharedState,
    app: &StoreAppSpec,
    node_id: &str,
    start_after_install: bool,
) -> Result<bool, String> {
    // Check architecture marker compatibility (`x86_64` vs `amd64` normalized)
    let (is_online, is_authed, node_arch) = {
        let sessions = state.fleet.sessions.read().await;
        if let Some(sess) = sessions.get(node_id) {
            (true, sess.authenticated, sess.arch.clone())
        } else {
            (false, false, String::new())
        }
    };

    if is_online && !node_arch.is_empty() && !app.supported_arches.is_empty() {
        let norm_node = normalize_arch(&node_arch);
        let compatible = app
            .supported_arches
            .iter()
            .any(|a| normalize_arch(a) == norm_node);
        if !compatible {
            return Err(format!(
                "Architecture mismatch: app '{}' requires {:?}, node '{}' is '{}'",
                app.id, app.supported_arches, node_id, node_arch
            ));
        }
    }

    // Build scoped env secrets (strictly limited to PAT/JWT-authenticated online nodes)
    let mut env_secrets = if is_authed {
        crate::db::get_app_secrets_map(&state.db, &app.id).await
    } else {
        HashMap::new()
    };

    // Core-3 JWT continuity: share cluster JWT signing secret with authenticated Core/Survivor nodes
    if app.is_core_three && is_authed {
        if let Ok(sec_str) = String::from_utf8(state.jwt_secret.clone()) {
            env_secrets.insert("JWT_SECRET".into(), sec_str);
        }
        if !state.config.resend_api_key.trim().is_empty() {
            env_secrets
                .entry("RESEND_API_KEY".into())
                .or_insert_with(|| state.config.resend_api_key.clone());
        }
    }

    let db_epoch = crate::db::latest_db_epoch_for_app(&state.db, &app.id).await;
    let snapshot_urls: Vec<String> = app
        .sqlite_db_paths
        .iter()
        .map(|db_name| format!("/api/snapshot/{}/{}", app.id, db_name))
        .collect();

    let initial_status = if is_online { "updating" } else { "queued" };
    {
        let conn = state.db.lock().await;
        let _ = conn.execute(
            r#"
            INSERT INTO node_installed_apps (node_id, app_id, installed_version, container_status, last_synced_epoch, pending_upgrade_version)
            VALUES (?1, ?2, ?3, ?4, ?5, ?3)
            ON CONFLICT(node_id, app_id) DO UPDATE SET
                pending_upgrade_version = excluded.pending_upgrade_version,
                updated_at = CURRENT_TIMESTAMP
            "#,
            rusqlite::params![node_id, app.id, app.version, initial_status, db_epoch as i64],
        );
    }

    if !is_online {
        return Ok(false);
    }

    let cmd_id = uuid::Uuid::new_v4().to_string();
    let install_payload = AppInstallPayload {
        command_id: cmd_id,
        app: app.clone(),
        env_secrets,
        snapshot_urls,
        db_epoch,
        start_after_install,
    };

    let frame = serde_json::json!({
        "frame_id": 30,
        "node_id": "hub",
        "timestamp": now_millis(),
        "msg": {
            "type": "app_install",
            "payload": install_payload
        }
    })
    .to_string();

    let sessions = state.fleet.sessions.read().await;
    if let Some(sess) = sessions.get(node_id) {
        if sess.ws_tx.send(frame).await.is_ok() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn normalize_arch(raw: &str) -> &'static str {
    let lower = raw.trim().to_lowercase();
    if lower == "amd64" || lower == "x86_64" || lower == "x64" {
        "x86_64"
    } else if lower == "arm64" || lower == "aarch64" {
        "aarch64"
    } else {
        "other"
    }
}

#[derive(Deserialize)]
pub struct StoreActionRequest {
    pub node_id: Option<String>,
    pub action: String,
}

pub async fn control_store_app(
    State(state): State<SharedState>,
    headers: HeaderMap,
    Path(app_id): Path<String>,
    Json(payload): Json<StoreActionRequest>,
) -> impl IntoResponse {
    let action_lower = payload.action.trim().to_lowercase();
    if action_lower == "failover" {
        let scope = format!("app:{}", app_id);
        return match elect_leader_for_scope(&state, &scope, payload.node_id.clone()).await {
            Ok(rec) => {
                if let Some(ref winner) = rec.winner_id {
                    if let Some(app) = crate::db::get_store_app(&state.db, &app_id).await {
                        let _ = dispatch_install_to_node(&state, &app, winner, true).await;
                    }
                }
                (
                    StatusCode::OK,
                    Json(serde_json::json!({
                        "success": rec.winner_id.is_some(),
                        "election": rec,
                    })),
                )
            }
            Err(e) => (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "success": false, "error": e })),
            ),
        };
    }

    let lifecycle = match action_lower.as_str() {
        "install" => AppLifecycleAction::Install,
        "start" => AppLifecycleAction::Start,
        "stop" => AppLifecycleAction::Stop,
        "restart" => AppLifecycleAction::Restart,
        "uninstall" => AppLifecycleAction::Uninstall,
        "sync" | "sync_state" => AppLifecycleAction::SyncState,
        "upgrade" | "update" => AppLifecycleAction::Upgrade,
        other => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "success": false, "error": format!("Unsupported store action '{}'", other) })),
            )
        }
    };

    let target_node = match payload.node_id {
        Some(n) if !n.trim().is_empty() => n,
        _ => {
            let scope = format!("app:{}", app_id);
            let lease_online = {
                let leases = state.quorum.leases.read().await;
                let sessions = state.fleet.sessions.read().await;
                leases
                    .get(&scope)
                    .filter(|l| sessions.contains_key(&l.leader_id))
                    .map(|l| l.leader_id.clone())
            };
            if let Some(nid) = lease_online {
                nid
            } else {
                let installed_online = {
                    let states = crate::db::list_node_app_states(&state.db).await;
                    let sessions = state.fleet.sessions.read().await;
                    states
                        .into_iter()
                        .find(|s| s.app_id == app_id && sessions.contains_key(&s.node_id))
                        .map(|s| s.node_id)
                };
                if let Some(nid) = installed_online {
                    nid
                } else {
                    match elect_leader_for_scope(&state, &scope, None).await {
                        Ok(r) if r.winner_id.is_some() => r.winner_id.unwrap(),
                        Ok(_) => {
                            return (
                                StatusCode::SERVICE_UNAVAILABLE,
                                Json(serde_json::json!({ "success": false, "error": "No online Nexus Agent nodes connected on the mesh" })),
                            )
                        }
                        Err(e) => {
                            return (
                                StatusCode::SERVICE_UNAVAILABLE,
                                Json(serde_json::json!({ "success": false, "error": e })),
                            )
                        }
                    }
                }
            }
        }
    };

    let cmd_id = uuid::Uuid::new_v4().to_string();
    let frame = serde_json::json!({
        "frame_id": 31,
        "node_id": "hub",
        "timestamp": now_millis(),
        "msg": {
            "type": "app_action",
            "payload": AppActionPayload {
                command_id: cmd_id.clone(),
                app_id: app_id.clone(),
                action: lifecycle,
                target_version: None,
            }
        }
    })
    .to_string();

    let sessions = state.fleet.sessions.read().await;
    if let Some(sess) = sessions.get(&target_node) {
        if sess.ws_tx.send(frame).await.is_ok() {
            return (
                StatusCode::OK,
                Json(serde_json::json!({
                    "success": true,
                    "command_id": cmd_id,
                    "app_id": app_id,
                    "node_id": target_node,
                    "action": action_lower,
                })),
            );
        }
    }
    drop(sessions);

    if headers.get("x-nexus-forwarded").is_none() && !state.config.peer_endpoints.is_empty() {
        if let Ok(cli) = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(8))
            .build()
        {
            for (_, peer_url) in &state.config.peer_endpoints {
                let url = format!("{}/api/store/apps/{}/action", peer_url.trim_end_matches('/'), app_id);
                let mut req = cli.post(&url).header("x-nexus-forwarded", "1").json(&serde_json::json!({
                    "node_id": target_node,
                    "action": action_lower,
                }));
                for h in ["authorization", "x-admin-pin"] {
                    if let Some(v) = headers.get(h) {
                        req = req.header(h, v);
                    }
                }
                if let Ok(resp) = req.send().await {
                    if resp.status().is_success() {
                        if let Ok(val) = resp.json::<serde_json::Value>().await {
                            if val["success"].as_bool() == Some(true) {
                                return (StatusCode::OK, Json(val));
                            }
                        }
                    }
                }
            }
        }
    }

    if action_lower == "uninstall" {
        let conn = state.db.lock().await;
        let _ = conn.execute(
            "DELETE FROM node_installed_apps WHERE node_id = ?1 AND app_id = ?2",
            rusqlite::params![target_node, app_id],
        );
        return (
            StatusCode::OK,
            Json(serde_json::json!({
                "success": true,
                "command_id": cmd_id,
                "app_id": app_id,
                "node_id": target_node,
                "action": "uninstall",
                "message": format!("Removed offline installation record for {} on {}", app_id, target_node),
            })),
        );
    }

    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "success": false, "error": format!("Target node '{}' is offline on mesh", target_node) })),
    )
}

#[derive(Deserialize)]
pub struct SecretUpsertPayload {
    pub env_key: String,
    pub env_value: String,
}

pub async fn list_app_secrets(
    State(state): State<SharedState>,
    Path(app_id): Path<String>,
) -> impl IntoResponse {
    let map = crate::db::get_app_secrets_map(&state.db, &app_id).await;
    let masked: HashMap<String, String> = map
        .into_iter()
        .map(|(k, v)| {
            let preview = if v.len() > 6 {
                format!("{}••••{}", &v[..3], &v[v.len() - 2..])
            } else {
                "••••••".into()
            };
            (k, preview)
        })
        .collect();
    Json(serde_json::json!({ "success": true, "app_id": app_id, "secrets": masked }))
}

pub async fn upsert_app_secret(
    State(state): State<SharedState>,
    Path(app_id): Path<String>,
    Json(payload): Json<SecretUpsertPayload>,
) -> impl IntoResponse {
    let key = payload.env_key.trim();
    if key.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": "env_key cannot be empty" })),
        );
    }
    match crate::db::set_app_secret(&state.db, &app_id, key, &payload.env_value).await {
        Ok(_) => (
            StatusCode::OK,
            Json(serde_json::json!({ "success": true, "app_id": app_id, "env_key": key })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "success": false, "error": e.to_string() })),
        ),
    }
}

// ─── Quorum Status, Policy & Manual Elections ────────────────────────────────

pub async fn get_quorum_status(State(state): State<SharedState>) -> impl IntoResponse {
    let (candidates, all_clouds_dark) = collect_candidates(&state, None).await;
    let thresholds = crate::db::get_overflow_thresholds(&state.db).await;
    let leases = state.quorum.leases.read().await.clone();
    let history = state.quorum.recent_elections.read().await.clone();
    let term = state.quorum.current_term.load(std::sync::atomic::Ordering::Relaxed);

    Json(serde_json::json!({
        "success": true,
        "term": term,
        "all_clouds_dark": all_clouds_dark,
        "overflow_active": nexus_protocol::is_cloud_overloaded(&candidates, &thresholds),
        "policy": thresholds,
        "candidates": candidates,
        "leases": leases,
        "recent_elections": history,
    }))
}

#[derive(Deserialize)]
pub struct ElectPayload {
    pub scope: Option<String>,
    pub preferred_node_id: Option<String>,
    #[serde(default)]
    pub force_unsafe: bool,
}

pub async fn trigger_quorum_election(
    State(state): State<SharedState>,
    Json(payload): Json<ElectPayload>,
) -> impl IntoResponse {
    let scope = payload.scope.unwrap_or_else(|| "cluster_leader".into());
    match crate::quorum::elect_leader_for_scope_with_options(
        &state,
        &scope,
        payload.preferred_node_id,
        payload.force_unsafe,
    )
    .await
    {
        Ok(rec) => (
            StatusCode::OK,
            Json(serde_json::json!({ "success": rec.winner_id.is_some(), "election": rec })),
        ),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": e })),
        ),
    }
}

pub async fn get_quorum_policy(State(state): State<SharedState>) -> impl IntoResponse {
    let thresholds = crate::db::get_overflow_thresholds(&state.db).await;
    Json(serde_json::json!({ "success": true, "policy": thresholds }))
}

pub async fn update_quorum_policy(
    State(state): State<SharedState>,
    Json(payload): Json<OverflowThresholds>,
) -> impl IntoResponse {
    match crate::db::set_overflow_thresholds(&state.db, &payload).await {
        Ok(_) => (
            StatusCode::OK,
            Json(serde_json::json!({ "success": true, "policy": payload })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "success": false, "error": e.to_string() })),
        ),
    }
}

/// Atomic Nexus-driven LiteFS + Quorum promotion endpoint.
/// Invoked by the unified Rust watchdog when the current leader fails health checks,
/// ensuring DB primary lease and Nexus Quorum leader hand off together.
pub async fn litefs_promote(State(state): State<SharedState>) -> impl IntoResponse {
    let local_node = state.config.node_name.clone();
    match elect_leader_for_scope(&state, "cluster_leader", Some(local_node.clone())).await {
        Ok(rec) => {
            let promote_cmd = std::env::var("LITEFS_PROMOTE_CMD").ok();
            let litefs_status = if let Some(ref cmd) = promote_cmd {
                match tokio::process::Command::new("sh").args(["-c", cmd]).output().await {
                    Ok(out) if out.status.success() => "promoted".to_string(),
                    Ok(out) => format!("promote_cmd_failed: {}", String::from_utf8_lossy(&out.stderr).trim()),
                    Err(e) => format!("promote_cmd_error: {}", e),
                }
            } else {
                "lease_updated_no_cmd".to_string()
            };
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "success": rec.winner_id.is_some(),
                    "leader_id": rec.winner_id,
                    "litefs_status": litefs_status,
                    "election": rec
                })),
            )
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": e })),
        ),
    }
}

// ─── Generalized Atomic App DB Snapshot Download & Epoch-Guarded Upload ──────

fn sanitize_segment(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return None;
    }
    Some(trimmed.to_string())
}

pub async fn download_app_snapshot(
    State(state): State<SharedState>,
    Path((app_id, db_name)): Path<(String, String)>,
) -> impl IntoResponse {
    let (Some(app_clean), Some(db_clean)) =
        (sanitize_segment(&app_id), sanitize_segment(&db_name))
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };

    // 1. Live online atomic SQLite backup for active Hub DBs
    if app_clean == "personal-site-rust" && (db_clean == "cluster_hub.db" || db_clean == "messages.db") {
        let tmp_path = std::env::temp_dir().join(format!("nexus_snap_{}_{}.db", db_clean, now_millis()));
        let backup_ok = {
            let src_conn = state.db.lock().await;
            let dst = rusqlite::Connection::open(&tmp_path);
            match dst {
                Ok(mut dst_conn) => {
                    let b = rusqlite::backup::Backup::new(&src_conn, &mut dst_conn);
                    match b {
                        Ok(backup) => backup.run_to_completion(32, std::time::Duration::from_millis(10), None).is_ok(),
                        Err(_) => false,
                    }
                }
                Err(_) => false,
            }
        };
        if backup_ok {
            if let Ok(bytes) = tokio::fs::read(&tmp_path).await {
                let _ = tokio::fs::remove_file(&tmp_path).await;
                let epoch = crate::db::latest_db_epoch_for_app(&state.db, &app_clean).await;
                return (
                    StatusCode::OK,
                    [
                        ("content-type", "application/octet-stream".to_string()),
                        ("x-nexus-db-epoch", epoch.to_string()),
                        ("x-nexus-db-sha256", sha256_hex(&bytes)),
                    ],
                    bytes,
                )
                    .into_response();
            }
        }
        let _ = tokio::fs::remove_file(&tmp_path).await;
    }

    // 2. Stored snapshot on hub snapshot_dir (or legacy hardcoded paths for MacOS.db/messages.db)
    let stored_path = state.config.snapshot_dir.join(&app_clean).join(&db_clean);
    let fallback_path = match db_clean.as_str() {
        "MacOS.db" => Some(std::path::PathBuf::from("/home/ubuntu/MacOS-Production/database/MacOS.db")),
        "messages.db" => Some(std::path::PathBuf::from("/home/ubuntu/stack/apps/personal-site/backend/messages.db")),
        _ => None,
    };

    let target_file = if stored_path.exists() {
        stored_path
    } else if let Some(fb) = fallback_path.filter(|p| p.exists()) {
        fb
    } else {
        return StatusCode::NOT_FOUND.into_response();
    };

    match tokio::fs::read(&target_file).await {
        Ok(bytes) => {
            let epoch = crate::db::latest_db_epoch_for_app(&state.db, &app_clean).await;
            (
                StatusCode::OK,
                [
                    ("content-type", "application/octet-stream".to_string()),
                    ("x-nexus-db-epoch", epoch.to_string()),
                    ("x-nexus-db-sha256", sha256_hex(&bytes)),
                ],
                bytes,
            )
                .into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
pub struct SnapshotUploadQuery {
    pub epoch: Option<u64>,
    pub node_id: Option<String>,
    pub force: Option<bool>,
}

pub async fn upload_app_snapshot(
    State(state): State<SharedState>,
    Path((app_id, db_name)): Path<(String, String)>,
    Query(q): Query<SnapshotUploadQuery>,
    _headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let (Some(app_clean), Some(db_clean)) =
        (sanitize_segment(&app_id), sanitize_segment(&db_name))
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": "Invalid app_id or db_name" })),
        );
    };

    let current_epoch = crate::db::latest_db_epoch_for_app(&state.db, &app_clean).await;
    let incoming_epoch = q.epoch.unwrap_or(current_epoch + 1);
    if incoming_epoch < current_epoch && !q.force.unwrap_or(false) {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "success": false,
                "error": format!("Stale snapshot epoch {} < current {}", incoming_epoch, current_epoch)
            })),
        );
    }

    let app_dir = state.config.snapshot_dir.join(&app_clean);
    if tokio::fs::create_dir_all(&app_dir).await.is_err() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "success": false, "error": "Failed to prepare snapshot directory" })),
        );
    }

    let tmp_dest = app_dir.join(format!("{}.tmp.{}", db_clean, now_millis()));
    let final_dest = app_dir.join(&db_clean);
    if tokio::fs::write(&tmp_dest, &body).await.is_err() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "success": false, "error": "Failed to write snapshot temp file" })),
        );
    }

    // Verify SQLite integrity before atomic swap if .db extension
    if db_clean.ends_with(".db") {
        let check_ok = rusqlite::Connection::open(&tmp_dest)
            .and_then(|c| {
                c.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))
                    .map(|res| res.eq_ignore_ascii_case("ok"))
            })
            .unwrap_or(false);
        if !check_ok {
            let _ = tokio::fs::remove_file(&tmp_dest).await;
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "success": false, "error": "Uploaded SQLite DB failed PRAGMA quick_check" })),
            );
        }
    }

    // Keep rolling backup of previous snapshot (max 5 generations) for disk-bloat safety
    if final_dest.exists() {
        let archive = app_dir.join(format!("{}.bak.{}", db_clean, current_epoch));
        let _ = tokio::fs::copy(&final_dest, &archive).await;
        prune_old_backups(&app_dir, &db_clean, 5).await;
    }

    if tokio::fs::rename(&tmp_dest, &final_dest).await.is_err() {
        let _ = tokio::fs::remove_file(&tmp_dest).await;
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "success": false, "error": "Atomic snapshot swap failed" })),
        );
    }

    let digest = sha256_hex(&body);
    let notice = DbSyncNoticePayload {
        app_id: app_clean.clone(),
        db_name: db_clean.clone(),
        epoch: incoming_epoch,
        sha256: digest.clone(),
        size_bytes: body.len() as u64,
        source_node_id: q.node_id.unwrap_or_else(|| "unknown".into()),
        storage_uri: format!("/api/snapshot/{}/{}", app_clean, db_clean),
    };
    let _ = crate::db::record_db_snapshot(&state.db, &notice).await;

    // Notify connected fleet nodes so standbys can pull the newer epoch
    let frame = serde_json::json!({
        "frame_id": 32,
        "node_id": "hub",
        "timestamp": now_millis(),
        "msg": {
            "type": "db_sync_notice",
            "payload": notice
        }
    })
    .to_string();
    let sessions = state.fleet.sessions.read().await;
    for sess in sessions.values() {
        let _ = sess.ws_tx.send(frame.clone()).await;
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "success": true,
            "app_id": app_clean,
            "db_name": db_clean,
            "epoch": incoming_epoch,
            "sha256": digest,
            "size_bytes": body.len(),
        })),
    )
}

async fn prune_old_backups(dir: &std::path::Path, prefix: &str, keep: usize) {
    let mut entries = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(&format!("{}.bak.", prefix)) {
                if let Ok(meta) = entry.metadata().await {
                    let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                    entries.push((mtime, entry.path()));
                }
            }
        }
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in entries.into_iter().skip(keep) {
        let _ = tokio::fs::remove_file(path).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::crypto::{sign_jwt, verify_jwt_with_fallback, TokenClaims};
    use crate::config::AppConfig;
    use crate::db::{
        get_overflow_thresholds, list_store_apps, open_database, resolve_jwt_secret,
        set_overflow_thresholds,
    };
    use nexus_protocol::{EdgeOverflowPolicy, OverflowThresholds};

    #[tokio::test]
    async fn store_seed_has_all_workloads_with_x86_markers() {
        let tmp = std::env::temp_dir().join(format!("nexus_store_test_{}.db", now_millis()));
        let db = open_database(&tmp).expect("open db");

        let apps = list_store_apps(&db).await;
        for expected in [
            "personal-site-rust",
            "macos-server",
            "stalwart-mail",
            "threater-app",
            "mc-manager",
            "cs-panel",
        ] {
            let app = apps
                .iter()
                .find(|a| a.id == expected)
                .unwrap_or_else(|| panic!("missing {}", expected));
            assert!(app.supported_arches.contains(&"x86_64".to_string()));
        }

        let policy = get_overflow_thresholds(&db).await;
        assert_eq!(policy.policy, EdgeOverflowPolicy::OutageOnly);

        let updated = OverflowThresholds {
            policy: EdgeOverflowPolicy::ThresholdOverflow,
            cpu_threshold_pct: 75.0,
            ram_threshold_pct: 80.0,
            fitness_floor_pct: 50.0,
        };
        set_overflow_thresholds(&db, &updated).await.unwrap();
        assert_eq!(
            get_overflow_thresholds(&db).await.policy,
            EdgeOverflowPolicy::ThresholdOverflow
        );

        let mut cfg = AppConfig::from_env();
        cfg.admin_pin = "2004".into();
        cfg.jwt_secret.clear();
        let cluster_sec = resolve_jwt_secret(&db, &cfg).await;
        assert!(cluster_sec.len() >= 32);

        let now = chrono::Utc::now().timestamp() as usize;
        let claims = TokenClaims {
            sub: "admin_auth".into(),
            email: "fazztronic@gmail.com".into(),
            name: "Faizal".into(),
            roles: vec!["owner".into()],
            token_version: 1,
            device_id: None,
            exp: now + 3600,
            iat: now,
            jti: "jti-1".into(),
        };
        let legacy_tok = sign_jwt(&claims, cfg.admin_pin.as_bytes()).unwrap();
        assert!(verify_jwt_with_fallback(&legacy_tok, &cluster_sec, cfg.admin_pin.as_bytes()).is_ok());

        let cluster_tok = sign_jwt(&claims, &cluster_sec).unwrap();
        assert!(verify_jwt_with_fallback(&cluster_tok, &cluster_sec, cfg.admin_pin.as_bytes()).is_ok());

        drop(db);
        let _ = std::fs::remove_file(&tmp);
    }
}

