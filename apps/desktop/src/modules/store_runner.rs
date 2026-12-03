use nexus_protocol::{
    AppActionPayload, AppInstallPayload, AppLifecycleAction, AppStatusReportPayload,
    StoreAppSpec,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledAppRecord {
    pub spec: StoreAppSpec,
    pub db_epoch: u64,
    pub db_sha256: Option<String>,
    pub status: String,
    pub data_dir: String,
    pub installed_at: u64,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn normalize_arch(raw: &str) -> &'static str {
    let lower = raw.trim().to_lowercase();
    if lower == "amd64" || lower == "x86_64" || lower == "x64" {
        "x86_64"
    } else if lower == "arm64" || lower == "aarch64" {
        "aarch64"
    } else {
        "other"
    }
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

pub fn apps_root_dir() -> PathBuf {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".nexus").join("apps")
}

pub fn registry_path() -> PathBuf {
    apps_root_dir().join("installed.json")
}

pub fn load_registry() -> HashMap<String, InstalledAppRecord> {
    let path = registry_path();
    if path.exists() {
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(map) = serde_json::from_str::<HashMap<String, InstalledAppRecord>>(&raw) {
                return map;
            }
        }
    }
    HashMap::new()
}

pub fn save_registry(map: &HashMap<String, InstalledAppRecord>) -> Result<(), String> {
    let path = registry_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let raw = serde_json::to_string_pretty(map).map_err(|e| e.to_string())?;
    fs::write(&path, raw).map_err(|e| e.to_string())
}

pub fn max_local_db_epoch() -> u64 {
    load_registry()
        .values()
        .map(|r| r.db_epoch)
        .max()
        .unwrap_or(0)
}

pub fn hub_http_base(raw_hub: &str) -> String {
    let trimmed = raw_hub.trim_end_matches('/');
    if trimmed.starts_with("wss://") {
        trimmed.replace("wss://", "https://").replace("/api/mesh/ws", "")
    } else if trimmed.starts_with("ws://") {
        trimmed.replace("ws://", "http://").replace("/api/mesh/ws", "")
    } else if !trimmed.starts_with("http") {
        format!("https://{}", trimmed)
    } else {
        trimmed.to_string()
    }
}

/// Atomically downloads a snapshot file, validates SQLite integrity if `.db`, and keeps up to `keep_backups` old backups.
pub async fn download_and_verify_snapshot(
    client: &reqwest::Client,
    url: &str,
    dest_path: &Path,
    token: Option<&str>,
    keep_backups: usize,
) -> Result<(u64, String), String> {
    let mut req = client.get(url);
    if let Some(tok) = token.filter(|s| !s.trim().is_empty()) {
        req = req.header("Authorization", format!("Bearer {}", tok)).header("x-admin-pin", tok);
    }

    let resp = req.send().await.map_err(|e| format!("HTTP get {}: {}", url, e))?;
    if !resp.status().is_success() {
        return Err(format!("Snapshot {} returned HTTP {}", url, resp.status()));
    }

    let epoch_hdr = resp
        .headers()
        .get("x-nexus-db-epoch")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(1);

    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    let digest = sha256_bytes(&bytes);

    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let tmp_path = dest_path.with_extension(format!("tmp.{}", now_secs()));
    fs::write(&tmp_path, &bytes).map_err(|e| e.to_string())?;

    if dest_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("db"))
        .unwrap_or(false)
    {
        let ok = rusqlite::Connection::open(&tmp_path)
            .and_then(|c| {
                c.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))
                    .map(|res| res.eq_ignore_ascii_case("ok"))
            })
            .unwrap_or(false);
        if !ok {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("Downloaded SQLite snapshot {:?} failed PRAGMA quick_check", dest_path));
        }
    }

    if dest_path.exists() {
        let bak_path = dest_path.with_extension(format!("bak.{}", now_secs()));
        let _ = fs::copy(dest_path, &bak_path);
        prune_backups(dest_path, keep_backups);
    }

    fs::rename(&tmp_path, dest_path).map_err(|e| e.to_string())?;
    Ok((epoch_hdr, digest))
}

