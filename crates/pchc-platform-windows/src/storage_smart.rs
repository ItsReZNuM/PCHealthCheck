use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;

use pchc_core::{SafeTempTestFile, SmartAccessStatus, StorageSmartSnapshot};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    IOCTL_STORAGE_QUERY_PROPERTY, NVMeDataTypeLogPage, PropertyStandardQuery, ProtocolTypeNvme,
    SENDCMDINPARAMS, SMART_RCV_DRIVE_DATA, STORAGE_PROPERTY_QUERY, STORAGE_PROTOCOL_DATA_DESCRIPTOR,
    STORAGE_PROTOCOL_SPECIFIC_DATA, StorageDeviceProtocolSpecificProperty,
};
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::core::{PCWSTR, w};

use crate::wmi_probes::collect_wmi_enrichment;

struct HandleGuard(HANDLE);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Closes valid Win32 handle.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

pub fn read_storage_smart_blocking() -> Vec<StorageSmartSnapshot> {
    let mut warnings = Vec::new();
    let wmi = collect_wmi_enrichment(&mut warnings);
    let mut out = Vec::new();

    for disk in wmi.storage {
        let Some(idx) = disk.device_index else {
            continue;
        };
        let snap = probe_physical_drive(
            idx,
            disk.model,
            disk.serial_number,
            disk.firmware_revision,
            disk.interface_type,
            disk.capacity_bytes,
            disk.is_removable,
        );
        out.push(snap);
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn probe_physical_drive(
    index: u32,
    model: String,
    serial_number: Option<String>,
    firmware_revision: Option<String>,
    interface_type: Option<String>,
    capacity_bytes: Option<u64>,
    is_removable: bool,
) -> StorageSmartSnapshot {
    let path_str = format!(r"\\.\PhysicalDrive{index}");
    let wide: Vec<u16> = OsStr::new(&path_str)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut base = StorageSmartSnapshot {
        device_index: index,
        model,
        serial_number,
        firmware_revision,
        interface_type: interface_type.clone(),
        capacity_bytes,
        smart_status: SmartAccessStatus::Failed("Not queried".to_string()),
        power_on_hours: None,
        power_cycle_count: None,
        host_reads_gb: None,
        host_writes_gb: None,
        reallocated_sectors: None,
        pending_sectors: None,
        uncorrectable_errors: None,
        nvme_percentage_used: None,
        nvme_available_spare_pct: None,
        temperature_celsius: None,
        media_errors: None,
        unsafe_shutdowns: None,
        notes: Vec::new(),
    };

    // SAFETY: Opens PhysicalDriveN for SMART/NVMe IOCTL queries.
    let handle_res = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            (GENERIC_READ | GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    };

    let handle = match handle_res {
        Ok(h) => h,
        Err(e) => {
            let code = (e.code().0 as u32) & 0xFFFF;
            if code == ERROR_ACCESS_DENIED.0 {
                base.smart_status = SmartAccessStatus::AccessDeniedElevationRequired(
                    "Windows blocks raw PhysicalDrive SMART/NVMe IOCTLs for standard users. Use the Elevated SMART Probe to authorize read-only access."
                        .to_string(),
                );
            } else {
                base.smart_status = SmartAccessStatus::Failed(format!(
                    "Failed to open {path_str}: {e}"
                ));
            }
            return base;
        }
    };
    let _guard = HandleGuard(handle);

    let is_nvme = interface_type
        .as_deref()
        .map(|s| s.eq_ignore_ascii_case("NVMe"))
        .unwrap_or(false);

    if is_nvme && let Ok(log) = query_nvme_health_log(handle) {
        parse_nvme_health_log(&log, &mut base);
        base.smart_status = SmartAccessStatus::Accessible;
        return base;
    }

    // Try SATA SMART_RCV_DRIVE_DATA (works on SATA/AHCI)
    if let Ok(raw_smart) = query_sata_smart(handle) {
        parse_sata_smart_attributes(&raw_smart, &mut base);
        base.smart_status = SmartAccessStatus::Accessible;
        return base;
    }

    // Also try NVMe health log even if WMI labeled bus as RAID/SCSI
    if !is_nvme
        && let Ok(log) = query_nvme_health_log(handle)
    {
        parse_nvme_health_log(&log, &mut base);
        base.smart_status = SmartAccessStatus::Accessible;
        return base;
    }

    base.smart_status = SmartAccessStatus::UnsupportedByBridgeOrRaid(if is_removable {
        "External USB enclosure bridge did not respond to standard NVMe/SATA SMART passthrough."
            .to_string()
    } else {
        "Storage controller/RAID driver blocked standard NVMe and SATA SMART passthrough."
            .to_string()
    });
    base
}

fn query_nvme_health_log(handle: HANDLE) -> Result<[u8; 512], String> {
    let header_size = std::mem::size_of::<STORAGE_PROPERTY_QUERY>() - 1
        + std::mem::size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>();
    let data_offset = std::mem::size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>();
    let total_in_size = header_size;
    let total_out_size =
        std::mem::size_of::<STORAGE_PROTOCOL_DATA_DESCRIPTOR>() + 512;

    let mut in_buf = vec![0u8; total_in_size.max(64)];
    let mut out_buf = vec![0u8; total_out_size];

    // SAFETY: Populates STORAGE_PROPERTY_QUERY followed by STORAGE_PROTOCOL_SPECIFIC_DATA per Win32 NVMe IOCTL spec.
    unsafe {
        let query = &mut *(in_buf.as_mut_ptr().cast::<STORAGE_PROPERTY_QUERY>());
        query.PropertyId = StorageDeviceProtocolSpecificProperty;
        query.QueryType = PropertyStandardQuery;

        let proto = &mut *(query
            .AdditionalParameters
            .as_mut_ptr()
            .cast::<STORAGE_PROTOCOL_SPECIFIC_DATA>());
        proto.ProtocolType = ProtocolTypeNvme;
        proto.DataType = NVMeDataTypeLogPage.0 as u32;
        proto.ProtocolDataRequestValue = 0x02; // SMART / Health Information Log
        proto.ProtocolDataRequestSubValue = 0;
        proto.ProtocolDataOffset = data_offset as u32;
        proto.ProtocolDataLength = 512;
    }

    let mut returned = 0u32;
    // SAFETY: Buffer lengths match in_buf/out_buf allocations.
    unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(in_buf.as_ptr().cast()),
            in_buf.len() as u32,
            Some(out_buf.as_mut_ptr().cast()),
            out_buf.len() as u32,
            Some(&mut returned),
            None,
        )
    }
    .map_err(|e| format!("NVMe IOCTL_STORAGE_QUERY_PROPERTY failed: {e}"))?;

    let desc_offset = std::mem::size_of::<STORAGE_PROTOCOL_DATA_DESCRIPTOR>()
        - std::mem::size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>()
        + data_offset;
    if out_buf.len() < desc_offset + 512 {
        return Err("NVMe response buffer too small".to_string());
    }
    let mut log = [0u8; 512];
    log.copy_from_slice(&out_buf[desc_offset..desc_offset + 512]);
    Ok(log)
}

