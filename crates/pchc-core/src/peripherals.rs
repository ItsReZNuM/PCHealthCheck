use serde::{Deserialize, Serialize};

use crate::status::{PeripheralConnectionState, PeripheralGuide, TestStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PixelDefectType {
    Dead,
    Stuck,
    Bright,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PixelDefectMark {
    pub display_name: String,
    pub x_px: u32,
    pub y_px: u32,
    pub defect_type: PixelDefectType,
    pub pattern_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AudioTestMode {
    LeftChannel,
    RightChannel,
    StereoBalance,
    FrequencySweep,
    PureTone1Khz,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioMicSampleResult {
    pub duration_ms: u64,
    pub sample_rate_hz: u32,
    pub channels: u16,
    pub rms_level: f32,
    pub peak_level: f32,
    pub clipping_detected: bool,
    pub playback_ready: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PortKind {
    UsbA,
    UsbCData,
    UsbCDpAltMode,
    UsbCPowerDelivery,
    ThunderboltUsb4,
    Hdmi,
    DisplayPort,
    MiniDisplayPort,
    Ethernet,
    SdCard,
    MicroSdCard,
    AudioJack35mm,
    HeadphoneJack,
    MicrophoneJack,
    OpticalDrive,
    DockingConnector,
}

/// Builds the mandatory 8-field PeripheralGuide for each port/peripheral test (Section 4).
pub fn build_peripheral_guide(port_kind: PortKind, target_label: &str) -> PeripheralGuide {
    let (asset, device, objective, steps) = match port_kind {
        PortKind::UsbA => (
            "port_usb_a",
            "USB-A Flash Drive",
            "Verify physical USB-A port power, enumeration, link speed, and non-destructive read/write transfer.",
            vec![
                "Insert a USB-A flash drive into the target USB-A port.",
                "Wait for connection detection status to show the mounted drive.",
                "Run the non-destructive temporary file test (existing user files are never touched).",
                "Confirm result or click Skip if no USB-A drive is available.",
            ],
        ),
        PortKind::UsbCData => (
            "port_usb_c",
            "USB-C Flash Drive or USB-C Hub",
            "Verify USB-C data lane enumeration, orientation, and safe temporary file transfer.",
            vec![
                "Plug a USB-C flash drive or USB-C hub into the target USB-C port.",
                "Verify device arrival and USB speed detection.",
                "Run temporary read/write verification if storage is mounted.",
            ],
        ),
        PortKind::UsbCDpAltMode => (
            "port_usb_c_dp",
            "USB-C External Monitor or USB-C to HDMI Adapter",
            "Verify DisplayPort Alt Mode video output over the USB-C port.",
            vec![
                "Connect a USB-C monitor or USB-C video adapter to the target port.",
                "Wait for external display detection and verify resolution/refresh rate.",
                "Confirm video appears cleanly on the external monitor.",
            ],
        ),
        PortKind::UsbCPowerDelivery => (
            "port_usb_c_pd",
            "USB-C Power Delivery Charger",
            "Verify USB-C Power Delivery charging negotiation and AC state transition.",
            vec![
                "Connect a USB-C PD charger to the target USB-C port.",
                "Observe AC Online and battery charge rate transition.",
                "Disconnect and reconnect once to verify consistent detection.",
            ],
        ),
        PortKind::ThunderboltUsb4 => (
            "port_thunderbolt",
            "Thunderbolt / USB4 Dock, SSD, or Monitor",
            "Verify Thunderbolt/USB4 tunneling controller and high-speed peripheral enumeration.",
            vec![
                "Connect a compatible Thunderbolt or USB4 peripheral.",
                "Wait for PnP / controller enumeration.",
                "Verify data or display functionality as supported by the connected device.",
            ],
        ),
        PortKind::Hdmi | PortKind::DisplayPort | PortKind::MiniDisplayPort => (
            "port_video",
            "External Monitor or TV with matching video cable",
            "Verify external video output signal, EDID detection, resolution, and refresh rate.",
            vec![
                "Connect an external monitor/TV to the target video port.",
                "Click Refresh Detection to check Windows display topology.",
                "Confirm the external screen displays a stable, artifact-free picture.",
            ],
        ),
        PortKind::Ethernet => (
            "port_ethernet",
            "RJ-45 Ethernet Cable connected to Router/Switch",
            "Verify Ethernet PHY link negotiation, link speed, IP/Gateway, and local packet latency.",
            vec![
                "Plug an active Ethernet cable into the RJ-45 port.",
                "Verify link status switches to UP and check negotiated link speed (e.g. 1000 Mbps).",
                "Run local gateway ping test (separate from internet reachability).",
            ],
        ),
        PortKind::SdCard | PortKind::MicroSdCard => (
            "port_sd",
            "SD or microSD Memory Card",
            "Verify card reader slot detection, read access, and non-destructive temp file write.",
            vec![
                "Insert an SD or microSD card into the card reader slot.",
                "Wait for removable volume detection.",
                "Run temporary test file verification (existing card contents are preserved).",
            ],
        ),
        PortKind::AudioJack35mm | PortKind::HeadphoneJack | PortKind::MicrophoneJack => (
            "port_audio_jack",
            "3.5mm Wired Headphones / Headset with Microphone",
            "Verify 3.5mm jack endpoint switching, L/R stereo output, and external mic input.",
            vec![
                "Plug wired headphones or a headset into the 3.5mm audio jack.",
                "Run the Left/Right audio channel test in the Audio tab.",
                "If testing microphone jack, consent to a short mic test and confirm playback.",
            ],
        ),
        PortKind::OpticalDrive => (
            "port_optical",
            "Data CD/DVD Disc",
            "Verify optical drive tray/laser detection and media read capability.",
            vec![
                "Insert a readable CD/DVD disc into the optical drive.",
                "Verify media volume detection and file listing.",
            ],
        ),
        PortKind::DockingConnector => (
            "port_dock",
            "Compatible Docking Station",
            "Verify proprietary or USB-C docking station enumeration and power/port pass-through.",
            vec![
                "Attach the compatible docking station.",
                "Verify connected dock peripherals (display, LAN, USB) enumerate cleanly.",
            ],
        ),
    };

    PeripheralGuide {
        target_name: target_label.to_string(),
        objective: objective.to_string(),
        visual_asset_id: asset.to_string(),
        required_device: device.to_string(),
        steps: steps.into_iter().map(str::to_string).collect(),
        connection_state: PeripheralConnectionState::Idle,
        status: TestStatus::NotTested,
        allow_skip: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peripheral_guide_always_allows_skip_and_starts_not_tested() {
        let guide = build_peripheral_guide(PortKind::UsbA, "USB-A Port #1");
        assert!(guide.allow_skip);
        assert_eq!(guide.status, TestStatus::NotTested);
        assert_eq!(guide.steps.len(), 4);
    }
}
