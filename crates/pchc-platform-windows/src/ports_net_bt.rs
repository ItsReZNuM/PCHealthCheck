use std::ffi::OsStr;
use std::net::Ipv4Addr;
use std::os::windows::ffi::OsStrExt;

use pchc_hal::{
    BluetoothDeviceEntry, BluetoothRadioReport, EthernetInterfaceDetail, LocalNetworkPingResult,
    MountedVolumeInfo, NetworkEnvironmentSnapshot, UsbPortTopologyEntry, WifiInterfaceDetail,
};
use windows::Win32::Devices::Bluetooth::{
    BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS, BLUETOOTH_FIND_RADIO_PARAMS,
    BLUETOOTH_RADIO_INFO, BluetoothFindDeviceClose, BluetoothFindFirstDevice,
    BluetoothFindFirstRadio, BluetoothFindNextDevice, BluetoothFindNextRadio,
    BluetoothFindRadioClose, BluetoothGetRadioInfo, BluetoothIsConnectable,
    BluetoothIsDiscoverable,
};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
    SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList,
    SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
};
use windows::Win32::Foundation::{CloseHandle, ERROR_BUFFER_OVERFLOW, GENERIC_READ, HANDLE};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_INCLUDE_PREFIX, GetAdaptersAddresses, ICMP_ECHO_REPLY,
    IP_ADAPTER_ADDRESSES_LH, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::NetworkManagement::WiFi::{
    WLAN_AVAILABLE_NETWORK_LIST, WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST,
    WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList,
    WlanOpenHandle, WlanQueryInterface, wlan_intf_opcode_current_connection,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_UNSPEC, SOCKADDR_IN};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceExW,
    GetDriveTypeW, GetLogicalDriveStringsW, GetVolumeInformationW, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::{GUID, PCWSTR};

// GUID_DEVINTERFACE_USB_HUB: {f18a0e88-c30c-11d0-8815-00a0c906bed8}
const GUID_USB_HUB: GUID = GUID::from_u128(0xf18a0e88_c30c_11d0_8815_00a0c906bed8);
// IOCTL_USB_GET_NODE_INFORMATION = 0x220408
const IOCTL_USB_NODE_INFO: u32 = 0x0022_0408;
// IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX = 0x220448
const IOCTL_USB_NODE_CONN_EX: u32 = 0x0022_0448;

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct UsbNodeInformation {
    node_type: u32, // 0 = Hub
    hub_descriptor: [u8; 71],
    hub_is_bus_powered: u8,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct UsbNodeConnInfoEx {
    connection_index: u32,
    device_descriptor: [u8; 18],
    current_config_val: u8,
    speed: u8, // 0=Low, 1=Full, 2=High, 3=SuperSpeed
    device_is_hub: u8,
    device_address: u16,
    number_of_open_pipes: u32,
    connection_status: u32, // 0=NoDevice, 1=Connected
    pipe_list_pad: [u8; 128],
}

pub fn list_mounted_volumes_blocking() -> Vec<MountedVolumeInfo> {
    let mut volumes = Vec::new();
    let mut buf = [0u16; 512];
    // SAFETY: Writes null-separated drive root strings into stack buffer.
    let len = unsafe { GetLogicalDriveStringsW(Some(&mut buf)) } as usize;
    if len == 0 || len > buf.len() {
        return volumes;
    }

    for root_slice in buf[..len].split(|&c| c == 0) {
        if root_slice.is_empty() {
            continue;
        }
        let root_str = String::from_utf16_lossy(root_slice);
        let mut wide: Vec<u16> = root_slice.to_vec();
        wide.push(0);

        // SAFETY: Null-terminated root path string.
        let dtype = unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) };
        let drive_type = match dtype {
            2 => "Removable",
            3 => "Fixed",
            4 => "Network",
            5 => "CDRom",
            6 => "RamDisk",
            _ => "Unknown",
        }
        .to_string();

        let mut vol_name = [0u16; 128];
        let mut fs_name = [0u16; 64];
        // SAFETY: Read-only volume label/filesystem lookup.
        let vol_ok = unsafe {
            GetVolumeInformationW(
                PCWSTR(wide.as_ptr()),
                Some(&mut vol_name),
                None,
                None,
                None,
                Some(&mut fs_name),
            )
        }
        .is_ok();

        let mut free_avail = 0u64;
        let mut total_bytes = 0u64;
        // SAFETY: Read-only disk space query.
        let space_ok = unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR(wide.as_ptr()),
                Some(&mut free_avail),
                Some(&mut total_bytes),
                None,
            )
        }
        .is_ok();

        volumes.push(MountedVolumeInfo {
            root_path: root_str,
            label: vol_ok
                .then(|| utf16_to_string(&vol_name))
                .filter(|s| !s.is_empty()),
            drive_type,
            file_system: vol_ok
                .then(|| utf16_to_string(&fs_name))
                .filter(|s| !s.is_empty()),
            total_bytes: space_ok.then_some(total_bytes),
            free_bytes: space_ok.then_some(free_avail),
        });
    }

    volumes
}

