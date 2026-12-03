use crate::auth::crypto::{verify_jwt_with_fallback, TokenClaims};
use crate::config::AppConfig;
use crate::db::DbPool;
use crate::quorum::QuorumState;
use crate::routes::mesh_api::FleetHubState;
use std::sync::Arc;

pub struct AppStateInner {
    pub config: AppConfig,
    pub db: DbPool,
    pub fleet: Arc<FleetHubState>,
    pub quorum: Arc<QuorumState>,
    pub jwt_secret: Vec<u8>,
}

impl AppStateInner {
    pub fn jwt_signing_secret(&self) -> &[u8] {
        &self.jwt_secret
    }

    pub fn verify_jwt_claims(&self, token: &str) -> Result<TokenClaims, String> {
        verify_jwt_with_fallback(token, &self.jwt_secret, self.config.admin_pin.as_bytes())
    }
}

pub type SharedState = Arc<AppStateInner>;
