use std::sync::Arc;

use eframe::egui::{self, RichText};
use pchc_core::{AdvertisedSpec, CreateSessionRequest, InspectionProfile, SessionStatus};

use crate::state::{BackendMsg, DiagTab, NativeAppState, NavRoute};
use crate::theme::{
    ACCENT, FAIL_COLOR, PASS_COLOR, TEXT_PRIMARY, TEXT_SECONDARY, WARN_COLOR, badge, banner_frame,
    card_frame, muted_label, section_heading, status_color,
};
use crate::{views_advanced, views_interactive};

pub fn render_dashboard(ui: &mut egui::Ui, app: &mut NativeAppState) {
    if let Some(ref rt) = app.runtime
        && rt.recovered_interrupted_sessions > 0
    {
        banner_frame(WARN_COLOR).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "Session Recovery Notice: {} previous in-progress inspection(s) marked INTERRUPTED.",
                        rt.recovered_interrupted_sessions
                    ))
                    .strong()
                    .color(WARN_COLOR),
                );
                if ui.button("Open Inspection History").clicked() {
                    app.route = NavRoute::History;
                }
            });
        });
        ui.add_space(6.0);
    }

    if let Some(ref active) = app.active_session
        && !active.mismatches.is_empty()
    {
        banner_frame(WARN_COLOR).show(ui, |ui| {
            let summary = active
                .mismatches
                .iter()
                .map(|m| format!("{}: expected '{}', found '{}'", m.field, m.advertised_value, m.actual_value))
                .collect::<Vec<_>>()
                .join(" | ");
            ui.label(
                RichText::new(format!(
                    "Advertised vs Actual Spec Differences ({}): {summary}",
                    active.mismatches.len()
                ))
                .color(WARN_COLOR),
            );
        });
        ui.add_space(6.0);
    }

    if let Some(ref sc) = app.scores
        && !sc.critical_issues.is_empty()
    {
        banner_frame(FAIL_COLOR).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let titles = sc
                    .critical_issues
                    .iter()
                    .map(|c| c.title.as_str())
                    .collect::<Vec<_>>()
                    .join(" · ");
                ui.label(
                    RichText::new(format!(
                        "{} Critical Failure(s): {titles}",
                        sc.critical_issues.len()
                    ))
                    .strong()
                    .color(FAIL_COLOR),
                );
                if ui.button("Inspect Scoring & Reports").clicked() {
                    app.route = NavRoute::Reports;
                }
            });
        });
        ui.add_space(6.0);
    }

    // Device overview header card
    card_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                muted_label(ui, "DEVICE OVERVIEW");
                let title = if let Some(ref inv) = app.inventory {
                    format!(
                        "{} {}",
                        inv.system.manufacturer.as_deref().unwrap_or("Unknown OEM"),
                        inv.system.model.as_deref().unwrap_or("System")
                    )
                } else {
                    "Scanning hardware...".to_string()
                };
                ui.label(RichText::new(title).size(20.0).strong().color(TEXT_PRIMARY));
                if let Some(ref inv) = app.inventory {
                    muted_label(
                        ui,
                        &format!(
                            "OS: {} (Build {}) · BIOS: {} ({:?}) · Privilege: {}",
                            inv.platform.os_version,
                            inv.platform.os_build.as_deref().unwrap_or("N/A"),
                            inv.bios.version.as_deref().unwrap_or("N/A"),
                            inv.bios.firmware_mode,
                            if inv.platform.is_elevated {
                                "Administrator"
                            } else {
                                "Standard User"
                            }
                        ),
                    );
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Start New Inspection").clicked() {
                    app.route = NavRoute::NewInspection;
                }
                if ui.button("Run Hardware Scan").clicked() {
                    app.trigger_discovery();
                }
            });
        });
    });

    ui.add_space(10.0);

    // 4 primary KPI cards
    ui.columns(4, |cols| {
        card_frame().show(&mut cols[0], |ui| {
            muted_label(ui, "OVERALL HEALTH SCORE");
            if let Some(ref sc) = app.scores {
                let col = if !sc.critical_issues.is_empty() {
                    FAIL_COLOR
                } else if sc.is_provisional {
                    WARN_COLOR
                } else {
                    PASS_COLOR
                };
                ui.label(
                    RichText::new(format!("{:.1} / 100", sc.overall_health_score))
                        .size(22.0)
                        .strong()
                        .color(col),
                );
                muted_label(ui, &sc.overall_explanation);
            } else {
                ui.label(RichText::new("Not Scored").size(20.0).strong());
                muted_label(ui, "Run diagnostics or open Reports to calculate.");
            }
        });

        card_frame().show(&mut cols[1], |ui| {
            muted_label(ui, "INSPECTION COMPLETENESS");
            if let Some(ref sc) = app.scores {
                ui.label(
                    RichText::new(format!("{:.1}%", sc.inspection_completeness_pct))
                        .size(22.0)
                        .strong()
                        .color(ACCENT),
                );
                muted_label(ui, &sc.completeness_explanation);
            } else {
                ui.label(RichText::new("0%").size(22.0).strong());
                muted_label(ui, "No active session checks recorded.");
            }
        });

        card_frame().show(&mut cols[2], |ui| {
            muted_label(ui, "CRITICAL & DRIVER ISSUES");
            let crit = app.scores.as_ref().map_or(0, |s| s.critical_issues.len());
            let pnp = app
                .inventory
                .as_ref()
                .map_or(0, |i| i.drivers.problem_devices.len());
            let col = if crit > 0 {
                FAIL_COLOR
            } else if pnp > 0 {
                WARN_COLOR
            } else {
                PASS_COLOR
            };
            ui.label(
                RichText::new(format!("{crit} Critical · {pnp} PnP"))
                    .size(20.0)
                    .strong()
                    .color(col),
            );
            if let Some(ref inv) = app.inventory {
                muted_label(
                    ui,
                    &format!(
                        "{} PnP devices scanned · {} unknown",
                        inv.drivers.total_pnp_devices, inv.drivers.unknown_devices_count
                    ),
                );
            }
        });

        card_frame().show(&mut cols[3], |ui| {
            muted_label(ui, "CPU & GPU THERMAL");
            if let Some(ref tel) = app.telemetry {
                let cpu_t = tel
                    .cpu
                    .acpi_temp_celsius
                    .map(|t| format!("{t:.0} C"))
                    .unwrap_or_else(|| "CPU N/A".into());
                let gpu_t = tel
                    .gpus
                    .first()
                    .and_then(|g| g.temp_celsius)
                    .map(|t| format!("{t:.0} C"))
                    .unwrap_or_else(|| "GPU N/A".into());
                ui.label(
                    RichText::new(format!("{cpu_t} / {gpu_t}"))
                        .size(20.0)
                        .strong()
                        .color(ACCENT),
                );
                muted_label(ui, &format!("{} diagnostic(s) recorded", app.diagnostics.len()));
            } else {
                ui.label(RichText::new("Not Polled").size(20.0).strong());
                if ui.button("Poll Telemetry").clicked() {
                    app.trigger_refresh_telemetry();
                }
            }
        });
    });

    ui.add_space(10.0);

    // Hardware quick snapshot
    if let Some(ref inv) = app.inventory {
        ui.columns(4, |cols| {
            card_frame().show(&mut cols[0], |ui| {
                muted_label(ui, "PROCESSOR");
                ui.label(
                    RichText::new(
                        inv.cpu
                            .brand
                            .as_deref()
                            .or(inv.cpu.vendor.as_deref())
                            .unwrap_or("Unknown CPU"),
                    )
                    .strong(),
                );
                muted_label(
                    ui,
                    &format!(
                        "{}C / {}T · Base {} MHz",
                        inv.cpu.physical_cores.unwrap_or(0),
                        inv.cpu.logical_threads.unwrap_or(0),
                        inv.cpu.base_clock_mhz.unwrap_or(0)
                    ),
                );
            });

            card_frame().show(&mut cols[1], |ui| {
                muted_label(ui, "GRAPHICS & DISPLAYS");
                ui.label(
                    RichText::new(
                        inv.gpus
                            .first()
                            .map(|g| g.name.as_str())
                            .unwrap_or("No GPU"),
                    )
                    .strong(),
                );
                muted_label(
                    ui,
                    &format!(
                        "{} GPU(s) · {} Display(s)",
                        inv.gpus.len(),
                        inv.displays.len()
                    ),
                );
            });

            card_frame().show(&mut cols[2], |ui| {
                muted_label(ui, "MEMORY & STORAGE");
                ui.label(
                    RichText::new(format!(
                        "{:.1} GB RAM · {} Disk(s)",
                        inv.memory.total_physical_mb.unwrap_or(0) as f64 / 1024.0,
                        inv.storage.len()
                    ))
                    .strong(),
                );
                muted_label(
                    ui,
                    &format!(
                        "{}/{} DIMM slots populated",
                        inv.memory.populated_slots,
                        inv.memory.total_slots.unwrap_or(0)
                    ),
                );
            });

            card_frame().show(&mut cols[3], |ui| {
                muted_label(ui, "BATTERY STATUS");
                if inv.battery.present {
                    ui.label(
                        RichText::new(format!(
                            "{}% · {}",
                            inv.battery.charge_percent.unwrap_or(0),
                            inv.battery.charging_state.as_deref().unwrap_or("Present")
                        ))
                        .strong(),
                    );
                    muted_label(
                        ui,
                        &format!(
                            "Health: {}",
                            inv.battery
                                .health_percent
                                .map(|h| format!("{h:.1}%"))
                                .unwrap_or_else(|| "Run Battery Diag".into())
                        ),
                    );
                } else {
                    ui.label(RichText::new("No Battery (Desktop / AC)").strong());
                    muted_label(ui, "Not applicable on desktop hardware.");
                }
            });
        });
    }

    ui.add_space(10.0);

    // Recent sessions table
    card_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            section_heading(ui, "Recent Inspection Sessions");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("View All History").clicked() {
                    app.route = NavRoute::History;
                }
            });
        });
        ui.add_space(6.0);
        if app.sessions.is_empty() {
            muted_label(ui, "No saved inspection sessions in local SQLite yet.");
        } else {
            egui::Grid::new("dash_sessions_grid")
                .num_columns(5)
                .striped(true)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    ui.strong("Session ID");
                    ui.strong("Updated");
                    ui.strong("Profile");
                    ui.strong("Status");
                    ui.strong("Action");
                    ui.end_row();
                    for s in app.sessions.iter().take(5).cloned().collect::<Vec<_>>() {
                        ui.monospace(&s.id[..8.min(s.id.len())]);
                        ui.label(s.updated_at.format("%Y-%m-%d %H:%M").to_string());
                        ui.label(format!("{:?}", s.profile));
                        let scol = match s.status {
                            SessionStatus::Completed => PASS_COLOR,
                            SessionStatus::Interrupted => WARN_COLOR,
                            _ => ACCENT,
                        };
                        badge(ui, &format!("{:?}", s.status), scol);
                        if ui.button("Open").clicked() {
                            app.trigger_open_session(s.id.clone());
                        }
                        ui.end_row();
                    }
                });
        }
    });
}

