use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowStepDefinition {
    pub step_number: u8,
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub limitations: &'static str,
    pub implemented_phase: u8,
}

/// Canonical 21-step inspection workflow defined in Section 23.
pub fn canonical_workflow_steps() -> Vec<WorkflowStepDefinition> {
    vec![
        WorkflowStepDefinition {
            step_number: 1,
            id: "system_identification",
            title: "System Identification",
            description: "Identify OEM, model, serial number, SKU, and compare against optional advertised specs.",
            limitations: "Some OEMs omit BIOS serial strings; verify physical chassis label when missing.",
            implemented_phase: 2,
        },
        WorkflowStepDefinition {
            step_number: 2,
            id: "hardware_discovery",
            title: "Hardware Discovery",
            description: "Enumerate CPU, GPUs, RAM modules, storage, displays, battery, network, USB, audio, webcams, and PnP devices.",
            limitations: "Unpowered ports or sleeping discrete GPUs may require active testing to verify fully.",
            implemented_phase: 2,
        },
        WorkflowStepDefinition {
            step_number: 3,
            id: "cpu_diagnostics",
            title: "CPU Diagnostics",
            description: "Test single/multi-core compute, integer/FP throughput, caches, clocks, and throttling behavior.",
            limitations: "Per-core DTS temps/RAPL power on Windows may require ACPI or optional vendor support.",
            implemented_phase: 3,
        },
        WorkflowStepDefinition {
            step_number: 4,
            id: "gpu_diagnostics",
            title: "GPU Diagnostics",
            description: "Inspect NVIDIA/AMD/Intel telemetry, VRAM allocation integrity, 2D/3D rendering, frame times, and cooling.",
            limitations: "User-mode WDDM reserves part of VRAM; full physical cell coverage requires bare-metal testing.",
            implemented_phase: 3,
        },
        WorkflowStepDefinition {
            step_number: 5,
            id: "ram_diagnostics",
            title: "RAM Diagnostics",
            description: "Verify DIMM topology, bandwidth, latency, and user-mode memory pattern integrity.",
            limitations: "Windows virtual memory prevents testing OS-locked pages; deep verification requires Bootable Edition.",
            implemented_phase: 3,
        },
        WorkflowStepDefinition {
            step_number: 6,
            id: "storage_diagnostics",
            title: "Storage Diagnostics",
            description: "Read SATA/NVMe SMART health attributes and run non-destructive temp-file speed benchmarks.",
            limitations: "Raw SMART IOCTLs require Administrator elevation and may be blocked by RAID or cheap USB bridges.",
            implemented_phase: 3,
        },
        WorkflowStepDefinition {
            step_number: 7,
            id: "battery_diagnostics",
            title: "Battery Diagnostics",
            description: "Inspect design vs full capacity, cycles, voltage, wear %, charge/discharge stability, and AC behavior.",
            limitations: "Aftermarket batteries or Windows drivers may omit cycle count, temp, or exact USB-C PD wattage.",
            implemented_phase: 3,
        },
        WorkflowStepDefinition {
            step_number: 8,
            id: "display_inspection",
            title: "Display Inspection",
            description: "Inspect EDID, HDR, brightness control, uniformity, ghosting, and mark defective pixels interactively.",
            limitations: "Physical panel defects (dead pixels, backlight bleed) require technician visual confirmation.",
            implemented_phase: 4,
        },
        WorkflowStepDefinition {
            step_number: 9,
            id: "keyboard_inspection",
            title: "Keyboard Inspection",
            description: "Test individual keys, modifiers, numpad, media keys, repeat, stuck keys, and simultaneous rollover.",
            limitations: "Hardware Fn key is handled by the Embedded Controller and rarely emits a Windows scancode.",
            implemented_phase: 4,
        },
        WorkflowStepDefinition {
            step_number: 10,
            id: "touchpad_inspection",
            title: "Touchpad & Mouse Inspection",
            description: "Verify cursor tracking, multi-touch contacts, gestures, palm rejection, and mouse scroll/clicks.",
            limitations: "Multi-finger HID diagnostics require a Windows Precision Touchpad.",
            implemented_phase: 4,
        },
        WorkflowStepDefinition {
            step_number: 11,
            id: "audio_inspection",
            title: "Audio Inspection",
            description: "Test left/right speaker output with synthesized tones and consent-gated microphone capture/playback.",
            limitations: "Physical speaker distortion or jack balance requires human listening verification.",
            implemented_phase: 4,
        },
        WorkflowStepDefinition {
            step_number: 12,
            id: "webcam_inspection",
            title: "Webcam Inspection",
            description: "Inspect camera detection, live preview, resolution, FPS, focus, exposure, and camera switching.",
            limitations: "Physical privacy shutters or OS camera privacy toggles block video frames.",
            implemented_phase: 4,
        },
        WorkflowStepDefinition {
            step_number: 13,
            id: "network_inspection",
            title: "Network & Bluetooth Inspection",
            description: "Verify Wi-Fi signal/standards, Ethernet link, LAN latency/loss (separate from internet), and Bluetooth pairing.",
            limitations: "Wi-Fi SSID scanning on Windows 11 requires OS Location permission.",
            implemented_phase: 4,
        },
        WorkflowStepDefinition {
            step_number: 14,
            id: "port_inspection",
            title: "Port Inspection",
            description: "Guided per-port testing for USB-A, USB-C, Thunderbolt, HDMI, DP, SD/microSD, and audio jacks.",
            limitations: "Skipped ports due to unavailable test peripherals are recorded as SKIPPED, not PASS.",
            implemented_phase: 4,
        },
        WorkflowStepDefinition {
            step_number: 15,
            id: "thermal_inspection",
            title: "Thermal & Cooling Inspection",
            description: "Analyze idle/load temperatures, throttling behavior, fan response, and classify cooling health.",
            limitations: "Motherboards without user-mode sensor exposure report Insufficient Sensor Data.",
            implemented_phase: 3,
        },
        WorkflowStepDefinition {
            step_number: 16,
            id: "firmware_inspection",
            title: "Firmware & Security Inspection",
            description: "Read-only check of UEFI, Secure Boot, TPM, Virtualization, BitLocker, Defender, and Firewall.",
            limitations: "No firmware or security settings are modified automatically.",
            implemented_phase: 5,
        },
        WorkflowStepDefinition {
            step_number: 17,
            id: "software_inspection",
            title: "OS & Driver Inspection",
            description: "Inspect Windows build, activation, Device Manager error codes, BSODs, WHEA events, and disk space.",
            limitations: "Separates software/driver issues from hardware faults.",
            implemented_phase: 5,
        },
        WorkflowStepDefinition {
            step_number: 18,
            id: "physical_inspection",
            title: "Physical Inspection",
            description: "Structured 17-item visual chassis/hinge/screen/port/liquid/battery-swelling checklist with photos.",
            limitations: "Requires manual technician observation.",
            implemented_phase: 5,
        },
        WorkflowStepDefinition {
            step_number: 19,
            id: "additional_hardware",
            title: "Additional Hardware",
            description: "Inspect Fingerprint, IR camera, ALS, motion sensors, Lid/Hall sensor, Sleep/Wake, and Optical/Dock.",
            limitations: "Sensors absent on the hardware model are marked NOT AVAILABLE.",
            implemented_phase: 5,
        },
        WorkflowStepDefinition {
            step_number: 20,
            id: "final_review",
            title: "Final Review & History Assessment",
            description: "Review scores, completeness, critical issues, and evidence-based refurbishment history assessment.",
            limitations: "Refurbishment indicators are probabilistic estimates with stated error margins.",
            implemented_phase: 6,
        },
        WorkflowStepDefinition {
            step_number: 21,
            id: "report_generation",
            title: "Report Generation",
            description: "Export print-ready PDF, HTML, JSON, and CSV inspection reports with optional serial redaction.",
            limitations: "Generated and stored 100% locally.",
            implemented_phase: 6,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflow_has_21_sequential_steps() {
        let steps = canonical_workflow_steps();
        assert_eq!(steps.len(), 21);
        for (idx, step) in steps.iter().enumerate() {
            assert_eq!(step.step_number as usize, idx + 1);
        }
    }
}
