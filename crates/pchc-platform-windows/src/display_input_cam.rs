use pchc_hal::{CameraDeviceDescriptor, DetailedDisplayInfo, InputHardwareCapabilities};
use serde::Deserialize;
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DVI,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HD15, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_OTHER,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo,
    GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1, IDXGIOutput6,
};
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS,
    EnumDisplayDevicesW, EnumDisplaySettingsW,
};
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFAttributes, MF_API_VERSION, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
    MF_VERSION, MFCreateAttributes, MFEnumDeviceSources, MFShutdown, MFStartup,
};
use windows::Win32::System::Com::{
    COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Input::{
    GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RID_DEVICE_INFO,
    RIDI_DEVICEINFO, RIDI_DEVICENAME, RIM_TYPEHID, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
};
use windows::core::{Interface, PCWSTR, PWSTR};
use wmi::{COMLibrary, WMIConnection};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WmiMonitorBrightness {
    current_brightness: Option<u8>,
}

pub fn inspect_displays_detailed_blocking() -> Vec<DetailedDisplayInfo> {
    let mut results = Vec::new();
    let brightness = query_internal_brightness_pct();
    let config_targets = query_display_config_targets();

    // SAFETY: Read-only DXGI factory creation.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return results;
    };

    let mut idx = 0u32;
    let mut target_cursor = 0usize;
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(idx) } {
        idx += 1;
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 || desc.VendorId == 0x1414 {
            continue;
        }
        let adapter_name = utf16_to_string(&desc.Description);

        let mut out_idx = 0u32;
        while let Ok(output) = unsafe { adapter.EnumOutputs(out_idx) } {
            out_idx += 1;
            let Ok(out_desc) = (unsafe { output.GetDesc() }) else {
                continue;
            };

            let mut dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            // SAFETY: DeviceName from DXGI_OUTPUT_DESC is null-terminated.
            let has_mode = unsafe {
                EnumDisplaySettingsW(
                    PCWSTR(out_desc.DeviceName.as_ptr()),
                    ENUM_CURRENT_SETTINGS,
                    &mut dm,
                )
                .as_bool()
            };

            let mut dd = DISPLAY_DEVICEW {
                cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            let is_primary = unsafe {
                EnumDisplayDevicesW(PCWSTR(out_desc.DeviceName.as_ptr()), 0, &mut dd, 0).as_bool()
            } && (dd.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE) != 0;

            let mut bits_per_color = None;
            let mut hdr_supported_dxgi = None;
            if let Ok(out6) = output.cast::<IDXGIOutput6>()
                && let Ok(d6) = unsafe { out6.GetDesc1() }
            {
                bits_per_color = Some(d6.BitsPerColor);
                // DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020 == 12
                if d6.ColorSpace.0 == 12 {
                    hdr_supported_dxgi = Some(true);
                }
            }

            let cfg = config_targets.get(target_cursor);
            target_cursor += 1;
            let is_internal = cfg
                .map(|c| c.connection_tech.contains("Internal") || c.connection_tech.contains("eDP"))
                .unwrap_or(false);

            results.push(DetailedDisplayInfo {
                name: cfg
                    .and_then(|c| c.friendly_name.clone())
                    .unwrap_or_else(|| utf16_to_string(&out_desc.DeviceName)),
                adapter_name: Some(adapter_name.clone()),
                connection_tech: cfg
                    .map(|c| c.connection_tech.clone())
                    .unwrap_or_else(|| "Unknown".to_string()),
                width_px: has_mode.then_some(dm.dmPelsWidth),
                height_px: has_mode.then_some(dm.dmPelsHeight),
                refresh_rate_hz: has_mode.then_some(dm.dmDisplayFrequency),
                bits_per_color: bits_per_color.or_else(|| has_mode.then_some(dm.dmBitsPerPel)),
                hdr_supported: cfg.and_then(|c| c.hdr_supported).or(hdr_supported_dxgi),
                hdr_enabled: cfg.and_then(|c| c.hdr_enabled),
                brightness_percent: if is_internal { brightness } else { None },
                is_primary,
            });
        }
    }

    results
}

struct DisplayConfigTarget {
    friendly_name: Option<String>,
    connection_tech: String,
    hdr_supported: Option<bool>,
    hdr_enabled: Option<bool>,
}

