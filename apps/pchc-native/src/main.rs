#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod state;
mod theme;
mod views_advanced;
mod views_core;
mod views_interactive;
mod wizard;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use eframe::egui::{self, RichText};
use pchc_app_core::{AppFacade, logging::init_logging};
use pchc_platform_windows::{WindowsDiscoveryHal, read_storage_smart_sync};
use pchc_storage::SqliteStore;

use crate::state::{AppMode, NativeAppState, NavRoute};
use crate::theme::{
    ACCENT, BG_SIDEBAR, FAIL_COLOR, PASS_COLOR, TEXT_PRIMARY, TEXT_SECONDARY, WARN_COLOR,
    animated_nav_item, apply_dark_theme, badge, banner_frame, install_modern_fonts,
};

struct PchcNativeApp {
    state: NativeAppState,
    _log_guard: tracing_appender::non_blocking::WorkerGuard,
}

impl eframe::App for PchcNativeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.state.poll_messages();

        // Sidebar: Guided Progress Stepper during linear wizard, full animated menu after completion
        egui::Panel::left("pchc_sidebar")
            .default_size(260.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(BG_SIDEBAR).inner_margin(16.0))
            .show(ui, |ui| {
                let title = self
                    .state
                    .runtime
                    .as_ref()
                    .map(|r| r.identity.product_name.as_str())
                    .unwrap_or("PC Health & Refurb Inspector");
                ui.label(RichText::new(title).size(16.0).strong().color(TEXT_PRIMARY));
                let ver = self
                    .state
                    .runtime
                    .as_ref()
                    .map(|r| r.identity.version.as_str())
                    .unwrap_or("0.1.0");
                ui.label(
                    RichText::new(format!("v{ver} · Standalone Native"))
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(10.0);

                match self.state.mode {
                    AppMode::GuidedWizard => {
                        wizard::render_wizard_sidebar(ui, &self.state);
                        if self.state.unlocked_free_mode {
                            ui.add_space(12.0);
                            if ui.button("Switch to Free Explorer Menu").clicked() {
                                self.state.mode = AppMode::FreeExplorer;
                            }
                        }
                    }
                    AppMode::FreeExplorer => {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            for r in NavRoute::ALL {
                                let selected = self.state.route == r;
                                if animated_nav_item(ui, r.label(), r.label(), selected).clicked() {
                                    self.state.route = r;
                                }
                            }
                            ui.add_space(14.0);
                            ui.separator();
                            ui.add_space(8.0);
                            if ui.button("Start Fresh Inspection (Reset)").clicked() {
                                self.state.restart_wizard_from_scratch();
                            }
                            if ui.button("Resume Guided Wizard").clicked() {
                                self.state.mode = AppMode::GuidedWizard;
                            }
                        });
                    }
                }
            });

        // Top Bar
        egui::Panel::top("pchc_topbar")
            .default_size(52.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_SIDEBAR)
                    .inner_margin(egui::Margin::symmetric(20, 12)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let top_title = match self.state.mode {
                        AppMode::GuidedWizard => "Guided Hardware Inspection",
                        AppMode::FreeExplorer => self.state.route.label(),
                    };
                    ui.label(RichText::new(top_title).size(17.5).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let elevated = self
                            .state
                            .inventory
                            .as_ref()
                            .is_some_and(|i| i.platform.is_elevated);
                        badge(
                            ui,
                            if elevated { "ADMIN" } else { "STANDARD USER" },
                            if elevated { WARN_COLOR } else { TEXT_SECONDARY },
                        );
                        badge(ui, "STANDALONE OFFLINE", PASS_COLOR);
                        if let Some(ref active) = self.state.active_session {
                            badge(
                                ui,
                                &format!(
                                    "Session {}",
                                    &active.session.id[..8.min(active.session.id.len())]
                                ),
                                ACCENT,
                            );
                        }
                        if let Some(ref busy) = self.state.busy_label {
                            ui.spinner();
                            ui.label(RichText::new(busy).color(ACCENT).size(12.5));
                        }
                    });
                });
            });

        // Main Workspace
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(crate::theme::BG_CANVAS)
                    .inner_margin(egui::Margin::same(22)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if let Some(err) = self.state.error_msg.clone() {
                        banner_frame(FAIL_COLOR).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("Error: {err}")).color(FAIL_COLOR));
                                if ui.button("Dismiss").clicked() {
                                    self.state.error_msg = None;
                                }
                            });
                        });
                        ui.add_space(8.0);
                    }

                    if let Some(info) = self.state.status_msg.clone() {
                        banner_frame(PASS_COLOR).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&info).color(PASS_COLOR));
                                if ui.button("Dismiss").clicked() {
                                    self.state.status_msg = None;
                                }
                            });
                        });
                        ui.add_space(8.0);
                    }

                    match self.state.mode {
                        AppMode::GuidedWizard => {
                            wizard::render_wizard_main(ui, &ctx, &mut self.state);
                        }
                        AppMode::FreeExplorer => match self.state.route {
                            NavRoute::Dashboard => {
                                views_core::render_dashboard(ui, &mut self.state);
                            }
                            NavRoute::NewInspection => {
                                views_core::render_new_inspection(ui, &mut self.state);
                            }
                            NavRoute::HardwareOverview => {
                                views_core::render_hardware_overview(ui, &mut self.state);
                            }
                            NavRoute::Diagnostics => {
                                views_core::render_diagnostics(ui, &ctx, &mut self.state);
                            }
                            NavRoute::StressTesting => {
                                views_advanced::render_stress_and_benchmarking(
                                    ui,
                                    &ctx,
                                    &mut self.state,
                                    false,
                                );
                            }
                            NavRoute::Benchmarking => {
                                views_advanced::render_stress_and_benchmarking(
                                    ui,
                                    &ctx,
                                    &mut self.state,
                                    true,
                                );
                            }
                            NavRoute::PhysicalInspection => {
                                views_advanced::render_physical_inspection(ui, &mut self.state);
                            }
                            NavRoute::HardwareHistory => {
                                views_advanced::render_hardware_history(ui, &mut self.state);
                            }
                            NavRoute::Reports => views_advanced::render_reports(ui, &mut self.state),
                            NavRoute::History => views_advanced::render_history(ui, &mut self.state),
                            NavRoute::Settings => {
                                views_advanced::render_settings(ui, &mut self.state);
                            }
                            NavRoute::About => views_advanced::render_about(ui, &self.state),
                        },
                    }
                });
            });

        // Keep animations & background progress smooth
        if self.state.busy_label.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
    }
}

