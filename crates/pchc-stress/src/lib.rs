//! Independent Benchmark & Stress Testing Engine (`pchc-stress`).
//!
//! Enforces:
//! - Explicit user consent before heavy stress workloads
//! - Mutual-exclusion lock preventing distorting concurrent runs
//! - 500ms thermal safety watchdog with automatic temperature cutoff
//! - Pause / Resume / Stop cancellation support

mod gpu_viewport;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use chrono::Utc;
use pchc_core::{
    BenchmarkAndStressRecord, SensorComponent, StressIntensity, StressProgressSnapshot,
    StressRunConfig, StressTestKind, TemperatureSample,
};
use pchc_hal::PlatformTelemetryHal;
use thiserror::Error;
use tokio::sync::{Mutex, RwLock};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum StressError {
    #[error("explicit user consent is required before running heavy stress tests")]
    ConsentRequired,

    #[error("another benchmark or stress test is already running ({0})")]
    ConflictActive(String),

    #[error("stress test aborted: {0}")]
    Aborted(String),
}

pub type StressResult<T> = Result<T, StressError>;

pub struct StressEngine {
    active_lock: Arc<Mutex<Option<StressTestKind>>>,
    paused: Arc<AtomicBool>,
    cancel_token: RwLock<Option<CancellationToken>>,
    progress: Arc<RwLock<StressProgressSnapshot>>,
}

impl Default for StressEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl StressEngine {
    pub fn new() -> Self {
        Self {
            active_lock: Arc::new(Mutex::new(None)),
            paused: Arc::new(AtomicBool::new(false)),
            cancel_token: RwLock::new(None),
            progress: Arc::new(RwLock::new(StressProgressSnapshot {
                running: false,
                paused: false,
                active_kind: None,
                elapsed_secs: 0.0,
                total_secs: 0,
                progress_pct: 0.0,
                latest_cpu_temp_c: None,
                latest_gpu_temp_c: None,
                latest_clock_mhz: None,
                operations_metric: "Idle".to_string(),
                warning_or_abort: None,
            })),
        }
    }

    pub async fn get_progress(&self) -> StressProgressSnapshot {
        self.progress.read().await.clone()
    }

    pub async fn set_paused(&self, pause: bool) {
        self.paused.store(pause, Ordering::SeqCst);
        let mut p = self.progress.write().await;
        p.paused = pause;
    }

    pub async fn stop_active(&self) -> bool {
        if let Some(tok) = self.cancel_token.read().await.as_ref() {
            tok.cancel();
            true
        } else {
            false
        }
    }

    /// Executes a controlled benchmark or stress test with thermal watchdog and conflict lock.
    pub async fn run_stress_or_benchmark(
        &self,
        hal: &dyn PlatformTelemetryHal,
        config: StressRunConfig,
    ) -> StressResult<(BenchmarkAndStressRecord, Vec<TemperatureSample>)> {
        let is_heavy = matches!(
            config.kind,
            StressTestKind::CpuStress
                | StressTestKind::GpuStress
                | StressTestKind::ThermalCombinedStress
                | StressTestKind::BatteryDischargeMonitor
        );
        if is_heavy && !config.user_consented {
            return Err(StressError::ConsentRequired);
        }

        // Mutual-exclusion resource lock (Section 22)
        {
            let mut lock = self.active_lock.lock().await;
            if let Some(existing) = *lock {
                return Err(StressError::ConflictActive(format!("{existing:?}")));
            }
            *lock = Some(config.kind);
        }

        let res = self.execute_locked(hal, config).await;

        // Always release resource lock and reset progress running flag
        *self.active_lock.lock().await = None;
        *self.cancel_token.write().await = None;
        self.paused.store(false, Ordering::SeqCst);
        {
            let mut p = self.progress.write().await;
            p.running = false;
            p.paused = false;
        }
        res
    }

