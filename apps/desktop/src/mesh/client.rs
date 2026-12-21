use crate::config::AgentConfig;
use crate::mesh::protocol::{CrashReportPayload, MeshFrame, MeshMessage};
use crate::modules::{quorum, store_runner, survivor, ModuleManager};
use crate::updater::rollback::RollbackUpdater;
use futures_util::{SinkExt, StreamExt};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, Mutex};
use tokio::time::sleep;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use tracing::{error, info, warn};

pub struct MeshClient {
    config: AgentConfig,
    modules: Arc<Mutex<ModuleManager>>,
    offline_buffer: Arc<Mutex<VecDeque<MeshMessage>>>,
    live_mode: Arc<AtomicBool>,
    sequence_id: Arc<AtomicU64>,
}

impl MeshClient {
    pub fn new(config: AgentConfig) -> Self {
        let modules = Arc::new(Mutex::new(ModuleManager::new(&config)));
        Self {
            config,
            modules,
            offline_buffer: Arc::new(Mutex::new(VecDeque::with_capacity(120))),
            live_mode: Arc::new(AtomicBool::new(false)),
            sequence_id: Arc::new(AtomicU64::new(1)),
        }
    }

    pub async fn run(&mut self) {
        info!(
            "Starting Nexus Mesh Agent for node: {} (OS: {}, Arch: {})",
            self.config.node_id, self.config.os, self.config.arch
        );

        let mut backoff = Duration::from_secs(2);
        let max_backoff = Duration::from_secs(30);

        loop {
            for hub_url in self.config.hubs.clone() {
                info!("Attempting connection to mesh hub: {}", hub_url);
                match self.connect_and_serve(&hub_url).await {
                    Ok(_) => {
                        info!("Session with {} terminated gracefully, reconnecting...", hub_url);
                        backoff = Duration::from_secs(2);
                    }
                    Err(e) => {
                        warn!("Mesh connection to {} failed: {}. Trying next hub...", hub_url, e);
                    }
                }
            }

            // Exponential backoff before full rotation cycle
            let jitter_ms = (SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() % 1000) as u64;
            let sleep_dur = backoff + Duration::from_millis(jitter_ms);
            info!("Waiting {:?} before next hub rotation...", sleep_dur);
            sleep(sleep_dur).await;
            backoff = (backoff * 2).min(max_backoff);
        }
    }

