use std::thread;
use std::time::Duration;

use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use pchc_hal::{CpuTelemetrySnapshot, GpuTelemetrySnapshot};
use serde::Deserialize;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
    DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3, IDXGIFactory1,
};
use windows::Win32::System::EventLog::{
    EVT_HANDLE, EvtClose, EvtNext, EvtQuery, EvtQueryChannelPath, EvtQueryReverseDirection,
};
use windows::Win32::System::Power::{CallNtPowerInformation, ProcessorInformation};
use windows::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::{Interface, w};
use wmi::{COMLibrary, WMIConnection};

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessorPowerInformation {
    number: u32,
    max_mhz: u32,
    current_mhz: u32,
    mhz_limit: u32,
    max_idle_state: u32,
    current_idle_state: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AcpiThermalZone {
    current_temperature: Option<u32>,
}

pub fn sample_cpu_telemetry_blocking() -> CpuTelemetrySnapshot {
    let usage = measure_cpu_usage_pct(Duration::from_millis(160));
    let (current_mhz, max_mhz, limit_pct) = query_power_mhz();
    let acpi_temp = query_acpi_thermal_zone_c();

    let mut notes = Vec::new();
    if acpi_temp.is_none() {
        notes.push(
            "CPU package thermal sensor unavailable via Windows user-mode ACPI (common on desktops or without elevation)."
                .to_string(),
        );
    }

    CpuTelemetrySnapshot {
        total_usage_pct: usage,
        per_core_usage_pct: Vec::new(),
        current_clock_mhz: current_mhz,
        max_clock_mhz: max_mhz,
        perf_limit_pct: limit_pct,
        acpi_temp_celsius: acpi_temp,
        package_power_watts: None,
        note: (!notes.is_empty()).then(|| notes.join(" ")),
    }
}

fn measure_cpu_usage_pct(window: Duration) -> Option<f32> {
    let (i1, k1, u1) = get_sys_times()?;
    thread::sleep(window);
    let (i2, k2, u2) = get_sys_times()?;

    let idle_delta = i2.saturating_sub(i1) as f64;
    let kernel_delta = k2.saturating_sub(k1) as f64;
    let user_delta = u2.saturating_sub(u1) as f64;
    let total = kernel_delta + user_delta;
    if total <= 0.0 {
        return None;
    }
    let busy = (total - idle_delta).max(0.0);
    Some(((busy / total) * 100.0).clamp(0.0, 100.0) as f32)
}

fn get_sys_times() -> Option<(u64, u64, u64)> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: Standard Win32 GetSystemTimes writing to valid stack FILETIMEs.
    if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_ok() {
        Some((ft_u64(idle), ft_u64(kernel), ft_u64(user)))
    } else {
        None
    }
}

fn ft_u64(ft: FILETIME) -> u64 {
    (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime)
}

fn query_power_mhz() -> (Option<f32>, Option<f32>, Option<f32>) {
    let mut sys_info = SYSTEM_INFO::default();
    // SAFETY: Stateless read-only GetSystemInfo.
    unsafe { GetSystemInfo(&mut sys_info) };
    let count = sys_info.dwNumberOfProcessors.max(1) as usize;
    let mut out = vec![ProcessorPowerInformation::default(); count];
    let byte_len = (count * std::mem::size_of::<ProcessorPowerInformation>()) as u32;

    // SAFETY: Output buffer sized exactly to dwNumberOfProcessors * ProcessorPowerInformation.
    let status = unsafe {
        CallNtPowerInformation(
            ProcessorInformation,
            None,
            0,
            Some(out.as_mut_ptr().cast()),
            byte_len,
        )
    };
    if status.0 != 0 || out.is_empty() {
        return (None, None, None);
    }

    let avg_cur = out.iter().map(|p| f32::from(p.current_mhz as u16)).sum::<f32>() / out.len() as f32;
    let max_mhz = out.iter().map(|p| p.max_mhz).max().unwrap_or(0) as f32;
    let avg_lim = out
        .iter()
        .filter(|p| p.max_mhz > 0)
        .map(|p| (p.mhz_limit as f32 / p.max_mhz as f32) * 100.0)
        .collect::<Vec<_>>();
    let perf_limit = if avg_lim.is_empty() {
        None
    } else {
        Some(avg_lim.iter().sum::<f32>() / avg_lim.len() as f32)
    };

    (
        (avg_cur > 0.0).then_some(avg_cur),
        (max_mhz > 0.0).then_some(max_mhz),
        perf_limit,
    )
}

fn query_acpi_thermal_zone_c() -> Option<f32> {
    let com = COMLibrary::new()
        .or_else(|_| COMLibrary::without_security())
        .ok()?;
    let wmi_conn = WMIConnection::with_namespace_path(r"root\WMI", com).ok()?;
    let rows: Vec<AcpiThermalZone> = wmi_conn
        .raw_query("SELECT CurrentTemperature FROM MSAcpi_ThermalZoneTemperature")
        .ok()?;
    let kelvin_tenths = rows.into_iter().filter_map(|r| r.current_temperature).max()?;
    if kelvin_tenths > 2732 {
        Some((kelvin_tenths as f32 / 10.0) - 273.15)
    } else {
        None
    }
}

