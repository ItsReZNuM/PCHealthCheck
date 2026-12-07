use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};
use pchc_core::{
    DiagnosticOutcome, GenerateReportRequest, InspectionCategory, InspectionProfile,
    PhysicalConditionSeverity, ReportFormat, ScoringWeightsConfig, StressIntensity, StressRunConfig,
    StressTestKind,
};

use crate::state::{BackendMsg, NativeAppState};
use crate::theme::{
    ACCENT, FAIL_COLOR, PASS_COLOR, TEXT_SECONDARY, WARN_COLOR, badge, banner_frame, card_frame,
    muted_label, section_heading, severity_color, status_color,
};
use crate::views_core::opt_trim;

pub fn render_outcomes_table(ui: &mut egui::Ui, diagnostics: &[DiagnosticOutcome]) {
    card_frame().show(ui, |ui| {
        section_heading(ui, &format!("Recorded Diagnostic Outcomes ({})", diagnostics.len()));
        ui.add_space(6.0);
        if diagnostics.is_empty() {
            muted_label(ui, "No diagnostic results recorded for this session yet.");
            return;
        }
        egui::Grid::new("outcomes_grid")
            .num_columns(5)
            .striped(true)
            .spacing([12.0, 5.0])
            .show(ui, |ui| {
                ui.strong("Module");
                ui.strong("Category");
                ui.strong("Status");
                ui.strong("Severity");
                ui.strong("Summary");
                ui.end_row();
                for d in diagnostics {
                    ui.monospace(&d.module_id);
                    ui.label(format!("{:?}", d.category));
                    badge(ui, &format!("{:?}", d.status), status_color(d.status));
                    badge(ui, &format!("{:?}", d.severity), severity_color(d.severity));
                    ui.label(&d.summary);
                    ui.end_row();
                }
            });
    });
}

