use crate::gui::components::icons::{icon_label_button, IconKind};
use crate::gui::state::{GuiCommand, GuiState};
use crate::gui::theme::*;
use eframe::egui;
use egui::{Color32, FontId};
use nexus_protocol::{AppCategory, EdgeOverflowPolicy};

pub fn render(ui: &mut egui::Ui, state: &mut GuiState, tier: LayoutTier) {
    let gap = 16.0;

    // ─── Top Store Header & Controls ───
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        render_section_header(
            ui,
            "NEXUS STEAM STORE & QUORUM ENGINE",
            &format!("{} PACKAGES", state.store_apps.len()),
            ACCENT_CYAN,
        );

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);

            for (key, lbl) in [
                ("all", "All"),
                ("core", "Core-3"),
                ("app", "Apps"),
                ("game", "Games"),
            ] {
                let active = state.store_category_filter == key;
                let clicked = if active {
                    primary_button(ui, lbl).clicked()
                } else {
                    action_button(ui, lbl).clicked()
                };
                if clicked {
                    state.store_category_filter = key.to_string();
                }
            }

            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("TARGET NODE:")
                    .font(FontId::monospace(9.5))
                    .color(TEXT_3),
            );
            let target_lbl = if state.store_target_node_input.is_empty() {
                "Auto (Quorum Winner)".to_string()
            } else {
                state.store_target_node_input.clone()
            };
            egui::ComboBox::from_id_salt("store_target_node_combo")
                .selected_text(target_lbl)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut state.store_target_node_input,
                        String::new(),
                        "Auto (Quorum Winner)",
                    );
                    ui.selectable_value(
                        &mut state.store_target_node_input,
                        state.config.node_id.clone(),
                        format!("{} (This PC)", state.config.hostname),
                    );
                    for n in &state.remote_nodes {
                        if n.node_id != state.config.node_id {
                            ui.selectable_value(
                                &mut state.store_target_node_input,
                                n.node_id.clone(),
                                format!("{} ({} • {})", n.hostname, n.arch, n.status),
                            );
                        }
                    }
                });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let lbl = if state.store_loading { "Syncing…" } else { "Refresh" };
                if icon_label_button(ui, IconKind::Refresh, lbl).clicked() {
                    state.store_loading = true;
                    let _ = state.cmd_tx.send(GuiCommand::RefreshStoreAndQuorum {
                        hub_url: state.hub_url_input.clone(),
                        pin: state.effective_pin(),
                    });
                }
            });
        });

        if let Some(ref err) = state.store_error {
            ui.add_space(8.0);
            pill_badge(ui, &format!("SYNC NOTE: {}", err), ACCENT_AMBER);
        }
    });

    ui.add_space(gap);

    // ─── Quorum Governance & Edge Overflow Policy ───
    render_quorum_governance_card(ui, state, tier);

    ui.add_space(gap);

    // ─── Store Packages Catalog ───
    render_catalog_section(ui, state, tier);
}

