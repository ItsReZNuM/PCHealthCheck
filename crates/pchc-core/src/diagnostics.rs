use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::status::{ConfidenceLevel, InspectionCategory, Severity, TestStatus};

/// Descriptor describing any diagnostic module before execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleDescriptor {
    pub id: String,
    pub title: String,
    pub category: InspectionCategory,
    pub purpose: String,
    pub limitations: Vec<String>,
    pub requires_admin: bool,
    pub estimated_duration_secs: u32,
    pub implemented_phase: u8,
}

/// Standardized persisted outcome for any executed diagnostic check.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticOutcome {
    pub id: String,
    pub module_id: String,
    pub category: InspectionCategory,
    pub target_key: String,
    pub status: TestStatus,
    pub severity: Severity,
    pub confidence: ConfidenceLevel,
    pub summary: String,
    pub details: serde_json::Value,
    pub limitations: Vec<String>,
    pub executed_at: DateTime<Utc>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SensorComponent {
    Cpu,
    Gpu,
    Storage,
    Battery,
    Board,
}

/// Time-series telemetry sample saved to `temperature_samples`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemperatureSample {
    pub sampled_at: DateTime<Utc>,
    pub sensor_id: String,
    pub sensor_label: String,
    pub component: SensorComponent,
    pub value_celsius: Option<f32>,
    pub fan_rpm: Option<u32>,
    pub power_watts: Option<f32>,
    pub clock_mhz: Option<f32>,
    pub throttling_flags: Option<String>,
}

/// Mandatory 6-state cooling assessment from Section 16.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CoolingAssessment {
    CoolingPerformanceAppearsNormal,
    PossibleCoolingDegradation,
    PossibleFanMalfunction,
    AbnormalTemperatureBehavior,
    InsufficientSensorData,
    ManualInspectionRequired,
}

impl CoolingAssessment {
    pub fn label(self) -> &'static str {
        match self {
            Self::CoolingPerformanceAppearsNormal => "Cooling Performance Appears Normal",
            Self::PossibleCoolingDegradation => "Possible Cooling Degradation",
            Self::PossibleFanMalfunction => "Possible Fan Malfunction",
            Self::AbnormalTemperatureBehavior => "Abnormal Temperature Behavior",
            Self::InsufficientSensorData => "Insufficient Sensor Data",
            Self::ManualInspectionRequired => "Manual Inspection Required",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoolingReport {
    pub assessment: CoolingAssessment,
    pub confidence: ConfidenceLevel,
    pub idle_temp_c: Option<f32>,
    pub peak_load_temp_c: Option<f32>,
    pub temp_rise_rate_c_per_sec: Option<f32>,
    pub clock_drop_percent: Option<f32>,
    pub fan_response_observed: Option<bool>,
    pub metrics_used: Vec<String>,
    pub reasons: Vec<String>,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "reason")]
pub enum SmartAccessStatus {
    Accessible,
    AccessDeniedElevationRequired(String),
    UnsupportedByBridgeOrRaid(String),
    Failed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageSmartSnapshot {
    pub device_index: u32,
    pub model: String,
    pub serial_number: Option<String>,
    pub firmware_revision: Option<String>,
    pub interface_type: Option<String>,
    pub capacity_bytes: Option<u64>,
    pub smart_status: SmartAccessStatus,
    pub power_on_hours: Option<u64>,
    pub power_cycle_count: Option<u64>,
    pub host_reads_gb: Option<u64>,
    pub host_writes_gb: Option<u64>,
    pub reallocated_sectors: Option<u64>,
    pub pending_sectors: Option<u64>,
    pub uncorrectable_errors: Option<u64>,
    pub nvme_percentage_used: Option<u8>,
    pub nvme_available_spare_pct: Option<u8>,
    pub temperature_celsius: Option<i32>,
    pub media_errors: Option<u64>,
    pub unsafe_shutdowns: Option<u64>,
    pub notes: Vec<String>,
}

/// Non-destructive RAII temporary file guard used by storage & removable media tests.
/// Guarantees existing user data is never touched and the temp file is always removed.
pub struct SafeTempTestFile {
    path: PathBuf,
}

impl SafeTempTestFile {
    pub fn create_in(dir: &Path, unique_id: &str) -> std::io::Result<Self> {
        let fname = format!("__pchc_test_{unique_id}.tmp");
        let path = dir.join(fname);
        if path.exists() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "refusing to overwrite existing file",
            ));
        }
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for SafeTempTestFile {
    fn drop(&mut self) {
        if self.path.exists() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_temp_file_cleans_up_on_drop() -> std::io::Result<()> {
        let dir = std::env::temp_dir();
        let path_copy;
        {
            let guard = SafeTempTestFile::create_in(&dir, "unit_drop_check")?;
            path_copy = guard.path().to_path_buf();
            std::fs::write(&path_copy, b"pchc_test")?;
            assert!(path_copy.exists());
        }
        assert!(!path_copy.exists());
        Ok(())
    }
}
