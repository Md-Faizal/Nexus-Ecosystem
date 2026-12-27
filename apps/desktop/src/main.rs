mod config;
#[cfg(feature = "gui")]
mod gui;
mod mesh;
mod modules;
mod service;
mod updater;

use clap::{Parser, Subcommand};
use config::AgentConfig;
use mesh::client::MeshClient;
use service::ServiceManager;
use tracing::info;

pub const AGENT_VERSION: &str = match option_env!("NEXUS_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

#[derive(Parser)]
#[command(name = "nexus")]
#[command(bin_name = "nexus")]
#[command(author = "Faizal")]
#[command(version = AGENT_VERSION)]
#[command(about = "Unified distributed fleet telemetry & remote cluster operations console", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Override the primary mesh hub URL (e.g. wss://faizal.uk/api/mesh/ws)
    #[arg(short = 'H', long)]
    hub: Option<String>,

    /// Override the local Ollama AI endpoint (default: http://127.0.0.1:11434)
    #[arg(long)]
    ai_endpoint: Option<String>,

    /// Optional Admin PIN for cluster commands (or set NEXUS_ADMIN_PIN / FAIZAL_ADMIN_PIN env var)
    #[arg(long)]
    pin: Option<String>,

    /// Run in foreground directly (default when no command provided)
    #[arg(long)]
    run: bool,
}

#[derive(Subcommand)]
enum Commands {
    /// [CRITICAL] Start background telemetry agent, WebSocket mesh tunnel & taskbar tray
    Run {
        /// Run directly in foreground without detaching into a background worker
        #[arg(short, long)]
        foreground: bool,

        /// Detach from any attached console immediately (used by Windows auto-start)
        #[arg(long, hide = true)]
        silent: bool,

        /// Wait briefly for an exiting daemon to release its lock (used by auto-updater)
        #[arg(long, hide = true)]
        wait_lock: bool,
    },

    /// Run the centralized Nexus Web Hub, REST API & CAN-Bus WebSocket server
    #[cfg(feature = "hub")]
    Hub {
        /// Port to bind the HTTP/API server (default: 3002 or PORT env)
        #[arg(short, long)]
        port: Option<u16>,
    },

    /// Show local node identity, live hardware telemetry, and daemon status
    Status,

    /// Open the Nexus Node Monitor native desktop GUI
    #[command(alias = "dashboard", alias = "ui")]
    Gui,

    /// Upgrade to Administrator / Root background service (triggers UAC / sudo)
    Elevate,

    /// Inspect dynamically discovered cluster nodes and edge workstations
    Cluster,

    /// Inspect cluster services, docker containers, and game servers
    Services,

    /// Restart a cluster service, or restart the local Nexus agent daemon if omitted
    Restart {
        /// Name or ID of service to restart across the cluster (optional: if omitted, restarts local agent daemon)
        service: Option<String>,
    },

    /// Start a service across the cluster, or start the local Nexus agent daemon if omitted
    Start {
        /// Name or ID of service to start across the cluster (optional: if omitted, starts local agent daemon)
        service: Option<String>,
    },

    /// Stop a service across the cluster, or stop the local Nexus daemon if omitted
    Stop {
        /// Name or ID of service to stop across the cluster. If omitted, stops the local background daemon.
        service: Option<String>,
    },

    /// Completely stop, purge, and uninstall Nexus Agent from this system
    #[command(alias = "uninstall", alias = "delete")]
    Purge {
        /// Force removal without interactive confirmation
        #[arg(short, long)]
        force: bool,
    },

    /// View 24h cluster error logs and system health digest
    Health,

    /// Inspect or clear local crash records & recovery telemetry
    Crashes {
        /// Clear local crash records and circuit-breaker state
        #[arg(long)]
        clear: bool,
        /// Output crash records as JSON
        #[arg(long)]
        json: bool,
    },

    /// Manage native OS background service (systemd, Windows Startup, launchd)
    Service {
        #[command(subcommand)]
        action: ServiceCommands,
    },

    /// Chat interactively in terminal (Fleet Chat & Distributed AI Studio)
    Chat {
        /// Optional console mode: 'chat' (Fleet Chat) or 'ai' (Distributed AI Studio) or 'local'
        #[arg(short = 'c', long)]
        mode: Option<String>,

        /// Target a specific compute PC (e.g. potato-pro, rida-260-p020il, local)
        #[arg(short = 'n', long)]
        node: Option<String>,

        /// Optional model to use (e.g. qwen2.5-coder:7b)
        #[arg(short = 'm', long)]
        model: Option<String>,

        /// Force offline standalone local mode (direct to 127.0.0.1:11434)
        #[arg(short = 'l', long)]
        local: bool,

        /// Instantly resume a saved conversation session by ID or index
        #[arg(short = 'r', long)]
        resume: Option<String>,
    },

    /// List models currently active in VRAM / RAM
    Ps,

    /// Pre-load model weights into VRAM
    Load {
        /// Model name to load
        model: String,
        /// Keep-alive duration (default: 15m)
        #[arg(short, long, default_value = "15m")]
        time: String,
    },

    /// Evict model weights from VRAM immediately
    Unload {
        /// Model name to unload
        model: String,
    },

    /// Run single prompt through local AI model and stream output to terminal
    Ai {
        /// Prompt to execute
        #[arg(required = true)]
        prompt: Vec<String>,

        /// Optional model override
        #[arg(short, long)]
        model: Option<String>,
    },

    /// List all local AI models available on Ollama
    Models,

    /// Display comprehensive manual & operator guide
    Manual,

    /// Check for updates and automatically upgrade the agent binary
    Update {
        /// Only check for updates without installing
        #[arg(long)]
        check: bool,

        /// Force re-download and re-install even if version matches
        #[arg(long)]
        force: bool,

        /// Custom update manifest URL
        #[arg(long, default_value = "https://faizal.uk/releases/latest.json")]
        manifest_url: String,
    },

    /// Low-latency reverse TCP tunneling for game servers & distributed edge ingress
    Tunnel {
        #[command(subcommand)]
        action: TunnelCommands,
    },

    /// Dedicated Minecraft server node orchestration & auto-tuning (Forge, Fabric, Paper, Vanilla)
    Mc {
        #[command(subcommand)]
        action: McCommands,
    },

    /// Manage Nexus Identity authentication (login, logout, status)
    Auth {
        #[command(subcommand)]
        action: AuthCommands,
    },

    /// Manage Edge Survivor role (Doomsday failsafe upholding macOS, Hub, and Mail locally)
    Survivor {
        #[command(subcommand)]
        action: SurvivorCommands,
    },

    /// Discover Nexus peer nodes and services on the local Wi-Fi / LAN via mDNS
    Discover {
        /// Scan duration in seconds (defaults to 3)
        #[arg(short, long, default_value = "3")]
        timeout: u64,

        /// Output results as JSON
        #[arg(long)]
        json: bool,
    },

    /// Steam-like Nexus Store: install, run, sync, and fail over Docker + SQLite apps & games
    Store {
        #[command(subcommand)]
        action: StoreCommands,
    },

    /// Inspect or run Score-Weighted Quorum Leader elections and overflow policy
    Quorum {
        #[command(subcommand)]
        action: QuorumCommands,
    },

    /// Unified Rust Blue/Green & Cluster Quorum Watchdog (replaces shell healthwatch scripts)
    Watchdog {
        #[command(subcommand)]
        action: WatchdogCommands,
    },

    /// 1-Click Bare-Metal VM Provisioning: install Docker, Nginx, Cloudflared, Nexus Agent & Core Hub replica
    Provision {
        /// SSH target (e.g. ubuntu@192.168.1.50 or 192.168.1.50)
        target: String,
        /// SSH port
        #[arg(long, default_value_t = 22)]
        port: u16,
        /// Optional SSH private key path
        #[arg(short = 'i', long)]
        identity_file: Option<String>,
        /// Optional SSH password (ephemeral, never stored)
        #[arg(long)]
        password: Option<String>,
        /// Optional Cloudflare Tunnel token for HA ingress
        #[arg(long)]
        cf_token: Option<String>,
        /// Skip deploying Core Hub replica (only join as compute/edge agent)
        #[arg(long)]
        no_core: bool,
    },

