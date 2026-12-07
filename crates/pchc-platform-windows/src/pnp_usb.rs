use pchc_core::{ExtraHardwareSummary, PnPProblemDevice, UsbControllerSummary, WebcamSummary};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_Status, CM_PROB, DIGCF_ALLCLASSES, DIGCF_PRESENT, DN_HAS_PROBLEM,
    SETUP_DI_REGISTRY_PROPERTY, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList,
    SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW,
    SetupDiGetDeviceRegistryPropertyW, SPDRP_CLASS, SPDRP_DEVICEDESC, SPDRP_FRIENDLYNAME,
    SPDRP_MFG,
};

pub struct PnpCollection {
    pub total_devices: usize,
    pub problem_devices: Vec<PnPProblemDevice>,
    pub unknown_devices_count: usize,
    pub usb_controllers: Vec<UsbControllerSummary>,
    pub webcams: Vec<WebcamSummary>,
    pub extras: Vec<ExtraHardwareSummary>,
}

pub fn collect_pnp_devices(warnings: &mut Vec<String>) -> PnpCollection {
    let mut out = PnpCollection {
        total_devices: 0,
        problem_devices: Vec::new(),
        unknown_devices_count: 0,
        usb_controllers: Vec::new(),
        webcams: Vec::new(),
        extras: Vec::new(),
    };

    // SAFETY: Enumerates present PnP devices; list destroyed before function returns.
    let dev_info_set = match unsafe {
        SetupDiGetClassDevsW(None, None, None, DIGCF_ALLCLASSES | DIGCF_PRESENT)
    } {
        Ok(h) => h,
        Err(e) => {
            warnings.push(format!("SetupAPI PnP enumeration failed: {e}"));
            return out;
        }
    };

    let mut index = 0u32;
    loop {
        let mut dev_data = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        // SAFETY: Valid HDEVINFO and SP_DEVINFO_DATA pointer.
        if unsafe { SetupDiEnumDeviceInfo(dev_info_set, index, &mut dev_data) }.is_err() {
            break;
        }
        index += 1;
        out.total_devices += 1;

        let pnp_id = get_instance_id(dev_info_set, &dev_data).unwrap_or_default();
        let friendly = get_reg_prop_string(dev_info_set, &dev_data, SPDRP_FRIENDLYNAME.0);
        let desc = get_reg_prop_string(dev_info_set, &dev_data, SPDRP_DEVICEDESC.0);
        let class_name = get_reg_prop_string(dev_info_set, &dev_data, SPDRP_CLASS.0);
        let mfg = get_reg_prop_string(dev_info_set, &dev_data, SPDRP_MFG.0);

        let name = friendly
            .or(desc)
            .unwrap_or_else(|| "Unknown Device".to_string());

        let mut status_flags = windows::Win32::Devices::DeviceAndDriverInstallation::CM_DEVNODE_STATUS_FLAGS(0);
        let mut problem_code = CM_PROB(0);
        // SAFETY: Valid DevInst from SetupDiEnumDeviceInfo.
        let cm_ok = unsafe {
            CM_Get_DevNode_Status(&mut status_flags, &mut problem_code, dev_data.DevInst, 0)
        };
        let has_problem =
            cm_ok.0 == 0 && (status_flags.0 & DN_HAS_PROBLEM.0) != 0 && problem_code.0 != 0;
        let prob_opt = has_problem.then_some(problem_code.0);

        if let Some(code) = prob_opt {
            out.problem_devices.push(PnPProblemDevice {
                name: name.clone(),
                pnp_device_id: pnp_id.clone(),
                class_name: class_name.clone(),
                problem_code: code,
            });
        }

        let class_lower = class_name.as_deref().unwrap_or("").to_ascii_lowercase();
        let name_lower = name.to_ascii_lowercase();

        if class_lower == "unknown" || name_lower == "unknown device" {
            out.unknown_devices_count += 1;
        }

        if class_lower == "usb" && name_lower.contains("host controller") {
            out.usb_controllers.push(UsbControllerSummary {
                name: name.clone(),
                pnp_device_id: pnp_id.clone(),
                manufacturer: mfg.clone(),
                status_ok: !has_problem,
                problem_code: prob_opt,
            });
        } else if class_lower == "camera"
            || (class_lower == "image" && (name_lower.contains("cam") || name_lower.contains("video")))
        {
            out.webcams.push(WebcamSummary {
                name: name.clone(),
                pnp_device_id: Some(pnp_id.clone()),
                status_ok: !has_problem,
            });
        } else if let Some(cat) = classify_extra_hardware(&class_lower, &name_lower) {
            out.extras.push(ExtraHardwareSummary {
                category: cat.to_string(),
                name,
                pnp_device_id: Some(pnp_id),
                status_ok: !has_problem,
                problem_code: prob_opt,
            });
        }
    }

    // SAFETY: Frees HDEVINFO allocated by SetupDiGetClassDevsW.
    let _ = unsafe { SetupDiDestroyDeviceInfoList(dev_info_set) };
    out
}

