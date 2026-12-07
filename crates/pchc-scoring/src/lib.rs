//! Transparent 12-Category Scoring Engine & 8 Health/Completeness Indices.
//!
//! Enforces all mandatory scoring rules (Section 24):
//! - Skipped and NotTested items earn 0% completeness and never count as verified Pass.
//! - Missing sensors / NotAvailable hardware never trigger artificial failures.
//! - Critical failures are never masked inside weighted averages (explicit cap + CriticalIssues list).
//! - Every score ships with a plain-English calculation explanation.

use pchc_core::{
    CategoryScoreBreakdown, ConfidenceLevel, CriticalIssue, DiagnosticOutcome,
    FirmwareSecurityReport, InspectionCategory, InspectionScoreSummary, OsHealthReport,
    PhysicalConditionSeverity, PhysicalInspectionEntry, ScoringWeightsConfig, Severity,
    SystemInventory, TestStatus,
};

pub struct ScoringInput<'a> {
    pub inventory: Option<&'a SystemInventory>,
    pub diagnostics: &'a [DiagnosticOutcome],
    pub physical_items: &'a [PhysicalInspectionEntry],
    pub firmware_report: Option<&'a FirmwareSecurityReport>,
    pub os_report: Option<&'a OsHealthReport>,
    pub weights: &'a ScoringWeightsConfig,
    /// Minimum expected diagnostic scope for completeness (default 14 core + interactive items).
    pub expected_total_checks: usize,
}