    /// Detect (and optionally auto-install) Docker, Docker Compose, Git, and SSH prerequisites
    Doctor {
        /// Automatically install or start missing prerequisites (Docker, Compose)
        #[arg(long)]
        fix: bool,
        /// Output diagnostics as JSON
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum StoreCommands {
    /// List all apps & games in the Nexus Store (including x86_64 markers & node installs)
    List,
    /// Install or deploy a Store app/game onto a node (auto-selects leader if --node omitted)
    Install {
        app_id: String,
        #[arg(short, long)]
        node: Option<String>,
        #[arg(long)]
        no_start: bool,
    },
    /// Start an installed Store app/game
    Start {
        app_id: String,
        #[arg(short, long)]
        node: Option<String>,
    },
    /// Stop an installed Store app/game
    Stop {
        app_id: String,
        #[arg(short, long)]
        node: Option<String>,
    },
    /// Sync SQLite DB / game save snapshots for an app across nodes
    Sync {
        app_id: String,
        #[arg(short, long)]
        node: Option<String>,
    },
    /// Trigger Quorum failover for an app/game to the healthiest eligible node
    Failover {
        app_id: String,
        #[arg(short, long)]
        node: Option<String>,
    },
    /// Show full Store page details (description, version, changelog, GitHub repo, install path)
    Info {
        app_id: String,
    },
    /// Open the local installation folder for an app in the OS file explorer
    Open {
        app_id: String,
    },
    /// Launch the app's web URL in your default browser
    Launch {
        app_id: String,
    },
    /// Uninstall an installed Store app/game (keeps SQLite DBs unless --purge is passed)
    Uninstall {
        app_id: String,
        #[arg(short, long)]
        node: Option<String>,
        #[arg(long)]
        purge: bool,
    },
    /// View recent Docker container logs for a locally installed app
    Logs {
        app_id: String,
        #[arg(long, default_value_t = 60)]
        tail: usize,
    },
    /// Run health, port latency, and SQLite PRAGMA quick_check diagnostics for an app
    Test {
        app_id: String,
    },
    /// Push a CI/CD version rollout across ALL nodes where this app is installed
    Rollout {
        app_id: String,
        version: String,
        #[arg(long)]
        image: Option<String>,
    },
}

#[derive(Subcommand)]
enum WatchdogCommands {
    /// Start the unified Blue/Green & cluster leader watchdog daemon
    Run,
    /// Probe and print current Blue/Green slot health for all configured targets
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Manually switch a target between blue and green slots (after health verification)
    Switch {
        /// Target app name in watchdog.json
        target: String,
        /// Optional explicit slot ('blue' or 'green'); toggles if omitted
        #[arg(long)]
        slot: Option<String>,
    },
    /// Write a starter watchdog.json config file if one does not exist
    Init,
}

#[derive(Subcommand)]
enum QuorumCommands {
    /// Show live candidate scores, active leases, and election history
    Status,
    /// Trigger an immediate score-weighted quorum leader election
    Elect {
        #[arg(short, long, default_value = "cluster_leader")]
        scope: String,
        #[arg(short, long)]
        node: Option<String>,
    },
    /// View or update Home PC Core-3 failover policy (outage_only | threshold_overflow)
    Policy {
        /// Optional new mode: outage_only | threshold_overflow
        mode: Option<String>,
        #[arg(long)]
        cpu_threshold: Option<f32>,
        #[arg(long)]
        ram_threshold: Option<f32>,
        #[arg(long)]
        fitness_floor: Option<f32>,
    },
}

#[derive(Subcommand)]
enum SurvivorCommands {
    /// Opt this local workstation into upholding the cluster
    OptIn {
        /// Keep local Docker containers warm in the background
        #[arg(long)]
        hot_standby: bool,

        /// Optional Cloudflare Tunnel token
        #[arg(long)]
        token: Option<String>,
    },

    /// Opt out of upholding the cluster
    OptOut,

    /// Show current survivor role, mirrored database sizes, and sync age
    Status,

    /// Force an immediate database snapshot sync from the cloud hub
    Sync,

    /// Run a dry-run test spin-up of local survivor containers
    Test,
}

#[derive(Subcommand)]
enum TunnelCommands {
    /// Run reverse tunnel edge gateway on cloud ingress node
    Listen {
        /// Public address for incoming game clients
        #[arg(short, long, default_value = "0.0.0.0:25565")]
        bind: String,

        /// Internal control address for local server connection
        #[arg(short, long, default_value = "0.0.0.0:25560")]
        control: String,

        /// Authentication token required from reverse client
        #[arg(short, long)]
        token: Option<String>,
    },

    /// Connect reverse tunnel worker from local node to cloud edge gateway
    Connect {
        /// Cloud edge gateway control address (e.g. 35.208.86.56:25560 or pro:25560)
        #[arg(short, long)]
        edge: String,

        /// Local game server address
        #[arg(short, long, default_value = "127.0.0.1:25565")]
        target: String,

        /// Authentication token matching edge gateway
        #[arg(short, long)]
        token: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum AuthCommands {
    /// Sign in to Nexus Identity via RFC 8628 device authorization or PAT
    Login {
        /// Optional Personal Access Token (nex_live_...) to set directly
        #[arg(long)]
        token: Option<String>,
    },
    /// Show current authenticated user session or token status
    Status,
    /// Revoke and log out of the current Nexus session
    Logout,
}

#[derive(Subcommand)]
pub enum McCommands {
    /// Auto-provision dedicated Minecraft server, tuning JVM heap and network kernel
    Setup {
        /// Installation / Server directory
        #[arg(short, long, default_value = ".")]
        dir: String,

        /// Custom JVM max heap in MB (auto-calculated from system RAM if omitted)
        #[arg(long)]
        heap: Option<u64>,

        /// Override server execution command (auto-detected if omitted)
        #[arg(short, long)]
        exec: Option<String>,

        /// Switch Linux target to headless multi-user.target
        #[arg(long)]
        headless: bool,

        /// Apply BBR and low-latency TCP network sysctl parameters
        #[arg(long)]
        sysctl: bool,
    },

    /// Inspect local Minecraft server process, memory RSS, and node telemetry
    Status {
        /// Server directory to inspect configuration presence
        #[arg(short, long)]
        dir: Option<String>,
    },

    /// Apply Linux kernel BBR and FQ network optimizations for latency
    TuneSysctl,

    /// Manage installed Minecraft mods (list, toggle, remove, install)
    Mods {
        #[command(subcommand)]
        action: McModCommands,

        /// Server directory (optional)
        #[arg(short, long)]
        dir: Option<String>,
    },

    /// Remote Minecraft Fleet Operations (live status, start/stop/restart, active guard, mode switch)
    Remote {
        #[command(subcommand)]
        action: McRemoteCommands,

        /// Remote target host or IP (default: $NEXUS_MC_HOST or 192.168.29.36)
        #[arg(short = 'H', long)]
        host: Option<String>,

        /// Remote SSH user (default: rida)
        #[arg(short, long)]
        user: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum McModCommands {
    /// List all installed mods and their status (.jar vs .jar.disabled)
    List,

    /// Toggle a mod between enabled (.jar) and disabled (.jar.disabled)
    Toggle {
        /// Mod name or filename
        name: String,
    },

    /// Remove/uninstall a mod from the mods folder
    Remove {
        /// Mod name or filename
        name: String,
    },

    /// Download and install a mod jar from URL
    Add {
        /// Direct download URL for the mod .jar
        url: String,

        /// Target filename (optional)
        #[arg(short, long)]
        filename: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum McRemoteCommands {
    /// Live telemetry: Host CPU, RAM, Minecraft server PID, memory RSS, and reverse tunnel status
    Status {
        /// Watch and continuously refresh every 2 seconds
        #[arg(short, long)]
        watch: bool,
    },

    /// Switch remote host operating target (headless 'minecraft' mode vs 'normal' GNOME desktop)
    Mode {
        /// Target mode: 'minecraft' (frees 1.2GB+ RAM) or 'normal' (restores desktop)
        target: String,

        /// Bypass local user active-use cancellation grace period
        #[arg(short, long)]
        force: bool,
    },

    /// Remotely shut down / power off the target machine
    Shutdown,

    /// Remotely reboot the target machine
    Reboot,

    /// Start the Minecraft server service on the remote node
    Start,

    /// Stop the Minecraft server service on the remote node
    Stop,

    /// Restart the Minecraft server service on the remote node
    Restart,

    /// Send in-game command to Minecraft console (e.g. 'time set day', 'op Fazz', 'difficulty hard')
    Cmd {
        /// Command to execute on Minecraft server
        command: String,
    },

    /// Tail live Minecraft server logs (latest.log)
    Logs {
        /// Initial line count to tail
        #[arg(short = 'n', long, default_value = "40")]
        lines: usize,

        /// Follow stream continuously
        #[arg(short, long)]
        follow: bool,
    },

    /// Read or update server.properties remotely (e.g. 'nx mc remote prop view-distance 6')
    Prop {
        /// Property key name
        key: String,

        /// New value (omitting prints current value)
        value: Option<String>,
    },
}

#[derive(Subcommand)]
enum ServiceCommands {
    /// Install and enable agent to run automatically on system boot
    Install {
        /// Install for current user only without root/admin privileges
        #[arg(long)]
        user: bool,
    },
    /// Stop and remove the background service
    Uninstall {
        #[arg(long)]
        user: bool,
    },
    /// Start the background service
    Start {
        #[arg(long)]
        user: bool,
    },
    /// Stop the background service
    Stop {
        #[arg(long)]
        user: bool,
    },
    /// Restart the background service
    Restart {
        #[arg(long)]
        user: bool,
    },
    /// Check background service status
    Status {
        #[arg(long)]
        user: bool,
    },
}

fn is_daemon_running() -> bool {
    modules::daemon_lock::is_daemon_running()
}

#[cfg(target_os = "windows")]
fn enable_virtual_terminal_processing() {
    use windows_sys::Win32::System::Console::{
        GetConsoleMode, GetStdHandle, SetConsoleMode, ENABLE_VIRTUAL_TERMINAL_PROCESSING,
        STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
    };
    unsafe {
        let h_out = GetStdHandle(STD_OUTPUT_HANDLE);
        if h_out != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            let mut mode = 0u32;
            if GetConsoleMode(h_out, &mut mode) != 0 {
                let _ = SetConsoleMode(h_out, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
            }
        }
        let h_err = GetStdHandle(STD_ERROR_HANDLE);
        if h_err != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            let mut mode = 0u32;
            if GetConsoleMode(h_err, &mut mode) != 0 {
                let _ = SetConsoleMode(h_err, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
            }
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "windows")]
    {
        if std::env::args().any(|a| a == "--silent") {
            unsafe {
                windows_sys::Win32::System::Console::FreeConsole();
            }
        } else {
            enable_virtual_terminal_processing();
        }
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "nexus_agent=info".into()),
        )
        .init();

    // Ergonomic CLI translation: if user ran "nexus services install" (plural), map to "service"
    let mut raw_args: Vec<String> = std::env::args().collect();
    if raw_args.len() >= 2 && raw_args[1].eq_ignore_ascii_case("services") {
        if raw_args.len() >= 3 {
            let sub = raw_args[2].to_lowercase();
            if matches!(sub.as_str(), "install" | "uninstall" | "start" | "stop" | "restart" | "status") {
                raw_args[1] = "service".to_string();
            }
        }
    }

    let cli = Cli::parse_from(&raw_args);
    let (crash_component, auto_recover_daemon) = match &cli.command {
        Some(Commands::Run { foreground: true, silent: false, .. }) => ("daemon", true),
        Some(Commands::Gui) => ("gui", false),
        _ => ("cli", false),
    };
    modules::crash::install_crash_handlers(crash_component, auto_recover_daemon);
    let mut config = AgentConfig::load_or_init();

    if let Some(hub) = cli.hub {
        config.hubs.insert(0, hub);
    }
    if let Some(ai) = cli.ai_endpoint {
        config.ai_endpoint = ai;
    }

    if let Some(ref p) = cli.pin {
        config.token = Some(p.clone());
        let _ = config.save();
    }

    let primary_hub = config.hubs.first().cloned().unwrap_or_else(|| "wss://faizal.uk/api/mesh/ws".into());
    let admin_pin = cli.pin.clone()
        .or_else(|| std::env::var("NEXUS_ADMIN_PIN").ok())
        .or_else(|| std::env::var("FAIZAL_ADMIN_PIN").ok())
        .or_else(|| config.token.clone());

    match cli.command {
        Some(Commands::Run { foreground, silent, wait_lock }) => {
            handle_run_command(config, foreground, silent, wait_lock).await?;
        }

        #[cfg(feature = "hub")]
        Some(Commands::Hub { port }) => {
            let mut app_config = nexus_core::config::AppConfig::from_env();
            if let Some(p) = port {
                app_config.port = p;
            }
            println!("\x1b[1;32m[Nexus Hub]\x1b[0m Starting universal core engine on http://0.0.0.0:{}", app_config.port);
            if let Err(e) = nexus_core::run_server(app_config).await {
                eprintln!("\x1b[1;31m[Nexus Hub Error]\x1b[0m {e}");
                std::process::exit(1);
            }
        }

        Some(Commands::Gui) => {
            #[cfg(feature = "gui")]
            {
                gui::launch_gui();
            }
            #[cfg(not(feature = "gui"))]
            {
                eprintln!("Nexus GUI is disabled in this headless build. Use `nexus run` or `nexus watchdog run`.");
            }
        }

        Some(Commands::Crashes { clear, json }) => {
            if clear {
                let removed = modules::crash::clear_local_crashes().unwrap_or(0);
                println!("\x1b[32m✓ Cleared {} local crash record(s).\x1b[0m", removed);
            } else {
                let crashes = modules::crash::list_recent_crashes(25);
                if json {
                    let payload: Vec<_> = crashes
                        .iter()
                        .map(|(uploaded, rec)| serde_json::json!({ "uploaded": uploaded, "record": rec }))
                        .collect();
                    println!("{}", serde_json::to_string_pretty(&payload)?);
                } else if crashes.is_empty() {
                    println!("\x1b[32m✓ No local crash records found.\x1b[0m");
                    println!("\x1b[90mCrash directory: {}\x1b[0m", modules::crash::crash_root_dir().display());
                } else {
                    println!("\x1b[1;36m=== Nexus Local Crash Records ({}) ===\x1b[0m", crashes.len());
                    for (uploaded, rec) in crashes {
                        let sync_tag = if uploaded { "\x1b[32mUPLOADED\x1b[0m" } else { "\x1b[33mPENDING\x1b[0m" };
                        let rec_tag = if rec.recovered { "\x1b[32mRECOVERED\x1b[0m" } else { "\x1b[90mNO-RECOVER\x1b[0m" };
                        println!(
                            "  \x1b[1m{}\x1b[0m [{}] [{}] ({}/{}) {} @ {}",
                            rec.occurred_at, sync_tag, rec_tag, rec.component, rec.kind, rec.message, rec.location
                        );
                    }
                }
            }
        }

        Some(Commands::Elevate) => {
            println!("\x1b[1;36m=== Nexus Elevation: Requesting Administrator / Root Privileges ===\x1b[0m");
            #[cfg(target_os = "windows")]
            {
                println!("Triggering Windows User Account Control (UAC) elevation prompt...");
                let script = "Start-Process powershell -Verb RunAs -ArgumentList '-NoProfile -ExecutionPolicy Bypass -Command \"irm https://faizal.uk/install.ps1 | iex\"'";
                let status = std::process::Command::new("powershell")
                    .args(["-NoProfile", "-Command", script])
                    .status();
                match status {
                    Ok(s) if s.success() => println!("\x1b[32mElevation prompt launched! Complete the prompt to register system service.\x1b[0m"),
                    _ => eprintln!("\x1b[31mFailed to launch UAC elevation prompt.\x1b[0m"),
                }
            }
            #[cfg(target_os = "macos")]
            {
                println!("Requesting sudo elevation for macOS launchd daemon installation...");
                let status = std::process::Command::new("sudo")
                    .args(["sh", "-c", "curl -fsSL https://faizal.uk/install.sh | bash"])
                    .status();
                match status {
                    Ok(s) if s.success() => println!("\x1b[32mSuccessfully elevated and installed root launchd daemon!\x1b[0m"),
                    _ => eprintln!("\x1b[31mElevation failed or sudo cancelled.\x1b[0m"),
                }
            }
            #[cfg(target_os = "linux")]
            {
                println!("Requesting sudo elevation for Linux systemd service installation...");
                let status = std::process::Command::new("sudo")
                    .args(["sh", "-c", "curl -fsSL https://faizal.uk/install.sh | bash"])
                    .status();
                match status {
                    Ok(s) if s.success() => println!("\x1b[32mSuccessfully elevated and installed root systemd service!\x1b[0m"),
                    _ => eprintln!("\x1b[31mElevation failed or sudo cancelled.\x1b[0m"),
                }
            }
            #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
            {
                eprintln!("\x1b[31mElevate is not supported on this operating system.\x1b[0m");
            }
        }

        Some(Commands::Cluster) => {
            modules::cluster_ops::ClusterOps::print_cluster_nodes(&primary_hub, admin_pin.as_deref()).await;
        }

        Some(Commands::Services) => {
            modules::cluster_ops::ClusterOps::print_services(&primary_hub, admin_pin.as_deref()).await;
        }

        Some(Commands::Restart { service }) => {
            handle_restart_command(&primary_hub, admin_pin.as_deref(), service).await?;
        }

        Some(Commands::Start { service }) => {
            handle_start_command(&primary_hub, admin_pin.as_deref(), service).await?;
        }

        Some(Commands::Stop { service }) => {
            handle_stop_command(&primary_hub, admin_pin.as_deref(), service).await;
        }

        Some(Commands::Purge { force }) => {
            handle_purge_command(force).await?;
        }

        Some(Commands::Health) => {
            modules::cluster_ops::ClusterOps::print_health_report(&primary_hub, admin_pin.as_deref()).await;
        }

        Some(Commands::Auth { action }) => {
            handle_auth_command(&mut config, action).await?;
        }

        Some(Commands::Survivor { action }) => {
            match action {
                SurvivorCommands::OptIn { hot_standby, token } => {
                    let mut cfg = modules::survivor::SurvivorSupervisor::load_config();
                    cfg.opt_in = true;
                    cfg.hot_standby = hot_standby;
                    if let Some(tok) = token {
                        cfg.cloudflared_token = Some(tok);
                    }
                    modules::survivor::SurvivorSupervisor::save_config(&cfg).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
                    println!("\x1b[1;32m✓ This workstation is now OPTED IN as an Edge Survivor node.\x1b[0m");
                    if hot_standby {
                        println!("  Mode: Hot-Standby (Spinning up warm local Docker containers...)");
                        let _ = modules::survivor::SurvivorSupervisor::start_local_survivor_stack();
                    } else {
                        println!("  Mode: On-Demand (Containers will spin up in < 5s if all cloud VMs fail).");
                    }
                }
                SurvivorCommands::OptOut => {
                    let mut cfg = modules::survivor::SurvivorSupervisor::load_config();
                    cfg.opt_in = false;
                    cfg.hot_standby = false;
                    modules::survivor::SurvivorSupervisor::save_config(&cfg).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
                    let _ = modules::survivor::SurvivorSupervisor::stop_local_survivor_stack();
                    println!("\x1b[1;33m✓ This workstation has OPTED OUT of the Edge Survivor role.\x1b[0m");
                }
                SurvivorCommands::Status => {
                    let st = modules::survivor::SurvivorSupervisor::get_status();
                    println!("\x1b[1;36m============================================================\x1b[0m");
                    println!("\x1b[1;37m   NEXUS EDGE SURVIVOR NODE TELEMETRY\x1b[0m");
                    println!("\x1b[1;36m============================================================\x1b[0m");
                    let role_badge = if st.opt_in {
                        if st.hot_standby { "\x1b[1;32m[OPTED-IN : HOT STANDBY]\x1b[0m" } else { "\x1b[1;32m[OPTED-IN : ON DEMAND]\x1b[0m" }
                    } else {
                        "\x1b[1;30m[OPTED-OUT]\x1b[0m"
                    };
                    println!("   Survivor Role:        {}", role_badge);
                    println!("   Docker Engine Ready:  {}", if st.docker_ready { "\x1b[1;32m[YES]\x1b[0m" } else { "\x1b[1;31m[NO (Docker not running)]\x1b[0m" });
                    println!("   MacOS.db Mirrored:    {:.2} MB", st.macos_db_size_bytes as f64 / 1_048_576.0);
                    println!("   messages.db Mirrored: {:.2} KB", st.messages_db_size_bytes as f64 / 1_024.0);
                    println!("   Stalwart Mail Config: {}", if st.stalwart_config_ready { "\x1b[1;32m[READY]\x1b[0m" } else { "\x1b[1;33m[PENDING SYNC]\x1b[0m" });
                    if let Some(secs) = st.last_synced_secs_ago {
                        println!("   Last Hub Sync:        {}s ago", secs);
                    } else {
                        println!("   Last Hub Sync:        Never (run 'nexus survivor sync')");
                    }
                    println!("\x1b[1;36m============================================================\x1b[0m");
                }
                SurvivorCommands::Sync => {
                    let hub_url = config.hubs.first().cloned().unwrap_or_else(|| "wss://faizal.uk/api/mesh/ws".into());
                    let pin = admin_pin.clone().or_else(|| config.token.clone()).unwrap_or_default();
                    println!("Initiating live snapshot synchronization from hub: {}...", hub_url);
                    match modules::survivor::SurvivorSupervisor::sync_from_hub(&hub_url, &pin).await {
                        Ok(msg) => println!("\x1b[1;32m✓ {}\x1b[0m", msg),
                        Err(e) => eprintln!("\x1b[1;31m✗ Sync failed: {}\x1b[0m", e),
                    }
                }
                SurvivorCommands::Test => {
                    println!("\x1b[1;36mRunning dry-run survivor drill...\x1b[0m");
                    match modules::survivor::SurvivorSupervisor::start_local_survivor_stack() {
                        Ok(_) => println!("\x1b[1;32m✓ Local Docker survivor stack spin-up test PASSED.\x1b[0m"),
                        Err(e) => eprintln!("\x1b[1;31m✗ Local Docker test failed: {}\x1b[0m", e),
                    }
                }
            }
        }

        Some(Commands::Discover { timeout, json }) => {
            let ts_res = modules::tailscale::query_tailscale_status().await;
            match ts_res {
                Ok(ts) if ts.is_running() => {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&ts).unwrap_or_default());
                    } else {
                        println!("\x1b[1;36m============================================================\x1b[0m");
                        println!("\x1b[1;37m   TAILSCALE MESH PEERS ({}) — MagicDNS: {}\x1b[0m", ts.peers.len(), ts.magic_dns_suffix);
                        println!("\x1b[1;36m============================================================\x1b[0m");
                        for p in ts.peers {
                            let status_badge = if p.online { "\x1b[1;32monline\x1b[0m" } else { "\x1b[1;31moffline\x1b[0m" };
                            println!("   • Host:     \x1b[1;32m{}\x1b[0m ({})", p.hostname, status_badge);
                            println!("     MagicDNS: {}", p.dns_name);
                            println!("     IPs:      {}", p.tailscale_ips.join(", "));
                            println!("     OS:       {}", p.os);
                            println!();
                        }
                    }
                }
                _ => {
                    println!("🛰️ Tailscale unavailable — falling back to offline mDNS LAN scan (timeout: {}s)...", timeout);
                    let peers = modules::mdns_discovery::MdnsDiscoveryManager::scan_local_lan(timeout).await;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&peers).unwrap_or_default());
                    } else if peers.is_empty() {
                        println!("No other Nexus peer nodes discovered on this local subnet.");
                        println!("Hint: Join Tailscale (`tailscale up`) or ensure other workstations have 'nexus' running on the same Wi-Fi / LAN.");
                    } else {
                        println!("\x1b[1;36m============================================================\x1b[0m");
                        println!("\x1b[1;37m   DISCOVERED LOCAL NEXUS PEERS ({})\x1b[0m", peers.len());
                        println!("\x1b[1;36m============================================================\x1b[0m");
                        for p in peers {
                            println!("   • Node:     \x1b[1;32m{}\x1b[0m", p.node_id);
                            println!("     Host:     {}", p.hostname);
                            println!("     IPs:      {}", p.ip_addresses.join(", "));
                            println!("     Port:     {}", p.port);
                            println!("     Role:     {}", p.role);
                            println!("     Version:  {}", p.version);
                            println!();
                        }
                    }
                }
            }
        }

        Some(Commands::Store { action }) => {
            handle_store_command(&primary_hub, admin_pin.as_deref(), action).await?;
        }

        Some(Commands::Quorum { action }) => {
            handle_quorum_command(&primary_hub, admin_pin.as_deref(), action).await?;
        }

        Some(Commands::Watchdog { action }) => {
            let cfg = modules::watchdog::WatchdogConfig::load();
            match action {
                WatchdogCommands::Run => {
                    let engine = modules::watchdog::UnifiedWatchdog::new(cfg);
                    engine.run().await;
                }
                WatchdogCommands::Status { json } => {
                    let engine = modules::watchdog::UnifiedWatchdog::new(cfg);
                    let snaps = engine.snapshot().await;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&snaps).unwrap_or_default());
                    } else if snaps.is_empty() {
                        println!("No watchdog targets configured in {:?}. Run `nexus watchdog init` to create a template.", modules::watchdog::WatchdogConfig::config_path());
                    } else {
                        for s in snaps {
                            println!(
                                "• {} | active={} (:{} {}) | standby={} (:{} {}) | fails={} | breaker={}",
                                s.name,
                                s.active_slot,
                                s.active_port,
                                if s.active_healthy { "OK" } else { "DOWN" },
                                s.standby_slot,
                                s.standby_port,
                                if s.standby_healthy { "OK" } else { "DOWN" },
                                s.consecutive_failures,
                                s.circuit_breaker_active
                            );
                        }
                    }
                }
                WatchdogCommands::Switch { target, slot } => {
                    let engine = modules::watchdog::UnifiedWatchdog::new(cfg);
                    match engine.manual_switch(&target, slot.as_deref()).await {
                        Ok(msg) => println!("✓ {}", msg),
                        Err(e) => eprintln!("✗ {}", e),
                    }
                }
                WatchdogCommands::Init => {
                    let path = modules::watchdog::WatchdogConfig::config_path();
                    if path.exists() {
                        println!("Watchdog config already exists at {:?}", path);
                    } else {
                        let saved = modules::watchdog::WatchdogConfig::default()
                            .save()
                            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
                        println!("✓ Created starter watchdog config at {:?}", saved);
                    }
                }
            }
        }

        Some(Commands::Provision { target, port, identity_file, password, cf_token, no_core }) => {
            handle_provision_command(
                &primary_hub,
                admin_pin.as_deref(),
                target,
                port,
                identity_file,
                password,
                cf_token,
                !no_core,
            )
            .await?;
        }

        Some(Commands::Doctor { fix, json }) => {
            if fix {
                println!("Installing/starting missing Docker prerequisites...");
                match modules::store_runner::install_docker_prerequisites() {
                    Ok(msg) => println!("OK: {}", msg),
                    Err(e) => eprintln!("Error: {}", e),
                }
            }
            let st = modules::store_runner::check_docker_prerequisites();
            let ts = modules::tailscale::query_tailscale_status().await.ok();
            let wd_cfg = modules::watchdog::WatchdogConfig::load();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "docker_bin": modules::store_runner::resolve_docker_bin(),
                        "prerequisites": st,
                        "tailscale_running": ts.as_ref().map(|s| s.is_running()).unwrap_or(false),
                        "tailscale_peers": ts.as_ref().map(|s| s.peers.len()).unwrap_or(0),
                        "watchdog_targets": wd_cfg.targets.len(),
                    }))
                    .unwrap_or_default()
                );
            } else {
                println!("Nexus Prerequisite Check:");
                println!("  Docker binary    : {}", modules::store_runner::resolve_docker_bin());
                println!("  Docker installed : {}", st.docker_installed);
                println!("  Docker Compose v2: {}", st.compose_installed);
                println!("  Docker daemon up : {}", st.daemon_running);
                println!("  Git installed    : {}", st.git_installed);
                println!("  SSH installed    : {}", st.ssh_installed);
                println!("  Summary          : {}", st.summary);
                println!(
                    "  Tailscale Mesh   : {}",
                    match ts {
                        Some(ref s) if s.is_running() => format!("running ({} peers)", s.peers.len()),
                        Some(ref s) => s.backend_state.clone(),
                        None => "unavailable".to_string(),
                    }
                );
                println!(
                    "  Watchdog Config  : {} ({} targets)",
                    modules::watchdog::WatchdogConfig::config_path().display(),
                    wd_cfg.targets.len()
                );
            }
        }

        Some(Commands::Service { action }) => match action {
            ServiceCommands::Install { user } => {
                info!("Installing Nexus Agent as an automatic background service...");
                ServiceManager::install(user)?;
            }
            ServiceCommands::Uninstall { user } => {
                info!("Uninstalling Nexus Agent background service...");
                ServiceManager::uninstall(user)?;
            }
            ServiceCommands::Start { user } => {
                ServiceManager::start(user)?;
            }
            ServiceCommands::Stop { user } => {
                ServiceManager::stop(user)?;
            }
            ServiceCommands::Restart { user } => {
                ServiceManager::restart(user)?;
            }
            ServiceCommands::Status { user } => {
                ServiceManager::status(user)?;
            }
        },

        Some(Commands::Status) => {
            modules::banner::print_banner();

            let mut sys = sysinfo::System::new_all();
            sys.refresh_all();
            let total_ram_gb = sys.total_memory() as f64 / 1_073_741_824.0;
            let used_ram_gb = sys.used_memory() as f64 / 1_073_741_824.0;
            let ram_pct = if total_ram_gb > 0.0 { (used_ram_gb / total_ram_gb) * 100.0 } else { 0.0 };
            let cpu_model = sys.cpus().first().map(|c| c.brand().trim()).unwrap_or("Unknown CPU");
            let cpu_cores = sys.cpus().len();
            let cpu_usage = sys.global_cpu_usage();

            let gpus = modules::gpu::GpuCollector::collect();
            let ai_bridge = modules::ai_bridge::AiBridge::new(&config.ai_endpoint);
            let ai_info = ai_bridge.check_models().await;
            let ai_online = ai_info.status.contains("ready");
            let daemon_live = is_daemon_running();

            let (hub_online, hub_sub_status) = probe_hub_node_status(&config).await;
            let hub_host = config.primary_hub_host();

            modules::banner::print_status_box(
                &config.node_id,
                &config.hostname,
                &hub_host,
                hub_online,
                &config.ai_endpoint,
                ai_online,
            );

            println!("\x1b[1;36m╭─ FLEET TELEMETRY & DAEMON STATUS ───────────────────────────────────────────╮\x1b[0m");
            let daemon_state = modules::daemon_lock::read_daemon_state();
            let daemon_tag = if daemon_live {
                if let Some(ds) = daemon_state {
                    format!("\x1b[1;32m● RUNNING\x1b[0m \x1b[90m(PID: {}, v{})\x1b[0m", ds.pid, ds.agent_version)
                } else {
                    "\x1b[1;32m● RUNNING\x1b[0m \x1b[90m(Active)\x1b[0m".to_string()
                }
            } else {
                "\x1b[1;31m○ NOT RUNNING\x1b[0m \x1b[90m(Run '\x1b[1;32mnexus run\x1b[0m\x1b[90m' to start)\x1b[0m".to_string()
            };

            let hub_tag = if hub_online {
                format!("\x1b[1;32m● CONNECTED\x1b[0m \x1b[90m({} - {})\x1b[0m", hub_host, hub_sub_status)
            } else {
                format!("\x1b[1;31m○ DISCONNECTED\x1b[0m \x1b[90m({} - {})\x1b[0m", hub_host, hub_sub_status)
            };

            let uptime_secs = sysinfo::System::uptime();
            let up_days = uptime_secs / 86400;
            let up_hours = (uptime_secs % 86400) / 3600;
            let up_mins = (uptime_secs % 3600) / 60;
            let uptime_formatted = if up_days > 0 {
                format!("{}d {}h {}m", up_days, up_hours, up_mins)
            } else {
                format!("{}h {}m", up_hours, up_mins)
            };

            let components = sysinfo::Components::new_with_refreshed_list();
            let mut cpu_temp_c: Option<f32> = None;
            let thermal_keywords = [
                "cpu", "core", "package", "tctl", "tdie", "k10temp", "temp", "acpitz",
                "composite", "zenpower", "soc", "die", "peci"
            ];
            for comp in &components {
                let label = comp.label().to_lowercase();
                if thermal_keywords.iter().any(|&k| label.contains(k)) {
                    if let Some(t) = comp.temperature() {
                        if t > 15.0 && t < 125.0 {
                            cpu_temp_c = Some(t);
                            break;
                        }
                    }
                }
            }
            if cpu_temp_c.is_none() {
                for comp in &components {
                    if let Some(t) = comp.temperature() {
                        if t > 18.0 && t < 115.0 {
                            cpu_temp_c = Some(t);
                            break;
                        }
                    }
                }
            }

            println!("│  \x1b[1mDaemon State:\x1b[0m {}", daemon_tag);
            println!("│  \x1b[1mHub Mesh:\x1b[0m     {}", hub_tag);

            // Calculate dynamic symbiote fitness score
            let is_cloud = modules::fitness::FitnessScore::detect_is_cloud();
            let total_ram_mb = (total_ram_gb * 1024.0) as u64;
            let used_ram_mb = (used_ram_gb * 1024.0) as u64;
            let fitness = modules::fitness::FitnessScore::calculate(
                total_ram_mb,
                used_ram_mb,
                cpu_usage,
                is_cloud,
                !hub_online,
                true,
            );
            let filled = ((fitness.fitness_pct / 100.0) * 12.0).round() as usize;
            let empty = 12usize.saturating_sub(filled);
            let bar = format!("[{}{}]", "█".repeat(filled), "░".repeat(empty));
            let color = if fitness.fitness_pct >= 80.0 { "\x1b[1;32m" } else if fitness.fitness_pct >= 50.0 { "\x1b[1;33m" } else { "\x1b[1;31m" };
            println!("│  \x1b[1mFleet Fitness:\x1b[0m{}{} {:.1}%\x1b[0m \x1b[90m(Tier: {}, {})\x1b[0m", color, bar, fitness.fitness_pct, fitness.tier.to_uppercase(), fitness.role_label);
            println!("│  \x1b[1mSystem Uptime:\x1b[0m{}", uptime_formatted);
            println!("│  \x1b[1mCPU:\x1b[0m          {} ({} cores)", cpu_model, cpu_cores);
            if let Some(temp) = cpu_temp_c {
                println!("│  \x1b[1mThermals:\x1b[0m     {:.1}°C (CPU Package)", temp);
            } else {
                println!("│  \x1b[1mThermals:\x1b[0m     N/A");
            }
            println!("│  \x1b[1mRAM:\x1b[0m          {:.2} GB / {:.2} GB ({:.1}%)", used_ram_gb, total_ram_gb, ram_pct);
            if let Some(g) = gpus {
                println!("│  \x1b[1mGPU:\x1b[0m          {} ({})", g.name, g.vendor);
                if g.vram_total_mb > 0 {
                    let temp_str = g.temperature_c.map(|t| format!(" | Temp: {:.0}°C", t)).unwrap_or_default();
                    println!("│  \x1b[1mVRAM:\x1b[0m         {:.1} GB / {:.1} GB ({:.0}%){}", 
                        g.vram_used_mb as f64 / 1024.0, 
                        g.vram_total_mb as f64 / 1024.0,
                        g.utilization_pct,
                        temp_str);
                } else {
                    println!("│  \x1b[1mVRAM:\x1b[0m         Unified System VRAM");
                }
            } else {
                println!("│  \x1b[1mGPU:\x1b[0m          Integrated / CPU Offload (No discrete GPU)");
            }
            println!("\x1b[1;36m╰─────────────────────────────────────────────────────────────────────────────╯\x1b[0m");
            println!();

            println!("\x1b[1;35m╭─ LOCAL AI ENGINE (OLLAMA) ──────────────────────────────────────────────────╮\x1b[0m");
            println!("│  \x1b[1mEndpoint:\x1b[0m     {} [{}]", config.ai_endpoint, if ai_online { "\x1b[32mONLINE\x1b[0m" } else { "\x1b[31mOFFLINE\x1b[0m" });
            if ai_info.models.is_empty() {
                println!("│  \x1b[1mModels:\x1b[0m       \x1b[90m(No models loaded. Run 'ollama pull llama3.2:3b')\x1b[0m");
            } else {
                println!("│  \x1b[1mModels:\x1b[0m       \x1b[32m{}\x1b[0m", ai_info.models.join(", "));
            }
            let loaded = ai_bridge.poll_loaded_models().await;
            if !loaded.is_empty() {
                for p in loaded {
                    let vram_mb = p.size_vram.unwrap_or(0) as f64 / 1_048_576.0;
                    println!("│  \x1b[1mActive in VRAM:\x1b[0m \x1b[1;33m{}\x1b[0m ({:.1} MB)", p.name, vram_mb);
                }
            }
            println!("\x1b[1;35m╰─────────────────────────────────────────────────────────────────────────────╯\x1b[0m");
            println!();

            println!("\x1b[1;32m╭─ TOP OPERATOR COMMANDS ─────────────────────────────────────────────────────╮\x1b[0m");
            println!("│  \x1b[1;32mnexus gui\x1b[0m                   Launch native SpaceX/xAI monochrome Flight Deck HUD");
            println!("│  \x1b[1;32mnexus run\x1b[0m                   Start background telemetry daemon & tray icon");
            println!("│  \x1b[1;32mnexus stop [service]\x1b[0m        Stop local background daemon or cluster service");
            println!("│  \x1b[1;32mnexus restart [service]\x1b[0m     Restart local background daemon or cluster service");
            println!("│  \x1b[1;32mnexus hub\x1b[0m                   Run full Axum backend server directly on this node");
            println!("│  \x1b[1;32mnexus cluster\x1b[0m               Inspect dynamically discovered cluster nodes");
            println!("│  \x1b[1;32mnexus services\x1b[0m              Inspect running containers, web engines & games");
            println!("│  \x1b[1;32mnexus purge\x1b[0m                 Clean-slate uninstaller, stops & removes agent");
            println!("│  \x1b[1;32mnexus chat\x1b[0m                  Start interactive AI session with slash console");
            println!("│  \x1b[1;32mnexus manual\x1b[0m                Display comprehensive operator reference manual");
            println!("\x1b[1;32m╰─────────────────────────────────────────────────────────────────────────────╯\x1b[0m");
        }

        Some(Commands::Chat { mode, node, model, local, resume }) => {
            let effective_pin = admin_pin.or_else(|| config.token.clone());

            let mut console = modules::operator_console::OperatorConsole::new(
                &primary_hub,
                effective_pin.as_deref(),
                &config.ai_endpoint,
                &config.node_id,
                &config.hostname,
            );
            console.run(mode, node, model, local, resume).await?;
        }

        Some(Commands::Ps) => {
            let ai_bridge = modules::ai_bridge::AiBridge::new(&config.ai_endpoint);
            let procs = ai_bridge.poll_loaded_models().await;
            println!("\x1b[1;36m=== Models Currently Loaded in VRAM / RAM ===\x1b[0m");
            if procs.is_empty() {
                println!("  \x1b[90m(No models actively loaded in VRAM. Cold start required)\x1b[0m");
            } else {
                for p in procs {
                    let total_mb = p.size.unwrap_or(0) as f64 / 1_048_576.0;
                    let vram_mb = p.size_vram.unwrap_or(0) as f64 / 1_048_576.0;
                    let exp = p.expires_at.as_deref().unwrap_or("never");
                    println!("  • \x1b[1;32m{}\x1b[0m: VRAM: \x1b[33m{:.1} MB\x1b[0m / Total: {:.1} MB | Expires: {}", p.name, vram_mb, total_mb, exp);
                }
            }
        }

        Some(Commands::Load { model, time }) => {
            let ai_bridge = modules::ai_bridge::AiBridge::new(&config.ai_endpoint);
            print!("Pre-loading '{}' into VRAM (keep_alive: {})... ", model, time);
            match ai_bridge.load_model(&model, Some(&time)).await {
                Ok(_) => println!("\x1b[32mSuccess! Model is warm in VRAM.\x1b[0m"),
                Err(e) => println!("\x1b[31mFailed: {}\x1b[0m", e),
            }
        }

        Some(Commands::Unload { model }) => {
            let ai_bridge = modules::ai_bridge::AiBridge::new(&config.ai_endpoint);
            print!("Unloading '{}' from VRAM... ", model);
            match ai_bridge.unload_model(&model).await {
                Ok(_) => println!("\x1b[32mSuccess! Model evicted and memory released.\x1b[0m"),
                Err(e) => println!("\x1b[31mFailed: {}\x1b[0m", e),
            }
        }

        Some(Commands::Ai { prompt, model }) => {
            let ai_bridge = modules::ai_bridge::AiBridge::new(&config.ai_endpoint);
            let models_info = ai_bridge.check_models().await;
            let selected_model = model
                .or_else(|| models_info.models.first().cloned())
                .unwrap_or_else(|| "llama3.2:3b".to_string());
            let prompt_text = prompt.join(" ");
            println!("\x1b[90m[Model: {}]\x1b[0m", selected_model);
            ai_bridge.stream_to_stdout(&selected_model, &prompt_text, None, None).await?;
        }

        Some(Commands::Models) => {
            let ai_bridge = modules::ai_bridge::AiBridge::new(&config.ai_endpoint);
            let info = ai_bridge.check_models().await;
            println!("=== Local AI Models (Ollama at {}) ===", config.ai_endpoint);
            if info.models.is_empty() {
                println!("No models found. Try running: ollama pull llama3.2:3b");
            } else {
                for m in info.models {
                    println!("  - {}", m);
                }
            }
        }

        Some(Commands::Manual) => {
            modules::helpbook::print_manual();
        }

        Some(Commands::Update { check, force, manifest_url }) => {
            updater::AgentUpdater::run_update(&manifest_url, check, force).await?;
        }

        Some(Commands::Tunnel { action }) => match action {
            TunnelCommands::Listen { bind, control, token } => {
                modules::tunnel::TunnelServer::run(&bind, &control, token).await.map_err(|e| e.to_string())?;
            }
            TunnelCommands::Connect { edge, target, token } => {
                modules::tunnel::TunnelClient::run(&edge, &target, token).await.map_err(|e| e.to_string())?;
            }
        },

        Some(Commands::Mc { action }) => match action {
            McCommands::Setup { dir, heap, exec, headless, sysctl } => {
                modules::minecraft::MinecraftManager::setup(
                    &dir, heap, exec.as_deref(), headless, sysctl,
                ).map_err(|e| e.to_string())?;
            }
            McCommands::Status { dir } => {
                modules::minecraft::MinecraftManager::status(dir.as_deref());
            }
            McCommands::TuneSysctl => {
                modules::minecraft::MinecraftManager::apply_network_sysctl().map_err(|e| e.to_string())?;
            }
            McCommands::Remote { action, host, user } => {
                modules::minecraft::MinecraftManager::handle_remote_command(
                    action, host.as_deref(), user.as_deref(),
                ).await.map_err(|e| e.to_string())?;
            }
            McCommands::Mods { action, dir } => {
                let p = dir.as_deref().map(std::path::Path::new);
                match action {
                    McModCommands::List => {
                        let mods = modules::minecraft::MinecraftManager::list_mods(p);
                        println!("\x1b[1;36m============================================================\x1b[0m");
                        println!("\x1b[1;37m   NEXUS MINECRAFT SERVER - INSTALLED MODS ({})\x1b[0m", mods.len());
                        println!("\x1b[1;36m============================================================\x1b[0m");
                        if mods.is_empty() {
                            println!("   No mods found in mods/ directory.");
                        } else {
                            for m in mods {
                                let enabled = m["enabled"].as_bool().unwrap_or(true);
                                let state_badge = if enabled { "\x1b[1;32m[ENABLED]\x1b[0m" } else { "\x1b[1;31m[DISABLED]\x1b[0m" };
                                println!("• {} {} ({})", state_badge, m["filename"].as_str().unwrap_or(""), m["size_formatted"].as_str().unwrap_or(""));
                            }
                        }
                        println!("\x1b[1;36m============================================================\x1b[0m");
                    }
                    McModCommands::Toggle { name } => {
                        match modules::minecraft::MinecraftManager::toggle_mod(p, &name) {
                            Ok(msg) => println!("\x1b[1;32m✓ {msg}\x1b[0m"),
                            Err(err) => eprintln!("\x1b[1;31m✗ {err}\x1b[0m"),
                        }
                    }
                    McModCommands::Remove { name } => {
                        match modules::minecraft::MinecraftManager::delete_mod(p, &name) {
                            Ok(msg) => println!("\x1b[1;32m✓ {msg}\x1b[0m"),
                            Err(err) => eprintln!("\x1b[1;31m✗ {err}\x1b[0m"),
                        }
                    }
                    McModCommands::Add { url, filename } => {
                        match modules::minecraft::MinecraftManager::install_mod_url(p, &url, filename.as_deref()).await {
                            Ok(msg) => println!("\x1b[1;32m✓ {msg}\x1b[0m"),
                            Err(err) => eprintln!("\x1b[1;31m✗ {err}\x1b[0m"),
                        }
                    }
                }
            }
        },

        None => {
            if cli.run {
                handle_run_command(config, false, false, false).await?;
            } else {
                modules::banner::print_banner();

                let mut sys = sysinfo::System::new_all();
                sys.refresh_all();
                let total_ram_gb = sys.total_memory() as f64 / 1_073_741_824.0;
                let used_ram_gb = sys.used_memory() as f64 / 1_073_741_824.0;
                let ram_pct = if total_ram_gb > 0.0 { (used_ram_gb / total_ram_gb) * 100.0 } else { 0.0 };
                let cpu_model = sys.cpus().first().map(|c| c.brand().trim()).unwrap_or("Unknown CPU");
                let cpu_cores = sys.cpus().len();

                let ai_bridge = modules::ai_bridge::AiBridge::new(&config.ai_endpoint);
                let ai_info = ai_bridge.check_models().await;
                let ai_online = ai_info.status.contains("ready");
                let daemon_live = is_daemon_running();

                let (hub_online, hub_sub_status) = probe_hub_node_status(&config).await;
                let hub_host = config.primary_hub_host();

                modules::banner::print_status_box(
                    &config.node_id,
                    &config.hostname,
                    &hub_host,
                    hub_online,
                    &config.ai_endpoint,
                    ai_online,
                );

                let daemon_state = modules::daemon_lock::read_daemon_state();
                let daemon_tag = if daemon_live {
                    if let Some(ds) = daemon_state {
                        format!("\x1b[1;32m● RUNNING\x1b[0m \x1b[90m(PID: {}, v{})\x1b[0m", ds.pid, ds.agent_version)
                    } else {
                        "\x1b[1;32m● RUNNING\x1b[0m \x1b[90m(Active)\x1b[0m".to_string()
                    }
                } else {
                    "\x1b[1;31m○ NOT RUNNING\x1b[0m \x1b[90m(Run '\x1b[1;32mnexus run\x1b[0m\x1b[90m' to start)\x1b[0m".to_string()
                };

                let hub_tag = if hub_online {
                    format!("\x1b[1;32m● CONNECTED\x1b[0m \x1b[90m({} - {})\x1b[0m", hub_host, hub_sub_status)
                } else {
                    format!("\x1b[1;31m○ DISCONNECTED\x1b[0m \x1b[90m({} - {})\x1b[0m", hub_host, hub_sub_status)
                };

                println!("\x1b[1;37mDaemon State:\x1b[0m   {}", daemon_tag);
                println!("\x1b[1;37mHub Mesh:\x1b[0m       {}", hub_tag);
                println!("\x1b[1;37mSystem:\x1b[0m         {} ({}) | RAM: {:.1}/{:.1} GB ({:.0}%)", cpu_model, cpu_cores, used_ram_gb, total_ram_gb, ram_pct);
                if !ai_info.models.is_empty() {
                    println!("\x1b[1;37mAI Models:\x1b[0m      \x1b[32m{}\x1b[0m", ai_info.models.join(", "));
                }
                println!();

                println!("\x1b[1;32mEssential Fleet Commands:\x1b[0m");
                println!("  \x1b[1;36mnexus run\x1b[0m                      \x1b[1m[CRITICAL]\x1b[0m Start background telemetry daemon & tray");
                println!("  \x1b[1;36mnexus status\x1b[0m                   Display live telemetry dashboard & metrics");
                println!("  \x1b[1;36mnexus elevate\x1b[0m                  Upgrade to Administrator / Root background service");
                println!("  \x1b[1;36mnexus cluster\x1b[0m                  Inspect dynamically discovered cluster nodes");
                println!("  \x1b[1;36mnexus services\x1b[0m                 View active containers, web engines & games");
                println!("  \x1b[1;36mnexus restart <service>\x1b[0m        Trigger 1-click remote restart across cluster");
                println!("  \x1b[1;36mnexus mc setup\x1b[0m                 Auto-provision Minecraft server (Forge, Fabric, Paper, Vanilla)");
                println!("  \x1b[1;36mnexus mc status\x1b[0m                Check Minecraft server process & memory usage");
                println!("  \x1b[1;36mnexus tunnel connect\x1b[0m           Reverse TCP tunnel to Cloud Edge (e.g. --edge pro:25560)");
                println!("  \x1b[1;36mnexus chat\x1b[0m                     Start interactive AI chat & slash console");
                println!("  \x1b[1;36mnexus manual\x1b[0m                   Display full operator reference manual");
                println!();
            }
        }
    }

    Ok(())
}

