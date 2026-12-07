use std::time::{Duration, Instant};

use chrono::Utc;
use pchc_core::{
    ConfidenceLevel, DiagnosticOutcome, InspectionCategory, Severity, SystemInventory, TestStatus,
};
use pchc_hal::PlatformTelemetryHal;
use rayon::prelude::*;
use serde::Serialize;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{DiagError, DiagResult};

#[derive(Debug, Clone, Serialize)]
pub struct CpuDiagnosticReport {
    pub single_core_int_mops: f64,
    pub single_core_fp_mflops: f64,
    pub multi_core_int_mops: f64,
    pub multi_core_fp_mflops: f64,
    pub multi_single_scaling: f64,
    pub l1_latency_ns: f64,
    pub l2_latency_ns: f64,
    pub l3_latency_ns: f64,
    pub dram_latency_ns: f64,
    pub sustained_start_mhz: Option<f32>,
    pub sustained_end_mhz: Option<f32>,
    pub clock_drop_percent: Option<f32>,
    pub acpi_peak_temp_c: Option<f32>,
    pub throttling_detected: bool,
    pub reference_tier: String,
    pub reference_note: String,
}

pub async fn run_cpu_diagnostics(
    hal: &dyn PlatformTelemetryHal,
    inventory: Option<&SystemInventory>,
    cancel: CancellationToken,
) -> DiagResult<DiagnosticOutcome> {
    let started = Instant::now();
    if cancel.is_cancelled() {
        return Err(DiagError::Cancelled);
    }

    let baseline_tele = hal.sample_cpu_telemetry().await.ok();
    let cancel_compute = cancel.clone();

    let compute = tokio::task::spawn_blocking(move || run_cpu_compute_kernels(&cancel_compute))
        .await
        .map_err(|e| DiagError::Failed(format!("CPU compute task failed: {e}")))??;

    // Sustained stability check (~2.4s load while sampling telemetry)
    let mut clock_samples = Vec::new();
    let mut temp_samples = Vec::new();
    let mut perf_limits = Vec::new();

    if let Some(ref bt) = baseline_tele {
        if let Some(c) = bt.current_clock_mhz {
            clock_samples.push(c);
        }
        if let Some(t) = bt.acpi_temp_celsius {
            temp_samples.push(t);
        }
    }

    for _ in 0..4 {
        if cancel.is_cancelled() {
            return Err(DiagError::Cancelled);
        }
        let c_tok = cancel.clone();
        let burn_handle = tokio::task::spawn_blocking(move || {
            burn_multicore_window(Duration::from_millis(450), &c_tok)
        });
        let tele = hal.sample_cpu_telemetry().await.ok();
        let _ = burn_handle.await;

        if let Some(t) = tele {
            if let Some(clk) = t.current_clock_mhz {
                clock_samples.push(clk);
            }
            if let Some(tmp) = t.acpi_temp_celsius {
                temp_samples.push(tmp);
            }
            if let Some(lim) = t.perf_limit_pct {
                perf_limits.push(lim);
            }
        }
    }

    let start_clk = clock_samples.first().copied();
    let end_clk = clock_samples.last().copied();
    let clock_drop_pct = match (start_clk, end_clk) {
        (Some(s), Some(e)) if s > 0.0 => Some(((s - e) / s * 100.0).max(0.0)),
        _ => None,
    };
    let peak_temp = temp_samples.into_iter().reduce(f32::max);
    let min_perf_limit = perf_limits.into_iter().reduce(f32::min);

    let throttling_detected = clock_drop_pct.is_some_and(|d| d > 18.0)
        || min_perf_limit.is_some_and(|l| l < 82.0)
        || peak_temp.is_some_and(|t| t >= 95.0);

    let logical_threads = inventory
        .and_then(|i| i.cpu.logical_threads)
        .unwrap_or_else(|| std::thread::available_parallelism().map(|p| p.get() as u32).unwrap_or(1));
    let chassis = inventory
        .and_then(|i| i.system.chassis_type.as_deref())
        .unwrap_or("Unknown");
    let (reference_tier, reference_note) =
        classify_reference_tier(compute.single_core_int_mops, compute.multi_core_int_mops, logical_threads, chassis);

    let report = CpuDiagnosticReport {
        single_core_int_mops: compute.single_core_int_mops,
        single_core_fp_mflops: compute.single_core_fp_mflops,
        multi_core_int_mops: compute.multi_core_int_mops,
        multi_core_fp_mflops: compute.multi_core_fp_mflops,
        multi_single_scaling: if compute.single_core_int_mops > 0.0 {
            compute.multi_core_int_mops / compute.single_core_int_mops
        } else {
            0.0
        },
        l1_latency_ns: compute.l1_ns,
        l2_latency_ns: compute.l2_ns,
        l3_latency_ns: compute.l3_ns,
        dram_latency_ns: compute.dram_ns,
        sustained_start_mhz: start_clk,
        sustained_end_mhz: end_clk,
        clock_drop_percent: clock_drop_pct,
        acpi_peak_temp_c: peak_temp,
        throttling_detected,
        reference_tier,
        reference_note,
    };

    let (status, severity, summary) = if throttling_detected {
        (
            TestStatus::Warning,
            Severity::Medium,
            format!(
                "CPU compute passed ({:.0} MOPS 1T / {:.0} MOPS nT), but throttling or clock drop ({:.1}%) was observed under sustained load.",
                report.single_core_int_mops,
                report.multi_core_int_mops,
                clock_drop_pct.unwrap_or(0.0)
            ),
        )
    } else {
        (
            TestStatus::Pass,
            Severity::Info,
            format!(
                "CPU compute & cache tests passed ({:.0} MOPS 1T / {:.0} MOPS nT, {:.1}x scaling, L1 {:.1}ns / DRAM {:.1}ns).",
                report.single_core_int_mops,
                report.multi_core_int_mops,
                report.multi_single_scaling,
                report.l1_latency_ns,
                report.dram_latency_ns
            ),
        )
    };

    let mut limitations = vec![
        "Windows user-mode cannot read per-core Intel/AMD DTS MSRs without a kernel driver; ACPI thermal zone is optional.".to_string(),
    ];
    if peak_temp.is_none() {
        limitations.push("CPU ACPI temperature sensor was not exposed on this machine.".to_string());
    }

    Ok(DiagnosticOutcome {
        id: Uuid::new_v4().to_string(),
        module_id: "cpu_diagnostics".to_string(),
        category: InspectionCategory::Cpu,
        target_key: "cpu".to_string(),
        status,
        severity,
        confidence: if peak_temp.is_some() {
            ConfidenceLevel::High
        } else {
            ConfidenceLevel::Medium
        },
        summary,
        details: serde_json::to_value(&report)?,
        limitations,
        executed_at: Utc::now(),
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

struct CpuComputeRaw {
    single_core_int_mops: f64,
    single_core_fp_mflops: f64,
    multi_core_int_mops: f64,
    multi_core_fp_mflops: f64,
    l1_ns: f64,
    l2_ns: f64,
    l3_ns: f64,
    dram_ns: f64,
}

fn run_cpu_compute_kernels(cancel: &CancellationToken) -> DiagResult<CpuComputeRaw> {
    if cancel.is_cancelled() {
        return Err(DiagError::Cancelled);
    }

    // Pin single-core test to core 0 if available
    if let Some(ids) = core_affinity::get_core_ids()
        && let Some(first) = ids.first()
    {
        let _ = core_affinity::set_for_current(*first);
    }

    let single_int = measure_int_mops(12_000_000);
    let single_fp = measure_fp_mflops(12_000_000);
    if cancel.is_cancelled() {
        return Err(DiagError::Cancelled);
    }

    let threads = rayon::current_num_threads().max(1);
    let t_int = Instant::now();
    let int_ops_total: u64 = (0..threads)
        .into_par_iter()
        .map(|seed| int_kernel(12_000_000, seed as u64 + 1))
        .sum();
    let multi_int = (int_ops_total as f64 / 1_000_000.0) / t_int.elapsed().as_secs_f64().max(1e-6);

    let t_fp = Instant::now();
    let fp_ops_total: u64 = (0..threads)
        .into_par_iter()
        .map(|seed| fp_kernel(12_000_000, seed as f64 + 1.0))
        .sum();
    let multi_fp = (fp_ops_total as f64 / 1_000_000.0) / t_fp.elapsed().as_secs_f64().max(1e-6);

    if cancel.is_cancelled() {
        return Err(DiagError::Cancelled);
    }

    let l1_ns = pointer_chase_latency_ns(16 * 1024, 400_000);
    let l2_ns = pointer_chase_latency_ns(256 * 1024, 300_000);
    let l3_ns = pointer_chase_latency_ns(4 * 1024 * 1024, 200_000);
    let dram_ns = pointer_chase_latency_ns(48 * 1024 * 1024, 150_000);

    Ok(CpuComputeRaw {
        single_core_int_mops: single_int,
        single_core_fp_mflops: single_fp,
        multi_core_int_mops: multi_int,
        multi_core_fp_mflops: multi_fp,
        l1_ns,
        l2_ns,
        l3_ns,
        dram_ns,
    })
}

fn measure_int_mops(iters: u64) -> f64 {
    let t = Instant::now();
    let ops = int_kernel(iters, 0x9E37_79B9_7F4A_7C15);
    (ops as f64 / 1_000_000.0) / t.elapsed().as_secs_f64().max(1e-6)
}

fn measure_fp_mflops(iters: u64) -> f64 {
    let t = Instant::now();
    let ops = fp_kernel(iters, 1.000_001);
    (ops as f64 / 1_000_000.0) / t.elapsed().as_secs_f64().max(1e-6)
}

#[inline(never)]
fn int_kernel(iters: u64, seed: u64) -> u64 {
    let mut x = seed;
    let mut y = seed ^ 0x5555_5555_AAAA_AAAA;
    for i in 0..iters {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(i);
        y ^= x.rotate_left(13);
        x = x.wrapping_add(y ^ 0xA5A5);
    }
    std::hint::black_box(x ^ y);
    iters * 5
}

#[inline(never)]
fn fp_kernel(iters: u64, seed: f64) -> u64 {
    let mut a = seed;
    let mut b = seed * 0.999_999;
    let c = 1.000_000_1_f64;
    let d = 0.999_999_9_f64;
    for _ in 0..iters {
        a = a.mul_add(c, 0.000_001);
        b = b.mul_add(d, 0.000_002);
        if a > 1_000_000.0 {
            a *= 0.000_1;
        }
        if b > 1_000_000.0 {
            b *= 0.000_1;
        }
    }
    std::hint::black_box(a + b);
    iters * 4
}

#[inline(never)]
pub(crate) fn pointer_chase_latency_ns(bytes: usize, hops: usize) -> f64 {
    let count = (bytes / std::mem::size_of::<usize>()).max(64);
    let mut buf = vec![0usize; count];
    // Strided permutation modulo count to defeat sequential hardware prefetcher
    let stride = 7919usize;
    let mut cur = 0usize;
    for step in 1..count {
        let next = (step * stride) % count;
        buf[cur] = next;
        cur = next;
    }
    buf[cur] = 0;

    let t = Instant::now();
    let mut idx = 0usize;
    for _ in 0..hops {
        idx = buf[idx];
    }
    std::hint::black_box(idx);
    (t.elapsed().as_nanos() as f64) / (hops as f64)
}

fn burn_multicore_window(dur: Duration, cancel: &CancellationToken) {
    let deadline = Instant::now() + dur;
    let threads = rayon::current_num_threads().max(1);
    (0..threads).into_par_iter().for_each(|seed| {
        let mut acc = seed as u64 + 1;
        while Instant::now() < deadline && !cancel.is_cancelled() {
            acc ^= int_kernel(500_000, acc);
        }
        std::hint::black_box(acc);
    });
}

fn classify_reference_tier(
    single_int: f64,
    multi_int: f64,
    logical_threads: u32,
    chassis: &str,
) -> (String, String) {
    let tier = if single_int >= 3500.0 && multi_int >= 18000.0 {
        "High Performance Tier"
    } else if single_int >= 1800.0 && multi_int >= 7000.0 {
        "Mainstream Modern Tier"
    } else {
        "Entry / Power-Constrained Tier"
    };

    let note = format!(
        "Evaluated on {logical_threads} logical threads (Chassis: {chassis}). Reference scores depend heavily on OEM TDP limits, AC power mode, and cooling envelope."
    );
    (tier.to_string(), note)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_compute_kernels_produce_positive_throughput() {
        let cancel = CancellationToken::new();
        let res = run_cpu_compute_kernels(&cancel);
        assert!(res.is_ok());
        if let Ok(r) = res {
            assert!(r.single_core_int_mops > 0.0);
            assert!(r.multi_core_fp_mflops > 0.0);
            assert!(r.l1_ns > 0.0);
        }
    }
}