pub fn render_new_inspection(ui: &mut egui::Ui, app: &mut NativeAppState) {
    card_frame().show(ui, |ui| {
        section_heading(ui, "Start New Hardware Inspection Session");
        muted_label(
            ui,
            "Select an inspection profile and optionally record seller-advertised specifications to flag discrepancies.",
        );
        ui.add_space(10.0);

        egui::Grid::new("new_sess_form")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                ui.label("Inspection Profile");
                egui::ComboBox::from_id_salt("new_profile_combo")
                    .selected_text(format!("{:?}", app.new_profile))
                    .show_ui(ui, |ui| {
                        for p in [
                            InspectionProfile::QuickCheck,
                            InspectionProfile::StandardInspection,
                            InspectionProfile::FullDiagnostic,
                            InspectionProfile::ExtendedStressTest,
                            InspectionProfile::CustomTest,
                        ] {
                            ui.selectable_value(&mut app.new_profile, p, format!("{p:?}"));
                        }
                    });
                ui.end_row();

                ui.label("Shop / Business Name");
                ui.text_edit_singleline(&mut app.new_shop);
                ui.end_row();

                ui.label("Inspector / Technician Name");
                ui.text_edit_singleline(&mut app.new_inspector);
                ui.end_row();

                ui.label("Customer / Buyer Name");
                ui.text_edit_singleline(&mut app.new_customer);
                ui.end_row();

                ui.label("Advertised Model (Optional)");
                ui.text_edit_singleline(&mut app.adv_model);
                ui.end_row();

                ui.label("Advertised CPU (Optional)");
                ui.text_edit_singleline(&mut app.adv_cpu);
                ui.end_row();

                ui.label("Advertised RAM GB (Optional)");
                ui.text_edit_singleline(&mut app.adv_ram_gb);
                ui.end_row();

                ui.label("Advertised Storage GB (Optional)");
                ui.text_edit_singleline(&mut app.adv_storage_gb);
                ui.end_row();

                ui.label("Advertised GPU (Optional)");
                ui.text_edit_singleline(&mut app.adv_gpu);
                ui.end_row();
            });

        ui.add_space(10.0);
        if ui
            .button(RichText::new("Create & Start Inspection Session").strong())
            .clicked()
        {
            let has_adv = !app.adv_model.trim().is_empty()
                || !app.adv_cpu.trim().is_empty()
                || !app.adv_ram_gb.trim().is_empty()
                || !app.adv_storage_gb.trim().is_empty()
                || !app.adv_gpu.trim().is_empty();
            let advertised_spec = has_adv.then(|| AdvertisedSpec {
                expected_model: opt_trim(&app.adv_model),
                expected_cpu: opt_trim(&app.adv_cpu),
                expected_ram_gb: app.adv_ram_gb.trim().parse::<u64>().ok(),
                expected_storage_gb: app.adv_storage_gb.trim().parse::<u64>().ok(),
                expected_gpu: opt_trim(&app.adv_gpu),
            });
            app.trigger_start_session(CreateSessionRequest {
                profile: app.new_profile,
                shop_name: opt_trim(&app.new_shop),
                inspector_name: opt_trim(&app.new_inspector),
                customer_name: opt_trim(&app.new_customer),
                advertised_spec,
            });
        }
    });

    ui.add_space(10.0);

    card_frame().show(ui, |ui| {
        section_heading(ui, &format!("21-Step Inspection Workflow ({} Steps)", app.steps.len()));
        ui.add_space(6.0);
        egui::Grid::new("workflow_steps_grid")
            .num_columns(4)
            .striped(true)
            .spacing([12.0, 5.0])
            .show(ui, |ui| {
                ui.strong("#");
                ui.strong("Title");
                ui.strong("Description");
                ui.strong("Phase");
                ui.end_row();
                for st in &app.steps {
                    ui.label(st.step_number.to_string());
                    ui.label(st.title);
                    ui.label(st.description);
                    ui.label(format!("Phase {}", st.implemented_phase));
                    ui.end_row();
                }
            });
    });
}