pub fn render_stress_and_benchmarking(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    app: &mut NativeAppState,
    benchmark_focus: bool,
) {
    // Poll live stress progress cleanly every 350ms while active
    let should_poll = app
        .last_stress_poll
        .map(|t| t.elapsed() >= Duration::from_millis(350))
        .unwrap_or(true);
    if should_poll && (app.stress_progress.as_ref().is_some_and(|p| p.running) || app.busy_label.is_some()) {
        app.last_stress_poll = Some(Instant::now());
        let facade = Arc::clone(&app.facade);
        let tx = app.tx.clone();
        app.spawn_task(None, async move {
            let p = facade.get_stress_progress().await;
            let _ = tx.send(BackendMsg::StressProgress(p));
        });
        ctx.request_repaint_after(Duration::from_millis(250));
    }

    card_frame().show(ui, |ui| {
        section_heading(
            ui,
            if benchmark_focus {
                "Benchmarking & Performance Verification"
            } else {
                "Controlled Stress Testing & Thermal Safety Watchdog"
            },
        );
        muted_label(
            ui,
            "Enforces explicit user consent for heavy loads, mutual-exclusion lock, 500 ms thermal safety cutoff, and sleep-gap exclusion.",
        );
        ui.add_space(8.0);

        egui::Grid::new("stress_cfg_grid")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                ui.label("Workload Type");
                egui::ComboBox::from_id_salt("stress_kind_combo")
                    .selected_text(format!("{:?}", app.stress_kind))
                    .show_ui(ui, |ui| {
                        for k in [
                            StressTestKind::CpuStress,
                            StressTestKind::GpuStress,
                            StressTestKind::RamStress,
                            StressTestKind::ThermalCombinedStress,
                            StressTestKind::StorageBenchmark,
                            StressTestKind::BatteryDischargeMonitor,
                        ] {
                            ui.selectable_value(&mut app.stress_kind, k, format!("{k:?}"));
                        }
                    });
                ui.end_row();

                ui.label("Intensity");
                ui.horizontal(|ui| {
                    for inten in [
                        StressIntensity::Low,
                        StressIntensity::Medium,
                        StressIntensity::High,
                    ] {
                        ui.selectable_value(&mut app.stress_intensity, inten, format!("{inten:?}"));
                    }
                });
                ui.end_row();

                ui.label("Duration (seconds)");
                ui.add(egui::Slider::new(&mut app.stress_duration_secs, 5..=300));
                ui.end_row();

                ui.label("Thermal Safety Cutoff (C)");
                ui.add(egui::Slider::new(&mut app.stress_cutoff_c, 70.0..=105.0));
                ui.end_row();
            });

        ui.checkbox(
            &mut app.stress_gpu_window,
            "Launch native winit + wgpu 3D stress viewport during GPU/Thermal runs",
        );
        ui.checkbox(
            &mut app.stress_consent,
            "I understand this places sustained load on CPU/GPU/thermal subsystems and authorize execution",
        );

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            let is_running = app.stress_progress.as_ref().is_some_and(|p| p.running);
            if ui
                .add_enabled(!is_running, egui::Button::new("Start Stress / Benchmark"))
                .clicked()
            {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                let sid = app.active_session_id();
                let profile = app
                    .active_session
                    .as_ref()
                    .map(|s| s.session.profile)
                    .unwrap_or(InspectionProfile::StandardInspection);
                let cfg = StressRunConfig {
                    kind: app.stress_kind,
                    profile,
                    duration_secs: app.stress_duration_secs,
                    intensity: app.stress_intensity,
                    max_temp_cutoff_c: app.stress_cutoff_c,
                    user_consented: app.stress_consent,
                    launch_visual_gpu_window: app.stress_gpu_window,
                };
                app.busy_label = Some(format!("Running {:?}...", app.stress_kind));
                app.spawn_task(None, async move {
                    match facade.run_stress_or_benchmark(sid.as_deref(), cfg).await {
                        Ok(rec) => {
                            let _ = tx.send(BackendMsg::StressFinished(rec));
                            if let Ok(p) = Ok::<_, ()>(facade.get_stress_progress().await) {
                                let _ = tx.send(BackendMsg::StressProgress(p));
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(BackendMsg::Error(e.to_string()));
                        }
                    }
                });
            }

            if is_running {
                let paused = app.stress_progress.as_ref().is_some_and(|p| p.paused);
                if ui.button(if paused { "Resume" } else { "Pause" }).clicked() {
                    let facade = Arc::clone(&app.facade);
                    let tx = app.tx.clone();
                    app.spawn_task(None, async move {
                        facade.set_stress_paused(!paused).await;
                        let _ = tx.send(BackendMsg::StressProgress(
                            facade.get_stress_progress().await,
                        ));
                    });
                }
                if ui.button(RichText::new("Emergency Stop").color(FAIL_COLOR)).clicked() {
                    let facade = Arc::clone(&app.facade);
                    let tx = app.tx.clone();
                    app.spawn_task(None, async move {
                        let _ = facade.stop_stress_test().await;
                        let _ = tx.send(BackendMsg::StatusInfo("Stress test stop signaled.".into()));
                    });
                }
            }
        });

        if let Some(ref prog) = app.stress_progress {
            ui.add_space(8.0);
            ui.add(egui::ProgressBar::new((prog.progress_pct / 100.0).clamp(0.0, 1.0)).show_percentage());
            ui.label(format!(
                "Elapsed: {:.1}s / {}s · CPU Temp: {:?} C · GPU Temp: {:?} C · Clock: {:?} MHz · {}",
                prog.elapsed_secs,
                prog.total_secs,
                prog.latest_cpu_temp_c,
                prog.latest_gpu_temp_c,
                prog.latest_clock_mhz,
                prog.operations_metric
            ));
            if let Some(ref w) = prog.warning_or_abort {
                ui.label(RichText::new(w).color(WARN_COLOR).strong());
            }
        }
    });

    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        section_heading(ui, &format!("Saved Benchmark & Stress Runs ({})", app.benchmarks.len()));
        for b in &app.benchmarks {
            ui.label(format!(
                "• [{}] {} ({} ms) — {}",
                b.engine_type, b.test_name, b.duration_ms, b.metrics
            ));
            if let Some(ref ab) = b.aborted_reason {
                ui.label(RichText::new(format!("  Aborted: {ab}")).color(WARN_COLOR));
            }
        }
    });
}

