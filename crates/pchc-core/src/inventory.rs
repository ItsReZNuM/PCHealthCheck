use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Provenance of discovered hardware fields for traceability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataSource {
    Smbios,
    Cpuid,
    Win32Api,
    Dxgi,
    SetupApi,
    Wmi,
    Wasapi,
    IpHelper,
    VendorSdk,
}

/// Complete hardware & environment snapshot collected during initial discovery.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemInventory {
    pub captured_at: DateTime<Utc>,
    pub platform: PlatformEnvironment,
    pub system: SystemIdentity,
    pub motherboard: MotherboardInfo,
    pub bios: BiosInfo,
    pub cpu: CpuSummary,
    pub gpus: Vec<GpuSummary>,
    pub memory: MemorySummary,
    pub storage: Vec<StorageSummary>,
    pub displays: Vec<DisplaySummary>,
    pub battery: BatterySummary,
    pub network_adapters: Vec<NetworkAdapterSummary>,
    pub usb_controllers: Vec<UsbControllerSummary>,
    pub audio_devices: Vec<AudioDeviceSummary>,
    pub webcams: Vec<WebcamSummary>,
    pub sensors_and_extras: Vec<ExtraHardwareSummary>,
    pub drivers: DriverHealthSummary,
    pub security_firmware: SecurityFirmwareSummary,
    pub discovery_warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformEnvironment {
    pub os_name: String,
    pub os_version: String,
    pub os_build: Option<String>,
    pub architecture: String,
    pub hostname: Option<String>,
    pub is_elevated: bool,
    pub os_activation_status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemIdentity {
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub serial_number: Option<String>,
    pub sku: Option<String>,
    pub uuid: Option<String>,
    pub chassis_type: Option<String>,
    pub sources: Vec<DataSource>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotherboardInfo {
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub version: Option<String>,
    pub serial_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BiosInfo {
    pub vendor: Option<String>,
    pub version: Option<String>,
    pub release_date: Option<String>,
    pub firmware_mode: FirmwareMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FirmwareMode {
    Uefi,
    LegacyBios,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuSummary {
    pub vendor: Option<String>,
    pub brand: Option<String>,
    pub family: Option<u32>,
    pub model: Option<u32>,
    pub stepping: Option<u32>,
    pub physical_cores: Option<u32>,
    pub logical_threads: Option<u32>,
    pub base_clock_mhz: Option<u32>,
    pub max_clock_mhz: Option<u32>,
    pub l1_cache_kb: Option<u32>,
    pub l2_cache_kb: Option<u32>,
    pub l3_cache_kb: Option<u32>,
    pub virtualization_supported: Option<bool>,
    pub virtualization_enabled_in_firmware: Option<bool>,
    pub isa_features: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GpuKind {
    Integrated,
    Discrete,
    SoftwareOrVirtual,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuSummary {
    pub name: String,
    pub vendor: String,
    pub kind: GpuKind,
    pub vendor_id: Option<u32>,
    pub device_id: Option<u32>,
    pub dedicated_vram_mb: Option<u64>,
    pub shared_memory_mb: Option<u64>,
    pub driver_version: Option<String>,
    pub driver_date: Option<String>,
    pub pnp_device_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemorySummary {
    pub total_physical_mb: Option<u64>,
    pub smbios_max_capacity_mb: Option<u64>,
    pub total_slots: Option<u32>,
    pub populated_slots: u32,
    pub channel_mode_hint: Option<String>,
    pub ecc_supported: Option<bool>,
    pub modules: Vec<MemoryModuleInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryModuleInfo {
    pub slot_locator: Option<String>,
    pub bank_label: Option<String>,
    pub capacity_mb: Option<u64>,
    pub memory_type: Option<String>,
    pub configured_speed_mts: Option<u32>,
    pub max_speed_mts: Option<u32>,
    pub manufacturer: Option<String>,
    pub part_number: Option<String>,
    pub serial_number: Option<String>,
    pub form_factor: Option<String>,
    pub data_width_bits: Option<u16>,
    pub total_width_bits: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageSummary {
    pub device_index: Option<u32>,
    pub model: String,
    pub serial_number: Option<String>,
    pub firmware_revision: Option<String>,
    pub capacity_bytes: Option<u64>,
    pub interface_type: Option<String>,
    pub media_type: Option<String>,
    pub is_removable: bool,
    pub pnp_device_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplaySummary {
    pub name: String,
    pub adapter_name: Option<String>,
    pub width_px: Option<u32>,
    pub height_px: Option<u32>,
    pub refresh_rate_hz: Option<u32>,
    pub bits_per_color: Option<u32>,
    pub is_primary: bool,
    pub is_internal_guess: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatterySummary {
    pub present: bool,
    pub count: u32,
    pub ac_online: Option<bool>,
    pub charge_percent: Option<u8>,
    pub charging_state: Option<String>,
    pub name: Option<String>,
    pub manufacturer: Option<String>,
    pub chemistry: Option<String>,
    pub serial_number: Option<String>,
    pub design_capacity_mwh: Option<u32>,
    pub full_charge_capacity_mwh: Option<u32>,
    pub cycle_count: Option<u32>,
    pub health_percent: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NetworkAdapterKind {
    Ethernet,
    Wifi,
    Bluetooth,
    VirtualOrTunnel,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkAdapterSummary {
    pub name: String,
    pub description: Option<String>,
    pub kind: NetworkAdapterKind,
    pub mac_address: Option<String>,
    pub is_up: bool,
    pub link_speed_mbps: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsbControllerSummary {
    pub name: String,
    pub pnp_device_id: String,
    pub manufacturer: Option<String>,
    pub status_ok: bool,
    pub problem_code: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceSummary {
    pub id: String,
    pub name: String,
    pub direction: String, // "Output" | "Input"
    pub is_default: bool,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebcamSummary {
    pub name: String,
    pub pnp_device_id: Option<String>,
    pub status_ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtraHardwareSummary {
    pub category: String,
    pub name: String,
    pub pnp_device_id: Option<String>,
    pub status_ok: bool,
    pub problem_code: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverHealthSummary {
    pub total_pnp_devices: usize,
    pub problem_devices: Vec<PnPProblemDevice>,
    pub unknown_devices_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PnPProblemDevice {
    pub name: String,
    pub pnp_device_id: String,
    pub class_name: Option<String>,
    pub problem_code: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityFirmwareSummary {
    pub tpm_present: Option<bool>,
    pub tpm_enabled: Option<bool>,
    pub tpm_spec_version: Option<String>,
    pub secure_boot_enabled: Option<bool>,
    pub bitlocker_status: Option<String>,
    pub defender_enabled: Option<bool>,
    pub notes: Vec<String>,
}

/// Optional advertised specification supplied by the technician/shop to detect discrepancies.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AdvertisedSpec {
    pub expected_model: Option<String>,
    pub expected_cpu: Option<String>,
    pub expected_ram_gb: Option<u64>,
    pub expected_storage_gb: Option<u64>,
    pub expected_gpu: Option<String>,
}

/// Difference observed between advertised spec and actual discovered hardware.
/// Always reported as a factual observation for review, never as proof of fraud.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpecMismatch {
    pub field: String,
    pub advertised_value: String,
    pub actual_value: String,
    pub note: String,
}

/// Compares optional advertised expectations against actual discovered hardware.
pub fn compare_advertised_spec(
    advertised: &AdvertisedSpec,
    actual: &SystemInventory,
) -> Vec<SpecMismatch> {
    let mut mismatches = Vec::new();

    if let Some(exp_model) = advertised.expected_model.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let actual_model = actual.system.model.as_deref().unwrap_or("Unknown");
        if !actual_model.to_lowercase().contains(&exp_model.to_lowercase()) {
            mismatches.push(SpecMismatch {
                field: "System Model".to_string(),
                advertised_value: exp_model.to_string(),
                actual_value: actual_model.to_string(),
                note: "Reported model string differs from advertised label; verify chassis sticker and BIOS SKU.".to_string(),
            });
        }
    }

    if let Some(exp_cpu) = advertised.expected_cpu.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let actual_cpu = actual.cpu.brand.as_deref().unwrap_or("Unknown");
        if !actual_cpu.to_lowercase().contains(&exp_cpu.to_lowercase()) {
            mismatches.push(SpecMismatch {
                field: "Processor (CPU)".to_string(),
                advertised_value: exp_cpu.to_string(),
                actual_value: actual_cpu.to_string(),
                note: "Installed CPU differs from expected model; check BIOS/CPUID details.".to_string(),
            });
        }
    }

    if let Some(exp_ram_gb) = advertised.expected_ram_gb
        && let Some(actual_mb) = actual.memory.total_physical_mb {
            let actual_gb = (actual_mb as f64 / 1024.0).round() as u64;
            if actual_gb != exp_ram_gb {
                mismatches.push(SpecMismatch {
                    field: "Memory (RAM)".to_string(),
                    advertised_value: format!("{exp_ram_gb} GB"),
                    actual_value: format!("{actual_gb} GB ({actual_mb} MB)"),
                    note: "Detected physical RAM differs from advertised capacity; check unseated DIMM or BIOS reserved allocation.".to_string(),
                });
            }
        }

    if let Some(exp_storage_gb) = advertised.expected_storage_gb {
        let total_gb: u64 = actual
            .storage
            .iter()
            .filter(|d| !d.is_removable)
            .filter_map(|d| d.capacity_bytes)
            .map(|b| b / 1_000_000_000)
            .sum();
        // Allow decimal GB vs GiB tolerance (~10%) before flagging
        let diff = total_gb.abs_diff(exp_storage_gb);
        if diff > (exp_storage_gb / 10).max(16) {
            mismatches.push(SpecMismatch {
                field: "Internal Storage".to_string(),
                advertised_value: format!("{exp_storage_gb} GB"),
                actual_value: format!("{total_gb} GB (decimal)"),
                note: "Total internal storage capacity differs noticeably from expected capacity.".to_string(),
            });
        }
    }

    if let Some(exp_gpu) = advertised.expected_gpu.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let matched = actual
            .gpus
            .iter()
            .any(|g| g.name.to_lowercase().contains(&exp_gpu.to_lowercase()));
        if !matched {
            let names: Vec<&str> = actual.gpus.iter().map(|g| g.name.as_str()).collect();
            mismatches.push(SpecMismatch {
                field: "Graphics (GPU)".to_string(),
                advertised_value: exp_gpu.to_string(),
                actual_value: if names.is_empty() {
                    "None detected".to_string()
                } else {
                    names.join(", ")
                },
                note: "Expected GPU adapter not found; verify if discrete GPU is disabled in BIOS or missing drivers.".to_string(),
            });
        }
    }

    mismatches
}

/// Normalizes OEM placeholder strings (e.g. "To be filled by O.E.M.") to None.
pub fn normalize_oem_string(raw: Option<String>) -> Option<String> {
    let trimmed = raw?.trim().to_string();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    const PLACEHOLDERS: [&str; 9] = [
        "to be filled by o.e.m.",
        "to be filled by oem",
        "default string",
        "system serial number",
        "system product name",
        "system manufacturer",
        "not specified",
        "none",
        "n/a",
    ];
    if PLACEHOLDERS.contains(&lower.as_str()) {
        None
    } else {
        Some(trimmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn normalizes_oem_placeholders() {
        assert_eq!(normalize_oem_string(Some("  To be filled by O.E.M. ".into())), None);
        assert_eq!(normalize_oem_string(Some("Default string".into())), None);
        assert_eq!(normalize_oem_string(Some("".into())), None);
        assert_eq!(
            normalize_oem_string(Some(" ThinkPad T14 Gen 3 ".into())),
            Some("ThinkPad T14 Gen 3".to_string())
        );
    }

    #[test]
    fn detects_spec_mismatch_without_false_positive() {
        let inv = SystemInventory {
            captured_at: Utc::now(),
            platform: PlatformEnvironment {
                os_name: "Windows".into(),
                os_version: "11".into(),
                os_build: Some("22631".into()),
                architecture: "x86_64".into(),
                hostname: Some("LAB-01".into()),
                is_elevated: false,
                os_activation_status: None,
            },
            system: SystemIdentity {
                manufacturer: Some("Lenovo".into()),
                model: Some("ThinkPad T14".into()),
                serial_number: Some("PF12345".into()),
                sku: None,
                uuid: None,
                chassis_type: Some("Notebook".into()),
                sources: vec![DataSource::Smbios],
            },
            motherboard: MotherboardInfo {
                manufacturer: None,
                product: None,
                version: None,
                serial_number: None,
            },
            bios: BiosInfo {
                vendor: None,
                version: None,
                release_date: None,
                firmware_mode: FirmwareMode::Uefi,
            },
            cpu: CpuSummary {
                vendor: Some("GenuineIntel".into()),
                brand: Some("12th Gen Intel(R) Core(TM) i7-1265U".into()),
                family: None,
                model: None,
                stepping: None,
                physical_cores: Some(10),
                logical_threads: Some(12),
                base_clock_mhz: None,
                max_clock_mhz: None,
                l1_cache_kb: None,
                l2_cache_kb: None,
                l3_cache_kb: None,
                virtualization_supported: Some(true),
                virtualization_enabled_in_firmware: Some(true),
                isa_features: vec![],
            },
            gpus: vec![],
            memory: MemorySummary {
                total_physical_mb: Some(16384),
                smbios_max_capacity_mb: None,
                total_slots: Some(2),
                populated_slots: 1,
                channel_mode_hint: None,
                ecc_supported: Some(false),
                modules: vec![],
            },
            storage: vec![],
            displays: vec![],
            battery: BatterySummary {
                present: true,
                count: 1,
                ac_online: Some(true),
                charge_percent: Some(80),
                charging_state: None,
                name: None,
                manufacturer: None,
                chemistry: None,
                serial_number: None,
                design_capacity_mwh: None,
                full_charge_capacity_mwh: None,
                cycle_count: None,
                health_percent: None,
            },
            network_adapters: vec![],
            usb_controllers: vec![],
            audio_devices: vec![],
            webcams: vec![],
            sensors_and_extras: vec![],
            drivers: DriverHealthSummary {
                total_pnp_devices: 0,
                problem_devices: vec![],
                unknown_devices_count: 0,
            },
            security_firmware: SecurityFirmwareSummary {
                tpm_present: None,
                tpm_enabled: None,
                tpm_spec_version: None,
                secure_boot_enabled: None,
                bitlocker_status: None,
                defender_enabled: None,
                notes: vec![],
            },
            discovery_warnings: vec![],
        };

        let adv = AdvertisedSpec {
            expected_model: Some("T14".into()),
            expected_cpu: Some("i7-1265U".into()),
            expected_ram_gb: Some(32),
            expected_storage_gb: None,
            expected_gpu: None,
        };
        let mismatches = compare_advertised_spec(&adv, &inv);
        assert_eq!(mismatches.len(), 1);
        assert_eq!(mismatches[0].field, "Memory (RAM)");
    }
}