fn query_display_config_targets() -> Vec<DisplayConfigTarget> {
    let mut num_paths = 0u32;
    let mut num_modes = 0u32;
    // SAFETY: Standard Win32 QueryDisplayConfig size probe.
    if unsafe {
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut num_paths, &mut num_modes)
    }
    .0 != 0
        || num_paths == 0
    {
        return Vec::new();
    }

    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); num_paths as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); num_modes as usize];
    // SAFETY: Buffers sized from GetDisplayConfigBufferSizes.
    if unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut num_paths,
            paths.as_mut_ptr(),
            &mut num_modes,
            modes.as_mut_ptr(),
            None,
        )
    }
    .0 != 0
    {
        return Vec::new();
    }

    paths.truncate(num_paths as usize);
    let mut out = Vec::new();
    for path in paths {
        let mut target_name = DISPLAYCONFIG_TARGET_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                size: std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                adapterId: path.targetInfo.adapterId,
                id: path.targetInfo.id,
            },
            ..Default::default()
        };
        // SAFETY: Valid DISPLAYCONFIG_TARGET_DEVICE_NAME header.
        let friendly_name = if unsafe { DisplayConfigGetDeviceInfo(&mut target_name.header) } == 0 {
            let s = utf16_to_string(&target_name.monitorFriendlyDeviceName);
            (!s.is_empty()).then_some(s)
        } else {
            None
        };

        let mut adv_color = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                size: std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32,
                adapterId: path.targetInfo.adapterId,
                id: path.targetInfo.id,
            },
            ..Default::default()
        };
        let (hdr_supported, hdr_enabled) =
            if unsafe { DisplayConfigGetDeviceInfo(&mut adv_color.header) } == 0 {
                let flags = unsafe { adv_color.Anonymous.value };
                (Some((flags & 0x1) != 0), Some((flags & 0x2) != 0))
            } else {
                (None, None)
            };

        let tech = path.targetInfo.outputTechnology;
        let conn = if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI {
            "HDMI"
        } else if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL {
            "DisplayPort"
        } else if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED {
            "eDP (Internal)"
        } else if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL {
            "Internal Panel"
        } else if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DVI {
            "DVI"
        } else if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HD15 {
            "VGA"
        } else if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_OTHER {
            "USB-C / Virtual / Other"
        } else {
            "Digital Display"
        };

        out.push(DisplayConfigTarget {
            friendly_name,
            connection_tech: conn.to_string(),
            hdr_supported,
            hdr_enabled,
        });
    }
    out
}

fn query_internal_brightness_pct() -> Option<u32> {
    let com = COMLibrary::new()
        .or_else(|_| COMLibrary::without_security())
        .ok()?;
    let wmi_conn = WMIConnection::with_namespace_path(r"root\WMI", com).ok()?;
    let rows: Vec<WmiMonitorBrightness> = wmi_conn
        .raw_query("SELECT CurrentBrightness FROM WmiMonitorBrightness")
        .ok()?;
    rows.into_iter()
        .filter_map(|r| r.current_brightness)
        .next()
        .map(u32::from)
}

pub fn inspect_input_capabilities_blocking() -> InputHardwareCapabilities {
    let mut num_devices = 0u32;
    let elem_size = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
    // SAFETY: Queries raw input device list count.
    let _ = unsafe { GetRawInputDeviceList(None, &mut num_devices, elem_size) };
    if num_devices == 0 {
        return InputHardwareCapabilities {
            keyboard_count: 0,
            mouse_count: 0,
            precision_touchpad_detected: false,
            hid_touchpad_names: Vec::new(),
        };
    }

    let mut list = vec![RAWINPUTDEVICELIST::default(); num_devices as usize];
    // SAFETY: Buffer sized per GetRawInputDeviceList.
    let count = unsafe {
        GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut num_devices, elem_size)
    };
    if count == u32::MAX {
        return InputHardwareCapabilities {
            keyboard_count: 0,
            mouse_count: 0,
            precision_touchpad_detected: false,
            hid_touchpad_names: Vec::new(),
        };
    }
    list.truncate(count as usize);

    let mut keyboard_count = 0u32;
    let mut mouse_count = 0u32;
    let mut ptp = false;
    let mut touchpad_names = Vec::new();

    for dev in list {
        if dev.dwType == RIM_TYPEKEYBOARD {
            keyboard_count += 1;
        } else if dev.dwType == RIM_TYPEMOUSE {
            mouse_count += 1;
        } else if dev.dwType == RIM_TYPEHID {
            let mut info = RID_DEVICE_INFO {
                cbSize: std::mem::size_of::<RID_DEVICE_INFO>() as u32,
                ..Default::default()
            };
            let mut sz = info.cbSize;
            // SAFETY: Queries HID usage page/usage from Raw Input device handle.
            let res = unsafe {
                GetRawInputDeviceInfoW(
                    dev.hDevice,
                    RIDI_DEVICEINFO,
                    Some((&mut info as *mut RID_DEVICE_INFO).cast()),
                    &mut sz,
                )
            };
            if res != u32::MAX {
                let hid = unsafe { info.Anonymous.hid };
                // Windows Precision Touchpad: Usage Page 0x0D (Digitizers), Usage 0x05 (Touch Pad)
                if hid.usUsagePage == 0x0D && hid.usUsage == 0x05 {
                    ptp = true;
                    let name = get_raw_device_name(dev.hDevice)
                        .unwrap_or_else(|| "Windows Precision Touchpad (HID 0x0D:0x05)".to_string());
                    touchpad_names.push(name);
                }
            }
        }
    }

    InputHardwareCapabilities {
        keyboard_count,
        mouse_count,
        precision_touchpad_detected: ptp,
        hid_touchpad_names: touchpad_names,
    }
}

