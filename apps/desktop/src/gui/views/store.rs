use crate::gui::components::icons::{icon_label_button, IconKind};
use crate::gui::state::{GuiCommand, GuiState, LogLevel};
use crate::gui::theme::*;
use crate::modules::cluster_ops::StoreAppView;
use crate::modules::store_runner;
use eframe::egui;
use egui::{Color32, FontId};
use nexus_protocol::{AppCategory, EdgeOverflowPolicy};

pub fn render(ui: &mut egui::Ui, state: &mut GuiState, tier: LayoutTier) {
    let gap = 14.0;

    if let Some(selected_id) = state.store_selected_app_id.clone() {
        if let Some(app) = state.store_apps.iter().find(|a| a.spec.id == selected_id).cloned() {
            render_app_detail_page(ui, state, &app, tier);
            return;
        } else {
            state.store_selected_app_id = None;
        }
    }

    // ─── Storefront Top Header, Search & Library Filters ───
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        render_section_header(
            ui,
            "NEXUS APP & GAME STORE",
            &format!("{} PACKAGES", state.store_apps.len()),
            ACCENT_CYAN,
        );

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);

            ui.add(
                egui::TextEdit::singleline(&mut state.store_search_query)
                    .desired_width(210.0)
                    .hint_text("Search apps, games, tags…"),
            );

            for (key, lbl) in [
                ("all", "All"),
                ("installed", "Library"),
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

            let target_lbl = if state.store_target_node_input.is_empty() {
                "Target: Auto (Quorum)".to_string()
            } else if state.store_target_node_input == state.config.node_id {
                format!("Target: {} (This PC)", state.config.hostname)
            } else {
                let host = state
                    .remote_nodes
                    .iter()
                    .find(|n| n.node_id == state.store_target_node_input)
                    .map(|n| n.hostname.as_str())
                    .unwrap_or(&state.store_target_node_input);
                format!("Target: {}", host)
            };
            egui::ComboBox::from_id_salt("store_target_node_combo")
                .selected_text(target_lbl)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut state.store_target_node_input,
                        state.config.node_id.clone(),
                        format!("{} (This PC • {})", state.config.hostname, store_runner::normalize_arch(std::env::consts::ARCH)),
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
                    ui.selectable_value(
                        &mut state.store_target_node_input,
                        String::new(),
                        "Auto (Quorum Winner)",
                    );
                });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let lbl = if state.store_loading { "Syncing…" } else { "Refresh" };
                if icon_label_button(ui, IconKind::Refresh, lbl).clicked() && !state.store_loading {
                    state.store_loading = true;
                    let _ = state.cmd_tx.send(GuiCommand::RefreshStoreAndQuorum {
                        hub_url: state.hub_url_input.clone(),
                        pin: state.effective_pin(),
                    });
                }

                let adv_lbl = if state.store_show_quorum_panel {
                    "Hide Tech / Quorum"
                } else {
                    "Advanced: Quorum"
                };
                if accent_button(ui, adv_lbl, ACCENT_VIOLET).clicked() {
                    state.store_show_quorum_panel = !state.store_show_quorum_panel;
                }
            });
        });

        if state.store_loading {
            ui.add_space(8.0);
            ui.add(
                egui::ProgressBar::new(0.65)
                    .animate(true)
                    .text("Syncing catalog & live node status…"),
            );
        }

        if let Some(ref err) = state.store_error {
            ui.add_space(8.0);
            pill_badge(ui, &format!("SYNC NOTE: {}", err), ACCENT_AMBER);
        }

        if !state.prereq_status.ready() {
            ui.add_space(8.0);
            tile_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    pill_badge(ui, "PREREQUISITE CHECK", ACCENT_AMBER);
                    ui.label(
                        egui::RichText::new(format!(
                            "{} — local Docker apps/games require Docker & Compose.",
                            state.prereq_status.summary
                        ))
                        .font(FontId::proportional(12.0))
                        .color(TEXT_1),
                    );
                    let btn_lbl = if state.prereq_installing {
                        "Installing Docker…"
                    } else {
                        "Install / Start Docker"
                    };
                    if !state.prereq_installing && primary_button(ui, btn_lbl).clicked() {
                        state.prereq_installing = true;
                        let _ = state.cmd_tx.send(GuiCommand::InstallPrerequisites);
                    }
                    if action_button(ui, "Re-check").clicked() {
                        let _ = state.cmd_tx.send(GuiCommand::CheckPrerequisites);
                    }
                });
            });
        }
    });

    if state.store_show_quorum_panel {
        ui.add_space(gap);
        render_quorum_governance_card(ui, state, tier);
    }

    ui.add_space(gap);
    render_node_software_matrix(ui, state);

    ui.add_space(gap);
    render_catalog_section(ui, state, tier);
}