pub fn compute_scores(input: &ScoringInput<'_>) -> InspectionScoreSummary {
    let mut critical_issues = Vec::new();
    let mut categories = Vec::with_capacity(InspectionCategory::ALL.len());

    for cat in InspectionCategory::ALL {
        let breakdown = score_category(cat, input, &mut critical_issues);
        categories.push(breakdown);
    }

    // Dynamic re-normalization of weights across categories that actually have a conclusive score
    let active_weight_sum: f32 = categories
        .iter()
        .filter(|c| c.score.is_some())
        .map(|c| f32::from(c.configured_weight))
        .sum();

    for c in &mut categories {
        c.effective_weight_pct = if c.score.is_some() && active_weight_sum > 0.0 {
            (f32::from(c.configured_weight) / active_weight_sum) * 100.0
        } else {
            0.0
        };
    }

    let raw_overall = if active_weight_sum > 0.0 {
        categories
            .iter()
            .filter_map(|c| c.score.map(|s| s * f32::from(c.configured_weight)))
            .sum::<f32>()
            / active_weight_sum
    } else {
        0.0
    };

    // Critical-issue non-masking cap
    let capped_overall = match critical_issues.len() {
        0 => raw_overall,
        1 => raw_overall.min(49.0),
        _ => raw_overall.min(35.0),
    };

    // Inspection Completeness: conclusive checks vs expected scope (never counts Skipped or NotTested!)
    let conclusive_diag_count = input
        .diagnostics
        .iter()
        .filter(|d| d.status.is_conclusive())
        .count();
    let physical_checked_count = input
        .physical_items
        .iter()
        .filter(|p| p.severity != PhysicalConditionSeverity::Skipped)
        .count();
    let total_conclusive = conclusive_diag_count + usize::from(physical_checked_count > 0);
    let expected = input.expected_total_checks.max(1);
    let completeness_pct = ((total_conclusive as f32 / expected as f32) * 100.0).min(100.0);

    // Hardware Health (categories: Cpu, Gpu, Ram, Storage, Battery, Display, KeyboardTouchpad, AudioWebcam, PortsConnectivity, ThermalCooling)
    let hw_cats = [
        InspectionCategory::Cpu,
        InspectionCategory::Gpu,
        InspectionCategory::Ram,
        InspectionCategory::Storage,
        InspectionCategory::Battery,
        InspectionCategory::Display,
        InspectionCategory::KeyboardTouchpad,
        InspectionCategory::AudioWebcam,
        InspectionCategory::PortsConnectivity,
        InspectionCategory::ThermalCooling,
    ];
    let hardware_health = weighted_subset_avg(&categories, &hw_cats);

    // Software Health (FirmwareSoftware + OS Event Log checks)
    let software_health = categories
        .iter()
        .find(|c| c.category == InspectionCategory::FirmwareSoftware)
        .and_then(|c| c.score)
        .unwrap_or(0.0);

    // Physical Condition
    let physical_score = categories
        .iter()
        .find(|c| c.category == InspectionCategory::PhysicalCondition)
        .and_then(|c| c.score)
        .unwrap_or(0.0);

    // Battery Health (prefer actual capacity ratio if present, else Battery category score)
    let battery_health = compute_battery_index(input, &categories);

    // Thermal Health
    let thermal_health = categories
        .iter()
        .find(|c| c.category == InspectionCategory::ThermalCooling)
        .and_then(|c| c.score);

    let is_provisional = completeness_pct < 75.0;

    let overall_explanation = if active_weight_sum == 0.0 {
        "No diagnostic categories have conclusive results yet; Overall Health Score is 0.".to_string()
    } else if !critical_issues.is_empty() {
        format!(
            "Raw weighted score across {active_weight_sum:.0} active weight units was {raw_overall:.1}, capped to {capped_overall:.1} due to {} critical issue(s) so critical defects are never masked.",
            critical_issues.len()
        )
    } else {
        format!(
            "Weighted average of tested categories (normalized over {active_weight_sum:.0} active weight units) = {capped_overall:.1}/100.{}",
            if is_provisional { " Provisional: inspection completeness below 75%." } else { "" }
        )
    };

    let completeness_explanation = format!(
        "{conclusive_diag_count} conclusive diagnostic check(s){} out of {expected} expected baseline checks ({completeness_pct:.1}%). Skipped, NotTested, and NotAvailable items do not count as completed passes.",
        if physical_checked_count > 0 { " + physical inspection" } else { "" }
    );

    let hardware_explanation = format!(
        "Weighted average across executed hardware categories (CPU, GPU, RAM, Storage, Battery, Display, Input, Audio/Webcam, Ports, Thermal) = {hardware_health:.1}/100."
    );
    let software_explanation = categories
        .iter()
        .find(|c| c.category == InspectionCategory::FirmwareSoftware)
        .map(|c| c.explanation.clone())
        .unwrap_or_else(|| "Firmware & OS software audit not yet run.".to_string());
    let physical_explanation = categories
        .iter()
        .find(|c| c.category == InspectionCategory::PhysicalCondition)
        .map(|c| c.explanation.clone())
        .unwrap_or_else(|| "Physical inspection not yet recorded.".to_string());

    let battery_explanation = match battery_health {
        Some(b) => format!("Battery Health Index = {b:.1}/100 (derived from FullCharge/Design capacity & battery diagnostics)."),
        None => "No battery detected or battery capacity telemetry unavailable.".to_string(),
    };
    let thermal_explanation = match thermal_health {
        Some(t) => format!("Thermal Health Index = {t:.1}/100 (derived from cooling classification & throttling telemetry)."),
        None => "Thermal diagnostics not yet run or insufficient thermal sensor data.".to_string(),
    };

    InspectionScoreSummary {
        overall_health_score: capped_overall,
        inspection_completeness_pct: completeness_pct,
        hardware_health_score: hardware_health,
        software_health_score: software_health,
        physical_condition_score: physical_score,
        battery_health_score: battery_health,
        thermal_health_score: thermal_health,
        critical_issues,
        categories,
        is_provisional,
        overall_explanation,
        completeness_explanation,
        hardware_explanation,
        software_explanation,
        physical_explanation,
        battery_explanation,
        thermal_explanation,
    }
}