async fn probe_hub_node_status(config: &AgentConfig) -> (bool, String) {
    let hub_host = config.primary_hub_host();
    let probe_url = format!("https://{}/api/fleet/nodes", hub_host);
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(2500))
        .build()
    {
        Ok(c) => c,
        Err(_) => return (false, "UNREACHABLE".to_string()),
    };

    let mut req = client.get(&probe_url);
    if let Some(token) = &config.token {
        req = req.header("X-Admin-Pin", token).header("Authorization", token);
    }

    match req.send().await {
        Ok(res) if res.status().is_success() => {
            if let Ok(nodes) = res.json::<Vec<serde_json::Value>>().await {
                for node in nodes {
                    if let Some(id) = node.get("node_id").and_then(|v| v.as_str()) {
                        if id == config.node_id {
                            let status = node.get("status").and_then(|v| v.as_str()).unwrap_or("offline");
                            if status == "online" {
                                return (true, "SESSION ACTIVE".to_string());
                            } else {
                                return (false, "REGISTERED (OFFLINE)".to_string());
                            }
                        }
                    }
                }
                (false, "NOT REGISTERED".to_string())
            } else {
                (false, "INVALID RESPONSE".to_string())
            }
        }
        Ok(res) => (false, format!("HTTP {}", res.status())),
        Err(_) => (false, "UNREACHABLE".to_string()),
    }
}

