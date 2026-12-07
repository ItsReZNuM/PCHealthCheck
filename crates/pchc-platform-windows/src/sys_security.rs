use pchc_core::{FirmwareMode, PlatformEnvironment, SecurityFirmwareSummary};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::System::SystemInformation::{
    ComputerNameDnsHostname, FIRMWARE_TYPE, FirmwareTypeBios, FirmwareTypeUefi,
    GetComputerNameExW, GetFirmwareType, GetPhysicallyInstalledSystemMemory,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::w;

pub struct PowerStatusSnapshot {
    pub has_battery: bool,
    pub ac_online: Option<bool>,
    pub charge_percent: Option<u8>,
    pub charging_state: Option<String>,
}

pub fn collect_platform_environment() -> PlatformEnvironment {
    let product_name = read_hklm_string(
        w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
        w!("ProductName"),
    )
    .unwrap_or_else(|| "Windows".to_string());

    let display_ver = read_hklm_string(
        w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
        w!("DisplayVersion"),
    );
    let build = read_hklm_string(
        w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
        w!("CurrentBuildNumber"),
    );
    let ubr = read_hklm_dword(
        w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
        w!("UBR"),
    );

    let full_build = match (build, ubr) {
        (Some(b), Some(u)) => Some(format!("{b}.{u}")),
        (Some(b), None) => Some(b),
        _ => None,
    };

    // Windows 11 keeps "Windows 10 ..." in Registry ProductName for compat; distinguish by build >= 22000.
    let os_version = match full_build
        .as_deref()
        .and_then(|s| s.split('.').next())
        .and_then(|b| b.parse::<u32>().ok())
    {
        Some(b) if b >= 22000 => match display_ver {
            Some(dv) => format!("Windows 11 ({dv})"),
            None => "Windows 11".to_string(),
        },
        _ => match display_ver {
            Some(dv) => format!("{product_name} ({dv})"),
            None => product_name.clone(),
        },
    };

    PlatformEnvironment {
        os_name: if os_version.starts_with("Windows 11") {
            "Microsoft Windows 11".to_string()
        } else {
            product_name
        },
        os_version,
        os_build: full_build,
        architecture: std::env::consts::ARCH.to_string(),
        hostname: get_hostname(),
        is_elevated: is_process_elevated(),
        os_activation_status: None,
    }
}

pub fn detect_firmware_mode() -> FirmwareMode {
    let mut ft = FIRMWARE_TYPE::default();
    // SAFETY: GetFirmwareType writes to valid stack FIRMWARE_TYPE.
    if unsafe { GetFirmwareType(&mut ft) }.is_ok() {
        if ft == FirmwareTypeUefi {
            FirmwareMode::Uefi
        } else if ft == FirmwareTypeBios {
            FirmwareMode::LegacyBios
        } else {
            FirmwareMode::Unknown
        }
    } else {
        FirmwareMode::Unknown
    }
}

pub fn collect_security_basics(
    tpm_present: Option<bool>,
    tpm_description: Option<String>,
) -> SecurityFirmwareSummary {
    let secure_boot = read_hklm_dword(
        w!(r"SYSTEM\CurrentControlSet\Control\SecureBoot\State"),
        w!("UEFISecureBootEnabled"),
    )
    .map(|v| v != 0);

    let mut notes = Vec::new();
    if secure_boot.is_none() {
        notes.push("Secure Boot registry state unavailable (Legacy BIOS or restricted key).".to_string());
    }

    SecurityFirmwareSummary {
        tpm_present,
        tpm_enabled: None,
        tpm_spec_version: tpm_description,
        secure_boot_enabled: secure_boot,
        bitlocker_status: None,
        defender_enabled: None,
        notes,
    }
}

pub fn get_physical_memory_mb() -> Option<u64> {
    let mut kb = 0u64;
    // SAFETY: Writes valid u64 output.
    if unsafe { GetPhysicallyInstalledSystemMemory(&mut kb) }.is_ok() && kb > 0 {
        Some(kb / 1024)
    } else {
        None
    }
}

pub fn get_power_status() -> PowerStatusSnapshot {
    let mut sps = SYSTEM_POWER_STATUS::default();
    // SAFETY: Writes valid SYSTEM_POWER_STATUS struct.
    if unsafe { GetSystemPowerStatus(&mut sps) }.is_err() {
        return PowerStatusSnapshot {
            has_battery: false,
            ac_online: None,
            charge_percent: None,
            charging_state: None,
        };
    }

    let has_battery = (sps.BatteryFlag & 128) == 0 && sps.BatteryFlag != 255;
    let ac_online = match sps.ACLineStatus {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    let charge_percent = (sps.BatteryLifePercent <= 100).then_some(sps.BatteryLifePercent);
    let charging_state = if !has_battery {
        None
    } else if (sps.BatteryFlag & 8) != 0 {
        Some("Charging".to_string())
    } else if ac_online == Some(true) {
        Some("Plugged In (Not Charging / Full)".to_string())
    } else {
        Some("Discharging".to_string())
    };

    PowerStatusSnapshot {
        has_battery,
        ac_online,
        charge_percent,
        charging_state,
    }
}

fn is_process_elevated() -> bool {
    let mut token = windows::Win32::Foundation::HANDLE::default();
    // SAFETY: Standard Win32 process token query; token closed before return.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let res = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        let _ = CloseHandle(token);
        res.is_ok() && elevation.TokenIsElevated != 0
    }
}

fn get_hostname() -> Option<String> {
    let mut size = 0u32;
    // SAFETY: Query buffer size then read wide hostname.
    unsafe {
        let _ = GetComputerNameExW(
            ComputerNameDnsHostname,
            windows::core::PWSTR::null(),
            &mut size,
        );
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u16; size as usize];
        if GetComputerNameExW(
            ComputerNameDnsHostname,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok()
        {
            let s = String::from_utf16_lossy(&buf[..size as usize]);
            (!s.is_empty()).then_some(s)
        } else {
            None
        }
    }
}

fn read_hklm_string(
    subkey: windows::core::PCWSTR,
    value: windows::core::PCWSTR,
) -> Option<String> {
    let mut size = 0u32;
    // SAFETY: Read-only Win32 registry string lookup.
    unsafe {
        if RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey,
            value,
            RRF_RT_REG_SZ,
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
            HKEY_LOCAL_MACHINE,
            subkey,
            value,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .is_err()
        {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
        (!s.is_empty()).then_some(s)
    }
}

fn read_hklm_dword(subkey: windows::core::PCWSTR, value: windows::core::PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: Read-only Win32 registry DWORD lookup.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut size),
        )
    };
    status.is_ok().then_some(data)
}