pub fn render_hardware_overview(ui: &mut egui::Ui, app: &mut NativeAppState) {
    ui.horizontal(|ui| {
        section_heading(ui, "Normalized Hardware & System Inventory");
        if ui.button("Refresh Hardware Scan").clicked() {
            app.trigger_discovery();
        }
    });
    ui.add_space(8.0);

    let Some(inv) = app.inventory.clone() else {
        card_frame().show(ui, |ui| {
            muted_label(ui, "No hardware inventory captured yet. Click Refresh Hardware Scan.");
        });
        return;
    };

    card_frame().show(ui, |ui| {
        section_heading(ui, "System, Motherboard & BIOS");
        egui::Grid::new("hw_sys_grid")
            .num_columns(2)
            .striped(true)
            .spacing([16.0, 4.0])
            .show(ui, |ui| {
                kv_row(ui, "Manufacturer / Model", &format!("{} / {}", inv.system.manufacturer.as_deref().unwrap_or("N/A"), inv.system.model.as_deref().unwrap_or("N/A")));
                kv_row(ui, "Chassis / Serial", &format!("{} / {}", inv.system.chassis_type.as_deref().unwrap_or("N/A"), inv.system.serial_number.as_deref().unwrap_or("N/A")));
                kv_row(ui, "Motherboard", &format!("{} {}", inv.motherboard.manufacturer.as_deref().unwrap_or("N/A"), inv.motherboard.product.as_deref().unwrap_or("")));
                kv_row(ui, "BIOS / Mode", &format!("{} ({}) · {:?}", inv.bios.vendor.as_deref().unwrap_or("N/A"), inv.bios.version.as_deref().unwrap_or("N/A"), inv.bios.firmware_mode));
                kv_row(ui, "Windows OS", &format!("{} {} (Build {}) · {}", inv.platform.os_name, inv.platform.os_version, inv.platform.os_build.as_deref().unwrap_or("N/A"), inv.platform.architecture));
            });
    });

    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        section_heading(ui, "Processor & Memory");
        egui::Grid::new("hw_cpu_mem_grid")
            .num_columns(2)
            .striped(true)
            .spacing([16.0, 4.0])
            .show(ui, |ui| {
                kv_row(ui, "CPU", inv.cpu.brand.as_deref().unwrap_or("Unknown"));
                kv_row(ui, "Cores / Threads / Clock", &format!("{} / {} · Base {} MHz", inv.cpu.physical_cores.unwrap_or(0), inv.cpu.logical_threads.unwrap_or(0), inv.cpu.base_clock_mhz.unwrap_or(0)));
                kv_row(ui, "Virtualization (VMX/SVM)", &format!("Supported={:?} · FirmwareEnabled={:?}", inv.cpu.virtualization_supported, inv.cpu.virtualization_enabled_in_firmware));
                kv_row(ui, "Total RAM / Channel", &format!("{} MB · {} ({}/{} slots)", inv.memory.total_physical_mb.unwrap_or(0), inv.memory.channel_mode_hint.as_deref().unwrap_or("Unknown"), inv.memory.populated_slots, inv.memory.total_slots.unwrap_or(0)));
            });
        if !inv.memory.modules.is_empty() {
            ui.add_space(6.0);
            for (idx, m) in inv.memory.modules.iter().enumerate() {
                muted_label(
                    ui,
                    &format!(
                        "DIMM #{idx}: {} · {} MB · {} @ {} MT/s · {}",
                        m.slot_locator.as_deref().unwrap_or("Slot?"),
                        m.capacity_mb.unwrap_or(0),
                        m.memory_type.as_deref().unwrap_or("RAM"),
                        m.configured_speed_mts.unwrap_or(0),
                        m.manufacturer.as_deref().unwrap_or("Unknown")
                    ),
                );
            }
        }
    });

    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        section_heading(ui, &format!("GPUs ({}) & Displays ({})", inv.gpus.len(), inv.displays.len()));
        for g in &inv.gpus {
            ui.label(format!(
                "• {} [{} / {:?}] · Dedicated VRAM: {} MB · Driver: {}",
                g.name,
                g.vendor,
                g.kind,
                g.dedicated_vram_mb.unwrap_or(0),
                g.driver_version.as_deref().unwrap_or("N/A")
            ));
        }
        for d in &inv.displays {
            muted_label(
                ui,
                &format!(
                    "  Display: {} · {}x{} @ {} Hz · Primary={}",
                    d.name,
                    d.width_px.unwrap_or(0),
                    d.height_px.unwrap_or(0),
                    d.refresh_rate_hz.unwrap_or(0),
                    d.is_primary
                ),
            );
        }
    });

    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        section_heading(ui, &format!("Storage ({}) & PnP Drivers ({} total, {} errors)", inv.storage.len(), inv.drivers.total_pnp_devices, inv.drivers.problem_devices.len()));
        for s in &inv.storage {
            ui.label(format!(
                "• {} ({}) · {:.1} GB · Removable={}",
                s.model,
                s.interface_type.as_deref().unwrap_or("Unknown"),
                s.capacity_bytes.unwrap_or(0) as f64 / 1_000_000_000.0,
                s.is_removable
            ));
        }
        for p in &inv.drivers.problem_devices {
            ui.label(
                RichText::new(format!(
                    "  PnP Error CM_PROB_{}: {} ({})",
                    p.problem_code, p.name, p.pnp_device_id
                ))
                .color(WARN_COLOR),
            );
        }
    });
}