async fn handle_run_command(config: config::AgentConfig, foreground: bool, silent: bool, wait_lock: bool) -> Result<(), Box<dyn std::error::Error>> {
    if !foreground || silent {
        // 1. Check if daemon is already active
        if modules::daemon_lock::is_daemon_running() {
            if !silent {
                println!("\x1b[1;33m[!] Nexus Fleet Daemon is already active in the background.\x1b[0m");
                println!("\x1b[90mTelemetry streaming, WebSocket mesh, and taskbar tray icon are running.\x1b[0m");
                println!("\x1b[90mUse '\x1b[1;32mnexus status\x1b[0m\x1b[90m' to inspect live metrics or '\x1b[1;32mnexus chat\x1b[0m\x1b[90m' to interact with AI.\x1b[0m");
            }
            return Ok(());
        }

        // 2. Windows: spawn 100% detached process with CREATE_NO_WINDOW and CREATE_BREAKAWAY_FROM_JOB
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x01000000;

            let current_exe = std::env::current_exe()?;
            let child = std::process::Command::new(&current_exe)
                .args(["run", "--foreground"])
                .creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .or_else(|_| {
                    std::process::Command::new(&current_exe)
                        .args(["run", "--foreground"])
                        .creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                });

            match child {
                Ok(p) => {
                    if !silent {
                        println!("\x1b[1;32m✓ Nexus Fleet background daemon started successfully (PID: {}).\x1b[0m", p.id());
                        println!("\x1b[90mTelemetry is streaming. Windows Taskbar Tray icon is active.\x1b[0m");
                        println!("\x1b[90mYou can safely close this terminal.\x1b[0m");
                    }
                    return Ok(());
                }
                Err(e) => {
                    if !silent {
                        eprintln!("\x1b[31mFailed to spawn detached daemon: {}. Falling back to foreground.\x1b[0m", e);
                    }
                }
            }
        }

        // 3. Linux: check systemd (verifying is-active) or detach with setsid
        #[cfg(target_os = "linux")]
        {
            let uid = unsafe { libc::geteuid() };
            let user_run_dir = format!("/run/user/{}", uid);

            // Attempt systemd --user start if enabled
            let mut check_user = std::process::Command::new("systemctl");
            check_user.args(["--user", "is-enabled", "--quiet", "nexus-agent"]);
            if std::env::var("XDG_RUNTIME_DIR").is_err() && std::path::Path::new(&user_run_dir).exists() {
                check_user.env("XDG_RUNTIME_DIR", &user_run_dir);
            }
            if check_user.status().map(|s| s.success()).unwrap_or(false) {
                let mut start_user = std::process::Command::new("systemctl");
                start_user.args(["--user", "start", "nexus-agent"]);
                if std::env::var("XDG_RUNTIME_DIR").is_err() && std::path::Path::new(&user_run_dir).exists() {
                    start_user.env("XDG_RUNTIME_DIR", &user_run_dir);
                }
                let _ = start_user.status();

                let mut active_user = std::process::Command::new("systemctl");
                active_user.args(["--user", "is-active", "--quiet", "nexus-agent"]);
                if std::env::var("XDG_RUNTIME_DIR").is_err() && std::path::Path::new(&user_run_dir).exists() {
                    active_user.env("XDG_RUNTIME_DIR", &user_run_dir);
                }
                if active_user.status().map(|s| s.success()).unwrap_or(false) {
                    println!("\x1b[1;32m✓ Nexus Fleet background service started via systemd (--user).\x1b[0m");
                    println!("\x1b[90mTelemetry is streaming. You can safely close this terminal.\x1b[0m");
                    return Ok(());
                }
            }

            // Attempt system-wide systemd start if root
            if uid == 0 {
                let root_s = std::process::Command::new("systemctl")
                    .args(["is-enabled", "--quiet", "nexus-agent"])
                    .status();
                if root_s.map(|s| s.success()).unwrap_or(false) {
                    let _ = std::process::Command::new("systemctl").args(["start", "nexus-agent"]).status();
                    let active_root = std::process::Command::new("systemctl")
                        .args(["is-active", "--quiet", "nexus-agent"])
                        .status();
                    if active_root.map(|s| s.success()).unwrap_or(false) {
                        println!("\x1b[1;32m✓ Nexus Fleet background service started via systemd.\x1b[0m");
                        println!("\x1b[90mTelemetry is streaming. You can safely close this terminal.\x1b[0m");
                        return Ok(());
                    }
                }
            }

            // Fallback: Daemonize cleanly with setsid
            use std::os::unix::process::CommandExt;
            let current_exe = std::env::current_exe()?;
            let mut cmd = std::process::Command::new(&current_exe);
            cmd.args(["run", "--foreground"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());

            unsafe {
                cmd.pre_exec(|| {
                    libc::setsid();
                    libc::signal(libc::SIGHUP, libc::SIG_IGN);
                    Ok(())
                });
            }

            match cmd.spawn() {
                Ok(p) => {
                    println!("\x1b[1;32m✓ Nexus Fleet background daemon detached (PID: {}).\x1b[0m", p.id());
                    println!("\x1b[90mTelemetry is streaming. You can safely close this terminal.\x1b[0m");
                    return Ok(());
                }
                Err(e) => {
                    eprintln!("\x1b[31mFailed to detach: {}. Running in foreground...\x1b[0m", e);
                }
            }
        }

        // 4. macOS: check launchd or detach with setsid
        #[cfg(target_os = "macos")]
        {
            let home_plist = std::env::var("HOME")
                .map(|h| std::path::PathBuf::from(h).join("Library/LaunchAgents/uk.faizal.nexus-agent.plist"))
                .unwrap_or_default();
            let root_plist = std::path::PathBuf::from("/Library/LaunchDaemons/uk.faizal.nexus-agent.plist");

            if home_plist.exists() || root_plist.exists() {
                let _ = std::process::Command::new("launchctl").args(["start", "uk.faizal.nexus-agent"]).status();
                let list_s = std::process::Command::new("launchctl").args(["list", "uk.faizal.nexus-agent"]).output();
                if list_s.map(|o| o.status.success()).unwrap_or(false) {
                    println!("\x1b[1;32m✓ Nexus Fleet background service started via macOS launchd.\x1b[0m");
                    println!("\x1b[90mTelemetry is streaming. You can safely close this terminal.\x1b[0m");
                    return Ok(());
                }
            }

            // Fallback: Detach with setsid
            use std::os::unix::process::CommandExt;
            let current_exe = std::env::current_exe()?;
            let mut cmd = std::process::Command::new(&current_exe);
            cmd.args(["run", "--foreground"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());

            unsafe {
                cmd.pre_exec(|| {
                    libc::setsid();
                    libc::signal(libc::SIGHUP, libc::SIG_IGN);
                    Ok(())
                });
            }

            match cmd.spawn() {
                Ok(p) => {
                    println!("\x1b[1;32m✓ Nexus Fleet background daemon detached (PID: {}).\x1b[0m", p.id());
                    println!("\x1b[90mTelemetry is streaming. You can safely close this terminal.\x1b[0m");
                    return Ok(());
                }
                Err(e) => {
                    eprintln!("\x1b[31mFailed to detach: {}. Running in foreground...\x1b[0m", e);
                }
            }
        }
    }

    // Foreground execution: acquire exclusive single-instance lock
    #[cfg(not(target_os = "windows"))]
    unsafe {
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
    }
    let _daemon_lock = {
        let mut attempts = if wait_lock { 80 } else { 1 };
        loop {
            match modules::daemon_lock::try_acquire_daemon_lock() {
                Ok(guard) => break guard,
                Err(_) if attempts > 1 => {
                    attempts -= 1;
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
                Err(_) => {
                    println!("\x1b[1;33m[!] Nexus Fleet Daemon is already active in the background.\x1b[0m");
                    println!("\x1b[90mTelemetry streaming, WebSocket mesh, and taskbar tray icon are already running.\x1b[0m");
                    println!("\x1b[90mUse '\x1b[1;32mnexus status\x1b[0m\x1b[90m' to inspect live metrics or '\x1b[1;32mnexus chat\x1b[0m\x1b[90m' to interact with AI.\x1b[0m");
                    return Ok(());
                }
            }
        }
    };

    // Record initial daemon state
    modules::daemon_lock::write_daemon_state(std::process::id());

    // Launch background auto-updater task if enabled
    if config.is_feature_enabled("auto_update") {
        tokio::spawn(async {
            // First check 30 seconds after startup
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            updater::AgentUpdater::run_auto_update_cycle().await;

            // Then check periodically every 30 minutes
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(30 * 60));
            interval.tick().await; // consume immediate first tick
            loop {
                interval.tick().await;
                updater::AgentUpdater::run_auto_update_cycle().await;
            }
        });
    }

    // Launch non-blocking Windows Taskbar Notification Area (System Tray) icon
    modules::tray::start_system_tray(config.node_id.clone());

    // Prefer Tailscale mesh discovery; activate mDNS only as an offline LAN fallback (or when NEXUS_MDNS_FALLBACK=1)
    let tailscale_active = modules::tailscale::query_tailscale_status()
        .await
        .map(|s| s.is_running())
        .unwrap_or(false);
    let force_mdns_fallback = std::env::var("NEXUS_MDNS_FALLBACK").ok().as_deref() == Some("1");

    let _mdns_guard = if !tailscale_active || force_mdns_fallback {
        match modules::mdns_discovery::MdnsDiscoveryManager::new() {
            Ok(mdns) => {
                let is_cloud = modules::fitness::FitnessScore::detect_is_cloud();
                let role = if is_cloud { "hub" } else if config.node_id.contains("mac") { "desktop" } else { "agent" };
                let installed: Vec<String> = modules::store_runner::load_registry().keys().cloned().collect();
                let ai_ready = !modules::ai_bridge::AiBridge::new(&config.ai_endpoint).check_models().await.models.is_empty();
                let _ = mdns.register_self_rich(
                    &config.node_id,
                    role,
                    modules::lan_peer::DEFAULT_LAN_PORT,
                    env!("CARGO_PKG_VERSION"),
                    85.0,
                    &installed,
                    ai_ready,
                );
                let _ = mdns.start_discovery();
                Some(mdns)
            }
            Err(e) => {
                tracing::warn!("mDNS fallback daemon unavailable: {}", e);
                None
            }
        }
    } else {
        tracing::info!("Tailscale mesh active — using MagicDNS/WireGuard; mDNS fallback standby.");
        None
    };

    // Launch embedded LAN Peer HTTP/WS server (port 7474) for Android <-> PC mDNS bridge
    let lan_cfg = config.clone();
    let lan_mdns = _mdns_guard.clone();
    tokio::spawn(async move {
        modules::lan_peer::start_lan_peer_server(
            lan_cfg,
            lan_mdns,
            modules::lan_peer::DEFAULT_LAN_PORT,
        )
        .await;
    });

    // Periodic Survivor SQLite Sync & Disk Hygiene Loop
    let sync_hub = config.hubs.first().cloned().unwrap_or_else(|| "https://faizal.uk".into());
    let sync_tok = config.token.clone().unwrap_or_default();
    tokio::spawn(async move {
        let mut tick_count: u64 = 0;
        loop {
            let cfg = modules::survivor::SurvivorSupervisor::load_config();
            let wait_secs = cfg.sync_interval_secs.max(30);
            tokio::time::sleep(std::time::Duration::from_secs(wait_secs)).await;
            if cfg.opt_in || !modules::store_runner::load_registry().is_empty() {
                let _ = modules::survivor::SurvivorSupervisor::sync_from_hub(&sync_hub, &sync_tok).await;
            }
            tick_count += 1;
            if tick_count % 15 == 0 {
                modules::store_runner::run_disk_hygiene_pass();
            }
        }
    });

    let mut client = MeshClient::new(config);
    client.run().await;

    // Clean up daemon state on shutdown
    modules::daemon_lock::remove_daemon_state();
    Ok(())
}

async fn handle_restart_command(primary_hub: &str, admin_pin: Option<&str>, service: Option<String>) -> Result<(), Box<dyn std::error::Error>> {
    match service {
        Some(ref s) if s != "agent" && s != "daemon" && s != "self" => {
            modules::cluster_ops::ClusterOps::control_service(primary_hub, admin_pin, s, "restart").await;
        }
        _ => {
            println!("\x1b[1;33mRestarting local Nexus Fleet Agent daemon...\x1b[0m");
            let _ = ServiceManager::stop(true);
            let _ = ServiceManager::stop(false);
            modules::daemon_lock::remove_daemon_state();
            std::thread::sleep(std::time::Duration::from_millis(600));
            ServiceManager::start(true).or_else(|_| ServiceManager::start(false))?;
            println!("\x1b[32m✓ Local Nexus Agent background daemon restarted.\x1b[0m");
        }
    }
    Ok(())
}

async fn handle_start_command(primary_hub: &str, admin_pin: Option<&str>, service: Option<String>) -> Result<(), Box<dyn std::error::Error>> {
    match service {
        Some(ref s) if s != "agent" && s != "daemon" && s != "self" => {
            modules::cluster_ops::ClusterOps::control_service(primary_hub, admin_pin, s, "start").await;
        }
        _ => {
            println!("\x1b[1;33mStarting local Nexus Fleet Agent daemon...\x1b[0m");
            ServiceManager::start(true).or_else(|_| ServiceManager::start(false))?;
            println!("\x1b[32m✓ Local Nexus Agent background daemon started.\x1b[0m");
        }
    }
    Ok(())
}

async fn handle_stop_command(primary_hub: &str, admin_pin: Option<&str>, service: Option<String>) {
    match service {
        Some(ref s) if s != "agent" && s != "daemon" && s != "self" => {
            modules::cluster_ops::ClusterOps::control_service(primary_hub, admin_pin, s, "stop").await;
        }
        _ => {
            println!("\x1b[1;33mStopping local Nexus Fleet Agent daemon...\x1b[0m");
            let _ = ServiceManager::stop(true);
            let _ = ServiceManager::stop(false);
            modules::daemon_lock::remove_daemon_state();
            println!("\x1b[32m✓ Local Nexus Agent background daemon stopped.\x1b[0m");
        }
    }
}

async fn handle_purge_command(force: bool) -> Result<(), Box<dyn std::error::Error>> {
    println!("\x1b[1;31m=== Nexus Fleet Agent: Purge & Full Uninstallation ===\x1b[0m");
    if !force {
        print!("Are you sure you want to completely remove Nexus Agent from this system? [y/N]: ");
        use std::io::Write;
        let _ = std::io::stdout().flush();
        let mut input = String::new();
        std::io::stdin().read_line(&mut input)?;
        if !input.trim().eq_ignore_ascii_case("y") {
            println!("Purge cancelled.");
            return Ok(());
        }
    }

    println!("\x1b[1;33mStopping all running Nexus Agent processes...\x1b[0m");
    let _ = ServiceManager::stop(true);
    let _ = ServiceManager::stop(false);
    modules::daemon_lock::remove_daemon_state();

    println!("\x1b[1;33mUnregistering background services & startup tasks...\x1b[0m");
    let _ = ServiceManager::uninstall(true);
    let _ = ServiceManager::uninstall(false);

    // Remove state and config directories
    let config_dir = dirs_next_or_home();
    if let Some(dir) = config_dir {
        let agent_dir = dir.join(".nexus-agent");
        if agent_dir.exists() {
            let _ = std::fs::remove_dir_all(&agent_dir);
            println!("\x1b[32m✓ Removed configuration directory ({})\x1b[0m", agent_dir.display());
        }
    }

    #[cfg(target_os = "windows")]
    {
        println!("\x1b[1;33mCleaning Windows environment variables...\x1b[0m");
        let script = r#"
            $dirs = @("$env:ProgramFiles\NexusAgent", "$env:ProgramFiles(x86)\NexusAgent", "$env:LOCALAPPDATA\Programs\NexusAgent")
            foreach ($scope in @("User", "Machine")) {
                try {
                    $p = [Environment]::GetEnvironmentVariable("Path", $scope)
                    if ($p) {
                        $parts = $p.Split(';') | Where-Object { $d = $_; -not ($dirs | Where-Object { $d -like "*$_*" }) }
                        [Environment]::SetEnvironmentVariable("Path", ($parts -join ';'), $scope)
                    }
                } catch {}
            }
        "#;
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .status();
    }

    println!("\x1b[1;32m✓ Nexus Fleet Agent has been completely purged and uninstalled.\x1b[0m");
    Ok(())
}

fn dirs_next_or_home() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var("USERPROFILE").ok().map(std::path::PathBuf::from)
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var("HOME").ok().map(std::path::PathBuf::from)
    }
}

