use std::time::Instant;

use chrono::Utc;
use pchc_core::{
    ConfidenceLevel, DiagnosticOutcome, InspectionCategory, Severity, SystemInventory, TestStatus,
};
use rayon::prelude::*;
use serde::Serialize;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{DiagError, DiagResult, cpu::pointer_chase_latency_ns};

#[derive(Debug, Clone, Serialize)]
pub struct RamDiagnosticReport {
    pub total_physical_mb: Option<u64>,
    pub populated_slots: Option<u32>,
    pub total_slots: Option<u32>,
    pub channel_mode_hint: Option<String>,
    pub ecc_supported: Option<bool>,
    pub tested_buffer_mb: usize,
    pub read_bandwidth_gb_s: f64,
    pub write_bandwidth_gb_s: f64,
    pub copy_bandwidth_gb_s: f64,
    pub dram_latency_ns: f64,
    pub pattern_errors: u64,
    pub patterns_executed: Vec<String>,
    pub bootable_caveat: String,
}

pub async fn run_ram_diagnostics(
    inventory: Option<&SystemInventory>,
    buffer_mb: usize,
    cancel: CancellationToken,
) -> DiagResult<DiagnosticOutcome> {
    let started = Instant::now();
    if cancel.is_cancelled() {
        return Err(DiagError::Cancelled);
    }

    let safe_mb = buffer_mb.clamp(16, 256);
    let cancel_cl = cancel.clone();

    let metrics = tokio::task::spawn_blocking(move || run_ram_kernels(safe_mb, &cancel_cl))
        .await
        .map_err(|e| DiagError::Failed(format!("RAM test thread failed: {e}")))??;

    let report = RamDiagnosticReport {
        total_physical_mb: inventory.and_then(|i| i.memory.total_physical_mb),
        populated_slots: inventory.map(|i| i.memory.populated_slots),
        total_slots: inventory.and_then(|i| i.memory.total_slots),
        channel_mode_hint: inventory.and_then(|i| i.memory.channel_mode_hint.clone()),
        ecc_supported: inventory.and_then(|i| i.memory.ecc_supported),
        tested_buffer_mb: safe_mb,
        read_bandwidth_gb_s: metrics.read_gb_s,
        write_bandwidth_gb_s: metrics.write_gb_s,
        copy_bandwidth_gb_s: metrics.copy_gb_s,
        dram_latency_ns: metrics.dram_latency_ns,
        pattern_errors: metrics.errors,
        patterns_executed: metrics.patterns,
        bootable_caveat: "User-mode Windows memory testing covers only a virtual allocation and CANNOT guarantee full physical DIMM health. Use the Bootable Edition for full physical RAM testing.".to_string(),
    };

    let (status, severity, summary) = if report.pattern_errors > 0 {
        (
            TestStatus::Fail,
            Severity::Critical,
            format!(
                "RAM integrity test detected {} bit mismatch(es) in {safe_mb} MB buffer!",
                report.pattern_errors
            ),
        )
    } else {
        (
            TestStatus::Pass,
            Severity::Info,
            format!(
                "User-mode RAM check passed ({safe_mb} MB, 0 pattern errors; Read {:.1} GB/s, Write {:.1} GB/s, Latency {:.1} ns). Note: Bootable Edition required for full physical RAM coverage.",
                report.read_bandwidth_gb_s, report.write_bandwidth_gb_s, report.dram_latency_ns
            ),
        )
    };

    Ok(DiagnosticOutcome {
        id: Uuid::new_v4().to_string(),
        module_id: "ram_diagnostics".to_string(),
        category: InspectionCategory::Ram,
        target_key: "ram".to_string(),
        status,
        severity,
        confidence: ConfidenceLevel::Medium,
        summary,
        details: serde_json::to_value(&report)?,
        limitations: vec![report.bootable_caveat.clone()],
        executed_at: Utc::now(),
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

struct RamKernelMetrics {
    read_gb_s: f64,
    write_gb_s: f64,
    copy_gb_s: f64,
    dram_latency_ns: f64,
    errors: u64,
    patterns: Vec<String>,
}

fn run_ram_kernels(buffer_mb: usize, cancel: &CancellationToken) -> DiagResult<RamKernelMetrics> {
    let total_u64 = (buffer_mb * 1024 * 1024) / std::mem::size_of::<u64>();
    let mut src = vec![0u64; total_u64];
    let mut dst = vec![0u64; total_u64];
    let bytes_total = (total_u64 * std::mem::size_of::<u64>()) as f64;

    if cancel.is_cancelled() {
        return Err(DiagError::Cancelled);
    }

    // Write bandwidth
    let tw = Instant::now();
    src.par_chunks_mut(65536).for_each(|chunk| {
        for (i, slot) in chunk.iter_mut().enumerate() {
            *slot = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
    });
    let write_gb_s = (bytes_total / 1e9) / tw.elapsed().as_secs_f64().max(1e-6);

    // Copy bandwidth
    let tc = Instant::now();
    dst.par_chunks_mut(65536)
        .zip(src.par_chunks(65536))
        .for_each(|(d, s)| d.copy_from_slice(s));
    let copy_gb_s = ((bytes_total * 2.0) / 1e9) / tc.elapsed().as_secs_f64().max(1e-6);

    // Read bandwidth
    let tr = Instant::now();
    let checksum: u64 = dst
        .par_chunks(65536)
        .map(|chunk| chunk.iter().fold(0u64, |acc, &v| acc ^ v))
        .reduce(|| 0u64, |a, b| a ^ b);
    std::hint::black_box(checksum);
    let read_gb_s = (bytes_total / 1e9) / tr.elapsed().as_secs_f64().max(1e-6);

    if cancel.is_cancelled() {
        return Err(DiagError::Cancelled);
    }

    // Pattern integrity verification
    let mut errors = 0u64;
    let pattern_defs: [(&str, u64); 4] = [
        ("All Zeros (0x00)", 0x0000_0000_0000_0000),
        ("All Ones (0xFF)", 0xFFFF_FFFF_FFFF_FFFF),
        ("Checkerboard (0xAA55)", 0xAA55_AA55_AA55_AA55),
        ("Inverse Checkerboard (0x55AA)", 0x55AA_55AA_55AA_55AA),
    ];

    let mut patterns = Vec::new();
    for (label, pat) in pattern_defs {
        if cancel.is_cancelled() {
            return Err(DiagError::Cancelled);
        }
        patterns.push(label.to_string());
        src.par_chunks_mut(65536).for_each(|c| c.fill(pat));
        let mismatches: u64 = src
            .par_chunks(65536)
            .map(|c| c.iter().filter(|&&v| v != pat).count() as u64)
            .sum();
        errors += mismatches;
    }

    // Moving inversions index-based PRBS
    patterns.push("PRBS Index Integrity".to_string());
    src.par_chunks_mut(65536).enumerate().for_each(|(ci, chunk)| {
        let base = (ci as u64) * 65536;
        for (i, slot) in chunk.iter_mut().enumerate() {
            *slot = (base + i as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        }
    });
    errors += src
        .par_chunks(65536)
        .enumerate()
        .map(|(ci, chunk)| {
            let base = (ci as u64) * 65536;
            chunk
                .iter()
                .enumerate()
                .filter(|(i, v)| **v != (base + *i as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9))
                .count() as u64
        })
        .sum::<u64>();

    let dram_latency_ns = pointer_chase_latency_ns(64 * 1024 * 1024, 150_000);

    Ok(RamKernelMetrics {
        read_gb_s,
        write_gb_s,
        copy_gb_s,
        dram_latency_ns,
        errors,
        patterns,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ram_diagnostic_passes_small_buffer_with_caveat() -> DiagResult<()> {
        let cancel = CancellationToken::new();
        let outcome = run_ram_diagnostics(None, 16, cancel).await?;
        assert_eq!(outcome.status, TestStatus::Pass);
        assert!(!outcome.limitations.is_empty());
        Ok(())
    }
}
