use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, Stroke, Vec2};
use pchc_core::{CreateSessionRequest, InspectionProfile, SessionStatus, TestStatus};

use crate::state::{AppMode, NativeAppState, NavRoute};
use crate::theme::{
    ACCENT, BG_SIDEBAR, PASS_COLOR, TEXT_PRIMARY, TEXT_SECONDARY, WARN_COLOR,
    animated_progress_bar, badge, banner_frame, card_frame, muted_label, primary_button,
    section_heading, status_color,
};
use crate::views_advanced::{render_hardware_history, render_physical_inspection, render_reports};
use crate::views_core::opt_trim;
use crate::views_interactive::{
    render_audio_cam_tab, render_display_tab, render_input_tab, render_ports_net_tab,
};

#[derive(Debug, Clone, Copy)]
pub struct WizardStepDef {
    pub title: &'static str,
    pub subtitle: &'static str,
    pub auto_module_id: Option<&'static str>,
}

pub const WIZARD_STEPS: [WizardStepDef; 14] = [
    WizardStepDef {
        title: "1. System Overview & Session",
        subtitle: "Verify initial hardware discovery & start guided session",
        auto_module_id: None,
    },
    WizardStepDef {
        title: "2. CPU Diagnostics",
        subtitle: "Automatic compute throughput, clocks & throttling check",
        auto_module_id: Some("cpu_diagnostics"),
    },
    WizardStepDef {
        title: "3. GPU & VRAM Check",
        subtitle: "Automatic GPU telemetry, compute shader & VRAM test",
        auto_module_id: Some("gpu_diagnostics"),
    },
    WizardStepDef {
        title: "4. RAM Bandwidth & Pattern",
        subtitle: "Automatic user-mode memory throughput & integrity check",
        auto_module_id: Some("ram_diagnostics"),
    },
    WizardStepDef {
        title: "5. Storage SMART & Bench",
        subtitle: "Automatic disk health attributes & non-destructive bench",
        auto_module_id: Some("storage_diagnostics"),
    },
    WizardStepDef {
        title: "6. Battery & Charger",
        subtitle: "Automatic battery IOCTL wear & AC adapter analysis",
        auto_module_id: Some("battery_diagnostics"),
    },
    WizardStepDef {
        title: "7. Thermal & Cooling",
        subtitle: "Automatic multi-sensor sampling & 6-state cooling check",
        auto_module_id: Some("thermal_cooling_diagnostics"),
    },
    WizardStepDef {
        title: "8. Display & Dead Pixels",
        subtitle: "Interactive fullscreen pixel check with Hold-to-Hide menu",
        auto_module_id: None,
    },
    WizardStepDef {
        title: "9. Keyboard, Mouse & Touchpad",
        subtitle: "Interactive key-press rollover, clicks & touchpad check",
        auto_module_id: None,
    },
    WizardStepDef {
        title: "10. Audio, Mic & Webcam",
        subtitle: "Speaker channels, consent-gated mic & camera detection",
        auto_module_id: None,
    },
    WizardStepDef {
        title: "11. USB Ports & Network",
        subtitle: "Guided port check, safe USB drive verify, Wi-Fi & BT",
        auto_module_id: None,
    },
    WizardStepDef {
        title: "12. Firmware, Security & OS Logs",
        subtitle: "Automatic UEFI, TPM, Defender & Event Log triage",
        auto_module_id: None,
    },
    WizardStepDef {
        title: "13. Physical Condition & History",
        subtitle: "17-item visual defect checklist & refurbishment notes",
        auto_module_id: None,
    },
    WizardStepDef {
        title: "14. Final Score & Export",
        subtitle: "Review 8 health indices, export PDF/HTML & unlock free mode",
        auto_module_id: None,
    },
];

