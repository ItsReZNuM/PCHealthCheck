//! Report Generator for PDF, self-contained HTML, JSON, and CSV formats
//! with optional sensitive serial number & PII redaction (Section 25).

mod pdf;

use std::path::Path;

use chrono::{DateTime, Utc};
use pchc_core::{
    AppIdentity, BenchmarkAndStressRecord, DiagnosticOutcome, EvidenceItem,
    FirmwareSecurityReport, GenerateReportRequest, GeneratedReportRecord, InspectionScoreSummary,
    InspectionSession, OsHealthReport, PhysicalInspectionEntry, RefurbishmentFinding, ReportFormat,
    SpecMismatch, SystemInventory, TestStatus,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum ReportError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("csv error: {0}")]
    Csv(#[from] csv::Error),

    #[error("pdf generation error: {0}")]
    Pdf(String),
}

pub type ReportResult<T> = Result<T, ReportError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportBundle {
    pub identity: AppIdentity,
    pub generated_at: DateTime<Utc>,
    pub session: InspectionSession,
    pub request: GenerateReportRequest,
    pub inventory: Option<SystemInventory>,
    pub mismatches: Vec<SpecMismatch>,
    pub firmware: Option<FirmwareSecurityReport>,
    pub os_health: Option<OsHealthReport>,
    pub diagnostics: Vec<DiagnosticOutcome>,
    pub benchmarks: Vec<BenchmarkAndStressRecord>,
    pub physical_items: Vec<PhysicalInspectionEntry>,
    pub refurbishment: Vec<RefurbishmentFinding>,
    pub evidence: Vec<EvidenceItem>,
    pub scores: InspectionScoreSummary,
}

/// Applies serial number and sensitive PII redaction if `redact_sensitive` is enabled.
pub fn apply_redaction(bundle: &mut ReportBundle) {
    if !bundle.request.redact_sensitive {
        return;
    }
    const MASK: &str = "[REDACTED]";
    bundle.session.customer_name = bundle.session.customer_name.as_ref().map(|_| MASK.to_string());
    bundle.request.customer_name = bundle.request.customer_name.as_ref().map(|_| MASK.to_string());

    if let Some(inv) = bundle.inventory.as_mut() {
        inv.platform.hostname = inv.platform.hostname.as_ref().map(|_| MASK.to_string());
        inv.system.serial_number = inv.system.serial_number.as_ref().map(|_| MASK.to_string());
        inv.system.uuid = inv.system.uuid.as_ref().map(|_| MASK.to_string());
        inv.motherboard.serial_number = inv.motherboard.serial_number.as_ref().map(|_| MASK.to_string());
        for m in &mut inv.memory.modules {
            m.serial_number = m.serial_number.as_ref().map(|_| MASK.to_string());
        }
        for s in &mut inv.storage {
            s.serial_number = s.serial_number.as_ref().map(|_| MASK.to_string());
        }
        inv.battery.serial_number = inv.battery.serial_number.as_ref().map(|_| MASK.to_string());
        for n in &mut inv.network_adapters {
            n.mac_address = n.mac_address.as_ref().map(|_| MASK.to_string());
        }
    }
}

pub fn generate_report_to_dir(
    mut bundle: ReportBundle,
    out_dir: &Path,
) -> ReportResult<GeneratedReportRecord> {
    apply_redaction(&mut bundle);
    std::fs::create_dir_all(out_dir)?;

    let ext = match bundle.request.format {
        ReportFormat::Pdf => "pdf",
        ReportFormat::Html => "html",
        ReportFormat::Json => "json",
        ReportFormat::Csv => "csv",
    };
    let report_id = Uuid::new_v4().to_string();
    let filename = format!(
        "inspection_{}_{}.{}",
        &bundle.session.id[..8.min(bundle.session.id.len())],
        bundle.generated_at.format("%Y%m%d_%H%M%S"),
        ext
    );
    let dest = out_dir.join(filename);

    match bundle.request.format {
        ReportFormat::Pdf => {
            let bytes = pdf::render_pdf_bytes(&bundle).map_err(ReportError::Pdf)?;
            std::fs::write(&dest, bytes)?;
        }
        ReportFormat::Html => {
            let html = render_html(&bundle);
            std::fs::write(&dest, html)?;
        }
        ReportFormat::Json => {
            let json = serde_json::to_string_pretty(&bundle)?;
            std::fs::write(&dest, json)?;
        }
        ReportFormat::Csv => {
            let csv_bytes = render_csv(&bundle)?;
            std::fs::write(&dest, csv_bytes)?;
        }
    }

    Ok(GeneratedReportRecord {
        id: report_id,
        session_id: bundle.session.id,
        format: bundle.request.format,
        file_path: dest.display().to_string(),
        redacted_sensitive: bundle.request.redact_sensitive,
        overall_score: bundle.scores.overall_health_score,
        completeness_pct: bundle.scores.inspection_completeness_pct,
        generated_at: bundle.generated_at,
    })
}

