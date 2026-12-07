use std::time::{Duration, Instant};

use chrono::Utc;
use pchc_core::{
    ConfidenceLevel, CoolingAssessment, CoolingReport, DiagnosticOutcome, InspectionCategory,
    SensorComponent, Severity, TemperatureSample, TestStatus,
};
use pchc_hal::PlatformTelemetryHal;
use serde::Serialize;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{DiagError, DiagResult};

#[derive(Debug, Clone, Serialize)]
pub struct ThermalDiagnosticOutput {
    pub cooling_report: CoolingReport,
    pub samples: Vec<TemperatureSample>,
}

pub async fn run_thermal_and_cooling_diagnostics(
    hal: &dyn PlatformTelemetryHal,
    cancel: CancellationToken,
) -> DiagResult<(DiagnosticOutcome, Vec<TemperatureSample>)> {
    let started = Instant::now();
    if cancel.is_cancelled() {
        return Err(DiagError::Cancelled);
    }

    let mut samples = Vec::new();
    let mut cpu_temps = Vec::new();
    let mut gpu_temps = Vec::new();
    let mut ssd_temps = Vec::new();
    let mut gpu_fans = Vec::new();
    let mut cpu_clocks = Vec::new();
    let mut throttling_seen = false;

    for _ in 0..4 {
        if cancel.is_cancelled() {
            return Err(DiagError::Cancelled);
        }
        let now = Utc::now();

        if let Ok(cpu) = hal.sample_cpu_telemetry().await {
            if let Some(t) = cpu.acpi_temp_celsius {
                cpu_temps.push(t);
            }
            if let Some(c) = cpu.current_clock_mhz {
                cpu_clocks.push(c);
            }
            if cpu.perf_limit_pct.is_some_and(|p| p < 82.0) {
                throttling_seen = true;
            }
            samples.push(TemperatureSample {
                sampled_at: now,
                sensor_id: "cpu:acpi".to_string(),
                sensor_label: "CPU ACPI Thermal Zone".to_string(),
                component: SensorComponent::Cpu,
                value_celsius: cpu.acpi_temp_celsius,
                fan_rpm: None,
                power_watts: cpu.package_power_watts,
                clock_mhz: cpu.current_clock_mhz,
                throttling_flags: cpu.perf_limit_pct.map(|p| format!("PerfLimit={p:.0}%")),
            });
        }

        if let Ok(gpus) = hal.sample_gpu_telemetry().await {
            for gpu in gpus {
                if let Some(t) = gpu.temp_celsius {
                    gpu_temps.push(t);
                }
                if let Some(f) = gpu.fan_rpm.or(gpu.fan_speed_pct) {
                    gpu_fans.push(f);
                }
                if !gpu.throttling_reasons.is_empty() {
                    throttling_seen = true;
                }
                samples.push(TemperatureSample {
                    sampled_at: now,
                    sensor_id: format!("gpu:{}", gpu.adapter_index),
                    sensor_label: gpu.name.clone(),
                    component: SensorComponent::Gpu,
                    value_celsius: gpu.temp_celsius,
                    fan_rpm: gpu.fan_rpm,
                    power_watts: gpu.power_watts,
                    clock_mhz: gpu.core_clock_mhz.map(|c| c as f32),
                    throttling_flags: (!gpu.throttling_reasons.is_empty())
                        .then(|| gpu.throttling_reasons.join(", ")),
                });
            }
        }

        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    if let Ok(drives) = hal.read_storage_smart().await {
        let now = Utc::now();
        for d in drives {
            if let Some(t) = d.temperature_celsius {
                ssd_temps.push(t as f32);
            }
            samples.push(TemperatureSample {
                sampled_at: now,
                sensor_id: format!("storage:{}", d.device_index),
                sensor_label: d.model,
                component: SensorComponent::Storage,
                value_celsius: d.temperature_celsius.map(|t| t as f32),
                fan_rpm: None,
                power_watts: None,
                clock_mhz: None,
                throttling_flags: None,
            });
        }
    }

    if let Ok(bat) = hal.read_battery_live().await
        && bat.present
    {
        samples.push(TemperatureSample {
            sampled_at: Utc::now(),
            sensor_id: "battery:0".to_string(),
            sensor_label: bat.name.unwrap_or_else(|| "System Battery".to_string()),
            component: SensorComponent::Battery,
            value_celsius: bat.temperature_celsius,
            fan_rpm: None,
            power_watts: bat.rate_mw.map(|r| r as f32 / 1000.0),
            clock_mhz: None,
            throttling_flags: None,
        });
    }

    let cooling_report = classify_cooling_state(CoolingInputs {
        cpu_temps: &cpu_temps,
        gpu_temps: &gpu_temps,
        ssd_temps: &ssd_temps,
        fan_readings: &gpu_fans,
        cpu_clocks: &cpu_clocks,
        throttling_seen,
    });

    let (status, severity) = match cooling_report.assessment {
        CoolingAssessment::CoolingPerformanceAppearsNormal => (TestStatus::Pass, Severity::Info),
        CoolingAssessment::PossibleCoolingDegradation
        | CoolingAssessment::AbnormalTemperatureBehavior => (TestStatus::Warning, Severity::Medium),
        CoolingAssessment::PossibleFanMalfunction => (TestStatus::Fail, Severity::High),
        CoolingAssessment::InsufficientSensorData
        | CoolingAssessment::ManualInspectionRequired => (TestStatus::Warning, Severity::Low),
    };

    let output = ThermalDiagnosticOutput {
        cooling_report: cooling_report.clone(),
        samples: samples.clone(),
    };

    let outcome = DiagnosticOutcome {
        id: Uuid::new_v4().to_string(),
        module_id: "thermal_cooling_diagnostics".to_string(),
        category: InspectionCategory::ThermalCooling,
        target_key: "thermal".to_string(),
        status,
        severity,
        confidence: cooling_report.confidence,
        summary: format!(
            "{} — {}",
            cooling_report.assessment.label(),
            cooling_report.reasons.join(" ")
        ),
        details: serde_json::to_value(&output)?,
        limitations: cooling_report.caveats.clone(),
        executed_at: Utc::now(),
        duration_ms: started.elapsed().as_millis() as u64,
    };

    Ok((outcome, samples))
}

pub struct CoolingInputs<'a> {
    pub cpu_temps: &'a [f32],
    pub gpu_temps: &'a [f32],
    pub ssd_temps: &'a [f32],
    pub fan_readings: &'a [u32],
    pub cpu_clocks: &'a [f32],
    pub throttling_seen: bool,
}

