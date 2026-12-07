use pchc_core::{DisplaySummary, GpuKind, GpuSummary};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS,
    EnumDisplayDevicesW, EnumDisplaySettingsW,
};
use windows::core::PCWSTR;

pub fn collect_dxgi_and_displays(
    warnings: &mut Vec<String>,
) -> (Vec<GpuSummary>, Vec<DisplaySummary>) {
    let mut gpus = Vec::new();
    let mut displays = Vec::new();

    // SAFETY: CreateDXGIFactory1 initializes a read-only DXGI factory.
    let factory: IDXGIFactory1 = match unsafe { CreateDXGIFactory1() } {
        Ok(f) => f,
        Err(e) => {
            warnings.push(format!("DXGI GPU/Display enumeration unavailable: {e}"));
            return (gpus, displays);
        }
    };

    let mut idx = 0u32;
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(idx) } {
        idx += 1;
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        let is_software = (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0;
        let name = utf16_slice_to_string(&desc.Description);
        let vendor = vendor_name_from_pci(desc.VendorId);
        let dedicated_mb = (desc.DedicatedVideoMemory as u64) / (1024 * 1024);
        let shared_mb = (desc.SharedSystemMemory as u64) / (1024 * 1024);

        let kind = if is_software || desc.VendorId == 0x1414 {
            GpuKind::SoftwareOrVirtual
        } else if desc.VendorId == 0x10DE || dedicated_mb >= 1024 {
            GpuKind::Discrete
        } else {
            GpuKind::Integrated
        };

        gpus.push(GpuSummary {
            name: name.clone(),
            vendor,
            kind,
            vendor_id: Some(desc.VendorId),
            device_id: Some(desc.DeviceId),
            dedicated_vram_mb: Some(dedicated_mb),
            shared_memory_mb: Some(shared_mb),
            driver_version: None,
            driver_date: None,
            pnp_device_id: None,
        });

        let mut out_idx = 0u32;
        while let Ok(output) = unsafe { adapter.EnumOutputs(out_idx) } {
            out_idx += 1;
            let Ok(out_desc) = (unsafe { output.GetDesc() }) else {
                continue;
            };
            let gdi_name = utf16_slice_to_string(&out_desc.DeviceName);
            let mode = query_display_mode(&out_desc.DeviceName);
            let monitor_info = query_monitor_friendly_name(&out_desc.DeviceName);

            displays.push(DisplaySummary {
                name: monitor_info
                    .friendly_name
                    .unwrap_or_else(|| gdi_name.clone()),
                adapter_name: Some(name.clone()),
                width_px: mode.as_ref().map(|m| m.width),
                height_px: mode.as_ref().map(|m| m.height),
                refresh_rate_hz: mode.as_ref().map(|m| m.refresh_hz),
                bits_per_color: mode.as_ref().map(|m| m.bits_per_pixel),
                is_primary: monitor_info.is_primary,
                is_internal_guess: None,
            });
        }
    }

    (gpus, displays)
}

struct DisplayModeInfo {
    width: u32,
    height: u32,
    refresh_hz: u32,
    bits_per_pixel: u32,
}

fn query_display_mode(device_name: &[u16]) -> Option<DisplayModeInfo> {
    let mut dm = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: Null-terminated device name buffer from DXGI_OUTPUT_DESC.
    let ok = unsafe {
        EnumDisplaySettingsW(PCWSTR(device_name.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm)
    };
    if ok.as_bool() {
        Some(DisplayModeInfo {
            width: dm.dmPelsWidth,
            height: dm.dmPelsHeight,
            refresh_hz: dm.dmDisplayFrequency,
            bits_per_pixel: dm.dmBitsPerPel,
        })
    } else {
        None
    }
}

struct MonitorExtra {
    friendly_name: Option<String>,
    is_primary: bool,
}

fn query_monitor_friendly_name(adapter_name: &[u16]) -> MonitorExtra {
    let mut dd_adapter = DISPLAY_DEVICEW {
        cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    // SAFETY: Standard GDI EnumDisplayDevicesW query.
    let is_primary = unsafe {
        EnumDisplayDevicesW(PCWSTR(adapter_name.as_ptr()), 0, &mut dd_adapter, 0).as_bool()
    } && (dd_adapter.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE) != 0;

    let mut dd_monitor = DISPLAY_DEVICEW {
        cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    // SAFETY: Query monitor attached to adapter index 0.
    let friendly_name = if unsafe {
        EnumDisplayDevicesW(PCWSTR(adapter_name.as_ptr()), 0, &mut dd_monitor, 0).as_bool()
    } {
        let s = utf16_slice_to_string(&dd_monitor.DeviceString);
        (!s.is_empty()).then_some(s)
    } else {
        None
    };

    MonitorExtra {
        friendly_name,
        is_primary,
    }
}

fn vendor_name_from_pci(vendor_id: u32) -> String {
    match vendor_id {
        0x10DE => "NVIDIA".to_string(),
        0x1002 | 0x1022 => "AMD".to_string(),
        0x8086 => "Intel".to_string(),
        0x1414 => "Microsoft".to_string(),
        other => format!("PCI Vendor 0x{other:04X}"),
    }
}

fn utf16_slice_to_string(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end]).trim().to_string()
}