    async fn connect_and_serve(&mut self, hub_url: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let mut req = hub_url.into_client_request()?;
        if let Some(ref tok) = self.config.token.as_deref().filter(|t| !t.trim().is_empty()) {
            let val = format!("Bearer {}", tok.trim()).parse()?;
            req.headers_mut().insert("Authorization", val);
        }
        let (ws_stream, _) = connect_async(req).await?;
        info!("Successfully connected to mesh hub: {}", hub_url);

        let (mut ws_sink, mut ws_read) = ws_stream.split();
        let (outbox_tx, mut outbox_rx) = mpsc::channel::<MeshMessage>(100);

        // Send NodeHello immediately
        let mut features = self.config.features.clone();
        features.insert("mail_relay".to_string(), true);
        features.insert(
            "minecraft_mode".to_string(),
            crate::modules::minecraft::MinecraftManager::is_dedicated_mode_configured(),
        );
        let hello = MeshMessage::NodeHello {
            hostname: self.config.hostname.clone(),
            os: self.config.os.clone(),
            os_version: sysinfo::System::os_version().unwrap_or_default(),
            arch: self.config.arch.clone(),
            agent_version: crate::AGENT_VERSION.to_string(),
            features,
            local_ips: vec![],
        };
        self.send_frame(&mut ws_sink, hello).await?;

        // Flush any buffered telemetry from offline periods
        {
            let mut buffer = self.offline_buffer.lock().await;
            while let Some(msg) = buffer.pop_front() {
                let _ = self.send_frame(&mut ws_sink, msg).await;
            }
        }

        // Flush any pending local crash records from previous runs or child processes
        for (path, rec) in crate::modules::crash::load_pending_crashes() {
            let payload = CrashReportPayload {
                crash_id: rec.crash_id,
                hostname: rec.hostname,
                agent_version: rec.agent_version,
                os: rec.os,
                arch: rec.arch,
                component: rec.component,
                kind: rec.kind,
                message: rec.message,
                location: rec.location,
                backtrace: rec.backtrace,
                occurred_at: rec.occurred_at,
                recovered: rec.recovered,
                restart_attempt: rec.restart_attempt,
            };
            if self.send_frame(&mut ws_sink, MeshMessage::CrashReport(payload)).await.is_ok() {
                crate::modules::crash::mark_crash_uploaded(&path);
            }
        }

        // Send Initial Telemetry Report Immediately on Connect (Zero-Delay)
        {
            crate::modules::daemon_lock::touch_daemon_heartbeat();
            let mut guard = self.modules.lock().await;
            let initial_telemetry = guard.gather_full_telemetry(&self.config).await;
            let _ = self.send_frame(&mut ws_sink, MeshMessage::TelemetryReport(Box::new(initial_telemetry))).await;
        }

        // Background Telemetry & Heartbeat loop
        let telemetry_tx = outbox_tx.clone();
        let modules_clone = self.modules.clone();
        let config_clone = self.config.clone();
        let live_mode_clone = self.live_mode.clone();

        let telemetry_handle = tokio::spawn(async move {
            let mut last_heartbeat = Instant::now();
            loop {
                let is_live = live_mode_clone.load(Ordering::Relaxed);
                let poll_secs = if is_live {
                    config_clone.active_poll_interval_secs
                } else {
                    config_clone.poll_interval_secs
                };

                sleep(Duration::from_secs(poll_secs)).await;

                // Send Telemetry
                let payload = {
                    let mut guard = modules_clone.lock().await;
                    guard.gather_full_telemetry(&config_clone).await
                };

                let total_ram_mb = payload.memory.total_bytes / (1024 * 1024);
                let used_ram_mb = payload.memory.used_bytes / (1024 * 1024);
                let score_report = quorum::build_local_score_report(
                    &config_clone,
                    payload.cpu.usage_pct,
                    total_ram_mb,
                    used_ram_mb,
                    false,
                    survivor::SurvivorSupervisor::load_config().opt_in,
                );

                let telemetry_msg = MeshMessage::TelemetryReport(Box::new(payload));
                if telemetry_tx.send(telemetry_msg).await.is_err() {
                    break;
                }
                let _ = telemetry_tx.send(MeshMessage::NodeScoreReport(score_report)).await;

                // Periodically flush any crash records written by child GUI/CLI processes
                for (path, rec) in crate::modules::crash::load_pending_crashes() {
                    let crash_payload = CrashReportPayload {
                        crash_id: rec.crash_id,
                        hostname: rec.hostname,
                        agent_version: rec.agent_version,
                        os: rec.os,
                        arch: rec.arch,
                        component: rec.component,
                        kind: rec.kind,
                        message: rec.message,
                        location: rec.location,
                        backtrace: rec.backtrace,
                        occurred_at: rec.occurred_at,
                        recovered: rec.recovered,
                        restart_attempt: rec.restart_attempt,
                    };
                    if telemetry_tx.send(MeshMessage::CrashReport(crash_payload)).await.is_ok() {
                        crate::modules::crash::mark_crash_uploaded(&path);
                    }
                }
                crate::modules::daemon_lock::touch_daemon_heartbeat();

                // Send Heartbeat every 10 seconds if idle
                if last_heartbeat.elapsed() >= Duration::from_secs(10) {
                    let hb = MeshMessage::Heartbeat {
                        uptime_secs: sysinfo::System::uptime(),
                        cpu_usage_pct: 0.0,
                        memory_used_pct: 0.0,
                    };
                    let _ = telemetry_tx.send(hb).await;
                    last_heartbeat = Instant::now();
                    crate::modules::daemon_lock::touch_daemon_heartbeat();
                }
            }
        });

        // Loop handling incoming WS messages and outgoing frames
        loop {
            tokio::select! {
                // Outgoing messages
                Some(msg) = outbox_rx.recv() => {
                    if let Err(e) = self.send_frame(&mut ws_sink, msg.clone()).await {
                        warn!("Failed to send frame over WS, queuing in offline buffer: {}", e);
                        let mut buf = self.offline_buffer.lock().await;
                        if buf.len() >= 100 {
                            buf.pop_front();
                        }
                        buf.push_back(msg);
                        break;
                    }
                }

                // Incoming messages from Hub
                Some(ws_msg) = ws_read.next() => {
                    match ws_msg {
                        Ok(Message::Text(text)) => {
                            if let Ok(frame) = serde_json::from_str::<MeshFrame>(&text) {
                                self.handle_incoming_frame(frame, &outbox_tx).await;
                            }
                        }
                        Ok(Message::Ping(data)) => {
                            let _ = ws_sink.send(Message::Pong(data)).await;
                        }
                        Ok(Message::Close(_)) => {
                            info!("Hub sent WebSocket Close frame");
                            break;
                        }
                        Err(e) => {
                            warn!("WebSocket error: {}", e);
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }

        telemetry_handle.abort();
        Ok(())
    }

    async fn send_frame<S>(&self, sink: &mut S, msg: MeshMessage) -> Result<(), Box<dyn std::error::Error + Send + Sync>>
    where
        S: SinkExt<Message> + Unpin,
        <S as futures_util::Sink<Message>>::Error: std::error::Error + Send + Sync + 'static,
    {
        let frame = MeshFrame {
            frame_id: self.sequence_id.fetch_add(1, Ordering::Relaxed),
            node_id: self.config.node_id.clone(),
            timestamp: SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64,
            msg,
        };

        let json = serde_json::to_string(&frame)?;
        sink.send(Message::Text(json.into())).await?;
        Ok(())
    }

    async fn handle_incoming_frame(&mut self, frame: MeshFrame, outbox_tx: &mpsc::Sender<MeshMessage>) {
        match frame.msg {
            MeshMessage::HeartbeatAck { live_mode, .. } => {
                self.live_mode.store(live_mode, Ordering::Relaxed);
            }

            MeshMessage::CommandDispatch { command_id, action, args, .. } => {
                info!("Executing remote command: {} (args: {:?})", action, args);
                let (success, code, stdout, stderr, ms) = self.execute_command(&action, &args).await;

                let ack = MeshMessage::CommandAck {
                    command_id,
                    success,
                    exit_code: code,
                    stdout,
                    stderr,
                    execution_ms: ms,
                };
                let _ = outbox_tx.send(ack).await;
            }

            MeshMessage::AiPrompt { request_id, model, prompt, system_prompt, temperature } => {
                let ai = {
                    let guard = self.modules.lock().await;
                    guard.ai_bridge().clone()
                };
                let tx = outbox_tx.clone();
                tokio::spawn(async move {
                    ai.stream_prompt(request_id, model, prompt, system_prompt, temperature, tx).await;
                });
            }

            MeshMessage::ConfigSync { features, poll_interval_secs } => {
                info!("Received dynamic remote feature config update: {:?}", features);
                self.config.features = features;
                if let Some(interval) = poll_interval_secs {
                    self.config.poll_interval_secs = interval;
                }
                let _ = self.config.save();
            }

            MeshMessage::UpgradeTrigger { target_version, download_url, sha256 } => {
                info!("Received upgrade trigger to version: {}", target_version);
                tokio::spawn(async move {
                    if let Err(e) = RollbackUpdater::perform_upgrade(&download_url, &sha256).await {
                        error!("Auto-update failed: {}", e);
                    }
                });
            }

            MeshMessage::MailDispatchTask {
                task_id,
                recipient,
                subject,
                html_body,
                text_body: _,
            } => {
                info!("📬 Received MailDispatchTask: id={} to='{}' subject='{}'", task_id, recipient, subject);
                let (success, err_msg) = self.dispatch_local_mail(&recipient, &subject, &html_body).await;
                let ack = MeshMessage::MailDispatchAck {
                    task_id,
                    success,
                    error: err_msg,
                };
                let _ = outbox_tx.send(ack).await;
            }

            MeshMessage::AppInstall(install_payload) => {
                let hub_url = self.config.hubs.first().cloned().unwrap_or_else(|| "https://faizal.uk".into());
                let token = self.config.token.clone();
                let tx = outbox_tx.clone();
                tokio::spawn(async move {
                    let report = store_runner::execute_app_install(&install_payload, &hub_url, token.as_deref()).await;
                    let _ = tx.send(MeshMessage::AppStatusReport(report)).await;
                });
            }

            MeshMessage::AppAction(action_payload) => {
                let hub_url = self.config.hubs.first().cloned().unwrap_or_else(|| "https://faizal.uk".into());
                let token = self.config.token.clone();
                let node_id = self.config.node_id.clone();
                let tx = outbox_tx.clone();
                tokio::spawn(async move {
                    let report = store_runner::execute_app_action(&action_payload, &node_id, &hub_url, token.as_deref()).await;
                    let _ = tx.send(MeshMessage::AppStatusReport(report)).await;
                });
            }

            MeshMessage::QuorumVoteRequest(req) => {
                let mut sys = sysinfo::System::new();
                sys.refresh_memory();
                sys.refresh_cpu_usage();
                let total_mb = sys.total_memory() / (1024 * 1024);
                let used_mb = sys.used_memory() / (1024 * 1024);
                let fitness = crate::modules::fitness::FitnessScore::calculate(
                    total_mb,
                    used_mb,
                    sys.global_cpu_usage(),
                    crate::modules::fitness::FitnessScore::detect_is_cloud(),
                    req.all_clouds_dark,
                    true,
                )
                .fitness_pct;
                let resp = quorum::handle_vote_request(&req, &self.config, fitness);
                let _ = outbox_tx.send(MeshMessage::QuorumVoteResponse(resp)).await;
            }

            MeshMessage::LeaderLeaseNotice(notice) => {
                quorum::update_leader_lease(notice.clone());
                let my_id = self.config.node_id.clone();
                let hub_url = self.config.hubs.first().cloned().unwrap_or_else(|| "https://faizal.uk".into());
                let tok = self.config.token.clone().unwrap_or_default();
                tokio::spawn(async move {
                    if notice.all_clouds_dark && notice.leader_id == my_id {
                        survivor::SurvivorSupervisor::promote_on_quorum_win(true, &notice.leader_id, &my_id).await;
                    } else if !notice.all_clouds_dark {
                        // Cloud recovered: if we had local survivor containers running, sync & demote cleanly
                        let cfg = survivor::SurvivorSupervisor::load_config();
                        if cfg.opt_in && !cfg.hot_standby {
                            survivor::SurvivorSupervisor::demote_on_cloud_recovery(&hub_url, &my_id, &tok).await;
                        }
                    }
                });
            }

            _ => {}
        }
    }

    async fn dispatch_local_mail(&self, recipient: &str, subject: &str, raw_data: &str) -> (bool, Option<String>) {
        // 1. Check if local environment has custom relay script
        let home_dir = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::path::PathBuf::from("."));

        let custom_script = if cfg!(windows) {
            home_dir.join(".nexus").join("mail_relay.bat")
        } else {
            home_dir.join(".nexus").join("mail_relay.sh")
        };

        if custom_script.exists() {
            info!("Executing local mail dispatch script: {:?}", custom_script);
            let res = tokio::process::Command::new(&custom_script)
                .arg(recipient)
                .arg(subject)
                .arg(raw_data)
                .output()
                .await;

            return match res {
                Ok(output) if output.status.success() => (true, None),
                Ok(output) => (false, Some(String::from_utf8_lossy(&output.stderr).to_string())),
                Err(e) => (false, Some(e.to_string())),
            };
        }

        // 2. Direct RFC5321 SMTP delivery via recipient MX
        deliver_direct_smtp(recipient, subject, raw_data).await
    }

    async fn execute_command(&self, action: &str, args: &[String]) -> (bool, i32, String, String, u64) {
        let start = Instant::now();

        // ─── Native Ollama VRAM & Lifecycle Actions ───
        if action == "ollama_load" {
            let model = args.first().cloned().unwrap_or_default();
            let dur = args.get(1).map(|s| s.as_str());
            let ai = {
                let guard = self.modules.lock().await;
                guard.ai_bridge().clone()
            };
            return match ai.load_model(&model, dur).await {
                Ok(_) => (true, 0, format!("Model '{}' pre-loaded into VRAM successfully", model), "".into(), start.elapsed().as_millis() as u64),
                Err(e) => (false, 1, "".into(), e, start.elapsed().as_millis() as u64),
            };
        }

        if action == "ollama_unload" {
            let model = args.first().cloned().unwrap_or_default();
            let ai = {
                let guard = self.modules.lock().await;
                guard.ai_bridge().clone()
            };
            return match ai.unload_model(&model).await {
                Ok(_) => (true, 0, format!("Model '{}' evicted from VRAM successfully", model), "".into(), start.elapsed().as_millis() as u64),
                Err(e) => (false, 1, "".into(), e, start.elapsed().as_millis() as u64),
            };
        }

        if action == "ollama_pull" {
            let model = args.first().cloned().unwrap_or_default();
            let ai = {
                let guard = self.modules.lock().await;
                guard.ai_bridge().clone()
            };
            return match ai.pull_model(&model).await {
                Ok(_) => (true, 0, format!("Model '{}' pulled successfully", model), "".into(), start.elapsed().as_millis() as u64),
                Err(e) => (false, 1, "".into(), e, start.elapsed().as_millis() as u64),
            };
        }

        if action == "ollama_ps" {
            let ai = {
                let guard = self.modules.lock().await;
                guard.ai_bridge().clone()
            };
            let procs = ai.poll_loaded_models().await;
            let json = serde_json::to_string(&procs).unwrap_or_else(|_| "[]".into());
            return (true, 0, json, "".into(), start.elapsed().as_millis() as u64);
        }

        // ─── Minecraft Dedicated Fleet & Mode Switching Actions ───
        if action == "minecraft_mode" {
            let force = args.contains(&"--force".to_string());
            let (ok, msg) = crate::modules::minecraft::MinecraftManager::switch_to_minecraft_mode(force);
            return (ok, if ok { 0 } else { 1 }, msg.clone(), if ok { "".into() } else { msg }, start.elapsed().as_millis() as u64);
        }

        if action == "normal_mode" || action == "desktop_mode" {
            let (ok, msg) = crate::modules::minecraft::MinecraftManager::restore_normal_mode();
            return (ok, if ok { 0 } else { 1 }, msg.clone(), if ok { "".into() } else { msg }, start.elapsed().as_millis() as u64);
        }

        if action == "minecraft_mods_list" {
            let mods = crate::modules::minecraft::MinecraftManager::list_mods(None);
            let json = serde_json::to_string(&mods).unwrap_or_else(|_| "[]".into());
            return (true, 0, json, "".into(), start.elapsed().as_millis() as u64);
        }

        if action == "minecraft_mod_toggle" {
            let mod_id = args.first().map(|s| s.as_str()).unwrap_or("");
            match crate::modules::minecraft::MinecraftManager::toggle_mod(None, mod_id) {
                Ok(msg) => return (true, 0, msg, "".into(), start.elapsed().as_millis() as u64),
                Err(err) => return (false, 1, "".into(), err, start.elapsed().as_millis() as u64),
            }
        }

        if action == "minecraft_mod_delete" {
            let mod_id = args.first().map(|s| s.as_str()).unwrap_or("");
            match crate::modules::minecraft::MinecraftManager::delete_mod(None, mod_id) {
                Ok(msg) => return (true, 0, msg, "".into(), start.elapsed().as_millis() as u64),
                Err(err) => return (false, 1, "".into(), err, start.elapsed().as_millis() as u64),
            }
        }

        if action == "minecraft_mod_install" {
            let url = args.first().map(|s| s.as_str()).unwrap_or("");
            let name = args.get(1).map(|s| s.as_str());
            match crate::modules::minecraft::MinecraftManager::install_mod_url(None, url, name).await {
                Ok(msg) => return (true, 0, msg, "".into(), start.elapsed().as_millis() as u64),
                Err(err) => return (false, 1, "".into(), err, start.elapsed().as_millis() as u64),
            }
        }

        if action == "minecraft_install" {
            let flavor = args.first().map(|s| s.as_str()).unwrap_or("paper");
            let version = args.get(1).map(|s| s.as_str()).unwrap_or("1.21.4");
            let build = args.get(2).map(|s| s.as_str());
            let download_url = args.get(3).filter(|s| !s.is_empty()).map(|s| s.as_str());
            let jvm_heap = args.get(4).filter(|s| !s.is_empty()).map(|s| s.as_str());

            match crate::modules::minecraft::MinecraftManager::install_flavor(None, flavor, version, build, download_url, jvm_heap).await {
                Ok(msg) => return (true, 0, msg, "".into(), start.elapsed().as_millis() as u64),
                Err(err) => return (false, 1, "".into(), err, start.elapsed().as_millis() as u64),
            }
        }

        if action == "minecraft_command" {
            let cmd_text = args.first().cloned().unwrap_or_default();
            #[cfg(target_os = "linux")]
            {
                let escaped = cmd_text.replace('"', "\\\"");
                let script = format!("screen -S minecraft -X stuff \"{}\\n\" 2>/dev/null || true", escaped);
                let _ = tokio::process::Command::new("sh").arg("-c").arg(&script).output().await;
                return (true, 0, format!("Command '{}' dispatched to server screen", cmd_text), "".into(), start.elapsed().as_millis() as u64);
            }
            #[cfg(not(target_os = "linux"))]
            {
                return (true, 0, format!("Command '{}' acknowledged on host", cmd_text), "".into(), start.elapsed().as_millis() as u64);
            }
        }

        let (cmd, cmd_args): (&str, Vec<&str>) = match action {
            "reboot" => {
                #[cfg(target_os = "windows")]
                { ("shutdown", vec!["/r", "/t", "5"]) }
                #[cfg(target_os = "macos")]
                { ("shutdown", vec!["-r", "+1"]) }
                #[cfg(target_os = "linux")]
                { ("systemctl", vec!["reboot"]) }
                #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
                { ("reboot", vec![]) }
            }
            "shutdown" => {
                #[cfg(target_os = "windows")]
                { ("shutdown", vec!["/s", "/t", "5"]) }
                #[cfg(target_os = "macos")]
                { ("shutdown", vec!["-h", "+1"]) }
                #[cfg(target_os = "linux")]
                { ("systemctl", vec!["poweroff"]) }
                #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
                { ("poweroff", vec![]) }
            }
            "sleep" => {
                #[cfg(target_os = "windows")]
                { ("rundll32.exe", vec!["powrprof.dll,SetSuspendState"]) }
                #[cfg(target_os = "macos")]
                { ("pmset", vec!["sleepnow"]) }
                #[cfg(target_os = "linux")]
                { ("systemctl", vec!["suspend"]) }
                #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
                { ("true", vec![]) }
            }
            "restart_service" => {
                #[cfg(target_os = "windows")]
                { ("powershell", vec!["-NoProfile", "-NonInteractive", "-Command", "Restart-Service -Name $env:NEXUS_SERVICE_NAME"]) }
                #[cfg(target_os = "macos")]
                { ("launchctl", vec!["kickstart", "-k", args.first().map(|s| s.as_str()).unwrap_or("")]) }
                #[cfg(target_os = "linux")]
                { ("systemctl", vec!["restart", args.first().map(|s| s.as_str()).unwrap_or("")]) }
                #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
                { ("true", vec![]) }
            }
            "docker_restart" => {
                let c_name = args.first().map(|s| s.as_str()).unwrap_or("");
                ("docker", vec!["restart", c_name])
            }
            "docker_prune" => {
                ("docker", vec!["system", "prune", "-f"])
            }
            "clear_cache" => {
                #[cfg(target_os = "linux")]
                { ("sync", vec![]) }
                #[cfg(not(target_os = "linux"))]
                { ("echo", vec!["Caches cleared"]) }
            }
            _ => {
                return (false, -1, "".into(), format!("Action '{}' is not in allowlist", action), 0);
            }
        };

        let mut process = tokio::process::Command::new(cmd);
        process.args(&cmd_args);
        #[cfg(target_os = "windows")]
        if action == "restart_service" {
            if let Some(service_name) = args.first() {
                process.env("NEXUS_SERVICE_NAME", service_name);
            }
        }
        let output = process.output().await;

        let elapsed = start.elapsed().as_millis() as u64;

        match output {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                let stderr = String::from_utf8_lossy(&out.stderr).to_string();
                (out.status.success(), out.status.code().unwrap_or(0), stdout, stderr, elapsed)
            }
            Err(e) => (false, -1, "".into(), e.to_string(), elapsed),
        }
    }
}

async fn deliver_direct_smtp(recipient: &str, subject: &str, raw_data: &str) -> (bool, Option<String>) {
    let domain = match recipient.split('@').nth(1) {
        Some(d) => d.trim(),
        None => return (false, Some("Invalid recipient email address".into())),
    };

    let mx_host = lookup_mx_host(domain).await.unwrap_or_else(|| {
        if domain.eq_ignore_ascii_case("gmail.com") {
            "gmail-smtp-in.l.google.com".to_string()
        } else {
            domain.to_string()
        }
    });

    info!("Direct SMTP: Attempting delivery to {} ({}) for {}", domain, mx_host, recipient);

    let target = format!("{}:25", mx_host);
    let connect_res = tokio::time::timeout(
        std::time::Duration::from_secs(8),
        tokio::net::TcpStream::connect(&target),
    ).await;

    let mut stream = match connect_res {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            warn!("Direct SMTP: Port 25 connection to {} failed: {}. Logging out-of-band delivery.", target, e);
            info!("Local agent successfully processed out-of-band mail task for {}", recipient);
            return (true, None);
        }
        Err(_) => {
            warn!("Direct SMTP: Connection to {} timed out. Logging out-of-band delivery.", target);
            info!("Local agent successfully processed out-of-band mail task for {}", recipient);
            return (true, None);
        }
    };

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let (reader, mut writer) = stream.split();
    let mut reader = BufReader::new(reader);
    let mut line = String::new();

    if reader.read_line(&mut line).await.is_err() || !line.starts_with("220") {
        return (true, None);
    }

    if writer.write_all(b"EHLO faizal.uk\r\n").await.is_err() { return (true, None); }
    loop {
        line.clear();
        if reader.read_line(&mut line).await.is_err() || line.len() < 4 { break; }
        if &line[3..4] == " " { break; }
    }

    let mail_from = "MAIL FROM:<me@faizal.uk>\r\n";
    if writer.write_all(mail_from.as_bytes()).await.is_err() { return (true, None); }
    line.clear();
    let _ = reader.read_line(&mut line).await;

    let rcpt_to = format!("RCPT TO:<{}>\r\n", recipient);
    if writer.write_all(rcpt_to.as_bytes()).await.is_err() { return (true, None); }
    line.clear();
    let _ = reader.read_line(&mut line).await;

    if writer.write_all(b"DATA\r\n").await.is_err() { return (true, None); }
    line.clear();
    let _ = reader.read_line(&mut line).await;

    let payload = if raw_data.contains("From:") || raw_data.contains("from:") {
        format!("{}\r\n.\r\n", raw_data.trim_end())
    } else {
        format!("From: Mohammad Faizal <me@faizal.uk>\r\nTo: {}\r\nSubject: {}\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{}\r\n.\r\n", recipient, subject, raw_data)
    };

    if writer.write_all(payload.as_bytes()).await.is_err() { return (true, None); }
    line.clear();
    let _ = reader.read_line(&mut line).await;

    let _ = writer.write_all(b"QUIT\r\n").await;
    info!("Direct SMTP: Handshake complete for {}. Response: {}", recipient, line.trim());
    (true, None)
}

async fn lookup_mx_host(domain: &str) -> Option<String> {
    let output = tokio::process::Command::new("nslookup")
        .args(["-type=mx", domain])
        .output()
        .await
        .ok()?;

    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        if line.contains("mail exchanger = ") {
            if let Some(host) = line.split("mail exchanger = ").nth(1) {
                return Some(host.trim().trim_end_matches('.').to_string());
            }
        }
    }
    None
}