pub fn list_usb_ports_blocking() -> Vec<UsbPortTopologyEntry> {
    let mut ports = Vec::new();
    // SAFETY: Enumerates present USB hubs via SetupAPI.
    let Ok(dev_set) = (unsafe {
        SetupDiGetClassDevsW(
            Some(&GUID_USB_HUB),
            None,
            None,
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
    }) else {
        return ports;
    };

    let mut idx = 0u32;
    loop {
        let mut iface = SP_DEVICE_INTERFACE_DATA {
            cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
            ..Default::default()
        };
        if unsafe {
            SetupDiEnumDeviceInterfaces(dev_set, None, &GUID_USB_HUB, idx, &mut iface)
        }
        .is_err()
        {
            break;
        }
        idx += 1;

        if let Some(hub_path) = get_iface_path(dev_set, &iface) {
            query_usb_hub_ports(idx, &hub_path, &mut ports);
        }
    }

    let _ = unsafe { SetupDiDestroyDeviceInfoList(dev_set) };
    ports
}

fn get_iface_path(
    set: windows::Win32::Devices::DeviceAndDriverInstallation::HDEVINFO,
    iface: &SP_DEVICE_INTERFACE_DATA,
) -> Option<Vec<u16>> {
    let mut req = 0u32;
    let _ = unsafe { SetupDiGetDeviceInterfaceDetailW(set, iface, None, 0, Some(&mut req), None) };
    if req < std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32 {
        return None;
    }
    let mut buf = vec![0u8; req as usize];
    #[allow(clippy::cast_ptr_alignment)]
    let det = buf.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
    unsafe {
        (*det).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
        if SetupDiGetDeviceInterfaceDetailW(set, iface, Some(det), req, None, None).is_err() {
            return None;
        }
        let ptr = (*det).DevicePath.as_ptr();
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let mut out = std::slice::from_raw_parts(ptr, len).to_vec();
        out.push(0);
        Some(out)
    }
}

fn query_usb_hub_ports(hub_idx: u32, path_w: &[u16], out: &mut Vec<UsbPortTopologyEntry>) {
    // SAFETY: Opens USB root/external hub handle for read-only node queries.
    let Ok(handle) = (unsafe {
        CreateFileW(
            PCWSTR(path_w.as_ptr()),
            GENERIC_READ.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }) else {
        return;
    };

    let mut node_info = UsbNodeInformation {
        node_type: 0,
        hub_descriptor: [0u8; 71],
        hub_is_bus_powered: 0,
    };
    let mut ret = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_USB_NODE_INFO,
            Some((&mut node_info as *mut UsbNodeInformation).cast()),
            std::mem::size_of::<UsbNodeInformation>() as u32,
            Some((&mut node_info as *mut UsbNodeInformation).cast()),
            std::mem::size_of::<UsbNodeInformation>() as u32,
            Some(&mut ret),
            None,
        )
    };
    if ok.is_ok() {
        // bNumberOfPorts is byte index 2 of USB_HUB_DESCRIPTOR
        let num_ports = u32::from(node_info.hub_descriptor[2]).min(32);
        for port in 1..=num_ports {
            let mut conn = UsbNodeConnInfoEx {
                connection_index: port,
                device_descriptor: [0u8; 18],
                current_config_val: 0,
                speed: 0,
                device_is_hub: 0,
                device_address: 0,
                number_of_open_pipes: 0,
                connection_status: 0,
                pipe_list_pad: [0u8; 128],
            };
            let port_ok = unsafe {
                DeviceIoControl(
                    handle,
                    IOCTL_USB_NODE_CONN_EX,
                    Some((&mut conn as *mut UsbNodeConnInfoEx).cast()),
                    std::mem::size_of::<UsbNodeConnInfoEx>() as u32,
                    Some((&mut conn as *mut UsbNodeConnInfoEx).cast()),
                    std::mem::size_of::<UsbNodeConnInfoEx>() as u32,
                    Some(&mut ret),
                    None,
                )
            };
            if port_ok.is_ok() {
                let connected = conn.connection_status == 1;
                let speed_label = if !connected {
                    "Disconnected".to_string()
                } else {
                    match conn.speed {
                        0 => "Low Speed (USB 1.0)".to_string(),
                        1 => "Full Speed (USB 1.1)".to_string(),
                        2 => "High Speed (USB 2.0)".to_string(),
                        3 => "SuperSpeed (USB 3.x)".to_string(),
                        _ => "Connected".to_string(),
                    }
                };
                out.push(UsbPortTopologyEntry {
                    hub_or_controller: format!("USB Hub #{hub_idx}"),
                    port_index: port,
                    connection_status: if connected {
                        "Device Connected".to_string()
                    } else {
                        "Empty".to_string()
                    },
                    speed_label,
                    is_type_c_hint: None,
                });
            }
        }
    }

    let _ = unsafe { CloseHandle(handle) };
}