/// Deterministic 6-state cooling classifier (Section 16).
pub fn classify_cooling_state(inp: CoolingInputs<'_>) -> CoolingReport {
    let mut all_temps = Vec::new();
    all_temps.extend_from_slice(inp.cpu_temps);
    all_temps.extend_from_slice(inp.gpu_temps);

    let mut metrics_used = Vec::new();
    if !inp.cpu_temps.is_empty() {
        metrics_used.push("CPU ACPI Thermal".to_string());
    }
    if !inp.gpu_temps.is_empty() {
        metrics_used.push("GPU Thermal".to_string());
    }
    if !inp.ssd_temps.is_empty() {
        metrics_used.push("Storage SMART Thermal".to_string());
    }
    if !inp.fan_readings.is_empty() {
        metrics_used.push("Fan Speed Telemetry".to_string());
    }

    let idle_temp = all_temps.first().copied();
    let peak_temp = all_temps.iter().copied().reduce(f32::max);
    let min_temp = all_temps.iter().copied().reduce(f32::min);
    let clock_drop = match (inp.cpu_clocks.first(), inp.cpu_clocks.last()) {
        (Some(&s), Some(&e)) if s > 0.0 => Some(((s - e) / s * 100.0).max(0.0)),
        _ => None,
    };

    let caveats = vec![
        "Diagnostic never assumes dust buildup or degraded thermal paste without direct physical inspection.".to_string(),
        "Full thermal characterization requires sustained stress testing (Phase 5).".to_string(),
    ];

    // 1. Insufficient Sensor Data
    if all_temps.is_empty() && inp.ssd_temps.is_empty() {
        return CoolingReport {
            assessment: CoolingAssessment::InsufficientSensorData,
            confidence: ConfidenceLevel::Low,
            idle_temp_c: None,
            peak_load_temp_c: None,
            temp_rise_rate_c_per_sec: None,
            clock_drop_percent: clock_drop,
            fan_response_observed: None,
            metrics_used,
            reasons: vec!["No CPU or GPU thermal sensors were accessible via Windows user-mode APIs.".to_string()],
            caveats,
        };
    }

    // 2. Manual Inspection Required (only SSD temp or single static reading without fan/CPU/GPU)
    if all_temps.is_empty() {
        return CoolingReport {
            assessment: CoolingAssessment::ManualInspectionRequired,
            confidence: ConfidenceLevel::Low,
            idle_temp_c: inp.ssd_temps.first().copied(),
            peak_load_temp_c: inp.ssd_temps.iter().copied().reduce(f32::max),
            temp_rise_rate_c_per_sec: None,
            clock_drop_percent: clock_drop,
            fan_response_observed: None,
            metrics_used,
            reasons: vec!["CPU/GPU temperature & fan telemetry unavailable; verify airflow, exhaust heat, and fan acoustics manually.".to_string()],
            caveats,
        };
    }

    let peak = peak_temp.unwrap_or(0.0);
    let fan_zero_under_heat = peak >= 75.0
        && !inp.fan_readings.is_empty()
        && inp.fan_readings.iter().all(|&r| r == 0);

    // 3. Possible Fan Malfunction
    if fan_zero_under_heat {
        return CoolingReport {
            assessment: CoolingAssessment::PossibleFanMalfunction,
            confidence: ConfidenceLevel::High,
            idle_temp_c: idle_temp,
            peak_load_temp_c: peak_temp,
            temp_rise_rate_c_per_sec: None,
            clock_drop_percent: clock_drop,
            fan_response_observed: Some(false),
            metrics_used,
            reasons: vec![format!("Peak temperature reached {peak:.1} °C while reported fan speed remained 0 RPM/%.")],
            caveats,
        };
    }

    // 4. Abnormal Temperature Behavior (sensor spike, impossible <5C or >105C, or erratic >25C jump in 2s)
    let erratic_jump = match (min_temp, peak_temp) {
        (Some(lo), Some(hi)) => (hi - lo) > 25.0 && all_temps.len() <= 8,
        _ => false,
    };
    if peak > 105.0 || min_temp.is_some_and(|t| t < 5.0) || erratic_jump {
        return CoolingReport {
            assessment: CoolingAssessment::AbnormalTemperatureBehavior,
            confidence: ConfidenceLevel::Medium,
            idle_temp_c: idle_temp,
            peak_load_temp_c: peak_temp,
            temp_rise_rate_c_per_sec: None,
            clock_drop_percent: clock_drop,
            fan_response_observed: (!inp.fan_readings.is_empty()).then_some(true),
            metrics_used,
            reasons: vec![format!("Observed out-of-range or erratic thermal behavior (min {:?} °C, max {peak:.1} °C).", min_temp)],
            caveats,
        };
    }

    // 5. Possible Cooling Degradation
    if peak >= 88.0 || inp.throttling_seen || clock_drop.is_some_and(|d| d > 18.0) {
        return CoolingReport {
            assessment: CoolingAssessment::PossibleCoolingDegradation,
            confidence: ConfidenceLevel::Medium,
            idle_temp_c: idle_temp,
            peak_load_temp_c: peak_temp,
            temp_rise_rate_c_per_sec: None,
            clock_drop_percent: clock_drop,
            fan_response_observed: (!inp.fan_readings.is_empty()).then_some(true),
            metrics_used,
            reasons: vec![format!("Elevated thermal envelope ({peak:.1} °C) or throttling observed; inspect heatsink airflow/fan behavior under sustained stress.")],
            caveats,
        };
    }

    // 6. Cooling Performance Appears Normal
    CoolingReport {
        assessment: CoolingAssessment::CoolingPerformanceAppearsNormal,
        confidence: if inp.cpu_temps.is_empty() || inp.gpu_temps.is_empty() {
            ConfidenceLevel::Medium
        } else {
            ConfidenceLevel::High
        },
        idle_temp_c: idle_temp,
        peak_load_temp_c: peak_temp,
        temp_rise_rate_c_per_sec: None,
        clock_drop_percent: clock_drop,
        fan_response_observed: (!inp.fan_readings.is_empty()).then_some(true),
        metrics_used,
        reasons: vec![format!("Observed temperatures remained controlled (peak {peak:.1} °C) with no throttling detected.")],
        caveats,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooling_classifier_covers_all_six_states() {
        let insuff = classify_cooling_state(CoolingInputs {
            cpu_temps: &[],
            gpu_temps: &[],
            ssd_temps: &[],
            fan_readings: &[],
            cpu_clocks: &[],
            throttling_seen: false,
        });
        assert_eq!(insuff.assessment, CoolingAssessment::InsufficientSensorData);

        let manual = classify_cooling_state(CoolingInputs {
            cpu_temps: &[],
            gpu_temps: &[],
            ssd_temps: &[38.0],
            fan_readings: &[],
            cpu_clocks: &[],
            throttling_seen: false,
        });
        assert_eq!(manual.assessment, CoolingAssessment::ManualInspectionRequired);

        let fan_fail = classify_cooling_state(CoolingInputs {
            cpu_temps: &[80.0],
            gpu_temps: &[],
            ssd_temps: &[],
            fan_readings: &[0, 0],
            cpu_clocks: &[],
            throttling_seen: false,
        });
        assert_eq!(fan_fail.assessment, CoolingAssessment::PossibleFanMalfunction);

        let abnormal = classify_cooling_state(CoolingInputs {
            cpu_temps: &[40.0, 72.0],
            gpu_temps: &[],
            ssd_temps: &[],
            fan_readings: &[40],
            cpu_clocks: &[],
            throttling_seen: false,
        });
        assert_eq!(abnormal.assessment, CoolingAssessment::AbnormalTemperatureBehavior);

        let degraded = classify_cooling_state(CoolingInputs {
            cpu_temps: &[89.0, 91.0],
            gpu_temps: &[],
            ssd_temps: &[],
            fan_readings: &[85],
            cpu_clocks: &[3800.0, 2900.0],
            throttling_seen: true,
        });
        assert_eq!(degraded.assessment, CoolingAssessment::PossibleCoolingDegradation);

        let normal = classify_cooling_state(CoolingInputs {
            cpu_temps: &[45.0, 52.0],
            gpu_temps: &[44.0, 55.0],
            ssd_temps: &[36.0],
            fan_readings: &[35],
            cpu_clocks: &[3600.0, 3580.0],
            throttling_seen: false,
        });
        assert_eq!(normal.assessment, CoolingAssessment::CoolingPerformanceAppearsNormal);
    }
}
