use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};
use pchc_core::{Severity, TestStatus};

pub const BG_CANVAS: Color32 = Color32::from_rgb(9, 13, 22);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(14, 20, 34);
pub const BG_SURFACE: Color32 = Color32::from_rgb(19, 27, 44);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(26, 36, 58);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(35, 48, 74);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 245, 249);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(148, 163, 184);
pub const ACCENT: Color32 = Color32::from_rgb(56, 189, 248);
pub const PASS_COLOR: Color32 = Color32::from_rgb(16, 185, 129);
pub const WARN_COLOR: Color32 = Color32::from_rgb(245, 158, 11);
pub const FAIL_COLOR: Color32 = Color32::from_rgb(239, 68, 68);

pub fn apply_dark_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_SURFACE;
    visuals.extreme_bg_color = Color32::from_rgb(6, 9, 16);
    visuals.faint_bg_color = BG_ELEVATED;
    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(34, 48, 76);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.active.bg_fill = Color32::from_rgb(28, 62, 92);
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(56, 189, 248, 55);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    ctx.set_visuals(visuals);
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(14))
}

pub fn banner_frame(color: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 22))
        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 120)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
}

pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 34))
        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 110)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(color).size(11.0).strong());
        });
}

pub fn status_color(status: TestStatus) -> Color32 {
    match status {
        TestStatus::Pass => PASS_COLOR,
        TestStatus::Fail => FAIL_COLOR,
        TestStatus::Warning | TestStatus::UserVerificationRequired => WARN_COLOR,
        TestStatus::Skipped | TestStatus::NotTested | TestStatus::NotAvailable | TestStatus::NotSupported => {
            TEXT_SECONDARY
        }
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
    ui.label(RichText::new(title).size(15.0).strong().color(TEXT_PRIMARY));
}

pub fn muted_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(TEXT_SECONDARY));
}
