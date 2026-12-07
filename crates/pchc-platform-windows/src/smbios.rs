use pchc_core::{
    BiosInfo, DataSource, FirmwareMode, MemoryModuleInfo, MemorySummary, MotherboardInfo,
    SystemIdentity, normalize_oem_string,
};
use smbioslib::{
    MaximumMemoryCapacity, PortableBatteryDesignCapacity, ProcessorSpeed,
    SMBiosBaseboardInformation, SMBiosInformation, SMBiosMemoryDevice,
    SMBiosPhysicalMemoryArray, SMBiosPortableBattery, SMBiosProcessorInformation,
    SMBiosSystemChassisInformation, SMBiosSystemInformation, SMBiosTpmDevice,
    table_load_from_device,
};

pub struct SmbiosOutput {
    pub system: SystemIdentity,
    pub motherboard: MotherboardInfo,
    pub bios: BiosInfo,
    pub memory: MemorySummary,
    pub cpu_current_speed_mhz: Option<u32>,
    pub cpu_max_speed_mhz: Option<u32>,
    pub battery: Option<SmbiosBatteryHint>,
    pub tpm_present: Option<bool>,
    pub tpm_description: Option<String>,
}

pub struct SmbiosBatteryHint {
    pub name: Option<String>,
    pub manufacturer: Option<String>,
    pub chemistry: Option<String>,
    pub serial_number: Option<String>,
    pub design_capacity_mwh: Option<u32>,
}