fn resolve_portable_data_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        let portable_dir = exe_dir.join("pchc_data");
        if std::fs::create_dir_all(&portable_dir).is_ok() {
            let probe = portable_dir.join(".write_probe");
            if std::fs::write(&probe, b"ok").is_ok() {
                let _ = std::fs::remove_file(&probe);
                return portable_dir;
            }
        }
    }
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let fallback = PathBuf::from(local_app_data).join("PCHealthCheck");
        if std::fs::create_dir_all(&fallback).is_ok() {
            return fallback;
        }
    }
    PathBuf::from("./pchc_data")
}

fn maybe_run_elevated_smart_probe() -> Option<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.iter().any(|a| a == "--elevated-smart-probe") {
        return None;
    }
    let mut out_path: Option<PathBuf> = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--out" {
            out_path = iter.next().map(PathBuf::from);
        }
    }
    let Some(dest) = out_path else {
        return Some(ExitCode::from(2));
    };
    let smart = read_storage_smart_sync();
    match serde_json::to_string_pretty(&smart) {
        Ok(json) => {
            if std::fs::write(&dest, json).is_err() {
                return Some(ExitCode::from(1));
            }
            Some(ExitCode::SUCCESS)
        }
        Err(_) => Some(ExitCode::from(1)),
    }
}

fn main() -> ExitCode {
    if let Some(code) = maybe_run_elevated_smart_probe() {
        return code;
    }

    let data_dir = resolve_portable_data_dir();
    let logs_dir = data_dir.join("logs");
    let db_path = data_dir.join("pchc.sqlite3");

    let Ok(log_guard) = init_logging(&logs_dir) else {
        return ExitCode::from(1);
    };
    let Ok(store) = SqliteStore::open(&db_path) else {
        return ExitCode::from(1);
    };
    let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    else {
        return ExitCode::from(1);
    };
    let rt = Arc::new(rt);

    let hal = Arc::new(WindowsDiscoveryHal::new());
    let Ok(facade) = AppFacade::initialize(
        hal.clone(),
        hal.clone(),
        hal.clone(),
        hal,
        store,
        data_dir,
        logs_dir,
    ) else {
        return ExitCode::from(1);
    };
    let facade = Arc::new(facade);

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("PC Health & Refurb Inspector")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([1080.0, 700.0]),
        ..Default::default()
    };

    let run_res = eframe::run_native(
        "PC Health & Refurb Inspector",
        native_options,
        Box::new(move |cc| {
            install_modern_fonts(&cc.egui_ctx);
            apply_dark_theme(&cc.egui_ctx);
            Ok(Box::new(PchcNativeApp {
                state: NativeAppState::new(Arc::clone(&facade), Arc::clone(&rt)),
                _log_guard: log_guard,
            }))
        }),
    );

    if run_res.is_err() {
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_nav_covers_all_12_sections() {
        assert_eq!(NavRoute::ALL.len(), 12);
        assert_eq!(NavRoute::Dashboard.label(), "Dashboard");
        assert_eq!(NavRoute::About.label(), "About");
        assert_eq!(wizard::WIZARD_STEPS.len(), 15);
    }
}
