use std::process::Command;

use pchc_core::SafeTempTestFile;
use pchc_hal::{BatteryLiveSnapshot, BatteryReportHistoryEntry};
use quick_xml::Reader;
use quick_xml::events::Event;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, HDEVINFO, SP_DEVICE_INTERFACE_DATA,
    SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList,
    SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
};
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Power::{
    BATTERY_INFORMATION, BATTERY_QUERY_INFORMATION, BATTERY_STATUS, BATTERY_WAIT_STATUS,
    BatteryDeviceName, BatteryEstimatedTime, BatteryInformation, BatteryManufactureName,
    BatterySerialNumber, BatteryTemperature, GUID_DEVICE_BATTERY,
    IOCTL_BATTERY_QUERY_INFORMATION, IOCTL_BATTERY_QUERY_STATUS, IOCTL_BATTERY_QUERY_TAG,
};
use windows::core::PCWSTR;

use crate::sys_security::get_power_status;

struct DevInfoGuard(HDEVINFO);
impl Drop for DevInfoGuard {
    fn drop(&mut self) {
        // SAFETY: Frees valid HDEVINFO from SetupDiGetClassDevsW.
        let _ = unsafe { SetupDiDestroyDeviceInfoList(self.0) };
    }
}

struct HandleGuard(HANDLE);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Closes valid Win32 file/device handle.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