pub fn collect_smbios(warnings: &mut Vec<String>) -> SmbiosOutput {
    let data = match table_load_from_device() {
        Ok(d) => d,
        Err(err) => {
            warnings.push(format!("SMBIOS table unavailable: {err}"));
            return empty_smbios();
        }
    };

    let mut system = SystemIdentity {
        manufacturer: None,
        model: None,
        serial_number: None,
        sku: None,
        uuid: None,
        chassis_type: None,
        sources: vec![DataSource::Smbios],
    };

    if let Some(sys) = data.find_map(|s: SMBiosSystemInformation<'_>| {
        Some((
            normalize_oem_string(s.manufacturer().to_utf8_lossy()),
            normalize_oem_string(s.product_name().to_utf8_lossy()),
            normalize_oem_string(s.serial_number().to_utf8_lossy()),
            normalize_oem_string(s.sku_number().to_utf8_lossy()),
            s.uuid().map(|u| u.to_string()),
        ))
    }) {
        system.manufacturer = sys.0;
        system.model = sys.1;
        system.serial_number = sys.2;
        system.sku = sys.3;
        system.uuid = sys.4;
    }

    system.chassis_type = data.find_map(|c: SMBiosSystemChassisInformation<'_>| {
        c.chassis_type().map(|ct| format!("{:?}", ct.value))
    });

    let motherboard = data
        .find_map(|b: SMBiosBaseboardInformation<'_>| {
            Some(MotherboardInfo {
                manufacturer: normalize_oem_string(b.manufacturer().to_utf8_lossy()),
                product: normalize_oem_string(b.product().to_utf8_lossy()),
                version: normalize_oem_string(b.version().to_utf8_lossy()),
                serial_number: normalize_oem_string(b.serial_number().to_utf8_lossy()),
            })
        })
        .unwrap_or(MotherboardInfo {
            manufacturer: None,
            product: None,
            version: None,
            serial_number: None,
        });

    let bios = data
        .find_map(|b: SMBiosInformation<'_>| {
            Some(BiosInfo {
                vendor: normalize_oem_string(b.vendor().to_utf8_lossy()),
                version: normalize_oem_string(b.version().to_utf8_lossy()),
                release_date: normalize_oem_string(b.release_date().to_utf8_lossy()),
                firmware_mode: FirmwareMode::Unknown,
            })
        })
        .unwrap_or(BiosInfo {
            vendor: None,
            version: None,
            release_date: None,
            firmware_mode: FirmwareMode::Unknown,
        });

    let (cpu_current_speed_mhz, cpu_max_speed_mhz) = data
        .find_map(|p: SMBiosProcessorInformation<'_>| {
            let cur = match p.current_speed() {
                Some(ProcessorSpeed::MHz(v)) if v > 0 => Some(u32::from(v)),
                _ => None,
            };
            let max = match p.max_speed() {
                Some(ProcessorSpeed::MHz(v)) if v > 0 => Some(u32::from(v)),
                _ => None,
            };
            Some((cur, max))
        })
        .unwrap_or((None, None));

    let (smbios_max_capacity_mb, total_slots) = data
        .find_map(|arr: SMBiosPhysicalMemoryArray<'_>| {
            let max_mb = match arr.maximum_capacity() {
                Some(MaximumMemoryCapacity::Kilobytes(kb)) if kb > 0 => Some(u64::from(kb) / 1024),
                Some(MaximumMemoryCapacity::SeeExtendedMaximumCapacity) => {
                    arr.extended_maximum_capacity().filter(|&b| b > 0).map(|b| b / (1024 * 1024))
                }
                _ => None,
            };
            let slots = arr.number_of_memory_devices().map(u32::from);
            Some((max_mb, slots))
        })
        .unwrap_or((None, None));

    let mut modules = Vec::new();
    let mut total_dimm_mb = 0u64;
    let mut populated_slots = 0u32;
    let mut ecc_detected = false;

    for dev in data.collect::<SMBiosMemoryDevice<'_>>() {
        let cap_mb = match dev.size() {
            Some(smbioslib::MemorySize::Megabytes(mb)) if mb > 0 => Some(u64::from(mb)),
            Some(smbioslib::MemorySize::Kilobytes(kb)) if kb > 0 => Some(u64::from(kb) / 1024),
            Some(smbioslib::MemorySize::SeeExtendedSize) => dev
                .extended_size()
                .and_then(|ext| match ext {
                    smbioslib::MemorySizeExtended::Megabytes(mb) if mb > 0 => Some(u64::from(mb)),
                    _ => None,
                }),
            _ => None,
        };

        if let Some(mb) = cap_mb {
            total_dimm_mb += mb;
            populated_slots += 1;
        } else {
            // Skip empty slots in populated list or record empty slot? Recording only populated keeps UI crisp; total_slots captures slot count.
            continue;
        }

        let data_w = dev.data_width().filter(|&w| w > 0 && w != 0xFFFF);
        let total_w = dev.total_width().filter(|&w| w > 0 && w != 0xFFFF);
        if let (Some(dw), Some(tw)) = (data_w, total_w)
            && tw > dw {
                ecc_detected = true;
            }

        let max_speed = dev.speed().and_then(|s| match s {
            smbioslib::MemorySpeed::MTs(v) if v > 0 => Some(u32::from(v)),
            _ => None,
        });
        let configured_speed = dev.configured_memory_speed().and_then(|s| match s {
            smbioslib::MemorySpeed::MTs(v) if v > 0 => Some(u32::from(v)),
            _ => None,
        });

        modules.push(MemoryModuleInfo {
            slot_locator: normalize_oem_string(dev.device_locator().to_utf8_lossy()),
            bank_label: normalize_oem_string(dev.bank_locator().to_utf8_lossy()),
            capacity_mb: cap_mb,
            memory_type: dev.memory_type().map(|m| format!("{:?}", m.value)),
            configured_speed_mts: configured_speed,
            max_speed_mts: max_speed,
            manufacturer: normalize_oem_string(dev.manufacturer().to_utf8_lossy()),
            part_number: normalize_oem_string(dev.part_number().to_utf8_lossy()),
            serial_number: normalize_oem_string(dev.serial_number().to_utf8_lossy()),
            form_factor: dev.form_factor().map(|f| format!("{:?}", f.value)),
            data_width_bits: data_w,
            total_width_bits: total_w,
        });
    }

    let channel_mode_hint = match populated_slots {
        0 => None,
        1 => Some("Single Channel (1 populated module)".to_string()),
        2 => Some("Dual Channel (2 populated modules; verify symmetry)".to_string()),
        n => Some(format!("Multi-Channel ({n} populated modules)")),
    };

    let battery = data.find_map(|b: SMBiosPortableBattery<'_>| {
        let cap = match b.design_capacity() {
            Some(PortableBatteryDesignCapacity::MilliWattHours(c)) if c > 0 => {
                Some(u32::from(c) * u32::from(b.design_capacity_multiplier().unwrap_or(1).max(1)))
            }
            _ => None,
        };
        Some(SmbiosBatteryHint {
            name: normalize_oem_string(b.device_name().to_utf8_lossy()),
            manufacturer: normalize_oem_string(b.manufacturer().to_utf8_lossy()),
            chemistry: b.device_chemistry().map(|c| format!("{:?}", c.value)),
            serial_number: normalize_oem_string(b.serial_number().to_utf8_lossy()),
            design_capacity_mwh: cap,
        })
    });

    let (tpm_present, tpm_description) = data
        .find_map(|t: SMBiosTpmDevice<'_>| {
            Some((
                Some(true),
                normalize_oem_string(t.description().to_utf8_lossy()),
            ))
        })
        .unwrap_or((None, None));

    SmbiosOutput {
        system,
        motherboard,
        bios,
        memory: MemorySummary {
            total_physical_mb: (total_dimm_mb > 0).then_some(total_dimm_mb),
            smbios_max_capacity_mb,
            total_slots,
            populated_slots,
            channel_mode_hint,
            ecc_supported: (!modules.is_empty()).then_some(ecc_detected),
            modules,
        },
        cpu_current_speed_mhz,
        cpu_max_speed_mhz,
        battery,
        tpm_present,
        tpm_description,
    }
}

fn empty_smbios() -> SmbiosOutput {
    SmbiosOutput {
        system: SystemIdentity {
            manufacturer: None,
            model: None,
            serial_number: None,
            sku: None,
            uuid: None,
            chassis_type: None,
            sources: Vec::new(),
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
            firmware_mode: FirmwareMode::Unknown,
        },
        memory: MemorySummary {
            total_physical_mb: None,
            smbios_max_capacity_mb: None,
            total_slots: None,
            populated_slots: 0,
            channel_mode_hint: None,
            ecc_supported: None,
            modules: Vec::new(),
        },
        cpu_current_speed_mhz: None,
        cpu_max_speed_mhz: None,
        battery: None,
        tpm_present: None,
        tpm_description: None,
    }
}