fn query_sata_smart(handle: HANDLE) -> Result<[u8; 512], String> {
    let mut cmd_in = SENDCMDINPARAMS {
        cBufferSize: 512,
        bDriveNumber: 0,
        ..Default::default()
    };
    cmd_in.irDriveRegs.bFeaturesReg = 0xD0; // READ_ATTRIBUTES
    cmd_in.irDriveRegs.bSectorCountReg = 1;
    cmd_in.irDriveRegs.bSectorNumberReg = 1;
    cmd_in.irDriveRegs.bCylLowReg = 0x4F;
    cmd_in.irDriveRegs.bCylHighReg = 0xC2;
    cmd_in.irDriveRegs.bDriveHeadReg = 0xA0;
    cmd_in.irDriveRegs.bCommandReg = 0xB0; // SMART CMD

    // SENDCMDOUTPARAMS header (16 bytes) + 512 bytes attribute payload
    let mut out_buf = [0u8; 16 + 512];
    let mut returned = 0u32;

    // SAFETY: Standard Win32 SMART_RCV_DRIVE_DATA IOCTL with sized SENDCMDOUTPARAMS buffer.
    unsafe {
        DeviceIoControl(
            handle,
            SMART_RCV_DRIVE_DATA,
            Some((&cmd_in as *const SENDCMDINPARAMS).cast()),
            std::mem::size_of::<SENDCMDINPARAMS>() as u32,
            Some(out_buf.as_mut_ptr().cast()),
            out_buf.len() as u32,
            Some(&mut returned),
            None,
        )
    }
    .map_err(|e| format!("SATA SMART_RCV_DRIVE_DATA failed: {e}"))?;

    let mut payload = [0u8; 512];
    payload.copy_from_slice(&out_buf[16..16 + 512]);
    Ok(payload)
}