pub fn inspect_network_and_bluetooth_blocking() -> NetworkEnvironmentSnapshot {
    NetworkEnvironmentSnapshot {
        wifi: collect_wifi_interfaces(),
        ethernet: collect_ethernet_interfaces(),
        bluetooth: collect_bluetooth_report(),
    }
}

fn collect_wifi_interfaces() -> Vec<WifiInterfaceDetail> {
    let mut out = Vec::new();
    let mut negotiated = 0u32;
    let mut client = HANDLE::default();
    // SAFETY: Standard Native Wifi API WlanOpenHandle.
    if unsafe { WlanOpenHandle(2, None, &mut negotiated, &mut client) } != 0 {
        return out;
    }

    let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    if unsafe { WlanEnumInterfaces(client, None, &mut list_ptr) } == 0 && !list_ptr.is_null() {
        // SAFETY: WLAN_INTERFACE_INFO_LIST header followed by dwNumberOfItems elements.
        let list = unsafe { &*list_ptr };
        let items = unsafe {
            std::slice::from_raw_parts(list.InterfaceInfo.as_ptr(), list.dwNumberOfItems as usize)
        };

        for info in items {
            let name = utf16_to_string(&info.strInterfaceDescription);
            let state = format!("{:?}", info.isState);

            let mut data_size = 0u32;
            let mut conn_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            let mut ssid = None;
            let mut phy = None;
            let mut sig = None;
            let mut rx = None;
            let mut tx = None;

            if unsafe {
                WlanQueryInterface(
                    client,
                    &info.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &mut data_size,
                    &mut conn_ptr,
                    None,
                )
            } == 0
                && !conn_ptr.is_null()
            {
                let attr = unsafe { &*(conn_ptr.cast::<WLAN_CONNECTION_ATTRIBUTES>()) };
                let s_len = (attr.wlanAssociationAttributes.dot11Ssid.uSSIDLength as usize)
                    .min(attr.wlanAssociationAttributes.dot11Ssid.ucSSID.len());
                if s_len > 0 {
                    ssid = Some(
                        String::from_utf8_lossy(
                            &attr.wlanAssociationAttributes.dot11Ssid.ucSSID[..s_len],
                        )
                        .to_string(),
                    );
                }
                phy = Some(format!("{:?}", attr.wlanAssociationAttributes.dot11PhyType));
                sig = Some(attr.wlanAssociationAttributes.wlanSignalQuality);
                rx = Some(attr.wlanAssociationAttributes.ulRxRate / 1000);
                tx = Some(attr.wlanAssociationAttributes.ulTxRate / 1000);
                unsafe { WlanFreeMemory(conn_ptr) };
            }

            let mut net_ptr: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
            let mut visible_count = None;
            let mut perm_note = None;
            let scan_rc = unsafe {
                WlanGetAvailableNetworkList(client, &info.InterfaceGuid, 0, None, &mut net_ptr)
            };
            if scan_rc == 0 && !net_ptr.is_null() {
                visible_count = Some(unsafe { (*net_ptr).dwNumberOfItems as usize });
                unsafe { WlanFreeMemory(net_ptr.cast()) };
            } else if scan_rc == 5 {
                perm_note = Some(
                    "SSID scan blocked by Windows Location privacy permission (Win11 requires Location enabled for Wi-Fi network lists)."
                        .to_string(),
                );
            }

            out.push(WifiInterfaceDetail {
                interface_name: name,
                state,
                connected_ssid: ssid,
                phy_standard: phy,
                signal_percent: sig,
                rx_rate_mbps: rx,
                tx_rate_mbps: tx,
                visible_networks_count: visible_count,
                permission_note: perm_note,
            });
        }

        unsafe { WlanFreeMemory(list_ptr.cast()) };
    }

    let _ = unsafe { WlanCloseHandle(client, None) };
    out
}

