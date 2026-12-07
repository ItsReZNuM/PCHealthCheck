use printpdf::{
    BuiltinFont, Color, IndirectFontRef, Mm, PdfDocument, PdfDocumentReference, PdfLayerReference,
    Rgb,
};

use crate::ReportBundle;

struct PdfCursor {
    doc: PdfDocumentReference,
    layer: PdfLayerReference,
    font_regular: IndirectFontRef,
    font_bold: IndirectFontRef,
    y_mm: f32,
    page_num: usize,
}

impl PdfCursor {
    fn new(title: &str) -> Result<Self, String> {
        let (doc, page1, layer1) = PdfDocument::new(title, Mm(210.0), Mm(297.0), "Layer 1");
        let font_regular = doc
            .add_builtin_font(BuiltinFont::Helvetica)
            .map_err(|e| format!("PDF font error: {e}"))?;
        let font_bold = doc
            .add_builtin_font(BuiltinFont::HelveticaBold)
            .map_err(|e| format!("PDF bold font error: {e}"))?;
        let layer = doc.get_page(page1).get_layer(layer1);
        Ok(Self {
            doc,
            layer,
            font_regular,
            font_bold,
            y_mm: 280.0,
            page_num: 1,
        })
    }

    fn ensure_space(&mut self, needed_mm: f32) {
        if self.y_mm - needed_mm < 18.0 {
            let (page, layer_idx) = self.doc.add_page(Mm(210.0), Mm(297.0), "Page");
            self.layer = self.doc.get_page(page).get_layer(layer_idx);
            self.y_mm = 280.0;
            self.page_num += 1;
            self.write_muted(&format!("Page {} (continued)", self.page_num), 8.0);
        }
    }

    fn write_heading(&mut self, text: &str) {
        self.ensure_space(12.0);
        self.y_mm -= 3.0;
        self.layer
            .set_fill_color(Color::Rgb(Rgb::new(0.07, 0.35, 0.56, None)));
        self.layer
            .use_text(sanitize_ascii(text), 12.5, Mm(16.0), Mm(self.y_mm), &self.font_bold);
        self.y_mm -= 5.5;
    }

    fn write_line(&mut self, text: &str, size: f32, bold: bool) {
        for wrapped in wrap_text(&sanitize_ascii(text), 92) {
            self.ensure_space(5.5);
            self.layer
                .set_fill_color(Color::Rgb(Rgb::new(0.12, 0.14, 0.18, None)));
            let font = if bold { &self.font_bold } else { &self.font_regular };
            self.layer.use_text(wrapped, size, Mm(16.0), Mm(self.y_mm), font);
            self.y_mm -= 4.7;
        }
    }

    fn write_muted(&mut self, text: &str, size: f32) {
        for wrapped in wrap_text(&sanitize_ascii(text), 98) {
            self.ensure_space(5.0);
            self.layer
                .set_fill_color(Color::Rgb(Rgb::new(0.4, 0.45, 0.52, None)));
            self.layer
                .use_text(wrapped, size, Mm(16.0), Mm(self.y_mm), &self.font_regular);
            self.y_mm -= 4.2;
        }
    }
}