pub fn parse_nvme_health_log(log: &[u8; 512], out: &mut StorageSmartSnapshot) {
    let critical_warn = log[0];
    if critical_warn != 0 {
        out.notes.push(format!(
            "NVMe Critical Warning bitmask non-zero: 0x{critical_warn:02X}"
        ));
    }

    let temp_k = u16::from_le_bytes([log[1], log[2]]);
    if temp_k > 150 && temp_k < 500 {
        out.temperature_celsius = Some(i32::from(temp_k) - 273);
    }
    out.nvme_available_spare_pct = Some(log[3]);
    out.nvme_percentage_used = Some(log[5]);

    // 128-bit little-endian counters (each unit = 1000 * 512 bytes = 512,000 bytes)
    let read_u128_lower = |start: usize| -> u64 {
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&log[start..start + 16]);
        let val = u128::from_le_bytes(bytes);
        u64::try_from(val).unwrap_or(u64::MAX)
    };

    let data_units_read = read_u128_lower(32);
    let data_units_written = read_u128_lower(48);
    out.host_reads_gb = Some((data_units_read.saturating_mul(512_000)) / 1_000_000_000);
    out.host_writes_gb = Some((data_units_written.saturating_mul(512_000)) / 1_000_000_000);
    out.power_cycle_count = Some(read_u128_lower(112));
    out.power_on_hours = Some(read_u128_lower(128));
    out.unsafe_shutdowns = Some(read_u128_lower(144));
    out.media_errors = Some(read_u128_lower(160));
}

pub fn parse_sata_smart_attributes(buf: &[u8; 512], out: &mut StorageSmartSnapshot) {
    // Bytes 0..2 = version, bytes 2..362 = 30 attribute entries of 12 bytes each
    for chunk in buf[2..362].as_chunks::<12>().0 {
        let id = chunk[0];
        if id == 0 {
            continue;
        }
        let raw_val = u64::from_le_bytes([
            chunk[5], chunk[6], chunk[7], chunk[8], chunk[9], chunk[10], 0, 0,
        ]);
        match id {
            0x05 => out.reallocated_sectors = Some(raw_val & 0xFFFF_FFFF),
            0x09 => out.power_on_hours = Some(raw_val & 0xFFFF_FFFF),
            0x0C => out.power_cycle_count = Some(raw_val & 0xFFFF_FFFF),
            0xBE | 0xC2 => {
                let c = i32::from(chunk[5]);
                if (0..120).contains(&c) {
                    out.temperature_celsius = Some(c);
                }
            }
            0xC5 => out.pending_sectors = Some(raw_val & 0xFFFF_FFFF),
            0xC6 => out.uncorrectable_errors = Some(raw_val & 0xFFFF_FFFF),
            _ => {}
        }
    }
}

/// Launches `pchc-elevated-probe.exe` via UAC (`runas`) to collect SMART/NVMe logs
/// when standard user permissions return `ERROR_ACCESS_DENIED`.
pub fn run_elevated_storage_smart_blocking() -> Result<Vec<StorageSmartSnapshot>, String> {
    let (exe_path, self_probe) = find_elevated_probe_invocation()?;
    let tmp_guard = SafeTempTestFile::create_in(
        &std::env::temp_dir(),
        &format!("elevated_smart_{}", uuid::Uuid::new_v4()),
    )
    .map_err(|e| format!("failed to allocate temp probe output path: {e}"))?;

    let args = if self_probe {
        format!("--elevated-smart-probe --out \"{}\"", tmp_guard.path().display())
    } else {
        format!("--out \"{}\"", tmp_guard.path().display())
    };
    let file_w: Vec<u16> = OsStr::new(&exe_path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let params_w: Vec<u16> = OsStr::new(&args)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: PCWSTR(params_w.as_ptr()),
        nShow: 0, // SW_HIDE
        ..Default::default()
    };

    // SAFETY: Standard ShellExecuteExW UAC elevation call; hProcess closed via HandleGuard.
    unsafe { ShellExecuteExW(&mut sei) }
        .map_err(|e| format!("UAC elevation cancelled or failed: {e}"))?;

    if sei.hProcess.is_invalid() {
        return Err("Elevated probe process handle was invalid".to_string());
    }
    let _proc_guard = HandleGuard(sei.hProcess);

    // SAFETY: Waits for child process exit.
    let wait = unsafe { WaitForSingleObject(sei.hProcess, INFINITE) };
    if wait != WAIT_OBJECT_0 {
        return Err("Elevated probe did not finish cleanly".to_string());
    }

    let mut exit_code = 1u32;
    // SAFETY: Reads exit code of terminated process.
    let _ = unsafe { GetExitCodeProcess(sei.hProcess, &mut exit_code) };
    if exit_code != 0 {
        return Err(format!("Elevated probe exited with non-zero code {exit_code}"));
    }

    let json = std::fs::read_to_string(tmp_guard.path())
        .map_err(|e| format!("Elevated probe output missing: {e}"))?;
    let snapshots: Vec<StorageSmartSnapshot> = serde_json::from_str(&json)
        .map_err(|e| format!("Invalid elevated probe JSON output: {e}"))?;
    Ok(snapshots)
}

