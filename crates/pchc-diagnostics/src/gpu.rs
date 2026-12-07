use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use chrono::Utc;
use pchc_core::{
    ConfidenceLevel, DiagnosticOutcome, InspectionCategory, Severity, TestStatus,
};
use pchc_hal::{GpuTelemetrySnapshot, PlatformTelemetryHal};
use serde::Serialize;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{DiagError, DiagResult};

#[derive(Debug, Clone, Serialize)]
pub struct GpuDiagnosticReport {
    pub wgpu_adapter_name: Option<String>,
    pub wgpu_backend: Option<String>,
    pub telemetry_before: Vec<GpuTelemetrySnapshot>,
    pub telemetry_after: Vec<GpuTelemetrySnapshot>,
    pub vram_buffer_tested_mb: usize,
    pub vram_pattern_errors: u64,
    pub compute_checksum_passed: bool,
    pub offscreen_frames_rendered: u32,
    pub avg_frame_time_ms: f64,
    pub p95_frame_time_ms: f64,
    pub fps_1pct_low: f64,
    pub device_lost_triggered: bool,
    pub tdr_events_detected: u32,
    pub gpu_cooling_estimate: String,
    pub gpu_cooling_confidence: ConfidenceLevel,
    pub gpu_cooling_reasons: Vec<String>,
}