pub fn render_physical_inspection(ui: &mut egui::Ui, app: &mut NativeAppState) {
    if app.physical_items.is_empty() {
        let facade = Arc::clone(&app.facade);
        let tx = app.tx.clone();
        let sid = app.active_session_id();
        app.spawn_task(None, async move {
            if let Ok(items) = facade.get_physical_inspection_items(sid.as_deref()) {
                let _ = tx.send(BackendMsg::PhysicalItems(items));
            }
        });
    }

    card_frame().show(ui, |ui| {
        section_heading(ui, "17-Item Physical & Cosmetic Condition Inspection");
        if app.active_session.is_none() {
            banner_frame(WARN_COLOR).show(ui, |ui| {
                ui.label(RichText::new("Start or open an inspection session to persist physical grading and SHA-256 photo evidence.").color(WARN_COLOR));
            });
        }
        ui.add_space(6.0);
        for item in app.physical_items.clone() {
            let mut updated = item.clone();
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&updated.label).strong());
                egui::ComboBox::from_id_salt(format!("phys_{}", updated.item_key))
                    .selected_text(format!("{:?}", updated.severity))
                    .show_ui(ui, |ui| {
                        for sev in [
                            PhysicalConditionSeverity::None,
                            PhysicalConditionSeverity::Minor,
                            PhysicalConditionSeverity::Moderate,
                            PhysicalConditionSeverity::Severe,
                            PhysicalConditionSeverity::Critical,
                            PhysicalConditionSeverity::Skipped,
                        ] {
                            if ui.selectable_value(&mut updated.severity, sev, format!("{sev:?}")).changed() {
                                changed = true;
                            }
                        }
                    });
                if ui.text_edit_singleline(&mut updated.notes).lost_focus() {
                    changed = true;
                }
                if (ui.button("Save").clicked() || changed)
                    && let Some(sid) = app.active_session_id()
                {
                    let facade = Arc::clone(&app.facade);
                    let tx = app.tx.clone();
                    let entry = updated.clone();
                    app.spawn_task(None, async move {
                        match facade.save_physical_inspection_item(&sid, entry) {
                            Ok(list) => {
                                let _ = tx.send(BackendMsg::PhysicalItems(list));
                                if let Ok(sc) = facade.compute_session_scores(Some(&sid)).await {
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
        }
    });

    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        section_heading(ui, "Attach Local Photo Evidence (SHA-256 Vault)");
        ui.horizontal_wrapped(|ui| {
            ui.label("Item Key:");
            ui.text_edit_singleline(&mut app.selected_photo_item);
            ui.label("Local Image Path:");
            ui.text_edit_singleline(&mut app.photo_file_path);
            if ui
                .add_enabled(app.active_session.is_some(), egui::Button::new("Attach Photo"))
                .clicked()
                && let Some(sid) = app.active_session_id()
            {
                let path = PathBuf::from(app.photo_file_path.trim());
                match std::fs::read(&path) {
                    Ok(bytes) => {
                        let fname = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("photo.png")
                            .to_string();
                        let facade = Arc::clone(&app.facade);
                        let tx = app.tx.clone();
                        let key = app.selected_photo_item.clone();
                        app.spawn_task(None, async move {
                            match facade.attach_photo_evidence_from_base64(&sid, &key, &fname, &bytes) {
                                Ok(_) => {
                                    let list = facade.list_session_evidence(&sid).unwrap_or_default();
                                    let _ = tx.send(BackendMsg::EvidenceItems(list));
                                    let _ = tx.send(BackendMsg::StatusInfo("Photo hashed & stored in evidence vault.".into()));
                                }
                                Err(e) => {
                                    let _ = tx.send(BackendMsg::Error(e.to_string()));
                                }
                            }
                        });
                    }
                    Err(e) => {
                        app.error_msg = Some(format!("Cannot read photo file: {e}"));
                    }
                }
            }
        });
        for ev in &app.evidence_items {
            muted_label(
                ui,
                &format!("• [{}] {} (SHA-256: {}...)", ev.related_result_id.as_deref().unwrap_or("-"), ev.file_path, &ev.sha256[..12.min(ev.sha256.len())]),
            );
        }
    });
}

pub fn render_hardware_history(ui: &mut egui::Ui, app: &mut NativeAppState) {
    card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            section_heading(ui, "Firmware, Security, OS Event Logs & Refurbishment History");
            if ui.button("Run System Audits & Correlation").clicked() {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                let sid = app.active_session_id();
                app.busy_label = Some("Inspecting UEFI/Security, Event Logs, and Refurbishment History...".into());
                app.spawn_task(None, async move {
                    if let Ok(fw) = facade.inspect_firmware_and_security().await {
                        let _ = tx.send(BackendMsg::FirmwareReport(fw));
                    }
                    if let Ok(os) = facade.inspect_windows_os_and_logs().await {
                        let _ = tx.send(BackendMsg::OsHealthReport(os));
                    }
                    if let Ok(ex) = facade.inspect_additional_hardware().await {
                        let _ = tx.send(BackendMsg::AdditionalHardware(ex));
                    }
                    if let Ok(findings) = facade.assess_refurbishment_history(sid.as_deref()).await {
                        let _ = tx.send(BackendMsg::RefurbFindings(findings));
                    }
                });
            }
        });
    });

    ui.add_space(8.0);
    ui.columns(2, |cols| {
        card_frame().show(&mut cols[0], |ui| {
            section_heading(ui, "Read-Only Firmware & Security");
            if let Some(ref fw) = app.firmware_report {
                ui.label(format!("Firmware: {} · BIOS: {:?} {:?}", fw.firmware_mode, fw.bios_vendor, fw.bios_version));
                ui.label(format!("Secure Boot: {:?} · TPM: {:?} ({:?})", fw.secure_boot_enabled, fw.tpm_enabled, fw.tpm_spec_version));
                ui.label(format!("Defender: {:?} · BitLocker: {:?} · Activation: {:?}", fw.defender_realtime_enabled, fw.bitlocker_status, fw.windows_activation));
            } else {
                muted_label(ui, "Click Run System Audits above to inspect firmware & security.");
            }
        });

        card_frame().show(&mut cols[1], |ui| {
            section_heading(ui, "Windows OS & Event Log Triage (30d)");
            if let Some(ref os) = app.os_report {
                ui.label(format!("Kernel-Power 41: {} · BugCheck 1001: {}", os.unexpected_shutdowns_41_30d, os.bsod_events_1001_30d));
                ui.label(format!("WHEA Hardware Errors: {} · Disk/NTFS Errors: {}", os.whea_hardware_errors_30d, os.disk_fs_errors_30d));
                muted_label(ui, &os.software_vs_hardware_summary);
            } else {
                muted_label(ui, "Click Run System Audits above to inspect OS & event logs.");
            }
        });
    });

    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        section_heading(ui, "Refurbishment & History Findings + Repair Documentation");
        for f in &app.refurb_findings {
            ui.label(RichText::new(format!("• {} [{:?}]: {}", f.area, f.confidence, f.assessment)).strong());
            muted_label(ui, &f.technical_explanation);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Add Repair Note:");
            ui.text_edit_singleline(&mut app.new_repair_note);
            if ui
                .add_enabled(app.active_session.is_some(), egui::Button::new("Save Note"))
                .clicked()
                && let Some(sid) = app.active_session_id()
            {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                let note = app.new_repair_note.clone();
                app.new_repair_note.clear();
                app.spawn_task(None, async move {
                    match facade.add_repair_documentation_note(&sid, &note) {
                        Ok(notes) => {
                            let _ = tx.send(BackendMsg::RepairNotes(notes));
                            if let Ok(f) = facade.assess_refurbishment_history(Some(&sid)).await {
                                let _ = tx.send(BackendMsg::RefurbFindings(f));
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(BackendMsg::Error(e.to_string()));
                        }
                    }
                });
            }
        });
        for n in &app.repair_notes {
            muted_label(ui, &format!("  Note: {n}"));
        }
    });
}

