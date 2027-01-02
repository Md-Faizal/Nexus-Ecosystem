use rusqlite::{params, Connection, OpenFlags, Result};
use std::path::Path;
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{error, info, warn};

pub type DbPool = Arc<Mutex<Connection>>;

pub fn open_database(path: &Path) -> Result<DbPool> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    // LiteFS read-only replica nodes contain a `.primary` file in the FUSE mount dir.
    // Skip WAL/DDL writes on replicas so standby nodes can mount the live replicated DB.
    let is_litefs_replica = path
        .parent()
        .map(|p| p.join(".primary").exists())
        .unwrap_or(false);

    if is_litefs_replica {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
        )?;
        let _ = conn.execute_batch(
            "PRAGMA busy_timeout=5000;
             PRAGMA temp_store=MEMORY;
             PRAGMA cache_size=-16000;
             PRAGMA mmap_size=0;",
        );
        info!(
            "Connected to read-only LiteFS SQLite replica at {:?} (skipping init_schema)",
            path
        );
        return Ok(Arc::new(Mutex::new(conn)));
    }

    let conn = Connection::open(path)?;
    let _ = conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         PRAGMA busy_timeout=5000;
         PRAGMA temp_store=MEMORY;
         PRAGMA cache_size=-16000;
         PRAGMA mmap_size=0;
         PRAGMA wal_autocheckpoint=1000;",
    );
    if let Err(err) = init_schema(&conn) {
        let msg = err.to_string().to_lowercase();
        if msg.contains("readonly") || msg.contains("read-only") {
            warn!(
                "Skipping init_schema on read-only SQLite database at {:?}: {}",
                path, err
            );
        } else {
            return Err(err);
        }
    }
    info!("Connected to SQLite database (WAL) at {:?}", path);
    Ok(Arc::new(Mutex::new(conn)))
}

