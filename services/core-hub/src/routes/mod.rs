pub mod admin;
pub mod control_plane;
pub mod portfolio;

// Backward-compatible re-exports so existing route paths in lib.rs and tests remain stable
pub use admin::{auto_responder_api, mail_compose_api, mail_contacts_api, security, settings};
pub use control_plane::{health_api, mesh_api, services_api, store_api};
pub use portfolio::{contact, profile, projects, visitors};
