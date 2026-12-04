mod hammer;
mod pdf;

use chrono::Local;
use clap::Parser;
use eframe::egui;
use hammer::{purge_dummy_nodes, run_hammer_suite, HammerRunConfig, LiveSnapshot};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Parser, Debug, Clone)]
#[command(name = "nexus-hammer", about = "Lightweight GUI & CLI chaos/load monitor for Nexus Hub + Core 3 Apps")]
struct Args {
    /// Base HTTP URL (e.g. https://faizal.uk)
    #[arg(long, default_value = "https://faizal.uk")]
    target: String,

    /// Stage to run: all | baseline | ramp | hammer | 500k_apocalypse
    #[arg(long, default_value = "all")]
    stage: String,

    /// Optional pre-existing token (NEXUS_HAMMER_TOKEN env also supported)
    #[arg(long)]
    token: Option<String>,

    /// Virtual user pool target (default 500,000 = 5 Lakh)
    #[arg(long, default_value_t = 500_000)]
    users: u64,

    /// Unlimited unique virtual users (no cap)
    #[arg(long)]
    unlimited_users: bool,

    /// Max concurrent async workers (no upper cap)
    #[arg(long, default_value_t = 1000)]
    concurrency: usize,

    /// Push past 60% failure circuit breaker (OOM / Failover stress)
    #[arg(long)]
    ignore_breaker: bool,

    /// Send large 32-48KB payloads to pressure server RAM/OOM
    #[arg(long)]
    heavy_oom: bool,

    /// Memory Flood mode: skip Argon2id auth and blast 1.5MB payloads + WS connections
    #[arg(long)]
    memory_flood: bool,

    /// Run headless in CLI mode instead of launching the GUI monitor
    #[arg(long)]
    cli: bool,

    /// Optional PDF output path in CLI mode
    #[arg(long)]
    pdf: Option<PathBuf>,
}

struct HammerGuiApp {
    rt: tokio::runtime::Runtime,
    target: String,
    stage: String,
    token: String,
    virtual_users: u64,
    unlimited_users: bool,
    concurrency: usize,
    ignore_breaker: bool,
    heavy_oom: bool,
    memory_flood: bool,
    snapshot: Arc<Mutex<LiveSnapshot>>,
    cancel_flag: Arc<AtomicBool>,
    last_pdf_path: Option<PathBuf>,
    pdf_status: String,
}

impl HammerGuiApp {
    fn new(args: Args) -> Self {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        Self {
            rt,
            target: args.target,
            stage: args.stage,
            token: args.token.unwrap_or_default(),
            virtual_users: args.users,
            unlimited_users: args.unlimited_users,
            concurrency: args.concurrency,
            ignore_breaker: args.ignore_breaker,
            heavy_oom: args.heavy_oom,
            memory_flood: args.memory_flood,
            snapshot: Arc::new(Mutex::new(LiveSnapshot {
                status_message: "Ready. Configure 5-Lakh users & click HAMMER SYSTEM.".to_string(),
                virtual_users_target: args.users,
                ..Default::default()
            })),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            last_pdf_path: None,
            pdf_status: String::new(),
        }
    }

    fn start_hammer(&mut self) {
        self.cancel_flag.store(false, Ordering::Relaxed);
        self.pdf_status.clear();
        let cfg = HammerRunConfig {
            target: self.target.trim().to_string(),
            stage_filter: self.stage.clone(),
            initial_token: if self.token.trim().is_empty() {
                None
            } else {
                Some(self.token.trim().to_string())
            },
            virtual_users_target: self.virtual_users,
            unlimited_users: self.unlimited_users,
            max_concurrency: self.concurrency,
            ignore_circuit_breaker: self.ignore_breaker,
            heavy_oom_payloads: self.heavy_oom,
            memory_flood_only: self.memory_flood,
        };
        let snap = self.snapshot.clone();
        let cancel = self.cancel_flag.clone();

        self.rt.spawn(async move {
            run_hammer_suite(cfg, snap, cancel).await;
        });
    }

    fn purge_dummy(&mut self) {
        let target = self.target.trim().to_string();
        let tok = self.token.trim().to_string();
        if tok.is_empty() {
            self.pdf_status = "Enter an Admin/JWT Token to call /api/fleet/purge-dummy.".to_string();
            return;
        }
        let res = self.rt.block_on(purge_dummy_nodes(&target, &tok));
        match res {
            Ok(msg) => self.pdf_status = format!("Purged dummy data: {}", msg),
            Err(e) => self.pdf_status = format!("Purge failed: {}", e),
        }
    }

    fn export_pdf(&mut self) {
        let stages = {
            let s = self.snapshot.lock().unwrap();
            s.completed_stages.clone()
        };
        if stages.is_empty() {
            self.pdf_status = "No completed stages yet — run Hammer first!".to_string();
            return;
        }
        let filename = format!("nexus-hammer-report-{}.pdf", Local::now().format("%Y%m%d-%H%M%S"));
        let path = std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(filename);
        match pdf::generate_pdf_report(&self.target, &stages, &path) {
            Ok(_) => {
                self.pdf_status = format!("Saved PDF: {}", path.display());
                self.last_pdf_path = Some(path);
            }
            Err(e) => {
                self.pdf_status = format!("PDF Error: {}", e);
            }
        }
    }
}