async fn handle_auth_command(
    config: &mut AgentConfig,
    action: AuthCommands,
) -> Result<(), Box<dyn std::error::Error>> {
    let client = reqwest::Client::new();
    let api_base = if let Some(first_hub) = config.hubs.first() {
        if first_hub.starts_with("wss://") {
            format!("https://{}", &first_hub[6..].split('/').next().unwrap_or("faizal.uk"))
        } else if first_hub.starts_with("ws://") {
            format!("http://{}", &first_hub[5..].split('/').next().unwrap_or("localhost:3002"))
        } else {
            "https://faizal.uk".to_string()
        }
    } else {
        "https://faizal.uk".to_string()
    };

    match action {
        AuthCommands::Login { token } => {
            if let Some(tok) = token {
                config.token = Some(tok.trim().to_string());
                config.save()?;
                println!("\x1b[32m✓ Token successfully persisted in Nexus Agent configuration.\x1b[0m");
                return Ok(());
            }

            println!("\x1b[1;36m============================================================\x1b[0m");
            println!("\x1b[1;36m🌌 Nexus Identity Device Authorization (RFC 8628)\x1b[0m");
            println!("\x1b[1;36m============================================================\x1b[0m");

            let res = client
                .post(format!("{}/api/auth/device/code", api_base))
                .json(&serde_json::json!({
                    "client_id": "nexus-cli",
                    "client_name": config.hostname
                }))
                .send()
                .await?;

            if !res.status().is_success() {
                eprintln!("\x1b[31mFailed to initiate device authorization with Hub (HTTP {})\x1b[0m", res.status());
                return Ok(());
            }

            let code_data: serde_json::Value = res.json().await?;
            let device_code = code_data["device_code"].as_str().unwrap_or_default();
            let user_code = code_data["user_code"].as_str().unwrap_or_default();
            let verify_uri = code_data["verification_uri"].as_str().unwrap_or("https://faizal.uk/admin");

            println!("1. Open your browser and navigate to: \x1b[1;33m{}\x1b[0m", verify_uri);
            println!("2. Approve authorization using code:   \x1b[1;32m{}\x1b[0m", user_code);
            println!("\x1b[1;36m============================================================\x1b[0m");
            println!("Waiting for authorization confirmation (Ctrl+C to abort)...");

            loop {
                tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;

                let poll_res = client
                    .post(format!("{}/api/auth/device/token", api_base))
                    .json(&serde_json::json!({ "device_code": device_code }))
                    .send()
                    .await;

                if let Ok(resp) = poll_res {
                    if resp.status().is_success() {
                        let data: serde_json::Value = resp.json().await?;
                        if let Some(tok) = data["token"].as_str() {
                            config.token = Some(tok.to_string());
                            config.save()?;
                            let name = data["user"]["full_name"].as_str().unwrap_or("Operator");
                            let email = data["user"]["email"].as_str().unwrap_or("");
                            println!("\n\x1b[1;32m✓ Authenticated successfully as {} ({})!\x1b[0m", name, email);
                            println!("\x1b[32m✓ Session token saved to config.\x1b[0m");
                            break;
                        }
                    } else if resp.status() == reqwest::StatusCode::FORBIDDEN {
                        println!("\n\x1b[31mAuthorization was denied by user.\x1b[0m");
                        break;
                    }
                }
            }
        }
        AuthCommands::Status => {
            if let Some(tok) = &config.token {
                println!("Stored Token: {}...", &tok[..tok.len().min(16)]);
                let res = client
                    .get(format!("{}/api/auth/me", api_base))
                    .header("Authorization", format!("Bearer {}", tok))
                    .send()
                    .await;

                if let Ok(resp) = res {
                    if resp.status().is_success() {
                        let data: serde_json::Value = resp.json().await?;
                        let user = &data["user"];
                        println!("\x1b[1;32mActive User:\x1b[0m  {} ({})", user["full_name"].as_str().unwrap_or(""), user["email"].as_str().unwrap_or(""));
                        println!("\x1b[1;32mRole:\x1b[0m         {}", user["role"].as_str().unwrap_or(""));
                        println!("\x1b[1;32mStatus:\x1b[0m       {}", user["status"].as_str().unwrap_or(""));
                    } else {
                        println!("\x1b[33mSession status: Invalid or expired token (HTTP {})\x1b[0m", resp.status());
                    }
                }
            } else {
                println!("\x1b[33mNot currently authenticated.\x1b[0m");
                println!("Run '\x1b[1mnexus auth login\x1b[0m' to authenticate with Nexus Identity.");
            }
        }
        AuthCommands::Logout => {
            if let Some(tok) = &config.token {
                let _ = client
                    .post(format!("{}/api/auth/logout", api_base))
                    .header("Authorization", format!("Bearer {}", tok))
                    .send()
                    .await;
            }
            config.token = None;
            config.save()?;
            println!("\x1b[32m✓ Logged out successfully. Token cleared from local configuration.\x1b[0m");
        }
    }
    Ok(())
}