fn prune_backups(dest_path: &Path, keep: usize) {
    let Some(parent) = dest_path.parent() else {
        return;
    };
    let Some(stem) = dest_path.file_stem().and_then(|s| s.to_str()) else {
        return;
    };
    let prefix = format!("{}.bak.", stem);
    let mut baks = Vec::new();
    if let Ok(entries) = fs::read_dir(parent) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(&prefix) {
                let mtime = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                baks.push((mtime, entry.path()));
            }
        }
    }
    baks.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in baks.into_iter().skip(keep) {
        let _ = fs::remove_file(path);
    }
}

/// Uploads an online atomic SQLite backup of `db_path` back to `core-hub` (epoch-guarded).
pub async fn upload_atomic_snapshot(
    client: &reqwest::Client,
    hub_http: &str,
    app_id: &str,
    db_path: &Path,
    node_id: &str,
    epoch: u64,
    token: Option<&str>,
) -> Result<(), String> {
    if !db_path.exists() {
        return Err(format!("DB file {:?} does not exist", db_path));
    }
    let db_name = db_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Invalid DB filename".to_string())?;

    let tmp_bak = std::env::temp_dir().join(format!("nexus_up_{}_{}_{}.db", app_id, db_name, now_secs()));
    {
        let src = rusqlite::Connection::open(db_path).map_err(|e| e.to_string())?;
        let mut dst = rusqlite::Connection::open(&tmp_bak).map_err(|e| e.to_string())?;
        let backup = rusqlite::backup::Backup::new(&src, &mut dst).map_err(|e| e.to_string())?;
        backup
            .run_to_completion(32, std::time::Duration::from_millis(10), None)
            .map_err(|e| e.to_string())?;
    }

    let bytes = fs::read(&tmp_bak).map_err(|e| e.to_string());
    let _ = fs::remove_file(&tmp_bak);
    let bytes = bytes?;

    let url = format!(
        "{}/api/snapshot/{}/{}?epoch={}&node_id={}",
        hub_http.trim_end_matches('/'),
        app_id,
        db_name,
        epoch,
        node_id
    );
    let mut req = client.post(&url).body(bytes);
    if let Some(tok) = token.filter(|s| !s.trim().is_empty()) {
        req = req.header("Authorization", format!("Bearer {}", tok)).header("x-admin-pin", tok);
    }

    let resp = req.send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        let status = resp.status();
        let txt = resp.text().await.unwrap_or_default();
        return Err(format!("Snapshot upload failed HTTP {}: {}", status, txt));
    }
    Ok(())
}

fn generate_compose_yml(app: &StoreAppSpec, data_dir: &Path, env_file: &Path) -> String {
    let mut ports_block = String::new();
    for p in &app.ports {
        let proto = if p.protocol.eq_ignore_ascii_case("udp") {
            "/udp"
        } else {
            ""
        };
        ports_block.push_str(&format!(
            "      - \"{}:{}{}\"\n",
            p.host_port, p.container_port, proto
        ));
    }
    if ports_block.is_empty() {
        ports_block.push_str("    # no external port bindings\n");
    }

    format!(
        r#"services:
  {id}:
    image: {image}
    container_name: nexus-{id}
    restart: unless-stopped
    env_file:
      - "{env_file}"
    ports:
{ports}    volumes:
      - "{data_dir}:/data"
    environment:
      - NEXUS_APP_ID={id}
      - NEXUS_OIDC_ISSUER=https://faizal.uk
      - NEXUS_JWKS_URL=https://faizal.uk/.well-known/jwks.json
"#,
        id = app.id,
        image = app.docker_image,
        env_file = env_file.to_string_lossy().replace('\\', "/"),
        ports = ports_block,
        data_dir = data_dir.to_string_lossy().replace('\\', "/")
    )
}