impl eframe::App for HammerGuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let snap = { self.snapshot.lock().unwrap().clone() };
        if snap.running {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("NEXUS HAMMER — 5-Lakh Full-Network Chaos & Load Monitor");
            ui.add_space(6.0);

            // Config Row 1
            ui.horizontal(|ui| {
                ui.label("Target:");
                ui.add_enabled(!snap.running, egui::TextEdit::singleline(&mut self.target).desired_width(210.0));
                ui.label("Stage:");
                ui.add_enabled_ui(!snap.running, |ui| {
                    egui::ComboBox::from_id_salt("stage_combo")
                        .selected_text(&self.stage)
                        .show_ui(ui, |ui| {
                            for st in ["all", "baseline", "ramp", "hammer", "500k_apocalypse"] {
                                ui.selectable_value(&mut self.stage, st.to_string(), st);
                            }
                        });
                });
                ui.label("Token (opt):");
                ui.add_enabled(
                    !snap.running,
                    egui::TextEdit::singleline(&mut self.token).password(true).desired_width(120.0),
                );
            });

            // Config Row 2: Unlimited Users & OOM/Failover controls
            ui.horizontal(|ui| {
                ui.add_enabled(
                    !snap.running,
                    egui::Checkbox::new(&mut self.unlimited_users, "Unlimited Users (∞)"),
                );
                if !self.unlimited_users {
                    ui.label("Users:");
                    ui.add_enabled(
                        !snap.running,
                        egui::DragValue::new(&mut self.virtual_users).range(100..=u64::MAX).speed(10000),
                    );
                }
                ui.label("Concurrency:");
                ui.add_enabled(
                    !snap.running,
                    egui::DragValue::new(&mut self.concurrency).range(1..=usize::MAX).speed(100),
                );
                ui.add_enabled(
                    !snap.running,
                    egui::Checkbox::new(&mut self.ignore_breaker, "Ignore Circuit Breaker (OOM/Failover)"),
                );
                ui.add_enabled(
                    !snap.running,
                    egui::Checkbox::new(&mut self.heavy_oom, "Heavy OOM Payloads"),
                );
                ui.add_enabled(
                    !snap.running,
                    egui::Checkbox::new(&mut self.memory_flood, "Memory Flood (1.5MB, Skip Auth)"),
                );
            });

            ui.add_space(8.0);

            // Action buttons
            ui.horizontal(|ui| {
                if !snap.running {
                    let btn = egui::Button::new(
                        egui::RichText::new("  HAMMER SYSTEM  ").strong().color(egui::Color32::WHITE),
                    )
                    .fill(egui::Color32::from_rgb(200, 45, 45))
                    .min_size(egui::vec2(150.0, 34.0));
                    if ui.add(btn).clicked() {
                        self.start_hammer();
                    }
                } else {
                    let btn = egui::Button::new(
                        egui::RichText::new("  STOP HAMMER  ").strong().color(egui::Color32::WHITE),
                    )
                    .fill(egui::Color32::from_rgb(120, 120, 120))
                    .min_size(egui::vec2(150.0, 34.0));
                    if ui.add(btn).clicked() {
                        self.cancel_flag.store(true, Ordering::Relaxed);
                    }
                }

                let export_btn = egui::Button::new("  Export PDF Report  ").min_size(egui::vec2(140.0, 34.0));
                if ui.add_enabled(!snap.completed_stages.is_empty(), export_btn).clicked() {
                    self.export_pdf();
                }

                let purge_btn = egui::Button::new("  Purge Dummy Nodes  ").min_size(egui::vec2(140.0, 34.0));
                if ui.add_enabled(!snap.running, purge_btn).clicked() {
                    self.purge_dummy();
                }

                if let Some(ref p) = self.last_pdf_path {
                    if ui.button("Open PDF").clicked() {
                        #[cfg(target_os = "windows")]
                        let _ = std::process::Command::new("cmd")
                            .args(["/C", "start", "", &p.to_string_lossy()])
                            .spawn();
                    }
                }
            });

            ui.add_space(6.0);
            let status_color = if snap.status_message.contains("CIRCUIT BREAKER") {
                egui::Color32::from_rgb(255, 90, 90)
            } else if snap.running {
                egui::Color32::from_rgb(255, 200, 70)
            } else {
                egui::Color32::from_rgb(110, 220, 140)
            };
            ui.label(egui::RichText::new(&snap.status_message).strong().color(status_color));
            if !self.pdf_status.is_empty() {
                ui.label(egui::RichText::new(&self.pdf_status).color(egui::Color32::LIGHT_BLUE));
            }

            ui.separator();

            // Live KPI row
            ui.horizontal(|ui| {
                ui.group(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Live RPS");
                        ui.heading(format!("{:.1}", snap.rps));
                    });
                });
                ui.group(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Virtual Users");
                        let cap_str = if snap.unlimited_users {
                            "∞".to_string()
                        } else {
                            snap.virtual_users_target.to_string()
                        };
                        ui.heading(format!("{} / {}", snap.virtual_users_simulated, cap_str));
                    });
                });
                ui.group(|ui| {
                    ui.vertical(|ui| {
                        ui.label("HTTP 2xx");
                        ui.heading(format!("{}", snap.ok_2xx));
                    });
                });
                ui.group(|ui| {
                    ui.vertical(|ui| {
                        ui.label("5xx / Timeouts");
                        ui.heading(
                            egui::RichText::new(format!("{} ({:.0}%)", snap.err_5xx + snap.err_net, snap.err_pct))
                                .color(if snap.err_pct > 20.0 {
                                    egui::Color32::from_rgb(255, 90, 90)
                                } else {
                                    egui::Color32::LIGHT_GRAY
                                }),
                        );
                    });
                });
                ui.group(|ui| {
                    ui.vertical(|ui| {
                        ui.label("WS OK / Fail");
                        ui.heading(format!("{} / {}", snap.ws_connected, snap.ws_failed));
                    });
                });
            });

            ui.add_space(6.0);

            // Live Sparkline
            ui.label("Live Monitor (RPS = Cyan, Failure % = Red):");
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 90.0), egui::Sense::hover());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(22, 24, 30));
            if !snap.history.is_empty() {
                let max_rps = snap.history.iter().map(|p| p.rps).fold(10.0_f64, f64::max);
                let n = snap.history.len().max(1) as f32;
                let bar_w = (rect.width() / n).max(3.0);
                for (idx, pt) in snap.history.iter().enumerate() {
                    let x = rect.left() + idx as f32 * bar_w;
                    let rps_h = ((pt.rps / max_rps) as f32) * (rect.height() - 8.0);
                    let rps_rect = egui::Rect::from_min_max(
                        egui::pos2(x + 1.0, rect.bottom() - rps_h),
                        egui::pos2((x + bar_w - 1.0).min(rect.right()), rect.bottom()),
                    );
                    painter.rect_filled(rps_rect, 1.0, egui::Color32::from_rgb(50, 190, 220));

                    if pt.err_pct > 0.0 {
                        let err_h = ((pt.err_pct / 100.0) as f32) * (rect.height() - 8.0);
                        let err_rect = egui::Rect::from_min_max(
                            egui::pos2(x + 1.0, rect.bottom() - err_h),
                            egui::pos2((x + bar_w - 1.0).min(rect.right()), rect.bottom()),
                        );
                        painter.rect_filled(err_rect, 1.0, egui::Color32::from_rgba_unmultiplied(230, 60, 60, 180));
                    }
                }
            }

            ui.add_space(8.0);

            // Completed Stages & Logs
            ui.label("Stage Results & Event Log:");
            egui::ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
                for st in &snap.completed_stages {
                    let badge = if st.circuit_breaker_tripped { "FAILED" } else { "OK" };
                    ui.monospace(format!(
                        "[{}] {:15} | {:.1} req/s | 2xx={} err={} | p50={}ms p95={}ms | WS {}/{}",
                        badge,
                        st.stage_name,
                        st.rps,
                        st.ok_2xx,
                        st.err_5xx + st.err_net,
                        st.p50_ms,
                        st.p95_ms,
                        st.ws_connected,
                        st.ws_attempts
                    ));
                }
                ui.separator();
                for line in snap.recent_logs.iter().rev().take(20) {
                    ui.small(line);
                }
            });
        });
    }
}