pub fn render_wizard_sidebar(ui: &mut egui::Ui, app: &NativeAppState) {
    let total = WIZARD_STEPS.len();
    let pct = (app.wizard_step as f32 + 1.0) / total as f32;
    ui.label(RichText::new("Guided Linear Flow").size(12.5).strong().color(ACCENT));
    animated_progress_bar(
        ui,
        "wizard_sidebar_prog",
        pct,
        &format!("Step {} of {}", app.wizard_step + 1, total),
    );
    ui.add_space(10.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        for (idx, step) in WIZARD_STEPS.iter().enumerate() {
            let is_active = idx == app.wizard_step;
            let is_done = idx < app.wizard_step;
            let bg = if is_active {
                Color32::from_rgba_unmultiplied(56, 189, 248, 34)
            } else if is_done {
                Color32::from_rgba_unmultiplied(16, 185, 129, 18)
            } else {
                BG_SIDEBAR
            };
            let border = if is_active {
                Color32::from_rgba_unmultiplied(56, 189, 248, 130)
            } else {
                Color32::TRANSPARENT
            };

            egui::Frame::new()
                .fill(bg)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let prefix = if is_done {
                        "[OK]"
                    } else if is_active {
                        "[>>]"
                    } else {
                        "[  ]"
                    };
                    let col = if is_done {
                        PASS_COLOR
                    } else if is_active {
                        ACCENT
                    } else {
                        TEXT_SECONDARY
                    };
                    ui.label(
                        RichText::new(format!("{prefix} {}", step.title))
                            .font(FontId::proportional(12.5))
                            .color(col),
                    );
                });
        }
    });
}

pub fn render_wizard_main(ui: &mut egui::Ui, ctx: &egui::Context, app: &mut NativeAppState) {
    let step_idx = app.wizard_step.min(WIZARD_STEPS.len() - 1);
    let step_def = WIZARD_STEPS[step_idx];

    // Trigger automated step execution once upon entering that step
    if app.wizard_auto_triggered_step != Some(step_idx) {
        app.wizard_auto_triggered_step = Some(step_idx);
        if let Some(mod_id) = step_def.auto_module_id {
            app.trigger_module(mod_id, step_def.title, app.elevated_smart);
        } else if step_idx == 11 {
            app.trigger_system_audits();
        } else if step_idx == 13 {
            app.trigger_refresh_scores();
        }
    }

    // Header Banner for current step
    card_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(step_def.title)
                        .size(21.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                muted_label(ui, step_def.subtitle);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if app.busy_label.is_some() {
                    badge(ui, "RUNNING AUTOMATICALLY...", ACCENT);
                } else if step_def.auto_module_id.is_some() || step_idx == 11 {
                    badge(ui, "AUTOMATED STEP", PASS_COLOR);
                } else {
                    badge(ui, "USER GUIDED STEP", WARN_COLOR);
                }
            });
        });
    });

    ui.add_space(12.0);

    // Step Content
    match step_idx {
        0 => render_step_welcome(ui, app),
        1..=6 => render_step_auto_diagnostic(ui, app, step_def),
        7 => render_display_tab(ui, ctx, app),
        8 => render_input_tab(ui, ctx, app),
        9 => render_audio_cam_tab(ui, app),
        10 => render_ports_net_tab(ui, app),
        11 => render_step_system_audits(ui, app),
        12 => render_physical_inspection(ui, app),
        13 => render_step_final_export(ui, app),
        _ => {}
    }

    ui.add_space(16.0);

    // Linear Navigation Footer Bar
    if step_idx > 0 {
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(step_idx > 1, egui::Button::new("<- Previous Step").min_size(Vec2::new(130.0, 36.0)))
                    .clicked()
                {
                    app.wizard_step = step_idx.saturating_sub(1);
                    app.wizard_auto_triggered_step = Some(app.wizard_step); // Do not auto re-run going back
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if step_idx + 1 < WIZARD_STEPS.len() {
                        let busy = app.busy_label.is_some();
                        if ui
                            .add_enabled(
                                !busy,
                                egui::Button::new(
                                    RichText::new("Continue to Next Step ->")
                                        .color(Color32::from_rgb(7, 17, 29))
                                        .strong(),
                                )
                                .fill(ACCENT)
                                .min_size(Vec2::new(200.0, 38.0)),
                            )
                            .clicked()
                        {
                            advance_wizard(app, step_idx + 1);
                        }
                    } else if primary_button(ui, "Finish & Unlock Free Explorer Menu").clicked() {
                        complete_wizard_and_unlock(app);
                    }
                });
            });
        });
    }
}