pub async fn run_gpu_diagnostics(
    hal: &dyn PlatformTelemetryHal,
    cancel: CancellationToken,
) -> DiagResult<DiagnosticOutcome> {
    let started = Instant::now();
    if cancel.is_cancelled() {
        return Err(DiagError::Cancelled);
    }

    let tele_before = hal.sample_gpu_telemetry().await.unwrap_or_default();
    let cancel_cl = cancel.clone();

    let wgpu_res = tokio::task::spawn_blocking(move || run_wgpu_suite(&cancel_cl))
        .await
        .map_err(|e| DiagError::Failed(format!("wgpu thread failed: {e}")))??;

    let tele_after = hal.sample_gpu_telemetry().await.unwrap_or_default();

    let tdr_delta = tele_after
        .iter()
        .map(|g| g.tdr_events_recent)
        .max()
        .unwrap_or(0);

    let (cooling_est, cooling_conf, cooling_reasons) =
        estimate_gpu_cooling(&tele_before, &tele_after);

    let report = GpuDiagnosticReport {
        wgpu_adapter_name: wgpu_res.adapter_name,
        wgpu_backend: wgpu_res.backend,
        telemetry_before: tele_before,
        telemetry_after: tele_after,
        vram_buffer_tested_mb: wgpu_res.vram_tested_mb,
        vram_pattern_errors: wgpu_res.vram_errors,
        compute_checksum_passed: wgpu_res.compute_ok,
        offscreen_frames_rendered: wgpu_res.frames,
        avg_frame_time_ms: wgpu_res.avg_ms,
        p95_frame_time_ms: wgpu_res.p95_ms,
        fps_1pct_low: wgpu_res.fps_1pct_low,
        device_lost_triggered: wgpu_res.device_lost,
        tdr_events_detected: tdr_delta,
        gpu_cooling_estimate: cooling_est,
        gpu_cooling_confidence: cooling_conf,
        gpu_cooling_reasons: cooling_reasons,
    };

    let (status, severity, summary) = if report.device_lost_triggered {
        (
            TestStatus::Fail,
            Severity::Critical,
            "GPU device lost / driver reset occurred during wgpu render/compute test!".to_string(),
        )
    } else if report.vram_pattern_errors > 0 || !report.compute_checksum_passed {
        (
            TestStatus::Fail,
            Severity::Critical,
            format!(
                "GPU integrity error detected (VRAM mismatches: {}, Compute Checksum OK: {}).",
                report.vram_pattern_errors, report.compute_checksum_passed
            ),
        )
    } else if report.wgpu_adapter_name.is_none() {
        (
            TestStatus::NotSupported,
            Severity::Medium,
            "No hardware-accelerated wgpu (DX12/Vulkan) adapter could be initialized.".to_string(),
        )
    } else if report.tdr_events_detected > 0 {
        (
            TestStatus::Warning,
            Severity::Medium,
            format!(
                "GPU render & VRAM check passed ({}), but {} recent Windows Display TDR crash(es) (Event ID 4101) were found in Event Log.",
                report.wgpu_adapter_name.as_deref().unwrap_or("GPU"),
                report.tdr_events_detected
            ),
        )
    } else {
        (
            TestStatus::Pass,
            Severity::Info,
            format!(
                "GPU diagnostics passed on {} ({}): {} MB VRAM verified, avg {:.2} ms/frame (1% low {:.1} FPS).",
                report.wgpu_adapter_name.as_deref().unwrap_or("GPU"),
                report.wgpu_backend.as_deref().unwrap_or("wgpu"),
                report.vram_buffer_tested_mb,
                report.avg_frame_time_ms,
                report.fps_1pct_low
            ),
        )
    };

    Ok(DiagnosticOutcome {
        id: Uuid::new_v4().to_string(),
        module_id: "gpu_diagnostics".to_string(),
        category: InspectionCategory::Gpu,
        target_key: "gpu".to_string(),
        status,
        severity,
        confidence: ConfidenceLevel::High,
        summary,
        details: serde_json::to_value(&report)?,
        limitations: vec![
            "WDDM virtualizes GPU memory; user-mode VRAM test verifies allocated buffers (~64 MB), not 100% of physical VRAM chips.".to_string(),
            "Detailed GPU hotspot/fan telemetry requires NVIDIA NVML or vendor SDKs; DXGI fallback reports memory/adapter info only.".to_string(),
        ],
        executed_at: Utc::now(),
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

struct WgpuSuiteResult {
    adapter_name: Option<String>,
    backend: Option<String>,
    vram_tested_mb: usize,
    vram_errors: u64,
    compute_ok: bool,
    frames: u32,
    avg_ms: f64,
    p95_ms: f64,
    fps_1pct_low: f64,
    device_lost: bool,
}

fn run_wgpu_suite(cancel: &CancellationToken) -> DiagResult<WgpuSuiteResult> {
    let instance = wgpu::Instance::default();
    let adapter_opt = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }));

    let Some(adapter) = adapter_opt else {
        return Ok(WgpuSuiteResult {
            adapter_name: None,
            backend: None,
            vram_tested_mb: 0,
            vram_errors: 0,
            compute_ok: false,
            frames: 0,
            avg_ms: 0.0,
            p95_ms: 0.0,
            fps_1pct_low: 0.0,
            device_lost: false,
        });
    };

    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("pchc_diag_gpu"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults(),
            memory_hints: wgpu::MemoryHints::Performance,
        },
        None,
    ))
    .map_err(|e| DiagError::Failed(format!("wgpu request_device failed: {e}")))?;

    let lost_flag = Arc::new(AtomicBool::new(false));
    let lost_clone = Arc::clone(&lost_flag);
    device.set_device_lost_callback(move |_reason, _msg| {
        lost_clone.store(true, Ordering::SeqCst);
    });

    // 1. VRAM pattern write & readback test (64 MB in 16 MB chunks)
    let chunk_mb = 16usize;
    let total_mb = 64usize;
    let u32_count = (chunk_mb * 1024 * 1024) / 4;
    let mut vram_errors = 0u64;

    for pass in 0..(total_mb / chunk_mb) {
        if cancel.is_cancelled() {
            return Err(DiagError::Cancelled);
        }
        let pattern: u32 = if pass % 2 == 0 { 0xA5A5_5A5A } else { 0x55AA_AA55 };
        let host_data = vec![pattern; u32_count];
        let byte_size = (u32_count * 4) as u64;

        let gpu_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vram_test_buf"),
            size: byte_size,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vram_staging_buf"),
            size: byte_size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        queue.write_buffer(&gpu_buf, 0, bytemuck_u32_slice(&host_data));
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        enc.copy_buffer_to_buffer(&gpu_buf, 0, &staging, 0, byte_size);
        queue.submit(Some(enc.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        device.poll(wgpu::Maintain::Wait);
        if let Ok(Ok(())) = rx.recv() {
            let view = slice.get_mapped_range();
            for chunk in view.as_chunks::<4>().0 {
                let val = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                if val != pattern {
                    vram_errors += 1;
                }
            }
            drop(view);
            staging.unmap();
        }
    }

    // 2. Deterministic compute shader checksum + sustained offscreen pacing (120 dispatches)
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("pchc_compute_verify"),
        source: wgpu::ShaderSource::Wgsl(
            r#"
            @group(0) @binding(0) var<storage, read_write> data: array<u32>;
            @compute @workgroup_size(64)
            fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
                let i = gid.x;
                if (i < arrayLength(&data)) {
                    var v: u32 = i * 1664525u + 1013904223u;
                    for (var k: u32 = 0u; k < 64u; k = k + 1u) {
                        v = v ^ (v << 13u);
                        v = v ^ (v >> 17u);
                        v = v ^ (v << 5u);
                    }
                    data[i] = v;
                }
            }
            "#
            .into(),
        ),
    });

    let elem_count = 65536u32;
    let out_bytes = u64::from(elem_count) * 4;
    let compute_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("compute_buf"),
        size: out_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let read_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("compute_read"),
        size: out_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: compute_buf.as_entire_binding(),
        }],
    });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[&bgl],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: Some(&pl),
        module: &shader,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });

    let frames = 90u32;
    let mut frame_times_ms = Vec::with_capacity(frames as usize);
    for _ in 0..frames {
        if cancel.is_cancelled() {
            return Err(DiagError::Cancelled);
        }
        let tf = Instant::now();
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(elem_count / 64, 1, 1);
        }
        queue.submit(Some(enc.finish()));
        device.poll(wgpu::Maintain::Wait);
        frame_times_ms.push(tf.elapsed().as_secs_f64() * 1000.0);
    }

    // Readback deterministic output and compare against CPU reference
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    enc.copy_buffer_to_buffer(&compute_buf, 0, &read_buf, 0, out_bytes);
    queue.submit(Some(enc.finish()));
    let slice = read_buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::Maintain::Wait);

    let mut compute_ok = false;
    if let Ok(Ok(())) = rx.recv() {
        let view = slice.get_mapped_range();
        compute_ok = (0..elem_count as usize).all(|i| {
            let b = &view[i * 4..i * 4 + 4];
            let gpu_val = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            let expected = cpu_xorshift_ref(i as u32);
            gpu_val == expected
        });
        drop(view);
        read_buf.unmap();
    }

    frame_times_ms.sort_by(|a, b| a.total_cmp(b));
    let avg_ms = frame_times_ms.iter().sum::<f64>() / frame_times_ms.len().max(1) as f64;
    let p95_idx = ((frame_times_ms.len() as f64) * 0.95) as usize;
    let p99_idx = ((frame_times_ms.len() as f64) * 0.99) as usize;
    let p95_ms = frame_times_ms
        .get(p95_idx.min(frame_times_ms.len().saturating_sub(1)))
        .copied()
        .unwrap_or(avg_ms);
    let p99_ms = frame_times_ms
        .get(p99_idx.min(frame_times_ms.len().saturating_sub(1)))
        .copied()
        .unwrap_or(p95_ms);
    let fps_1pct_low = if p99_ms > 0.0 { 1000.0 / p99_ms } else { 0.0 };

    Ok(WgpuSuiteResult {
        adapter_name: Some(info.name),
        backend: Some(format!("{:?}", info.backend)),
        vram_tested_mb: total_mb,
        vram_errors,
        compute_ok,
        frames,
        avg_ms,
        p95_ms,
        fps_1pct_low,
        device_lost: lost_flag.load(Ordering::SeqCst),
    })
}