fn collect_ethernet_interfaces() -> Vec<EthernetInterfaceDetail> {
    let mut size = 32 * 1024u32;
    let mut buf = vec![0u8; size as usize];
    let flags = GAA_FLAG_INCLUDE_PREFIX | GAA_FLAG_INCLUDE_GATEWAYS;

    let mut ret = unsafe {
        GetAdaptersAddresses(
            u32::from(AF_UNSPEC.0),
            flags,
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
                flags,
                None,
                Some(buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
                &mut size,
            )
        };
    }
    if ret != 0 {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut cur = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    while !cur.is_null() {
        let item = unsafe { &*cur };
        if item.IfType == 6 {
            let name = unsafe { item.FriendlyName.to_string() }.unwrap_or_default();
            let desc = unsafe { item.Description.to_string() }.ok();
            let is_up = item.OperStatus == IfOperStatusUp;
            let link_speed_mbps = if item.TransmitLinkSpeed > 0 && item.TransmitLinkSpeed != u64::MAX {
                Some(item.TransmitLinkSpeed / 1_000_000)
            } else {
                None
            };

            let mut ipv4s = Vec::new();
            let mut u = item.FirstUnicastAddress;
            while !u.is_null() {
                let addr = unsafe { &*u };
                if let Some(ip) = extract_ipv4(addr.Address.lpSockaddr) {
                    ipv4s.push(ip);
                }
                u = addr.Next;
            }

            let mut gws = Vec::new();
            let mut g = item.FirstGatewayAddress;
            while !g.is_null() {
                let addr = unsafe { &*g };
                if let Some(ip) = extract_ipv4(addr.Address.lpSockaddr) {
                    gws.push(ip);
                }
                g = addr.Next;
            }

            let mut dnss = Vec::new();
            let mut d = item.FirstDnsServerAddress;
            while !d.is_null() {
                let addr = unsafe { &*d };
                if let Some(ip) = extract_ipv4(addr.Address.lpSockaddr) {
                    dnss.push(ip);
                }
                d = addr.Next;
            }

            out.push(EthernetInterfaceDetail {
                name,
                description: desc,
                is_up,
                link_speed_mbps,
                ipv4_addresses: ipv4s,
                gateway_ips: gws,
                dns_servers: dnss,
            });
        }
        cur = item.Next;
    }
    out
}

fn extract_ipv4(sock: *const windows::Win32::Networking::WinSock::SOCKADDR) -> Option<String> {
    if sock.is_null() {
        return None;
    }
    // SAFETY: Caller supplies valid SOCKADDR pointer from GetAdaptersAddresses.
    let sa = unsafe { &*sock };
    if sa.sa_family == AF_INET {
        let sin = unsafe { &*(sock.cast::<SOCKADDR_IN>()) };
        let octets = unsafe { sin.sin_addr.S_un.S_un_b };
        Some(Ipv4Addr::new(octets.s_b1, octets.s_b2, octets.s_b3, octets.s_b4).to_string())
    } else {
        None
    }
}

fn collect_bluetooth_report() -> BluetoothRadioReport {
    let params = BLUETOOTH_FIND_RADIO_PARAMS {
        dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
    };
    let mut radio_handle = HANDLE::default();
    // SAFETY: Enumerates local Bluetooth radios.
    let Ok(find_handle) = (unsafe { BluetoothFindFirstRadio(&params, &mut radio_handle) }) else {
        return BluetoothRadioReport {
            radio_present: false,
            radio_name: None,
            radio_address: None,
            connectable: None,
            discoverable: None,
            devices: Vec::new(),
            note: Some("No active Bluetooth radio found (adapter disabled or absent).".to_string()),
        };
    };

    let mut radio_info = BLUETOOTH_RADIO_INFO {
        dwSize: std::mem::size_of::<BLUETOOTH_RADIO_INFO>() as u32,
        ..Default::default()
    };
    let got_info = unsafe { BluetoothGetRadioInfo(radio_handle, &mut radio_info) } == 0;
    let connectable = Some(unsafe { BluetoothIsConnectable(radio_handle) }.as_bool());
    let discoverable = Some(unsafe { BluetoothIsDiscoverable(radio_handle) }.as_bool());

    // Drain any extra radios and close handle
    let mut extra_h = HANDLE::default();
    while unsafe { BluetoothFindNextRadio(find_handle, &mut extra_h) }.is_ok() {
        let _ = unsafe { CloseHandle(extra_h) };
    }
    let _ = unsafe { BluetoothFindRadioClose(find_handle) };
    let _ = unsafe { CloseHandle(radio_handle) };

    let radio_name = got_info.then(|| utf16_to_string(&radio_info.szName));
    let radio_addr = got_info.then(|| unsafe {
        let b = radio_info.address.Anonymous.rgBytes;
        format!("{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}", b[5], b[4], b[3], b[2], b[1], b[0])
    });

    // Enumerate paired / remembered Bluetooth devices
    let mut devices = Vec::new();
    let search_params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: true.into(),
        fReturnRemembered: true.into(),
        fReturnUnknown: false.into(),
        fReturnConnected: true.into(),
        fIssueInquiry: false.into(),
        cTimeoutMultiplier: 1,
        hRadio: HANDLE::default(),
    };
    let mut dev_info = BLUETOOTH_DEVICE_INFO {
        dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
        ..Default::default()
    };

    if let Ok(dev_find) = unsafe { BluetoothFindFirstDevice(&search_params, &mut dev_info) } {
        loop {
            let name = utf16_to_string(&dev_info.szName);
            let addr = unsafe {
                let b = dev_info.Address.Anonymous.rgBytes;
                format!("{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}", b[5], b[4], b[3], b[2], b[1], b[0])
            };
            devices.push(BluetoothDeviceEntry {
                name: if name.is_empty() { addr.clone() } else { name },
                address: addr,
                connected: dev_info.fConnected.as_bool(),
                paired: dev_info.fAuthenticated.as_bool(),
                class_of_device: dev_info.ulClassofDevice,
            });
            if unsafe { BluetoothFindNextDevice(dev_find, &mut dev_info) }.is_err() {
                break;
            }
        }
        let _ = unsafe { BluetoothFindDeviceClose(dev_find) };
    }

    BluetoothRadioReport {
        radio_present: true,
        radio_name,
        radio_address: radio_addr,
        connectable,
        discoverable,
        devices,
        note: None,
    }
}