fn render_step_welcome(ui: &mut egui::Ui, app: &mut NativeAppState) {
    if let Some(ref rt) = app.runtime
        && rt.recovered_interrupted_sessions > 0
    {
        banner_frame(WARN_COLOR).show(ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "Crash Recovery Notice: {} prior interrupted session(s) preserved in SQLite WAL.",
                    rt.recovered_interrupted_sessions
                ))
                .color(WARN_COLOR),
            );
        });
        ui.add_space(8.0);
    }

    card_frame().show(ui, |ui| {
        section_heading(ui, "Detected Machine Summary");
        if let Some(ref inv) = app.inventory {
            ui.label(format!(
                "Device: {} {} · CPU: {}",
                inv.system.manufacturer.as_deref().unwrap_or("Unknown OEM"),
                inv.system.model.as_deref().unwrap_or("System"),
                inv.cpu.brand.as_deref().unwrap_or("Unknown CPU")
            ));
            muted_label(
                ui,
                &format!(
                    "RAM: {:.1} GB · Storage Drives: {} · GPUs: {} · Battery Present: {}",
                    inv.memory.total_physical_mb.unwrap_or(0) as f64 / 1024.0,
                    inv.storage.len(),
                    inv.gpus.len(),
                    inv.battery.present
                ),
            );
        } else {
            ui.horizontal(|ui| {
                ui.spinner();
                muted_label(ui, "Scanning system hardware automatically...");
            });
        }
    });

    ui.add_space(12.0);
    card_frame().show(ui, |ui| {
        section_heading(ui, "Optional Session Details");
        muted_label(
            ui,
            "All automated hardware checks will run sequentially step-by-step after you start. Once finished, the full manual menu unlocks.",
        );
        ui.add_space(8.0);

        egui::Grid::new("wizard_welcome_grid")
            .num_columns(2)
            .spacing([18.0, 10.0])
            .show(ui, |ui| {
                ui.label("Inspection Profile");
                egui::ComboBox::from_id_salt("wiz_profile")
                    .selected_text(format!("{:?}", app.new_profile))
                    .show_ui(ui, |ui| {
                        for p in [
                            InspectionProfile::QuickCheck,
                            InspectionProfile::StandardInspection,
                            InspectionProfile::FullDiagnostic,
                            InspectionProfile::ExtendedStressTest,
                        ] {
                            ui.selectable_value(&mut app.new_profile, p, format!("{p:?}"));
                        }
                    });
                ui.end_row();
                ui.label("Shop / Business Name");
                ui.text_edit_singleline(&mut app.new_shop);
                ui.end_row();
                ui.label("Technician Name");
                ui.text_edit_singleline(&mut app.new_inspector);
                ui.end_row();
            });

        ui.add_space(12.0);
        if primary_button(ui, "Begin Linear Inspection ->").clicked() {
            app.trigger_start_session(CreateSessionRequest {
                profile: app.new_profile,
                shop_name: opt_trim(&app.new_shop),
                inspector_name: opt_trim(&app.new_inspector),
                customer_name: opt_trim(&app.new_customer),
                advertised_spec: None,
            });
        }
    });
}