async fn handle_store_command(
    raw_hub: &str,
    token: Option<&str>,
    action: StoreCommands,
) -> Result<(), Box<dyn std::error::Error>> {
    let base = modules::store_runner::hub_http_base(raw_hub);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()?;

    let attach_auth = |req: reqwest::RequestBuilder| -> reqwest::RequestBuilder {
        if let Some(tok) = token.filter(|t| !t.trim().is_empty()) {
            req.header("Authorization", format!("Bearer {}", tok))
                .header("x-admin-pin", tok)
        } else {
            req
        }
    };

    match action {
        StoreCommands::List => {
            let res = attach_auth(client.get(format!("{}/api/store/apps", base))).send().await?;
            let val: serde_json::Value = res.json().await?;
            let apps = val["apps"].as_array().cloned().unwrap_or_default();
            println!("\x1b[1;36m=== NEXUS STORE CATALOG ({} Workloads) ===\x1b[0m", apps.len());
            for a in apps {
                let id = a["id"].as_str().unwrap_or("");
                let name = a["name"].as_str().unwrap_or(id);
                let cat = a["category"].as_str().unwrap_or("app");
                let ver = a["version"].as_str().unwrap_or("latest");
                let ep = a["latest_db_epoch"].as_u64().unwrap_or(0);
                let leader = a["active_leader_node"].as_str().unwrap_or("unassigned");
                let arches: Vec<&str> = a["supported_arches"]
                    .as_array()
                    .map(|arr| arr.iter().filter_map(|x| x.as_str()).collect())
                    .unwrap_or_else(|| vec!["x86_64"]);
                println!(
                    "  • \x1b[1;32m{:<20}\x1b[0m [{}] [{}] v{} | Leader: \x1b[36m{}\x1b[0m | DB Epoch: {}",
                    id,
                    cat.to_uppercase(),
                    arches.join(","),
                    ver,
                    leader,
                    ep
                );
                println!("    \x1b[90m{}\x1b[0m", name);
                if let Some(installs) = a["installations"].as_array() {
                    for inst in installs {
                        let nid = inst["node_id"].as_str().unwrap_or("unknown");
                        let iver = inst["installed_version"].as_str().unwrap_or("latest");
                        let cstatus = inst["container_status"].as_str().unwrap_or("installed");
                        let iep = inst["last_synced_epoch"].as_u64().unwrap_or(0);
                        let upd = if iver != ver {
                            format!(" \x1b[1;33m(UPDATE AVAILABLE -> v{})\x1b[0m", ver)
                        } else {
                            " \x1b[32m(up-to-date)\x1b[0m".to_string()
                        };
                        println!(
                            "      ↳ Node: \x1b[1m{:<18}\x1b[0m | v{}{} | status: {} | epoch: {}",
                            nid, iver, upd, cstatus, iep
                        );
                    }
                }
            }
        }
        StoreCommands::Install { app_id, node, no_start } => {
            println!("[1/3] Contacting Nexus Store Hub...");
            let res = attach_auth(client.post(format!("{}/api/store/apps/{}/deploy", base, app_id)))
                .json(&serde_json::json!({ "node_id": node, "start_after_install": !no_start }))
                .send()
                .await?;
            println!("[2/3] Parsing deployment dispatch...");
            let data: serde_json::Value = res.json().await?;
            println!("[3/3] Done:\n{}", serde_json::to_string_pretty(&data)?);
        }
        StoreCommands::Info { app_id } => {
            let res = attach_auth(client.get(format!("{}/api/store/apps", base))).send().await?;
            let val: serde_json::Value = res.json().await?;
            let apps = val["apps"].as_array().cloned().unwrap_or_default();
            if let Some(a) = apps.into_iter().find(|x| x["id"].as_str() == Some(&app_id)) {
                let local = modules::store_runner::get_local_app_install_info(&app_id);
                println!("\x1b[1;36m=== {} (v{}) ===\x1b[0m", a["name"].as_str().unwrap_or(&app_id), a["version"].as_str().unwrap_or("?"));
                println!("Developer:    {}", a["developer"].as_str().unwrap_or("Md Faizal"));
                println!("Category:     {} | Arch: {}", a["category"].as_str().unwrap_or("app"), a["supported_arches"]);
                println!("Description:  {}", a["long_description"].as_str().filter(|s| !s.is_empty()).unwrap_or_else(|| a["description"].as_str().unwrap_or("")));
                println!("Changelog:    {}", a["changelog"].as_str().unwrap_or("-"));
                if let Some(u) = a["launch_url"].as_str() { println!("Web App:      {}", u); }
                if let Some(r) = a["repo_url"].as_str() { println!("GitHub Repo:  {}", r); }
                println!("Local Path:   {} (installed={}, size={} KB)", local.install_dir.display(), local.installed, local.disk_bytes / 1024);
            } else {
                println!("App '{}' not found in Nexus Store.", app_id);
            }
        }
        StoreCommands::Open { app_id } => {
            match modules::store_runner::open_app_location(&app_id) {
                Ok(p) => println!("Opened file location: {}", p.display()),
                Err(e) => eprintln!("Failed to open location: {}", e),
            }
        }
        StoreCommands::Launch { app_id } => {
            let res = attach_auth(client.get(format!("{}/api/store/apps", base))).send().await?;
            let val: serde_json::Value = res.json().await?;
            let url = val["apps"]
                .as_array()
                .and_then(|arr| arr.iter().find(|x| x["id"].as_str() == Some(&app_id)))
                .and_then(|a| a["launch_url"].as_str().map(|s| s.to_string()));
            if let Some(u) = url {
                modules::store_runner::open_external_url(&u)?;
                println!("Launched {}", u);
            } else {
                println!("No launch URL configured for '{}'.", app_id);
            }
        }
        StoreCommands::Uninstall { app_id, node, purge } => {
            println!("[1/3] Dispatching uninstall for '{}'...", app_id);
            let res = attach_auth(client.post(format!("{}/api/store/apps/{}/action", base, app_id)))
                .json(&serde_json::json!({ "node_id": node, "action": "uninstall" }))
                .send()
                .await?;
            let _ = res.json::<serde_json::Value>().await;
            println!("[2/3] Cleaning local installation (purge={})...", purge);
            let local_msg = modules::store_runner::uninstall_local_app(&app_id, purge)?;
            println!("[3/3] {}", local_msg);
        }
        StoreCommands::Logs { app_id, tail } => {
            println!("{}", modules::store_runner::read_app_logs(&app_id, tail)?);
        }
        StoreCommands::Test { app_id } => {
            println!("[1/2] Fetching Store spec for '{}'...", app_id);
            let res = attach_auth(client.get(format!("{}/api/store/apps", base))).send().await?;
            let val: serde_json::Value = res.json().await?;
            if let Some(raw_app) = val["apps"].as_array().and_then(|arr| arr.iter().find(|x| x["id"].as_str() == Some(&app_id))) {
                let spec: nexus_protocol::StoreAppSpec = serde_json::from_value(raw_app.clone())?;
                println!("[2/2] Running HTTP/TCP port probe & SQLite quick_check...");
                println!("{}", modules::store_runner::probe_app_health(&spec).await);
            } else {
                println!("App '{}' not found in Nexus Store.", app_id);
            }
        }
        StoreCommands::Start { app_id, node } => {
            let res = attach_auth(client.post(format!("{}/api/store/apps/{}/action", base, app_id)))
                .json(&serde_json::json!({ "node_id": node, "action": "start" }))
                .send()
                .await?;
            println!("{}", serde_json::to_string_pretty(&res.json::<serde_json::Value>().await?)?);
        }
        StoreCommands::Stop { app_id, node } => {
            let res = attach_auth(client.post(format!("{}/api/store/apps/{}/action", base, app_id)))
                .json(&serde_json::json!({ "node_id": node, "action": "stop" }))
                .send()
                .await?;
            println!("{}", serde_json::to_string_pretty(&res.json::<serde_json::Value>().await?)?);
        }
        StoreCommands::Sync { app_id, node } => {
            let res = attach_auth(client.post(format!("{}/api/store/apps/{}/action", base, app_id)))
                .json(&serde_json::json!({ "node_id": node, "action": "sync_state" }))
                .send()
                .await?;
            println!("{}", serde_json::to_string_pretty(&res.json::<serde_json::Value>().await?)?);
        }
        StoreCommands::Failover { app_id, node } => {
            let res = attach_auth(client.post(format!("{}/api/store/apps/{}/action", base, app_id)))
                .json(&serde_json::json!({ "node_id": node, "action": "failover" }))
                .send()
                .await?;
            println!("{}", serde_json::to_string_pretty(&res.json::<serde_json::Value>().await?)?);
        }
        StoreCommands::Rollout { app_id, version, image } => {
            let res = attach_auth(client.post(format!("{}/api/store/apps/{}/rollout", base, app_id)))
                .json(&serde_json::json!({ "version": version, "docker_image": image }))
                .send()
                .await?;
            println!("{}", serde_json::to_string_pretty(&res.json::<serde_json::Value>().await?)?);
        }
    }
    Ok(())
}