fn classify_extra_hardware(class_lower: &str, name_lower: &str) -> Option<&'static str> {
    if class_lower == "biometric" || name_lower.contains("fingerprint") {
        Some("Fingerprint Reader")
    } else if name_lower.contains("ir camera") || name_lower.contains("windows hello") {
        Some("IR Camera")
    } else if class_lower == "sensor" {
        Some("Sensor")
    } else if class_lower == "cdrom" {
        Some("Optical Drive")
    } else if class_lower == "smartcardreader" {
        Some("Smart Card Reader")
    } else if name_lower.contains("card reader") || name_lower.contains("sd host") {
        Some("Card Reader")
    } else if class_lower == "bluetooth" && name_lower.contains("radio") {
        Some("Bluetooth Radio")
    } else if name_lower.contains("nfc") || name_lower.contains("proximity") {
        Some("NFC")
    } else {
        None
    }
}

fn get_instance_id(
    set: windows::Win32::Devices::DeviceAndDriverInstallation::HDEVINFO,
    data: &SP_DEVINFO_DATA,
) -> Option<String> {
    let mut required = 0u32;
    // SAFETY: Queries required buffer size for device instance ID.
    let _ = unsafe { SetupDiGetDeviceInstanceIdW(set, data, None, Some(&mut required)) };
    if required == 0 {
        return None;
    }
    let mut buf = vec![0u16; required as usize];
    // SAFETY: Buffer allocated to exact wide char length.
    if unsafe { SetupDiGetDeviceInstanceIdW(set, data, Some(&mut buf), None) }.is_ok() {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    } else {
        None
    }
}

fn get_reg_prop_string(
    set: windows::Win32::Devices::DeviceAndDriverInstallation::HDEVINFO,
    data: &SP_DEVINFO_DATA,
    prop: u32,
) -> Option<String> {
    let mut required = 0u32;
    // SAFETY: Queries required byte size for registry property.
    let _ = unsafe {
        SetupDiGetDeviceRegistryPropertyW(
            set,
            data,
            SETUP_DI_REGISTRY_PROPERTY(prop),
            None,
            None,
            Some(&mut required),
        )
    };
    if required < 2 {
        return None;
    }
    let mut buf = vec![0u8; required as usize];
    // SAFETY: Buffer sized per SetupDiGetDeviceRegistryPropertyW output.
    if unsafe {
        SetupDiGetDeviceRegistryPropertyW(
            set,
            data,
            SETUP_DI_REGISTRY_PROPERTY(prop),
            None,
            Some(&mut buf),
            None,
        )
    }
    .is_ok()
    {
        let u16s: Vec<u16> = buf
            .as_chunks::<2>().0.iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let len = u16s.iter().position(|&c| c == 0).unwrap_or(u16s.len());
        let s = String::from_utf16_lossy(&u16s[..len]).trim().to_string();
        (!s.is_empty()).then_some(s)
    } else {
        None
    }
}
