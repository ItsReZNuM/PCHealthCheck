use std::sync::Arc;

use eframe::egui::{self, Color32, Key, RichText};
use pchc_core::{
    AudioTestMode, ConfidenceLevel, InspectionCategory, Severity, TestStatus,
};

use crate::state::{BackendMsg, NativeAppState};
use crate::theme::{
    ACCENT, FAIL_COLOR, PASS_COLOR, TEXT_SECONDARY, WARN_COLOR, badge, card_frame, muted_label,
    section_heading,
};

const DISPLAY_PATTERNS: [(&str, Color32); 6] = [
    ("Pure Red (#FF0000)", Color32::from_rgb(255, 0, 0)),
    ("Pure Green (#00FF00)", Color32::from_rgb(0, 255, 0)),
    ("Pure Blue (#0000FF)", Color32::from_rgb(0, 0, 255)),
    ("Pure White (#FFFFFF)", Color32::from_rgb(255, 255, 255)),
    ("Pure Black (#000000)", Color32::from_rgb(0, 0, 0)),
    ("50% Uniform Gray (#808080)", Color32::from_rgb(128, 128, 128)),
];

pub fn render_display_tab(ui: &mut egui::Ui, ctx: &egui::Context, app: &mut NativeAppState) {
    // Render native fullscreen solid-color test viewport when active
    if let Some(pat_idx) = app.display_pattern_idx {
        let (pat_name, pat_color) = DISPLAY_PATTERNS[pat_idx % DISPLAY_PATTERNS.len()];
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("pchc_display_pattern_fullscreen"),
            egui::ViewportBuilder::default()
                .with_title("PC Health Display Pattern Test (Hold [H] to Hide Bar · Esc to Exit)")
                .with_fullscreen(true)
                .with_decorations(false),
            |vp_ui, _class| {
                let vp_ctx = vp_ui.ctx().clone();
                if vp_ctx.input(|i| i.key_pressed(Key::Escape)) {
                    app.display_pattern_idx = None;
                    app.overlay_peek_holding = false;
                } else if vp_ctx.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::ArrowRight)) {
                    app.display_pattern_idx = Some((pat_idx + 1) % DISPLAY_PATTERNS.len());
                } else if vp_ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
                    app.display_pattern_idx = Some((pat_idx + DISPLAY_PATTERNS.len() - 1) % DISPLAY_PATTERNS.len());
                }

                // Release hold-to-hide when primary pointer button goes up
                let primary_down = vp_ctx.input(|i| i.pointer.primary_down());
                if app.overlay_peek_holding && !primary_down {
                    app.overlay_peek_holding = false;
                    app.was_peeking_last_frame = true;
                }
                let key_peek = vp_ctx.input(|i| i.key_down(Key::H));
                let is_peeking = app.overlay_peek_holding || key_peek;

                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(pat_color))
                    .show(vp_ui, |ui| {
                        let resp = ui.allocate_rect(ui.max_rect(), egui::Sense::click());
                        if resp.clicked() && !is_peeking && !app.was_peeking_last_frame {
                            app.display_pattern_idx = Some((pat_idx + 1) % DISPLAY_PATTERNS.len());
                        }
                    });

                app.was_peeking_last_frame = is_peeking;

                // Floating menu disappears 100% when holding [H] or holding "Hold to Hide Menu"
                if !is_peeking {
                    let hint_id = vp_ui.make_persistent_id("pattern_hint");
                    egui::Area::new(hint_id)
                        .fixed_pos(egui::pos2(20.0, 20.0))
                        .show(&vp_ctx, |ui| {
                            egui::Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(12, 18, 30, 228))
                                .stroke(egui::Stroke::new(1.0, Color32::from_rgb(56, 189, 248)))
                                .corner_radius(egui::CornerRadius::same(12))
                                .inner_margin(egui::Margin::same(14))
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new(pat_name)
                                                .strong()
                                                .color(Color32::WHITE),
                                        );
                                        for (idx, short) in [
                                            (0, "Red"),
                                            (1, "Green"),
                                            (2, "Blue"),
                                            (3, "White"),
                                            (4, "Black"),
                                            (5, "Gray"),
                                        ] {
                                            if ui.selectable_label(pat_idx == idx, short).clicked() {
                                                app.display_pattern_idx = Some(idx);
                                            }
                                        }
                                    });
                                    ui.add_space(6.0);
                                    ui.horizontal_wrapped(|ui| {
                                        let hold_btn = ui.button(
                                            RichText::new("Hold to Hide Menu [H]")
                                                .strong()
                                                .color(ACCENT),
                                        );
                                        if hold_btn.is_pointer_button_down_on() {
                                            app.overlay_peek_holding = true;
                                        }
                                        if ui.button("Exit Fullscreen [Esc]").clicked() {
                                            app.display_pattern_idx = None;
                                        }
                                        ui.label(
                                            RichText::new("Click screen / Space: Next color")
                                                .size(12.0)
                                                .color(Color32::from_rgb(180, 195, 215)),
                                        );
                                    });
                                });
                        });
                } else {
                    vp_ctx.request_repaint();
                }
            },
        );
    }

    card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            section_heading(ui, "Display & Pixel Inspection");
            if ui.button("Detect Connected Displays").clicked() {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                app.busy_label = Some("Inspecting display EDID/HDR...".into());
                app.spawn_task(None, async move {
                    match facade.inspect_displays_detailed().await {
                        Ok(d) => {
                            let _ = tx.send(BackendMsg::Displays(d));
                        }
                        Err(e) => {
                            let _ = tx.send(BackendMsg::Error(e.to_string()));
                        }
                    }
                });
            }
            if ui.button("Launch Fullscreen Color Patterns").clicked() {
                app.display_pattern_idx = Some(0);
            }
        });

        ui.add_space(6.0);
        for d in &app.displays {
            ui.label(format!(
                "• {} [{}] · {}x{} @ {} Hz · HDR Supported={:?}, Enabled={:?}",
                d.name,
                d.connection_tech,
                d.width_px.unwrap_or(0),
                d.height_px.unwrap_or(0),
                d.refresh_rate_hz.unwrap_or(0),
                d.hdr_supported,
                d.hdr_enabled
            ));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Defective / Dead Pixel Notes:");
            ui.text_edit_singleline(&mut app.dead_pixel_notes);
        });
        record_buttons(
            ui,
            app,
            "display_interactive",
            InspectionCategory::Display,
            "primary_panel",
            &format!("Display visual check ({})", app.dead_pixel_notes),
        );
    });
}