pub async fn execute_app_install(
    payload: &AppInstallPayload,
    hub_ws_or_http: &str,
    token: Option<&str>,
) -> AppStatusReportPayload {
    let host_arch = normalize_arch(std::env::consts::ARCH);
    if !payload.app.supported_arches.is_empty()
        && !payload
            .app
            .supported_arches
            .iter()
            .any(|a| normalize_arch(a) == host_arch)
    {
        return AppStatusReportPayload {
            app_id: payload.app.id.clone(),
            installed_version: payload.app.version.clone(),
            state: "error".into(),
            container_id: None,
            db_epoch: payload.db_epoch,
            db_sha256: None,
            healthy: false,
            message: Some(format!(
                "Incompatible arch '{}'; app requires {:?}",
                host_arch, payload.app.supported_arches
            )),
        };
    }

    let app_dir = apps_root_dir().join(&payload.app.id);
    let data_dir = app_dir.join("data");
    if let Err(e) = fs::create_dir_all(&data_dir) {
        return AppStatusReportPayload {
            app_id: payload.app.id.clone(),
            installed_version: payload.app.version.clone(),
            state: "error".into(),
            container_id: None,
            db_epoch: payload.db_epoch,
            db_sha256: None,
            healthy: false,
            message: Some(e.to_string()),
        };
    }

    // 1. Write delivered runtime env secrets
    let env_path = app_dir.join(".env");
    let mut env_body = String::new();
    for (k, v) in &payload.env_secrets {
        env_body.push_str(&format!("{}={}\n", k, v));
    }
    let _ = fs::write(&env_path, env_body);
    #[cfg(not(target_os = "windows"))]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&env_path, fs::Permissions::from_mode(0o600));
    }

    // 2. Pull latest SQLite snapshots from Hub / R2
    let base = hub_http_base(hub_ws_or_http);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .unwrap_or_default();

    let mut latest_ep = payload.db_epoch;
    let mut last_sha = None;
    for (idx, snap_rel) in payload.snapshot_urls.iter().enumerate() {
        let db_name = payload
            .app
            .sqlite_db_paths
            .get(idx)
            .cloned()
            .unwrap_or_else(|| format!("app_{}.db", idx));
        let full_url = if snap_rel.starts_with("http") {
            snap_rel.clone()
        } else {
            format!("{}{}", base, snap_rel)
        };
        let dest = data_dir.join(&db_name);
        match download_and_verify_snapshot(&client, &full_url, &dest, token, 5).await {
            Ok((ep, sha)) => {
                latest_ep = latest_ep.max(ep);
                last_sha = Some(sha);
            }
            Err(e) => {
                warn!("Snapshot pull skipped for {}: {}", db_name, e);
            }
        }
    }

    // 3. Write standardized Docker Compose manifest
    let compose_path = app_dir.join("docker-compose.yml");
    let compose_yml = generate_compose_yml(&payload.app, &data_dir, &env_path);
    let _ = fs::write(&compose_path, compose_yml);

    // 4. Pull & optionally start container, then prune stale images to protect micro-VM disks
    let mut final_state = "installed".to_string();
    let mut healthy = true;
    let mut msg = None;

    if let Some(cp) = compose_path.to_str() {
        let _ = Command::new("docker")
            .args(["compose", "-f", cp, "pull"])
            .output();

        if payload.start_after_install {
            match Command::new("docker")
                .args(["compose", "-f", cp, "up", "-d", "--remove-orphans"])
                .output()
            {
                Ok(out) if out.status.success() => {
                    final_state = "running".into();
                }
                Ok(out) => {
                    final_state = "error".into();
                    healthy = false;
                    msg = Some(String::from_utf8_lossy(&out.stderr).to_string());
                }
                Err(e) => {
                    final_state = "installed".into();
                    msg = Some(format!("Docker unavailable locally ({}); staged offline", e));
                }
            }
        }
        let _ = Command::new("docker").args(["image", "prune", "-f"]).output();
    }

    let mut reg = load_registry();
    reg.insert(
        payload.app.id.clone(),
        InstalledAppRecord {
            spec: payload.app.clone(),
            db_epoch: latest_ep,
            db_sha256: last_sha.clone(),
            status: final_state.clone(),
            data_dir: data_dir.to_string_lossy().to_string(),
            installed_at: now_secs(),
        },
    );
    let _ = save_registry(&reg);

    info!("Store Install '{}' -> status='{}' epoch={}", payload.app.id, final_state, latest_ep);

    AppStatusReportPayload {
        app_id: payload.app.id.clone(),
        installed_version: payload.app.version.clone(),
        state: final_state,
        container_id: Some(format!("nexus-{}", payload.app.id)),
        db_epoch: latest_ep,
        db_sha256: last_sha,
        healthy,
        message: msg,
    }
}

