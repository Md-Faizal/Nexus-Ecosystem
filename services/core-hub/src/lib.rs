pub mod auth;
pub mod auto_responder;
pub mod config;
pub mod db;
pub mod health;
pub mod mail_gateway;
pub mod mailer;
pub mod middleware;
pub mod models;
pub mod oci_allocator;
pub mod quorum;
pub mod r2_backup;
pub mod routes;
pub mod secrets;
pub mod state;
pub use nexus_libsql as turso;

use axum::{
    extract::State,
    http::{header, StatusCode},
    middleware::from_fn_with_state,
    response::IntoResponse,
    routing::{delete, get, post, put},
    Router,
};
pub use config::AppConfig;
pub use db::open_database;
pub use state::{AppStateInner, SharedState};
use std::net::SocketAddr;
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tracing::{info, warn};

async fn serve_admin_entry(State(state): State<SharedState>) -> impl IntoResponse {
    match tokio::fs::read(state.config.public_dir.join("admin.html")).await {
        Ok(html) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            ],
            html,
        )
            .into_response(),
        Err(error) => {
            warn!("Could not read admin entry document: {}", error);
            StatusCode::NOT_FOUND.into_response()
        }
    }
}

async fn serve_auth_entry(State(state): State<SharedState>) -> impl IntoResponse {
    match tokio::fs::read(state.config.public_dir.join("auth.html")).await {
        Ok(html) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            ],
            html,
        )
            .into_response(),
        Err(error) => {
            warn!("Could not read auth entry document: {}", error);
            StatusCode::NOT_FOUND.into_response()
        }
    }
}

async fn serve_account_entry(State(state): State<SharedState>) -> impl IntoResponse {
    match tokio::fs::read(state.config.public_dir.join("account.html")).await {
        Ok(html) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            ],
            html,
        )
            .into_response(),
        Err(error) => {
            warn!("Could not read account entry document: {}", error);
            StatusCode::NOT_FOUND.into_response()
        }
    }
}