pub fn render_input_tab(ui: &mut egui::Ui, ctx: &egui::Context, app: &mut NativeAppState) {
    // Track live keyboard & mouse input inside native event loop
    ctx.input(|i| {
        for ev in &i.events {
            if let egui::Event::Key {
                key,
                pressed: true,
                ..
            } = ev
            {
                let name = format!("{key:?}");
                app.last_key_pressed = name.clone();
                app.pressed_keys.insert(name);
            }
        }
        if i.pointer.any_pressed() {
            app.mouse_clicks += 1;
        }
        app.scroll_delta_total += i.smooth_scroll_delta.y.abs();
    });

    card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            section_heading(ui, "Keyboard, Precision Touchpad & Mouse Test");
            if ui.button("Probe Input Hardware").clicked() {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                app.spawn_task(None, async move {
                    match facade.inspect_input_capabilities().await {
                        Ok(c) => {
                            let _ = tx.send(BackendMsg::InputCaps(c));
                        }
                        Err(e) => {
                            let _ = tx.send(BackendMsg::Error(e.to_string()));
                        }
                    }
                });
            }
            if ui.button("Reset Key Counter").clicked() {
                app.pressed_keys.clear();
                app.last_key_pressed.clear();
                app.mouse_clicks = 0;
                app.scroll_delta_total = 0.0;
            }
        });

        if let Some(ref c) = app.input_caps {
            muted_label(
                ui,
                &format!(
                    "Keyboards: {} · Mice: {} · Precision Touchpad: {}",
                    c.keyboard_count, c.mouse_count, c.precision_touchpad_detected
                ),
            );
        }

        ui.add_space(6.0);
        ui.label(
            RichText::new(format!(
                "Type any keys now to verify switches & rollover · Unique Keys Pressed: {} · Last Key: {} · Pointer Clicks: {} · Scroll Travel: {:.0}",
                app.pressed_keys.len(),
                if app.last_key_pressed.is_empty() { "None" } else { &app.last_key_pressed },
                app.mouse_clicks,
                app.scroll_delta_total
            ))
            .color(ACCENT),
        );
        ui.horizontal_wrapped(|ui| {
            for k in &app.pressed_keys {
                badge(ui, k, PASS_COLOR);
            }
        });

        ui.add_space(6.0);
        record_buttons(
            ui,
            app,
            "keyboard_touchpad_interactive",
            InspectionCategory::KeyboardTouchpad,
            "keyboard_mouse",
            &format!("{} unique keys verified", app.pressed_keys.len()),
        );
    });
}