pub fn read_battery_live_blocking() -> BatteryLiveSnapshot {
    let sys_power = get_power_status();
    let mut notes = Vec::new();

    // SAFETY: Enumerates present battery device interfaces.
    let Ok(dev_set) = (unsafe {
        SetupDiGetClassDevsW(
            Some(&GUID_DEVICE_BATTERY),
            None,
            None,
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
    }) else {
        return BatteryLiveSnapshot {
            present: sys_power.has_battery,
            count: u32::from(sys_power.has_battery),
            name: None,
            manufacturer: None,
            chemistry: None,
            serial_number: None,
            ac_online: sys_power.ac_online,
            charging: None,
            discharging: None,
            critical: None,
            voltage_mv: None,
            rate_mw: None,
            current_capacity_mwh: None,
            design_capacity_mwh: None,
            full_charge_capacity_mwh: None,
            cycle_count: None,
            temperature_celsius: None,
            estimated_runtime_mins: None,
            notes: vec!["Battery SetupAPI device enumeration unavailable.".to_string()],
        };
    };
    let _set_guard = DevInfoGuard(dev_set);

    let mut idx = 0u32;
    let mut count = 0u32;
    let mut first_snap: Option<BatteryLiveSnapshot> = None;

    loop {
        let mut iface_data = SP_DEVICE_INTERFACE_DATA {
            cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
            ..Default::default()
        };
        // SAFETY: Enumerates battery interface index.
        if unsafe {
            SetupDiEnumDeviceInterfaces(
                dev_set,
                None,
                &GUID_DEVICE_BATTERY,
                idx,
                &mut iface_data,
            )
        }
        .is_err()
        {
            break;
        }
        idx += 1;

        let Some(dev_path) = get_interface_device_path(dev_set, &iface_data) else {
            continue;
        };
        count += 1;

        if first_snap.is_none()
            && let Some(snap) = query_single_battery(&dev_path, &sys_power, &mut notes)
        {
            first_snap = Some(snap);
        }
    }

    match first_snap {
        Some(mut snap) => {
            snap.count = count.max(1);
            snap.notes.extend(notes);
            snap
        }
        None => BatteryLiveSnapshot {
            present: sys_power.has_battery,
            count,
            name: None,
            manufacturer: None,
            chemistry: None,
            serial_number: None,
            ac_online: sys_power.ac_online,
            charging: None,
            discharging: None,
            critical: None,
            voltage_mv: None,
            rate_mw: None,
            current_capacity_mwh: None,
            design_capacity_mwh: None,
            full_charge_capacity_mwh: None,
            cycle_count: None,
            temperature_celsius: None,
            estimated_runtime_mins: None,
            notes,
        },
    }
}

fn get_interface_device_path(
    set: HDEVINFO,
    iface: &SP_DEVICE_INTERFACE_DATA,
) -> Option<Vec<u16>> {
    let mut req_bytes = 0u32;
    // SAFETY: Queries required detail buffer size.
    let _ = unsafe {
        SetupDiGetDeviceInterfaceDetailW(set, iface, None, 0, Some(&mut req_bytes), None)
    };
    if req_bytes < std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32 {
        return None;
    }
    let mut buf = vec![0u8; req_bytes as usize];
    #[allow(clippy::cast_ptr_alignment)]
    let detail = buf.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
    // SAFETY: Buffer is at least size_of(SP_DEVICE_INTERFACE_DETAIL_DATA_W) and cbSize matches Win32 ABI.
    unsafe {
        (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
        if SetupDiGetDeviceInterfaceDetailW(set, iface, Some(detail), req_bytes, None, None)
            .is_err()
        {
            return None;
        }
        let path_ptr = (*detail).DevicePath.as_ptr();
        let mut len = 0usize;
        while *path_ptr.add(len) != 0 {
            len += 1;
        }
        let mut wide = std::slice::from_raw_parts(path_ptr, len).to_vec();
        wide.push(0);
        Some(wide)
    }
}

fn query_single_battery(
    dev_path: &[u16],
    sys_power: &crate::sys_security::PowerStatusSnapshot,
    notes: &mut Vec<String>,
) -> Option<BatteryLiveSnapshot> {
    // SAFETY: Opens battery device interface for IOCTL queries.
    let handle = unsafe {
        CreateFileW(
            PCWSTR(dev_path.as_ptr()),
            (GENERIC_READ | GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }
    .ok()?;
    let _h_guard = HandleGuard(handle);

    let mut wait_timeout = 0u32;
    let mut tag = 0u32;
    let mut returned = 0u32;
    // SAFETY: Standard IOCTL_BATTERY_QUERY_TAG call.
    if unsafe {
        DeviceIoControl(
            handle,
            IOCTL_BATTERY_QUERY_TAG,
            Some((&mut wait_timeout as *mut u32).cast()),
            std::mem::size_of::<u32>() as u32,
            Some((&mut tag as *mut u32).cast()),
            std::mem::size_of::<u32>() as u32,
            Some(&mut returned),
            None,
        )
    }
    .is_err()
        || tag == 0
    {
        notes.push("Battery tag not active (battery may be disconnected or sleeping).".to_string());
        return None;
    }

    let info = query_battery_info_struct(handle, tag);
    let status = query_battery_status(handle, tag);
    let name = query_battery_string(handle, tag, BatteryDeviceName);
    let manufacturer = query_battery_string(handle, tag, BatteryManufactureName);
    let serial_number = query_battery_string(handle, tag, BatterySerialNumber);
    let temp_c = query_battery_u32(handle, tag, BatteryTemperature).and_then(|t| {
        // ACPI reports tenths of Kelvin
        (t > 2000 && t < 5000).then_some((t as f32 / 10.0) - 273.15)
    });
    let est_secs = query_battery_u32(handle, tag, BatteryEstimatedTime)
        .filter(|&s| s != u32::MAX && s > 0);

    let (design_cap, full_cap, cycle_count, chemistry) = match info {
        Some(bi) => {
            let chem = String::from_utf8_lossy(&bi.Chemistry)
                .trim_matches('\0')
                .trim()
                .to_string();
            (
                (bi.DesignedCapacity > 0).then_some(bi.DesignedCapacity),
                (bi.FullChargedCapacity > 0).then_some(bi.FullChargedCapacity),
                (bi.CycleCount > 0).then_some(bi.CycleCount),
                (!chem.is_empty()).then_some(chem),
            )
        }
        None => (None, None, None, None),
    };

    let (ac_online, charging, discharging, critical, voltage_mv, rate_mw, current_cap) =
        match status {
            Some(bs) => (
                Some((bs.PowerState & 1) != 0),
                Some((bs.PowerState & 4) != 0),
                Some((bs.PowerState & 2) != 0),
                Some((bs.PowerState & 8) != 0),
                (bs.Voltage != u32::MAX && bs.Voltage > 0).then_some(bs.Voltage),
                (bs.Rate != i32::MIN && bs.Rate != -1).then_some(bs.Rate),
                (bs.Capacity != u32::MAX).then_some(bs.Capacity),
            ),
            None => (sys_power.ac_online, None, None, None, None, None, None),
        };

    Some(BatteryLiveSnapshot {
        present: true,
        count: 1,
        name,
        manufacturer,
        chemistry,
        serial_number,
        ac_online,
        charging,
        discharging,
        critical,
        voltage_mv,
        rate_mw,
        current_capacity_mwh: current_cap,
        design_capacity_mwh: design_cap,
        full_charge_capacity_mwh: full_cap,
        cycle_count,
        temperature_celsius: temp_c,
        estimated_runtime_mins: est_secs.map(|s| s / 60),
        notes: Vec::new(),
    })
}

fn query_battery_info_struct(handle: HANDLE, tag: u32) -> Option<BATTERY_INFORMATION> {
    let query = BATTERY_QUERY_INFORMATION {
        BatteryTag: tag,
        InformationLevel: BatteryInformation,
        AtRate: 0,
    };
    let mut out = BATTERY_INFORMATION::default();
    let mut returned = 0u32;
    // SAFETY: Standard IOCTL_BATTERY_QUERY_INFORMATION with BatteryInformation level.
    unsafe {
        DeviceIoControl(
            handle,
            IOCTL_BATTERY_QUERY_INFORMATION,
            Some((&query as *const BATTERY_QUERY_INFORMATION).cast()),
            std::mem::size_of::<BATTERY_QUERY_INFORMATION>() as u32,
            Some((&mut out as *mut BATTERY_INFORMATION).cast()),
            std::mem::size_of::<BATTERY_INFORMATION>() as u32,
            Some(&mut returned),
            None,
        )
    }
    .ok()
    .map(|_| out)
}

fn query_battery_status(handle: HANDLE, tag: u32) -> Option<BATTERY_STATUS> {
    let wait = BATTERY_WAIT_STATUS {
        BatteryTag: tag,
        Timeout: 0,
        PowerState: 0,
        LowCapacity: 0,
        HighCapacity: 0,
    };
    let mut out = BATTERY_STATUS::default();
    let mut returned = 0u32;
    // SAFETY: Standard IOCTL_BATTERY_QUERY_STATUS query.
    unsafe {
        DeviceIoControl(
            handle,
            IOCTL_BATTERY_QUERY_STATUS,
            Some((&wait as *const BATTERY_WAIT_STATUS).cast()),
            std::mem::size_of::<BATTERY_WAIT_STATUS>() as u32,
            Some((&mut out as *mut BATTERY_STATUS).cast()),
            std::mem::size_of::<BATTERY_STATUS>() as u32,
            Some(&mut returned),
            None,
        )
    }
    .ok()
    .map(|_| out)
}

fn query_battery_u32(
    handle: HANDLE,
    tag: u32,
    level: windows::Win32::System::Power::BATTERY_QUERY_INFORMATION_LEVEL,
) -> Option<u32> {
    let query = BATTERY_QUERY_INFORMATION {
        BatteryTag: tag,
        InformationLevel: level,
        AtRate: 0,
    };
    let mut out = 0u32;
    let mut returned = 0u32;
    // SAFETY: Standard scalar u32 battery IOCTL query.
    unsafe {
        DeviceIoControl(
            handle,
            IOCTL_BATTERY_QUERY_INFORMATION,
            Some((&query as *const BATTERY_QUERY_INFORMATION).cast()),
            std::mem::size_of::<BATTERY_QUERY_INFORMATION>() as u32,
            Some((&mut out as *mut u32).cast()),
            std::mem::size_of::<u32>() as u32,
            Some(&mut returned),
            None,
        )
    }
    .ok()
    .map(|_| out)
}

fn query_battery_string(
    handle: HANDLE,
    tag: u32,
    level: windows::Win32::System::Power::BATTERY_QUERY_INFORMATION_LEVEL,
) -> Option<String> {
    let query = BATTERY_QUERY_INFORMATION {
        BatteryTag: tag,
        InformationLevel: level,
        AtRate: 0,
    };
    let mut buf = [0u16; 128];
    let mut returned = 0u32;
    // SAFETY: Fixed UTF-16 output buffer passed to IOCTL_BATTERY_QUERY_INFORMATION.
    unsafe {
        DeviceIoControl(
            handle,
            IOCTL_BATTERY_QUERY_INFORMATION,
            Some((&query as *const BATTERY_QUERY_INFORMATION).cast()),
            std::mem::size_of::<BATTERY_QUERY_INFORMATION>() as u32,
            Some(buf.as_mut_ptr().cast()),
            (buf.len() * 2) as u32,
            Some(&mut returned),
            None,
        )
    }
    .ok()?;
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    (!s.is_empty()).then_some(s)
}

pub fn run_battery_report_history_blocking() -> Result<Vec<BatteryReportHistoryEntry>, String> {
    let tmp_guard = SafeTempTestFile::create_in(&std::env::temp_dir(), &uuid::Uuid::new_v4().to_string())
        .map_err(|e| format!("failed to allocate temp batteryreport path: {e}"))?;

    let status = Command::new("powercfg")
        .args(["/batteryreport", "/xml", "/output"])
        .arg(tmp_guard.path())
        .status()
        .map_err(|e| format!("failed to execute powercfg: {e}"))?;

    if !status.success() || !tmp_guard.path().exists() {
        return Err("powercfg /batteryreport did not produce an XML report (may be unsupported on desktop without battery).".to_string());
    }

    let xml_content = std::fs::read_to_string(tmp_guard.path())
        .map_err(|e| format!("failed to read batteryreport XML: {e}"))?;

    Ok(parse_battery_report_xml(&xml_content))
}

fn parse_battery_report_xml(xml: &str) -> Vec<BatteryReportHistoryEntry> {
    let mut reader = Reader::from_str(xml);
    let mut entries = Vec::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) if e.name().as_ref() == b"HistoryEntry" => {
                let mut ts = None;
                let mut full = None;
                let mut design = None;
                let mut cycles = None;

                for attr in e.attributes().flatten() {
                    let key = attr.key.as_ref();
                    let val = String::from_utf8_lossy(&attr.value).to_string();
                    match key {
                        b"StartDate" | b"EndDate" => {
                            if ts.is_none() {
                                ts = Some(val);
                            }
                        }
                        b"FullChargeCapacity" => full = val.parse::<u32>().ok(),
                        b"DesignCapacity" => design = val.parse::<u32>().ok(),
                        b"CycleCount" => cycles = val.parse::<u32>().ok(),
                        _ => {}
                    }
                }
                if let Some(timestamp) = ts {
                    entries.push(BatteryReportHistoryEntry {
                        timestamp,
                        full_charge_capacity_mwh: full,
                        design_capacity_mwh: design,
                        cycle_count: cycles,
                    });
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_battery_report_xml_history() {
        let sample = r#"
        <BatteryReport>
          <History>
            <HistoryEntry StartDate="2026-11-01" FullChargeCapacity="51000" DesignCapacity="58000" CycleCount="115" />
            <HistoryEntry StartDate="2026-12-01" FullChargeCapacity="50200" DesignCapacity="58000" CycleCount="122" />
          </History>
        </BatteryReport>
        "#;
        let parsed = parse_battery_report_xml(sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[1].full_charge_capacity_mwh, Some(50200));
        assert_eq!(parsed[1].cycle_count, Some(122));
    }
}