fn main() {
    let mut args = Args::parse();
    if args.token.is_none() {
        args.token = std::env::var("NEXUS_HAMMER_TOKEN").ok();
    }

    if args.cli {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        let snap = Arc::new(Mutex::new(LiveSnapshot::default()));
        let cancel = Arc::new(AtomicBool::new(false));
        let target = args.target.clone();
        let run_cfg = HammerRunConfig {
            target: args.target,
            stage_filter: args.stage,
            initial_token: args.token,
            virtual_users_target: args.users,
            unlimited_users: args.unlimited_users,
            max_concurrency: args.concurrency,
            ignore_circuit_breaker: args.ignore_breaker,
            heavy_oom_payloads: args.heavy_oom,
            memory_flood_only: args.memory_flood,
        };
        rt.block_on(run_hammer_suite(run_cfg, snap.clone(), cancel));
        let s = snap.lock().unwrap();
        for line in &s.recent_logs {
            println!("{}", line);
        }
        if let Some(pdf_path) = args.pdf {
            match pdf::generate_pdf_report(&target, &s.completed_stages, &pdf_path) {
                Ok(_) => println!("PDF report written to {}", pdf_path.display()),
                Err(e) => eprintln!("PDF generation failed: {}", e),
            }
        }
        return;
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([840.0, 620.0])
            .with_title("Nexus Hammer Monitor (5-Lakh Chaos Edition)"),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Nexus Hammer Monitor",
        options,
        Box::new(move |_cc| Ok(Box::new(HammerGuiApp::new(args)))),
    );
}
