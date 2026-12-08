use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, RichText, Stroke, TextStyle, Vec2};
use pchc_core::{Severity, TestStatus};

pub const BG_CANVAS: Color32 = Color32::from_rgb(8, 12, 21);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(13, 19, 34);
pub const BG_SURFACE: Color32 = Color32::from_rgb(18, 27, 46);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(26, 37, 64);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(35, 49, 78);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 245, 249);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(148, 163, 184);
pub const ACCENT: Color32 = Color32::from_rgb(56, 189, 248);
pub const PASS_COLOR: Color32 = Color32::from_rgb(16, 185, 129);
pub const WARN_COLOR: Color32 = Color32::from_rgb(245, 158, 11);
pub const FAIL_COLOR: Color32 = Color32::from_rgb(239, 68, 68);

pub fn install_modern_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Load crisp Windows system TrueType fonts when present; built-in egui fonts remain fallback.
    if let Ok(segoe_bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert(
            "windows_segoe_ui".to_owned(),
            FontData::from_owned(segoe_bytes).into(),
        );
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "windows_segoe_ui".to_owned());
        }
    }
    if let Ok(consola_bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts.font_data.insert(
            "windows_consolas".to_owned(),
            FontData::from_owned(consola_bytes).into(),
        );
        if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
            family.insert(0, "windows_consolas".to_owned());
        }
    }

    ctx.set_fonts(fonts);
}

pub fn apply_dark_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.animation_time = 0.22;
    style.spacing.item_spacing = Vec2::new(14.0, 12.0);
    style.spacing.button_padding = Vec2::new(16.0, 9.0);
    style.spacing.interact_size = Vec2::new(44.0, 34.0);
    style.spacing.window_margin = Margin::same(18);
    style.spacing.indent = 20.0;
    style.spacing.scroll.bar_width = 8.0;

    style.text_styles.insert(TextStyle::Body, FontId::proportional(14.5));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(14.0));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(20.0));
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(13.0));

    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_SURFACE;
    visuals.extreme_bg_color = Color32::from_rgb(6, 9, 16);
    visuals.faint_bg_color = BG_ELEVATED;

    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(10);

    visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(10);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(33, 47, 80);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.2, ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(10);

    visuals.widgets.active.bg_fill = Color32::from_rgb(24, 64, 98);
    visuals.widgets.active.bg_stroke = Stroke::new(1.5, ACCENT);
    visuals.widgets.active.corner_radius = CornerRadius::same(10);

    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(56, 189, 248, 58);
    visuals.selection.stroke = Stroke::new(1.2, ACCENT);

    style.visuals = visuals;
    ctx.set_style_of(egui::Theme::Dark, style);
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(18))
}

pub fn banner_frame(color: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 24))
        .stroke(Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 130),
        ))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
}

pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 36))
        .stroke(Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 120),
        ))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(color).size(11.5).strong());
        });
}

/// Smoothly animated sidebar navigation button with generous height & hover/active easing.
pub fn animated_nav_item(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    selected: bool,
) -> egui::Response {
    let desired_size = Vec2::new(ui.available_width(), 40.0);
    let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
    let ctx = ui.ctx();

    let sel_t = ctx.animate_bool_responsive(ui.make_persistent_id(id_salt).with("sel"), selected);
    let hov_t = ctx.animate_bool_responsive(
        ui.make_persistent_id(id_salt).with("hov"),
        response.hovered(),
    );

    let base_bg = BG_SIDEBAR;
    let hov_bg = BG_ELEVATED;
    let sel_bg = Color32::from_rgba_unmultiplied(56, 189, 248, 36);
    let bg = lerp_color(lerp_color(base_bg, hov_bg, hov_t), sel_bg, sel_t);

    let border_col = lerp_color(
        Color32::TRANSPARENT,
        Color32::from_rgba_unmultiplied(56, 189, 248, 120),
        sel_t.max(hov_t * 0.45),
    );

    ui.painter().rect(
        rect,
        CornerRadius::same(10),
        bg,
        Stroke::new(1.0, border_col),
        egui::StrokeKind::Inside,
    );

    if sel_t > 0.02 {
        let bar_h = 20.0 * sel_t;
        let bar_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 4.0, rect.center().y),
            Vec2::new(3.5, bar_h),
        );
        ui.painter().rect_filled(
            bar_rect,
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), (255.0 * sel_t) as u8),
        );
    }

    let text_col = lerp_color(
        lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, hov_t),
        ACCENT,
        sel_t,
    );
    let text_pos = egui::pos2(rect.left() + 16.0, rect.center().y);
    ui.painter().text(
        text_pos,
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.0),
        text_col,
    );

    response
}

pub fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).color(Color32::from_rgb(7, 17, 29)).strong())
        .fill(ACCENT)
        .stroke(Stroke::new(1.0, Color32::from_rgb(125, 211, 252)))
        .corner_radius(CornerRadius::same(10))
        .min_size(Vec2::new(110.0, 36.0));
    ui.add(btn)
}

pub fn animated_progress_bar(ui: &mut egui::Ui, id_salt: &str, target: f32, label: &str) {
    let clamped = target.clamp(0.0, 1.0);
    let anim = ui
        .ctx()
        .animate_value_with_time(ui.make_persistent_id(id_salt), clamped, 0.30);

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 5.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).size(12.5).color(TEXT_PRIMARY).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{:.0}%", anim * 100.0))
                        .size(12.5)
                        .color(ACCENT)
                        .strong(),
                );
            });
        });

        let bar_h = 11.0;
        let desired = Vec2::new(ui.available_width().max(80.0), bar_h);
        let (rect, _resp) = ui.allocate_exact_size(desired, egui::Sense::hover());

        // High-contrast dark track
        ui.painter().rect(
            rect,
            CornerRadius::same(6),
            Color32::from_rgb(10, 16, 30),
            Stroke::new(1.0, BORDER_SUBTLE),
            egui::StrokeKind::Inside,
        );

        // Vivid bright fill bar with distinct color against dark track
        if anim > 0.005 {
            let fill_w = (rect.width() * anim).max(6.0).min(rect.width());
            let fill_rect = egui::Rect::from_min_size(rect.min, Vec2::new(fill_w, bar_h));
            ui.painter()
                .rect_filled(fill_rect, CornerRadius::same(6), ACCENT);
        }
    });
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 * inv + b.r() as f32 * t).round() as u8,
        (a.g() as f32 * inv + b.g() as f32 * t).round() as u8,
        (a.b() as f32 * inv + b.b() as f32 * t).round() as u8,
        (a.a() as f32 * inv + b.a() as f32 * t).round() as u8,
    )
}

pub fn status_color(status: TestStatus) -> Color32 {
    match status {
        TestStatus::Pass => PASS_COLOR,
        TestStatus::Fail => FAIL_COLOR,
        TestStatus::Warning | TestStatus::UserVerificationRequired => WARN_COLOR,
        TestStatus::Skipped
        | TestStatus::NotTested
        | TestStatus::NotAvailable
        | TestStatus::NotSupported => TEXT_SECONDARY,
    }
}

pub fn severity_color(sev: Severity) -> Color32 {
    match sev {
        Severity::Info => ACCENT,
        Severity::Low => PASS_COLOR,
        Severity::Medium => WARN_COLOR,
        Severity::High | Severity::Critical => FAIL_COLOR,
    }
}

pub fn section_heading(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).size(16.5).strong().color(TEXT_PRIMARY));
}

pub fn muted_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.5).color(TEXT_SECONDARY));
}