pub fn sample_gpu_telemetry_blocking() -> Vec<GpuTelemetrySnapshot> {
    let mut snapshots = Vec::new();
    let tdr_count = count_recent_display_tdrs();
    let nvml = Nvml::init().ok();

    // SAFETY: Read-only DXGI factory creation.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return snapshots;
    };

    let mut idx = 0u32;
    let mut nvml_idx = 0u32;
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(idx) } {
        let adapter_index = idx as usize;
        idx += 1;
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 || desc.VendorId == 0x1414 {
            continue;
        }

        let name = utf16_to_string(&desc.Description);
        let vendor = match desc.VendorId {
            0x10DE => "NVIDIA".to_string(),
            0x1002 | 0x1022 => "AMD".to_string(),
            0x8086 => "Intel".to_string(),
            other => format!("PCI 0x{other:04X}"),
        };

        let mut vram_total_mb = Some((desc.DedicatedVideoMemory as u64) / (1024 * 1024));
        let mut vram_used_mb = None;
        if let Ok(adapter3) = adapter.cast::<IDXGIAdapter3>() {
            let mut mem_info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            // SAFETY: QueryVideoMemoryInfo writes valid struct on IDXGIAdapter3.
            if unsafe {
                adapter3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut mem_info)
            }
            .is_ok()
            {
                vram_used_mb = Some(mem_info.CurrentUsage / (1024 * 1024));
                if mem_info.Budget > 0 && vram_total_mb.unwrap_or(0) == 0 {
                    vram_total_mb = Some(mem_info.Budget / (1024 * 1024));
                }
            }
        }

        let mut snap = GpuTelemetrySnapshot {
            adapter_index,
            name,
            vendor,
            driver_version: None,
            vram_total_mb,
            vram_used_mb,
            temp_celsius: None,
            hotspot_temp_celsius: None,
            memory_temp_celsius: None,
            core_clock_mhz: None,
            memory_clock_mhz: None,
            power_watts: None,
            utilization_pct: None,
            fan_speed_pct: None,
            fan_rpm: None,
            pcie_gen: None,
            pcie_width: None,
            throttling_reasons: Vec::new(),
            tdr_events_recent: tdr_count,
            source: "DXGI".to_string(),
        };

        if desc.VendorId == 0x10DE
            && let Some(nv) = nvml.as_ref()
            && let Ok(dev) = nv.device_by_index(nvml_idx)
        {
            nvml_idx += 1;
            snap.source = "NVML + DXGI".to_string();
            snap.driver_version = nv.sys_driver_version().ok();
            snap.temp_celsius = dev.temperature(TemperatureSensor::Gpu).ok().map(|t| t as f32);
            snap.core_clock_mhz = dev.clock_info(Clock::Graphics).ok();
            snap.memory_clock_mhz = dev.clock_info(Clock::Memory).ok();
            snap.power_watts = dev.power_usage().ok().map(|mw| mw as f32 / 1000.0);
            if let Ok(util) = dev.utilization_rates() {
                snap.utilization_pct = Some(util.gpu as f32);
            }
            snap.fan_speed_pct = dev.fan_speed(0).ok();
            snap.pcie_gen = dev.current_pcie_link_gen().ok();
            snap.pcie_width = dev.current_pcie_link_width().ok();
            if let Ok(mem) = dev.memory_info() {
                snap.vram_total_mb = Some(mem.total / (1024 * 1024));
                snap.vram_used_mb = Some(mem.used / (1024 * 1024));
            }
            if let Ok(reasons) = dev.current_throttle_reasons() {
                let s = format!("{reasons:?}");
                if !s.is_empty() && s != "ThrottleReasons(0x0)" {
                    snap.throttling_reasons.push(s);
                }
            }
        }

        snapshots.push(snap);
    }

    snapshots
}

fn count_recent_display_tdrs() -> u32 {
    // Query System event log for Display Event ID 4101 (driver TDR recovery) in last 7 days
    let query = w!(
        "*[System[Provider[@Name='Display'] and (EventID=4101) and TimeCreated[timediff(@SystemTime) <= 604800000]]]"
    );
    // SAFETY: Read-only EvtQuery on System channel.
    let Ok(h_query) = (unsafe {
        EvtQuery(
            None,
            w!("System"),
            query,
            EvtQueryChannelPath.0 | EvtQueryReverseDirection.0,
        )
    }) else {
        return 0;
    };

    let mut events = [0isize; 16];
    let mut returned = 0u32;
    // SAFETY: EvtNext populates up to 16 handles and returns count.
    let ok = unsafe { EvtNext(h_query, &mut events, 500, 0, &mut returned) };
    let count = if ok.is_ok() { returned } else { 0 };
    for &ev in &events[..count as usize] {
        if ev != 0 {
            // SAFETY: Valid EVT_HANDLE returned by EvtNext.
            let _ = unsafe { EvtClose(EVT_HANDLE(ev)) };
        }
    }
    // SAFETY: Closes query handle opened by EvtQuery.
    let _ = unsafe { EvtClose(h_query) };
    count
}

fn utf16_to_string(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end]).trim().to_string()
}