fn get_raw_device_name(h_dev: windows::Win32::Foundation::HANDLE) -> Option<String> {
    let mut chars = 0u32;
    // SAFETY: Queries wide char count for device name.
    let _ = unsafe { GetRawInputDeviceInfoW(h_dev, RIDI_DEVICENAME, None, &mut chars) };
    if chars == 0 {
        return None;
    }
    let mut buf = vec![0u16; chars as usize];
    // SAFETY: Buffer sized per GetRawInputDeviceInfoW.
    let res = unsafe {
        GetRawInputDeviceInfoW(
            h_dev,
            RIDI_DEVICENAME,
            Some(buf.as_mut_ptr().cast()),
            &mut chars,
        )
    };
    if res == u32::MAX {
        None
    } else {
        Some(utf16_to_string(&buf))
    }
}

pub fn enumerate_cameras_blocking() -> Vec<CameraDeviceDescriptor> {
    let mut cameras = Vec::new();
    // SAFETY: Initializes COM & Media Foundation on blocking worker thread, paired with shutdown guards.
    let com_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mf_ok = unsafe { MFStartup(MF_VERSION, MF_API_VERSION) }.is_ok();
    if !mf_ok {
        if com_hr.is_ok() {
            unsafe { CoUninitialize() };
        }
        return cameras;
    }

    let mut attrs: Option<IMFAttributes> = None;
    if unsafe { MFCreateAttributes(&mut attrs, 1) }.is_ok()
        && let Some(attr) = attrs
        && unsafe {
            attr.SetGUID(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
            )
        }
        .is_ok()
    {
        let mut devices_ptr: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut count = 0u32;
        if unsafe { MFEnumDeviceSources(&attr, &mut devices_ptr, &mut count) }.is_ok()
            && !devices_ptr.is_null()
        {
            // SAFETY: Array of `count` IMFActivate pointers allocated by MFEnumDeviceSources; freed below.
            let slice = unsafe { std::slice::from_raw_parts_mut(devices_ptr, count as usize) };
            for (idx, item) in slice.iter_mut().enumerate() {
                if let Some(activate) = item.take() {
                    let friendly = read_mf_string(&activate, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)
                        .unwrap_or_else(|| format!("Camera #{idx}"));
                    cameras.push(CameraDeviceDescriptor {
                        index: idx,
                        friendly_name: friendly,
                        symbolic_link: None,
                    });
                }
            }
            // SAFETY: Frees array allocated by MFEnumDeviceSources.
            unsafe { CoTaskMemFree(Some(devices_ptr.cast())) };
        }
    }

    // SAFETY: Paired with successful MFStartup / CoInitializeEx.
    unsafe {
        let _ = MFShutdown();
        if com_hr.is_ok() {
            CoUninitialize();
        }
    }
    cameras
}

fn read_mf_string(act: &IMFActivate, guid: &windows::core::GUID) -> Option<String> {
    let mut ptr = PWSTR::null();
    let mut len = 0u32;
    // SAFETY: GetAllocatedString allocates PWSTR via CoTaskMemAlloc; freed below.
    unsafe {
        act.GetAllocatedString(guid, &mut ptr, &mut len).ok()?;
        let s = ptr.to_string().ok();
        CoTaskMemFree(Some(ptr.0.cast()));
        s
    }
}

fn utf16_to_string(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end]).trim().to_string()
}