pub fn render_audio_cam_tab(ui: &mut egui::Ui, app: &mut NativeAppState) {
    card_frame().show(ui, |ui| {
        section_heading(ui, "Audio Playback & Consent-Gated Microphone");
        ui.horizontal_wrapped(|ui| {
            for (mode, label) in [
                (AudioTestMode::LeftChannel, "Play Left Channel"),
                (AudioTestMode::RightChannel, "Play Right Channel"),
                (AudioTestMode::StereoBalance, "Play Stereo Balance"),
                (AudioTestMode::FrequencySweep, "Play Frequency Sweep"),
            ] {
                if ui.button(label).clicked() {
                    let facade = Arc::clone(&app.facade);
                    let tx = app.tx.clone();
                    app.spawn_task(None, async move {
                        match facade.play_audio_test_signal(mode).await {
                            Ok(m) => {
                                let _ = tx.send(BackendMsg::AudioFeedback(m));
                            }
                            Err(e) => {
                                let _ = tx.send(BackendMsg::Error(e.to_string()));
                            }
                        }
                    });
                }
            }
        });
        if let Some(ref fb) = app.audio_feedback {
            muted_label(ui, fb);
        }

        ui.add_space(8.0);
        ui.checkbox(
            &mut app.mic_consent,
            "I consent to temporarily capture a 1.5s microphone sample (never saved to disk)",
        );
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(app.mic_consent, egui::Button::new("Record Mic Sample (1.5s)"))
                .clicked()
            {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                app.busy_label = Some("Recording 1.5s microphone sample...".into());
                app.spawn_task(None, async move {
                    match facade.record_and_analyze_mic(1500).await {
                        Ok(s) => {
                            let _ = tx.send(BackendMsg::MicSample(s));
                        }
                        Err(e) => {
                            let _ = tx.send(BackendMsg::Error(e.to_string()));
                        }
                    }
                });
            }
            if ui
                .add_enabled(app.last_mic.is_some(), egui::Button::new("Replay Last Mic Sample"))
                .clicked()
            {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                app.spawn_task(None, async move {
                    if let Err(e) = facade.replay_last_mic_sample().await {
                        let _ = tx.send(BackendMsg::Error(e.to_string()));
                    }
                });
            }
        });
        if let Some(ref m) = app.last_mic {
            ui.label(format!(
                "Mic Result: {} Hz · {} ch · RMS={:.3} · Peak={:.3} · Clipping={}",
                m.sample_rate_hz, m.channels, m.rms_level, m.peak_level, m.clipping_detected
            ));
        }
        record_buttons(
            ui,
            app,
            "audio_interactive",
            InspectionCategory::AudioWebcam,
            "audio_subsystem",
            "Speaker & microphone check",
        );
    });

    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            section_heading(ui, "Webcam Detection");
            if ui.button("Detect Cameras").clicked() {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                app.spawn_task(None, async move {
                    match facade.enumerate_cameras().await {
                        Ok(cams) => {
                            let _ = tx.send(BackendMsg::Cameras(cams));
                        }
                        Err(e) => {
                            let _ = tx.send(BackendMsg::Error(e.to_string()));
                        }
                    }
                });
            }
        });
        for cam in &app.cameras {
            ui.label(format!("• Camera #{}: {}", cam.index, cam.friendly_name));
        }
        record_buttons(
            ui,
            app,
            "webcam_interactive",
            InspectionCategory::AudioWebcam,
            "webcam",
            &format!("{} camera(s) enumerated", app.cameras.len()),
        );
    });
}