fn score_category(
    cat: InspectionCategory,
    input: &ScoringInput<'_>,
    critical_issues: &mut Vec<CriticalIssue>,
) -> CategoryScoreBreakdown {
    let configured_weight = input.weights.weight_for(cat);

    if cat == InspectionCategory::PhysicalCondition {
        return score_physical_category(configured_weight, input.physical_items, critical_issues);
    }

    if cat == InspectionCategory::FirmwareSoftware {
        return score_firmware_software_category(
            configured_weight,
            input.diagnostics,
            input.firmware_report,
            input.os_report,
            critical_issues,
        );
    }

    let matching: Vec<&DiagnosticOutcome> = input
        .diagnostics
        .iter()
        .filter(|d| d.category == cat)
        .collect();

    if matching.is_empty() {
        return CategoryScoreBreakdown {
            category: cat,
            configured_weight,
            effective_weight_pct: 0.0,
            score: None,
            status_summary: "NOT_TESTED".to_string(),
            tested_count: 0,
            passed_count: 0,
            warning_count: 0,
            failed_count: 0,
            skipped_count: 0,
            not_available_count: 0,
            contains_estimates: false,
            explanation: "No tests executed in this category yet; excluded from verified health.".to_string(),
        };
    }

    let mut passed = 0usize;
    let mut warning = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;
    let mut not_avail = 0usize;
    let mut contains_estimates = false;
    let mut points_sum = 0.0_f32;
    let mut conclusive_items = 0usize;

    for d in &matching {
        if matches!(d.confidence, ConfidenceLevel::Low)
            || d.module_id == "thermal_cooling_diagnostics"
        {
            contains_estimates = true;
        }
        match d.status {
            TestStatus::Pass => {
                passed += 1;
                conclusive_items += 1;
                points_sum += 100.0;
            }
            TestStatus::Warning => {
                // Missing sensors (InsufficientSensorData) shouldn't penalize heavily as hardware failure
                if d.summary.contains("Insufficient Sensor Data")
                    || d.summary.contains("Manual Inspection Required")
                {
                    not_avail += 1;
                } else {
                    warning += 1;
                    conclusive_items += 1;
                    points_sum += match d.severity {
                        Severity::Low => 82.0,
                        Severity::Medium => 68.0,
                        _ => 55.0,
                    };
                }
            }
            TestStatus::Fail => {
                failed += 1;
                conclusive_items += 1;
                let pts = match d.severity {
                    Severity::Critical => {
                        critical_issues.push(CriticalIssue {
                            source: d.module_id.clone(),
                            category: cat,
                            title: format!("{cat:?} Critical Failure ({})", d.target_key),
                            detail: d.summary.clone(),
                            severity: Severity::Critical,
                        });
                        0.0
                    }
                    Severity::High => 20.0,
                    _ => 40.0,
                };
                points_sum += pts;
            }
            TestStatus::Skipped | TestStatus::NotTested | TestStatus::UserVerificationRequired => {
                skipped += 1;
            }
            TestStatus::NotAvailable | TestStatus::NotSupported => {
                not_avail += 1;
            }
        }
    }

    if conclusive_items == 0 {
        let status_label = if not_avail > 0 && skipped == 0 {
            "NOT_AVAILABLE / INSUFFICIENT_SENSORS"
        } else {
            "SKIPPED / UNVERIFIED"
        };
        return CategoryScoreBreakdown {
            category: cat,
            configured_weight,
            effective_weight_pct: 0.0,
            score: None,
            status_summary: status_label.to_string(),
            tested_count: matching.len(),
            passed_count: 0,
            warning_count: 0,
            failed_count: 0,
            skipped_count: skipped,
            not_available_count: not_avail,
            contains_estimates,
            explanation: format!(
                "{skipped} skipped and {not_avail} not-available/sensor-missing item(s); never awarded full marks and never counted as failure."
            ),
        };
    }

    // Apply mild penalty if some sub-tests in the category were skipped alongside passes
    let base_avg = points_sum / (conclusive_items as f32);
    let skip_penalty = (skipped as f32 * 5.0).min(20.0);
    let final_score = (base_avg - skip_penalty).clamp(0.0, 100.0);

    let status_summary = if failed > 0 {
        "FAIL"
    } else if warning > 0 || skipped > 0 {
        "WARNING / PARTIAL"
    } else {
        "PASS"
    }
    .to_string();

    CategoryScoreBreakdown {
        category: cat,
        configured_weight,
        effective_weight_pct: 0.0,
        score: Some(final_score),
        status_summary,
        tested_count: matching.len(),
        passed_count: passed,
        warning_count: warning,
        failed_count: failed,
        skipped_count: skipped,
        not_available_count: not_avail,
        contains_estimates,
        explanation: format!(
            "{passed} passed, {warning} warning, {failed} failed, {skipped} skipped ({not_avail} N/A) -> {final_score:.1}/100 (skip penalty -{skip_penalty:.0})."
        ),
    }
}

