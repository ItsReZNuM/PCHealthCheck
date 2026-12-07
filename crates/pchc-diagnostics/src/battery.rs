use std::time::{Duration, Instant};

use chrono::Utc;
use pchc_core::{
    ConfidenceLevel, DiagnosticOutcome, InspectionCategory, Severity, TestStatus,
};
use pchc_hal::{BatteryLiveSnapshot, BatteryReportHistoryEntry, PlatformTelemetryHal};
use serde::Serialize;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{DiagError, DiagResult};

#[derive(Debug, Clone, Serialize)]
pub struct BatteryDiagnosticReport {
    pub present: bool,
    pub battery_count: u32,
    pub name: Option<String>,
    pub manufacturer: Option<String>,
    pub chemistry: Option<String>,
    pub serial_number: Option<String>,
    pub design_capacity_mwh: Option<u32>,
    pub full_charge_capacity_mwh: Option<u32>,
    pub current_capacity_mwh: Option<u32>,
    pub health_percent: Option<f32>,
    pub wear_percent: Option<f32>,
    pub cycle_count: Option<u32>,
    pub voltage_mv: Option<u32>,
    pub rate_mw: Option<i32>,
    pub temperature_celsius: Option<f32>,
    pub estimated_runtime_mins: Option<u32>,
    pub ac_online: Option<bool>,
    pub charging: Option<bool>,
    pub discharging: Option<bool>,
    pub adapter_assessment: String,
    pub stability_samples: usize,
    pub voltage_jitter_mv: u32,
    pub sudden_drop_detected: bool,
    pub report_history_entries: Vec<BatteryReportHistoryEntry>,
}

