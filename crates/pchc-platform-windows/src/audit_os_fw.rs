use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use pchc_core::{
    AdditionalHardwareItem, FirmwareSecurityReport, OsHealthReport, SystemInventory, TestStatus,
};
use serde::Deserialize;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::EventLog::{
    EVT_HANDLE, EvtClose, EvtNext, EvtQuery, EvtQueryChannelPath, EvtQueryReverseDirection,
};
use windows::Win32::System::Power::{GetPwrCapabilities, SYSTEM_POWER_CAPABILITIES};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_DWORD, RegCloseKey,
    RegEnumValueW, RegGetValueW, RegOpenKeyExW,
};
use windows::core::{PCWSTR, w};
use wmi::{COMLibrary, WMIConnection};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Win32QuickFix {
    installed_on: Option<String>,
}

pub fn inspect_firmware_and_security_blocking(
    inv: Option<&SystemInventory>,
) -> FirmwareSecurityReport {
    let fw_mode = inv
        .map(|i| format!("{:?}", i.bios.firmware_mode))
        .unwrap_or_else(|| "Unknown".to_string());
    let bios_vendor = inv.and_then(|i| i.bios.vendor.clone());
    let bios_version = inv.and_then(|i| i.bios.version.clone());

    let secure_boot = inv
        .and_then(|i| i.security_firmware.secure_boot_enabled)
        .or_else(|| {
            read_dword(
                HKEY_LOCAL_MACHINE,
                w!(r"SYSTEM\CurrentControlSet\Control\SecureBoot\State"),
                w!("UEFISecureBootEnabled"),
            )
            .map(|v| v != 0)
        });

    let virt_enabled = inv.and_then(|i| i.cpu.virtualization_enabled_in_firmware);
    let tpm_present = inv.and_then(|i| i.security_firmware.tpm_present);
    let tpm_enabled = inv.and_then(|i| i.security_firmware.tpm_enabled);
    let tpm_spec = inv.and_then(|i| i.security_firmware.tpm_spec_version.clone());
    let bitlocker = inv.and_then(|i| i.security_firmware.bitlocker_status.clone());
    let defender = inv.and_then(|i| i.security_firmware.defender_enabled);
    let activation = inv.and_then(|i| i.platform.os_activation_status.clone());
    let pnp_errors = inv.map(|i| i.drivers.problem_devices.len()).unwrap_or(0);

    // Check Windows Driver Signature Enforcement / Code Integrity test-signing flag in BCD/Control
    let system_start_opts = read_reg_string(
        HKEY_LOCAL_MACHINE,
        w!(r"SYSTEM\CurrentControlSet\Control"),
        w!("SystemStartOptions"),
    )
    .unwrap_or_default()
    .to_ascii_uppercase();
    let test_signing = system_start_opts.contains("TESTSIGNING")
        || system_start_opts.contains("NOINTEGRITYCHECKS");
    let driver_sig_enforced = Some(!test_signing);

    let mut fw_profiles = Vec::new();
    for (label, subkey) in [
        (
            "Domain",
            w!(r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\DomainProfile"),
        ),
        (
            "Private",
            w!(r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\StandardProfile"),
        ),
        (
            "Public",
            w!(r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\PublicProfile"),
        ),
    ] {
        if read_dword(HKEY_LOCAL_MACHINE, subkey, w!("EnableFirewall")) == Some(1) {
            fw_profiles.push(label.to_string());
        }
    }

    let mut notes = inv
        .map(|i| i.security_firmware.notes.clone())
        .unwrap_or_default();
    notes.push("Read-only inspection: zero firmware, BIOS, or security settings were modified.".to_string());

    FirmwareSecurityReport {
        firmware_mode: fw_mode,
        bios_vendor,
        bios_version,
        secure_boot_enabled: secure_boot,
        tpm_present,
        tpm_enabled,
        tpm_spec_version: tpm_spec,
        virtualization_firmware_enabled: virt_enabled,
        driver_signature_enforced: driver_sig_enforced,
        bitlocker_status: bitlocker,
        defender_realtime_enabled: defender,
        firewall_profiles_enabled: fw_profiles,
        windows_activation: activation,
        pnp_error_count: pnp_errors,
        read_only_verified: true,
        notes,
    }
}

pub fn inspect_windows_os_and_logs_blocking(inv: Option<&SystemInventory>) -> OsHealthReport {
    let os_name = inv
        .map(|i| i.platform.os_name.clone())
        .unwrap_or_else(|| "Windows".to_string());
    let os_version = inv
        .map(|i| i.platform.os_version.clone())
        .unwrap_or_else(|| "Unknown".to_string());
    let os_build = inv.and_then(|i| i.platform.os_build.clone());
    let activation = inv.and_then(|i| i.platform.os_activation_status.clone());

    let problem_drivers = inv
        .map(|i| {
            i.drivers
                .problem_devices
                .iter()
                .map(|p| format!("{} (Code {})", p.name, p.problem_code))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let unknown_devices_count = inv.map(|i| i.drivers.unknown_devices_count).unwrap_or(0);

    // Windows Event Log queries (30-day window = 2,592,000,000 ms)
    let critical_30d = count_event_log_matches(
        w!("System"),
        w!("*[System[(Level=1) and TimeCreated[timediff(@SystemTime) <= 2592000000]]]"),
    );
    let unexpected_41_30d = count_event_log_matches(
        w!("System"),
        w!("*[System[Provider[@Name='Microsoft-Windows-Kernel-Power'] and (EventID=41) and TimeCreated[timediff(@SystemTime) <= 2592000000]]]"),
    );
    let bsod_1001_30d = count_event_log_matches(
        w!("System"),
        w!("*[System[(Provider[@Name='Microsoft-Windows-WER-SystemErrorReporting'] or Provider[@Name='BugCheck']) and (EventID=1001) and TimeCreated[timediff(@SystemTime) <= 2592000000]]]"),
    );
    let whea_30d = count_event_log_matches(
        w!("System"),
        w!("*[System[Provider[@Name='Microsoft-Windows-WHEA-Logger'] and TimeCreated[timediff(@SystemTime) <= 2592000000]]]"),
    );
    let disk_fs_30d = count_event_log_matches(
        w!("System"),
        w!("*[System[(Provider[@Name='Disk'] or Provider[@Name='Ntfs']) and (Level=1 or Level=2) and TimeCreated[timediff(@SystemTime) <= 2592000000]]]"),
    );

    let minidump_count = count_minidumps();
    let (sys_free_gb, sys_total_gb) = query_system_drive_space();
    let startup_count = count_startup_run_values();
    let (hotfixes_count, latest_hotfix) = query_hotfix_summary();
    let pending_reboot = Some(
        reg_key_exists(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired"),
        ),
    );

    let summary = if whea_30d > 0 || disk_fs_30d > 0 {
        format!(
            "Hardware/Storage alerts detected in Windows Event Logs (WHEA: {whea_30d}, Disk/NTFS errors: {disk_fs_30d}). Inspect hardware alongside OS drivers."
        )
    } else if !problem_drivers.is_empty() || bsod_1001_30d > 0 || unexpected_41_30d > 0 {
        format!(
            "Software/OS stability issues detected (Driver errors: {}, Unexpected shutdowns: {unexpected_41_30d}, BSODs: {bsod_1001_30d}); no WHEA hardware fault events logged.",
            problem_drivers.len()
        )
    } else {
        "No critical hardware WHEA events, BSODs, or driver error codes found in recent Windows logs."
            .to_string()
    };

    let mut notes = Vec::new();
    if sys_free_gb.is_some_and(|f| f < 15.0) {
        notes.push("System drive free space is below 15 GB; may affect Windows Update and paging.".to_string());
    }

    OsHealthReport {
        os_name,
        os_version,
        os_build,
        activation_status: activation,
        missing_or_problem_drivers: problem_drivers,
        unknown_devices_count,
        installed_hotfixes_count: hotfixes_count,
        latest_hotfix_date: latest_hotfix,
        pending_reboot_for_update: pending_reboot,
        critical_events_30d: critical_30d,
        unexpected_shutdowns_41_30d: unexpected_41_30d,
        bsod_events_1001_30d: bsod_1001_30d,
        minidump_files_count: minidump_count,
        whea_hardware_errors_30d: whea_30d,
        disk_fs_errors_30d: disk_fs_30d,
        system_drive_free_gb: sys_free_gb,
        system_drive_total_gb: sys_total_gb,
        startup_entries_count: startup_count,
        software_vs_hardware_summary: summary,
        notes,
    }
}

pub fn inspect_additional_hardware_blocking(
    inv: Option<&SystemInventory>,
) -> Vec<AdditionalHardwareItem> {
    let mut pwr_caps = SYSTEM_POWER_CAPABILITIES::default();
    // SAFETY: GetPwrCapabilities writes standard stack SYSTEM_POWER_CAPABILITIES struct.
    let got_pwr = unsafe { GetPwrCapabilities(&mut pwr_caps) }.as_bool();

    let extras = inv.map(|i| i.sensors_and_extras.as_slice()).unwrap_or(&[]);
    let has_cat = |needle: &str| {
        extras
            .iter()
            .find(|e| e.category.to_ascii_lowercase().contains(needle))
    };

    let input_mics = inv
        .map(|i| {
            i.audio_devices
                .iter()
                .filter(|a| a.direction == "Input")
                .count()
        })
        .unwrap_or(0);

    let mut items = Vec::new();

    for (key, name, needle) in [
        ("fingerprint", "Fingerprint Reader", "fingerprint"),
        ("ir_camera", "IR Camera (Windows Hello)", "ir camera"),
        ("als", "Ambient Light Sensor", "ambient"),
        ("accelerometer", "Accelerometer", "accelerometer"),
        ("gyroscope", "Gyrometer", "gyro"),
        ("magnetometer", "Magnetometer", "magnetometer"),
        ("gps", "GPS / GNSS Sensor", "gps"),
        ("nfc", "NFC / Proximity Device", "nfc"),
        ("smartcard", "Smart Card Reader", "smart card"),
        ("optical_drive", "Optical Drive (CD/DVD)", "optical"),
    ] {
        if let Some(found) = has_cat(needle) {
            items.push(AdditionalHardwareItem {
                key: key.to_string(),
                name: name.to_string(),
                detected: true,
                auto_capable: false,
                status: if found.status_ok {
                    TestStatus::UserVerificationRequired
                } else {
                    TestStatus::Warning
                },
                detail: format!("Detected: {} (OK: {})", found.name, found.status_ok),
            });
        } else {
            items.push(AdditionalHardwareItem {
                key: key.to_string(),
                name: name.to_string(),
                detected: false,
                auto_capable: false,
                status: TestStatus::NotAvailable,
                detail: "Not detected in PnP device tree.".to_string(),
            });
        }
    }

    items.push(AdditionalHardwareItem {
        key: "lid_hall_sensor".to_string(),
        name: "Lid / Hall Sensor".to_string(),
        detected: got_pwr && pwr_caps.LidPresent.as_bool(),
        auto_capable: false,
        status: if got_pwr && pwr_caps.LidPresent.as_bool() {
            TestStatus::UserVerificationRequired
        } else {
            TestStatus::NotAvailable
        },
        detail: if got_pwr && pwr_caps.LidPresent.as_bool() {
            "ACPI Lid switch reported by Windows Power Capabilities; verify by closing lid briefly."
                .to_string()
        } else {
            "No lid switch reported (desktop or unsupported ACPI).".to_string()
        },
    });

    items.push(AdditionalHardwareItem {
        key: "power_button".to_string(),
        name: "Physical Power Button".to_string(),
        detected: got_pwr && pwr_caps.PowerButtonPresent.as_bool(),
        auto_capable: false,
        status: TestStatus::UserVerificationRequired,
        detail: "Verify tactile click & sleep/wake response manually.".to_string(),
    });

    items.push(AdditionalHardwareItem {
        key: "sleep_wake".to_string(),
        name: "Sleep / Wake & Modern Standby".to_string(),
        detected: got_pwr && (pwr_caps.SystemS3.as_bool() || pwr_caps.AoAc.as_bool()),
        auto_capable: false,
        status: TestStatus::UserVerificationRequired,
        detail: if got_pwr {
            format!(
                "S3 Sleep: {} · Modern Standby (S0ix): {}",
                pwr_caps.SystemS3.as_bool(),
                pwr_caps.AoAc.as_bool()
            )
        } else {
            "Power capabilities unavailable.".to_string()
        },
    });

    items.push(AdditionalHardwareItem {
        key: "hibernate_resume".to_string(),
        name: "Hibernate / Resume (S4)".to_string(),
        detected: got_pwr && pwr_caps.SystemS4.as_bool(),
        auto_capable: false,
        status: if got_pwr && pwr_caps.SystemS4.as_bool() {
            TestStatus::UserVerificationRequired
        } else {
            TestStatus::NotSupported
        },
        detail: if got_pwr {
            format!("S4 Supported: {} · Hiberfile present: {}", pwr_caps.SystemS4.as_bool(), pwr_caps.HiberFilePresent.as_bool())
        } else {
            "Unavailable.".to_string()
        },
    });

    items.push(AdditionalHardwareItem {
        key: "internal_mics".to_string(),
        name: "Internal Microphones".to_string(),
        detected: input_mics > 0,
        auto_capable: true,
        status: if input_mics > 0 {
            TestStatus::UserVerificationRequired
        } else {
            TestStatus::NotAvailable
        },
        detail: format!("{input_mics} active WASAPI capture endpoint(s) discovered."),
    });

    items.push(AdditionalHardwareItem {
        key: "docking_support".to_string(),
        name: "Docking Support".to_string(),
        detected: false,
        auto_capable: false,
        status: TestStatus::UserVerificationRequired,
        detail: "Attach dock in Ports tab or mark N/A if system has no dock.".to_string(),
    });

    items
}

fn count_event_log_matches(channel: PCWSTR, xpath: PCWSTR) -> u32 {
    // SAFETY: Read-only EvtQuery on Windows Event Log channel.
    let Ok(h_query) = (unsafe {
        EvtQuery(
            None,
            channel,
            xpath,
            EvtQueryChannelPath.0 | EvtQueryReverseDirection.0,
        )
    }) else {
        return 0;
    };

    let mut total = 0u32;
    let mut batch = [0isize; 64];
    loop {
        let mut returned = 0u32;
        if unsafe { EvtNext(h_query, &mut batch, 250, 0, &mut returned) }.is_err() || returned == 0
        {
            break;
        }
        total = total.saturating_add(returned);
        for &ev in &batch[..returned as usize] {
            if ev != 0 {
                let _ = unsafe { EvtClose(EVT_HANDLE(ev)) };
            }
        }
        if total >= 256 {
            break;
        }
    }
    let _ = unsafe { EvtClose(h_query) };
    total
}

fn count_minidumps() -> usize {
    let p = Path::new(r"C:\Windows\Minidump");
    std::fs::read_dir(p)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("dmp"))
                .count()
        })
        .unwrap_or(0)
}

fn query_system_drive_space() -> (Option<f64>, Option<f64>) {
    let sys_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
    let root = format!("{sys_drive}\\");
    let wide: Vec<u16> = OsStr::new(&root)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free = 0u64;
    let mut total = 0u64;
    if unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free), Some(&mut total), None) }
        .is_ok()
    {
        (
            Some(free as f64 / 1_073_741_824.0),
            Some(total as f64 / 1_073_741_824.0),
        )
    } else {
        (None, None)
    }
}