fn score_physical_category(
    configured_weight: u8,
    items: &[PhysicalInspectionEntry],
    critical_issues: &mut Vec<CriticalIssue>,
) -> CategoryScoreBreakdown {
    if items.is_empty() {
        return CategoryScoreBreakdown {
            category: InspectionCategory::PhysicalCondition,
            configured_weight,
            effective_weight_pct: 0.0,
            score: None,
            status_summary: "NOT_TESTED".to_string(),
            tested_count: 0,
            passed_count: 0,
            warning_count: 0,
            failed_count: 0,
            skipped_count: 0,
            not_available_count: 0,
            contains_estimates: false,
            explanation: "Physical inspection has not been saved yet.".to_string(),
        };
    }

    let mut score = 100.0_f32;
    let mut skipped = 0usize;
    let mut checked = 0usize;
    let mut minor = 0usize;
    let mut severe_or_crit = 0usize;

    for item in items {
        match item.severity {
            PhysicalConditionSeverity::None => checked += 1,
            PhysicalConditionSeverity::Skipped => skipped += 1,
            PhysicalConditionSeverity::Minor => {
                checked += 1;
                minor += 1;
                score -= 4.0;
            }
            PhysicalConditionSeverity::Moderate => {
                checked += 1;
                minor += 1;
                score -= 10.0;
            }
            PhysicalConditionSeverity::Severe => {
                checked += 1;
                severe_or_crit += 1;
                score -= 22.0;
            }
            PhysicalConditionSeverity::Critical => {
                checked += 1;
                severe_or_crit += 1;
                score -= 45.0;
                critical_issues.push(CriticalIssue {
                    source: "physical_inspection".to_string(),
                    category: InspectionCategory::PhysicalCondition,
                    title: format!("Critical Physical Defect: {}", item.label),
                    detail: if item.notes.is_empty() {
                        "Marked CRITICAL during physical inspection.".to_string()
                    } else {
                        item.notes.clone()
                    },
                    severity: Severity::Critical,
                });
            }
        }
    }

    if checked == 0 {
        return CategoryScoreBreakdown {
            category: InspectionCategory::PhysicalCondition,
            configured_weight,
            effective_weight_pct: 0.0,
            score: None,
            status_summary: "SKIPPED".to_string(),
            tested_count: items.len(),
            passed_count: 0,
            warning_count: 0,
            failed_count: 0,
            skipped_count: skipped,
            not_available_count: 0,
            contains_estimates: false,
            explanation: "All physical inspection items were skipped.".to_string(),
        };
    }

    let clamped = score.clamp(0.0, 100.0);
    CategoryScoreBreakdown {
        category: InspectionCategory::PhysicalCondition,
        configured_weight,
        effective_weight_pct: 0.0,
        score: Some(clamped),
        status_summary: if severe_or_crit > 0 {
            "DEFECTS_FOUND"
        } else if minor > 0 {
            "MINOR_WEAR"
        } else {
            "GOOD"
        }
        .to_string(),
        tested_count: items.len(),
        passed_count: checked.saturating_sub(minor + severe_or_crit),
        warning_count: minor,
        failed_count: severe_or_crit,
        skipped_count: skipped,
        not_available_count: 0,
        contains_estimates: false,
        explanation: format!(
            "Checked {checked} items ({minor} minor/moderate, {severe_or_crit} severe/critical, {skipped} skipped) -> {clamped:.1}/100."
        ),
    }
}

