use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::Instant;

use chrono::Utc;
use pchc_core::{
    ConfidenceLevel, DiagnosticOutcome, InspectionCategory, SafeTempTestFile, Severity,
    SmartAccessStatus, StorageSmartSnapshot, TestStatus,
};
use pchc_hal::PlatformTelemetryHal;
use serde::Serialize;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{DiagError, DiagResult};

#[derive(Debug, Clone, Serialize)]
pub struct StorageBenchMetrics {
    pub test_directory: String,
    pub test_file_size_mb: usize,
    pub seq_write_mb_s: f64,
    pub seq_read_mb_s: f64,
    pub rand_4k_read_mb_s: f64,
    pub rand_4k_avg_latency_ms: f64,
    pub temp_file_cleaned_up: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct StorageDiagnosticReport {
    pub drives: Vec<StorageSmartSnapshot>,
    pub benchmark: Option<StorageBenchMetrics>,
    pub smart_elevation_needed: bool,
}

pub async fn run_storage_diagnostics(
    hal: &dyn PlatformTelemetryHal,
    bench_dir: Option<&Path>,
    bench_size_mb: usize,
    use_elevated_smart: bool,
    cancel: CancellationToken,
) -> DiagResult<DiagnosticOutcome> {
    let started = Instant::now();
    if cancel.is_cancelled() {
        return Err(DiagError::Cancelled);
    }

    let drives = if use_elevated_smart {
        hal.run_elevated_storage_smart().await?
    } else {
        hal.read_storage_smart().await?
    };

    if cancel.is_cancelled() {
        return Err(DiagError::Cancelled);
    }

    let target_dir = bench_dir
        .map(|p| p.to_path_buf())
        .unwrap_or_else(std::env::temp_dir);
    let safe_mb = bench_size_mb.clamp(32, 256);
    let cancel_cl = cancel.clone();

    let bench_res = tokio::task::spawn_blocking(move || {
        run_non_destructive_bench(&target_dir, safe_mb, &cancel_cl)
    })
    .await
    .map_err(|e| DiagError::Failed(format!("storage bench thread failed: {e}")))?;

    let benchmark = match bench_res {
        Ok(b) => Some(b),
        Err(DiagError::Cancelled) => return Err(DiagError::Cancelled),
        Err(e) => return Err(e),
    };

    let smart_elevation_needed = drives
        .iter()
        .any(|d| matches!(d.smart_status, SmartAccessStatus::AccessDeniedElevationRequired(_)));

    let (status, severity, summary) = classify_storage_health(&drives, benchmark.as_ref(), smart_elevation_needed);

    let report = StorageDiagnosticReport {
        drives,
        benchmark,
        smart_elevation_needed,
    };

    let mut limitations = vec![
        "Write benchmark executes strictly in a dedicated temporary file and deletes it immediately via RAII; user data is never modified.".to_string(),
    ];
    if smart_elevation_needed {
        limitations.push(
            "One or more drives require Administrator privileges for raw PhysicalDrive SMART/NVMe IOCTLs.".to_string(),
        );
    }

    Ok(DiagnosticOutcome {
        id: Uuid::new_v4().to_string(),
        module_id: "storage_diagnostics".to_string(),
        category: InspectionCategory::Storage,
        target_key: "storage".to_string(),
        status,
        severity,
        confidence: if smart_elevation_needed {
            ConfidenceLevel::Medium
        } else {
            ConfidenceLevel::High
        },
        summary,
        details: serde_json::to_value(&report)?,
        limitations,
        executed_at: Utc::now(),
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

fn run_non_destructive_bench(
    dir: &Path,
    size_mb: usize,
    cancel: &CancellationToken,
) -> DiagResult<StorageBenchMetrics> {
    let guard = SafeTempTestFile::create_in(dir, &Uuid::new_v4().to_string())?;
    let path = guard.path().to_path_buf();

    let chunk = vec![0x5Au8; 1024 * 1024]; // 1 MB write block
    let tw = Instant::now();
    {
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .read(true)
            .open(&path)?;
        for _ in 0..size_mb {
            if cancel.is_cancelled() {
                return Err(DiagError::Cancelled);
            }
            f.write_all(&chunk)?;
        }
        f.sync_all()?;
    }
    let seq_write_mb_s = (size_mb as f64) / tw.elapsed().as_secs_f64().max(1e-6);

    // Sequential read
    let mut read_buf = vec![0u8; 1024 * 1024];
    let tr = Instant::now();
    {
        let mut f = OpenOptions::new().read(true).open(&path)?;
        loop {
            if cancel.is_cancelled() {
                return Err(DiagError::Cancelled);
            }
            let n = f.read(&mut read_buf)?;
            if n == 0 {
                break;
            }
        }
    }
    let seq_read_mb_s = (size_mb as f64) / tr.elapsed().as_secs_f64().max(1e-6);

    // 4K random read (1,024 samples)
    let rand_ops = 1024usize;
    let total_bytes = (size_mb * 1024 * 1024) as u64;
    let mut block_4k = [0u8; 4096];
    let mut rng_state = 0x1234_5678_9ABC_DEF0u64;
    let tr4 = Instant::now();
    {
        let mut f = OpenOptions::new().read(true).open(&path)?;
        for _ in 0..rand_ops {
            if cancel.is_cancelled() {
                return Err(DiagError::Cancelled);
            }
            rng_state = rng_state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let max_blocks = (total_bytes / 4096).max(1);
            let offset = (rng_state % max_blocks) * 4096;
            f.seek(SeekFrom::Start(offset))?;
            let _ = f.read(&mut block_4k)?;
        }
    }
    let rand_elapsed = tr4.elapsed().as_secs_f64().max(1e-6);
    let rand_4k_mb = (rand_ops as f64 * 4096.0) / (1024.0 * 1024.0);
    let rand_4k_read_mb_s = rand_4k_mb / rand_elapsed;
    let rand_4k_avg_latency_ms = (rand_elapsed * 1000.0) / (rand_ops as f64);

    drop(guard);
    let cleaned = !path.exists();

    Ok(StorageBenchMetrics {
        test_directory: dir.display().to_string(),
        test_file_size_mb: size_mb,
        seq_write_mb_s,
        seq_read_mb_s,
        rand_4k_read_mb_s,
        rand_4k_avg_latency_ms,
        temp_file_cleaned_up: cleaned,
    })
}

fn classify_storage_health(
    drives: &[StorageSmartSnapshot],
    bench: Option<&StorageBenchMetrics>,
    elevation_needed: bool,
) -> (TestStatus, Severity, String) {
    let mut critical_issues = Vec::new();
    let mut warnings = Vec::new();

    for d in drives {
        if d.uncorrectable_errors.unwrap_or(0) > 0 || d.media_errors.unwrap_or(0) > 0 {
            critical_issues.push(format!("{} reports uncorrectable/media errors", d.model));
        }
        if d.pending_sectors.unwrap_or(0) > 0 || d.reallocated_sectors.unwrap_or(0) > 10 {
            warnings.push(format!("{} has reallocated/pending sectors", d.model));
        }
        if let Some(used) = d.nvme_percentage_used
            && used >= 90
        {
            warnings.push(format!("{} NVMe wear at {used}%", d.model));
        }
        if let Some(spare) = d.nvme_available_spare_pct
            && spare < 15
        {
            critical_issues.push(format!("{} NVMe spare critically low ({spare}%)", d.model));
        }
        if let Some(temp) = d.temperature_celsius
            && temp >= 72
        {
            warnings.push(format!("{} temperature elevated ({temp} °C)", d.model));
        }
    }

    let bench_str = bench
        .map(|b| {
            format!(
                "Seq R/W: {:.0}/{:.0} MB/s, 4K Read: {:.1} MB/s ({:.2} ms)",
                b.seq_read_mb_s, b.seq_write_mb_s, b.rand_4k_read_mb_s, b.rand_4k_avg_latency_ms
            )
        })
        .unwrap_or_else(|| "Benchmark skipped".to_string());

    if !critical_issues.is_empty() {
        (
            TestStatus::Fail,
            Severity::Critical,
            format!("{}; {bench_str}.", critical_issues.join("; ")),
        )
    } else if !warnings.is_empty() {
        (
            TestStatus::Warning,
            Severity::Medium,
            format!("{}; {bench_str}.", warnings.join("; ")),
        )
    } else if elevation_needed {
        (
            TestStatus::Warning,
            Severity::Low,
            format!(
                "Storage benchmark completed ({bench_str}), but SMART access requires Elevation for raw PhysicalDrive IOCTLs."
            ),
        )
    } else {
        (
            TestStatus::Pass,
            Severity::Info,
            format!(
                "Storage SMART & non-destructive benchmark passed across {} drive(s). {bench_str}.",
                drives.len()
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_destructive_bench_cleans_up_temp_file() -> DiagResult<()> {
        let cancel = CancellationToken::new();
        let metrics = run_non_destructive_bench(&std::env::temp_dir(), 8, &cancel)?;
        assert!(metrics.temp_file_cleaned_up);
        assert!(metrics.seq_read_mb_s > 0.0);
        assert!(metrics.seq_write_mb_s > 0.0);
        Ok(())
    }
}