pub fn render_reports(ui: &mut egui::Ui, app: &mut NativeAppState) {
    card_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            section_heading(ui, "12-Category Scoring & Offline Report Export (PDF / HTML / JSON / CSV)");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Recompute Scores").clicked() {
                    app.trigger_refresh_scores();
                }
            });
        });
    });

    ui.add_space(8.0);
    if let Some(sc) = app.scores.clone() {
        if !sc.critical_issues.is_empty() {
            banner_frame(FAIL_COLOR).show(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} Critical Failure(s) Active — Score Capped (Non-Masking Guard):",
                        sc.critical_issues.len()
                    ))
                    .strong()
                    .color(FAIL_COLOR),
                );
                for issue in &sc.critical_issues {
                    ui.label(format!("• [{:?}] {} — {}", issue.severity, issue.title, issue.detail));
                }
            });
            ui.add_space(6.0);
        }

        ui.columns(4, |cols| {
            score_card(&mut cols[0], "Overall Health", Some(sc.overall_health_score), &sc.overall_explanation);
            score_card(&mut cols[1], "Completeness %", Some(sc.inspection_completeness_pct), &sc.completeness_explanation);
            score_card(&mut cols[2], "Hardware Health", Some(sc.hardware_health_score), &sc.hardware_explanation);
            score_card(&mut cols[3], "Software Health", Some(sc.software_health_score), &sc.software_explanation);
        });
        ui.add_space(6.0);
        ui.columns(4, |cols| {
            score_card(&mut cols[0], "Physical Condition", Some(sc.physical_condition_score), &sc.physical_explanation);
            score_card(&mut cols[1], "Battery Health", sc.battery_health_score, &sc.battery_explanation);
            score_card(&mut cols[2], "Thermal Health", sc.thermal_health_score, &sc.thermal_explanation);
            card_frame().show(&mut cols[3], |ui| {
                muted_label(ui, "CRITICAL ISSUES");
                ui.label(RichText::new(sc.critical_issues.len().to_string()).size(20.0).strong().color(if sc.critical_issues.is_empty() { PASS_COLOR } else { FAIL_COLOR }));
                muted_label(ui, if sc.is_provisional { "Provisional (incomplete checks)" } else { "Verified" });
            });
        });

        ui.add_space(8.0);
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                section_heading(ui, "Configurable 12-Category Breakdown");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Save Weights & Recompute").clicked() {
                        let mut weights = ScoringWeightsConfig::default();
                        for cat in InspectionCategory::ALL {
                            if let Some(v) = app.weight_inputs.get(&cat) {
                                weights.weights.insert(cat, *v);
                            }
                        }
                        let facade = Arc::clone(&app.facade);
                        let tx = app.tx.clone();
                        let sid = app.active_session_id();
                        app.spawn_task(None, async move {
                            match facade.update_scoring_weights(weights).await {
                                Ok(saved) => {
                                    let _ = tx.send(BackendMsg::WeightsSaved(saved));
                                    if let Ok(new_sc) = facade.compute_session_scores(sid.as_deref()).await {
                                        let _ = tx.send(BackendMsg::Scores(new_sc));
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
            egui::Grid::new("cat_scores_grid")
                .num_columns(6)
                .striped(true)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    ui.strong("Category");
                    ui.strong("Weight");
                    ui.strong("Eff %");
                    ui.strong("Score");
                    ui.strong("P/W/F/S/NA");
                    ui.strong("Explanation");
                    ui.end_row();
                    for cat in &sc.categories {
                        ui.label(format!("{:?}", cat.category));
                        let entry = app.weight_inputs.entry(cat.category).or_insert(cat.configured_weight);
                        let mut w_val = u32::from(*entry);
                        if ui.add(egui::DragValue::new(&mut w_val).range(0..=100)).changed() {
                            *entry = w_val.min(100) as u8;
                        }
                        ui.monospace(format!("{:.1}%", cat.effective_weight_pct));
                        ui.label(cat.score.map(|v| format!("{v:.1}")).unwrap_or_else(|| "N/A".into()));
                        ui.monospace(format!("{}/{}/{}/{}/{}", cat.passed_count, cat.warning_count, cat.failed_count, cat.skipped_count, cat.not_available_count));
                        ui.label(&cat.explanation);
                        ui.end_row();
                    }
                });
        });
    }

    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        section_heading(ui, "Export Offline Report");
        egui::Grid::new("rep_meta_grid")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label("Shop Name");
                ui.text_edit_singleline(&mut app.rep_shop);
                ui.end_row();
                ui.label("Inspector Name");
                ui.text_edit_singleline(&mut app.rep_inspector);
                ui.end_row();
                ui.label("Customer Name");
                ui.text_edit_singleline(&mut app.rep_customer);
                ui.end_row();
                ui.label("Suggested Price");
                ui.text_edit_singleline(&mut app.rep_price);
                ui.end_row();
                ui.label("Signature Text");
                ui.text_edit_singleline(&mut app.rep_signature);
                ui.end_row();
                ui.label("Summary Notes");
                ui.text_edit_multiline(&mut app.rep_summary);
                ui.end_row();
                ui.label("Recommendations (1 per line)");
                ui.text_edit_multiline(&mut app.rep_recommendations);
                ui.end_row();
            });
        ui.checkbox(&mut app.rep_redact, "Redact sensitive serial numbers, MAC addresses, and Windows hostname");
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for (fmt, label) in [
                (ReportFormat::Pdf, "Export PDF"),
                (ReportFormat::Html, "Export HTML"),
                (ReportFormat::Json, "Export JSON"),
                (ReportFormat::Csv, "Export CSV"),
            ] {
                if ui
                    .add_enabled(app.active_session.is_some(), egui::Button::new(label))
                    .clicked()
                    && let Some(sid) = app.active_session_id()
                {
                    let facade = Arc::clone(&app.facade);
                    let tx = app.tx.clone();
                    let recs: Vec<String> = app
                        .rep_recommendations
                        .lines()
                        .map(|l| l.trim().to_string())
                        .filter(|l| !l.is_empty())
                        .collect();
                    let req = GenerateReportRequest {
                        format: fmt,
                        redact_sensitive: app.rep_redact,
                        shop_name: opt_trim(&app.rep_shop),
                        inspector_name: opt_trim(&app.rep_inspector),
                        customer_name: opt_trim(&app.rep_customer),
                        suggested_price: opt_trim(&app.rep_price),
                        summary_notes: opt_trim(&app.rep_summary),
                        signature_text: opt_trim(&app.rep_signature),
                        technical_recommendations: recs,
                    };
                    app.busy_label = Some(format!("Generating {fmt:?} report..."));
                    app.spawn_task(None, async move {
                        match facade.generate_session_report(&sid, req).await {
                            Ok(rec) => {
                                let _ = tx.send(BackendMsg::ReportGenerated(rec));
                            }
                            Err(e) => {
                                let _ = tx.send(BackendMsg::Error(e.to_string()));
                            }
                        }
                    });
                }
            }
        });

        ui.add_space(6.0);
        for rep in &app.reports {
            ui.horizontal(|ui| {
                ui.monospace(format!("{:?} | {:.1} | {}", rep.format, rep.overall_score, rep.file_path));
                if ui.button("Open Folder").clicked()
                    && let Some(parent) = std::path::Path::new(&rep.file_path).parent()
                {
                    let _ = std::process::Command::new("explorer").arg(parent).spawn();
                }
            });
        }
    });
}