fn render_node_software_matrix(ui: &mut egui::Ui, state: &mut GuiState) {
    let mut per_node: std::collections::BTreeMap<String, Vec<(String, String, String, String, String, u64)>> =
        std::collections::BTreeMap::new();
    for n in &state.remote_nodes {
        per_node.entry(n.node_id.clone()).or_default();
    }
    for app in &state.store_apps {
        for inst in &app.installations {
            per_node.entry(inst.node_id.clone()).or_default().push((
                app.spec.id.clone(),
                app.spec.name.clone(),
                inst.installed_version.clone(),
                app.spec.version.clone(),
                inst.container_status.clone(),
                inst.last_synced_epoch,
            ));
        }
    }
    if per_node.is_empty() {
        return;
    }

    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        render_section_header(
            ui,
            "NODE SOFTWARE & VERSION MATRIX",
            &format!("{} NODES", per_node.len()),
            ACCENT_EMERALD,
        );

        for (node_id, items) in per_node {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.strong(&node_id);
                    ui.label(
                        egui::RichText::new(format!("({} installed)", items.len()))
                            .small()
                            .color(TEXT_3),
                    );
                });
                if items.is_empty() {
                    ui.label(egui::RichText::new("No Storefront apps/games installed.").small().color(TEXT_3));
                } else {
                    for (app_id, app_name, iver, cver, status, epoch) in items {
                        let outdated = iver != cver;
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new(&app_name).strong());
                            pill_badge(
                                ui,
                                &status,
                                if status == "running" { ACCENT_EMERALD } else { TEXT_3 },
                            );
                            pill_badge(
                                ui,
                                &if outdated {
                                    format!("v{} -> v{}", iver, cver)
                                } else {
                                    format!("v{}", iver)
                                },
                                if outdated { ACCENT_AMBER } else { ACCENT_CYAN },
                            );
                            ui.label(egui::RichText::new(format!("epoch {}", epoch)).small().color(TEXT_3));

                            let act_btn = |ui: &mut egui::Ui, label: &str, col: Color32, act: &str| {
                                if accent_button(ui, label, col).clicked() {
                                    let _ = state.cmd_tx.send(GuiCommand::StoreAppAction {
                                        hub_url: state.hub_url_input.clone(),
                                        pin: state.effective_pin(),
                                        app_id: app_id.clone(),
                                        node_id: Some(node_id.clone()),
                                        action: act.to_string(),
                                    });
                                }
                            };
                            if status == "running" {
                                act_btn(ui, "Stop", ACCENT_AMBER, "stop");
                            } else {
                                act_btn(ui, "Start", ACCENT_EMERALD, "start");
                            }
                            act_btn(ui, "Restart", ACCENT_CYAN, "restart");
                            act_btn(
                                ui,
                                if outdated { "Update" } else { "Upgrade" },
                                if outdated { ACCENT_AMBER } else { ACCENT_VIOLET },
                                "upgrade",
                            );
                            act_btn(ui, "Remove", Color32::from_rgb(244, 63, 94), "uninstall");
                        });
                    }
                }
            });
            ui.add_space(4.0);
        }
    });
}

fn app_status_badge(app: &StoreAppView, local_info: &store_runner::LocalAppInstallInfo) -> (&'static str, Color32, bool, bool) {
    let any_running = local_info.status == "running"
        || app.installations.iter().any(|i| i.container_status == "running");
    let any_installed = local_info.installed || !app.installations.is_empty();
    let update_available = local_info
        .local_version
        .as_deref()
        .map(|v| v != app.spec.version)
        .unwrap_or(false)
        || app
            .installations
            .iter()
            .any(|i| i.installed_version != app.spec.version);

    if any_running && update_available {
        ("Update Available", ACCENT_AMBER, true, true)
    } else if any_running {
        ("Running", ACCENT_EMERALD, true, false)
    } else if any_installed && update_available {
        ("Update Available", ACCENT_AMBER, true, true)
    } else if any_installed {
        ("Installed", ACCENT_CYAN, true, false)
    } else {
        ("Ready to Install", TEXT_2, false, false)
    }
}