fn render_quorum_governance_card(ui: &mut egui::Ui, state: &mut GuiState, tier: LayoutTier) {
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());

        let (term, all_dark, overflow_active, cluster_leader) =
            if let Some(ref q) = state.quorum_status {
                let leader = q
                    .leases
                    .get("cluster_leader")
                    .map(|l| format!("{} ({:.1}% • epoch {})", l.leader_id, l.score, l.db_epoch))
                    .unwrap_or_else(|| "Unclaimed".to_string());
                (q.term, q.all_clouds_dark, q.overflow_active, leader)
            } else {
                (0, false, false, "Awaiting sync".to_string())
            };

        render_section_header(
            ui,
            "QUORUM LEADER & FAILOVER GOVERNANCE",
            &format!("TERM {}", term),
            if all_dark { ACCENT_AMBER } else { ACCENT_EMERALD },
        );

        ui.horizontal_wrapped(|ui| {
            pill_badge(ui, &format!("CLUSTER LEADER: {}", cluster_leader), ACCENT_CYAN);
            pill_badge(
                ui,
                if all_dark { "CLOUDS: ALL 3 DARK" } else { "CLOUDS: ONLINE" },
                if all_dark { ACCENT_CRIMSON } else { ACCENT_EMERALD },
            );
            pill_badge(
                ui,
                if overflow_active {
                    "OVERFLOW: ACTIVE"
                } else {
                    "OVERFLOW: STANDBY"
                },
                if overflow_active { ACCENT_AMBER } else { TEXT_2 },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if accent_button(ui, "Run Cluster Election", ACCENT_VIOLET).clicked() {
                    let _ = state.cmd_tx.send(GuiCommand::TriggerQuorumElection {
                        hub_url: state.hub_url_input.clone(),
                        pin: state.effective_pin(),
                        scope: Some("cluster_leader".to_string()),
                        preferred_node_id: None,
                    });
                }
            });
        });

        ui.add_space(10.0);

        // Policy editor tile
        tile_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("HOME PC CORE-3 POLICY:")
                        .font(FontId::monospace(9.5))
                        .color(TEXT_2),
                );
                let is_outage_only =
                    state.overflow_draft.policy == EdgeOverflowPolicy::OutageOnly;
                if is_outage_only {
                    let _ = primary_button(ui, "Outage Only (Default)");
                } else if action_button(ui, "Outage Only (Default)").clicked() {
                    state.overflow_draft.policy = EdgeOverflowPolicy::OutageOnly;
                }
                if !is_outage_only {
                    let _ = primary_button(ui, "Threshold Overflow");
                } else if action_button(ui, "Threshold Overflow").clicked() {
                    state.overflow_draft.policy = EdgeOverflowPolicy::ThresholdOverflow;
                }

                ui.add_space(12.0);
                if state.overflow_draft.policy == EdgeOverflowPolicy::ThresholdOverflow {
                    ui.label(
                        egui::RichText::new("CPU >= ")
                            .font(FontId::monospace(9.5))
                            .color(TEXT_3),
                    );
                    ui.add(
                        egui::DragValue::new(&mut state.overflow_draft.cpu_threshold_pct)
                            .range(40.0..=99.0)
                            .suffix("%"),
                    );
                    ui.label(
                        egui::RichText::new("RAM >= ")
                            .font(FontId::monospace(9.5))
                            .color(TEXT_3),
                    );
                    ui.add(
                        egui::DragValue::new(&mut state.overflow_draft.ram_threshold_pct)
                            .range(40.0..=99.0)
                            .suffix("%"),
                    );
                    ui.label(
                        egui::RichText::new("Min Fitness >= ")
                            .font(FontId::monospace(9.5))
                            .color(TEXT_3),
                    );
                    ui.add(
                        egui::DragValue::new(&mut state.overflow_draft.fitness_floor_pct)
                            .range(10.0..=95.0)
                            .suffix("%"),
                    );
                }

                if accent_button(ui, "Apply Policy", ACCENT_EMERALD).clicked() {
                    let _ = state.cmd_tx.send(GuiCommand::UpdateOverflowPolicy {
                        hub_url: state.hub_url_input.clone(),
                        pin: state.effective_pin(),
                        policy: state.overflow_draft.clone(),
                    });
                }
            });
        });

        // Candidate scoring table
        if let Some(ref q) = state.quorum_status {
            if !q.candidates.is_empty() {
                ui.add_space(10.0);
                let max_show = if matches!(tier, LayoutTier::Compact) { 4 } else { 8 };
                for cand in q.candidates.iter().take(max_show) {
                    row_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            let st_col = if cand.online { ACCENT_EMERALD } else { TEXT_3 };
                            pill_badge(
                                ui,
                                if cand.online { "ONLINE" } else { "OFFLINE" },
                                st_col,
                            );
                            ui.label(
                                egui::RichText::new(&cand.node_id)
                                    .font(FontId::proportional(12.5))
                                    .strong()
                                    .color(TEXT_1),
                            );
                            pill_badge(ui, &format!("{:?}", cand.tier), ACCENT_VIOLET);
                            pill_badge(ui, &cand.arch, TEXT_2);
                            ui.label(
                                egui::RichText::new(format!(
                                    "Fit {:.1}% • CPU {:.0}% • RAM {:.0}% • Epoch {}",
                                    cand.fitness_pct,
                                    cand.cpu_usage_pct,
                                    cand.ram_used_pct,
                                    cand.db_epoch
                                ))
                                .font(FontId::monospace(10.0))
                                .color(TEXT_2),
                            );
                        });
                    });
                    ui.add_space(4.0);
                }
            }
        }
    });
}

