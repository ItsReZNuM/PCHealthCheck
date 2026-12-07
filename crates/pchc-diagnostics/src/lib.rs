//! Pure-Rust, OS-agnostic Diagnostic Modules for Phase 3.
//!
//! Zero direct Windows API calls live in this crate; all hardware telemetry
//! comes through `pchc_hal::PlatformTelemetryHal` so every diagnostic test
//! is portable to the future Linux Bootable Edition.

pub mod battery;
pub mod cpu;
pub mod gpu;
pub mod ram;
pub mod refurbishment;
pub mod storage;
pub mod thermal;

use pchc_core::{InspectionCategory, ModuleDescriptor};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DiagError {
    #[error("diagnostic cancelled by user")]
    Cancelled,

    #[error("hal error: {0}")]
    Hal(#[from] pchc_hal::HalError),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("diagnostic failed: {0}")]
    Failed(String),
}

pub type DiagResult<T> = Result<T, DiagError>;

/// Catalog of Phase 3 core automated diagnostic module descriptors.
pub fn phase3_module_descriptors() -> Vec<ModuleDescriptor> {
    vec![
        ModuleDescriptor {
            id: "cpu_diagnostics".into(),
            title: "CPU Diagnostics".into(),
            category: InspectionCategory::Cpu,
            purpose: "Measures single-core & multi-core integer/FP performance, cache latency, sustained clock stability, and throttling indicators.".into(),
            limitations: vec![
                "Per-core CPU package temperature & RAPL wattage may be unavailable on Windows without ACPI exposure or kernel drivers.".into(),
                "Reference comparison depends on chassis TDP and ambient cooling.".into(),
            ],
            requires_admin: false,
            estimated_duration_secs: 6,
            implemented_phase: 3,
        },
        ModuleDescriptor {
            id: "gpu_diagnostics".into(),
            title: "GPU Diagnostics".into(),
            category: InspectionCategory::Gpu,
            purpose: "Polls NVIDIA/AMD/Intel telemetry, runs wgpu compute/render checksum & VRAM allocation integrity checks, frame-time pacing, and cooling estimation.".into(),
            limitations: vec![
                "User-mode WDDM virtualizes VRAM; integrity check covers allocated test buffers, not 100% of physical VRAM.".into(),
                "AMD/Intel deep hotspot/fan sensors fall back to DXGI if vendor SDK DLLs are absent.".into(),
            ],
            requires_admin: false,
            estimated_duration_secs: 7,
            implemented_phase: 3,
        },
        ModuleDescriptor {
            id: "ram_diagnostics".into(),
            title: "RAM Diagnostics".into(),
            category: InspectionCategory::Ram,
            purpose: "Measures memory bandwidth, pointer-chase latency, and user-mode bit-pattern integrity across a bounded RAM buffer.".into(),
            limitations: vec![
                "CRITICAL: Windows user-mode testing cannot inspect kernel-locked RAM or guarantee full physical DIMM coverage; deep verification requires Bootable Edition.".into(),
            ],
            requires_admin: false,
            estimated_duration_secs: 4,
            implemented_phase: 3,
        },
        ModuleDescriptor {
            id: "storage_diagnostics".into(),
            title: "Storage Diagnostics (SMART & Benchmark)".into(),
            category: InspectionCategory::Storage,
            purpose: "Reads SATA/NVMe SMART health attributes and runs a non-destructive temp-file Seq Read/Write & 4K Random Read benchmark.".into(),
            limitations: vec![
                "Raw SMART/NVMe IOCTLs generally require Administrator elevation; use the Elevated SMART Probe button if Access Denied.".into(),
                "Some USB enclosures and RAID drivers block SMART passthrough.".into(),
            ],
            requires_admin: true,
            estimated_duration_secs: 6,
            implemented_phase: 3,
        },
        ModuleDescriptor {
            id: "battery_diagnostics".into(),
            title: "Battery & Charger Diagnostics".into(),
            category: InspectionCategory::Battery,
            purpose: "Queries Windows Battery IOCTLs, calculates wear %, monitors live charge/discharge stability, and evaluates AC adapter adequacy.".into(),
            limitations: vec![
                "AC adapter OEM authenticity cannot be verified without hardware EC/cryptographic evidence.".into(),
                "Some aftermarket batteries omit cycle count or temperature sensors.".into(),
            ],
            requires_admin: false,
            estimated_duration_secs: 5,
            implemented_phase: 3,
        },
        ModuleDescriptor {
            id: "thermal_cooling_diagnostics".into(),
            title: "Thermal & Cooling Assessment".into(),
            category: InspectionCategory::ThermalCooling,
            purpose: "Samples CPU, GPU, Storage, and Battery temperatures/clocks/fans and classifies cooling health into 6 explicit diagnostic states.".into(),
            limitations: vec![
                "Never guesses dust buildup or dried thermal paste without physical evidence; reports Insufficient Sensor Data when sensors are missing.".into(),
            ],
            requires_admin: false,
            estimated_duration_secs: 4,
            implemented_phase: 3,
        },
    ]
}