fn find_elevated_probe_invocation() -> Result<(PathBuf, bool), String> {
    let cur_exe = std::env::current_exe()
        .map_err(|e| format!("cannot locate current executable: {e}"))?;
    let Some(dir) = cur_exe.parent() else {
        return Err("executable has no parent directory".to_string());
    };
    let candidate = dir.join("pchc-elevated-probe.exe");
    if candidate.exists() {
        return Ok((candidate, false));
    }
    // Cargo test/dev fallback: check parent target/debug when running from deps/
    if let Some(parent_dir) = dir.parent() {
        let fallback = parent_dir.join("pchc-elevated-probe.exe");
        if fallback.exists() {
            return Ok((fallback, false));
        }
    }
    // Single-file standalone mode: re-invoke self with --elevated-smart-probe
    Ok((cur_exe, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nvme_health_log_offsets_accurately() {
        let mut log = [0u8; 512];
        // Temp = 313 K (40 C)
        log[1..3].copy_from_slice(&313u16.to_le_bytes());
        log[3] = 100; // 100% spare
        log[5] = 4;   // 4% used
        // Data units written = 20_000_000 -> ~10,240 GB
        log[48..64].copy_from_slice(&(20_000_000u128).to_le_bytes());
        log[112..128].copy_from_slice(&(45u128).to_le_bytes());
        log[128..144].copy_from_slice(&(1200u128).to_le_bytes());
        log[144..160].copy_from_slice(&(3u128).to_le_bytes());
        log[160..176].copy_from_slice(&(0u128).to_le_bytes());

        let mut snap = StorageSmartSnapshot {
            device_index: 0,
            model: "Mock NVMe".into(),
            serial_number: None,
            firmware_revision: None,
            interface_type: Some("NVMe".into()),
            capacity_bytes: None,
            smart_status: SmartAccessStatus::Accessible,
            power_on_hours: None,
            power_cycle_count: None,
            host_reads_gb: None,
            host_writes_gb: None,
            reallocated_sectors: None,
            pending_sectors: None,
            uncorrectable_errors: None,
            nvme_percentage_used: None,
            nvme_available_spare_pct: None,
            temperature_celsius: None,
            media_errors: None,
            unsafe_shutdowns: None,
            notes: vec![],
        };

        parse_nvme_health_log(&log, &mut snap);
        assert_eq!(snap.temperature_celsius, Some(40));
        assert_eq!(snap.nvme_available_spare_pct, Some(100));
        assert_eq!(snap.nvme_percentage_used, Some(4));
        assert_eq!(snap.power_cycle_count, Some(45));
        assert_eq!(snap.power_on_hours, Some(1200));
        assert_eq!(snap.unsafe_shutdowns, Some(3));
        assert_eq!(snap.media_errors, Some(0));
        assert_eq!(snap.host_writes_gb, Some(10240));
    }

    #[test]
    fn parses_sata_smart_attributes_accurately() {
        let mut buf = [0u8; 512];
        // Attribute 0 at offset 2: ID 0x09 (POH = 5432)
        buf[2] = 0x09;
        buf[7..11].copy_from_slice(&5432u32.to_le_bytes());
        // Attribute 1 at offset 14: ID 0xC2 (Temp = 36 C)
        buf[14] = 0xC2;
        buf[19] = 36;
        // Attribute 2 at offset 26: ID 0x05 (Reallocated = 2)
        buf[26] = 0x05;
        buf[31..35].copy_from_slice(&2u32.to_le_bytes());

        let mut snap = StorageSmartSnapshot {
            device_index: 1,
            model: "Mock SATA".into(),
            serial_number: None,
            firmware_revision: None,
            interface_type: Some("SATA".into()),
            capacity_bytes: None,
            smart_status: SmartAccessStatus::Accessible,
            power_on_hours: None,
            power_cycle_count: None,
            host_reads_gb: None,
            host_writes_gb: None,
            reallocated_sectors: None,
            pending_sectors: None,
            uncorrectable_errors: None,
            nvme_percentage_used: None,
            nvme_available_spare_pct: None,
            temperature_celsius: None,
            media_errors: None,
            unsafe_shutdowns: None,
            notes: vec![],
        };

        parse_sata_smart_attributes(&buf, &mut snap);
        assert_eq!(snap.power_on_hours, Some(5432));
        assert_eq!(snap.temperature_celsius, Some(36));
        assert_eq!(snap.reallocated_sectors, Some(2));
    }
}