pub fn render_pdf_bytes(bundle: &ReportBundle) -> Result<Vec<u8>, String> {
    let mut c = PdfCursor::new(&format!(
        "{} - Inspection Report",
        bundle.identity.product_name
    ))?;

    // Header
    c.layer
        .set_fill_color(Color::Rgb(Rgb::new(0.05, 0.1, 0.18, None)));
    c.layer.use_text(
        sanitize_ascii(&format!("{} — Hardware Inspection Report", bundle.identity.product_name)),
        16.0,
        Mm(16.0),
        Mm(c.y_mm),
        &c.font_bold,
    );
    c.y_mm -= 6.5;
    c.write_muted(
        &format!(
            "Session ID: {} | Date: {} | App Version: v{} | Redacted: {}",
            bundle.session.id,
            bundle.generated_at.format("%Y-%m-%d %H:%M UTC"),
            bundle.identity.version,
            bundle.request.redact_sensitive
        ),
        8.5,
    );

    if bundle.request.shop_name.is_some()
        || bundle.request.inspector_name.is_some()
        || bundle.request.customer_name.is_some()
        || bundle.request.suggested_price.is_some()
    {
        c.write_heading("1. Business & Inspector Metadata");
        c.write_line(
            &format!(
                "Shop: {} | Inspector: {} | Customer: {} | Suggested Price: {}",
                bundle.request.shop_name.as_deref().unwrap_or("N/A"),
                bundle.request.inspector_name.as_deref().unwrap_or("N/A"),
                bundle.request.customer_name.as_deref().unwrap_or("N/A"),
                bundle.request.suggested_price.as_deref().unwrap_or("N/A"),
            ),
            9.5,
            false,
        );
    }

    c.write_heading("2. Executive Health & Completeness Scores");
    let sc = &bundle.scores;
    c.write_line(
        &format!(
            "Overall Health: {:.1}/100{} | Completeness: {:.1}% | Hardware: {:.1}/100 | Software: {:.1}/100 | Physical: {:.1}/100",
            sc.overall_health_score,
            if sc.is_provisional { " (Provisional)" } else { "" },
            sc.inspection_completeness_pct,
            sc.hardware_health_score,
            sc.software_health_score,
            sc.physical_condition_score,
        ),
        10.0,
        true,
    );
    c.write_line(
        &format!(
            "Battery Index: {} | Thermal Index: {} | Critical Issues: {}",
            sc.battery_health_score.map(|v| format!("{v:.1}/100")).unwrap_or_else(|| "N/A".into()),
            sc.thermal_health_score.map(|v| format!("{v:.1}/100")).unwrap_or_else(|| "N/A".into()),
            sc.critical_issues.len()
        ),
        9.5,
        false,
    );
    c.write_muted(&sc.overall_explanation, 8.5);
    c.write_muted(&sc.completeness_explanation, 8.5);

    if !sc.critical_issues.is_empty() {
        c.write_heading("CRITICAL ISSUES DETECTED");
        for ci in &sc.critical_issues {
            c.write_line(&format!("[CRITICAL] {} — {}", ci.title, ci.detail), 9.5, true);
        }
    }

    c.write_heading("3. Category Score Breakdown");
    for cat in &sc.categories {
        let score_txt = cat
            .score
            .map(|v| format!("{v:.1}/100"))
            .unwrap_or_else(|| cat.status_summary.clone());
        c.write_line(
            &format!(
                "{:?} (Weight {}%): {} — {}",
                cat.category, cat.configured_weight, score_txt, cat.explanation
            ),
            8.8,
            false,
        );
    }

    if let Some(inv) = &bundle.inventory {
        c.write_heading("4. System, Hardware & Software Specifications");
        c.write_line(
            &format!(
                "Device: {} {} | Serial: {} | BIOS: {} ({:?})",
                inv.system.manufacturer.as_deref().unwrap_or("Unknown"),
                inv.system.model.as_deref().unwrap_or("Unknown"),
                inv.system.serial_number.as_deref().unwrap_or("N/A"),
                inv.bios.version.as_deref().unwrap_or("N/A"),
                inv.bios.firmware_mode
            ),
            9.0,
            false,
        );
        c.write_line(
            &format!(
                "OS: {} (Build {}) | CPU: {} ({}C/{}T) | RAM: {} MB",
                inv.platform.os_version,
                inv.platform.os_build.as_deref().unwrap_or("N/A"),
                inv.cpu.brand.as_deref().unwrap_or("Unknown"),
                inv.cpu.physical_cores.unwrap_or(0),
                inv.cpu.logical_threads.unwrap_or(0),
                inv.memory.total_physical_mb.unwrap_or(0),
            ),
            9.0,
            false,
        );
        for g in &inv.gpus {
            c.write_line(
                &format!(
                    "GPU: {} ({}, {:?}, {} MB VRAM, Driver {})",
                    g.name,
                    g.vendor,
                    g.kind,
                    g.dedicated_vram_mb.unwrap_or(0),
                    g.driver_version.as_deref().unwrap_or("N/A")
                ),
                8.8,
                false,
            );
        }
        for d in &inv.storage {
            c.write_line(
                &format!(
                    "Storage: {} | Type: {} ({}) | {:.1} GB | Serial: {}",
                    d.model,
                    d.media_type.as_deref().unwrap_or("?"),
                    d.interface_type.as_deref().unwrap_or("?"),
                    d.capacity_bytes.unwrap_or(0) as f64 / 1e9,
                    d.serial_number.as_deref().unwrap_or("N/A")
                ),
                8.8,
                false,
            );
        }
    }

    c.write_heading("5. Diagnostic Results & Skipped / Unsupported Summary");
    if bundle.diagnostics.is_empty() {
        c.write_muted("No diagnostic modules executed in this session.", 9.0);
    } else {
        for d in &bundle.diagnostics {
            c.write_line(
                &format!("[{:?}] {} ({}) — {}", d.status, d.module_id, d.target_key, d.summary),
                8.8,
                false,
            );
        }
    }

    if !bundle.benchmarks.is_empty() {
        c.write_heading("6. Benchmarks & Stress Runs");
        for b in &bundle.benchmarks {
            c.write_line(
                &format!(
                    "{} ({}): {:.1}s | Status: {} | Metrics: {}",
                    b.test_name,
                    b.engine_type,
                    b.duration_ms as f64 / 1000.0,
                    b.aborted_reason.as_deref().unwrap_or("Completed"),
                    b.metrics
                ),
                8.5,
                false,
            );
        }
    }

    if !bundle.refurbishment.is_empty() {
        c.write_heading("7. Refurbishment & History Assessment");
        for f in &bundle.refurbishment {
            c.write_line(
                &format!("{} ({:?}): {}", f.area, f.confidence, f.assessment),
                8.8,
                true,
            );
            c.write_muted(&format!("Caveat: {}", f.error_margin_note), 8.2);
        }
    }

    if !bundle.evidence.is_empty() {
        c.write_heading("8. Evidence Archive");
        for ev in &bundle.evidence {
            c.write_line(
                &format!("{} ({}) — SHA-256: {}", ev.kind, ev.file_path, ev.sha256),
                8.2,
                false,
            );
        }
    }

    if !bundle.request.technical_recommendations.is_empty() || bundle.request.summary_notes.is_some() {
        c.write_heading("9. Recommendations & Notes");
        if let Some(notes) = &bundle.request.summary_notes {
            c.write_line(&format!("Inspector Notes: {notes}"), 9.0, false);
        }
        for rec in &bundle.request.technical_recommendations {
            c.write_line(&format!("- {rec}"), 9.0, false);
        }
    }

    if let Some(sig) = &bundle.request.signature_text {
        c.write_heading("Inspector Signature");
        c.write_line(sig, 10.0, true);
    }

    c.doc
        .save_to_bytes()
        .map_err(|e| format!("Failed to serialize PDF bytes: {e}"))
}

fn sanitize_ascii(s: &str) -> String {
    // Builtin Helvetica supports WinAnsi/ASCII cleanly; replace unsupported glyphs safely.
    s.chars()
        .map(|ch| if ch.is_ascii() && !ch.is_control() { ch } else { ' ' })
        .collect()
}

fn wrap_text(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.len() + word.len() + 1 > max_chars && !current.is_empty() {
            lines.push(current);
            current = word.to_string();
        } else {
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}