pub fn render_diagnostics(ui: &mut egui::Ui, ctx: &egui::Context, app: &mut NativeAppState) {
    ui.horizontal_wrapped(|ui| {
        for (tab, label) in [
            (DiagTab::Core, "Automated Core"),
            (DiagTab::Display, "Display & Pixels"),
            (DiagTab::Input, "Keyboard / Mouse / Touchpad"),
            (DiagTab::AudioCam, "Audio / Mic / Webcam"),
            (DiagTab::PortsNet, "USB / Ports / Network / BT"),
        ] {
            let selected = app.diag_tab == tab;
            if ui.selectable_label(selected, RichText::new(label).strong()).clicked() {
                app.diag_tab = tab;
            }
        }
    });
    ui.separator();

    match app.diag_tab {
        DiagTab::Core => render_core_diagnostics_tab(ui, app),
        DiagTab::Display => views_interactive::render_display_tab(ui, ctx, app),
        DiagTab::Input => views_interactive::render_input_tab(ui, ctx, app),
        DiagTab::AudioCam => views_interactive::render_audio_cam_tab(ui, app),
        DiagTab::PortsNet => views_interactive::render_ports_net_tab(ui, app),
    }

    ui.add_space(10.0);
    views_advanced::render_outcomes_table(ui, &app.diagnostics);
}