pub async fn execute_app_action(
    payload: &AppActionPayload,
    node_id: &str,
    hub_ws_or_http: &str,
    token: Option<&str>,
) -> AppStatusReportPayload {
    let app_dir = apps_root_dir().join(&payload.app_id);
    let compose_path = app_dir.join("docker-compose.yml");
    let mut reg = load_registry();
    let rec_opt = reg.get_mut(&payload.app_id);

    let (installed_ver, mut db_epoch) = rec_opt
        .as_ref()
        .map(|r| (r.spec.version.clone(), r.db_epoch))
        .unwrap_or_else(|| ("latest".into(), 0));

    let cp = compose_path.to_string_lossy().to_string();
    let mut new_state = "stopped".to_string();
    let mut healthy = true;
    let mut msg = None;

    match payload.action {
        AppLifecycleAction::Start | AppLifecycleAction::Install => {
            if compose_path.exists() {
                if let Ok(out) = Command::new("docker").args(["compose", "-f", &cp, "up", "-d"]).output() {
                    if out.status.success() {
                        new_state = "running".into();
                    } else {
                        new_state = "error".into();
                        healthy = false;
                        msg = Some(String::from_utf8_lossy(&out.stderr).to_string());
                    }
                }
            }
        }
        AppLifecycleAction::Stop => {
            if compose_path.exists() {
                let _ = Command::new("docker").args(["compose", "-f", &cp, "stop"]).output();
            }
            new_state = "stopped".into();
        }
        AppLifecycleAction::Restart => {
            if compose_path.exists() {
                let _ = Command::new("docker").args(["compose", "-f", &cp, "restart"]).output();
                new_state = "running".into();
            }
        }
        AppLifecycleAction::Upgrade => {
            if compose_path.exists() {
                let _ = Command::new("docker").args(["compose", "-f", &cp, "pull"]).output();
                let _ = Command::new("docker").args(["compose", "-f", &cp, "up", "-d"]).output();
                let _ = Command::new("docker").args(["image", "prune", "-f"]).output();
                new_state = "running".into();
            }
        }
        AppLifecycleAction::Uninstall => {
            if compose_path.exists() {
                let _ = Command::new("docker").args(["compose", "-f", &cp, "down"]).output();
            }
            reg.remove(&payload.app_id);
            let _ = save_registry(&reg);
            return AppStatusReportPayload {
                app_id: payload.app_id.clone(),
                installed_version: installed_ver,
                state: "uninstalled".into(),
                container_id: None,
                db_epoch,
                db_sha256: None,
                healthy: true,
                message: Some("Container removed".into()),
            };
        }
        AppLifecycleAction::SyncState => {
            let base = hub_http_base(hub_ws_or_http);
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(20))
                .build()
                .unwrap_or_default();
            let data_dir = app_dir.join("data");
            let next_epoch = db_epoch + 1;
            if let Ok(entries) = fs::read_dir(&data_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) == Some("db") {
                        if let Err(e) = upload_atomic_snapshot(
                            &client,
                            &base,
                            &payload.app_id,
                            &p,
                            node_id,
                            next_epoch,
                            token,
                        )
                        .await
                        {
                            warn!("SyncState upload failed: {}", e);
                            msg = Some(e);
                        } else {
                            db_epoch = next_epoch;
                        }
                    }
                }
            }
            new_state = rec_opt
                .as_ref()
                .map(|r| r.status.clone())
                .unwrap_or_else(|| "installed".into());
        }
    }

    if let Some(r) = reg.get_mut(&payload.app_id) {
        r.status = new_state.clone();
        r.db_epoch = db_epoch;
        let _ = save_registry(&reg);
    }

    AppStatusReportPayload {
        app_id: payload.app_id.clone(),
        installed_version: installed_ver,
        state: new_state,
        container_id: Some(format!("nexus-{}", payload.app_id)),
        db_epoch,
        db_sha256: None,
        healthy,
        message: msg,
    }
}

