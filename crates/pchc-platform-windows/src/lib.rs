//! Windows 10/11 Hardware Abstraction Layer implementation.
//!
//! All Win32, WMI, COM, DXGI, SetupAPI, WASAPI, and SMBIOS calls are isolated
//! in this crate behind `pchc_hal::HardwareDiscoveryHal`.

mod audio_net;
mod battery_ioctl;
mod cpu;
mod dxgi_display;
mod pnp_usb;
mod smbios;
mod storage_smart;
mod sys_security;
mod telemetry_cpu_gpu;
mod wmi_probes;

use async_trait::async_trait;
use chrono::Utc;
use pchc_core::{
    BatterySummary, CpuSummary, DataSource, DriverHealthSummary, MemorySummary,
    StorageSmartSnapshot, SystemInventory,
};
use pchc_hal::{
    BatteryLiveSnapshot, BatteryReportHistoryEntry, CpuTelemetrySnapshot, GpuTelemetrySnapshot,
    HalError, HardwareDiscoveryHal, PlatformTelemetryHal,
};

#[derive(Debug, Default)]
pub struct WindowsDiscoveryHal;

impl WindowsDiscoveryHal {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl HardwareDiscoveryHal for WindowsDiscoveryHal {
    fn backend_name(&self) -> &'static str {
        "Windows User-Mode HAL (Win32 + SMBIOS + DXGI + SetupAPI + WMI)"
    }

    fn is_bootable_environment(&self) -> bool {
        false
    }

    async fn discover_system(&self) -> Result<SystemInventory, HalError> {
        tokio::task::spawn_blocking(discover_blocking)
            .await
            .map_err(|e| HalError::QueryFailed(format!("discovery task panicked/cancelled: {e}")))?
    }
}

/// Public synchronous helper used by `pchc-elevated-probe` when invoked as Admin.
pub fn read_storage_smart_sync() -> Vec<StorageSmartSnapshot> {
    storage_smart::read_storage_smart_blocking()
}

#[async_trait]
impl PlatformTelemetryHal for WindowsDiscoveryHal {
    async fn sample_cpu_telemetry(&self) -> Result<CpuTelemetrySnapshot, HalError> {
        tokio::task::spawn_blocking(telemetry_cpu_gpu::sample_cpu_telemetry_blocking)
            .await
            .map_err(|e| HalError::QueryFailed(format!("cpu telemetry task failed: {e}")))
    }

    async fn sample_gpu_telemetry(&self) -> Result<Vec<GpuTelemetrySnapshot>, HalError> {
        tokio::task::spawn_blocking(telemetry_cpu_gpu::sample_gpu_telemetry_blocking)
            .await
            .map_err(|e| HalError::QueryFailed(format!("gpu telemetry task failed: {e}")))
    }

    async fn read_storage_smart(&self) -> Result<Vec<StorageSmartSnapshot>, HalError> {
        tokio::task::spawn_blocking(storage_smart::read_storage_smart_blocking)
            .await
            .map_err(|e| HalError::QueryFailed(format!("storage SMART task failed: {e}")))
    }

    async fn read_battery_live(&self) -> Result<BatteryLiveSnapshot, HalError> {
        tokio::task::spawn_blocking(battery_ioctl::read_battery_live_blocking)
            .await
            .map_err(|e| HalError::QueryFailed(format!("battery IOCTL task failed: {e}")))
    }

    async fn run_battery_report_history(&self) -> Result<Vec<BatteryReportHistoryEntry>, HalError> {
        tokio::task::spawn_blocking(battery_ioctl::run_battery_report_history_blocking)
            .await
            .map_err(|e| HalError::QueryFailed(format!("batteryreport task failed: {e}")))?
            .map_err(HalError::QueryFailed)
    }

    async fn run_elevated_storage_smart(&self) -> Result<Vec<StorageSmartSnapshot>, HalError> {
        tokio::task::spawn_blocking(storage_smart::run_elevated_storage_smart_blocking)
            .await
            .map_err(|e| HalError::QueryFailed(format!("elevated probe task failed: {e}")))?
            .map_err(HalError::PermissionDenied)
    }
}