fn score_firmware_software_category(
    configured_weight: u8,
    diagnostics: &[DiagnosticOutcome],
    fw: Option<&FirmwareSecurityReport>,
    os: Option<&OsHealthReport>,
    critical_issues: &mut Vec<CriticalIssue>,
) -> CategoryScoreBreakdown {
    if fw.is_none() && os.is_none() {
        // Fallback to any FirmwareSoftware DiagnosticOutcomes
        let has_diag = diagnostics
            .iter()
            .any(|d| d.category == InspectionCategory::FirmwareSoftware);
        if !has_diag {
            return CategoryScoreBreakdown {
                category: InspectionCategory::FirmwareSoftware,
                configured_weight,
                effective_weight_pct: 0.0,
                score: None,
                status_summary: "NOT_TESTED".to_string(),
                tested_count: 0,
                passed_count: 0,
                warning_count: 0,
                failed_count: 0,
                skipped_count: 0,
                not_available_count: 0,
                contains_estimates: false,
                explanation: "Firmware & OS software audit has not been run yet.".to_string(),
            };
        }
    }

    let mut score = 100.0_f32;
    let mut issues = Vec::new();
    let mut warnings = 0usize;
    let mut fails = 0usize;

    if let Some(f) = fw {
        if f.secure_boot_enabled == Some(false) {
            score -= 8.0;
            warnings += 1;
            issues.push("Secure Boot disabled".to_string());
        }
        if f.driver_signature_enforced == Some(false) {
            score -= 15.0;
            warnings += 1;
            issues.push("Driver signature enforcement disabled/test-signing".to_string());
        }
        if f.defender_realtime_enabled == Some(false) {
            score -= 8.0;
            warnings += 1;
            issues.push("Defender real-time protection disabled".to_string());
        }
        if f.pnp_error_count > 0 {
            score -= (f.pnp_error_count as f32 * 8.0).min(24.0);
            warnings += 1;
            issues.push(format!("{} PnP driver error(s)", f.pnp_error_count));
        }
    }

    if let Some(o) = os {
        if o.whea_hardware_errors_30d > 0 {
            score -= 35.0;
            fails += 1;
            critical_issues.push(CriticalIssue {
                source: "windows_event_logs".to_string(),
                category: InspectionCategory::FirmwareSoftware,
                title: "WHEA Hardware Error Events Logged".to_string(),
                detail: format!("{} WHEA error(s) in past 30 days.", o.whea_hardware_errors_30d),
                severity: Severity::Critical,
            });
            issues.push(format!("{} WHEA hardware error(s)", o.whea_hardware_errors_30d));
        }
        if o.bsod_events_1001_30d > 0 {
            score -= (o.bsod_events_1001_30d as f32 * 10.0).min(25.0);
            warnings += 1;
            issues.push(format!("{} BSOD event(s) (30d)", o.bsod_events_1001_30d));
        }
        if o.unexpected_shutdowns_41_30d > 1 {
            score -= 8.0;
            warnings += 1;
            issues.push(format!("{} unexpected shutdown(s) ID 41", o.unexpected_shutdowns_41_30d));
        }
    }

    let clamped = score.clamp(0.0, 100.0);
    CategoryScoreBreakdown {
        category: InspectionCategory::FirmwareSoftware,
        configured_weight,
        effective_weight_pct: 0.0,
        score: Some(clamped),
        status_summary: if fails > 0 {
            "FAIL"
        } else if warnings > 0 {
            "WARNING"
        } else {
            "PASS"
        }
        .to_string(),
        tested_count: 1,
        passed_count: usize::from(fails == 0 && warnings == 0),
        warning_count: warnings,
        failed_count: fails,
        skipped_count: 0,
        not_available_count: 0,
        contains_estimates: false,
        explanation: if issues.is_empty() {
            format!("Firmware, security, drivers, and 30-day event logs healthy -> {clamped:.1}/100.")
        } else {
            format!("Deductions for: {} -> {clamped:.1}/100.", issues.join(", "))
        },
    }
}

fn weighted_subset_avg(cats: &[CategoryScoreBreakdown], subset: &[InspectionCategory]) -> f32 {
    let mut w_sum = 0.0_f32;
    let mut s_sum = 0.0_f32;
    for c in cats {
        if subset.contains(&c.category)
            && let Some(sc) = c.score
        {
            w_sum += f32::from(c.configured_weight);
            s_sum += sc * f32::from(c.configured_weight);
        }
    }
    if w_sum > 0.0 { s_sum / w_sum } else { 0.0 }
}

