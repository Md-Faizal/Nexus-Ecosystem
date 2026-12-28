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

/// Resolves an existing host `docker-compose.yml` directory for a Store `app_id`,
/// preventing the Agent from spawning duplicate `nexus-<app_id>` zombie containers
/// on hosts that already run a dedicated compose stack (e.g. `macos-rust`, `personal-site`).
fn find_existing_stack_compose_dir(app_id: &str) -> Option<PathBuf> {
    let env_key = format!(
        "NEXUS_COMPOSE_DIR_{}",
        app_id.to_uppercase().replace('-', "_")
    );
    if let Ok(explicit) = std::env::var(&env_key) {
        let p = PathBuf::from(explicit.trim());
        if p.join("docker-compose.yml").exists() {
            return Some(p);
        }
    }
    let root = std::env::var("NEXUS_APPS_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/home/ubuntu/stack/apps"));

    let mut candidates = vec![app_id.to_string()];
    if app_id == "macos-server" {
        candidates.push("macos-rust".to_string());
    } else if app_id == "personal-site-rust" || app_id == "nexus-core" {
        candidates.push("personal-site".to_string());
    }
    for name in candidates {
        let dir = root.join(name);
        if dir.join("docker-compose.yml").exists() {
            return Some(dir);
        }
    }
    None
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

    // If this host already runs a dedicated docker-compose stack for this app,
    // update its currently running services in-place instead of spawning `nexus-<app_id>`.
    if let Some(stack_dir) = find_existing_stack_compose_dir(&payload.app.id) {
        let compose_file = stack_dir.join("docker-compose.yml");
        let cf = compose_file.to_string_lossy().to_string();
        let _ = docker_command().args(["logout", "ghcr.io"]).output();

        let running_services: Vec<String> = docker_command()
            .args(["compose", "-f", &cf, "ps", "--services", "--status", "running"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        if running_services.is_empty() {
            return AppStatusReportPayload {
                app_id: payload.app.id.clone(),
                installed_version: payload.app.version.clone(),
                state: "stopped".into(),
                container_id: Some(format!("compose:{}", stack_dir.display())),
                db_epoch: payload.db_epoch,
                db_sha256: None,
                healthy: true,
                message: Some(format!(
                    "Existing compose stack at {} has no running services; skipped auto-start",
                    stack_dir.display()
                )),
            };
        }

        let mut pull_args = vec!["compose".to_string(), "-f".to_string(), cf.clone(), "pull".to_string()];
        pull_args.extend(running_services.iter().cloned());
        let _ = docker_command().args(&pull_args).output();

        let mut up_args = vec!["compose".to_string(), "-f".to_string(), cf, "up".to_string(), "-d".to_string(), "--no-deps".to_string()];
        up_args.extend(running_services.iter().cloned());
        let (state, healthy, message) = match docker_command().args(&up_args).output() {
            Ok(out) if out.status.success() => (
                "running".to_string(),
                true,
                Some(format!("Updated compose services: {}", running_services.join(", "))),
            ),
            Ok(out) => (
                "error".to_string(),
                false,
                Some(String::from_utf8_lossy(&out.stderr).to_string()),
            ),
            Err(e) => ("error".to_string(), false, Some(e.to_string())),
        };
        info!(
            "Store Rollout '{}' via compose stack {} ({:?}) -> {}",
            payload.app.id,
            stack_dir.display(),
            running_services,
            state
        );
        return AppStatusReportPayload {
            app_id: payload.app.id.clone(),
            installed_version: payload.app.version.clone(),
            state,
            container_id: Some(format!("compose:{}", stack_dir.display())),
            db_epoch: payload.db_epoch,
            db_sha256: None,
            healthy,
            message,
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
        let prereq = check_docker_prerequisites();
        if !prereq.ready() {
            final_state = "installed".into();
            msg = Some(format!(
                "Docker prerequisites not ready ({}). Run 'nexus doctor --fix' or click 'Install Prerequisites' in Store.",
                prereq.summary
            ));
        } else {
            let _ = docker_command()
                .args(["compose", "-f", cp, "pull"])
                .output();

            if payload.start_after_install {
                match docker_command()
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
            let _ = docker_command().args(["image", "prune", "-f"]).output();
        }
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

    let (mut installed_ver, mut db_epoch) = rec_opt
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
                if let Ok(out) = docker_command().args(["compose", "-f", &cp, "up", "-d"]).output() {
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
                let _ = docker_command().args(["compose", "-f", &cp, "stop"]).output();
            }
            new_state = "stopped".into();
        }
        AppLifecycleAction::Restart => {
            if compose_path.exists() {
                let _ = docker_command().args(["compose", "-f", &cp, "restart"]).output();
                new_state = "running".into();
            }
        }
        AppLifecycleAction::Upgrade => {
            if compose_path.exists() {
                if let Some(ref target_ver) = payload.target_version {
                    if let Ok(raw) = fs::read_to_string(&compose_path) {
                        let base_img = reg
                            .get(&payload.app_id)
                            .map(|r| r.spec.docker_image.split(':').next().unwrap_or(&r.spec.docker_image).to_string())
                            .unwrap_or_default();
                        if !base_img.is_empty() {
                            let updated: String = raw
                                .lines()
                                .map(|line| {
                                    if line.trim_start().starts_with("image:") && line.contains(&base_img) {
                                        format!("    image: {}:{}", base_img, target_ver)
                                    } else {
                                        line.to_string()
                                    }
                                })
                                .collect::<Vec<_>>()
                                .join("\n");
                            let _ = fs::write(&compose_path, format!("{}\n", updated));
                        }
                    }
                }

                // 1. Pull new image while existing container continues serving (zero downtime during pull)
                let pull_out = docker_command()
                    .args(["compose", "-f", &cp, "pull"])
                    .output();
                if let Ok(out) = pull_out {
                    if !out.status.success() {
                        healthy = false;
                        msg = Some(format!(
                            "Image pull failed (keeping existing version): {}",
                            String::from_utf8_lossy(&out.stderr)
                        ));
                    }
                }

                // 2. Blue/Green standby verification before swapping active container
                if healthy {
                    if let Some(r) = reg.get(&payload.app_id).cloned() {
                        if let Some(pm) = r.spec.ports.first() {
                            let standby_port = pm.host_port.saturating_add(1000);
                            let green_name = format!("nexus-{}-green", payload.app_id);
                            let _ = docker_command().args(["rm", "-f", &green_name]).output();
                            let img = if let Some(ref tv) = payload.target_version {
                                let base = r.spec.docker_image.split(':').next().unwrap_or(&r.spec.docker_image);
                                format!("{}:{}", base, tv)
                            } else {
                                r.spec.docker_image.clone()
                            };
                            let run_green = docker_command()
                                .args([
                                    "run",
                                    "-d",
                                    "--name",
                                    &green_name,
                                    "-p",
                                    &format!("127.0.0.1:{}:{}", standby_port, pm.container_port),
                                    &img,
                                ])
                                .output();
                            if let Ok(rg) = run_green {
                                if rg.status.success() {
                                    let mut green_ok = false;
                                    for _ in 0..15 {
                                        if std::net::TcpStream::connect(("127.0.0.1", standby_port)).is_ok() {
                                            green_ok = true;
                                            break;
                                        }
                                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                                    }
                                    let _ = docker_command().args(["rm", "-f", &green_name]).output();
                                    if !green_ok {
                                        healthy = false;
                                        msg = Some("Blue/Green standby failed readiness probe â€” rolled back".into());
                                    }
                                }
                            }
                        }
                    }
                }

                // 3. Atomic swap if standby probe succeeded
                if healthy {
                    let up_out = docker_command()
                        .args(["compose", "-f", &cp, "up", "-d", "--no-build", "--force-recreate"])
                        .output();
                    match up_out {
                        Ok(out) if out.status.success() => {
                            let _ = docker_command().args(["image", "prune", "-f"]).output();
                            new_state = "running".into();
                            if let Some(ref tv) = payload.target_version {
                                installed_ver = tv.clone();
                                if let Some(r) = reg.get_mut(&payload.app_id) {
                                    r.spec.version = tv.clone();
                                }
                            }
                            msg = Some(format!("Blue/Green upgrade complete -> {}", installed_ver));
                        }
                        Ok(out) => {
                            healthy = false;
                            msg = Some(String::from_utf8_lossy(&out.stderr).to_string());
                        }
                        Err(e) => {
                            healthy = false;
                            msg = Some(e.to_string());
                        }
                    }
                }
            }
        }
        AppLifecycleAction::Uninstall => {
            if compose_path.exists() {
                let _ = docker_command().args(["compose", "-f", &cp, "down"]).output();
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalAppInstallInfo {
    pub app_id: String,
    pub installed: bool,
    pub install_dir: PathBuf,
    pub data_dir: PathBuf,
    pub compose_path: PathBuf,
    pub disk_bytes: u64,
    pub local_version: Option<String>,
    pub status: String,
    pub db_epoch: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbIntegrityReport {
    pub file_name: String,
    pub size_bytes: u64,
    pub quick_check_ok: bool,
    pub sha256: String,
    pub backup_count: usize,
}

fn dir_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total = total.saturating_add(dir_size_bytes(&p));
            } else if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

pub fn get_local_app_install_info(app_id: &str) -> LocalAppInstallInfo {
    let reg = load_registry();
    let rec = reg.get(app_id);
    let install_dir = apps_root_dir().join(app_id);
    let data_dir = install_dir.join("data");
    let compose_path = install_dir.join("docker-compose.yml");
    let disk_bytes = if install_dir.exists() {
        dir_size_bytes(&install_dir)
    } else {
        0
    };
    LocalAppInstallInfo {
        app_id: app_id.to_string(),
        installed: rec.is_some() || compose_path.exists(),
        install_dir,
        data_dir,
        compose_path: compose_path.clone(),
        disk_bytes,
        local_version: rec.map(|r| r.spec.version.clone()),
        status: rec
            .map(|r| r.status.clone())
            .unwrap_or_else(|| if compose_path.exists() { "installed".into() } else { "not_installed".into() }),
        db_epoch: rec.map(|r| r.db_epoch).unwrap_or(0),
    }
}

pub fn open_app_location(app_id: &str) -> Result<PathBuf, String> {
    let info = get_local_app_install_info(app_id);
    let target = if info.install_dir.exists() {
        info.install_dir.clone()
    } else {
        fs::create_dir_all(&info.install_dir).map_err(|e| e.to_string())?;
        info.install_dir.clone()
    };

    #[cfg(target_os = "windows")]
    let res = Command::new("explorer.exe").arg(&target).spawn();
    #[cfg(target_os = "macos")]
    let res = Command::new("open").arg(&target).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let res = Command::new("xdg-open").arg(&target).spawn();

    res.map(|_| target).map_err(|e| format!("Failed to open folder: {}", e))
}

pub fn open_external_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let res = Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "macos")]
    let res = Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let res = Command::new("xdg-open").arg(url).spawn();

    res.map(|_| ()).map_err(|e| format!("Failed to open URL: {}", e))
}

pub fn uninstall_local_app(app_id: &str, purge_data: bool) -> Result<String, String> {
    let app_dir = apps_root_dir().join(app_id);
    let compose_path = app_dir.join("docker-compose.yml");
    if compose_path.exists() {
        let cp = compose_path.to_string_lossy().to_string();
        let _ = docker_command().args(["compose", "-f", &cp, "down"]).output();
    }
    let mut reg = load_registry();
    reg.remove(app_id);
    save_registry(&reg)?;
    if purge_data && app_dir.exists() {
        fs::remove_dir_all(&app_dir).map_err(|e| e.to_string())?;
        return Ok(format!("Uninstalled '{}' and purged local files", app_id));
    }
    Ok(format!("Uninstalled '{}' container (SQLite data preserved in {})", app_id, app_dir.display()))
}

pub fn read_app_logs(app_id: &str, tail: usize) -> Result<String, String> {
    let container = format!("nexus-{}", app_id);
    let tail_str = tail.clamp(10, 500).to_string();
    let out = docker_command()
        .args(["logs", "--tail", &tail_str, &container])
        .output()
        .map_err(|e| format!("Failed to invoke docker logs: {}", e))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let combined = format!("{}{}", stdout, stderr).trim().to_string();
    if combined.is_empty() {
        Ok(format!("No logs yet for '{}' (status exit={}).", container, out.status))
    } else {
        Ok(combined)
    }
}

pub fn verify_local_app_dbs(app_id: &str) -> Vec<DbIntegrityReport> {
    let data_dir = apps_root_dir().join(app_id).join("data");
    let mut reports = Vec::new();
    let Ok(entries) = fs::read_dir(&data_dir) else {
        return reports;
    };
    let all_names: Vec<String> = fs::read_dir(&data_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("db") {
            continue;
        }
        let fname = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown.db")
            .to_string();
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let bak_prefix = format!("{}.bak.", stem);
        let backup_count = all_names.iter().filter(|n| n.starts_with(&bak_prefix)).count();
        let bytes = fs::read(&p).unwrap_or_default();
        let size_bytes = bytes.len() as u64;
        let sha256 = sha256_bytes(&bytes);
        let quick_check_ok = rusqlite::Connection::open(&p)
            .and_then(|c| {
                c.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))
                    .map(|res| res.eq_ignore_ascii_case("ok"))
            })
            .unwrap_or(false);
        reports.push(DbIntegrityReport {
            file_name: fname,
            size_bytes,
            quick_check_ok,
            sha256,
            backup_count,
        });
    }
    reports
}

pub async fn probe_app_health(spec: &StoreAppSpec) -> String {
    let start = std::time::Instant::now();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap_or_default();

    let mut lines = Vec::new();
    // 1. Check local container port if exposed
    for p in &spec.ports {
        if p.protocol == "http" {
            let local_url = format!("http://127.0.0.1:{}", p.host_port);
            match client.get(&local_url).send().await {
                Ok(r) => lines.push(format!("Local :{} -> HTTP {} ({}ms)", p.host_port, r.status().as_u16(), start.elapsed().as_millis())),
                Err(_) => lines.push(format!("Local :{} -> Offline/Not running locally", p.host_port)),
            }
        } else if p.protocol == "tcp" {
            let addr = format!("127.0.0.1:{}", p.host_port);
            match tokio::time::timeout(std::time::Duration::from_secs(2), tokio::net::TcpStream::connect(&addr)).await {
                Ok(Ok(_)) => lines.push(format!("Local TCP :{} -> Listening", p.host_port)),
                _ => lines.push(format!("Local TCP :{} -> Closed", p.host_port)),
            }
        }
    }
    // 2. Check public launch_url if present
    if let Some(ref url) = spec.launch_url {
        let t0 = std::time::Instant::now();
        match client.get(url).send().await {
            Ok(r) => lines.push(format!("Public {} -> HTTP {} ({}ms)", url, r.status().as_u16(), t0.elapsed().as_millis())),
            Err(e) => lines.push(format!("Public {} -> Error ({})", url, e)),
        }
    }
    // 3. Local SQLite checks
    let dbs = verify_local_app_dbs(&spec.id);
    for db in dbs {
        lines.push(format!(
            "SQLite {} -> {} ({} B, {} backups)",
            db.file_name,
            if db.quick_check_ok { "quick_check OK" } else { "CORRUPT" },
            db.size_bytes,
            db.backup_count
        ));
    }
    if lines.is_empty() {
        "No HTTP/TCP ports or local DB files configured.".into()
    } else {
        lines.join("\n")
    }
}

/// Runs periodic disk hygiene on local workstations and micro-VMs (pruning dangling Docker layers & old backups).
pub fn run_disk_hygiene_pass() {
    let _ = docker_command().args(["image", "prune", "-f"]).output();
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
            long_description: "Classic CS 1.6 dedicated server".into(),
            developer: "Md Faizal".into(),
            changelog: "v1.6.0".into(),
            tags: vec!["game".into()],
            disk_size_mb: 1100,
            launch_url: Some("https://cs.faizal.uk".into()),
            repo_url: Some("https://github.com/Md-Faizal/Nexus-Ecosystem".into()),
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

    #[test]
    fn local_install_info_db_verify_and_uninstall_preserve_or_purge() {
        let app_id = format!("test-store-app-{}", now_secs());
        let app_dir = apps_root_dir().join(&app_id);
        let data_dir = app_dir.join("data");
        fs::create_dir_all(&data_dir).unwrap();
        let db_file = data_dir.join("app.db");
        {
            let conn = rusqlite::Connection::open(&db_file).unwrap();
            conn.execute("CREATE TABLE t (x INTEGER); INSERT INTO t VALUES (1);", []).unwrap();
        }
        fs::write(app_dir.join("docker-compose.yml"), "services: {}").unwrap();

        let info = get_local_app_install_info(&app_id);
        assert!(info.installed);
        assert!(info.disk_bytes > 0);

        let db_reports = verify_local_app_dbs(&app_id);
        assert_eq!(db_reports.len(), 1);
        assert!(db_reports[0].quick_check_ok);

        // Safe uninstall keeps SQLite data
        let msg = uninstall_local_app(&app_id, false).unwrap();
        assert!(msg.contains("preserved"));
        assert!(db_file.exists());

        // Purge uninstall deletes directory completely
        let msg_purge = uninstall_local_app(&app_id, true).unwrap();
        assert!(msg_purge.contains("purged"));
        assert!(!app_dir.exists());
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PrereqStatus {
    pub docker_installed: bool,
    pub compose_installed: bool,
    pub daemon_running: bool,
    pub git_installed: bool,
    pub ssh_installed: bool,
    pub summary: String,
}

impl PrereqStatus {
    pub fn ready(&self) -> bool {
        self.docker_installed && self.compose_installed && self.daemon_running
    }
}

/// Resolves the `docker` binary path across PATH and standard platform install directories.
pub fn resolve_docker_bin() -> String {
    if Command::new("docker")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return "docker".to_string();
    }

    #[cfg(target_os = "windows")]
    {
        let mut candidates = vec![
            PathBuf::from(r"C:\Program Files\Docker\Docker\resources\bin\docker.exe"),
            PathBuf::from(r"C:\ProgramData\DockerDesktop\version-bin\docker.exe"),
        ];
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            candidates.push(PathBuf::from(local).join(r"Programs\Docker\Docker\resources\bin\docker.exe"));
        }
        for path in candidates {
            if path.exists() {
                return path.to_string_lossy().to_string();
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        for path in [
            "/usr/local/bin/docker",
            "/opt/homebrew/bin/docker",
            "/Applications/Docker.app/Contents/Resources/bin/docker",
        ] {
            if Path::new(path).exists() {
                return path.to_string();
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        for path in ["/usr/bin/docker", "/usr/local/bin/docker"] {
            if Path::new(path).exists() {
                return path.to_string();
            }
        }
    }

    "docker".to_string()
}

/// Builds a `Command` targeting the resolved `docker` binary with its directory on `PATH`.
pub fn docker_command() -> Command {
    let bin = resolve_docker_bin();
    let mut cmd = Command::new(&bin);
    if let Some(parent) = Path::new(&bin).parent() {
        if !parent.as_os_str().is_empty() {
            let sep = if cfg!(windows) { ";" } else { ":" };
            let current_path = std::env::var("PATH").unwrap_or_default();
            let new_path = format!("{}{}{}", parent.to_string_lossy(), sep, current_path);
            cmd.env("PATH", new_path);
        }
    }
    cmd
}

/// Detects Docker, Docker Compose, Docker daemon health, Git, and SSH on this machine.
pub fn check_docker_prerequisites() -> PrereqStatus {
    let docker_installed = docker_command()
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    let compose_installed = if docker_installed {
        docker_command()
            .args(["compose", "version"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    } else {
        false
    };

    let daemon_running = if docker_installed {
        docker_command()
            .args(["info", "--format", "{{.ServerVersion}}"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    } else {
        false
    };

    let git_installed = Command::new("git")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    let ssh_installed = Command::new("ssh")
        .arg("-V")
        .output()
        .map(|o| o.status.success() || !o.stderr.is_empty())
        .unwrap_or(false);

    let summary = if docker_installed && compose_installed && daemon_running {
        "Docker & Compose ready".to_string()
    } else if !docker_installed {
        "Docker not installed".to_string()
    } else if !compose_installed {
        "Docker Compose v2 missing".to_string()
    } else {
        "Docker installed but daemon is not running".to_string()
    };

    PrereqStatus {
        docker_installed,
        compose_installed,
        daemon_running,
        git_installed,
        ssh_installed,
        summary,
    }
}

/// Installs Docker / Docker Compose (or starts Docker Desktop / systemd service) on Windows, Linux, or macOS.
pub fn install_docker_prerequisites() -> Result<String, String> {
    let status = check_docker_prerequisites();
    if status.ready() {
        return Ok("All Docker prerequisites are already installed and running.".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        let desktop_exe = [
            PathBuf::from(r"C:\Program Files\Docker\Docker\Docker Desktop.exe"),
            std::env::var("LOCALAPPDATA")
                .map(|l| PathBuf::from(l).join(r"Programs\Docker\Docker\Docker Desktop.exe"))
                .unwrap_or_default(),
        ]
        .into_iter()
        .find(|p| !p.as_os_str().is_empty() && p.exists());

        if !status.docker_installed && desktop_exe.is_none() {
            let winget_ok = Command::new("winget")
                .args([
                    "install",
                    "--id",
                    "Docker.DockerDesktop",
                    "-e",
                    "--accept-source-agreements",
                    "--accept-package-agreements",
                ])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);

            if winget_ok {
                return Ok("Docker Desktop installed via winget. Launch Docker Desktop to start the engine.".to_string());
            }

            // Fallback: download official Docker Desktop Installer directly
            let arch_slug = if cfg!(target_arch = "aarch64") { "arm64" } else { "amd64" };
            let url = format!(
                "https://desktop.docker.com/win/main/{}/Docker%20Desktop%20Installer.exe",
                arch_slug
            );
            let installer_path = std::env::temp_dir().join("DockerDesktopInstaller.exe");
            let dl_ok = Command::new("curl.exe")
                .args(["-fsSL", "-o", installer_path.to_string_lossy().as_ref(), &url])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            if !dl_ok {
                return Err("Failed to install Docker Desktop via winget and direct download.".to_string());
            }
            let install_out = Command::new(&installer_path)
                .args(["install", "--quiet", "--accept-license"])
                .output()
                .map_err(|e| format!("Failed to run Docker Desktop installer: {}", e))?;
            if install_out.status.success() {
                return Ok("Docker Desktop installed. Launch Docker Desktop to start the engine.".to_string());
            }
            return Err(format!(
                "Docker Desktop installer exited with code {:?}: {}",
                install_out.status.code(),
                String::from_utf8_lossy(&install_out.stderr)
            ));
        } else if !status.daemon_running {
            let exe_path = desktop_exe
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| r"C:\Program Files\Docker\Docker\Docker Desktop.exe".to_string());
            let _ = Command::new("cmd")
                .args(["/C", "start", "", &exe_path])
                .spawn();
            return Ok("Launched Docker Desktop. Wait ~20s for the engine to initialize, then click Re-check.".to_string());
        }
        Ok("Docker Desktop check completed.".to_string())
    }

    #[cfg(target_os = "linux")]
    {
        if !status.docker_installed {
            let out = Command::new("sh")
                .args(["-c", "curl -fsSL https://get.docker.com | sudo sh && sudo systemctl enable --now docker"])
                .output()
                .map_err(|e| format!("Failed to run Docker installer: {}", e))?;
            if out.status.success() {
                return Ok("Docker & Compose installed and started via systemd.".to_string());
            }
            return Err(String::from_utf8_lossy(&out.stderr).to_string());
        } else if !status.daemon_running {
            let out = Command::new("sudo")
                .args(["systemctl", "enable", "--now", "docker"])
                .output()
                .map_err(|e| e.to_string())?;
            if out.status.success() {
                return Ok("Docker daemon started via systemd.".to_string());
            }
            return Err(String::from_utf8_lossy(&out.stderr).to_string());
        }
        Ok("Linux Docker prerequisites ready.".to_string())
    }

    #[cfg(target_os = "macos")]
    {
        if !status.docker_installed {
            let out = Command::new("brew")
                .args(["install", "--cask", "docker"])
                .output()
                .map_err(|e| format!("Failed to run brew: {}", e))?;
            if out.status.success() {
                let _ = Command::new("open").args(["-a", "Docker"]).spawn();
                return Ok("Docker Desktop installed via Homebrew and launched.".to_string());
            }
            return Err(String::from_utf8_lossy(&out.stderr).to_string());
        } else if !status.daemon_running {
            let _ = Command::new("open").args(["-a", "Docker"]).spawn();
            return Ok("Launched Docker Desktop. Wait ~20s for the engine to initialize.".to_string());
        }
        Ok("macOS Docker prerequisites ready.".to_string())
    }
}