async fn handle_quorum_command(
    raw_hub: &str,
    token: Option<&str>,
    action: QuorumCommands,
) -> Result<(), Box<dyn std::error::Error>> {
    let base = modules::store_runner::hub_http_base(raw_hub);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()?;
    let attach_auth = |req: reqwest::RequestBuilder| -> reqwest::RequestBuilder {
        if let Some(tok) = token.filter(|t| !t.trim().is_empty()) {
            req.header("Authorization", format!("Bearer {}", tok))
                .header("x-admin-pin", tok)
        } else {
            req
        }
    };

    match action {
        QuorumCommands::Status => {
            let res = attach_auth(client.get(format!("{}/api/quorum/status", base))).send().await?;
            println!("{}", serde_json::to_string_pretty(&res.json::<serde_json::Value>().await?)?);
        }
        QuorumCommands::Elect { scope, node } => {
            let res = attach_auth(client.post(format!("{}/api/quorum/elect", base)))
                .json(&serde_json::json!({ "scope": scope, "preferred_node_id": node }))
                .send()
                .await?;
            println!("{}", serde_json::to_string_pretty(&res.json::<serde_json::Value>().await?)?);
        }
        QuorumCommands::Policy { mode, cpu_threshold, ram_threshold, fitness_floor } => {
            if let Some(m) = mode {
                let policy = nexus_protocol::OverflowThresholds {
                    policy: if m.eq_ignore_ascii_case("threshold_overflow") {
                        nexus_protocol::EdgeOverflowPolicy::ThresholdOverflow
                    } else {
                        nexus_protocol::EdgeOverflowPolicy::OutageOnly
                    },
                    cpu_threshold_pct: cpu_threshold.unwrap_or(85.0),
                    ram_threshold_pct: ram_threshold.unwrap_or(85.0),
                    fitness_floor_pct: fitness_floor.unwrap_or(45.0),
                };
                let res = attach_auth(client.post(format!("{}/api/quorum/policy", base)))
                    .json(&policy)
                    .send()
                    .await?;
                println!("{}", serde_json::to_string_pretty(&res.json::<serde_json::Value>().await?)?);
            } else {
                let res = attach_auth(client.get(format!("{}/api/quorum/policy", base))).send().await?;
                println!("{}", serde_json::to_string_pretty(&res.json::<serde_json::Value>().await?)?);
            }
        }
    }
    Ok(())
}