fn render_step_auto_diagnostic(
    ui: &mut egui::Ui,
    app: &mut NativeAppState,
    step_def: WizardStepDef,
) {
    let Some(mod_id) = step_def.auto_module_id else {
        return;
    };
    let latest = app
        .diagnostics
        .iter()
        .find(|d| d.module_id == mod_id)
        .cloned();
    let mod_meta = app.modules.iter().find(|m| m.id == mod_id).cloned();

    card_frame().show(ui, |ui| {
        if let Some(ref meta) = mod_meta {
            muted_label(ui, &meta.purpose);
            ui.add_space(8.0);
        }

        if let Some(ref out) = latest {
            ui.horizontal(|ui| {
                section_heading(ui, "Check Outcome");
                badge(ui, &format!("{:?}", out.status), status_color(out.status));
                badge(ui, &format!("{} ms", out.duration_ms), ACCENT);
            });
            ui.add_space(6.0);
            ui.label(RichText::new(&out.summary).size(15.0).color(TEXT_PRIMARY));
            if !out.limitations.is_empty() {
                ui.add_space(6.0);
                for lim in &out.limitations {
                    muted_label(ui, &format!("Note / Caveat: {lim}"));
                }
            }
        } else if app.busy_label.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Running diagnostic check automatically...").color(ACCENT));
            });
        } else {
            muted_label(ui, "No outcome recorded yet.");
        }

        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Re-run This Check").clicked() {
                app.trigger_module(mod_id, step_def.title, app.elevated_smart);
            }
            if mod_id == "storage_diagnostics"
                && ui.button("Retry SMART with Admin UAC Probe").clicked()
            {
                app.elevated_smart = true;
                app.trigger_module(mod_id, step_def.title, true);
            }
            if latest.is_none() && ui.button("Mark Skipped").clicked() {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                let sid = app.active_session_id();
                let mid = mod_id.to_string();
                let cat = mod_meta
                    .as_ref()
                    .map(|m| m.category)
                    .unwrap_or(pchc_core::InspectionCategory::Cpu);
                app.spawn_task(None, async move {
                    if let Ok(out) = facade.record_interactive_outcome(
                        sid.as_deref(),
                        &mid,
                        cat,
                        &mid,
                        TestStatus::Skipped,
                        pchc_core::Severity::Info,
                        pchc_core::ConfidenceLevel::Low,
                        "Skipped by technician during guided inspection".into(),
                        serde_json::json!({}),
                        vec![],
                    ) {
                        let _ = tx.send(crate::state::BackendMsg::DiagnosticOutcome(out));
                    }
                });
            }
        });
    });
}

fn render_step_system_audits(ui: &mut egui::Ui, app: &mut NativeAppState) {
    render_hardware_history(ui, app);
}

fn render_step_final_export(ui: &mut egui::Ui, app: &mut NativeAppState) {
    banner_frame(PASS_COLOR).show(ui, |ui| {
        ui.label(
            RichText::new(
                "All guided inspection steps completed! Review your scores and export reports below, then click 'Finish & Unlock Free Explorer Menu' to inspect or re-test any component manually.",
            )
            .color(PASS_COLOR)
            .strong(),
        );
    });
    ui.add_space(8.0);
    render_reports(ui, app);
}

fn advance_wizard(app: &mut NativeAppState, next_step: usize) {
    if let Some(sid) = app.active_session_id() {
        let facade = Arc::clone(&app.facade);
        let step_num = (next_step as u8 + 1).min(21);
        app.spawn_task(None, async move {
            let _ = facade.update_session_progress(&sid, step_num, SessionStatus::InProgress, None);
        });
    }
    app.wizard_step = next_step.min(WIZARD_STEPS.len() - 1);
    app.wizard_auto_triggered_step = None;
}

fn complete_wizard_and_unlock(app: &mut NativeAppState) {
    if let Some(sid) = app.active_session_id() {
        let facade = Arc::clone(&app.facade);
        app.spawn_task(None, async move {
            let _ = facade.update_session_progress(&sid, 21, SessionStatus::Completed, None);
        });
    }
    app.unlocked_free_mode = true;
    app.mode = AppMode::FreeExplorer;
    app.route = NavRoute::Dashboard;
    app.status_msg = Some(
        "Guided inspection finished. Full manual explorer menu is now unlocked!".into(),
    );
}