pub async fn run_server(config: AppConfig) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    info!("Starting personal-site Rust Axum backend on port {}", config.port);
    info!("Database path: {:?}", config.db_path);
    info!("Static SPA path: {:?}", config.static_dir);
    info!("Public path: {:?}", config.public_dir);

    let mut db = open_database(&config.db_path)?;

    // Startup SQLite snapshot bootstrap for brand-new bare-metal nodes
    if !config.bootstrap_hub_url.trim().is_empty() {
        let user_count: i64 = {
            let conn = db.lock().await;
            conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0)).unwrap_or(0)
        };
        if user_count == 0 {
            let snap_url = format!(
                "{}/api/snapshot/messages.db",
                config.bootstrap_hub_url.trim_end_matches('/')
            );
            info!("Local DB has 0 users; pulling bootstrap snapshot from {}", snap_url);
            if let Ok(cli) = reqwest::Client::builder().timeout(std::time::Duration::from_secs(15)).build() {
                let mut req = cli.get(&snap_url);
                if !config.admin_pin.is_empty() {
                    req = req.header("x-admin-pin", &config.admin_pin);
                }
                if let Ok(resp) = req.send().await {
                    if resp.status().is_success() {
                        if let Ok(bytes) = resp.bytes().await {
                            if bytes.starts_with(b"SQLite format 3") {
                                drop(db);
                                if std::fs::write(&config.db_path, &bytes).is_ok() {
                                    info!("Bootstrap SQLite snapshot restored ({} bytes)", bytes.len());
                                }
                                db = open_database(&config.db_path)?;
                            }
                        }
                    }
                }
            }
        }
    }

    let jwt_secret = db::resolve_jwt_secret(&db, &config).await;
    let quorum = Arc::new(quorum::QuorumState::new());
    quorum.load_persisted_leases(&db).await;

    let state: SharedState = Arc::new(AppStateInner {
        config: config.clone(),
        db: db.clone(),
        fleet: Arc::new(routes::mesh_api::FleetHubState::new()),
        quorum,
        jwt_secret,
    });

    // Spawn 24h health report background cron (leader-gated + atomic singleton claim)
    tokio::spawn(health::run_scheduled_reporter(state.clone()));

    // Spawn Score-Weighted Quorum Lease Watcher
    quorum::start_quorum_monitor(state.clone());

    // Spawn Tier-2 Doomsday Local SMTP Ingress Gateway for Stalwart Mail Relay
    let gateway_state = state.clone();
    tokio::spawn(async move {
        mail_gateway::start_local_smtp_ingress("127.0.0.1:2525", gateway_state).await;
    });

    // Spawn Tier-2 Periodic Spool Retry & Drain Worker (Exponential Backoff up to 72h)
    routes::mesh_api::start_spool_retry_worker(state.clone());

    // Spawn Native Rust Mail Auto-Responder Engine (Direct IMAP Ingress & SMTP Acknowledgment)
    auto_responder::start_auto_responder(state.clone());

    // Spawn optional native Rust OCI Capacity Allocator addon (ENABLE_OCI_ALLOCATOR=true)
    oci_allocator::start_oci_allocator(state.clone());

    // Spawn optional direct Cloudflare R2 SQLite backup worker (ENABLE_R2_BACKUP=true)
    r2_backup::start_r2_backup_worker(state.clone());

    let write_only_secret_routes = Router::new()
        .route(
            "/resend-api-key",
            post(routes::settings::update_resend_api_key),
        )
        .layer(from_fn_with_state(
            state.clone(),
            middleware::require_admin_session_middleware,
        ));

    // Admin protected sub-router
    let admin_routes = Router::new()
        .route("/messages", get(routes::contact::get_messages))
        .route("/messages/:id", delete(routes::contact::delete_message))
        .route("/upload-picture", post(routes::profile::upload_profile_pic))
        .route("/profile-history", get(routes::profile::get_profile_history))
        .route("/profile-history/:id", delete(routes::profile::delete_profile_pic))
        .route("/select-profile-pic/:id", post(routes::profile::select_profile_pic))
        .route("/use-history-pic/:id", post(routes::profile::select_profile_pic))
        .route("/profile-pic/:id", delete(routes::profile::delete_profile_pic))
        .route("/projects", post(routes::projects::create_project))
        .route("/projects/:id", delete(routes::projects::delete_project))
        .route("/system-stats", get(routes::health_api::get_system_stats))
        .route("/tls-status", get(routes::health_api::get_tls_status))
        .route("/services", get(routes::services_api::list_services))
        .route("/services/:id/action", post(routes::services_api::control_service))
        .route("/cluster/traffic", get(routes::services_api::get_cluster_traffic))
        .route("/cluster/action", post(routes::services_api::execute_cluster_action))
        .route("/access-logs", get(routes::security::get_access_logs))
        .route("/ban-ip", post(routes::security::ban_ip))
        .route("/banned-ips", get(routes::security::get_banned_ips))
        .route("/ban-ip/:ip", delete(routes::security::unban_ip))
        .route("/settings", get(routes::settings::get_settings).post(routes::settings::update_setting))
        .route("/test-email", post(routes::health_api::test_email))
        .route("/health-report/data", get(routes::health_api::get_health_data))
        .route("/health-report/preview", get(routes::health_api::get_health_preview))
        .route("/health-report/send", post(routes::health_api::send_health_report))
        .route("/health-report/status", get(routes::health_api::get_health_status))
        .route("/health-report/config", post(routes::health_api::update_health_config))
        .route("/health-report/errors", get(routes::health_api::get_health_errors))
        .route("/oci-allocator/status", get(routes::health_api::get_oci_status))
        .route("/oci-allocator/trigger", post(routes::health_api::trigger_oci_check))
        .route("/oci-allocator/send-mail", post(routes::health_api::send_oci_digest))
        .route("/oci-allocator/control", post(routes::health_api::control_oci_allocator))
        .merge(write_only_secret_routes)
        .route(
            "/fleet/nodes",
            get(routes::mesh_api::list_nodes).post(routes::mesh_api::register_manual_node),
        )
        .route(
            "/fleet/nodes/:id",
            put(routes::mesh_api::update_node_metadata).delete(routes::mesh_api::forget_node),
        )
        .route("/fleet/purge-dummy", post(routes::mesh_api::purge_dummy_fleet_data))
        .route("/fleet/provision-node", post(routes::mesh_api::provision_bare_metal_node))
        .route("/fleet/telemetry/bedrock", get(routes::health_api::get_bedrock_telemetry))
        .route("/fleet/nodes/:id/command", post(routes::mesh_api::dispatch_command))
        .route("/fleet/nodes/:id/features", post(routes::mesh_api::update_node_features))
        .route("/fleet/nodes/:id/ai/stream", post(routes::mesh_api::stream_ai_prompt))
        .route("/fleet/nodes/:id/ai/load", post(routes::mesh_api::load_model_vram))
        .route("/fleet/nodes/:id/ai/unload", post(routes::mesh_api::unload_model_vram))
        .route("/fleet/nodes/:id/ai/ps", get(routes::mesh_api::get_vram_processes))
        .route("/fleet/nodes/:id/ai/pull", post(routes::mesh_api::pull_model))
        .route("/fleet/chat/messages", get(routes::mesh_api::list_chat_messages).post(routes::mesh_api::send_chat_message))
        .route("/fleet/ai/conversations", get(routes::mesh_api::list_ai_conversations).post(routes::mesh_api::create_ai_conversation))
        .route("/fleet/ai/conversations/:id/messages", get(routes::mesh_api::get_ai_conversation_messages).post(routes::mesh_api::send_ai_conversation_message))
        .route("/fleet/ai/conversations/:id", delete(routes::mesh_api::delete_ai_conversation))
        .route("/fleet/mail-relay/status", get(routes::mesh_api::get_mail_relay_status))
        .route("/fleet/mail-relay/drain", post(routes::mesh_api::trigger_mail_spool_drain))
        .route("/snapshot/:db_name", get(routes::mesh_api::download_snapshot))
        .route(
            "/snapshot/:app_id/:db_name",
            get(routes::store_api::download_app_snapshot).post(routes::store_api::upload_app_snapshot),
        )
        .route(
            "/store/apps",
            get(routes::store_api::list_store_catalog).post(routes::store_api::create_store_app),
        )
        .route(
            "/store/apps/:id",
            put(routes::store_api::update_store_app).delete(routes::store_api::delete_store_app),
        )
        .route("/store/apps/:id/deploy", post(routes::store_api::deploy_store_app))
        .route("/store/apps/:id/rollout", post(routes::store_api::rollout_store_app))
        .route("/store/apps/:id/action", post(routes::store_api::control_store_app))
        .route(
            "/store/apps/:id/secrets",
            get(routes::store_api::list_app_secrets).post(routes::store_api::upsert_app_secret),
        )
        .route("/quorum/status", get(routes::store_api::get_quorum_status))
        .route("/quorum/elect", post(routes::store_api::trigger_quorum_election))
        .route("/quorum/litefs-promote", post(routes::store_api::litefs_promote))
        .route(
            "/quorum/policy",
            get(routes::store_api::get_quorum_policy).post(routes::store_api::update_quorum_policy),
        )
        .route("/auto-responder/config", get(routes::auto_responder_api::get_config).post(routes::auto_responder_api::update_config))
        .route("/auto-responder/preview-html", get(routes::auto_responder_api::get_preview_html))
        .route("/auto-responder/test", post(routes::auto_responder_api::send_test))
        .route("/auto-responder/logs", get(routes::auto_responder_api::get_logs))
        .route("/auto-responder/clear-cooldown", post(routes::auto_responder_api::clear_cooldown))
        .route("/admin/auto-responder/config", get(routes::auto_responder_api::get_config).post(routes::auto_responder_api::update_config))
        .route("/admin/auto-responder/preview-html", get(routes::auto_responder_api::get_preview_html))
        .route("/admin/auto-responder/test", post(routes::auto_responder_api::send_test))
        .route("/admin/auto-responder/logs", get(routes::auto_responder_api::get_logs))
        .route("/admin/auto-responder/clear-cooldown", post(routes::auto_responder_api::clear_cooldown))
        .route(
            "/admin/auto-responder/contacts",
            get(routes::mail_contacts_api::list_contacts).post(routes::mail_contacts_api::create_contact),
        )
        .route(
            "/admin/auto-responder/contacts/:email",
            axum::routing::put(routes::mail_contacts_api::update_contact)
                .delete(routes::mail_contacts_api::delete_contact),
        )
        .route(
            "/admin/auto-responder/contacts/:email/toggle-reply",
            post(routes::mail_contacts_api::toggle_contact_reply),
        )
        .route(
            "/admin/mail/preview",
            post(routes::mail_compose_api::preview_composed_email)
                .layer(axum::extract::DefaultBodyLimit::max(16 * 1024 * 1024)),
        )
        .route(
            "/admin/mail/send",
            post(routes::mail_compose_api::send_composed_email)
                .layer(axum::extract::DefaultBodyLimit::max(16 * 1024 * 1024)),
        )
        .route("/admin/mail/signature", get(routes::mail_compose_api::get_gmail_signature))
        .layer(from_fn_with_state(
            state.clone(),
            middleware::require_admin_middleware,
        ));

    // Public API sub-router (Auth/OIDC routes are served exclusively by standalone `nexus-auth`)
    let api_routes = Router::new()
        .route("/projects", get(routes::projects::list_projects))
        .route("/project-image/:id", get(routes::projects::get_project_image))
        .route("/profile-pic", get(routes::profile::get_current_profile_pic))
        .route("/profile-pic/:id", get(routes::profile::get_profile_pic_by_id))
        .route("/maintenance-status", get(routes::settings::get_maintenance_status))
        .route("/theme-config", get(routes::settings::get_theme_config))
        .route("/track-visit", post(routes::visitors::track_visit))
        .route("/verify-pin", post(routes::security::verify_pin))
        .route("/change-pin", post(routes::security::change_pin))
        .route("/stats", get(routes::health_api::get_node_stats))
        .merge(admin_routes);

    // Dynamic uploads directory
    let uploads_dir = config.public_dir.join("uploads");
    let _ = std::fs::create_dir_all(&uploads_dir);

    // Static fallback SPA service
    let spa_index = config.static_dir.join("index.html");
    let spa_service = if spa_index.exists() {
        ServeDir::new(&config.static_dir).fallback(ServeFile::new(&spa_index))
    } else {
        // Fallback to public if frontend/dist not yet built
        let public_index = config.public_dir.join("index.html");
        ServeDir::new(&config.public_dir).fallback(ServeFile::new(&public_index))
    };

    let app = Router::new()
        .route("/api/mesh/ws", get(routes::mesh_api::handle_mesh_ws))
        .route("/api/mesh/crashes", get(routes::mesh_api::get_mesh_crashes))
        .route("/install.sh", get(routes::mesh_api::serve_install_sh))
        .route("/install.ps1", get(routes::mesh_api::serve_install_ps1))
        .route("/save-message", post(routes::contact::save_message))
        .route("/health", get(routes::health_api::healthz_probe))
        .route("/stats", get(routes::health_api::get_node_stats))
        .nest("/api", api_routes)
        .nest_service("/uploads", ServeDir::new(&uploads_dir))
        .nest_service(
            "/images",
            ServeDir::new(config.public_dir.join("images")),
        )
        .nest_service("/assets", ServeDir::new(config.static_dir.join("assets")))
        .nest_service(
            "/releases",
            ServeDir::new(config.public_dir.join("releases")),
        )
        .nest_service(
            "/admin-assets",
            ServeDir::new(config.public_dir.join("admin-assets")),
        )
        .nest_service(
            "/auth-assets",
            ServeDir::new(config.public_dir.join("auth-assets")),
        )
        .nest_service(
            "/account-assets",
            ServeDir::new(config.public_dir.join("account-assets")),
        )
        .route("/login", get(auth::pages::sso_login_form_page))
        .route("/auth", get(serve_auth_entry))
        .route("/auth/", get(serve_auth_entry))
        .route("/auth.html", get(serve_auth_entry))
        .route("/account", get(serve_account_entry))
        .route("/account/", get(serve_account_entry))
        .route("/account.html", get(serve_account_entry))
        .route("/admin", get(serve_admin_entry))
        .route("/admin.html", get(serve_admin_entry))
        .route("/admin/auth/verify", get(auth::pages::magic_link_page))
        .route("/admin/auth/reset", get(auth::pages::password_reset_page))
        .route("/auth/device", get(auth::pages::device_approval_page))
        .fallback_service(spa_service)
        .layer(from_fn_with_state(
            state.clone(),
            middleware::leader_write_forward_middleware,
        ))
        .layer(axum::middleware::from_fn(middleware::rate_limit_middleware))
        .layer(from_fn_with_state(
            state.clone(),
            middleware::ip_blacklist_middleware,
        ))
        .layer(CorsLayer::permissive())
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], config.port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    info!("Faizal Axum Server successfully listening on http://{}", addr);

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;

    Ok(())
}
