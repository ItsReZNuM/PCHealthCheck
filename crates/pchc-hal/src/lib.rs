//! Platform-agnostic Hardware Abstraction Layer (HAL) traits.
//!
//! Windows implementations reside in `pchc-platform-windows`.
//! A future Bootable Edition will implement these traits in `pchc-platform-linux`.

use async_trait::async_trait;
use pchc_core::{StorageSmartSnapshot, SystemInventory};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum HalError {
    #[error("platform query failed: {0}")]
    QueryFailed(String),

    #[error("permission denied: {0}")]
    PermissionDenied(String),

    #[error("not supported on current platform: {0}")]
    NotSupported(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuTelemetrySnapshot {
    pub total_usage_pct: Option<f32>,
    pub per_core_usage_pct: Vec<f32>,
    pub current_clock_mhz: Option<f32>,
    pub max_clock_mhz: Option<f32>,
    pub perf_limit_pct: Option<f32>,
    pub acpi_temp_celsius: Option<f32>,
    pub package_power_watts: Option<f32>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuTelemetrySnapshot {
    pub adapter_index: usize,
    pub name: String,
    pub vendor: String,
    pub driver_version: Option<String>,
    pub vram_total_mb: Option<u64>,
    pub vram_used_mb: Option<u64>,
    pub temp_celsius: Option<f32>,
    pub hotspot_temp_celsius: Option<f32>,
    pub memory_temp_celsius: Option<f32>,
    pub core_clock_mhz: Option<u32>,
    pub memory_clock_mhz: Option<u32>,
    pub power_watts: Option<f32>,
    pub utilization_pct: Option<f32>,
    pub fan_speed_pct: Option<u32>,
    pub fan_rpm: Option<u32>,
    pub pcie_gen: Option<u32>,
    pub pcie_width: Option<u32>,
    pub throttling_reasons: Vec<String>,
    pub tdr_events_recent: u32,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatteryReportHistoryEntry {
    pub timestamp: String,
    pub full_charge_capacity_mwh: Option<u32>,
    pub design_capacity_mwh: Option<u32>,
    pub cycle_count: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatteryLiveSnapshot {
    pub present: bool,
    pub count: u32,
    pub name: Option<String>,
    pub manufacturer: Option<String>,
    pub chemistry: Option<String>,
    pub serial_number: Option<String>,
    pub ac_online: Option<bool>,
    pub charging: Option<bool>,
    pub discharging: Option<bool>,
    pub critical: Option<bool>,
    pub voltage_mv: Option<u32>,
    pub rate_mw: Option<i32>,
    pub current_capacity_mwh: Option<u32>,
    pub design_capacity_mwh: Option<u32>,
    pub full_charge_capacity_mwh: Option<u32>,
    pub cycle_count: Option<u32>,
    pub temperature_celsius: Option<f32>,
    pub estimated_runtime_mins: Option<u32>,
    pub notes: Vec<String>,
}

/// Abstract hardware discovery interface implemented per target OS.
#[async_trait]
pub trait HardwareDiscoveryHal: Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn is_bootable_environment(&self) -> bool;
    async fn discover_system(&self) -> Result<SystemInventory, HalError>;
}

/// Abstract live telemetry, SMART, and battery IOCTL interface for Phase 3 diagnostics.
#[async_trait]
pub trait PlatformTelemetryHal: Send + Sync {
    async fn sample_cpu_telemetry(&self) -> Result<CpuTelemetrySnapshot, HalError>;
    async fn sample_gpu_telemetry(&self) -> Result<Vec<GpuTelemetrySnapshot>, HalError>;
    async fn read_storage_smart(&self) -> Result<Vec<StorageSmartSnapshot>, HalError>;
    async fn read_battery_live(&self) -> Result<BatteryLiveSnapshot, HalError>;
    async fn run_battery_report_history(&self) -> Result<Vec<BatteryReportHistoryEntry>, HalError>;
    async fn run_elevated_storage_smart(&self) -> Result<Vec<StorageSmartSnapshot>, HalError>;
}
