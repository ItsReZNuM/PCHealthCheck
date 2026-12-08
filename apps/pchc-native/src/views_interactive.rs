use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{self, Color32, CornerRadius, FontId, Key, RichText, Stroke, Vec2};
use pchc_core::{
    AudioTestMode, ConfidenceLevel, InspectionCategory, Severity, TestStatus,
};
use pchc_platform_windows::poll_pressed_virtual_keys;

use crate::state::{BackendMsg, NativeAppState};
use crate::theme::{
    ACCENT, BG_ELEVATED, BORDER_SUBTLE, FAIL_COLOR, PASS_COLOR, TEXT_PRIMARY, TEXT_SECONDARY,
    WARN_COLOR, animated_progress_bar, badge, card_frame, muted_label, section_heading,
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

#[derive(Clone, Copy)]
struct KeyCapDef {
    label: &'static str,
    vk: u16,
    width_u: f32,
}

const fn kc(label: &'static str, vk: u16, width_u: f32) -> KeyCapDef {
    KeyCapDef { label, vk, width_u }
}

const KEYBOARD_MAIN_ROWS: &[&[KeyCapDef]] = &[
    // Function Row
    &[
        kc("Esc", 0x1B, 1.2),
        kc("F1", 0x70, 1.0),
        kc("F2", 0x71, 1.0),
        kc("F3", 0x72, 1.0),
        kc("F4", 0x73, 1.0),
        kc("F5", 0x74, 1.0),
        kc("F6", 0x75, 1.0),
        kc("F7", 0x76, 1.0),
        kc("F8", 0x77, 1.0),
        kc("F9", 0x78, 1.0),
        kc("F10", 0x79, 1.0),
        kc("F11", 0x7A, 1.0),
        kc("F12", 0x7B, 1.0),
        kc("PrtSc", 0x2C, 1.2),
    ],
    // Number Row
    &[
        kc("`", 0xC0, 1.0),
        kc("1", 0x31, 1.0),
        kc("2", 0x32, 1.0),
        kc("3", 0x33, 1.0),
        kc("4", 0x34, 1.0),
        kc("5", 0x35, 1.0),
        kc("6", 0x36, 1.0),
        kc("7", 0x37, 1.0),
        kc("8", 0x38, 1.0),
        kc("9", 0x39, 1.0),
        kc("0", 0x30, 1.0),
        kc("-", 0xBD, 1.0),
        kc("=", 0xBB, 1.0),
        kc("Backspace", 0x08, 2.0),
    ],
    // QWERTY Row
    &[
        kc("Tab", 0x09, 1.5),
        kc("Q", 0x51, 1.0),
        kc("W", 0x57, 1.0),
        kc("E", 0x45, 1.0),
        kc("R", 0x52, 1.0),
        kc("T", 0x54, 1.0),
        kc("Y", 0x59, 1.0),
        kc("U", 0x55, 1.0),
        kc("I", 0x49, 1.0),
        kc("O", 0x4F, 1.0),
        kc("P", 0x50, 1.0),
        kc("[", 0xDB, 1.0),
        kc("]", 0xDD, 1.0),
        kc("\\", 0xDC, 1.5),
    ],
    // Home Row
    &[
        kc("Caps", 0x14, 1.75),
        kc("A", 0x41, 1.0),
        kc("S", 0x53, 1.0),
        kc("D", 0x44, 1.0),
        kc("F", 0x46, 1.0),
        kc("G", 0x47, 1.0),
        kc("H", 0x48, 1.0),
        kc("J", 0x4A, 1.0),
        kc("K", 0x4B, 1.0),
        kc("L", 0x4C, 1.0),
        kc(";", 0xBA, 1.0),
        kc("'", 0xDE, 1.0),
        kc("Enter", 0x0D, 2.25),
    ],
    // Shift Row
    &[
        kc("L-Shift", 0xA0, 2.25),
        kc("Z", 0x5A, 1.0),
        kc("X", 0x58, 1.0),
        kc("C", 0x43, 1.0),
        kc("V", 0x56, 1.0),
        kc("B", 0x42, 1.0),
        kc("N", 0x4E, 1.0),
        kc("M", 0x4D, 1.0),
        kc(",", 0xBC, 1.0),
        kc(".", 0xBE, 1.0),
        kc("/", 0xBF, 1.0),
        kc("R-Shift", 0xA1, 2.75),
    ],
    // Bottom Row
    &[
        kc("L-Ctrl", 0xA2, 1.3),
        kc("Win", 0x5B, 1.25),
        kc("L-Alt", 0xA4, 1.25),
        kc("Space", 0x20, 6.2),
        kc("R-Alt", 0xA5, 1.25),
        kc("Menu", 0x5D, 1.25),
        kc("R-Ctrl", 0xA3, 1.5),
    ],
];

const KEYBOARD_NAV_ROWS: &[&[KeyCapDef]] = &[
    &[kc("Ins", 0x2D, 1.0), kc("Home", 0x24, 1.0), kc("PgUp", 0x21, 1.0)],
    &[kc("Del", 0x2E, 1.0), kc("End", 0x23, 1.0), kc("PgDn", 0x22, 1.0)],
];

const KEYBOARD_NUMPAD_ROWS: &[&[KeyCapDef]] = &[
    &[kc("Num", 0x90, 1.0), kc("/", 0x6F, 1.0), kc("*", 0x6A, 1.0), kc("-", 0x6D, 1.0)],
    &[kc("7", 0x67, 1.0), kc("8", 0x68, 1.0), kc("9", 0x69, 1.0), kc("+", 0x6B, 1.0)],
    &[kc("4", 0x64, 1.0), kc("5", 0x65, 1.0), kc("6", 0x66, 1.0)],
    &[kc("1", 0x61, 1.0), kc("2", 0x62, 1.0), kc("3", 0x63, 1.0)],
    &[kc("0", 0x60, 2.1), kc(".", 0x6E, 1.0)],
];

fn all_tracked_vkeys(include_numpad: bool) -> Vec<u16> {
    let mut vks = Vec::with_capacity(110);
    for row in KEYBOARD_MAIN_ROWS {
        for k in *row {
            vks.push(k.vk);
        }
    }
    for row in KEYBOARD_NAV_ROWS {
        for k in *row {
            vks.push(k.vk);
        }
    }
    vks.extend([0x26, 0x25, 0x28, 0x27]); // Up, Left, Down, Right
    if include_numpad {
        for row in KEYBOARD_NUMPAD_ROWS {
            for k in *row {
                vks.push(k.vk);
            }
        }
    }
    vks
}

fn draw_keycap(ui: &mut egui::Ui, key: KeyCapDef, unit_w: f32, key_h: f32, active: bool, tested: bool) {
    let w = key.width_u * unit_w + (key.width_u - 1.0).max(0.0) * 5.0;
    let (rect, _resp) = ui.allocate_exact_size(Vec2::new(w, key_h), egui::Sense::hover());

    let tested_t = ui.ctx().animate_bool_responsive(
        ui.make_persistent_id(("vk_tested", key.vk)),
        tested,
    );
    let active_t = ui.ctx().animate_bool_responsive(
        ui.make_persistent_id(("vk_active", key.vk)),
        active,
    );

    let (fill, border, text_col) = if active_t > 0.2 {
        (
            Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), 145),
            ACCENT,
            Color32::WHITE,
        )
    } else if tested_t > 0.1 {
        (
            Color32::from_rgba_unmultiplied(PASS_COLOR.r(), PASS_COLOR.g(), PASS_COLOR.b(), (95.0 * tested_t) as u8),
            PASS_COLOR,
            Color32::from_rgb(209, 250, 229),
        )
    } else {
        (BG_ELEVATED, BORDER_SUBTLE, TEXT_SECONDARY)
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(7),
        fill,
        Stroke::new(if active || tested { 1.4 } else { 1.0 }, border),
        egui::StrokeKind::Inside,
    );

    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        key.label,
        FontId::proportional(if key.label.len() > 4 { 11.0 } else { 12.5 }),
        text_col,
    );
}