pub async fn run_battery_diagnostics(
    hal: &dyn PlatformTelemetryHal,
    observe_secs: u64,
    cancel: CancellationToken,
) -> DiagResult<DiagnosticOutcome> {
    let started = Instant::now();
    if cancel.is_cancelled() {
        return Err(DiagError::Cancelled);
    }

    let first = hal.read_battery_live().await?;
    if !first.present {
        return Ok(DiagnosticOutcome {
            id: Uuid::new_v4().to_string(),
            module_id: "battery_diagnostics".to_string(),
            category: InspectionCategory::Battery,
            target_key: "battery".to_string(),
            status: TestStatus::NotAvailable,
            severity: Severity::Info,
            confidence: ConfidenceLevel::Definitive,
            summary: "No battery detected (desktop or battery disconnected).".to_string(),
            details: serde_json::json!({ "present": false }),
            limitations: vec!["Desktop systems without a battery are classified NOT AVAILABLE, not FAIL.".to_string()],
            executed_at: Utc::now(),
            duration_ms: started.elapsed().as_millis() as u64,
        });
    }

    let mut samples = vec![first.clone()];
    let sample_steps = observe_secs.clamp(1, 10);
    for _ in 0..sample_steps {
        if cancel.is_cancelled() {
            return Err(DiagError::Cancelled);
        }
        tokio::time::sleep(Duration::from_millis(600)).await;
        if let Ok(next) = hal.read_battery_live().await {
            samples.push(next);
        }
    }

    let history = hal.run_battery_report_history().await.unwrap_or_default();
    let latest = samples.last().unwrap_or(&first);

    let (health_pct, wear_pct) = match (latest.full_charge_capacity_mwh, latest.design_capacity_mwh)
    {
        (Some(full), Some(design)) if design > 0 => {
            let h = ((full as f32 / design as f32) * 100.0).min(100.0);
            (Some(h), Some((100.0 - h).max(0.0)))
        }
        _ => (None, None),
    };

    let voltages: Vec<u32> = samples.iter().filter_map(|s| s.voltage_mv).collect();
    let voltage_jitter_mv = match (voltages.iter().min(), voltages.iter().max()) {
        (Some(min_v), Some(max_v)) => max_v - min_v,
        _ => 0,
    };

    // Detect sudden >5% capacity jump across short observation window
    let caps: Vec<u32> = samples.iter().filter_map(|s| s.current_capacity_mwh).collect();
    let sudden_drop_detected = match (caps.first(), caps.last(), latest.full_charge_capacity_mwh) {
        (Some(&c0), Some(&c1), Some(full)) if full > 0 && c0 > c1 => {
            let drop_pct = ((c0 - c1) as f32 / full as f32) * 100.0;
            drop_pct > 5.0
        }
        _ => false,
    };

    let adapter_assessment = classify_adapter_adequacy(latest);
    let report = BatteryDiagnosticReport {
        present: true,
        battery_count: latest.count,
        name: latest.name.clone(),
        manufacturer: latest.manufacturer.clone(),
        chemistry: latest.chemistry.clone(),
        serial_number: latest.serial_number.clone(),
        design_capacity_mwh: latest.design_capacity_mwh,
        full_charge_capacity_mwh: latest.full_charge_capacity_mwh,
        current_capacity_mwh: latest.current_capacity_mwh,
        health_percent: health_pct,
        wear_percent: wear_pct,
        cycle_count: latest.cycle_count,
        voltage_mv: latest.voltage_mv,
        rate_mw: latest.rate_mw,
        temperature_celsius: latest.temperature_celsius,
        estimated_runtime_mins: latest.estimated_runtime_mins,
        ac_online: latest.ac_online,
        charging: latest.charging,
        discharging: latest.discharging,
        adapter_assessment,
        stability_samples: samples.len(),
        voltage_jitter_mv,
        sudden_drop_detected,
        report_history_entries: history,
    };

    let (status, severity, summary) = evaluate_battery_outcome(&report);

    Ok(DiagnosticOutcome {
        id: Uuid::new_v4().to_string(),
        module_id: "battery_diagnostics".to_string(),
        category: InspectionCategory::Battery,
        target_key: "battery".to_string(),
        status,
        severity,
        confidence: if health_pct.is_some() {
            ConfidenceLevel::High
        } else {
            ConfidenceLevel::Medium
        },
        summary,
        details: serde_json::to_value(&report)?,
        limitations: vec![
            "Windows Battery IOCTLs do not expose charger OEM authenticity; verify adapter label manually.".to_string(),
            "Unplug/replug behavior test requires manual confirmation if AC state did not toggle during capture.".to_string(),
        ],
        executed_at: Utc::now(),
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

fn classify_adapter_adequacy(snap: &BatteryLiveSnapshot) -> String {
    match (snap.ac_online, snap.charging, snap.rate_mw) {
        (Some(false), _, _) => "On Battery (AC Adapter Disconnected)".to_string(),
        (Some(true), Some(true), Some(rate)) if rate > 10_000 => {
            format!("AC Online — Charging at {:.1} W (Adequate; OEM authenticity unverified)", rate as f32 / 1000.0)
        }
        (Some(true), Some(true), Some(rate)) if (0..=5_000).contains(&rate) => {
            format!("AC Online — Slow Charge ({:.1} W; verify adapter wattage or near-full trickle)", rate as f32 / 1000.0)
        }
        (Some(true), Some(false), _) => {
            "AC Online — Not Charging (Battery full or charge threshold active)".to_string()
        }
        _ => "Unknown — Manual charger inspection required".to_string(),
    }
}

fn evaluate_battery_outcome(r: &BatteryDiagnosticReport) -> (TestStatus, Severity, String) {
    if r.sudden_drop_detected {
        return (
            TestStatus::Fail,
            Severity::High,
            "Battery capacity dropped suddenly (>5%) during short observation window; cells may be degraded.".to_string(),
        );
    }
    if let Some(temp) = r.temperature_celsius
        && temp >= 50.0
    {
        return (
            TestStatus::Fail,
            Severity::Critical,
            format!("Battery temperature elevated at {temp:.1} °C; stop charging and inspect pack."),
        );
    }
    if let Some(health) = r.health_percent {
        if health < 50.0 {
            return (
                TestStatus::Fail,
                Severity::High,
                format!("Battery health severely degraded ({health:.1}% remaining capacity)."),
            );
        }
        if health < 75.0 {
            return (
                TestStatus::Warning,
                Severity::Medium,
                format!("Battery shows moderate wear ({health:.1}% health, {:.1}% wear).", r.wear_percent.unwrap_or(0.0)),
            );
        }
        return (
            TestStatus::Pass,
            Severity::Info,
            format!(
                "Battery health is {health:.1}% (Cycles: {}, Adapter: {}).",
                r.cycle_count.map(|c| c.to_string()).unwrap_or_else(|| "N/A".into()),
                r.adapter_assessment
            ),
        );
    }

    (
        TestStatus::Warning,
        Severity::Low,
        "Battery detected, but Design/Full capacity telemetry was incomplete.".to_string(),
    )
}