pub fn ping_ipv4_blocking(target_ip: &str) -> Result<LocalNetworkPingResult, String> {
    let ip: Ipv4Addr = target_ip
        .trim()
        .parse()
        .map_err(|_| format!("Invalid IPv4 target: {target_ip}"))?;
    let dest_addr = u32::from_ne_bytes(ip.octets());

    // SAFETY: Standard Win32 ICMP handle (works without Administrator privileges).
    let icmp = unsafe { IcmpCreateFile() }
        .map_err(|e| format!("Failed to open ICMP handle: {e}"))?;

    let payload = *b"PCHC_LAN_PING_01";
    let reply_size = std::mem::size_of::<ICMP_ECHO_REPLY>() + payload.len() + 32;
    let mut reply_buf = vec![0u8; reply_size];

    let sent = 4u32;
    let mut received = 0u32;
    let mut rtts = Vec::new();

    for _ in 0..sent {
        // SAFETY: Reply buffer sized cleanly beyond ICMP_ECHO_REPLY + payload.
        let count = unsafe {
            IcmpSendEcho(
                icmp,
                dest_addr,
                payload.as_ptr().cast(),
                payload.len() as u16,
                None,
                reply_buf.as_mut_ptr().cast(),
                reply_buf.len() as u32,
                1000,
            )
        };
        if count > 0 {
            let reply = unsafe { &*(reply_buf.as_ptr().cast::<ICMP_ECHO_REPLY>()) };
            if reply.Status == 0 {
                received += 1;
                rtts.push(reply.RoundTripTime as f32);
            }
        }
    }

    let _ = unsafe { IcmpCloseHandle(icmp) };

    let loss = ((sent - received) as f32 / sent as f32) * 100.0;
    let avg_rtt = if rtts.is_empty() {
        None
    } else {
        Some(rtts.iter().sum::<f32>() / rtts.len() as f32)
    };

    Ok(LocalNetworkPingResult {
        target_ip: target_ip.to_string(),
        packets_sent: sent,
        packets_received: received,
        packet_loss_pct: loss,
        avg_rtt_ms: avg_rtt,
    })
}