fn init_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS messages (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            email TEXT NOT NULL,
            subject TEXT NOT NULL,
            message TEXT NOT NULL,
            ip_address TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT
        );

        CREATE TABLE IF NOT EXISTS profile_pictures (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            value BLOB,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS visitors (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            ip TEXT,
            user_agent TEXT,
            path TEXT,
            timestamp DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS projects (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            title TEXT,
            description TEXT,
            image_blob BLOB,
            link TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS access_logs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            ip TEXT,
            status TEXT,
            timestamp DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS banned_ips (
            ip TEXT PRIMARY KEY,
            reason TEXT,
            timestamp DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS health_reports (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            timestamp DATETIME DEFAULT CURRENT_TIMESTAMP,
            recipient TEXT,
            overall_health TEXT,
            error_count INTEGER,
            trigger_source TEXT,
            delivery_status TEXT,
            details TEXT
        );

        CREATE TABLE IF NOT EXISTS cluster_nodes (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            role TEXT NOT NULL DEFAULT 'PRIMARY',
            provider TEXT NOT NULL DEFAULT 'Custom',
            ip_internal TEXT NOT NULL,
            ip_public TEXT,
            ssh_target TEXT,
            status TEXT DEFAULT 'ONLINE',
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS cluster_services (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            description TEXT,
            category TEXT NOT NULL DEFAULT 'core',
            group_label TEXT NOT NULL DEFAULT 'General',
            node_target TEXT NOT NULL DEFAULT 'all',
            port INTEGER,
            control_type TEXT NOT NULL DEFAULT 'docker',
            serving_state TEXT NOT NULL DEFAULT 'active',
            traffic_route TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS system_metrics_history (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            timestamp DATETIME DEFAULT CURRENT_TIMESTAMP,
            node_id TEXT NOT NULL,
            cpu_percent REAL NOT NULL,
            ram_percent REAL NOT NULL,
            ram_used_bytes INTEGER NOT NULL,
            ram_total_bytes INTEGER NOT NULL,
            disk_percent REAL NOT NULL,
            disk_used_bytes INTEGER NOT NULL DEFAULT 0,
            disk_total_bytes INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS http_request_logs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            timestamp DATETIME DEFAULT CURRENT_TIMESTAMP,
            status_code INTEGER NOT NULL,
            path TEXT,
            ip TEXT
        );

        CREATE TABLE IF NOT EXISTS fleet_chat_messages (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            chat_id TEXT NOT NULL DEFAULT 'global',
            sender_id TEXT NOT NULL,
            sender_name TEXT NOT NULL,
            recipient_id TEXT,
            content TEXT NOT NULL,
            message_type TEXT NOT NULL DEFAULT 'text',
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS fleet_ai_conversations (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            target_node_id TEXT NOT NULL,
            model TEXT NOT NULL,
            system_prompt TEXT,
            temperature REAL DEFAULT 0.7,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS fleet_ai_messages (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            conversation_id TEXT NOT NULL,
            role TEXT NOT NULL,
            content TEXT NOT NULL,
            node_id TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS fleet_nodes_history (
            node_id TEXT PRIMARY KEY,
            hostname TEXT NOT NULL,
            os TEXT NOT NULL,
            os_version TEXT,
            arch TEXT NOT NULL,
            agent_version TEXT NOT NULL,
            source TEXT NOT NULL DEFAULT 'agent',
            status TEXT NOT NULL DEFAULT 'offline',
            last_seen DATETIME DEFAULT CURRENT_TIMESTAMP,
            last_telemetry TEXT,
            last_models TEXT
        );

        CREATE TABLE IF NOT EXISTS fleet_crash_reports (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            crash_id TEXT UNIQUE NOT NULL,
            node_id TEXT NOT NULL,
            hostname TEXT,
            agent_version TEXT,
            os TEXT,
            arch TEXT,
            component TEXT,
            kind TEXT,
            message TEXT NOT NULL,
            location TEXT,
            backtrace TEXT,
            recovered INTEGER NOT NULL DEFAULT 0,
            restart_attempt INTEGER NOT NULL DEFAULT 0,
            occurred_at TEXT NOT NULL,
            received_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        -- Resilient Out-of-Band Mail Spool (Store-and-Forward DTN Buffer)
        CREATE TABLE IF NOT EXISTS mail_spool (
            id TEXT PRIMARY KEY,
            recipient TEXT NOT NULL,
            subject TEXT NOT NULL,
            html_body TEXT NOT NULL,
            text_body TEXT,
            message_type TEXT NOT NULL DEFAULT 'general',
            status TEXT NOT NULL DEFAULT 'pending',
            priority INTEGER NOT NULL DEFAULT 5,
            attempts INTEGER NOT NULL DEFAULT 0,
            max_attempts INTEGER NOT NULL DEFAULT 8,
            carrier_type TEXT DEFAULT 'mesh_auto',
            last_error TEXT,
            dispatched_by TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            scheduled_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            sent_at DATETIME
        );

        -- Nexus Auth Core Tables
        CREATE TABLE IF NOT EXISTS users (
            id TEXT PRIMARY KEY,
            email TEXT UNIQUE NOT NULL,
            username TEXT UNIQUE,
            full_name TEXT NOT NULL,
            avatar_url TEXT,
            password_hash TEXT,
            security_question TEXT,
            security_answer_hash TEXT,
            role TEXT NOT NULL DEFAULT 'admin',
            status TEXT NOT NULL DEFAULT 'active',
            token_version INTEGER NOT NULL DEFAULT 1,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS user_oauth_accounts (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            provider TEXT NOT NULL,
            provider_user_id TEXT NOT NULL,
            provider_email TEXT,
            provider_picture TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(provider, provider_user_id)
        );

        CREATE TABLE IF NOT EXISTS auth_codes (
            id TEXT PRIMARY KEY,
            email TEXT NOT NULL,
            code_hash TEXT NOT NULL,
            code_type TEXT NOT NULL,
            metadata TEXT,
            attempts INTEGER DEFAULT 0,
            expires_at DATETIME NOT NULL,
            used_at DATETIME,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS user_devices (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            device_name TEXT NOT NULL,
            device_type TEXT NOT NULL,
            client_app TEXT NOT NULL,
            ip_address TEXT,
            last_seen DATETIME DEFAULT CURRENT_TIMESTAMP,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS refresh_tokens (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            device_id TEXT REFERENCES user_devices(id) ON DELETE SET NULL,
            family_id TEXT NOT NULL,
            token_hash TEXT NOT NULL,
            is_revoked INTEGER DEFAULT 0,
            expires_at DATETIME NOT NULL,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS api_tokens (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            name TEXT NOT NULL,
            token_prefix TEXT NOT NULL,
            token_hash TEXT NOT NULL,
            scopes TEXT NOT NULL DEFAULT '["*"]',
            last_used_at DATETIME,
            expires_at DATETIME,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS device_codes (
            device_code TEXT PRIMARY KEY,
            user_code TEXT UNIQUE NOT NULL,
            user_id TEXT REFERENCES users(id),
            status TEXT NOT NULL DEFAULT 'pending',
            expires_at DATETIME NOT NULL,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS auth_audit_log (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id TEXT,
            event TEXT NOT NULL,
            ip_address TEXT,
            user_agent TEXT,
            status TEXT NOT NULL,
            details TEXT,
            timestamp DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        -- Ecosystem Applications Registry (Where Nexus Account can be used)
        CREATE TABLE IF NOT EXISTS auth_registered_apps (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            slug TEXT UNIQUE NOT NULL,
            description TEXT,
            client_secret_hash TEXT,
            allowed_redirect_uris TEXT NOT NULL DEFAULT '[]',
            allowed_scopes TEXT NOT NULL DEFAULT '["profile:read"]',
            icon_url TEXT,
            is_first_party INTEGER NOT NULL DEFAULT 1,
            is_enabled INTEGER NOT NULL DEFAULT 1,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        -- User Delegated Permissions & Grants per App
        CREATE TABLE IF NOT EXISTS auth_user_grants (
            id TEXT PRIMARY KEY,
            user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            app_id TEXT NOT NULL REFERENCES auth_registered_apps(id) ON DELETE CASCADE,
            granted_scopes TEXT NOT NULL DEFAULT '["profile:read"]',
            is_revoked INTEGER NOT NULL DEFAULT 0,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            last_used_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(user_id, app_id)
        );

        CREATE INDEX IF NOT EXISTS idx_metrics_hist_ts ON system_metrics_history(timestamp);
        CREATE INDEX IF NOT EXISTS idx_http_req_ts ON http_request_logs(timestamp);
        CREATE INDEX IF NOT EXISTS idx_fleet_chat_id ON fleet_chat_messages(chat_id, created_at);
        CREATE INDEX IF NOT EXISTS idx_fleet_ai_conv_id ON fleet_ai_messages(conversation_id);
        CREATE INDEX IF NOT EXISTS idx_fleet_crash_node_ts ON fleet_crash_reports(node_id, occurred_at);
        CREATE INDEX IF NOT EXISTS idx_users_email ON users(email);
        CREATE INDEX IF NOT EXISTS idx_users_username ON users(username);
        CREATE INDEX IF NOT EXISTS idx_auth_codes_lookup ON auth_codes(email, code_type, used_at);
        CREATE INDEX IF NOT EXISTS idx_api_tokens_hash ON api_tokens(token_hash);
        CREATE INDEX IF NOT EXISTS idx_device_codes_user ON device_codes(user_code, status);
        CREATE INDEX IF NOT EXISTS idx_registered_apps_slug ON auth_registered_apps(slug);
        CREATE INDEX IF NOT EXISTS idx_user_grants_lookup ON auth_user_grants(user_id, app_id, is_revoked);
        CREATE INDEX IF NOT EXISTS idx_mail_spool_pending ON mail_spool (status, priority, scheduled_at);

        -- Mail Auto-Responder Cooldown & Ingress Audit
        CREATE TABLE IF NOT EXISTS mail_responder_cooldown (
            sender_email TEXT PRIMARY KEY,
            last_replied_at DATETIME NOT NULL,
            reply_count INTEGER DEFAULT 1
        );

        CREATE TABLE IF NOT EXISTS mail_responder_logs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            message_id TEXT,
            sender_email TEXT,
            subject TEXT,
            action TEXT,
            timestamp DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE INDEX IF NOT EXISTS idx_responder_sender ON mail_responder_cooldown(sender_email);

        -- Mail Contact Book (auto-recorded senders + per-contact auto-reply overrides)
        CREATE TABLE IF NOT EXISTS mail_contacts (
            email TEXT PRIMARY KEY,
            name TEXT NOT NULL DEFAULT '',
            notes TEXT NOT NULL DEFAULT '',
            tags TEXT NOT NULL DEFAULT '',
            auto_reply_mode TEXT NOT NULL DEFAULT 'auto',
            is_system INTEGER NOT NULL DEFAULT 0,
            received_count INTEGER NOT NULL DEFAULT 0,
            replied_count INTEGER NOT NULL DEFAULT 0,
            last_subject TEXT NOT NULL DEFAULT '',
            last_seen_at TEXT,
            last_replied_at TEXT,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            updated_at TEXT DEFAULT CURRENT_TIMESTAMP
        );

        -- Unified Nexus Store Catalog (Docker + SQLite Workloads)
        CREATE TABLE IF NOT EXISTS store_apps (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            description TEXT NOT NULL,
            category TEXT NOT NULL DEFAULT 'app',
            docker_image TEXT NOT NULL,
            supported_arches_json TEXT NOT NULL DEFAULT '["x86_64"]',
            ports_json TEXT NOT NULL DEFAULT '[]',
            sqlite_db_paths_json TEXT NOT NULL DEFAULT '[]',
            save_dirs_json TEXT NOT NULL DEFAULT '[]',
            min_ram_mb INTEGER NOT NULL DEFAULT 128,
            requires_public_ip INTEGER NOT NULL DEFAULT 0,
            oidc_app_id TEXT,
            failover_policy TEXT NOT NULL DEFAULT 'cloud_first',
            version TEXT NOT NULL DEFAULT 'latest',
            is_core_three INTEGER NOT NULL DEFAULT 0,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS node_installed_apps (
            node_id TEXT NOT NULL,
            app_id TEXT NOT NULL REFERENCES store_apps(id) ON DELETE CASCADE,
            installed_version TEXT NOT NULL DEFAULT 'latest',
            container_status TEXT NOT NULL DEFAULT 'installed',
            last_synced_epoch INTEGER NOT NULL DEFAULT 0,
            db_sha256 TEXT,
            last_synced_at DATETIME,
            serving_port INTEGER,
            is_active_writer INTEGER NOT NULL DEFAULT 0,
            pending_upgrade_version TEXT,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (node_id, app_id)
        );

        CREATE TABLE IF NOT EXISTS quorum_leases (
            scope TEXT PRIMARY KEY,
            leader_node_id TEXT NOT NULL,
            leader_tier TEXT NOT NULL,
            term INTEGER NOT NULL DEFAULT 1,
            db_epoch INTEGER NOT NULL DEFAULT 0,
            score REAL NOT NULL DEFAULT 0.0,
            all_clouds_dark INTEGER NOT NULL DEFAULT 0,
            expires_at DATETIME NOT NULL,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS singleton_jobs (
            job_key TEXT NOT NULL,
            run_date TEXT NOT NULL,
            owner_node TEXT NOT NULL,
            term INTEGER NOT NULL DEFAULT 0,
            claimed_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (job_key, run_date)
        );

        CREATE TABLE IF NOT EXISTS store_app_secrets (
            app_id TEXT NOT NULL,
            env_key TEXT NOT NULL,
            env_value TEXT NOT NULL,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (app_id, env_key)
        );

        CREATE TABLE IF NOT EXISTS db_sync_snapshots (
            app_id TEXT NOT NULL,
            db_name TEXT NOT NULL,
            epoch INTEGER NOT NULL DEFAULT 1,
            sha256 TEXT NOT NULL,
            size_bytes INTEGER NOT NULL DEFAULT 0,
            source_node_id TEXT NOT NULL,
            storage_uri TEXT NOT NULL,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (app_id, db_name)
        );
        "#,
    )?;

    // Safe migrations for mail_spool resilience enhancements
    let _ = conn.execute("ALTER TABLE mail_spool ADD COLUMN scheduled_at DATETIME DEFAULT CURRENT_TIMESTAMP", []);
    let _ = conn.execute("ALTER TABLE mail_spool ADD COLUMN carrier_type TEXT DEFAULT 'mesh_auto'", []);

    // Safe migration for central synced 4-digit unlock PIN
    let _ = conn.execute("ALTER TABLE users ADD COLUMN pin_hash TEXT", []);

    // Distinguish manually registered placeholders, agents, Android witnesses and backend records.
    let _ = conn.execute(
        "ALTER TABLE fleet_nodes_history ADD COLUMN source TEXT NOT NULL DEFAULT 'agent'",
        [],
    );

    // Safe migrations for Steam-style Nexus Storefront rich metadata
    let _ = conn.execute("ALTER TABLE store_apps ADD COLUMN long_description TEXT NOT NULL DEFAULT ''", []);
    let _ = conn.execute("ALTER TABLE store_apps ADD COLUMN developer TEXT NOT NULL DEFAULT 'Md Faizal'", []);
    let _ = conn.execute("ALTER TABLE store_apps ADD COLUMN changelog TEXT NOT NULL DEFAULT ''", []);
    let _ = conn.execute("ALTER TABLE store_apps ADD COLUMN tags_json TEXT NOT NULL DEFAULT '[]'", []);
    let _ = conn.execute("ALTER TABLE store_apps ADD COLUMN disk_size_mb INTEGER NOT NULL DEFAULT 256", []);
    let _ = conn.execute("ALTER TABLE store_apps ADD COLUMN launch_url TEXT", []);
    let _ = conn.execute("ALTER TABLE store_apps ADD COLUMN repo_url TEXT", []);

    // Seed default settings if missing
    let defaults = [
        ("maintenance_mode", "false"),
        ("notification_email", ""),
        ("site_theme", "classic"),
        ("report_recipient_email", "me@faizal.uk"),
        ("report_enabled", "true"),
        ("report_time", "08:00"),
        ("resend_api_key", ""),
        ("mail_active_tier", "tier1"),
        ("mail_preferred_cloud", "resend"),
        ("edge_failover_policy", "outage_only"),
        ("overflow_cpu_threshold_pct", "85.0"),
        ("overflow_ram_threshold_pct", "85.0"),
        ("overflow_fitness_floor", "45.0"),
        ("mesh_require_pat", "false"),
        ("cloudflare_failover_mode", "api_tunnel_and_ipv6"),
    ];

    for (k, v) in defaults {
        let _ = conn.execute(
            "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
            params![k, v],
        );
    }

    // Ensure a durable 64-char JWT signing secret exists in settings for cluster-wide JWT continuity
    let existing_jwt_secret: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'nexus_jwt_secret'",
            [],
            |r| r.get(0),
        )
        .ok();
    if existing_jwt_secret
        .as_deref()
        .map(|s| s.trim().is_empty())
        .unwrap_or(true)
    {
        let generated = crate::auth::crypto::generate_random_token(32);
        let _ = conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('nexus_jwt_secret', ?1)",
            params![generated],
        );
    }

    // Seed Store apps catalog with current x86_64 Docker + SQLite workloads
    seed_store_apps(conn)?;

    // Seed initial projects if table is empty
    let project_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM projects",
        [],
        |row| row.get(0),
    ).unwrap_or(0);

    if project_count == 0 {
        let initial_projects = [
            ("Heritage Manufacturing Operations", "Overseeing daily production at UCA — maintaining traditional ayurvedic methods while ensuring modern quality standards.", "https://faizal.uk"),
            ("Digital Modernization", "Introduced inventory management systems, production tracking, and data analytics to streamline business operations.", "https://faizal.uk"),
            ("Market Expansion & Branding", "Developed new packaging and branding strategies to expand UCA’s reach while staying true to its legacy.", "https://faizal.uk"),
        ];

        for (title, desc, link) in initial_projects {
            let _ = conn.execute(
                "INSERT INTO projects (title, description, link) VALUES (?1, ?2, ?3)",
                params![title, desc, link],
            );
        }
    }

    // Seed default first-party ecosystem applications if empty
    let app_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM auth_registered_apps",
        [],
        |row| row.get(0),
    ).unwrap_or(0);

    if app_count == 0 {
        let initial_apps = [
            ("app_macos_suite", "macOS Business Suite", "macos-suite", "Production billing, orders, ERP and inventory operations.", "[\"https://mac.faizal.uk/callback\", \"http://localhost:5173/callback\"]", "[\"profile:read\", \"business:read\", \"business:write\"]", 1),
            ("app_nexus_cli", "Nexus Fleet CLI Agent", "nexus-cli", "Autonomous node telemetry daemon, AI compute bridge and remote console.", "[\"http://localhost:3002/callback\"]", "[\"profile:read\", \"fleet:read\", \"fleet:control\", \"ai:compute\"]", 1),
            ("app_zentra", "Zentra Analytics Dashboard", "zentra-analytics", "Deep business intelligence, revenue metrics, and customer pattern analysis.", "[\"https://zentra.faizal.uk/callback\"]", "[\"profile:read\", \"business:read\"]", 1),
            ("app_wife_mobile", "Wife Mobile Companion", "wife-companion", "Secure mobile interface for live orders, notifications, and store status.", "[\"nexus-mobile://auth-callback\"]", "[\"profile:read\", \"business:read\"]", 1),
            ("app_minecraft", "Minecraft Cloud Gateway", "minecraft-portal", "Distributed server orchestrator and edge tunnel management console.", "[\"https://minecraft.faizal.uk/callback\"]", "[\"profile:read\", \"minecraft:admin\"]", 1),
            ("app_web_admin", "Nexus Master Admin Console", "web-admin", "Central fleet commanding, IP firewalling, and identity governance.", "[\"https://faizal.uk/admin\", \"http://localhost:5173/admin\"]", "[\"*\"]", 1),
            ("app_stalwart_mail", "Stalwart Mail Server", "stalwart-mail", "Enterprise ESMTP/IMAP mail stack and automated notifications.", "[\"https://mail.faizal.uk/auth/oidc/callback\", \"https://mail.faizal.uk/oauth/callback\", \"https://faizal.uk/callback\"]", "[\"openid\", \"email\", \"profile\", \"profile:read\", \"mail:send\"]", 1),
            ("app_threater", "Threater Virtual Cinema", "threater", "3D IMAX virtual cinema and multiplayer watch-party side project (faizal.uk/fun).", "[\"https://faizal.uk/fun/\", \"https://faizal.uk/fun\"]", "[\"profile:read\"]", 1),
        ];

        for (id, name, slug, desc, uris, scopes, first_party) in initial_apps {
            let _ = conn.execute(
                r#"
                INSERT INTO auth_registered_apps (id, name, slug, description, allowed_redirect_uris, allowed_scopes, is_first_party, is_enabled)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1)
                "#,
                params![id, name, slug, desc, uris, scopes, first_party],
            );
        }
    }

    // Pre-seed canonical owner account if users table is empty
    let user_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM users",
        [],
        |row| row.get(0),
    ).unwrap_or(0);

    if user_count == 0 {
        // Pre-seed canonical owner identity for seamless zero-setup parity
        let _ = conn.execute(
            r#"
            INSERT OR IGNORE INTO users (id, email, username, full_name, avatar_url, role, status, token_version)
            VALUES (?1, ?2, ?3, ?4, ?5, 'owner', 'active', 1)
            "#,
            params![
                "admin_auth",
                "fazztronic@gmail.com",
                "faizal",
                "Mohammad Faizal",
                "https://lh3.googleusercontent.com/a/ACg8ocJZmpS8N2hlKJWhusmi0LwY6fAfvjg6mX-9u4pmOsMU6Rl-u6clVw=s96-c"
            ],
        );
    }

    Ok(())
}

pub async fn is_ip_banned(db: &DbPool, ip: &str) -> bool {
    let conn = db.lock().await;
    let mut stmt = match conn.prepare("SELECT 1 FROM banned_ips WHERE ip = ?1") {
        Ok(s) => s,
        Err(_) => return false,
    };
    stmt.exists(params![ip]).unwrap_or(false)
}

pub async fn track_visitor(db: &DbPool, ip: &str, user_agent: &str, path: &str) {
    let conn = db.lock().await;
    if let Err(e) = conn.execute(
        "INSERT INTO visitors (ip, user_agent, path) VALUES (?1, ?2, ?3)",
        params![ip, user_agent, path],
    ) {
        if is_readonly_db_error(&e) {
            tracing::debug!("Skipping visitor tracking write on read-only replica: {}", e);
        } else {
            error!("Visitor tracking error: {}", e);
        }
    }
}

/// Returns true when SQLite reports a read-only database (expected on LiteFS replicas).
pub fn is_readonly_db_error(err: &rusqlite::Error) -> bool {
    let msg = err.to_string().to_lowercase();
    msg.contains("readonly") || msg.contains("read-only")
}

/// Retries a transient SQLITE_BUSY / SQLITE_LOCKED operation up to 3 times with short backoff.
pub async fn retry_on_busy<T, F>(mut op: F) -> rusqlite::Result<T>
where
    F: FnMut() -> rusqlite::Result<T>,
{
    let delays_ms = [25u64, 75, 175];
    let mut attempt = 0usize;
    loop {
        match op() {
            Ok(val) => return Ok(val),
            Err(err) if attempt < delays_ms.len() => {
                let msg = err.to_string().to_lowercase();
                if msg.contains("busy") || msg.contains("locked") {
                    tokio::time::sleep(std::time::Duration::from_millis(delays_ms[attempt])).await;
                    attempt += 1;
                    continue;
                }
                return Err(err);
            }
            Err(err) => return Err(err),
        }
    }
}

pub async fn get_setting(db: &DbPool, key: &str) -> Option<String> {
    let conn = db.lock().await;
    conn.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        params![key],
        |row| row.get::<_, String>(0),
    ).ok()
}

pub async fn set_setting(db: &DbPool, key: &str, value: &str) -> Result<()> {
    let conn = db.lock().await;
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
        params![key, value],
    )?;
    Ok(())
}

// ─── Resilient Out-of-Band Mail Spool (Store-and-Forward DTN Buffer) ──────────

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SpoolEntry {
    pub id: String,
    pub recipient: String,
    pub subject: String,
    pub html_body: String,
    pub text_body: Option<String>,
    pub message_type: String,
    pub status: String,
    pub priority: i32,
    pub attempts: i32,
    pub max_attempts: i32,
    pub last_error: Option<String>,
    pub dispatched_by: Option<String>,
    pub created_at: Option<String>,
    pub sent_at: Option<String>,
}

pub async fn enqueue_mail_spool(
    db: &DbPool,
    id: &str,
    recipient: &str,
    subject: &str,
    html_body: &str,
    text_body: Option<&str>,
    message_type: &str,
    priority: i32,
    last_error: Option<&str>,
) -> Result<()> {
    let conn = db.lock().await;
    conn.execute(
        r#"
        INSERT OR REPLACE INTO mail_spool (id, recipient, subject, html_body, text_body, message_type, status, priority, attempts, max_attempts, last_error, created_at, scheduled_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7, 0, 5, ?8, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
        "#,
        params![id, recipient, subject, html_body, text_body, message_type, priority, last_error],
    )?;
    Ok(())
}

pub async fn mark_mail_spool_sent(
    db: &DbPool,
    id: &str,
    dispatched_by: &str,
) -> Result<()> {
    let conn = db.lock().await;
    conn.execute(
        "UPDATE mail_spool SET status = 'sent', sent_at = CURRENT_TIMESTAMP, dispatched_by = ?1 WHERE id = ?2",
        params![dispatched_by, id],
    )?;
    Ok(())
}

pub async fn mark_mail_spool_relaying(
    db: &DbPool,
    id: &str,
    node_id: &str,
) -> Result<()> {
    let conn = db.lock().await;
    conn.execute(
        "UPDATE mail_spool SET status = 'relaying', dispatched_by = ?1, attempts = attempts + 1 WHERE id = ?2",
        params![node_id, id],
    )?;
    Ok(())
}

pub async fn mark_mail_spool_failed(
    db: &DbPool,
    id: &str,
    error: &str,
) -> Result<()> {
    let conn = db.lock().await;
    // Exponential backoff schedule:
    // Attempt 1: +2m, Attempt 2: +8m, Attempt 3: +30m, Attempt 4: +2h, Attempt 5: +6h, Attempt 6+: +12h (up to 72h total retention)
    conn.execute(
        r#"
        UPDATE mail_spool 
        SET status = CASE WHEN attempts + 1 >= max_attempts THEN 'exhausted' ELSE 'pending' END,
            attempts = attempts + 1,
            last_error = ?1,
            scheduled_at = datetime('now', CASE attempts
                WHEN 0 THEN '+2 minutes'
                WHEN 1 THEN '+8 minutes'
                WHEN 2 THEN '+30 minutes'
                WHEN 3 THEN '+2 hours'
                WHEN 4 THEN '+6 hours'
                ELSE '+12 hours'
            END)
        WHERE id = ?2
        "#,
        params![error, id],
    )?;
    Ok(())
}

pub async fn get_pending_spool(db: &DbPool, limit: usize) -> Result<Vec<SpoolEntry>> {
    let conn = db.lock().await;
    let mut stmt = conn.prepare(
        r#"
        SELECT id, recipient, subject, html_body, text_body, message_type, status, priority, attempts, max_attempts, last_error, dispatched_by, created_at, sent_at
        FROM mail_spool
        WHERE status = 'pending' AND scheduled_at <= CURRENT_TIMESTAMP
        ORDER BY priority ASC, created_at ASC
        LIMIT ?1
        "#,
    )?;

    let rows = stmt.query_map(params![limit as i64], |row| {
        Ok(SpoolEntry {
            id: row.get(0)?,
            recipient: row.get(1)?,
            subject: row.get(2)?,
            html_body: row.get(3)?,
            text_body: row.get(4)?,
            message_type: row.get(5)?,
            status: row.get(6)?,
            priority: row.get(7)?,
            attempts: row.get(8)?,
            max_attempts: row.get(9)?,
            last_error: row.get(10)?,
            dispatched_by: row.get(11)?,
            created_at: row.get(12)?,
            sent_at: row.get(13)?,
        })
    })?;

    let mut entries = Vec::new();
    for r in rows {
        if let Ok(entry) = r {
            entries.push(entry);
        }
    }
    Ok(entries)
}

pub async fn get_node_relay_success_rate(db: &DbPool, node_id: &str) -> f32 {
    let conn = db.lock().await;
    let total: i64 = conn.query_row(
        "SELECT COUNT(*) FROM mail_spool WHERE dispatched_by = ?1",
        params![node_id],
        |r| r.get(0),
    ).unwrap_or(0);

    if total == 0 {
        return 85.0; // Baseline default for unproven nodes
    }

    let sent: i64 = conn.query_row(
        "SELECT COUNT(*) FROM mail_spool WHERE dispatched_by = ?1 AND status = 'sent'",
        params![node_id],
        |r| r.get(0),
    ).unwrap_or(0);

    (sent as f32 / total as f32 * 100.0).clamp(0.0, 100.0)
}

pub async fn get_spool_stats(db: &DbPool) -> rusqlite::Result<(i64, i64, i64)> {
    let conn = db.lock().await;
    let pending: i64 = conn.query_row(
        "SELECT COUNT(*) FROM mail_spool WHERE status = 'pending' OR status = 'relaying'",
        [],
        |r| r.get(0),
    )?;

    let sent: i64 = conn.query_row(
        "SELECT COUNT(*) FROM mail_spool WHERE status = 'sent'",
        [],
        |r| r.get(0),
    )?;

    let failed: i64 = conn.query_row(
        "SELECT COUNT(*) FROM mail_spool WHERE status = 'failed'",
        [],
        |r| r.get(0),
    )?;

    Ok((pending, sent, failed))
}

pub async fn is_mail_responder_cooldown(db: &DbPool, email: &str, cooldown_days: i64) -> bool {
    let email_lower = email.to_lowercase();
    let conn = db.lock().await;
    let mut stmt = match conn.prepare(
        "SELECT last_replied_at FROM mail_responder_cooldown WHERE sender_email = ?1",
    ) {
        Ok(s) => s,
        Err(_) => return false,
    };

    let res: Result<String, _> = stmt.query_row(params![email_lower], |row| row.get(0));
    if let Ok(last_str) = res {
        if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(&last_str) {
            let last_utc = parsed.with_timezone(&chrono::Utc);
            let cutoff = chrono::Utc::now() - chrono::Duration::days(cooldown_days);
            return last_utc > cutoff;
        } else if let Ok(parsed_naive) = chrono::NaiveDateTime::parse_from_str(&last_str, "%Y-%m-%d %H:%M:%S") {
            let last_utc = chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(parsed_naive, chrono::Utc);
            let cutoff = chrono::Utc::now() - chrono::Duration::days(cooldown_days);
            return last_utc > cutoff;
        }
    }
    false
}

pub async fn record_mail_responder_reply(db: &DbPool, email: &str) -> Result<()> {
    let email_lower = email.to_lowercase();
    let now = chrono::Utc::now().to_rfc3339();
    let conn = db.lock().await;
    conn.execute(
        r#"
        INSERT INTO mail_responder_cooldown (sender_email, last_replied_at, reply_count)
        VALUES (?1, ?2, 1)
        ON CONFLICT(sender_email) DO UPDATE SET
            last_replied_at = excluded.last_replied_at,
            reply_count = reply_count + 1
        "#,
        params![email_lower, now],
    )?;
    Ok(())
}

pub async fn log_mail_responder_event(
    db: &DbPool,
    msg_id: &str,
    email: &str,
    subject: &str,
    action: &str,
) -> Result<()> {
    let conn = db.lock().await;
    conn.execute(
        "INSERT INTO mail_responder_logs (message_id, sender_email, subject, action) VALUES (?1, ?2, ?3, ?4)",
        params![msg_id, email, subject, action],
    )?;
    Ok(())
}

fn seed_store_apps(conn: &Connection) -> Result<()> {
    let apps = [
        (
            "personal-site-rust",
            "Personal Site & Nexus Core Hub",
            "Portfolio, Nexus Central Auth IdP, Fleet Control Plane, and Admin Console.",
            "core",
            "ghcr.io/md-faizal/personal-site-rust:latest",
            r#"["x86_64"]"#,
            r#"[{"host_port":3002,"container_port":3002,"protocol":"http","public_tunnel":true}]"#,
            r#"["messages.db","cluster_hub.db"]"#,
            r#"[]"#,
            64i64,
            0i64,
            Some("app_web_admin"),
            "cloud_first",
            "0.1.0",
            1i64,
        ),
        (
            "nexus-auth",
            "Nexus Auth & Account IdP",
            "Standalone OIDC/SSO identity provider, WebAuthn/Passkeys, OTP, Magic Links, and Account Center.",
            "core",
            "ghcr.io/md-faizal/nexus-auth:latest",
            r#"["x86_64"]"#,
            r#"[{"host_port":3003,"container_port":3003,"protocol":"http","public_tunnel":true}]"#,
            r#"["messages.db"]"#,
            r#"[]"#,
            48i64,
            0i64,
            Some("app_web_admin"),
            "cloud_first",
            "1.0.0",
            1i64,
        ),
        (
            "nexus-docs",
            "Nexus Docs Hub & Handbook",
            "Central documentation portal and static Nexus Fleet engineering handbook.",
            "core",
            "ghcr.io/md-faizal/nexus-docs:latest",
            r#"["x86_64"]"#,
            r#"[{"host_port":4301,"container_port":80,"protocol":"http","public_tunnel":true}]"#,
            r#"[]"#,
            r#"[]"#,
            32i64,
            0i64,
            Some("app_web_admin"),
            "cloud_first",
            "1.0.0",
            1i64,
        ),
        (
            "macos-server",
            "macOS Business Suite",
            "Interactive macOS business desktop, ERP, billing, and orders platform.",
            "core",
            "ghcr.io/md-faizal/macos-server:latest",
            r#"["x86_64"]"#,
            r#"[{"host_port":3001,"container_port":3001,"protocol":"http","public_tunnel":true}]"#,
            r#"["MacOS.db"]"#,
            r#"[]"#,
            256i64,
            0i64,
            Some("app_macos_suite"),
            "cloud_first",
            "1.0.0",
            1i64,
        ),
        (
            "stalwart-mail",
            "Stalwart Mail Server",
            "Enterprise IMAP/JMAP/SMTP mail server (cloud-active; local read/Resend-outbound snapshot during total blackout).",
            "core",
            "stalwartlabs/stalwart:latest",
            r#"["x86_64"]"#,
            r#"[{"host_port":8080,"container_port":8080,"protocol":"http","public_tunnel":true},{"host_port":465,"container_port":465,"protocol":"tcp","public_tunnel":false},{"host_port":587,"container_port":587,"protocol":"tcp","public_tunnel":false},{"host_port":993,"container_port":993,"protocol":"tcp","public_tunnel":false}]"#,
            r#"["mail.db"]"#,
            r#"["mail/etc"]"#,
            192i64,
            1i64,
            Some("app_stalwart_mail"),
            "cloud_first",
            "latest",
            1i64,
        ),
        (
            "threater-app",
            "Threater Virtual Cinema",
            "3D IMAX virtual cinema and multiplayer watch-party side project (faizal.uk/fun).",
            "app",
            "ghcr.io/fazztronic/threater-app:latest",
            r#"["x86_64"]"#,
            r#"[{"host_port":3030,"container_port":3030,"protocol":"http","public_tunnel":true}]"#,
            r#"["threater.db"]"#,
            r#"[]"#,
            128i64,
            0i64,
            Some("app_threater"),
            "load_balance",
            "1.0.0",
            0i64,
        ),
        (
            "mc-manager",
            "Minecraft Server & Controller",
            "Dedicated Paper/Forge/Fabric/Bedrock orchestrator with world snapshot sync and TCP/UDP tunneling.",
            "game",
            "ghcr.io/fazztronic/mc-manager:latest",
            r#"["x86_64"]"#,
            r#"[{"host_port":5000,"container_port":5000,"protocol":"http","public_tunnel":true},{"host_port":25565,"container_port":25565,"protocol":"tcp","public_tunnel":true},{"host_port":19132,"container_port":19132,"protocol":"udp","public_tunnel":true}]"#,
            r#"["mc.db"]"#,
            r#"["world","world_nether","world_the_end","mods","config"]"#,
            2048i64,
            0i64,
            Some("app_minecraft"),
            "on_demand",
            "1.21.4",
            0i64,
        ),
        (
            "cs-panel",
            "Counter-Strike 1.6 Dedicated Server",
            "CS 1.6 HLDS server (UDP 27015) and RCON web management panel (port 3005).",
            "game",
            "ghcr.io/fazztronic/cs16-server:latest",
            r#"["x86_64"]"#,
            r#"[{"host_port":3005,"container_port":3005,"protocol":"http","public_tunnel":true},{"host_port":27015,"container_port":27015,"protocol":"udp","public_tunnel":true}]"#,
            r#"["cs16.db"]"#,
            r#"["cstrike/addons","cstrike/maps"]"#,
            512i64,
            0i64,
            None,
            "on_demand",
            "1.6.0",
            0i64,
        ),
        (
            "bloomberg-terminal",
            "Bloomberg Market Terminal",
            "Interactive financial market demo terminal (bloom.faizal.uk).",
            "app",
            "ghcr.io/md-faizal/bloomberg-terminal-api:latest",
            r#"["x86_64"]"#,
            r#"[{"host_port":3040,"container_port":3040,"protocol":"http","public_tunnel":true}]"#,
            r#"["bloomberg.db"]"#,
            r#"[]"#,
            192i64,
            0i64,
            None,
            "load_balance",
            "1.0.0",
            0i64,
        ),
    ];

    for (
        id,
        name,
        desc,
        cat,
        image,
        arches,
        ports,
        dbs,
        saves,
        min_ram,
        req_pub_ip,
        oidc_id,
        policy,
        version,
        is_core,
    ) in apps
    {
        conn.execute(
            r#"
            INSERT OR IGNORE INTO store_apps (
                id, name, description, category, docker_image, supported_arches_json,
                ports_json, sqlite_db_paths_json, save_dirs_json, min_ram_mb,
                requires_public_ip, oidc_app_id, failover_policy, version, is_core_three
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
            "#,
            params![
                id,
                name,
                desc,
                cat,
                image,
                arches,
                ports,
                dbs,
                saves,
                min_ram,
                req_pub_ip,
                oidc_id,
                policy,
                version,
                is_core
            ],
        )?;
    }

    // Backfill rich Steam-style metadata (non-destructive if already populated)
    let rich_meta: [(&str, &str, &str, &str, &str, i64, Option<&str>, Option<&str>); 7] = [
        (
            "personal-site-rust",
            "Md Faizal • Nexus Ecosystem",
            "The central brain of the Nexus Ecosystem. Hosts your public portfolio, Nexus Central Auth (OIDC/PAT/PIN), Fleet Mesh WebSocket coordinator, Score-Weighted Quorum voting, and the Admin Console. Designed to run on my-mac with hot standby replicas on cos/pro and emergency home-PC overflow.",
            "v0.1.0: Added Nexus Storefront catalog, Score-Weighted Quorum leader election, atomic SQLite snapshot sync, and JWT continuity.",
            r#"["Rust","Axum","Core-3","OIDC","SQLite"]"#,
            140,
            Some("https://faizal.uk/admin.html"),
            Some("https://github.com/Md-Faizal/Nexus-Ecosystem"),
        ),
        (
            "macos-server",
            "Md Faizal • Nexus Ecosystem",
            "Full interactive browser-based macOS desktop environment backed by SQLite (MacOS.db) for business operations, ERP workflows, billing, orders, and Nexus OIDC single sign-on. Syncs snapshots across cluster and edge nodes so your workspace stays live even during cloud outages.",
            "v1.0.0: Added Blue/Green failover slots, automatic MacOS.db epoch sync, and Nexus OIDC login.",
            r#"["ERP","Desktop UI","Core-3","SQLite"]"#,
            520,
            Some("https://mac.faizal.uk"),
            Some("https://github.com/Md-Faizal/MacOS-Production"),
        ),
        (
            "stalwart-mail",
            "Stalwart Labs / Nexus Mail",
            "All-in-one IMAP, JMAP, and SMTP server with webmail (:8080) and Resend HTTPS port-443 outbound relay. Stays cloud-active while any cloud node is online for clean inbound MX delivery, while syncing encrypted mail.db snapshots to local standby nodes.",
            "latest: Resend port-443 outbound fallback + automatic mail.db standby snapshot sync.",
            r#"["Email","IMAP/JMAP","Core-3","Resend"]"#,
            280,
            Some("https://mail.faizal.uk"),
            Some("https://github.com/stalwartlabs/stalwart"),
        ),
        (
            "threater-app",
            "Md Faizal • Side Project",
            "3D WebGPU IMAX virtual cinema & watch-party auditorium at faizal.uk/fun. Features live browser tab casting (WebRTC), HLS/MP4/YouTube playback, multiplayer room chat, and Nexus Central Auth login.",
            "v1.0.0: Integrated WebGPU auditorium, Indian OTT tab cast, and Nginx /fun proxy.",
            r#"["WebGPU","Bevy","Cinema","Multiplayer"]"#,
            220,
            Some("https://faizal.uk/fun/"),
            Some("https://github.com/Md-Faizal/Nexus-Ecosystem"),
        ),
        (
            "mc-manager",
            "Md Faizal • Game Server",
            "Dedicated Minecraft (Paper/Forge/Fabric/Bedrock) server controller with web panel (:5000), Java TCP (:25565) & Bedrock UDP (:19132) tunneling, world snapshot backups, and headless RAM-freeing mode.",
            "v1.21.4: Added UDP Bedrock tunnel support and automatic world save snapshot sync.",
            r#"["Minecraft","Game","TCP/UDP","Multiplayer"]"#,
            1800,
            Some("https://mine.faizal.uk"),
            Some("https://github.com/Md-Faizal/Nexus-Ecosystem"),
        ),
        (
            "cs-panel",
            "Md Faizal • Game Server",
            "Classic Counter-Strike 1.6 HLDS dedicated server (UDP :27015) paired with an RCON web management panel (:3005). Ready for instant LAN/Tailscale play and local map/addon save syncing.",
            "v1.6.0: Added UDP 27015 tunnel framing and cstrike/addons save sync.",
            r#"["CS 1.6","Game","UDP","LAN"]"#,
            1100,
            Some("https://cs.faizal.uk"),
            Some("https://github.com/Md-Faizal/Nexus-Ecosystem"),
        ),
        (
            "bloomberg-terminal",
            "Md Faizal • Analytics",
            "Interactive financial market demo terminal with live-style tickers, charts, and order-book simulations served at bloom.faizal.uk.",
            "v1.0.0: Added Dockerized SQLite state and load-balanced deployment.",
            r#"["Finance","Terminal","Analytics"]"#,
            340,
            Some("https://bloom.faizal.uk"),
            Some("https://github.com/Md-Faizal/Nexus-Ecosystem"),
        ),
    ];

    for (id, dev, long_desc, changelog, tags_json, disk_mb, launch_url, repo_url) in rich_meta {
        let _ = conn.execute(
            r#"
            UPDATE store_apps
            SET developer = CASE WHEN developer = '' OR developer = 'Md Faizal' THEN ?2 ELSE developer END,
                long_description = CASE WHEN long_description = '' THEN ?3 ELSE long_description END,
                changelog = CASE WHEN changelog = '' THEN ?4 ELSE changelog END,
                tags_json = CASE WHEN tags_json = '[]' OR tags_json = '' THEN ?5 ELSE tags_json END,
                disk_size_mb = CASE WHEN disk_size_mb = 256 OR disk_size_mb = 0 THEN ?6 ELSE disk_size_mb END,
                launch_url = COALESCE(launch_url, ?7),
                repo_url = COALESCE(repo_url, ?8)
            WHERE id = ?1
            "#,
            params![id, dev, long_desc, changelog, tags_json, disk_mb, launch_url, repo_url],
        );
    }

    Ok(())
}

/// Resolves the active cluster JWT secret (env `JWT_SECRET` -> persisted `settings['nexus_jwt_secret']` -> `admin_pin`).
pub async fn resolve_jwt_secret(db: &DbPool, config: &crate::config::AppConfig) -> Vec<u8> {
    if !config.jwt_secret.trim().is_empty() {
        let s = config.jwt_secret.trim().to_string();
        let _ = set_setting(db, "nexus_jwt_secret", &s).await;
        return s.into_bytes();
    }
    if let Some(stored) = get_setting(db, "nexus_jwt_secret").await {
        if !stored.trim().is_empty() {
            return stored.trim().as_bytes().to_vec();
        }
    }
    config.admin_pin.as_bytes().to_vec()
}

pub async fn get_overflow_thresholds(db: &DbPool) -> nexus_protocol::OverflowThresholds {
    let policy_str = get_setting(db, "edge_failover_policy")
        .await
        .unwrap_or_else(|| "outage_only".into());
    let policy = if policy_str.eq_ignore_ascii_case("threshold_overflow") {
        nexus_protocol::EdgeOverflowPolicy::ThresholdOverflow
    } else {
        nexus_protocol::EdgeOverflowPolicy::OutageOnly
    };
    let cpu = get_setting(db, "overflow_cpu_threshold_pct")
        .await
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(85.0);
    let ram = get_setting(db, "overflow_ram_threshold_pct")
        .await
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(85.0);
    let floor = get_setting(db, "overflow_fitness_floor")
        .await
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(45.0);

    nexus_protocol::OverflowThresholds {
        policy,
        cpu_threshold_pct: cpu,
        ram_threshold_pct: ram,
        fitness_floor_pct: floor,
    }
}

pub async fn set_overflow_thresholds(
    db: &DbPool,
    thresholds: &nexus_protocol::OverflowThresholds,
) -> Result<()> {
    let policy_str = match thresholds.policy {
        nexus_protocol::EdgeOverflowPolicy::OutageOnly => "outage_only",
        nexus_protocol::EdgeOverflowPolicy::ThresholdOverflow => "threshold_overflow",
    };
    set_setting(db, "edge_failover_policy", policy_str).await?;
    set_setting(
        db,
        "overflow_cpu_threshold_pct",
        &thresholds.cpu_threshold_pct.to_string(),
    )
    .await?;
    set_setting(
        db,
        "overflow_ram_threshold_pct",
        &thresholds.ram_threshold_pct.to_string(),
    )
    .await?;
    set_setting(
        db,
        "overflow_fitness_floor",
        &thresholds.fitness_floor_pct.to_string(),
    )
    .await?;
    Ok(())
}

pub async fn list_store_apps(db: &DbPool) -> Vec<nexus_protocol::StoreAppSpec> {
    let conn = db.lock().await;
    let mut stmt = match conn.prepare(
        r#"
        SELECT id, name, description, category, docker_image, supported_arches_json,
               ports_json, sqlite_db_paths_json, save_dirs_json, min_ram_mb,
               requires_public_ip, oidc_app_id, failover_policy, version, is_core_three,
               long_description, developer, changelog, tags_json, disk_size_mb, launch_url, repo_url
        FROM store_apps
        ORDER BY is_core_three DESC, category ASC, name ASC
        "#,
    ) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };

    let rows = match stmt.query_map([], |row| {
        let cat_str: String = row.get(3)?;
        let arches_str: String = row.get(5)?;
        let ports_str: String = row.get(6)?;
        let dbs_str: String = row.get(7)?;
        let saves_str: String = row.get(8)?;
        let policy_str: String = row.get(12)?;
        let tags_str: String = row.get(18).unwrap_or_else(|_| "[]".into());

        let category = match cat_str.as_str() {
            "core" => nexus_protocol::AppCategory::Core,
            "game" => nexus_protocol::AppCategory::Game,
            _ => nexus_protocol::AppCategory::App,
        };
        let failover_policy = match policy_str.as_str() {
            "load_balance" => nexus_protocol::AppFailoverPolicy::LoadBalance,
            "on_demand" => nexus_protocol::AppFailoverPolicy::OnDemand,
            _ => nexus_protocol::AppFailoverPolicy::CloudFirst,
        };

        Ok(nexus_protocol::StoreAppSpec {
            id: row.get(0)?,
            name: row.get(1)?,
            description: row.get(2)?,
            category,
            docker_image: row.get(4)?,
            supported_arches: serde_json::from_str(&arches_str)
                .unwrap_or_else(|_| vec!["x86_64".into()]),
            ports: serde_json::from_str(&ports_str).unwrap_or_default(),
            sqlite_db_paths: serde_json::from_str(&dbs_str).unwrap_or_default(),
            save_dirs: serde_json::from_str(&saves_str).unwrap_or_default(),
            min_ram_mb: row.get::<_, i64>(9)?.max(0) as u64,
            requires_public_ip: row.get::<_, i64>(10)? != 0,
            oidc_app_id: row.get(11)?,
            failover_policy,
            version: row.get(13)?,
            is_core_three: row.get::<_, i64>(14)? != 0,
            long_description: row.get(15).unwrap_or_default(),
            developer: row.get(16).unwrap_or_default(),
            changelog: row.get(17).unwrap_or_default(),
            tags: serde_json::from_str(&tags_str).unwrap_or_default(),
            disk_size_mb: row.get::<_, i64>(19).unwrap_or(256).max(0) as u64,
            launch_url: row.get(20).unwrap_or(None),
            repo_url: row.get(21).unwrap_or(None),
        })
    }) {
        Ok(r) => r,
        Err(_) => return Vec::new(),
    };

    rows.flatten().collect()
}

pub async fn get_store_app(db: &DbPool, app_id: &str) -> Option<nexus_protocol::StoreAppSpec> {
    list_store_apps(db)
        .await
        .into_iter()
        .find(|a| a.id == app_id)
}

pub async fn upsert_node_installed_app(
    db: &DbPool,
    node_id: &str,
    report: &nexus_protocol::AppStatusReportPayload,
) -> Result<()> {
    let conn = db.lock().await;
    if report.state.eq_ignore_ascii_case("uninstalled") {
        conn.execute(
            "DELETE FROM node_installed_apps WHERE node_id = ?1 AND app_id = ?2",
            params![node_id, report.app_id],
        )?;
        return Ok(());
    }
    conn.execute(
        r#"
        INSERT INTO node_installed_apps (
            node_id, app_id, installed_version, container_status,
            last_synced_epoch, db_sha256, last_synced_at, pending_upgrade_version, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, CURRENT_TIMESTAMP, NULL, CURRENT_TIMESTAMP)
        ON CONFLICT(node_id, app_id) DO UPDATE SET
            installed_version = excluded.installed_version,
            container_status = excluded.container_status,
            last_synced_epoch = MAX(node_installed_apps.last_synced_epoch, excluded.last_synced_epoch),
            db_sha256 = COALESCE(excluded.db_sha256, node_installed_apps.db_sha256),
            last_synced_at = CURRENT_TIMESTAMP,
            pending_upgrade_version = CASE
                WHEN node_installed_apps.pending_upgrade_version = excluded.installed_version THEN NULL
                ELSE node_installed_apps.pending_upgrade_version
            END,
            updated_at = CURRENT_TIMESTAMP
        "#,
        params![
            node_id,
            report.app_id,
            report.installed_version,
            report.state,
            report.db_epoch as i64,
            report.db_sha256
        ],
    )?;
    Ok(())
}

pub async fn list_node_app_states(db: &DbPool) -> Vec<nexus_protocol::NodeAppState> {
    let conn = db.lock().await;
    let mut stmt = match conn.prepare(
        r#"
        SELECT node_id, app_id, installed_version, container_status,
               last_synced_epoch, last_synced_at, serving_port, is_active_writer
        FROM node_installed_apps
        ORDER BY app_id ASC, node_id ASC
        "#,
    ) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let rows = match stmt.query_map([], |row| {
        Ok(nexus_protocol::NodeAppState {
            node_id: row.get(0)?,
            app_id: row.get(1)?,
            installed_version: row.get(2)?,
            container_status: row.get(3)?,
            last_synced_epoch: row.get::<_, i64>(4)?.max(0) as u64,
            last_synced_at: row.get(5)?,
            serving_port: row.get::<_, Option<i64>>(6)?.map(|p| p as u16),
            is_active_writer: row.get::<_, i64>(7)? != 0,
        })
    }) {
        Ok(r) => r,
        Err(_) => return Vec::new(),
    };
    rows.flatten().collect()
}

pub async fn get_app_secrets_map(
    db: &DbPool,
    app_id: &str,
) -> std::collections::HashMap<String, String> {
    let conn = db.lock().await;
    let mut map = std::collections::HashMap::new();
    if let Ok(mut stmt) =
        conn.prepare("SELECT env_key, env_value FROM store_app_secrets WHERE app_id = ?1")
    {
        if let Ok(rows) = stmt.query_map(params![app_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }) {
            for (k, v) in rows.flatten() {
                map.insert(k, v);
            }
        }
    }
    map
}

pub async fn set_app_secret(
    db: &DbPool,
    app_id: &str,
    env_key: &str,
    env_value: &str,
) -> Result<()> {
    let conn = db.lock().await;
    conn.execute(
        r#"
        INSERT INTO store_app_secrets (app_id, env_key, env_value, updated_at)
        VALUES (?1, ?2, ?3, CURRENT_TIMESTAMP)
        ON CONFLICT(app_id, env_key) DO UPDATE SET
            env_value = excluded.env_value,
            updated_at = CURRENT_TIMESTAMP
        "#,
        params![app_id, env_key, env_value],
    )?;
    Ok(())
}

pub async fn latest_db_epoch_for_app(db: &DbPool, app_id: &str) -> u64 {
    let conn = db.lock().await;
    conn.query_row(
        "SELECT COALESCE(MAX(epoch), 0) FROM db_sync_snapshots WHERE app_id = ?1",
        params![app_id],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0)
    .max(0) as u64
}

pub async fn record_db_snapshot(
    db: &DbPool,
    notice: &nexus_protocol::DbSyncNoticePayload,
) -> Result<()> {
    let conn = db.lock().await;
    conn.execute(
        r#"
        INSERT INTO db_sync_snapshots (app_id, db_name, epoch, sha256, size_bytes, source_node_id, storage_uri, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, CURRENT_TIMESTAMP)
        ON CONFLICT(app_id, db_name) DO UPDATE SET
            epoch = excluded.epoch,
            sha256 = excluded.sha256,
            size_bytes = excluded.size_bytes,
            source_node_id = excluded.source_node_id,
            storage_uri = excluded.storage_uri,
            updated_at = CURRENT_TIMESTAMP
        "#,
        params![
            notice.app_id,
            notice.db_name,
            notice.epoch as i64,
            notice.sha256,
            notice.size_bytes as i64,
            notice.source_node_id,
            notice.storage_uri
        ],
    )?;
    Ok(())
}

/// Atomically claims a once-per-day singleton job (e.g. consolidated health digest email).
/// Returns `true` for the single winning node/term, and `false` for all duplicate attempts.
pub async fn try_claim_singleton_job(
    db: &DbPool,
    job_key: &str,
    run_date: &str,
    owner_node: &str,
    term: u64,
) -> bool {
    let conn = db.lock().await;
    match conn.execute(
        "INSERT OR IGNORE INTO singleton_jobs (job_key, run_date, owner_node, term) VALUES (?1, ?2, ?3, ?4)",
        params![job_key, run_date, owner_node, term as i64],
    ) {
        Ok(rows) => rows == 1,
        Err(_) => false,
    }
}