pub fn render_html(bundle: &ReportBundle) -> String {
    let sc = &bundle.scores;
    let skipped: Vec<&DiagnosticOutcome> = bundle
        .diagnostics
        .iter()
        .filter(|d| d.status == TestStatus::Skipped)
        .collect();
    let unsupported: Vec<&DiagnosticOutcome> = bundle
        .diagnostics
        .iter()
        .filter(|d| matches!(d.status, TestStatus::NotAvailable | TestStatus::NotSupported))
        .collect();

    let diag_rows: String = bundle
        .diagnostics
        .iter()
        .map(|d| {
            format!(
                "<tr><td>{}</td><td>{}</td><td><span class='badge'>{}</span></td><td>{}</td></tr>",
                esc(&d.module_id),
                esc(&d.target_key),
                esc(&format!("{:?}", d.status)),
                esc(&d.summary)
            )
        })
        .collect();

    let cat_rows: String = sc
        .categories
        .iter()
        .map(|c| {
            let val = c
                .score
                .map(|v| format!("{v:.1}/100"))
                .unwrap_or_else(|| c.status_summary.clone());
            format!(
                "<tr><td>{:?}</td><td>{}%</td><td>{}</td><td>{}</td></tr>",
                c.category,
                c.configured_weight,
                esc(&val),
                esc(&c.explanation)
            )
        })
        .collect();

    let crit_html = if sc.critical_issues.is_empty() {
        "<p class='ok'>No critical issues detected.</p>".to_string()
    } else {
        let items: String = sc
            .critical_issues
            .iter()
            .map(|c| format!("<li><strong>{}</strong>: {}</li>", esc(&c.title), esc(&c.detail)))
            .collect();
        format!("<ul class='crit'>{items}</ul>")
    };

    let sys_block = bundle
        .inventory
        .as_ref()
        .map(|inv| {
            format!(
                "<p><strong>Device:</strong> {} {} | <strong>Serial:</strong> {} | <strong>OS:</strong> {} ({}) | <strong>CPU:</strong> {} | <strong>RAM:</strong> {} MB</p>",
                esc(inv.system.manufacturer.as_deref().unwrap_or("Unknown")),
                esc(inv.system.model.as_deref().unwrap_or("Unknown")),
                esc(inv.system.serial_number.as_deref().unwrap_or("N/A")),
                esc(&inv.platform.os_version),
                esc(inv.platform.os_build.as_deref().unwrap_or("N/A")),
                esc(inv.cpu.brand.as_deref().unwrap_or("Unknown")),
                inv.memory.total_physical_mb.unwrap_or(0),
            )
        })
        .unwrap_or_default();

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>{title} — Hardware Inspection Report</title>
<style>
  body {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; margin: 32px; background: #0b101b; color: #e2e8f0; }}
  h1, h2 {{ color: #38bdf8; border-bottom: 1px solid #1e293b; padding-bottom: 6px; }}
  .cards {{ display: grid; grid-template-columns: repeat(4, 1fr); gap: 12px; margin: 16px 0; }}
  .card {{ background: #131b2c; border: 1px solid #23304a; border-radius: 8px; padding: 12px; }}
  .val {{ font-size: 22px; font-weight: 700; color: #f8fafc; }}
  table {{ width: 100%; border-collapse: collapse; margin: 12px 0; }}
  th, td {{ border: 1px solid #23304a; padding: 8px; text-align: left; font-size: 13px; }}
  th {{ background: #131b2c; }}
  .badge {{ padding: 2px 7px; border-radius: 999px; background: #1e293b; font-size: 11px; }}
  .crit {{ color: #f87171; }}
  .ok {{ color: #34d399; }}
  @media print {{
    body {{ background: #ffffff; color: #0f172a; margin: 12mm; }}
    .card {{ background: #f8fafc; border-color: #cbd5e1; }}
    .val {{ color: #0f172a; }}
    th {{ background: #f1f5f9; }}
    th, td {{ border-color: #cbd5e1; }}
  }}
</style>
</head>
<body>
  <h1>{title} — Inspection Report</h1>
  <p><strong>Session:</strong> {sid} | <strong>Date:</strong> {date} | <strong>Version:</strong> v{ver} | <strong>Shop:</strong> {shop} | <strong>Inspector:</strong> {insp} | <strong>Suggested Price:</strong> {price}</p>
  {sys_block}
  <div class="cards">
    <div class="card"><div>Overall Health</div><div class="val">{overall:.1}/100</div></div>
    <div class="card"><div>Completeness</div><div class="val">{comp:.1}%</div></div>
    <div class="card"><div>Hardware Health</div><div class="val">{hw:.1}/100</div></div>
    <div class="card"><div>Physical Condition</div><div class="val">{phys:.1}/100</div></div>
  </div>
  <p>{overall_exp}</p>
  <h2>Critical Issues ({crit_count})</h2>
  {crit_html}
  <h2>Category Breakdown</h2>
  <table><thead><tr><th>Category</th><th>Weight</th><th>Score</th><th>Explanation</th></tr></thead><tbody>{cat_rows}</tbody></table>
  <h2>Diagnostic Results (Skipped: {skip_count}, Not Available/Supported: {unsup_count})</h2>
  <table><thead><tr><th>Module</th><th>Target</th><th>Status</th><th>Summary</th></tr></thead><tbody>{diag_rows}</tbody></table>
  <p><strong>Signature:</strong> {sig}</p>
</body>
</html>"#,
        title = esc(&bundle.identity.product_name),
        sid = esc(&bundle.session.id),
        date = esc(&bundle.generated_at.to_rfc3339()),
        ver = esc(&bundle.identity.version),
        shop = esc(bundle.request.shop_name.as_deref().unwrap_or("N/A")),
        insp = esc(bundle.request.inspector_name.as_deref().unwrap_or("N/A")),
        price = esc(bundle.request.suggested_price.as_deref().unwrap_or("N/A")),
        overall = sc.overall_health_score,
        comp = sc.inspection_completeness_pct,
        hw = sc.hardware_health_score,
        phys = sc.physical_condition_score,
        overall_exp = esc(&sc.overall_explanation),
        crit_count = sc.critical_issues.len(),
        skip_count = skipped.len(),
        unsup_count = unsupported.len(),
        sig = esc(bundle.request.signature_text.as_deref().unwrap_or("—")),
    )
}

pub fn render_csv(bundle: &ReportBundle) -> ReportResult<Vec<u8>> {
    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record(["Section", "Key", "StatusOrValue", "Details"])?;
    wtr.write_record([
        "Score",
        "OverallHealth",
        &format!("{:.1}", bundle.scores.overall_health_score),
        &bundle.scores.overall_explanation,
    ])?;
    wtr.write_record([
        "Score",
        "InspectionCompleteness",
        &format!("{:.1}%", bundle.scores.inspection_completeness_pct),
        &bundle.scores.completeness_explanation,
    ])?;
    for c in &bundle.scores.categories {
        wtr.write_record([
            "Category",
            &format!("{:?}", c.category),
            &c.score.map(|v| format!("{v:.1}")).unwrap_or_else(|| c.status_summary.clone()),
            &c.explanation,
        ])?;
    }
    for d in &bundle.diagnostics {
        wtr.write_record([
            "Diagnostic",
            &format!("{}:{}", d.module_id, d.target_key),
            &format!("{:?}", d.status),
            &d.summary,
        ])?;
    }
    for p in &bundle.physical_items {
        wtr.write_record([
            "Physical",
            &p.label,
            &format!("{:?}", p.severity),
            &p.notes,
        ])?;
    }
    wtr.flush()?;
    wtr.into_inner().map_err(|e| ReportError::Io(e.into_error()))
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pchc_core::{
        BatterySummary, BiosInfo, CpuSummary, DriverHealthSummary, FirmwareMode, InspectionProfile,
        MemorySummary, MotherboardInfo, PlatformEnvironment, SecurityFirmwareSummary,
        SessionStatus, SystemIdentity,
    };
    use pchc_scoring::{ScoringInput, compute_scores};

    fn sample_bundle(redact: bool) -> ReportBundle {
        let inv = SystemInventory {
            captured_at: Utc::now(),
            platform: PlatformEnvironment {
                os_name: "Windows".into(),
                os_version: "11".into(),
                os_build: Some("26100".into()),
                architecture: "x86_64".into(),
                hostname: Some("SECRET-HOST".into()),
                is_elevated: false,
                os_activation_status: Some("Licensed".into()),
            },
            system: SystemIdentity {
                manufacturer: Some("Lenovo".into()),
                model: Some("ThinkPad T14".into()),
                serial_number: Some("SN-SECRET-999".into()),
                sku: None,
                uuid: Some("UUID-SECRET".into()),
                chassis_type: Some("Notebook".into()),
                sources: vec![],
            },
            motherboard: MotherboardInfo {
                manufacturer: None,
                product: None,
                version: None,
                serial_number: Some("MB-SECRET".into()),
            },
            bios: BiosInfo {
                vendor: None,
                version: Some("1.0".into()),
                release_date: None,
                firmware_mode: FirmwareMode::Uefi,
            },
            cpu: CpuSummary {
                vendor: None,
                brand: Some("Intel Core i7".into()),
                family: None,
                model: None,
                stepping: None,
                physical_cores: Some(8),
                logical_threads: Some(16),
                base_clock_mhz: None,
                max_clock_mhz: None,
                l1_cache_kb: None,
                l2_cache_kb: None,
                l3_cache_kb: None,
                virtualization_supported: None,
                virtualization_enabled_in_firmware: None,
                isa_features: vec![],
            },
            gpus: vec![],
            memory: MemorySummary {
                total_physical_mb: Some(16384),
                smbios_max_capacity_mb: None,
                total_slots: None,
                populated_slots: 2,
                channel_mode_hint: None,
                ecc_supported: None,
                modules: vec![],
            },
            storage: vec![],
            displays: vec![],
            battery: BatterySummary {
                present: false,
                count: 0,
                ac_online: Some(true),
                charge_percent: None,
                charging_state: None,
                name: None,
                manufacturer: None,
                chemistry: None,
                serial_number: None,
                design_capacity_mwh: None,
                full_charge_capacity_mwh: None,
                cycle_count: None,
                health_percent: None,
            },
            network_adapters: vec![],
            usb_controllers: vec![],
            audio_devices: vec![],
            webcams: vec![],
            sensors_and_extras: vec![],
            drivers: DriverHealthSummary {
                total_pnp_devices: 10,
                problem_devices: vec![],
                unknown_devices_count: 0,
            },
            security_firmware: SecurityFirmwareSummary {
                tpm_present: None,
                tpm_enabled: None,
                tpm_spec_version: None,
                secure_boot_enabled: None,
                bitlocker_status: None,
                defender_enabled: None,
                notes: vec![],
            },
            discovery_warnings: vec![],
        };

        let weights = pchc_core::ScoringWeightsConfig::default();
        let scores = compute_scores(&ScoringInput {
            inventory: Some(&inv),
            diagnostics: &[],
            physical_items: &[],
            firmware_report: None,
            os_report: None,
            weights: &weights,
            expected_total_checks: 10,
        });

        ReportBundle {
            identity: AppIdentity::default(),
            generated_at: Utc::now(),
            session: InspectionSession {
                id: "sess-12345678".into(),
                created_at: Utc::now(),
                updated_at: Utc::now(),
                status: SessionStatus::InProgress,
                profile: InspectionProfile::StandardInspection,
                app_version: "0.1.0".into(),
                device_fingerprint: "fp".into(),
                current_step: 21,
                shop_name: Some("Lab".into()),
                inspector_name: Some("Inspector".into()),
                customer_name: Some("Customer Secret".into()),
                suggested_price: Some("$550".into()),
                summary_notes: None,
            },
            request: GenerateReportRequest {
                format: ReportFormat::Pdf,
                redact_sensitive: redact,
                shop_name: Some("Lab".into()),
                inspector_name: Some("Inspector".into()),
                customer_name: Some("Customer Secret".into()),
                suggested_price: Some("$550".into()),
                summary_notes: Some("Looks good".into()),
                signature_text: Some("Signed by Inspector".into()),
                technical_recommendations: vec!["Verify charger label".into()],
            },
            inventory: Some(inv),
            mismatches: vec![],
            firmware: None,
            os_health: None,
            diagnostics: vec![],
            benchmarks: vec![],
            physical_items: vec![],
            refurbishment: vec![],
            evidence: vec![],
            scores,
        }
    }

    #[test]
    fn redacts_serials_and_renders_valid_pdf_html_csv() -> ReportResult<()> {
        let mut b = sample_bundle(true);
        apply_redaction(&mut b);
        let html = render_html(&b);
        assert!(!html.contains("SN-SECRET-999"));
        assert!(html.contains("[REDACTED]"));

        let pdf_bytes = pdf::render_pdf_bytes(&b).map_err(ReportError::Pdf)?;
        assert!(pdf_bytes.starts_with(b"%PDF-"));

        let csv_bytes = render_csv(&b)?;
        assert!(String::from_utf8_lossy(&csv_bytes).contains("OverallHealth"));
        Ok(())
    }
}