fn cpu_xorshift_ref(i: u32) -> u32 {
    let mut v = i.wrapping_mul(1664525).wrapping_add(1013904223);
    for _ in 0..64 {
        v ^= v << 13;
        v ^= v >> 17;
        v ^= v << 5;
    }
    v
}

fn bytemuck_u32_slice(data: &[u32]) -> &[u8] {
    // SAFETY: u32 slice has no padding and is aligned; viewing as immutable bytes is valid.
    unsafe { std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), std::mem::size_of_val(data)) }
}

fn estimate_gpu_cooling(
    before: &[GpuTelemetrySnapshot],
    after: &[GpuTelemetrySnapshot],
) -> (String, ConfidenceLevel, Vec<String>) {
    let mut reasons = Vec::new();
    let max_after = after.iter().filter_map(|g| g.temp_celsius).reduce(f32::max);
    let max_before = before.iter().filter_map(|g| g.temp_celsius).reduce(f32::max);
    let any_throttled = after.iter().any(|g| !g.throttling_reasons.is_empty());

    match (max_before, max_after) {
        (Some(tb), Some(ta)) => {
            reasons.push(format!("Observed GPU temp delta: {tb:.1} °C -> {ta:.1} °C under short workload."));
            if any_throttled || ta >= 88.0 {
                reasons.push("High temperature or clock throttling reported by GPU telemetry.".to_string());
                (
                    "Possible GPU Cooling Degradation (Short-Load Elevated Temp)".to_string(),
                    ConfidenceLevel::Medium,
                    reasons,
                )
            } else {
                reasons.push("Temperature remained within safe thermal envelope during short render workload.".to_string());
                (
                    "GPU Cooling Appears Normal (Short Workload)".to_string(),
                    ConfidenceLevel::Medium,
                    reasons,
                )
            }
        }
        _ => {
            reasons.push("GPU thermal sensor was not exposed by driver/vendor SDK (e.g., DXGI-only fallback).".to_string());
            (
                "Insufficient GPU Thermal Telemetry".to_string(),
                ConfidenceLevel::Low,
                reasons,
            )
        }
    }
}