    async fn execute_locked(
        &self,
        hal: &dyn PlatformTelemetryHal,
        config: StressRunConfig,
    ) -> StressResult<(BenchmarkAndStressRecord, Vec<TemperatureSample>)> {
        let cancel = CancellationToken::new();
        *self.cancel_token.write().await = Some(cancel.clone());
        self.paused.store(false, Ordering::SeqCst);

        let duration_secs = config.duration_secs.clamp(2, 1800);
        let intensity_threads = match config.intensity {
            StressIntensity::Low => (rayon::current_num_threads() / 2).max(1),
            StressIntensity::Medium => (rayon::current_num_threads() * 3 / 4).max(1),
            StressIntensity::High => rayon::current_num_threads().max(1),
        };
        let intensity_level = match config.intensity {
            StressIntensity::Low => 1u32,
            StressIntensity::Medium => 2u32,
            StressIntensity::High => 3u32,
        };

        {
            let mut p = self.progress.write().await;
            *p = StressProgressSnapshot {
                running: true,
                paused: false,
                active_kind: Some(config.kind),
                elapsed_secs: 0.0,
                total_secs: duration_secs,
                progress_pct: 0.0,
                latest_cpu_temp_c: None,
                latest_gpu_temp_c: None,
                latest_clock_mhz: None,
                operations_metric: "Starting workload...".to_string(),
                warning_or_abort: None,
            };
        }

        let ops_counter = Arc::new(AtomicU64::new(0));
        let worker_cancel = cancel.clone();
        let worker_paused = Arc::clone(&self.paused);
        let worker_ops = Arc::clone(&ops_counter);

        let cpu_worker = if matches!(
            config.kind,
            StressTestKind::CpuStress | StressTestKind::ThermalCombinedStress | StressTestKind::RamStress
        ) {
            let is_ram = config.kind == StressTestKind::RamStress;
            Some(std::thread::spawn(move || {
                run_cpu_or_ram_stress_loop(
                    duration_secs,
                    intensity_threads,
                    is_ram,
                    worker_paused,
                    worker_cancel,
                    worker_ops,
                );
            }))
        } else {
            None
        };

        let gpu_frames = Arc::new(AtomicU64::new(0));
        let gpu_viewport_handle = if config.launch_visual_gpu_window
            && matches!(
                config.kind,
                StressTestKind::GpuStress | StressTestKind::ThermalCombinedStress
            ) {
            Some(gpu_viewport::spawn_gpu_stress_viewport(
                duration_secs,
                intensity_level,
                Arc::clone(&self.paused),
                cancel.clone(),
                Arc::clone(&gpu_frames),
            ))
        } else {
            None
        };

        let mut samples = Vec::new();
        let mut aborted_reason: Option<String> = None;
        let started = Instant::now();
        let mut active_secs = 0.0_f64;
        let mut last_tick = Instant::now();
        let mut last_wall = Utc::now();
        let mut sleep_suspend_gaps = 0u32;
        let mut sleep_excluded_secs = 0.0_f64;

        while active_secs < duration_secs as f64 {
            if cancel.is_cancelled() {
                aborted_reason = Some("Stopped by user".to_string());
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;

            let now_inst = Instant::now();
            let dt = now_inst.duration_since(last_tick).as_secs_f64();
            last_tick = now_inst;

            let now_wall = Utc::now();
            let wall_dt = (now_wall - last_wall).num_milliseconds() as f64 / 1000.0;
            last_wall = now_wall;

            let (counted_dt, sleep_detected) = classify_tick_delta(dt, wall_dt);
            if sleep_detected {
                sleep_suspend_gaps += 1;
                sleep_excluded_secs += (dt.max(wall_dt) - counted_dt).max(0.0);
            }
            if !self.paused.load(Ordering::Relaxed) {
                active_secs += counted_dt;
            }

            let cpu_t = hal.sample_cpu_telemetry().await.ok();
            let gpu_t = hal.sample_gpu_telemetry().await.unwrap_or_default();

            let cpu_temp = cpu_t.as_ref().and_then(|c| c.acpi_temp_celsius);
            let cpu_clk = cpu_t.as_ref().and_then(|c| c.current_clock_mhz);
            let gpu_temp = gpu_t.iter().filter_map(|g| g.temp_celsius).reduce(f32::max);

            let now_utc = Utc::now();
            if let Some(ref ct) = cpu_t {
                samples.push(TemperatureSample {
                    sampled_at: now_utc,
                    sensor_id: "stress:cpu".to_string(),
                    sensor_label: "CPU Thermal/Clock".to_string(),
                    component: SensorComponent::Cpu,
                    value_celsius: ct.acpi_temp_celsius,
                    fan_rpm: None,
                    power_watts: ct.package_power_watts,
                    clock_mhz: ct.current_clock_mhz,
                    throttling_flags: ct.perf_limit_pct.map(|v| format!("Limit={v:.0}%")),
                });
            }
            for g in &gpu_t {
                samples.push(TemperatureSample {
                    sampled_at: now_utc,
                    sensor_id: format!("stress:gpu:{}", g.adapter_index),
                    sensor_label: g.name.clone(),
                    component: SensorComponent::Gpu,
                    value_celsius: g.temp_celsius,
                    fan_rpm: g.fan_rpm,
                    power_watts: g.power_watts,
                    clock_mhz: g.core_clock_mhz.map(|c| c as f32),
                    throttling_flags: (!g.throttling_reasons.is_empty())
                        .then(|| g.throttling_reasons.join(", ")),
                });
            }

            // Thermal safety watchdog cutoff!
            if let Some(t) = cpu_temp
                && t >= config.max_temp_cutoff_c
            {
                let msg = format!(
                    "Thermal safety cutoff triggered: CPU temp {t:.1} °C >= {:.1} °C limit",
                    config.max_temp_cutoff_c
                );
                aborted_reason = Some(msg);
                cancel.cancel();
                break;
            }
            if let Some(t) = gpu_temp
                && t >= config.max_temp_cutoff_c
            {
                let msg = format!(
                    "Thermal safety cutoff triggered: GPU temp {t:.1} °C >= {:.1} °C limit",
                    config.max_temp_cutoff_c
                );
                aborted_reason = Some(msg);
                cancel.cancel();
                break;
            }

            let ops_now = ops_counter.load(Ordering::Relaxed);
            let frames_now = gpu_frames.load(Ordering::Relaxed);
            let metric_str = if frames_now > 0 {
                format!("{frames_now} 3D frames rendered · {ops_now} M-ops")
            } else {
                format!("{ops_now} M-ops completed")
            };

            let mut p = self.progress.write().await;
            p.elapsed_secs = active_secs.min(duration_secs as f64);
            p.progress_pct = ((active_secs / duration_secs as f64) * 100.0).clamp(0.0, 100.0) as f32;
            p.latest_cpu_temp_c = cpu_temp;
            p.latest_gpu_temp_c = gpu_temp;
            p.latest_clock_mhz = cpu_clk;
            p.operations_metric = metric_str;
            p.warning_or_abort = aborted_reason.clone().or_else(|| {
                (sleep_suspend_gaps > 0).then(|| {
                    format!(
                        "System sleep/suspend detected ({sleep_suspend_gaps} gap); suspend time excluded from active workload."
                    )
                })
            });
        }

        cancel.cancel();
        if let Some(h) = cpu_worker {
            let _ = h.join();
        }
        if let Some(vh) = gpu_viewport_handle {
            let _ = vh.join();
        }

        let peak_cpu = samples
            .iter()
            .filter(|s| s.component == SensorComponent::Cpu)
            .filter_map(|s| s.value_celsius)
            .reduce(f32::max);
        let peak_gpu = samples
            .iter()
            .filter(|s| s.component == SensorComponent::Gpu)
            .filter_map(|s| s.value_celsius)
            .reduce(f32::max);

        let total_ops = ops_counter.load(Ordering::Relaxed);
        let total_frames = gpu_frames.load(Ordering::Relaxed);
        let eff_secs = active_secs.max(0.5);
        let avg_gpu_fps = total_frames as f64 / eff_secs;
        let cpu_mops_per_sec = total_ops as f64 / eff_secs;
        let assessment = build_stress_assessment(
            avg_gpu_fps,
            cpu_mops_per_sec,
            total_frames,
            peak_cpu,
            peak_gpu,
            aborted_reason.as_deref(),
        );

        let record = BenchmarkAndStressRecord {
            id: Uuid::new_v4().to_string(),
            engine_type: if is_stress_kind(config.kind) {
                "Stress".to_string()
            } else {
                "Benchmark".to_string()
            },
            test_name: format!("{:?}", config.kind),
            config: serde_json::to_value(&config).unwrap_or_default(),
            metrics: serde_json::json!({
                "total_mops": total_ops,
                "cpu_mops_per_sec": (cpu_mops_per_sec * 10.0).round() / 10.0,
                "gpu_frames_rendered": total_frames,
                "avg_gpu_fps": (avg_gpu_fps * 10.0).round() / 10.0,
                "peak_cpu_temp_c": peak_cpu,
                "peak_gpu_temp_c": peak_gpu,
                "samples_collected": samples.len(),
                "effective_active_secs": (active_secs * 10.0).round() / 10.0,
                "sleep_suspend_gaps": sleep_suspend_gaps,
                "sleep_excluded_secs": sleep_excluded_secs,
                "performance_assessment": assessment,
            }),
            reference_comparison: Some(assessment),
            aborted_reason,
            executed_at: Utc::now(),
            duration_ms: started.elapsed().as_millis() as u64,
        };

        Ok((record, samples))
    }
}

fn is_stress_kind(kind: StressTestKind) -> bool {
    !matches!(kind, StressTestKind::StorageBenchmark)
}

fn build_stress_assessment(
    avg_gpu_fps: f64,
    cpu_mops_per_sec: f64,
    total_frames: u64,
    peak_cpu: Option<f32>,
    peak_gpu: Option<f32>,
    aborted_reason: Option<&str>,
) -> String {
    if let Some(reason) = aborted_reason {
        return format!(
            "Aborted ({reason}) · Peak CPU: {} · Peak GPU: {}",
            peak_cpu.map(|t| format!("{t:.1} C")).unwrap_or_else(|| "N/A".into()),
            peak_gpu.map(|t| format!("{t:.1} C")).unwrap_or_else(|| "N/A".into())
        );
    }
    let gpu_tier = if total_frames == 0 {
        "GPU viewport not active"
    } else if avg_gpu_fps >= 60.0 {
        "High-End Gaming / Workstation GPU"
    } else if avg_gpu_fps >= 30.0 {
        "Mid-Range Gaming GPU"
    } else if avg_gpu_fps >= 12.0 {
        "Entry / Integrated GPU"
    } else {
        "Low-Power / Basic Display Adapter"
    };
    let thermal_verdict = match (peak_cpu, peak_gpu) {
        (Some(c), _) if c >= 92.0 => "Hot CPU under load (check thermal paste/cooling)",
        (_, Some(g)) if g >= 88.0 => "Hot GPU under load (check fans/airflow)",
        (Some(_), _) | (_, Some(_)) => "Thermals stable under heavy load",
        (None, None) => "Completed cleanly (no thermal sensor reported)",
    };
    format!(
        "{gpu_tier} ({avg_gpu_fps:.1} avg FPS) · CPU: {cpu_mops_per_sec:.1} M-ops/s · {thermal_verdict}"
    )
}

/// Detects abnormally long gaps across a 500ms tick caused by system sleep/suspend.
/// Returns `(counted_active_secs, sleep_detected)` so sleep duration never falsely completes a test.
pub fn classify_tick_delta(monotonic_dt_secs: f64, wall_dt_secs: f64) -> (f64, bool) {
    if monotonic_dt_secs > 5.0 || wall_dt_secs > 5.0 {
        (0.5, true)
    } else {
        (monotonic_dt_secs.max(0.0), false)
    }
}

fn run_cpu_or_ram_stress_loop(
    duration_secs: u64,
    threads: usize,
    ram_mode: bool,
    paused: Arc<AtomicBool>,
    cancel: CancellationToken,
    ops_counter: Arc<AtomicU64>,
) {
    let deadline = Instant::now() + Duration::from_secs(duration_secs + 3600);
    if let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(threads).build() {
        pool.scope(|s| {
            for tid in 0..threads {
                let c = cancel.clone();
                let p = Arc::clone(&paused);
                let ops = Arc::clone(&ops_counter);
                s.spawn(move |_| {
                    let mut buf = if ram_mode {
                        vec![0xA5A5_5A5A_u64; 1024 * 1024] // 8 MB per thread
                    } else {
                        Vec::new()
                    };
                    let mut x = (tid as u64).wrapping_add(0x9E37_79B9);
                    while !c.is_cancelled() && Instant::now() < deadline {
                        if p.load(Ordering::Relaxed) {
                            std::thread::sleep(Duration::from_millis(80));
                            continue;
                        }
                        if ram_mode && !buf.is_empty() {
                            for slot in buf.iter_mut().step_by(8) {
                                *slot = slot.wrapping_add(x);
                            }
                            ops.fetch_add(1, Ordering::Relaxed);
                        } else {
                            let mut f = (x as f64) * 1e-6 + 1.0;
                            for i in 0..800_000u64 {
                                x = x.wrapping_mul(6364136223846793005).wrapping_add(i);
                                f = f.mul_add(1.0000003, (i as f64 * 0.001).sin()).abs().sqrt() + 0.5;
                            }
                            std::hint::black_box(x ^ f.to_bits());
                            ops.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use pchc_core::{InspectionProfile, StorageSmartSnapshot};
    use pchc_hal::{
        BatteryLiveSnapshot, BatteryReportHistoryEntry, CpuTelemetrySnapshot, GpuTelemetrySnapshot,
        HalError,
    };

    struct HotMockHal {
        temp_c: f32,
    }

    #[async_trait]
    impl PlatformTelemetryHal for HotMockHal {
        async fn sample_cpu_telemetry(&self) -> Result<CpuTelemetrySnapshot, HalError> {
            Ok(CpuTelemetrySnapshot {
                total_usage_pct: Some(100.0),
                per_core_usage_pct: vec![],
                current_clock_mhz: Some(3500.0),
                max_clock_mhz: Some(4000.0),
                perf_limit_pct: Some(100.0),
                acpi_temp_celsius: Some(self.temp_c),
                package_power_watts: None,
                note: None,
            })
        }
        async fn sample_gpu_telemetry(&self) -> Result<Vec<GpuTelemetrySnapshot>, HalError> {
            Ok(vec![])
        }
        async fn read_storage_smart(&self) -> Result<Vec<StorageSmartSnapshot>, HalError> {
            Ok(vec![])
        }
        async fn read_battery_live(&self) -> Result<BatteryLiveSnapshot, HalError> {
            Ok(BatteryLiveSnapshot {
                present: false,
                count: 0,
                name: None,
                manufacturer: None,
                chemistry: None,
                serial_number: None,
                ac_online: Some(true),
                charging: None,
                discharging: None,
                critical: None,
                voltage_mv: None,
                rate_mw: None,
                current_capacity_mwh: None,
                design_capacity_mwh: None,
                full_charge_capacity_mwh: None,
                cycle_count: None,
                temperature_celsius: None,
                estimated_runtime_mins: None,
                notes: vec![],
            })
        }
        async fn run_battery_report_history(
            &self,
        ) -> Result<Vec<BatteryReportHistoryEntry>, HalError> {
            Ok(vec![])
        }
        async fn run_elevated_storage_smart(&self) -> Result<Vec<StorageSmartSnapshot>, HalError> {
            Ok(vec![])
        }
    }

    #[tokio::test]
    async fn heavy_stress_rejects_without_user_consent() {
        let engine = StressEngine::new();
        let hal = HotMockHal { temp_c: 55.0 };
        let res = engine
            .run_stress_or_benchmark(
                &hal,
                StressRunConfig {
                    kind: StressTestKind::CpuStress,
                    profile: InspectionProfile::StandardInspection,
                    duration_secs: 2,
                    intensity: StressIntensity::Low,
                    max_temp_cutoff_c: 95.0,
                    user_consented: false,
                    launch_visual_gpu_window: false,
                },
            )
            .await;
        assert!(matches!(res, Err(StressError::ConsentRequired)));
    }

    #[tokio::test]
    async fn thermal_watchdog_aborts_above_cutoff() {
        let engine = StressEngine::new();
        let hal = HotMockHal { temp_c: 99.0 };
        let res = engine
            .run_stress_or_benchmark(
                &hal,
                StressRunConfig {
                    kind: StressTestKind::CpuStress,
                    profile: InspectionProfile::StandardInspection,
                    duration_secs: 5,
                    intensity: StressIntensity::Low,
                    max_temp_cutoff_c: 90.0,
                    user_consented: true,
                    launch_visual_gpu_window: false,
                },
            )
            .await;
        assert!(res.is_ok());
        if let Ok((rec, _)) = res {
            assert!(
                rec.aborted_reason
                    .as_deref()
                    .unwrap_or("")
                    .contains("Thermal safety cutoff")
            );
        }
    }

    #[test]
    fn sleep_gap_detection_excludes_suspend_time_from_active_duration() {
        let (normal_dt, normal_sleep) = classify_tick_delta(0.51, 0.51);
        assert!(!normal_sleep);
        assert!((normal_dt - 0.51).abs() < 1e-6);

        // System wakes up after 45 seconds of sleep (either QPC or UTC jumped)
        let (wake_dt, wake_sleep) = classify_tick_delta(0.52, 45.0);
        assert!(wake_sleep);
        assert!((wake_dt - 0.5).abs() < 1e-6);

        let (qpc_wake_dt, qpc_wake_sleep) = classify_tick_delta(120.0, 120.0);
        assert!(qpc_wake_sleep);
        assert!((qpc_wake_dt - 0.5).abs() < 1e-6);
    }

    #[test]
    fn heavy_3d_wgsl_shader_compiles_on_wgpu_if_adapter_present() {
        let instance = wgpu::Instance::default();
        if let Some(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
            && let Ok((device, _queue)) = pollster::block_on(adapter.request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("wgsl_validate"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::downlevel_defaults(),
                    memory_hints: wgpu::MemoryHints::Performance,
                },
                None,
            ))
        {
            let _module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("validate_heavy_3d"),
                source: wgpu::ShaderSource::Wgsl(gpu_viewport::HEAVY_3D_STRESS_WGSL.into()),
            });
        }
    }
}
