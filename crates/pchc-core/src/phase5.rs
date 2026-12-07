use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::session::InspectionProfile;
use crate::status::{ConfidenceLevel, TestStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StressTestKind {
    CpuStress,
    GpuStress,
    RamStress,
    StorageBenchmark,
    StorageIntegrity,
    ThermalCombinedStress,
    NetworkLocalStress,
    AudioStress,
    BatteryDischargeMonitor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StressIntensity {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StressRunConfig {
    pub kind: StressTestKind,
    pub profile: InspectionProfile,
    pub duration_secs: u64,
    pub intensity: StressIntensity,
    pub max_temp_cutoff_c: f32,
    pub user_consented: bool,
    pub launch_visual_gpu_window: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StressProgressSnapshot {
    pub running: bool,
    pub paused: bool,
    pub active_kind: Option<StressTestKind>,
    pub elapsed_secs: f64,
    pub total_secs: u64,
    pub progress_pct: f32,
    pub latest_cpu_temp_c: Option<f32>,
    pub latest_gpu_temp_c: Option<f32>,
    pub latest_clock_mhz: Option<f32>,
    pub operations_metric: String,
    pub warning_or_abort: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkAndStressRecord {
    pub id: String,
    pub engine_type: String, // "Benchmark" | "Stress"
    pub test_name: String,
    pub config: serde_json::Value,
    pub metrics: serde_json::Value,
    pub reference_comparison: Option<String>,
    pub aborted_reason: Option<String>,
    pub executed_at: DateTime<Utc>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirmwareSecurityReport {
    pub firmware_mode: String,
    pub bios_vendor: Option<String>,
    pub bios_version: Option<String>,
    pub secure_boot_enabled: Option<bool>,
    pub tpm_present: Option<bool>,
    pub tpm_enabled: Option<bool>,
    pub tpm_spec_version: Option<String>,
    pub virtualization_firmware_enabled: Option<bool>,
    pub driver_signature_enforced: Option<bool>,
    pub bitlocker_status: Option<String>,
    pub defender_realtime_enabled: Option<bool>,
    pub firewall_profiles_enabled: Vec<String>,
    pub windows_activation: Option<String>,
    pub pnp_error_count: usize,
    pub read_only_verified: bool,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OsHealthReport {
    pub os_name: String,
    pub os_version: String,
    pub os_build: Option<String>,
    pub activation_status: Option<String>,
    pub missing_or_problem_drivers: Vec<String>,
    pub unknown_devices_count: usize,
    pub installed_hotfixes_count: Option<usize>,
    pub latest_hotfix_date: Option<String>,
    pub pending_reboot_for_update: Option<bool>,
    pub critical_events_30d: u32,
    pub unexpected_shutdowns_41_30d: u32,
    pub bsod_events_1001_30d: u32,
    pub minidump_files_count: usize,
    pub whea_hardware_errors_30d: u32,
    pub disk_fs_errors_30d: u32,
    pub system_drive_free_gb: Option<f64>,
    pub system_drive_total_gb: Option<f64>,
    pub startup_entries_count: usize,
    pub software_vs_hardware_summary: String,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdditionalHardwareItem {
    pub key: String,
    pub name: String,
    pub detected: bool,
    pub auto_capable: bool,
    pub status: TestStatus,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PhysicalConditionSeverity {
    None,
    Minor,
    Moderate,
    Severe,
    Critical,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhysicalInspectionEntry {
    pub item_key: String,
    pub label: String,
    pub severity: PhysicalConditionSeverity,
    pub notes: String,
    pub evidence_ids: Vec<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceItem {
    pub id: String,
    pub session_id: String,
    pub related_result_id: Option<String>,
    pub kind: String,
    pub file_path: String,
    pub sha256: String,
    pub user_consented: bool,
    pub created_at: DateTime<Utc>,
}

/// Complete 17-item Physical Inspection checklist from Section 17.
pub fn default_physical_inspection_catalog() -> Vec<(&'static str, &'static str)> {
    vec![
        ("screen_scratches", "Display Scratches / Surface Marks"),
        ("cracks", "Cracks (Screen, Bezel, or Chassis)"),
        ("chassis_damage", "Chassis Structural Damage"),
        ("dents", "Dents / Impact Marks"),
        ("hinge_condition", "Hinge Condition & Alignment"),
        ("hinge_stiffness", "Hinge Stiffness / Opening Tension"),
        ("screw_condition", "Bottom Screws (Missing / Stripped)"),
        ("opening_marks", "Pry / Opening Tool Marks"),
        ("part_replacement_signs", "Visible Part Replacement Signs"),
        ("rubber_feet", "Bottom Rubber Feet Condition"),
        ("keyboard_wear", "Keyboard Keycap Shine / Wear"),
        ("touchpad_wear", "Touchpad Surface Wear"),
        ("port_damage", "Physical Port Bent Pins / Damage"),
        ("liquid_signs", "Liquid Spill / Residue Signs"),
        ("corrosion", "Internal / Port Corrosion Signs"),
        ("battery_swelling", "Battery Swelling / Trackpad Bulge"),
        ("bezel_seams", "Bezel & Chassis Seam Gaps"),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefurbishmentFinding {
    pub area: String,
    pub assessment: String,
    pub evidence: Vec<String>,
    pub confidence: ConfidenceLevel,
    pub technical_explanation: String,
    pub error_margin_note: String,
    pub recommended_followup: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_catalog_has_all_17_items() {
        assert_eq!(default_physical_inspection_catalog().len(), 17);
    }
}