fn render_core_diagnostics_tab(ui: &mut egui::Ui, app: &mut NativeAppState) {
    card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            section_heading(ui, "Core Automated Diagnostics");
            ui.checkbox(
                &mut app.elevated_smart,
                "Use Elevated UAC Probe for Storage SMART",
            );
            if ui.button("Run All Core Tests").clicked() {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                let sid = app.active_session_id();
                let mods = app.modules.clone();
                let elev = app.elevated_smart;
                app.busy_label = Some("Running all core diagnostic modules...".into());
                app.spawn_task(None, async move {
                    for m in mods {
                        match facade
                            .run_diagnostic_module(sid.as_deref(), &m.id, elev)
                            .await
                        {
                            Ok(out) => {
                                let _ = tx.send(BackendMsg::DiagnosticOutcome(out));
                            }
                            Err(e) => {
                                let _ = tx.send(BackendMsg::Error(e.to_string()));
                            }
                        }
                    }
                    if let Ok(sc) = facade.compute_session_scores(sid.as_deref()).await {
                        let _ = tx.send(BackendMsg::Scores(sc));
                    }
                });
            }
            if ui.button("Cancel Active").clicked() {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                app.spawn_task(None, async move {
                    let _ = facade.cancel_active_diagnostic().await;
                    let _ = tx.send(BackendMsg::StatusInfo("Cancellation requested.".into()));
                });
            }
            if ui.button("Poll Telemetry").clicked() {
                app.trigger_refresh_telemetry();
            }
        });
    });

    ui.add_space(8.0);
    for m in app.modules.clone() {
        let latest = app.diagnostics.iter().find(|d| d.module_id == m.id).cloned();
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&m.title).strong().size(14.0));
                        if m.requires_admin {
                            badge(ui, "UAC OPTIONAL/ADMIN", WARN_COLOR);
                        }
                        if let Some(ref out) = latest {
                            badge(ui, &format!("{:?}", out.status), status_color(out.status));
                        } else {
                            badge(ui, "NOT_TESTED", TEXT_SECONDARY);
                        }
                    });
                    muted_label(ui, &m.purpose);
                    if let Some(ref out) = latest {
                        ui.label(RichText::new(&out.summary).color(TEXT_PRIMARY).size(12.5));
                    }
                    for lim in &m.limitations {
                        ui.label(RichText::new(format!("Caveat: {lim}")).size(11.0).color(TEXT_SECONDARY));
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Run Module").clicked() {
                        let facade = Arc::clone(&app.facade);
                        let tx = app.tx.clone();
                        let sid = app.active_session_id();
                        let mod_id = m.id.clone();
                        let elev = app.elevated_smart;
                        app.busy_label = Some(format!("Running {}...", m.title));
                        app.spawn_task(None, async move {
                            match facade
                                .run_diagnostic_module(sid.as_deref(), &mod_id, elev)
                                .await
                            {
                                Ok(out) => {
                                    let _ = tx.send(BackendMsg::DiagnosticOutcome(out));
                                    if let Ok(sc) =
                                        facade.compute_session_scores(sid.as_deref()).await
                                    {
                                        let _ = tx.send(BackendMsg::Scores(sc));
                                    }
                                }
                                Err(e) => {
                                    let _ = tx.send(BackendMsg::Error(e.to_string()));
                                }
                            }
                        });
                    }
                });
            });
        });
        ui.add_space(6.0);
    }
}

pub fn kv_row(ui: &mut egui::Ui, key: &str, value: &str) {
    ui.label(RichText::new(key).color(TEXT_SECONDARY));
    ui.label(value);
    ui.end_row();
}

pub fn opt_trim(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}