fn render_catalog_section(ui: &mut egui::Ui, state: &mut GuiState, tier: LayoutTier) {
    let filtered: Vec<_> = state
        .store_apps
        .iter()
        .filter(|app| match state.store_category_filter.as_str() {
            "core" => app.spec.category == AppCategory::Core,
            "app" => app.spec.category == AppCategory::App,
            "game" => app.spec.category == AppCategory::Game,
            _ => true,
        })
        .cloned()
        .collect();

    if filtered.is_empty() {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(
                    "No Store applications loaded yet. Verify your Admin PIN/PAT and click Refresh.",
                )
                .font(FontId::proportional(12.5))
                .color(TEXT_2),
            );
        });
        return;
    }

    let cols = if matches!(tier, LayoutTier::Wide) { 2 } else { 1 };
    let target_node = if state.store_target_node_input.trim().is_empty() {
        None
    } else {
        Some(state.store_target_node_input.clone())
    };

    for row_chunk in filtered.chunks(cols) {
        if cols == 2 && row_chunk.len() == 2 {
            ui.columns(2, |c| {
                render_app_card(&mut c[0], state, &row_chunk[0], target_node.clone());
                render_app_card(&mut c[1], state, &row_chunk[1], target_node.clone());
            });
        } else {
            for app in row_chunk {
                render_app_card(ui, state, app, target_node.clone());
                ui.add_space(12.0);
            }
        }
        ui.add_space(12.0);
    }
}

fn render_app_card(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    app: &crate::modules::cluster_ops::StoreAppView,
    target_node: Option<String>,
) {
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let cat_lbl = match app.spec.category {
            AppCategory::Core => "CORE-3",
            AppCategory::App => "APP",
            AppCategory::Game => "GAME",
        };
        let cat_col = match app.spec.category {
            AppCategory::Core => ACCENT_CYAN,
            AppCategory::App => ACCENT_VIOLET,
            AppCategory::Game => ACCENT_AMBER,
        };

        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(&app.spec.name)
                    .font(FontId::proportional(15.0))
                    .strong()
                    .color(TEXT_1),
            );
            pill_badge(ui, cat_lbl, cat_col);
            pill_badge(
                ui,
                &app.spec.supported_arches.join(", "),
                Color32::from_rgb(148, 163, 184),
            );
            pill_badge(ui, &format!("v{}", app.spec.version), ACCENT_EMERALD);
        });

        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(&app.spec.description)
                .font(FontId::proportional(12.0))
                .color(TEXT_2),
        );

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            let ports_str = app
                .spec
                .ports
                .iter()
                .map(|p| format!("{}/{}", p.host_port, p.protocol))
                .collect::<Vec<_>>()
                .join("  ");
            ui.label(
                egui::RichText::new(format!(
                    "Image: {} • Epoch {} • Min {}MB • Ports: {}",
                    app.spec.docker_image, app.latest_db_epoch, app.spec.min_ram_mb, ports_str
                ))
                .font(FontId::monospace(9.5))
                .color(TEXT_3),
            );
        });

        if let Some(ref leader) = app.active_leader_node {
            ui.add_space(4.0);
            pill_badge(ui, &format!("ACTIVE LEADER: {}", leader), ACCENT_CYAN);
        }

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if primary_button(ui, "Install / Deploy").clicked() {
                let _ = state.cmd_tx.send(GuiCommand::DeployStoreApp {
                    hub_url: state.hub_url_input.clone(),
                    pin: state.effective_pin(),
                    app_id: app.spec.id.clone(),
                    node_id: target_node.clone(),
                    start_after_install: true,
                });
            }
            for (act, lbl, col) in [
                ("start", "Start", ACCENT_EMERALD),
                ("stop", "Stop", ACCENT_CRIMSON),
                ("sync_state", "Sync DB", ACCENT_CYAN),
                ("failover", "Failover", ACCENT_AMBER),
            ] {
                if accent_button(ui, lbl, col).clicked() {
                    let _ = state.cmd_tx.send(GuiCommand::StoreAppAction {
                        hub_url: state.hub_url_input.clone(),
                        pin: state.effective_pin(),
                        app_id: app.spec.id.clone(),
                        node_id: target_node.clone(),
                        action: act.to_string(),
                    });
                }
            }
        });

        if !app.installations.is_empty() {
            ui.add_space(8.0);
            for inst in &app.installations {
                row_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        let st_col = if inst.container_status == "running" {
                            ACCENT_EMERALD
                        } else {
                            TEXT_3
                        };
                        pill_badge(ui, &inst.node_id, TEXT_1);
                        pill_badge(ui, &inst.container_status.to_uppercase(), st_col);
                        ui.label(
                            egui::RichText::new(format!(
                                "v{} • epoch {}{}",
                                inst.installed_version,
                                inst.last_synced_epoch,
                                if inst.is_active_writer { " • WRITER" } else { "" }
                            ))
                            .font(FontId::monospace(9.5))
                            .color(TEXT_2),
                        );
                    });
                });
                ui.add_space(3.0);
            }
        }
    });
}