pub fn render_input_tab(ui: &mut egui::Ui, ctx: &egui::Context, app: &mut NativeAppState) {
    let tracked_vks = all_tracked_vkeys(app.show_numpad);
    let window_focused = ctx.input(|i| i.focused);

    if window_focused {
        let down_now = poll_pressed_virtual_keys(&tracked_vks);
        app.active_vkeys.clear();
        for vk in down_now {
            app.active_vkeys.insert(vk);
            app.tested_vkeys.insert(vk);
        }
        ctx.input(|i| {
            if i.pointer.button_down(egui::PointerButton::Primary) {
                app.mouse_left_ok = true;
            }
            if i.pointer.button_down(egui::PointerButton::Secondary) {
                app.mouse_right_ok = true;
            }
            if i.pointer.button_down(egui::PointerButton::Middle) {
                app.mouse_middle_ok = true;
            }
            app.scroll_delta_total += i.smooth_scroll_delta.y.abs();
        });
        // Keep polling at ~40 Hz while keyboard test view is open & focused
        ctx.request_repaint_after(Duration::from_millis(25));
    } else {
        app.active_vkeys.clear();
    }

    let tested_count = tracked_vks
        .iter()
        .filter(|vk| app.tested_vkeys.contains(vk))
        .count();
    let total_count = tracked_vks.len().max(1);

    card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            section_heading(ui, "Visual On-Screen Keyboard & Input Test");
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
            ui.checkbox(&mut app.show_numpad, "Show Numpad");
            if ui.button("Reset Keyboard & Mouse").clicked() {
                app.tested_vkeys.clear();
                app.active_vkeys.clear();
                app.mouse_left_ok = false;
                app.mouse_right_ok = false;
                app.mouse_middle_ok = false;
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
        ui.horizontal_wrapped(|ui| {
            badge(ui, "Untested", TEXT_SECONDARY);
            badge(ui, "Currently Pressed", ACCENT);
            badge(ui, "Verified OK (Green)", PASS_COLOR);
            ui.label(
                RichText::new(format!(
                    "Active simultaneously (NKRO): {} key(s)",
                    app.active_vkeys.len()
                ))
                .size(12.5)
                .color(TEXT_PRIMARY),
            );
        });
        ui.add_space(6.0);
        animated_progress_bar(
            ui,
            "kb_coverage_bar",
            tested_count as f32 / total_count as f32,
            &format!("Verified Keys: {tested_count} / {total_count}"),
        );

        ui.add_space(12.0);
        // On-Screen Physical Keyboard Container
        egui::ScrollArea::horizontal().show(ui, |ui| {
            egui::Frame::new()
                .fill(Color32::from_rgb(10, 15, 27))
                .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                let unit_w = 42.0;
                let key_h = 38.0;

                ui.horizontal_top(|ui| {
                    // Main ANSI 60%/75% block
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(5.0, 6.0);
                        for row in KEYBOARD_MAIN_ROWS {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                for &k in *row {
                                    let active = app.active_vkeys.contains(&k.vk);
                                    let tested = app.tested_vkeys.contains(&k.vk);
                                    draw_keycap(ui, k, unit_w, key_h, active, tested);
                                }
                            });
                        }
                    });

                    ui.add_space(14.0);

                    // Navigation & Arrow Cluster
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(5.0, 6.0);
                        // Spacer aligning with Function row
                        ui.add_space(key_h + 6.0);
                        for row in KEYBOARD_NAV_ROWS {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                for &k in *row {
                                    let active = app.active_vkeys.contains(&k.vk);
                                    let tested = app.tested_vkeys.contains(&k.vk);
                                    draw_keycap(ui, k, unit_w, key_h, active, tested);
                                }
                            });
                        }
                        // Spacer before Arrow keys
                        ui.add_space(key_h + 6.0);
                        // Up arrow centered
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.add_space(unit_w + 5.0);
                            let up = kc("Up", 0x26, 1.0);
                            draw_keycap(
                                ui,
                                up,
                                unit_w,
                                key_h,
                                app.active_vkeys.contains(&up.vk),
                                app.tested_vkeys.contains(&up.vk),
                            );
                        });
                        // Left / Down / Right
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            for k in [kc("Left", 0x25, 1.0), kc("Down", 0x28, 1.0), kc("Right", 0x27, 1.0)] {
                                draw_keycap(
                                    ui,
                                    k,
                                    unit_w,
                                    key_h,
                                    app.active_vkeys.contains(&k.vk),
                                    app.tested_vkeys.contains(&k.vk),
                                );
                            }
                        });
                    });

                    // Optional Numpad block
                    if app.show_numpad {
                        ui.add_space(14.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(5.0, 6.0);
                            ui.add_space(key_h + 6.0);
                            for row in KEYBOARD_NUMPAD_ROWS {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    for &k in *row {
                                        let active = app.active_vkeys.contains(&k.vk);
                                        let tested = app.tested_vkeys.contains(&k.vk);
                                        draw_keycap(ui, k, unit_w, key_h, active, tested);
                                    }
                                });
                            }
                        });
                    }
                });
            });
        });

        ui.add_space(10.0);
        // Mouse & Touchpad Button Indicators
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Mouse & Touchpad Check:").strong());
            badge(
                ui,
                if app.mouse_left_ok { "Left Click: OK" } else { "Left Click: Untested" },
                if app.mouse_left_ok { PASS_COLOR } else { TEXT_SECONDARY },
            );
            badge(
                ui,
                if app.mouse_right_ok { "Right Click: OK" } else { "Right Click: Untested" },
                if app.mouse_right_ok { PASS_COLOR } else { TEXT_SECONDARY },
            );
            badge(
                ui,
                if app.mouse_middle_ok { "Middle Click: OK" } else { "Middle Click: Untested" },
                if app.mouse_middle_ok { PASS_COLOR } else { TEXT_SECONDARY },
            );
            let scroll_ok = app.scroll_delta_total > 10.0;
            badge(
                ui,
                &format!("Scroll: {}", if scroll_ok { "OK" } else { "Scroll here" }),
                if scroll_ok { PASS_COLOR } else { TEXT_SECONDARY },
            );
        });

        ui.add_space(8.0);
        record_buttons(
            ui,
            app,
            "keyboard_touchpad_interactive",
            InspectionCategory::KeyboardTouchpad,
            "keyboard_mouse",
            &format!("{tested_count}/{total_count} keyboard keys verified"),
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
