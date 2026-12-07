use pchc_core::{AudioDeviceSummary, NetworkAdapterKind, NetworkAdapterSummary};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, EDataFlow, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
    eConsole, eRender,
};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_PREFIX, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::AF_UNSPEC;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, STGM_READ,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;

struct ComGuard(bool);
impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: Matches successful CoInitializeEx on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

pub fn collect_audio_devices(warnings: &mut Vec<String>) -> Vec<AudioDeviceSummary> {
    let mut devices = Vec::new();
    // SAFETY: Initializes COM on blocking worker thread.
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _guard = ComGuard(hr.is_ok());

    // SAFETY: Creates standard WASAPI MMDeviceEnumerator.
    let enumerator: IMMDeviceEnumerator =
        match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
            Ok(e) => e,
            Err(e) => {
                warnings.push(format!("WASAPI audio enumeration unavailable: {e}"));
                return devices;
            }
        };

    collect_audio_direction(&enumerator, eRender, "Output", &mut devices);
    collect_audio_direction(&enumerator, eCapture, "Input", &mut devices);
    devices
}

fn collect_audio_direction(
    enumerator: &IMMDeviceEnumerator,
    flow: EDataFlow,
    direction_label: &str,
    out: &mut Vec<AudioDeviceSummary>,
) {
    // SAFETY: Standard read-only WASAPI endpoint enumeration.
    let default_id = unsafe { enumerator.GetDefaultAudioEndpoint(flow, eConsole) }
        .ok()
        .and_then(|d| get_device_id(&d));

    let Ok(collection) = (unsafe { enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) }) else {
        return;
    };
    let Ok(count) = (unsafe { collection.GetCount() }) else {
        return;
    };

    for idx in 0..count {
        let Ok(dev) = (unsafe { collection.Item(idx) }) else {
            continue;
        };
        let Some(id) = get_device_id(&dev) else {
            continue;
        };
        let name = get_device_friendly_name(&dev).unwrap_or_else(|| id.clone());
        let is_default = default_id.as_deref() == Some(id.as_str());
        out.push(AudioDeviceSummary {
            id,
            name,
            direction: direction_label.to_string(),
            is_default,
            state: "Active".to_string(),
        });
    }
}

fn get_device_id(dev: &IMMDevice) -> Option<String> {
    // SAFETY: GetId returns CoTaskMemAlloc PWSTR; converted and freed cleanly via windows::core::PWSTR::to_string.
    unsafe { dev.GetId().ok().and_then(|p| p.to_string().ok()) }
}

fn get_device_friendly_name(dev: &IMMDevice) -> Option<String> {
    // SAFETY: Opens read-only property store and reads PKEY_Device_FriendlyName.
    unsafe {
        let store = dev.OpenPropertyStore(STGM_READ).ok()?;
        let prop = store.GetValue(&PKEY_Device_FriendlyName).ok()?;
        let pwstr = PropVariantToStringAlloc(&prop).ok()?;
        let s = pwstr.to_string().ok()?;
        windows::Win32::System::Com::CoTaskMemFree(Some(pwstr.0.cast()));
        (!s.trim().is_empty()).then_some(s)
    }
}

pub fn collect_network_adapters(warnings: &mut Vec<String>) -> Vec<NetworkAdapterSummary> {
    let mut size = 16 * 1024u32;
    let mut buf = vec![0u8; size as usize];

    // SAFETY: Standard Win32 GetAdaptersAddresses buffer-sizing loop.
    let mut ret = unsafe {
        GetAdaptersAddresses(
            u32::from(AF_UNSPEC.0),
            GAA_FLAG_INCLUDE_PREFIX,
            None,
            Some(buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
            &mut size,
        )
    };
    if ret == ERROR_BUFFER_OVERFLOW.0 {
        buf.resize(size as usize, 0);
        ret = unsafe {
            GetAdaptersAddresses(
                u32::from(AF_UNSPEC.0),
                GAA_FLAG_INCLUDE_PREFIX,
                None,
                Some(buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
                &mut size,
            )
        };
    }

    if ret != 0 {
        warnings.push(format!("Network adapter enumeration error code: {ret}"));
        return Vec::new();
    }

    let mut adapters = Vec::new();
    let mut cur = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    while !cur.is_null() {
        // SAFETY: Linked list pointers live inside `buf` populated by GetAdaptersAddresses.
        let item = unsafe { &*cur };
        let name = unsafe { item.FriendlyName.to_string() }.unwrap_or_default();
        let desc = unsafe { item.Description.to_string() }.ok();

        // Skip pure software loopback interface (IfType == 24)
        if item.IfType != 24 {
            let mac_len = (item.PhysicalAddressLength as usize).min(item.PhysicalAddress.len());
            let mac = if mac_len > 0 {
                Some(
                    item.PhysicalAddress[..mac_len]
                        .iter()
                        .map(|b| format!("{b:02X}"))
                        .collect::<Vec<_>>()
                        .join(":"),
                )
            } else {
                None
            };

            let kind = classify_adapter(item.IfType, &name, desc.as_deref().unwrap_or(""));
            let is_up = item.OperStatus == IfOperStatusUp;
            let link_speed_mbps = if item.TransmitLinkSpeed > 0 && item.TransmitLinkSpeed != u64::MAX {
                Some(item.TransmitLinkSpeed / 1_000_000)
            } else {
                None
            };

            adapters.push(NetworkAdapterSummary {
                name,
                description: desc,
                kind,
                mac_address: mac,
                is_up,
                link_speed_mbps,
            });
        }
        cur = item.Next;
    }

    adapters
}

fn classify_adapter(if_type: u32, name: &str, desc: &str) -> NetworkAdapterKind {
    let joined = format!("{} {}", name.to_ascii_lowercase(), desc.to_ascii_lowercase());
    if joined.contains("virtual")
        || joined.contains("hyper-v")
        || joined.contains("vmware")
        || joined.contains("vbox")
        || joined.contains("tap-")
        || joined.contains("wintun")
        || if_type == 131
    {
        NetworkAdapterKind::VirtualOrTunnel
    } else if if_type == 71 || joined.contains("wi-fi") || joined.contains("wireless") {
        NetworkAdapterKind::Wifi
    } else if joined.contains("bluetooth") {
        NetworkAdapterKind::Bluetooth
    } else if if_type == 6 {
        NetworkAdapterKind::Ethernet
    } else {
        NetworkAdapterKind::Other
    }
}