fn compute_battery_index(
    input: &ScoringInput<'_>,
    cats: &[CategoryScoreBreakdown],
) -> Option<f32> {
    if let Some(d) = input
        .diagnostics
        .iter()
        .find(|d| d.module_id == "battery_diagnostics")
    {
        if d.status == TestStatus::NotAvailable {
            return None;
        }
        if let Some(hp) = d.details.get("health_percent").and_then(|v| v.as_f64()) {
            return Some((hp as f32).clamp(0.0, 100.0));
        }
    }
    if let Some(inv) = input.inventory {
        if !inv.battery.present {
            return None;
        }
        if let Some(hp) = inv.battery.health_percent {
            return Some(hp.clamp(0.0, 100.0));
        }
    }
    cats.iter()
        .find(|c| c.category == InspectionCategory::Battery)
        .and_then(|c| c.score)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn make_diag(
        module_id: &str,
        cat: InspectionCategory,
        status: TestStatus,
        severity: Severity,
    ) -> DiagnosticOutcome {
        DiagnosticOutcome {
            id: "1".into(),
            module_id: module_id.into(),
            category: cat,
            target_key: "t".into(),
            status,
            severity,
            confidence: ConfidenceLevel::High,
            summary: format!("{module_id} {status:?}"),
            details: serde_json::json!({}),
            limitations: vec![],
            executed_at: Utc::now(),
            duration_ms: 10,
        }
    }

    #[test]
    fn skipped_test_never_gets_full_marks_or_completeness() {
        let weights = ScoringWeightsConfig::default();
        let diags = vec![
            make_diag("cpu_diagnostics", InspectionCategory::Cpu, TestStatus::Pass, Severity::Info),
            make_diag("port_usb", InspectionCategory::PortsConnectivity, TestStatus::Skipped, Severity::Info),
        ];
        let res = compute_scores(&ScoringInput {
            inventory: None,
            diagnostics: &diags,
            physical_items: &[],
            firmware_report: None,
            os_report: None,
            weights: &weights,
            expected_total_checks: 10,
        });
        assert!((res.inspection_completeness_pct - 10.0).abs() < 0.01);
        let ports = res
            .categories
            .iter()
            .find(|c| c.category == InspectionCategory::PortsConnectivity);
        assert!(ports.is_some_and(|p| p.score.is_none()));
    }

    #[test]
    fn critical_failure_caps_overall_score_and_surfaces_issue() {
        let weights = ScoringWeightsConfig::default();
        let diags = vec![
            make_diag("cpu_diagnostics", InspectionCategory::Cpu, TestStatus::Pass, Severity::Info),
            make_diag("gpu_diagnostics", InspectionCategory::Gpu, TestStatus::Pass, Severity::Info),
            make_diag("ram_diagnostics", InspectionCategory::Ram, TestStatus::Pass, Severity::Info),
            make_diag("storage_diagnostics", InspectionCategory::Storage, TestStatus::Fail, Severity::Critical),
        ];
        let res = compute_scores(&ScoringInput {
            inventory: None,
            diagnostics: &diags,
            physical_items: &[],
            firmware_report: None,
            os_report: None,
            weights: &weights,
            expected_total_checks: 4,
        });
        assert_eq!(res.critical_issues.len(), 1);
        assert!(res.overall_health_score <= 49.0);
    }

    #[test]
    fn missing_battery_re_normalizes_without_penalizing_desktop() {
        let weights = ScoringWeightsConfig::default();
        let diags = vec![
            make_diag("cpu_diagnostics", InspectionCategory::Cpu, TestStatus::Pass, Severity::Info),
            make_diag("battery_diagnostics", InspectionCategory::Battery, TestStatus::NotAvailable, Severity::Info),
        ];
        let res = compute_scores(&ScoringInput {
            inventory: None,
            diagnostics: &diags,
            physical_items: &[],
            firmware_report: None,
            os_report: None,
            weights: &weights,
            expected_total_checks: 2,
        });
        assert!((res.overall_health_score - 100.0).abs() < 0.01);
        assert!(res.battery_health_score.is_none());
    }
}