pub fn render_ports_net_tab(ui: &mut egui::Ui, app: &mut NativeAppState) {
    card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            section_heading(ui, "USB Ports & Removable Volume Non-Destructive Check");
            if ui.button("Scan USB Topology & Volumes").clicked() {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                app.spawn_task(None, async move {
                    if let Ok(ports) = facade.list_usb_ports().await {
                        let _ = tx.send(BackendMsg::UsbPorts(ports));
                    }
                    if let Ok(vols) = facade.list_mounted_volumes().await {
                        let _ = tx.send(BackendMsg::MountedVolumes(vols));
                    }
                });
            }
        });

        for v in app.mounted_volumes.clone() {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "• {} ({}) · {} · {:.1} GB free",
                    v.root_path,
                    v.drive_type,
                    v.file_system.as_deref().unwrap_or("FS?"),
                    v.free_bytes.unwrap_or(0) as f64 / 1_000_000_000.0
                ));
                if v.drive_type == "Removable" && ui.button("Safe Temp-File Test").clicked() {
                    let facade = Arc::clone(&app.facade);
                    let tx = app.tx.clone();
                    let path = v.root_path.clone();
                    app.busy_label = Some(format!("Testing removable drive {path}..."));
                    app.spawn_task(None, async move {
                        match facade.verify_removable_volume(&path).await {
                            Ok(res) => {
                                let _ = tx.send(BackendMsg::StatusInfo(res));
                            }
                            Err(e) => {
                                let _ = tx.send(BackendMsg::Error(e.to_string()));
                            }
                        }
                    });
                }
            });
        }

        ui.add_space(6.0);
        for (kind, guide) in app.port_guides.clone() {
            egui::CollapsingHeader::new(&guide.target_name).show(ui, |ui| {
                ui.label(RichText::new(format!("Required Device: {}", guide.required_device)).strong());
                muted_label(ui, &guide.objective);
                for (idx, step) in guide.steps.iter().enumerate() {
                    ui.label(format!("  {}. {step}", idx + 1));
                }
                let target_key = format!("port:{kind:?}");
                record_buttons(
                    ui,
                    app,
                    "ports_interactive",
                    InspectionCategory::PortsConnectivity,
                    &target_key,
                    &format!("{} manual verification", guide.target_name),
                );
            });
        }
    });

    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            section_heading(ui, "Wi-Fi, Ethernet & Bluetooth Check");
            if ui.button("Scan Network & Bluetooth").clicked() {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                app.spawn_task(None, async move {
                    match facade.inspect_network_and_bluetooth().await {
                        Ok(net) => {
                            let _ = tx.send(BackendMsg::NetworkEnv(net));
                        }
                        Err(e) => {
                            let _ = tx.send(BackendMsg::Error(e.to_string()));
                        }
                    }
                });
            }
        });
        ui.horizontal(|ui| {
            ui.label("Gateway IP:");
            ui.text_edit_singleline(&mut app.gateway_ip);
            if ui.button("Ping Local Gateway").clicked() {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                let ip = app.gateway_ip.clone();
                app.spawn_task(None, async move {
                    match facade.ping_local_gateway(&ip).await {
                        Ok(r) => {
                            let _ = tx.send(BackendMsg::PingResult(r));
                        }
                        Err(e) => {
                            let _ = tx.send(BackendMsg::Error(e.to_string()));
                        }
                    }
                });
            }
            if ui.button("Probe Internet (1.1.1.1)").clicked() {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                app.spawn_task(None, async move {
                    match facade.probe_internet_reachability().await {
                        Ok(r) => {
                            let _ = tx.send(BackendMsg::PingResult(r));
                        }
                        Err(e) => {
                            let _ = tx.send(BackendMsg::Error(e.to_string()));
                        }
                    }
                });
            }
        });

        if let Some(ref ping) = app.last_ping {
            ui.label(format!(
                "Ping {}: {}/{} received ({:.0}% loss) · Avg RTT={:?} ms",
                ping.target_ip,
                ping.packets_received,
                ping.packets_sent,
                ping.packet_loss_pct,
                ping.avg_rtt_ms
            ));
        }

        if let Some(ref net) = app.network_env {
            ui.label(format!(
                "Wi-Fi Adapters: {} · Ethernet Adapters: {} · Bluetooth Present: {}",
                net.wifi.len(),
                net.ethernet.len(),
                net.bluetooth.radio_present
            ));
        }
    });
}

pub fn record_buttons(
    ui: &mut egui::Ui,
    app: &NativeAppState,
    module_id: &str,
    category: InspectionCategory,
    target_key: &str,
    summary: &str,
) {
    ui.horizontal_wrapped(|ui| {
        for (status, sev, label, col) in [
            (TestStatus::Pass, Severity::Info, "Mark PASS", PASS_COLOR),
            (TestStatus::Warning, Severity::Medium, "Mark WARNING", WARN_COLOR),
            (TestStatus::Fail, Severity::High, "Mark FAIL", FAIL_COLOR),
            (TestStatus::Skipped, Severity::Info, "Skip Test", TEXT_SECONDARY),
        ] {
            if ui
                .button(RichText::new(label).color(col))
                .clicked()
            {
                let facade = Arc::clone(&app.facade);
                let tx = app.tx.clone();
                let sid = app.active_session_id();
                let mid = module_id.to_string();
                let tk = target_key.to_string();
                let sum = format!("{summary} -> {status:?}");
                app.spawn_task(None, async move {
                    match facade.record_interactive_outcome(
                        sid.as_deref(),
                        &mid,
                        category,
                        &tk,
                        status,
                        sev,
                        ConfidenceLevel::High,
                        sum,
                        serde_json::json!({}),
                        vec![],
                    ) {
                        Ok(out) => {
                            let _ = tx.send(BackendMsg::DiagnosticOutcome(out));
                            if let Ok(sc) = facade.compute_session_scores(sid.as_deref()).await {
                                let _ = tx.send(BackendMsg::Scores(sc));
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(BackendMsg::Error(e.to_string()));
                        }
                    }
                });
            }
        }
    });
}