/// Runs periodic disk hygiene on local workstations and micro-VMs (pruning dangling Docker layers & old backups).
pub fn run_disk_hygiene_pass() {
    let _ = Command::new("docker").args(["image", "prune", "-f"]).output();
    let root = apps_root_dir();
    if let Ok(app_dirs) = fs::read_dir(&root) {
        for app_dir in app_dirs.flatten() {
            let data = app_dir.path().join("data");
            if let Ok(files) = fs::read_dir(&data) {
                for f in files.flatten() {
                    let p = f.path();
                    if p.extension().and_then(|e| e.to_str()) == Some("db") {
                        prune_backups(&p, 5);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arch_normalization_and_compose_generation() {
        assert_eq!(normalize_arch("amd64"), "x86_64");
        assert_eq!(normalize_arch("x86_64"), "x86_64");
        assert_eq!(normalize_arch("arm64"), "aarch64");

        let spec = StoreAppSpec {
            id: "cs-panel".into(),
            name: "CS 1.6".into(),
            description: "CS 1.6 Server".into(),
            category: nexus_protocol::AppCategory::Game,
            docker_image: "ghcr.io/fazztronic/cs16-server:latest".into(),
            supported_arches: vec!["x86_64".into()],
            ports: vec![nexus_protocol::PortMapping {
                host_port: 27015,
                container_port: 27015,
                protocol: "udp".into(),
                public_tunnel: true,
            }],
            sqlite_db_paths: vec!["cs16.db".into()],
            save_dirs: vec![],
            min_ram_mb: 512,
            requires_public_ip: false,
            oidc_app_id: None,
            failover_policy: nexus_protocol::AppFailoverPolicy::OnDemand,
            version: "1.6.0".into(),
            is_core_three: false,
        };
        let yml = generate_compose_yml(&spec, Path::new("/tmp/cs/data"), Path::new("/tmp/cs/.env"));
        assert!(yml.contains("27015:27015/udp"));
        assert!(yml.contains("ghcr.io/fazztronic/cs16-server:latest"));
    }

    #[tokio::test]
    async fn snapshot_download_rejects_corrupt_sqlite_and_preserves_good_db() {
        use axum::{http::HeaderMap, routing::get, Router};

        let dir = std::env::temp_dir().join(format!("nexus_snap_test_{}", now_secs()));
        fs::create_dir_all(&dir).unwrap();

        // Seed initial valid SQLite DB
        let seed_src = dir.join("seed_good.db");
        {
            let c = rusqlite::Connection::open(&seed_src).unwrap();
            c.execute("CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT); INSERT INTO items VALUES (1, 'v2-synced');", []).ok();
            let _ = c.execute("CREATE TABLE IF NOT EXISTS items (id INTEGER PRIMARY KEY, name TEXT)", []);
            let _ = c.execute("INSERT INTO items (id, name) VALUES (1, 'v2-synced')", []);
        }
        let valid_bytes = fs::read(&seed_src).unwrap();

        let dest = dir.join("app_local.db");
        {
            let c = rusqlite::Connection::open(&dest).unwrap();
            let _ = c.execute("CREATE TABLE IF NOT EXISTS items (id INTEGER PRIMARY KEY, name TEXT)", []);
            let _ = c.execute("INSERT INTO items (id, name) VALUES (1, 'initial-good')", []);
        }

        let valid_clone = valid_bytes.clone();
        let app = Router::new()
            .route("/bad.db", get(|| async { b"CORRUPT_GARBAGE_BYTES_NOT_SQLITE".to_vec() }))
            .route(
                "/good.db",
                get(move || {
                    let b = valid_clone.clone();
                    async move {
                        let mut hdrs = HeaderMap::new();
                        hdrs.insert("x-nexus-db-epoch", "42".parse().unwrap());
                        (hdrs, b)
                    }
                }),
            );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();

        // 1. Corrupted DB payload MUST fail PRAGMA quick_check and preserve existing dest DB
        let err = download_and_verify_snapshot(
            &client,
            &format!("http://{}/bad.db", addr),
            &dest,
            None,
            5,
        )
        .await
        .unwrap_err();
        assert!(err.contains("PRAGMA quick_check"));

        let conn_after_bad = rusqlite::Connection::open(&dest).unwrap();
        let val: String = conn_after_bad
            .query_row("SELECT name FROM items WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(val, "initial-good");
        drop(conn_after_bad);

        // 2. Valid SQLite payload MUST succeed, report epoch 42, create backup, and update contents
        let (ep, sha) = download_and_verify_snapshot(
            &client,
            &format!("http://{}/good.db", addr),
            &dest,
            None,
            5,
        )
        .await
        .unwrap();
        assert_eq!(ep, 42);
        assert!(!sha.is_empty());

        let conn_after_good = rusqlite::Connection::open(&dest).unwrap();
        let val2: String = conn_after_good
            .query_row("SELECT name FROM items WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(val2, "v2-synced");
        let _ = fs::remove_dir_all(&dir);
    }
}
