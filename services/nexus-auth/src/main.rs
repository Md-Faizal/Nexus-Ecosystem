//! Standalone Nexus Auth & Account Server (`nexus-auth-server`).
//!
//! Runs in its own isolated container (default port `3003`) so deploying or
//! crashing `nexus-core` (Admin/Store/Quorum/Mesh) never disrupts login, SSO,
//! OIDC, or PAT verification.
//!
//! Serves:
//! - `GET /health`
//! - `/.well-known/openid-configuration`, `/.well-known/jwks.json`, `/oauth/*`
//! - `/api/auth/*`
//! - Static `auth.html`, `auth-assets/`, `account.html`, `account-assets/`

use axum::{
    extract::State,
    http::{header, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use nexus_core::{auth, open_database, AppConfig, AppStateInner, SharedState};
use std::net::SocketAddr;
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tracing::info;

async fn health() -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "healthy": true,
            "service": "nexus-auth",
            "libsql_configured": nexus_libsql::is_configured(),
        })),
    )
}

async fn serve_html(State(state): State<SharedState>, filename: &'static str) -> impl IntoResponse {
    let path = state.config.public_dir.join(filename);
    match tokio::fs::read(&path).await {
        Ok(html) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            ],
            html,
        )
            .into_response(),
        Err(_) => (StatusCode::NOT_FOUND, format!("{filename} not found")).into_response(),
    }
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "nexus_auth_server=info,nexus_core=info,tower_http=info".into()),
        )
        .init();

    let mut config = AppConfig::from_env();
    // Default port for standalone auth service (override via PORT env var)
    if std::env::var("PORT").is_err() {
        config.port = 3003;
    }

    let db = open_database(&config.db_path).expect("failed to open database");
    let jwt_secret = config.jwt_secret.as_bytes().to_vec();
    let state: SharedState = Arc::new(AppStateInner {
        config: config.clone(),
        db,
        fleet: Arc::new(nexus_core::routes::mesh_api::FleetHubState::new()),
        quorum: Arc::new(nexus_core::quorum::QuorumState::new()),
        jwt_secret,
    });

    let public_dir = config.public_dir.clone();
    let auth_fallback = ServeFile::new(public_dir.join("auth.html"));

    let app = Router::new()
        .route("/health", get(health))
        .route(
            "/.well-known/openid-configuration",
            get(auth::oidc::get_openid_configuration),
        )
        .route("/.well-known/jwks.json", get(auth::oidc::get_jwks))
        .route(
            "/oauth/authorize",
            get(auth::oidc::oauth_authorize).post(auth::oidc::oauth_authorize),
        )
        .route("/oauth/token", post(auth::oidc::oauth_token))
        .route(
            "/oauth/userinfo",
            get(auth::oidc::oauth_userinfo).post(auth::oidc::oauth_userinfo),
        )
        .nest("/api/auth", auth::auth_router())
        .route(
            "/account",
            get({
                let s = state.clone();
                move || serve_html(State(s.clone()), "account.html")
            }),
        )
        .route(
            "/account/",
            get({
                let s = state.clone();
                move || serve_html(State(s.clone()), "account.html")
            }),
        )
        .route(
            "/account.html",
            get({
                let s = state.clone();
                move || serve_html(State(s.clone()), "account.html")
            }),
        )
        .nest_service("/auth-assets", ServeDir::new(public_dir.join("auth-assets")))
        .nest_service(
            "/account-assets",
            ServeDir::new(public_dir.join("account-assets")),
        )
        .fallback_service(ServeDir::new(&public_dir).fallback(auth_fallback))
        .layer(CorsLayer::permissive())
        .with_state(state);

    let bind_ip: std::net::IpAddr = std::env::var("BIND_ADDR")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST));
    let addr = SocketAddr::new(bind_ip, config.port);
    info!(%addr, "Starting standalone nexus-auth-server");
    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("serve");
}