async fn handle_provision_command(
    hub_url: &str,
    admin_pin: Option<&str>,
    target: String,
    port: u16,
    identity_file: Option<String>,
    password: Option<String>,
    cf_token: Option<String>,
    deploy_core: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let base = modules::store_runner::hub_http_base(hub_url);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .build()?;
    let mut req = client.post(format!("{}/api/fleet/provision-node", base));
    if let Some(pin) = admin_pin {
        if !pin.is_empty() {
            req = req.header("Authorization", pin);
        }
    }

    let (user, host) = if let Some((u, h)) = target.split_once('@') {
        (u.to_string(), h.to_string())
    } else {
        ("ubuntu".to_string(), target)
    };

    let ssh_key = if let Some(path) = identity_file {
        Some(std::fs::read_to_string(&path)?)
    } else {
        None
    };

    println!(
        "Provisioning bare-metal node {}@{} (port {}, deploy_core={})...",
        user, host, port, deploy_core
    );
    let res = req
        .json(&serde_json::json!({
            "host": host,
            "port": port,
            "user": user,
            "ssh_key": ssh_key,
            "password": password,
            "cf_tunnel_token": cf_token,
            "deploy_core": deploy_core,
        }))
        .send()
        .await?;

    let status = res.status();
    let val: serde_json::Value = res.json().await?;
    println!("{}", serde_json::to_string_pretty(&val)?);
    if !status.is_success() {
        return Err(format!("Provisioning failed with HTTP {}", status).into());
    }
    Ok(())
}