fn score_card(ui: &mut egui::Ui, title: &str, val: Option<f32>, expl: &str) {
    card_frame().show(ui, |ui| {
        muted_label(ui, title);
        let text = val.map(|v| format!("{v:.1}")).unwrap_or_else(|| "N/A".into());
        let col = match val {
            Some(v) if v >= 80.0 => PASS_COLOR,
            Some(v) if v >= 55.0 => WARN_COLOR,
            Some(_) => FAIL_COLOR,
            None => TEXT_SECONDARY,
        };
        ui.label(RichText::new(text).size(20.0).strong().color(col));
        muted_label(ui, expl);
    });
}

pub fn render_history(ui: &mut egui::Ui, app: &mut NativeAppState) {
    card_frame().show(ui, |ui| {
        section_heading(ui, "Inspection Sessions History");
        for s in app.sessions.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.monospace(&s.id[..8.min(s.id.len())]);
                ui.label(format!("{:?} · {:?} · {}", s.profile, s.status, s.updated_at.format("%Y-%m-%d %H:%M")));
                if ui.button("Open Session").clicked() {
                    app.trigger_open_session(s.id.clone());
                }
                if ui.button("Export .pchc.json Bundle").clicked() {
                    let dest = app
                        .runtime
                        .as_ref()
                        .map(|r| PathBuf::from(&r.data_dir))
                        .unwrap_or_else(|| PathBuf::from("."))
                        .join("exports")
                        .join(format!("session_{}.pchc.json", &s.id[..8.min(s.id.len())]));
                    match app.facade.export_session_to_file(&s.id, &dest) {
                        Ok(p) => app.status_msg = Some(format!("Bundle exported: {p}")),
                        Err(e) => app.error_msg = Some(e.to_string()),
                    }
                }
            });
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Import .pchc.json path:");
            ui.text_edit_singleline(&mut app.import_bundle_path);
            if ui.button("Import Session").clicked() {
                let path = PathBuf::from(app.import_bundle_path.trim());
                match app.facade.import_session_from_file(&path) {
                    Ok(detail) => {
                        app.sessions = app.facade.list_sessions().unwrap_or_default();
                        app.trigger_open_session(detail.session.id);
                    }
                    Err(e) => app.error_msg = Some(e.to_string()),
                }
            }
        });
    });
}

