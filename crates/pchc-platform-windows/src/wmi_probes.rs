use pchc_core::StorageSummary;
use serde::Deserialize;
use wmi::{COMLibrary, WMIConnection};

pub struct WmiEnrichment {
    pub os_caption: Option<String>,
    pub os_version: Option<String>,
    pub os_activation: Option<String>,
    pub video_controllers: Vec<WmiVideoController>,
    pub storage: Vec<StorageSummary>,
    pub battery: Option<WmiBatteryInfo>,
    pub tpm_info: Option<WmiTpmInfo>,
    pub defender_enabled: Option<bool>,
    pub bitlocker_status: Option<String>,
    pub security_notes: Vec<String>,
}

pub struct WmiVideoController {
    pub name: String,
    pub driver_version: Option<String>,
    pub driver_date: Option<String>,
    pub pnp_device_id: Option<String>,
}

pub struct WmiBatteryInfo {
    pub count: u32,
    pub name: Option<String>,
    pub manufacturer: Option<String>,
    pub chemistry: Option<String>,
    pub serial_number: Option<String>,
    pub design_capacity_mwh: Option<u32>,
    pub full_charge_capacity_mwh: Option<u32>,
    pub cycle_count: Option<u32>,
}

pub struct WmiTpmInfo {
    pub is_enabled: Option<bool>,
    pub spec_version: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Win32OperatingSystem {
    caption: Option<String>,
    version: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SoftwareLicensingProduct {
    license_status: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Win32VideoController {
    name: Option<String>,
    driver_version: Option<String>,
    driver_date: Option<String>,
    #[serde(rename = "PNPDeviceID")]
    pnp_device_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Win32DiskDrive {
    index: Option<u32>,
    model: Option<String>,
    serial_number: Option<String>,
    firmware_revision: Option<String>,
    size: Option<u64>,
    interface_type: Option<String>,
    media_type: Option<String>,
    #[serde(rename = "PNPDeviceID")]
    pnp_device_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MsftPhysicalDisk {
    device_id: Option<String>,
    friendly_name: Option<String>,
    serial_number: Option<String>,
    firmware_version: Option<String>,
    media_type: Option<u16>,
    bus_type: Option<u16>,
    size: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Win32Battery {
    name: Option<String>,
    device_id: Option<String>,
    design_capacity: Option<u32>,
    full_charge_capacity: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct BatteryStaticData {
    device_name: Option<String>,
    manufacture_name: Option<String>,
    serial_number: Option<String>,
    designed_capacity: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct BatteryFullChargedCapacity {
    full_charged_capacity: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct BatteryCycleCount {
    cycle_count: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Win32Tpm {
    is_enabled_initial_value: Option<bool>,
    spec_version: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MsftMpComputerStatus {
    real_time_protection_enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Win32EncryptableVolume {
    drive_letter: Option<String>,
    protection_status: Option<u32>,
}

pub fn collect_wmi_enrichment(warnings: &mut Vec<String>) -> WmiEnrichment {
    let mut out = WmiEnrichment {
        os_caption: None,
        os_version: None,
        os_activation: None,
        video_controllers: Vec::new(),
        storage: Vec::new(),
        battery: None,
        tpm_info: None,
        defender_enabled: None,
        bitlocker_status: None,
        security_notes: Vec::new(),
    };

    let com = match COMLibrary::new().or_else(|_| COMLibrary::without_security()) {
        Ok(c) => c,
        Err(e) => {
            warnings.push(format!("WMI COM initialization failed: {e}"));
            return out;
        }
    };

    if let Ok(cimv2) = WMIConnection::new(com) {
        if let Ok(os_rows) = cimv2.raw_query::<Win32OperatingSystem>("SELECT Caption, Version FROM Win32_OperatingSystem")
            && let Some(os) = os_rows.into_iter().next() {
                out.os_caption = os.caption.map(|s| s.trim().to_string());
                out.os_version = os.version;
            }

        if let Ok(lic_rows) = cimv2.raw_query::<SoftwareLicensingProduct>(
            "SELECT LicenseStatus, PartialProductKey FROM SoftwareLicensingProduct WHERE ApplicationID = '55c92734-d682-4d71-983e-d6ec3f16059f' AND PartialProductKey IS NOT NULL",
        )
            && let Some(lic) = lic_rows.into_iter().next() {
                let status = match lic.license_status {
                    Some(1) => "Licensed / Activated",
                    Some(0) => "Unlicensed",
                    Some(2..=4) => "Grace Period",
                    Some(5) => "Notification Mode",
                    Some(6) => "Extended Grace",
                    _ => "Unknown",
                };
                out.os_activation = Some(status.to_string());
            }

        if let Ok(vc_rows) = cimv2.raw_query::<Win32VideoController>(
            "SELECT Name, DriverVersion, DriverDate, PNPDeviceID FROM Win32_VideoController",
        ) {
            for vc in vc_rows {
                if let Some(name) = vc.name {
                    out.video_controllers.push(WmiVideoController {
                        name,
                        driver_version: vc.driver_version,
                        driver_date: vc.driver_date.map(|d| d.chars().take(8).collect()),
                        pnp_device_id: vc.pnp_device_id,
                    });
                }
            }
        }

        if let Ok(disks) = cimv2.raw_query::<Win32DiskDrive>(
            "SELECT Index, Model, SerialNumber, FirmwareRevision, Size, InterfaceType, MediaType, PNPDeviceID FROM Win32_DiskDrive",
        ) {
            for d in disks {
                let media_lower = d.media_type.as_deref().unwrap_or("").to_ascii_lowercase();
                let is_removable = media_lower.contains("removable")
                    || d.interface_type.as_deref() == Some("USB");
                out.storage.push(StorageSummary {
                    device_index: d.index,
                    model: d.model.unwrap_or_else(|| "Unknown Drive".to_string()).trim().to_string(),
                    serial_number: d.serial_number.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
                    firmware_revision: d.firmware_revision.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
                    capacity_bytes: d.size,
                    interface_type: d.interface_type,
                    media_type: d.media_type,
                    is_removable,
                    pnp_device_id: d.pnp_device_id,
                });
            }
        }

        if let Ok(bats) = cimv2.raw_query::<Win32Battery>(
            "SELECT Name, DeviceID, DesignCapacity, FullChargeCapacity FROM Win32_Battery",
        )
            && !bats.is_empty() {
                let count = bats.len() as u32;
                let first = bats.into_iter().next();
                if let Some(b) = first {
                    out.battery = Some(WmiBatteryInfo {
                        count,
                        name: b.name,
                        manufacturer: None,
                        chemistry: None,
                        serial_number: b.device_id,
                        design_capacity_mwh: b.design_capacity,
                        full_charge_capacity_mwh: b.full_charge_capacity,
                        cycle_count: None,
                    });
                }
            }
    } else {
        warnings.push("Failed to open root\\CIMV2 WMI namespace.".to_string());
    }

    // Enrich storage MediaType (SSD/HDD) & BusType (NVMe/SATA/USB) via MSFT_PhysicalDisk
    if let Ok(storage_wmi) = WMIConnection::with_namespace_path(r"root\Microsoft\Windows\Storage", com)
        && let Ok(pdisks) = storage_wmi.raw_query::<MsftPhysicalDisk>(
            "SELECT DeviceId, FriendlyName, SerialNumber, FirmwareVersion, MediaType, BusType, Size FROM MSFT_PhysicalDisk",
        ) {
            for pd in pdisks {
                let idx_opt = pd.device_id.as_deref().and_then(|s| s.parse::<u32>().ok());
                let bus_str = pd.bus_type.map(msft_bus_type_name);
                let media_str = pd.media_type.map(msft_media_type_name);
                if let Some(existing) = out.storage.iter_mut().find(|s| s.device_index == idx_opt) {
                    if let Some(m) = media_str {
                        existing.media_type = Some(m.to_string());
                    }
                    if let Some(b) = bus_str {
                        existing.interface_type = Some(b.to_string());
                        if b == "USB" {
                            existing.is_removable = true;
                        }
                    }
                    if existing.firmware_revision.is_none() {
                        existing.firmware_revision = pd.firmware_version;
                    }
                    if existing.serial_number.is_none() {
                        existing.serial_number = pd.serial_number;
                    }
                    if existing.capacity_bytes.is_none() {
                        existing.capacity_bytes = pd.size;
                    }
                } else if let Some(name) = pd.friendly_name {
                    out.storage.push(StorageSummary {
                        device_index: idx_opt,
                        model: name,
                        serial_number: pd.serial_number,
                        firmware_revision: pd.firmware_version,
                        capacity_bytes: pd.size,
                        interface_type: bus_str.map(str::to_string),
                        media_type: media_str.map(str::to_string),
                        is_removable: bus_str == Some("USB"),
                        pnp_device_id: None,
                    });
                }
            }
        }

    // Enrich battery capacity & cycle count from root\WMI (often requires Admin on some builds)
    if let Ok(root_wmi) = WMIConnection::with_namespace_path(r"root\WMI", com) {
        let mut bat = out.battery.take().unwrap_or(WmiBatteryInfo {
            count: 0,
            name: None,
            manufacturer: None,
            chemistry: None,
            serial_number: None,
            design_capacity_mwh: None,
            full_charge_capacity_mwh: None,
            cycle_count: None,
        });
        let mut got_wmi_bat = false;

        if let Ok(rows) = root_wmi.raw_query::<BatteryStaticData>(
            "SELECT DeviceName, ManufactureName, SerialNumber, DesignedCapacity FROM BatteryStaticData",
        )
            && let Some(r) = rows.into_iter().next() {
                got_wmi_bat = true;
                bat.count = bat.count.max(1);
                bat.name = r.device_name.or(bat.name);
                bat.manufacturer = r.manufacture_name.or(bat.manufacturer);
                bat.serial_number = r.serial_number.or(bat.serial_number);
                bat.design_capacity_mwh = r.designed_capacity.or(bat.design_capacity_mwh);
            }
        if let Ok(rows) = root_wmi.raw_query::<BatteryFullChargedCapacity>(
            "SELECT FullChargedCapacity FROM BatteryFullChargedCapacity",
        )
            && let Some(r) = rows.into_iter().next() {
                got_wmi_bat = true;
                bat.full_charge_capacity_mwh = r.full_charged_capacity.or(bat.full_charge_capacity_mwh);
            }
        if let Ok(rows) = root_wmi.raw_query::<BatteryCycleCount>(
            "SELECT CycleCount FROM BatteryCycleCount",
        )
            && let Some(r) = rows.into_iter().next() {
                got_wmi_bat = true;
                bat.cycle_count = r.cycle_count.filter(|&c| c > 0).or(bat.cycle_count);
            }

        if got_wmi_bat || bat.count > 0 {
            out.battery = Some(bat);
        }
    }

    // Defender status
    if let Ok(def_wmi) = WMIConnection::with_namespace_path(r"root\Microsoft\Windows\Defender", com)
        && let Ok(rows) = def_wmi.raw_query::<MsftMpComputerStatus>(
            "SELECT RealTimeProtectionEnabled FROM MSFT_MpComputerStatus",
        )
            && let Some(r) = rows.into_iter().next() {
                out.defender_enabled = r.real_time_protection_enabled;
            }

    // TPM (often Admin-only)
    if let Ok(tpm_wmi) = WMIConnection::with_namespace_path(r"root\CIMV2\Security\MicrosoftTpm", com) {
        match tpm_wmi.raw_query::<Win32Tpm>("SELECT IsEnabled_InitialValue, SpecVersion FROM Win32_Tpm") {
            Ok(rows) => {
                if let Some(t) = rows.into_iter().next() {
                    out.tpm_info = Some(WmiTpmInfo {
                        is_enabled: t.is_enabled_initial_value,
                        spec_version: t.spec_version,
                    });
                }
            }
            Err(_) => {
                out.security_notes.push("Detailed TPM WMI query requires Administrator privileges.".to_string());
            }
        }
    } else {
        out.security_notes.push("TPM WMI namespace unavailable without elevation.".to_string());
    }

    // BitLocker (often Admin-only)
    if let Ok(bl_wmi) = WMIConnection::with_namespace_path(r"root\CIMV2\Security\MicrosoftVolumeEncryption", com) {
        match bl_wmi.raw_query::<Win32EncryptableVolume>("SELECT DriveLetter, ProtectionStatus FROM Win32_EncryptableVolume") {
            Ok(rows) => {
                let summaries: Vec<String> = rows
                    .into_iter()
                    .map(|v| {
                        let drv = v.drive_letter.unwrap_or_else(|| "?".to_string());
                        let st = match v.protection_status {
                            Some(1) => "Protected",
                            Some(0) => "Unprotected",
                            Some(2) => "Unknown",
                            _ => "N/A",
                        };
                        format!("{drv} ({st})")
                    })
                    .collect();
                if !summaries.is_empty() {
                    out.bitlocker_status = Some(summaries.join(", "));
                }
            }
            Err(_) => {
                out.security_notes.push("BitLocker volume status requires Administrator privileges.".to_string());
            }
        }
    }

    out
}

fn msft_media_type_name(code: u16) -> &'static str {
    match code {
        3 => "HDD",
        4 => "SSD",
        5 => "SCM",
        _ => "Unspecified",
    }
}

fn msft_bus_type_name(code: u16) -> &'static str {
    match code {
        1 => "SCSI",
        3 => "ATA",
        7 => "USB",
        10 => "SAS",
        11 => "SATA",
        12 => "SD",
        13 => "MMC",
        17 => "NVMe",
        _ => "Other",
    }
}
