use pchc_core::{
    ConfidenceLevel, DiagnosticOutcome, OsHealthReport, PhysicalConditionSeverity,
    PhysicalInspectionEntry, RefurbishmentFinding, SpecMismatch, SystemInventory,
};

pub struct RefurbishmentInput<'a> {
    pub inventory: Option<&'a SystemInventory>,
    pub mismatches: &'a [SpecMismatch],
    pub diagnostics: &'a [DiagnosticOutcome],
    pub physical_items: &'a [PhysicalInspectionEntry],
    pub os_health: Option<&'a OsHealthReport>,
    pub repair_documentation_notes: &'a [String],
}

/// Evaluates refurbishment, component replacement likelihood, and usage history
/// strictly from observed evidence—never asserting unverified service as fact (Section 21).
pub fn assess_refurbishment_history(input: RefurbishmentInput<'_>) -> Vec<RefurbishmentFinding> {
    let mut findings = Vec::new();

    // 1. Spec & Serial Discrepancies
    if !input.mismatches.is_empty() {
        let ev = input
            .mismatches
            .iter()
            .map(|m| format!("{}: advertised '{}' vs actual '{}'", m.field, m.advertised_value, m.actual_value))
            .collect();
        findings.push(RefurbishmentFinding {
            area: "Hardware Specification Discrepancy".to_string(),
            assessment: "One or more detected components differ from the advertised model baseline.".to_string(),
            evidence: ev,
            confidence: ConfidenceLevel::High,
            technical_explanation: "System inventory read from SMBIOS/CPUID/DXGI diverges from expected configuration.".to_string(),
            error_margin_note: "Could result from CTO/custom OEM build options, aftermarket upgrade, or listing error rather than unauthorized tampering.".to_string(),
            recommended_followup: "Compare chassis bottom label/SKU sticker against BIOS System Information.".to_string(),
        });
    }

    if let Some(inv) = input.inventory
        && (inv.system.serial_number.is_none() || inv.motherboard.serial_number.is_none())
    {
            findings.push(RefurbishmentFinding {
                area: "Firmware Serial Completeness".to_string(),
                assessment: "System or baseboard serial number is missing or set to an OEM placeholder.".to_string(),
                evidence: vec![
                    format!("System Serial: {:?}", inv.system.serial_number),
                    format!("Motherboard Serial: {:?}", inv.motherboard.serial_number),
                ],
                confidence: ConfidenceLevel::Medium,
                technical_explanation: "Replacement service motherboards or reflashed DMI regions sometimes leave generic OEM strings.".to_string(),
                error_margin_note: "Some budget OEMs omit baseboard serials from factory SMBIOS even on untouched units.".to_string(),
            recommended_followup: "Verify physical serial sticker on bottom cover and inside battery bay.".to_string(),
        });
    }

    // 2. Physical Signs of Opening / Repair / Liquid / Swelling
    let repair_signs: Vec<&PhysicalInspectionEntry> = input
        .physical_items
        .iter()
        .filter(|p| {
            matches!(
                p.item_key.as_str(),
                "screw_condition" | "opening_marks" | "part_replacement_signs" | "liquid_signs" | "corrosion" | "battery_swelling"
            ) && !matches!(p.severity, PhysicalConditionSeverity::None | PhysicalConditionSeverity::Skipped)
        })
        .collect();

    if !repair_signs.is_empty() {
        let ev = repair_signs
            .iter()
            .map(|p| format!("{} -> {:?} ({})", p.label, p.severity, p.notes))
            .collect();
        findings.push(RefurbishmentFinding {
            area: "Physical Opening & Service Indicators".to_string(),
            assessment: "Physical inspection recorded indicators of prior opening, part wear/replacement, or environmental exposure.".to_string(),
            evidence: ev,
            confidence: ConfidenceLevel::High,
            technical_explanation: "Tool marks, mismatched/stripped fasteners, or corrosion residues directly reflect physical intervention or exposure.".to_string(),
            error_margin_note: "Routine RAM/SSD upgrades leave screw marks without indicating motherboard repair.".to_string(),
            recommended_followup: "Inspect internal warranty seals, heatsink screws, and motherboard for flux residue if feasible.".to_string(),
        });
    }

    // 3. Cross-check SSD Power-On Hours vs Battery Cycles (Replacement Likelihood)
    let storage_diag = input
        .diagnostics
        .iter()
        .find(|d| d.module_id == "storage_diagnostics");
    let battery_diag = input
        .diagnostics
        .iter()
        .find(|d| d.module_id == "battery_diagnostics");

    let max_ssd_poh: Option<u64> = storage_diag
        .and_then(|d| d.details.get("drives"))
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .filter_map(|drv| drv.get("power_on_hours").and_then(|x| x.as_u64()))
                .max()
        });
    let total_host_writes_gb: Option<u64> = storage_diag
        .and_then(|d| d.details.get("drives"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|drv| drv.get("host_writes_gb").and_then(|x| x.as_u64()))
                .sum()
        });

    let bat_cycles = battery_diag
        .and_then(|d| d.details.get("cycle_count"))
        .and_then(|v| v.as_u64())
        .or_else(|| input.inventory.and_then(|i| i.battery.cycle_count.map(u64::from)));
    let bat_health = battery_diag
        .and_then(|d| d.details.get("health_percent"))
        .and_then(|v| v.as_f64())
        .or_else(|| input.inventory.and_then(|i| i.battery.health_percent.map(f64::from)));

    if let Some(poh) = max_ssd_poh {
        let mut ev = vec![format!("Storage Power-On Hours: {poh} h")];
        if let Some(w) = total_host_writes_gb
            && w > 0
        {
            ev.push(format!("Storage Total Host Writes: {w} GB"));
        }
        if let Some(c) = bat_cycles {
            ev.push(format!("Battery Cycle Count: {c}"));
        }
        if let Some(h) = bat_health {
            ev.push(format!("Battery Health: {h:.1}%"));
        }

        if poh > 1500 && bat_cycles.is_some_and(|c| c <= 10) && bat_health.is_some_and(|h| h >= 95.0) {
            findings.push(RefurbishmentFinding {
                area: "Possible Battery Replacement vs Drive Age".to_string(),
                assessment: "Storage drive shows substantial prior runtime while battery exhibits near-new cycle count and capacity.".to_string(),
                evidence: ev,
                confidence: ConfidenceLevel::Medium,
                technical_explanation: "A laptop used >1,500 hours on AC/battery typically accumulates more wear/cycles unless the battery was replaced or the unit stayed docked with charge limiting.".to_string(),
                error_margin_note: "Cannot confirm whether the battery is a fresh OEM replacement, aftermarket pack, or lightly cycled AC-docked battery.".to_string(),
                recommended_followup: "Check battery manufacture date/serial via BIOS/physical label.".to_string(),
            });
        } else if poh < 50 && input.inventory.is_some_and(|i| i.battery.cycle_count.unwrap_or(0) > 80) {
            findings.push(RefurbishmentFinding {
                area: "Possible Storage Drive Replacement".to_string(),
                assessment: "Installed SSD/HDD has very low power-on hours compared to higher battery cycle count.".to_string(),
                evidence: ev,
                confidence: ConfidenceLevel::Medium,
                technical_explanation: "Refurbishers frequently install a new SSD into an older laptop chassis.".to_string(),
                error_margin_note: "Low POH can also occur if the user recently upgraded storage.".to_string(),
                recommended_followup: "Verify SSD capacity and model match expected refurbishment spec.".to_string(),
            });
        } else {
            findings.push(RefurbishmentFinding {
                area: "Usage & Wear Consistency".to_string(),
                assessment: "Observed storage runtime and battery wear metrics are broadly consistent with normal usage.".to_string(),
                evidence: ev,
                confidence: ConfidenceLevel::Medium,
                technical_explanation: "No stark age divergence was found between available SMART power-on hours and battery counters.".to_string(),
                error_margin_note: "Refurbished parts with reset or swapped counters cannot be ruled out purely from software telemetry.".to_string(),
                recommended_followup: "Correlate with physical chassis wear and screw condition.".to_string(),
            });
        }
    }

    // 4. Thermal / Cooling Assessment Observation
    if let Some(therm) = input
        .diagnostics
        .iter()
        .find(|d| d.module_id == "thermal_cooling_diagnostics")
    {
        findings.push(RefurbishmentFinding {
            area: "Thermal & Cooling Behavior".to_string(),
            assessment: therm.summary.clone(),
            evidence: vec![format!("Thermal Status: {:?}", therm.status)],
            confidence: therm.confidence,
            technical_explanation: "Derived strictly from observed temperature, throttling, and fan telemetry.".to_string(),
            error_margin_note: "Software telemetry cannot prove whether thermal paste was recently replaced or dust is present inside heatsink fins.".to_string(),
            recommended_followup: "Perform sustained stress test and physical exhaust/fan inspection if elevated temperatures occur.".to_string(),
        });
    }

    // 5. OS Hardware Fault Logs (WHEA)
    if let Some(os) = input.os_health
        && (os.whea_hardware_errors_30d > 0 || os.disk_fs_errors_30d > 0)
    {
        findings.push(RefurbishmentFinding {
            area: "Recent Hardware Fault Events in OS Logs".to_string(),
            assessment: "Windows Event Logs recorded hardware (WHEA) or storage subsystem error events in the past 30 days.".to_string(),
            evidence: vec![
                format!("WHEA Hardware Errors (30d): {}", os.whea_hardware_errors_30d),
                format!("Disk/NTFS Errors (30d): {}", os.disk_fs_errors_30d),
            ],
            confidence: ConfidenceLevel::High,
            technical_explanation: "WHEA events originate from CPU/PCIe/memory machine-check hardware errors.".to_string(),
            error_margin_note: "An older Windows installation carried over from another machine can retain historical logs.".to_string(),
            recommended_followup: "Run extended CPU/GPU/Storage stress tests and inspect timestamps.".to_string(),
        });
    }

    // 6. User-Provided Repair Documentation
    if !input.repair_documentation_notes.is_empty() {
        findings.push(RefurbishmentFinding {
            area: "User-Provided Service Documentation".to_string(),
            assessment: "Technician/seller repair documentation notes were attached to this inspection.".to_string(),
            evidence: input.repair_documentation_notes.to_vec(),
            confidence: ConfidenceLevel::High,
            technical_explanation: "Directly recorded by the inspector from provided invoices or service logs.".to_string(),
            error_margin_note: "Relies on accuracy of external documentation provided.".to_string(),
            recommended_followup: "Retain invoice/photo references inside the session evidence archive.".to_string(),
        });
    }

    if findings.is_empty() {
        findings.push(RefurbishmentFinding {
            area: "Insufficient History Data".to_string(),
            assessment: "Run Storage SMART, Battery, Thermal, and Physical Inspection modules to populate refurbishment history evidence.".to_string(),
            evidence: vec![],
            confidence: ConfidenceLevel::Low,
            technical_explanation: "History assessment correlates hardware counters with physical inspection findings.".to_string(),
            error_margin_note: "No unverified assumptions are made when evidence modules have not been executed.".to_string(),
            recommended_followup: "Complete Core Diagnostics and Physical Inspection first.".to_string(),
        });
    }

    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use pchc_core::{InspectionCategory, Severity, TestStatus};

    #[test]
    fn detects_battery_replacement_likelihood_without_asserting_fact() {
        let storage_diag = DiagnosticOutcome {
            id: "1".into(),
            module_id: "storage_diagnostics".into(),
            category: InspectionCategory::Storage,
            target_key: "storage".into(),
            status: TestStatus::Pass,
            severity: Severity::Info,
            confidence: ConfidenceLevel::High,
            summary: "ok".into(),
            details: serde_json::json!({
                "drives": [{ "power_on_hours": 2400, "host_writes_gb": 12000 }]
            }),
            limitations: vec![],
            executed_at: Utc::now(),
            duration_ms: 10,
        };
        let battery_diag = DiagnosticOutcome {
            id: "2".into(),
            module_id: "battery_diagnostics".into(),
            category: InspectionCategory::Battery,
            target_key: "battery".into(),
            status: TestStatus::Pass,
            severity: Severity::Info,
            confidence: ConfidenceLevel::High,
            summary: "ok".into(),
            details: serde_json::json!({ "cycle_count": 3, "health_percent": 99.0 }),
            limitations: vec![],
            executed_at: Utc::now(),
            duration_ms: 10,
        };

        let res = assess_refurbishment_history(RefurbishmentInput {
            inventory: None,
            mismatches: &[],
            diagnostics: &[storage_diag, battery_diag],
            physical_items: &[],
            os_health: None,
            repair_documentation_notes: &[],
        });
        assert!(res.iter().any(|f| f.area.contains("Battery Replacement")));
        assert!(res.iter().all(|f| !f.error_margin_note.is_empty()));
    }
}
