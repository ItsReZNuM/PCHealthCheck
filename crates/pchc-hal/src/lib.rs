//! Platform-agnostic Hardware Abstraction Layer (HAL) traits.
//!
//! Windows implementations reside in `pchc-platform-windows`.
//! A future Bootable Edition will implement these traits in `pchc-platform-linux`.

use async_trait::async_trait;
use pchc_core::{
    AdditionalHardwareItem, AudioMicSampleResult, AudioTestMode, FirmwareSecurityReport,
    OsHealthReport, StorageSmartSnapshot, SystemInventory,
};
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetailedDisplayInfo {
    pub name: String,
    pub adapter_name: Option<String>,
    pub connection_tech: String,
    pub width_px: Option<u32>,
    pub height_px: Option<u32>,
    pub refresh_rate_hz: Option<u32>,
    pub bits_per_color: Option<u32>,
    pub hdr_supported: Option<bool>,
    pub hdr_enabled: Option<bool>,
    pub brightness_percent: Option<u32>,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputHardwareCapabilities {
    pub keyboard_count: u32,
    pub mouse_count: u32,
    pub precision_touchpad_detected: bool,
    pub hid_touchpad_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraDeviceDescriptor {
    pub index: usize,
    pub friendly_name: String,
    pub symbolic_link: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MountedVolumeInfo {
    pub root_path: String,
    pub label: Option<String>,
    pub drive_type: String, // "Removable" | "Fixed" | "CDRom" | "Network"
    pub file_system: Option<String>,
    pub total_bytes: Option<u64>,
    pub free_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsbPortTopologyEntry {
    pub hub_or_controller: String,
    pub port_index: u32,
    pub connection_status: String,
    pub speed_label: String, // "Low" | "Full" | "High (USB 2.0)" | "SuperSpeed (USB 3.x)" | "Disconnected"
    pub is_type_c_hint: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiInterfaceDetail {
    pub interface_name: String,
    pub state: String,
    pub connected_ssid: Option<String>,
    pub phy_standard: Option<String>,
    pub signal_percent: Option<u32>,
    pub rx_rate_mbps: Option<u32>,
    pub tx_rate_mbps: Option<u32>,
    pub visible_networks_count: Option<usize>,
    pub permission_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EthernetInterfaceDetail {
    pub name: String,
    pub description: Option<String>,
    pub is_up: bool,
    pub link_speed_mbps: Option<u64>,
    pub ipv4_addresses: Vec<String>,
    pub gateway_ips: Vec<String>,
    pub dns_servers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalNetworkPingResult {
    pub target_ip: String,
    pub packets_sent: u32,
    pub packets_received: u32,
    pub packet_loss_pct: f32,
    pub avg_rtt_ms: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BluetoothDeviceEntry {
    pub name: String,
    pub address: String,
    pub connected: bool,
    pub paired: bool,
    pub class_of_device: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BluetoothRadioReport {
    pub radio_present: bool,
    pub radio_name: Option<String>,
    pub radio_address: Option<String>,
    pub connectable: Option<bool>,
    pub discoverable: Option<bool>,
    pub devices: Vec<BluetoothDeviceEntry>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkEnvironmentSnapshot {
    pub wifi: Vec<WifiInterfaceDetail>,
    pub ethernet: Vec<EthernetInterfaceDetail>,
    pub bluetooth: BluetoothRadioReport,
}

/// Abstract Phase 4 interactive & peripheral hardware interfaces.
#[async_trait]
pub trait InteractivePeripheralHal: Send + Sync {
    async fn inspect_displays_detailed(&self) -> Result<Vec<DetailedDisplayInfo>, HalError>;
    async fn inspect_input_capabilities(&self) -> Result<InputHardwareCapabilities, HalError>;
    async fn enumerate_cameras(&self) -> Result<Vec<CameraDeviceDescriptor>, HalError>;
    async fn play_audio_test_signal(&self, mode: AudioTestMode) -> Result<String, HalError>;
    async fn record_and_analyze_mic(&self, duration_ms: u64) -> Result<AudioMicSampleResult, HalError>;
    async fn replay_last_mic_sample(&self) -> Result<(), HalError>;
    async fn list_mounted_volumes(&self) -> Result<Vec<MountedVolumeInfo>, HalError>;
    async fn verify_removable_volume(&self, root_path: &str) -> Result<String, HalError>;
    async fn list_usb_ports(&self) -> Result<Vec<UsbPortTopologyEntry>, HalError>;
    async fn inspect_network_and_bluetooth(&self) -> Result<NetworkEnvironmentSnapshot, HalError>;
    async fn ping_local_gateway(&self, target_ip: &str) -> Result<LocalNetworkPingResult, HalError>;
    async fn probe_internet_reachability(&self) -> Result<LocalNetworkPingResult, HalError>;
}

/// Abstract Phase 5 read-only Firmware, Security, OS Log, and Additional Hardware audits.
#[async_trait]
pub trait SystemAuditHal: Send + Sync {
    async fn inspect_firmware_and_security(
        &self,
        inventory: Option<&SystemInventory>,
    ) -> Result<FirmwareSecurityReport, HalError>;
    async fn inspect_windows_os_and_logs(
        &self,
        inventory: Option<&SystemInventory>,
    ) -> Result<OsHealthReport, HalError>;
    async fn inspect_additional_hardware(
        &self,
        inventory: Option<&SystemInventory>,
    ) -> Result<Vec<AdditionalHardwareItem>, HalError>;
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