fn count_startup_run_values() -> usize {
    let mut total = 0usize;
    for (root, subkey) in [
        (
            HKEY_CURRENT_USER,
            w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run"),
        ),
        (
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run"),
        ),
    ] {
        let mut hkey = HKEY::default();
        if unsafe { RegOpenKeyExW(root, subkey, 0, KEY_READ, &mut hkey) }.is_ok() {
            let mut idx = 0u32;
            loop {
                let mut name = [0u16; 256];
                let mut name_len = name.len() as u32;
                let rc = unsafe {
                    RegEnumValueW(
                        hkey,
                        idx,
                        windows::core::PWSTR(name.as_mut_ptr()),
                        &mut name_len,
                        None,
                        None,
                        None,
                        None,
                    )
                };
                if rc.is_err() {
                    break;
                }
                total += 1;
                idx += 1;
            }
            let _ = unsafe { RegCloseKey(hkey) };
        }
    }
    total
}

fn query_hotfix_summary() -> (Option<usize>, Option<String>) {
    let Ok(com) = COMLibrary::new().or_else(|_| COMLibrary::without_security()) else {
        return (None, None);
    };
    let Ok(conn) = WMIConnection::new(com) else {
        return (None, None);
    };
    let Ok(rows) = conn.raw_query::<Win32QuickFix>("SELECT InstalledOn FROM Win32_QuickFixEngineering") else {
        return (None, None);
    };
    let count = rows.len();
    let latest = rows
        .into_iter()
        .filter_map(|r| r.installed_on)
        .filter(|s| !s.trim().is_empty())
        .max();
    (Some(count), latest)
}

fn read_dword(root: HKEY, subkey: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let ok = unsafe {
        RegGetValueW(
            root,
            subkey,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut size),
        )
    };
    ok.is_ok().then_some(data)
}

fn read_reg_string(root: HKEY, subkey: PCWSTR, value: PCWSTR) -> Option<String> {
    let mut size = 0u32;
    unsafe {
        if RegGetValueW(
            root,
            subkey,
            value,
            windows::Win32::System::Registry::RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
        .is_err()
            || size < 2
        {
            return None;
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2)];
        if RegGetValueW(
            root,
            subkey,
            value,
            windows::Win32::System::Registry::RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .is_err()
        {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

fn reg_key_exists(root: HKEY, subkey: PCWSTR) -> bool {
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(root, subkey, 0, KEY_READ, &mut hkey) }.is_ok() {
        let _ = unsafe { RegCloseKey(hkey) };
        true
    } else {
        false
    }
}