fn render_catalog_section(ui: &mut egui::Ui, state: &mut GuiState, tier: LayoutTier) {
    let q = state.store_search_query.trim().to_lowercase();
    let filtered: Vec<_> = state
        .store_apps
        .iter()
        .filter(|app| {
            let local_installed = store_runner::get_local_app_install_info(&app.spec.id).installed;
            let cat_ok = match state.store_category_filter.as_str() {
                "installed" => local_installed || !app.installations.is_empty(),
                "core" => app.spec.category == AppCategory::Core,
                "app" => app.spec.category == AppCategory::App,
                "game" => app.spec.category == AppCategory::Game,
                _ => true,
            };
            if !cat_ok {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            app.spec.name.to_lowercase().contains(&q)
                || app.spec.id.to_lowercase().contains(&q)
                || app.spec.description.to_lowercase().contains(&q)
                || app.spec.tags.iter().any(|t| t.to_lowercase().contains(&q))
        })
        .cloned()
        .collect();

    if filtered.is_empty() {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new("No matching apps found. Try clearing your filter or clicking Refresh.")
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
    app: &StoreAppView,
    target_node: Option<String>,
) {
    let local_info = store_runner::get_local_app_install_info(&app.spec.id);
    let (status_lbl, status_col, is_installed, update_available) =
        app_status_badge(app, &local_info);
    let active_op = state.store_active_ops.get(&app.spec.id).cloned();

    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());

        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(&app.spec.name)
                    .font(FontId::proportional(15.5))
                    .strong()
                    .color(TEXT_1),
            );
            pill_badge(ui, status_lbl, status_col);
            pill_badge(ui, &format!("v{}", app.spec.version), TEXT_2);
            pill_badge(
                ui,
                &app.spec.supported_arches.join(", "),
                Color32::from_rgb(148, 163, 184),
            );
        });

        ui.add_space(3.0);
        let dev = if app.spec.developer.is_empty() {
            "Md Faizal • Nexus Ecosystem"
        } else {
            &app.spec.developer
        };
        ui.label(
            egui::RichText::new(format!(
                "{} • ~{} MB disk • {} MB RAM",
                dev,
                app.spec.disk_size_mb.max(64),
                app.spec.min_ram_mb
            ))
            .font(FontId::monospace(9.5))
            .color(TEXT_3),
        );

        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(&app.spec.description)
                .font(FontId::proportional(12.0))
                .color(TEXT_2),
        );

        if !app.spec.tags.is_empty() {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for tag in app.spec.tags.iter().take(5) {
                    pill_badge(ui, tag, ACCENT_VIOLET);
                }
            });
        }

        if let Some((ref op_lbl, pct)) = active_op {
            ui.add_space(8.0);
            ui.add(egui::ProgressBar::new(pct).animate(true).text(op_lbl));
        }

        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            let busy = active_op.is_some();
            if !is_installed {
                if ui.add_enabled(!busy, egui::Button::new("Install")).clicked() {
                    let _ = state.cmd_tx.send(GuiCommand::DeployStoreApp {
                        hub_url: state.hub_url_input.clone(),
                        pin: state.effective_pin(),
                        app_id: app.spec.id.clone(),
                        node_id: target_node.clone(),
                        start_after_install: true,
                    });
                }
            } else if update_available {
                if !busy && accent_button(ui, "Update", ACCENT_AMBER).clicked() {
                    let _ = state.cmd_tx.send(GuiCommand::StoreAppAction {
                        hub_url: state.hub_url_input.clone(),
                        pin: state.effective_pin(),
                        app_id: app.spec.id.clone(),
                        node_id: target_node.clone(),
                        action: "upgrade".to_string(),
                    });
                }
            } else if let Some(ref url) = app.spec.launch_url {
                if primary_button(ui, "Open App").clicked() {
                    let _ = state.cmd_tx.send(GuiCommand::LaunchStoreApp { url: url.clone() });
                }
            }

            if local_info.installed && action_button(ui, "Open File Location").clicked() {
                let _ = state.cmd_tx.send(GuiCommand::OpenStoreAppLocation {
                    app_id: app.spec.id.clone(),
                });
            }

            if accent_button(ui, "Details & Tools", ACCENT_CYAN).clicked() {
                state.store_selected_app_id = Some(app.spec.id.clone());
                state.store_confirm_uninstall = None;
            }
        });
    });
}