fn discover_blocking() -> Result<SystemInventory, HalError> {
    let mut warnings = Vec::new();

    let platform = sys_security::collect_platform_environment();
    let mut smbios_out = smbios::collect_smbios(&mut warnings);
    smbios_out.bios.firmware_mode = sys_security::detect_firmware_mode();
    let mut cpu: CpuSummary = cpu::collect_cpu();
    cpu.base_clock_mhz = cpu.base_clock_mhz.or(smbios_out.cpu_current_speed_mhz);
    cpu.max_clock_mhz = cpu.max_clock_mhz.or(smbios_out.cpu_max_speed_mhz);

    let (mut gpus, displays) = dxgi_display::collect_dxgi_and_displays(&mut warnings);
    let pnp = pnp_usb::collect_pnp_devices(&mut warnings);
    let audio_devices = audio_net::collect_audio_devices(&mut warnings);
    let network_adapters = audio_net::collect_network_adapters(&mut warnings);

    let wmi_data = wmi_probes::collect_wmi_enrichment(&mut warnings);

    // Enrich platform OS details from WMI if available
    let mut platform = platform;
    if let Some(caption) = wmi_data.os_caption {
        platform.os_name = caption;
    }
    if let Some(ver) = wmi_data.os_version {
        platform.os_version = ver;
    }
    platform.os_activation_status = wmi_data.os_activation;

    // Enrich GPUs with WMI driver versions & dates
    for gpu in &mut gpus {
        let gpu_lower = gpu.name.to_ascii_lowercase();
        if let Some(vc) = wmi_data.video_controllers.iter().find(|v| {
            let vn = v.name.to_ascii_lowercase();
            vn == gpu_lower || vn.contains(&gpu_lower) || gpu_lower.contains(&vn)
        }) {
            gpu.driver_version = vc.driver_version.clone();
            gpu.driver_date = vc.driver_date.clone();
            gpu.pnp_device_id = vc.pnp_device_id.clone();
        }
    }

    // Memory enrichment: combine SMBIOS DIMM array + Win32 physical RAM fallback
    let mut memory: MemorySummary = smbios_out.memory;
    if memory.total_physical_mb.is_none() {
        memory.total_physical_mb = sys_security::get_physical_memory_mb();
    }

    // Battery summary: combine Win32 power status + SMBIOS portable battery + WMI battery health
    let power_status = sys_security::get_power_status();
    let mut battery = BatterySummary {
        present: power_status.has_battery || wmi_data.battery.is_some() || smbios_out.battery.is_some(),
        count: u32::from(power_status.has_battery),
        ac_online: power_status.ac_online,
        charge_percent: power_status.charge_percent,
        charging_state: power_status.charging_state,
        name: None,
        manufacturer: None,
        chemistry: None,
        serial_number: None,
        design_capacity_mwh: None,
        full_charge_capacity_mwh: None,
        cycle_count: None,
        health_percent: None,
    };

    if let Some(sb) = smbios_out.battery {
        battery.name = sb.name;
        battery.manufacturer = sb.manufacturer;
        battery.chemistry = sb.chemistry;
        battery.serial_number = sb.serial_number;
        battery.design_capacity_mwh = sb.design_capacity_mwh;
    }
    if let Some(wb) = wmi_data.battery {
        battery.count = wb.count.max(battery.count);
        battery.name = battery.name.or(wb.name);
        battery.manufacturer = battery.manufacturer.or(wb.manufacturer);
        battery.chemistry = battery.chemistry.or(wb.chemistry);
        battery.serial_number = battery.serial_number.or(wb.serial_number);
        battery.design_capacity_mwh = wb.design_capacity_mwh.or(battery.design_capacity_mwh);
        battery.full_charge_capacity_mwh = wb.full_charge_capacity_mwh;
        battery.cycle_count = wb.cycle_count;
        if let (Some(full), Some(design)) =
            (battery.full_charge_capacity_mwh, battery.design_capacity_mwh)
            && design > 0 {
                battery.health_percent = Some(((full as f32 / design as f32) * 100.0).min(100.0));
            }
    }

    // Security & Firmware synthesis
    let mut security_firmware =
        sys_security::collect_security_basics(smbios_out.tpm_present, smbios_out.tpm_description);
    if let Some(tpm) = wmi_data.tpm_info {
        security_firmware.tpm_present = Some(true);
        security_firmware.tpm_enabled = tpm.is_enabled;
        security_firmware.tpm_spec_version = tpm.spec_version.or(security_firmware.tpm_spec_version);
    }
    if wmi_data.defender_enabled.is_some() {
        security_firmware.defender_enabled = wmi_data.defender_enabled;
    }
    if wmi_data.bitlocker_status.is_some() {
        security_firmware.bitlocker_status = wmi_data.bitlocker_status;
    }
    security_firmware.notes.extend(wmi_data.security_notes);

    let mut system = smbios_out.system;
    if !system.sources.contains(&DataSource::Win32Api) {
        system.sources.push(DataSource::Win32Api);
    }

    Ok(SystemInventory {
        captured_at: Utc::now(),
        platform,
        system,
        motherboard: smbios_out.motherboard,
        bios: smbios_out.bios,
        cpu,
        gpus,
        memory,
        storage: wmi_data.storage,
        displays,
        battery,
        network_adapters,
        usb_controllers: pnp.usb_controllers,
        audio_devices,
        webcams: pnp.webcams,
        sensors_and_extras: pnp.extras,
        drivers: DriverHealthSummary {
            total_pnp_devices: pnp.total_devices,
            problem_devices: pnp.problem_devices,
            unknown_devices_count: pnp.unknown_devices_count,
        },
        security_firmware,
        discovery_warnings: warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn live_windows_discovery_returns_real_hardware() -> Result<(), HalError> {
        let hal = WindowsDiscoveryHal::new();
        let inv = hal.discover_system().await?;
        assert!(!inv.platform.os_name.is_empty());
        assert!(inv.cpu.logical_threads.unwrap_or(0) > 0);
        assert!(inv.memory.total_physical_mb.unwrap_or(0) > 0);
        assert!(inv.drivers.total_pnp_devices > 0);
        Ok(())
    }

    #[tokio::test]
    async fn live_windows_phase3_telemetry_probes_succeed() -> Result<(), HalError> {
        let hal = WindowsDiscoveryHal::new();
        let cpu = hal.sample_cpu_telemetry().await?;
        assert!(cpu.total_usage_pct.is_some());
        let gpus = hal.sample_gpu_telemetry().await?;
        assert!(!gpus.is_empty());
        let smart = hal.read_storage_smart().await?;
        assert!(!smart.is_empty());
        let _bat = hal.read_battery_live().await?;
        Ok(())
    }
}