pub fn probe_removable_volume_write_test(root_path: &str) -> Result<String, String> {
    let path = std::path::Path::new(root_path);
    let guard = pchc_core::SafeTempTestFile::create_in(
        path,
        &format!("port_{}", uuid::Uuid::new_v4()),
    )
    .map_err(|e| format!("Cannot create temporary test file in {root_path}: {e}"))?;

    let payload = vec![0xA5u8; 4 * 1024 * 1024]; // 4 MB safe transfer check
    let t = std::time::Instant::now();
    std::fs::write(guard.path(), &payload)
        .map_err(|e| format!("Failed writing temp test file: {e}"))?;
    let read_back = std::fs::read(guard.path())
        .map_err(|e| format!("Failed reading temp test file: {e}"))?;
    if read_back != payload {
        return Err("Data verification mismatch during removable media readback!".to_string());
    }
    let mb_s = (payload.len() as f64 * 2.0 / (1024.0 * 1024.0)) / t.elapsed().as_secs_f64().max(1e-6);
    let file_path = guard.path().display().to_string();
    drop(guard);
    Ok(format!(
        "Verified 4 MB temp read/write on {root_path} ({mb_s:.1} MB/s combined) and deleted {file_path}."
    ))
}

#[allow(dead_code)]
fn _os_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn utf16_to_string(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end]).trim().to_string()
}