pub fn render_settings(ui: &mut egui::Ui, app: &mut NativeAppState) {
    card_frame().show(ui, |ui| {
        section_heading(ui, "Application Branding & Portable Storage");
        ui.horizontal(|ui| {
            ui.label("Product Name:");
            ui.text_edit_singleline(&mut app.product_name_input);
            if ui.button("Apply Name").clicked() {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                let new_name = app.product_name_input.clone();
                app.spawn_task(None, async move {
                    match facade.update_product_name(new_name).await {
                        Ok(id) => {
                            let _ = tx.send(BackendMsg::IdentityUpdated(id));
                        }
                        Err(e) => {
                            let _ = tx.send(BackendMsg::Error(e.to_string()));
                        }
                    }
                });
            }
        });
        if let Some(ref rt) = app.runtime {
            ui.add_space(6.0);
            ui.label(format!("Data Directory: {}", rt.data_dir));
            ui.label(format!("SQLite DB Path: {}", rt.db_path));
            ui.label(format!("Logs Directory: {}", rt.logs_dir));
            if ui.button("Backup SQLite Database").clicked() {
                let dest = PathBuf::from(&rt.data_dir)
                    .join("backups")
                    .join(format!("pchc_backup_{}.sqlite3", chrono::Utc::now().format("%Y%m%d_%H%M%S")));
                match app.facade.backup_database(&dest) {
                    Ok(p) => app.status_msg = Some(format!("SQLite backed up to: {p}")),
                    Err(e) => app.error_msg = Some(e.to_string()),
                }
            }
        }
    });
}

pub fn render_about(ui: &mut egui::Ui, app: &NativeAppState) {
    card_frame().show(ui, |ui| {
        section_heading(ui, "About PC Health & Refurb Inspector (Native Standalone Edition)");
        if let Some(ref rt) = app.runtime {
            ui.label(format!("Product: {} (v{})", rt.identity.product_name, rt.identity.version));
            ui.label(format!("HAL Backend: {} (Bootable={})", rt.backend_name, rt.is_bootable_env));
        }
        ui.add_space(6.0);
        ui.label(RichText::new("Architecture: 100% Native Rust Desktop Binary (egui / eframe)").color(ACCENT));
        muted_label(
            ui,
            "Zero browser runtime, zero localhost web server, zero WebView2 dependency, statically linked CRT (+crt-static), built-in UAC SMART self-elevation, and offline SQLite WAL persistence.",
        );
    });
}
