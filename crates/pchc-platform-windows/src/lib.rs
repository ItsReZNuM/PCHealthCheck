//! Windows 10/11 Hardware Abstraction Layer implementation.
//!
//! All Win32, WMI, COM, DXGI, SetupAPI, WASAPI, and SMBIOS calls are isolated
//! in this crate behind `pchc_hal::HardwareDiscoveryHal`.

mod audio_dsp;
mod audio_net;
mod audit_os_fw;
mod battery_ioctl;
mod cpu;
mod display_input_cam;
mod dxgi_display;
mod pnp_usb;
mod ports_net_bt;
mod smbios;
mod storage_smart;
mod sys_security;
mod telemetry_cpu_gpu;
mod wmi_probes;

use async_trait::async_trait;
use chrono::Utc;
use pchc_core::{
    AdditionalHardwareItem, AudioMicSampleResult, AudioTestMode, BatterySummary, CpuSummary,
    DataSource, DriverHealthSummary, FirmwareSecurityReport, MemorySummary, OsHealthReport,
    StorageSmartSnapshot, SystemInventory,
};
use pchc_hal::{
    BatteryLiveSnapshot, BatteryReportHistoryEntry, CameraDeviceDescriptor, CpuTelemetrySnapshot,
    DetailedDisplayInfo, GpuTelemetrySnapshot, HalError, HardwareDiscoveryHal,
    InputHardwareCapabilities, InteractivePeripheralHal, LocalNetworkPingResult,
    MountedVolumeInfo, NetworkEnvironmentSnapshot, PlatformTelemetryHal, SystemAuditHal,
    UsbPortTopologyEntry,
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

#[async_trait]
impl InteractivePeripheralHal for WindowsDiscoveryHal {
    async fn inspect_displays_detailed(&self) -> Result<Vec<DetailedDisplayInfo>, HalError> {
        tokio::task::spawn_blocking(display_input_cam::inspect_displays_detailed_blocking)
            .await
            .map_err(|e| HalError::QueryFailed(format!("display inspect task failed: {e}")))
    }

    async fn inspect_input_capabilities(&self) -> Result<InputHardwareCapabilities, HalError> {
        tokio::task::spawn_blocking(display_input_cam::inspect_input_capabilities_blocking)
            .await
            .map_err(|e| HalError::QueryFailed(format!("input caps task failed: {e}")))
    }

    async fn enumerate_cameras(&self) -> Result<Vec<CameraDeviceDescriptor>, HalError> {
        tokio::task::spawn_blocking(display_input_cam::enumerate_cameras_blocking)
            .await
            .map_err(|e| HalError::QueryFailed(format!("camera enum task failed: {e}")))
    }

    async fn play_audio_test_signal(&self, mode: AudioTestMode) -> Result<String, HalError> {
        tokio::task::spawn_blocking(move || audio_dsp::play_audio_test_signal_blocking(mode))
            .await
            .map_err(|e| HalError::QueryFailed(format!("audio playback task failed: {e}")))?
            .map_err(HalError::QueryFailed)
    }

    async fn record_and_analyze_mic(&self, duration_ms: u64) -> Result<AudioMicSampleResult, HalError> {
        tokio::task::spawn_blocking(move || audio_dsp::record_and_analyze_mic_blocking(duration_ms))
            .await
            .map_err(|e| HalError::QueryFailed(format!("mic capture task failed: {e}")))?
            .map_err(HalError::QueryFailed)
    }

    async fn replay_last_mic_sample(&self) -> Result<(), HalError> {
        tokio::task::spawn_blocking(audio_dsp::replay_last_mic_sample_blocking)
            .await
            .map_err(|e| HalError::QueryFailed(format!("mic replay task failed: {e}")))?
            .map_err(HalError::QueryFailed)
    }

    async fn list_mounted_volumes(&self) -> Result<Vec<MountedVolumeInfo>, HalError> {
        tokio::task::spawn_blocking(ports_net_bt::list_mounted_volumes_blocking)
            .await
            .map_err(|e| HalError::QueryFailed(format!("volume list task failed: {e}")))
    }

    async fn verify_removable_volume(&self, root_path: &str) -> Result<String, HalError> {
        let root = root_path.to_string();
        tokio::task::spawn_blocking(move || ports_net_bt::probe_removable_volume_write_test(&root))
            .await
            .map_err(|e| HalError::QueryFailed(format!("volume write probe task failed: {e}")))?
            .map_err(HalError::QueryFailed)
    }

    async fn list_usb_ports(&self) -> Result<Vec<UsbPortTopologyEntry>, HalError> {
        tokio::task::spawn_blocking(ports_net_bt::list_usb_ports_blocking)
            .await
            .map_err(|e| HalError::QueryFailed(format!("usb port list task failed: {e}")))
    }

    async fn inspect_network_and_bluetooth(&self) -> Result<NetworkEnvironmentSnapshot, HalError> {
        tokio::task::spawn_blocking(ports_net_bt::inspect_network_and_bluetooth_blocking)
            .await
            .map_err(|e| HalError::QueryFailed(format!("net/bt inspect task failed: {e}")))
    }

    async fn ping_local_gateway(&self, target_ip: &str) -> Result<LocalNetworkPingResult, HalError> {
        let ip = target_ip.to_string();
        tokio::task::spawn_blocking(move || ports_net_bt::ping_ipv4_blocking(&ip))
            .await
            .map_err(|e| HalError::QueryFailed(format!("icmp ping task failed: {e}")))?
            .map_err(HalError::QueryFailed)
    }

    async fn probe_internet_reachability(&self) -> Result<LocalNetworkPingResult, HalError> {
        // Explicit user-initiated reachability probe only (never automatic)
        tokio::task::spawn_blocking(|| ports_net_bt::ping_ipv4_blocking("1.1.1.1"))
            .await
            .map_err(|e| HalError::QueryFailed(format!("internet probe task failed: {e}")))?
            .map_err(HalError::QueryFailed)
    }
}

#[async_trait]
impl SystemAuditHal for WindowsDiscoveryHal {
    async fn inspect_firmware_and_security(
        &self,
        inventory: Option<&SystemInventory>,
    ) -> Result<FirmwareSecurityReport, HalError> {
        let inv_cloned = inventory.cloned();
        tokio::task::spawn_blocking(move || {
            audit_os_fw::inspect_firmware_and_security_blocking(inv_cloned.as_ref())
        })
        .await
        .map_err(|e| HalError::QueryFailed(format!("firmware audit task failed: {e}")))
    }

    async fn inspect_windows_os_and_logs(
        &self,
        inventory: Option<&SystemInventory>,
    ) -> Result<OsHealthReport, HalError> {
        let inv_cloned = inventory.cloned();
        tokio::task::spawn_blocking(move || {
            audit_os_fw::inspect_windows_os_and_logs_blocking(inv_cloned.as_ref())
        })
        .await
        .map_err(|e| HalError::QueryFailed(format!("os log audit task failed: {e}")))
    }

    async fn inspect_additional_hardware(
        &self,
        inventory: Option<&SystemInventory>,
    ) -> Result<Vec<AdditionalHardwareItem>, HalError> {
        let inv_cloned = inventory.cloned();
        tokio::task::spawn_blocking(move || {
            audit_os_fw::inspect_additional_hardware_blocking(inv_cloned.as_ref())
        })
        .await
        .map_err(|e| HalError::QueryFailed(format!("additional hw audit task failed: {e}")))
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

/// Polls physical key states via Win32 `GetAsyncKeyState` for the given virtual-key (`VK_*`) codes.
/// Works independently of active input language (e.g. English or Persian keyboard layouts).
pub fn poll_pressed_virtual_keys(vkeys: &[u16]) -> Vec<u16> {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    vkeys
        .iter()
        .copied()
        .filter(|&vk| {
            // SAFETY: GetAsyncKeyState is a safe read-only Win32 user32 query taking a VK code.
            let state = unsafe { GetAsyncKeyState(i32::from(vk)) };
            (state as u16 & 0x8000) != 0
        })
        .collect()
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

    #[tokio::test]
    async fn live_windows_phase4_interactive_probes_succeed() -> Result<(), HalError> {
        let hal = WindowsDiscoveryHal::new();
        let displays = hal.inspect_displays_detailed().await?;
        assert!(!displays.is_empty());
        let inputs = hal.inspect_input_capabilities().await?;
        assert!(inputs.keyboard_count + inputs.mouse_count > 0);
        let _cams = hal.enumerate_cameras().await?;
        let vols = hal.list_mounted_volumes().await?;
        assert!(!vols.is_empty());
        let _usb = hal.list_usb_ports().await?;
        let _net = hal.inspect_network_and_bluetooth().await?;
        Ok(())
    }

    #[tokio::test]
    async fn live_windows_phase5_system_audits_succeed() -> Result<(), HalError> {
        let hal = WindowsDiscoveryHal::new();
        let fw = hal.inspect_firmware_and_security(None).await?;
        assert!(fw.read_only_verified);
        let os = hal.inspect_windows_os_and_logs(None).await?;
        assert!(!os.software_vs_hardware_summary.is_empty());
        let extra = hal.inspect_additional_hardware(None).await?;
        assert!(!extra.is_empty());
        Ok(())
    }
}