fn render_app_detail_page(
    ui: &mut egui::Ui,
    state: &mut GuiState,
    app: &StoreAppView,
    _tier: LayoutTier,
) {
    let local_info = store_runner::get_local_app_install_info(&app.spec.id);
    let (status_lbl, status_col, is_installed, update_available) =
        app_status_badge(app, &local_info);
    let active_op = state.store_active_ops.get(&app.spec.id).cloned();
    let busy = active_op.is_some();
    let target_node = if state.store_target_node_input.trim().is_empty() {
        None
    } else {
        Some(state.store_target_node_input.clone())
    };

    ui.horizontal(|ui| {
        if action_button(ui, "← Back to Store").clicked() {
            state.store_selected_app_id = None;
            state.store_confirm_uninstall = None;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(ref repo) = app.spec.repo_url {
                if accent_button(ui, "GitHub Repo", ACCENT_VIOLET).clicked() {
                    let _ = state.cmd_tx.send(GuiCommand::LaunchStoreApp { url: repo.clone() });
                }
            }
            if let Some(ref url) = app.spec.launch_url {
                if accent_button(ui, "Open Web App", ACCENT_CYAN).clicked() {
                    let _ = state.cmd_tx.send(GuiCommand::LaunchStoreApp { url: url.clone() });
                }
            }
        });
    });

    ui.add_space(12.0);

    // ─── Hero Header + Primary Store Actions ───
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(&app.spec.name)
                    .font(FontId::proportional(20.0))
                    .strong()
                    .color(TEXT_1),
            );
            pill_badge(ui, status_lbl, status_col);
            pill_badge(ui, &format!("v{}", app.spec.version), ACCENT_EMERALD);
            pill_badge(ui, &app.spec.supported_arches.join(", "), TEXT_2);
        });

        ui.add_space(4.0);
        let dev = if app.spec.developer.is_empty() {
            "Md Faizal • Nexus Ecosystem"
        } else {
            &app.spec.developer
        };
        ui.label(
            egui::RichText::new(format!("By {} • Package ID: {}", dev, app.spec.id))
                .font(FontId::monospace(10.0))
                .color(TEXT_3),
        );

        if !app.spec.tags.is_empty() {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for tag in &app.spec.tags {
                    pill_badge(ui, tag, ACCENT_VIOLET);
                }
            });
        }

        if let Some((ref op_lbl, pct)) = active_op {
            ui.add_space(10.0);
            ui.add(egui::ProgressBar::new(pct).animate(true).text(op_lbl));
        }

        // ─── Google Play-Style Target Device Selector & Compatibility Matrix ───
        ui.add_space(12.0);
        tile_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("INSTALL ON DEVICE")
                        .font(FontId::monospace(10.5))
                        .color(ACCENT_CYAN),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let auto_sel = state.store_target_node_input.is_empty();
                    let btn_lbl = if auto_sel { "✓ Auto (Quorum)" } else { "Auto (Quorum)" };
                    if action_button(ui, btn_lbl).clicked() {
                        state.store_target_node_input.clear();
                    }
                });
            });
            ui.add_space(6.0);

            let local_arch = store_runner::normalize_arch(std::env::consts::ARCH);
            let local_compat = app.spec.supported_arches.is_empty()
                || app.spec.supported_arches.iter().any(|a| store_runner::normalize_arch(a) == local_arch);
            let local_inst = app.installations.iter().find(|i| i.node_id == state.config.node_id);
            let local_selected = state.store_target_node_input == state.config.node_id;

            ui.horizontal_wrapped(|ui| {
                let lbl = if local_selected {
                    format!("● {} (This PC)", state.config.hostname)
                } else {
                    format!("○ {} (This PC)", state.config.hostname)
                };
                if (if local_selected { primary_button(ui, &lbl) } else { action_button(ui, &lbl) }).clicked() {
                    state.store_target_node_input = state.config.node_id.clone();
                }
                pill_badge(
                    ui,
                    if local_compat { "COMPATIBLE" } else { "INCOMPATIBLE ARCH" },
                    if local_compat { ACCENT_EMERALD } else { ACCENT_CRIMSON },
                );
                if let Some(inst) = local_inst {
                    pill_badge(ui, &format!("INSTALLED ({:?} v{})", inst.container_status, inst.installed_version), ACCENT_CYAN);
                } else if local_info.installed {
                    pill_badge(ui, "INSTALLED LOCALLY", ACCENT_CYAN);
                } else {
                    pill_badge(ui, "NOT INSTALLED", TEXT_3);
                }
            });

            for n in &state.remote_nodes {
                if n.node_id == state.config.node_id {
                    continue;
                }
                ui.add_space(4.0);
                let n_arch = store_runner::normalize_arch(&n.arch);
                let compat = app.spec.supported_arches.is_empty()
                    || app.spec.supported_arches.iter().any(|a| store_runner::normalize_arch(a) == n_arch);
                let inst = app.installations.iter().find(|i| i.node_id == n.node_id);
                let selected = state.store_target_node_input == n.node_id;
                let online = n.status.eq_ignore_ascii_case("online");

                ui.horizontal_wrapped(|ui| {
                    let lbl = if selected {
                        format!("● {}", n.hostname)
                    } else {
                        format!("○ {}", n.hostname)
                    };
                    if (if selected { primary_button(ui, &lbl) } else { action_button(ui, &lbl) }).clicked() {
                        state.store_target_node_input = n.node_id.clone();
                    }
                    pill_badge(
                        ui,
                        if online { "ONLINE" } else { "OFFLINE" },
                        if online { ACCENT_EMERALD } else { TEXT_3 },
                    );
                    let compat_lbl = if compat {
                        format!("COMPATIBLE ({})", n_arch)
                    } else {
                        format!("INCOMPATIBLE ({})", n_arch)
                    };
                    pill_badge(
                        ui,
                        &compat_lbl,
                        if compat { ACCENT_EMERALD } else { ACCENT_CRIMSON },
                    );
                    if let Some(i) = inst {
                        pill_badge(ui, &format!("INSTALLED ({:?} v{})", i.container_status, i.installed_version), ACCENT_CYAN);
                    } else {
                        pill_badge(ui, "NOT INSTALLED", TEXT_3);
                    }
                });
            }
        });

        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            if !busy && primary_button(ui, if is_installed { "Reinstall / Deploy" } else { "Install" }).clicked() {
                let _ = state.cmd_tx.send(GuiCommand::DeployStoreApp {
                    hub_url: state.hub_url_input.clone(),
                    pin: state.effective_pin(),
                    app_id: app.spec.id.clone(),
                    node_id: target_node.clone(),
                    start_after_install: true,
                });
            }
            if !busy && update_available && accent_button(ui, "Update", ACCENT_AMBER).clicked() {
                let _ = state.cmd_tx.send(GuiCommand::StoreAppAction {
                    hub_url: state.hub_url_input.clone(),
                    pin: state.effective_pin(),
                    app_id: app.spec.id.clone(),
                    node_id: target_node.clone(),
                    action: "upgrade".to_string(),
                });
            }
            if !busy && accent_button(ui, "Start", ACCENT_EMERALD).clicked() {
                let _ = state.cmd_tx.send(GuiCommand::StoreAppAction {
                    hub_url: state.hub_url_input.clone(),
                    pin: state.effective_pin(),
                    app_id: app.spec.id.clone(),
                    node_id: target_node.clone(),
                    action: "start".to_string(),
                });
            }
            if !busy && accent_button(ui, "Stop", ACCENT_AMBER).clicked() {
                let _ = state.cmd_tx.send(GuiCommand::StoreAppAction {
                    hub_url: state.hub_url_input.clone(),
                    pin: state.effective_pin(),
                    app_id: app.spec.id.clone(),
                    node_id: target_node.clone(),
                    action: "stop".to_string(),
                });
            }
            if action_button(ui, "Open File Location").clicked() {
                let _ = state.cmd_tx.send(GuiCommand::OpenStoreAppLocation {
                    app_id: app.spec.id.clone(),
                });
            }
            if !busy && is_installed && accent_button(ui, "Uninstall", ACCENT_CRIMSON).clicked() {
                state.store_confirm_uninstall = Some(app.spec.id.clone());
            }
        });

        if state.store_confirm_uninstall.as_deref() == Some(app.spec.id.as_str()) {
            ui.add_space(10.0);
            tile_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Confirm uninstall? Your SQLite data is kept safe unless Purge is checked.")
                            .font(FontId::proportional(12.0))
                            .color(TEXT_1),
                    );
                    ui.checkbox(&mut state.store_purge_on_uninstall, "Purge local data/*.db");
                    if !busy && accent_button(ui, "Confirm Uninstall", ACCENT_CRIMSON).clicked() {
                        let _ = state.cmd_tx.send(GuiCommand::UninstallLocalStoreApp {
                            hub_url: state.hub_url_input.clone(),
                            pin: state.effective_pin(),
                            app_id: app.spec.id.clone(),
                            node_id: target_node.clone(),
                            purge_data: state.store_purge_on_uninstall,
                        });
                        state.store_confirm_uninstall = None;
                    }
                    if action_button(ui, "Cancel").clicked() {
                        state.store_confirm_uninstall = None;
                    }
                });
            });
        }
    });

    ui.add_space(14.0);

    // ─── About, What's New & Storage Info ───
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        render_section_header(ui, "ABOUT & RELEASE NOTES", &format!("v{}", app.spec.version), ACCENT_CYAN);

        let about = if app.spec.long_description.trim().is_empty() {
            &app.spec.description
        } else {
            &app.spec.long_description
        };
        ui.label(egui::RichText::new(about).font(FontId::proportional(13.0)).color(TEXT_1));

        if !app.spec.changelog.trim().is_empty() {
            ui.add_space(10.0);
            tile_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new(format!("WHAT'S NEW: {}", app.spec.changelog))
                        .font(FontId::proportional(12.0))
                        .color(ACCENT_EMERALD),
                );
            });
        }

        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            pill_badge(
                ui,
                &format!("LOCAL FOLDER: {}", local_info.install_dir.display()),
                TEXT_2,
            );
            if action_button(ui, "Copy Path").clicked() {
                ui.ctx().copy_text(local_info.install_dir.to_string_lossy().to_string());
                state.set_toast("Copied install path to clipboard", LogLevel::Info, "Store");
            }
            pill_badge(
                ui,
                &format!("LOCAL DISK: {:.1} MB", local_info.disk_bytes as f64 / (1024.0 * 1024.0)),
                TEXT_2,
            );
            pill_badge(ui, &format!("SYNC EPOCH: {}", app.latest_db_epoch), ACCENT_CYAN);
        });
    });

    ui.add_space(14.0);

    // ─── Collapsible Tech & Testing Tools ───
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("DEVELOPER & TESTING TOOLS")
                    .font(FontId::monospace(10.5))
                    .color(ACCENT_VIOLET),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let lbl = if state.store_show_tech_tools { "Collapse" } else { "Expand Tools" };
                if accent_button(ui, lbl, ACCENT_VIOLET).clicked() {
                    state.store_show_tech_tools = !state.store_show_tech_tools;
                }
            });
        });

        if state.store_show_tech_tools {
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if !busy && accent_button(ui, "Test Connection (Port/HTTP)", ACCENT_CYAN).clicked() {
                    let _ = state.cmd_tx.send(GuiCommand::TestStoreAppHealth {
                        spec: app.spec.clone(),
                    });
                }
                if !busy && accent_button(ui, "View Container Logs", ACCENT_VIOLET).clicked() {
                    let _ = state.cmd_tx.send(GuiCommand::FetchStoreAppLogs {
                        app_id: app.spec.id.clone(),
                    });
                }
                if !busy && accent_button(ui, "Verify SQLite DBs", ACCENT_EMERALD).clicked() {
                    let _ = state.cmd_tx.send(GuiCommand::VerifyStoreAppDb {
                        app_id: app.spec.id.clone(),
                    });
                }
                if !busy && accent_button(ui, "Sync DB Snapshot", ACCENT_CYAN).clicked() {
                    let _ = state.cmd_tx.send(GuiCommand::StoreAppAction {
                        hub_url: state.hub_url_input.clone(),
                        pin: state.effective_pin(),
                        app_id: app.spec.id.clone(),
                        node_id: target_node.clone(),
                        action: "sync_state".to_string(),
                    });
                }
                if !busy && accent_button(ui, "Test Failover Vote", ACCENT_AMBER).clicked() {
                    let _ = state.cmd_tx.send(GuiCommand::StoreAppAction {
                        hub_url: state.hub_url_input.clone(),
                        pin: state.effective_pin(),
                        app_id: app.spec.id.clone(),
                        node_id: target_node.clone(),
                        action: "failover".to_string(),
                    });
                }
                if action_button(ui, "Copy Docker Image").clicked() {
                    ui.ctx().copy_text(app.spec.docker_image.clone());
                    state.set_toast("Copied Docker image tag", LogLevel::Info, "Store");
                }
            });

            if let Some((ref aid, ref probe)) = state.store_probe_result {
                if aid == &app.spec.id {
                    ui.add_space(8.0);
                    tile_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(egui::RichText::new("DIAGNOSTIC RESULT").font(FontId::monospace(9.5)).color(ACCENT_CYAN));
                        ui.label(egui::RichText::new(probe).font(FontId::monospace(10.5)).color(TEXT_1));
                    });
                }
            }

            if let Some((ref aid, ref logs)) = state.store_app_logs {
                if aid == &app.spec.id {
                    ui.add_space(8.0);
                    tile_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(egui::RichText::new("CONTAINER LOGS (TAIL 80)").font(FontId::monospace(9.5)).color(ACCENT_VIOLET));
                        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                            ui.label(egui::RichText::new(logs).font(FontId::monospace(10.0)).color(TEXT_2));
                        });
                    });
                }
            }

            ui.add_space(8.0);
            let ports_str = app
                .spec
                .ports
                .iter()
                .map(|p| format!("{}/{}", p.host_port, p.protocol))
                .collect::<Vec<_>>()
                .join("  ");
            ui.label(
                egui::RichText::new(format!(
                    "Image: {} • Min RAM: {} MB • Ports: {} • SQLite DBs: {:?}",
                    app.spec.docker_image, app.spec.min_ram_mb, ports_str, app.spec.sqlite_db_paths
                ))
                .font(FontId::monospace(9.5))
                .color(TEXT_3),
            );

            if !app.installations.is_empty() {
                ui.add_space(8.0);
                for inst in &app.installations {
                    row_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            pill_badge(ui, &inst.node_id, TEXT_1);
                            pill_badge(
                                ui,
                                &inst.container_status.to_uppercase(),
                                if inst.container_status == "running" { ACCENT_EMERALD } else { TEXT_3 },
                            );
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
        }
    });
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
                if overflow_active { "OVERFLOW: ACTIVE" } else { "OVERFLOW: STANDBY" },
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

                if state.overflow_draft.policy == EdgeOverflowPolicy::ThresholdOverflow {
                    ui.label(egui::RichText::new("CPU >= ").font(FontId::monospace(9.5)).color(TEXT_3));
                    ui.add(egui::DragValue::new(&mut state.overflow_draft.cpu_threshold_pct).range(40.0..=99.0).suffix("%"));
                    ui.label(egui::RichText::new("RAM >= ").font(FontId::monospace(9.5)).color(TEXT_3));
                    ui.add(egui::DragValue::new(&mut state.overflow_draft.ram_threshold_pct).range(40.0..=99.0).suffix("%"));
                    ui.label(egui::RichText::new("Min Fit >= ").font(FontId::monospace(9.5)).color(TEXT_3));
                    ui.add(egui::DragValue::new(&mut state.overflow_draft.fitness_floor_pct).range(10.0..=95.0).suffix("%"));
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

        if let Some(ref q) = state.quorum_status {
            if !q.candidates.is_empty() {
                ui.add_space(10.0);
                let max_show = if matches!(tier, LayoutTier::Compact) { 4 } else { 8 };
                for cand in q.candidates.iter().take(max_show) {
                    row_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            pill_badge(ui, if cand.online { "ONLINE" } else { "OFFLINE" }, if cand.online { ACCENT_EMERALD } else { TEXT_3 });
                            ui.label(egui::RichText::new(&cand.node_id).font(FontId::proportional(12.5)).strong().color(TEXT_1));
                            pill_badge(ui, &format!("{:?}", cand.tier), ACCENT_VIOLET);
                            pill_badge(ui, &cand.arch, TEXT_2);
                            ui.label(
                                egui::RichText::new(format!(
                                    "Fit {:.1}% • CPU {:.0}% • RAM {:.0}% • Epoch {}",
                                    cand.fitness_pct, cand.cpu_usage_pct, cand.ram_used_pct, cand.db_epoch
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
