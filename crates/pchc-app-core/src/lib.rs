//! UI-agnostic Application Core: Session Management, Workflow Engine,
//! Diagnostic Execution Coordination, Logging, and Facade Commands.

pub mod logging;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use pchc_core::{
    AdvertisedSpec, AppIdentity, AudioMicSampleResult, AudioTestMode, ConfidenceLevel,
    CreateSessionRequest, DiagnosticOutcome, ExportedSessionBundle, InspectionCategory,
    InspectionSession, ModuleDescriptor, PeripheralGuide, PortKind, SessionDetail, SessionStatus,
    Severity, SpecMismatch, SystemInventory, TemperatureSample, TestStatus,
    WorkflowStepDefinition, build_peripheral_guide, canonical_workflow_steps,
    compare_advertised_spec,
};
use pchc_diagnostics::{
    DiagError, battery, cpu, gpu, phase3_module_descriptors, ram, storage, thermal,
};
use pchc_hal::{
    BatteryLiveSnapshot, CameraDeviceDescriptor, CpuTelemetrySnapshot, DetailedDisplayInfo,
    GpuTelemetrySnapshot, HalError, HardwareDiscoveryHal, InputHardwareCapabilities,
    InteractivePeripheralHal, LocalNetworkPingResult, MountedVolumeInfo,
    NetworkEnvironmentSnapshot, PlatformTelemetryHal, UsbPortTopologyEntry,
};
use pchc_storage::{SqliteStore, StorageError};
use serde::Serialize;
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),

    #[error("hardware discovery error: {0}")]
    Hal(#[from] HalError),

    #[error("diagnostic error: {0}")]
    Diagnostic(#[from] DiagError),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("validation error: {0}")]
    Validation(String),
}

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, Clone, Serialize)]
pub struct AppRuntimeInfo {
    pub identity: AppIdentity,
    pub backend_name: String,
    pub is_bootable_env: bool,
    pub data_dir: String,
    pub logs_dir: String,
    pub db_path: String,
    pub recovered_interrupted_sessions: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveTelemetrySnapshot {
    pub cpu: CpuTelemetrySnapshot,
    pub gpus: Vec<GpuTelemetrySnapshot>,
    pub battery: BatteryLiveSnapshot,
}

pub struct AppFacade {
    identity: RwLock<AppIdentity>,
    hal: Arc<dyn HardwareDiscoveryHal>,
    telemetry_hal: Arc<dyn PlatformTelemetryHal>,
    interactive_hal: Arc<dyn InteractivePeripheralHal>,
    store: SqliteStore,
    data_dir: PathBuf,
    logs_dir: PathBuf,
    recovered_count: usize,
    latest_inventory: RwLock<Option<SystemInventory>>,
    active_session_id: RwLock<Option<String>>,
    active_cancel: RwLock<Option<CancellationToken>>,
}

impl AppFacade {
    pub fn initialize(
        hal: Arc<dyn HardwareDiscoveryHal>,
        telemetry_hal: Arc<dyn PlatformTelemetryHal>,
        interactive_hal: Arc<dyn InteractivePeripheralHal>,
        store: SqliteStore,
        data_dir: PathBuf,
        logs_dir: PathBuf,
    ) -> AppResult<Self> {
        let recovered_count = store.mark_stale_in_progress_as_interrupted()?;
        tracing::info!(
            backend = hal.backend_name(),
            recovered_interrupted_sessions = recovered_count,
            "AppFacade initialized"
        );
        Ok(Self {
            identity: RwLock::new(AppIdentity::default()),
            hal,
            telemetry_hal,
            interactive_hal,
            store,
            data_dir,
            logs_dir,
            recovered_count,
            latest_inventory: RwLock::new(None),
            active_session_id: RwLock::new(None),
            active_cancel: RwLock::new(None),
        })
    }

    pub async fn runtime_info(&self) -> AppRuntimeInfo {
        let identity = self.identity.read().await.clone();
        AppRuntimeInfo {
            identity,
            backend_name: self.hal.backend_name().to_string(),
            is_bootable_env: self.hal.is_bootable_environment(),
            data_dir: self.data_dir.display().to_string(),
            logs_dir: self.logs_dir.display().to_string(),
            db_path: self
                .store
                .db_path()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| ":memory:".to_string()),
            recovered_interrupted_sessions: self.recovered_count,
        }
    }

    /// Updates provisional branding name at runtime (Section 1: renameable product name).
    pub async fn update_product_name(&self, new_name: String) -> AppResult<AppIdentity> {
        let trimmed = new_name.trim().to_string();
        if trimmed.is_empty() {
            return Err(AppError::Validation("Product name cannot be empty".to_string()));
        }
        let mut guard = self.identity.write().await;
        guard.product_name = trimmed;
        guard.is_provisional_name = false;
        Ok(guard.clone())
    }

    pub fn workflow_steps(&self) -> Vec<WorkflowStepDefinition> {
        canonical_workflow_steps()
    }

    pub fn phase3_diagnostic_modules(&self) -> Vec<ModuleDescriptor> {
        phase3_module_descriptors()
    }

    /// Runs a live hardware discovery scan using the injected HAL without blocking UI.
    pub async fn run_hardware_discovery(&self) -> AppResult<SystemInventory> {
        tracing::info!("Starting full hardware discovery scan");
        let inv = self.hal.discover_system().await?;
        let mut guard = self.latest_inventory.write().await;
        *guard = Some(inv.clone());
        tracing::info!(
            gpus = inv.gpus.len(),
            storage = inv.storage.len(),
            displays = inv.displays.len(),
            pnp_devices = inv.drivers.total_pnp_devices,
            pnp_problems = inv.drivers.problem_devices.len(),
            "Hardware discovery scan completed"
        );
        Ok(inv)
    }

    pub async fn get_latest_inventory(&self) -> Option<SystemInventory> {
        self.latest_inventory.read().await.clone()
    }

    pub async fn sample_live_telemetry(&self) -> AppResult<LiveTelemetrySnapshot> {
        let (cpu_res, gpus_res, bat_res) = tokio::join!(
            self.telemetry_hal.sample_cpu_telemetry(),
            self.telemetry_hal.sample_gpu_telemetry(),
            self.telemetry_hal.read_battery_live(),
        );
        Ok(LiveTelemetrySnapshot {
            cpu: cpu_res?,
            gpus: gpus_res?,
            battery: bat_res?,
        })
    }

    pub async fn run_diagnostic_module(
        &self,
        session_id: Option<&str>,
        module_id: &str,
        use_elevated_smart: bool,
    ) -> AppResult<DiagnosticOutcome> {
        let cancel = CancellationToken::new();
        {
            let mut guard = self.active_cancel.write().await;
            if let Some(prev) = guard.replace(cancel.clone()) {
                prev.cancel();
            }
        }

        let inv = self.get_latest_inventory().await;
        let outcome = match module_id {
            "cpu_diagnostics" => {
                cpu::run_cpu_diagnostics(self.telemetry_hal.as_ref(), inv.as_ref(), cancel.clone())
                    .await?
            }
            "gpu_diagnostics" => {
                gpu::run_gpu_diagnostics(self.telemetry_hal.as_ref(), cancel.clone()).await?
            }
            "ram_diagnostics" => {
                ram::run_ram_diagnostics(inv.as_ref(), 64, cancel.clone()).await?
            }
            "storage_diagnostics" => {
                storage::run_storage_diagnostics(
                    self.telemetry_hal.as_ref(),
                    None,
                    64,
                    use_elevated_smart,
                    cancel.clone(),
                )
                .await?
            }
            "battery_diagnostics" => {
                battery::run_battery_diagnostics(self.telemetry_hal.as_ref(), 3, cancel.clone())
                    .await?
            }
            "thermal_cooling_diagnostics" => {
                let (out, samples) = thermal::run_thermal_and_cooling_diagnostics(
                    self.telemetry_hal.as_ref(),
                    cancel.clone(),
                )
                .await?;
                if let Some(sid) = session_id {
                    self.store.save_temperature_samples(sid, &samples)?;
                }
                out
            }
            other => {
                return Err(AppError::Validation(format!(
                    "Unknown Phase 3 diagnostic module: {other}"
                )));
            }
        };

        *self.active_cancel.write().await = None;

        if let Some(sid) = session_id {
            self.store.save_diagnostic_result(sid, &outcome)?;
        }

        tracing::info!(
            module = module_id,
            status = ?outcome.status,
            duration_ms = outcome.duration_ms,
            "Diagnostic module completed"
        );
        Ok(outcome)
    }

    pub async fn cancel_active_diagnostic(&self) -> bool {
        if let Some(tok) = self.active_cancel.read().await.as_ref() {
            tok.cancel();
            true
        } else {
            false
        }
    }

    pub fn list_session_diagnostics(&self, session_id: &str) -> AppResult<Vec<DiagnosticOutcome>> {
        Ok(self.store.list_diagnostic_results(session_id)?)
    }

    pub fn list_session_temperatures(
        &self,
        session_id: &str,
        limit: usize,
    ) -> AppResult<Vec<TemperatureSample>> {
        Ok(self.store.list_temperature_samples(session_id, limit)?)
    }

    // --- Phase 4 Interactive & Peripheral Diagnostics ---

    pub fn build_default_port_guides(&self) -> Vec<(PortKind, PeripheralGuide)> {
        vec![
            (PortKind::UsbA, build_peripheral_guide(PortKind::UsbA, "USB-A Port")),
            (PortKind::UsbCData, build_peripheral_guide(PortKind::UsbCData, "USB-C Port (Data)")),
            (PortKind::UsbCDpAltMode, build_peripheral_guide(PortKind::UsbCDpAltMode, "USB-C Port (DisplayPort Alt Mode)")),
            (PortKind::UsbCPowerDelivery, build_peripheral_guide(PortKind::UsbCPowerDelivery, "USB-C Port (Power Delivery)")),
            (PortKind::ThunderboltUsb4, build_peripheral_guide(PortKind::ThunderboltUsb4, "Thunderbolt / USB4 Port")),
            (PortKind::Hdmi, build_peripheral_guide(PortKind::Hdmi, "HDMI Video Port")),
            (PortKind::DisplayPort, build_peripheral_guide(PortKind::DisplayPort, "DisplayPort / MiniDP")),
            (PortKind::Ethernet, build_peripheral_guide(PortKind::Ethernet, "Ethernet (RJ-45) Port")),
            (PortKind::SdCard, build_peripheral_guide(PortKind::SdCard, "SD / microSD Card Reader")),
            (PortKind::AudioJack35mm, build_peripheral_guide(PortKind::AudioJack35mm, "3.5mm Audio / Headset Jack")),
            (PortKind::OpticalDrive, build_peripheral_guide(PortKind::OpticalDrive, "Optical Drive (CD/DVD)")),
            (PortKind::DockingConnector, build_peripheral_guide(PortKind::DockingConnector, "Docking Connector")),
        ]
    }

    pub async fn inspect_displays_detailed(&self) -> AppResult<Vec<DetailedDisplayInfo>> {
        Ok(self.interactive_hal.inspect_displays_detailed().await?)
    }

    pub async fn inspect_input_capabilities(&self) -> AppResult<InputHardwareCapabilities> {
        Ok(self.interactive_hal.inspect_input_capabilities().await?)
    }

    pub async fn enumerate_cameras(&self) -> AppResult<Vec<CameraDeviceDescriptor>> {
        Ok(self.interactive_hal.enumerate_cameras().await?)
    }

    pub async fn play_audio_test_signal(&self, mode: AudioTestMode) -> AppResult<String> {
        Ok(self.interactive_hal.play_audio_test_signal(mode).await?)
    }

    pub async fn record_and_analyze_mic(&self, duration_ms: u64) -> AppResult<AudioMicSampleResult> {
        Ok(self.interactive_hal.record_and_analyze_mic(duration_ms).await?)
    }

    pub async fn replay_last_mic_sample(&self) -> AppResult<()> {
        Ok(self.interactive_hal.replay_last_mic_sample().await?)
    }

    pub async fn list_mounted_volumes(&self) -> AppResult<Vec<MountedVolumeInfo>> {
        Ok(self.interactive_hal.list_mounted_volumes().await?)
    }

    pub async fn verify_removable_volume(&self, root_path: &str) -> AppResult<String> {
        Ok(self.interactive_hal.verify_removable_volume(root_path).await?)
    }

    pub async fn list_usb_ports(&self) -> AppResult<Vec<UsbPortTopologyEntry>> {
        Ok(self.interactive_hal.list_usb_ports().await?)
    }

    pub async fn inspect_network_and_bluetooth(&self) -> AppResult<NetworkEnvironmentSnapshot> {
        Ok(self.interactive_hal.inspect_network_and_bluetooth().await?)
    }

    pub async fn ping_local_gateway(&self, target_ip: &str) -> AppResult<LocalNetworkPingResult> {
        Ok(self.interactive_hal.ping_local_gateway(target_ip).await?)
    }

    pub async fn probe_internet_reachability(&self) -> AppResult<LocalNetworkPingResult> {
        Ok(self.interactive_hal.probe_internet_reachability().await?)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_interactive_outcome(
        &self,
        session_id: Option<&str>,
        module_id: &str,
        category: InspectionCategory,
        target_key: &str,
        status: TestStatus,
        severity: Severity,
        confidence: ConfidenceLevel,
        summary: String,
        details: serde_json::Value,
        limitations: Vec<String>,
    ) -> AppResult<DiagnosticOutcome> {
        let outcome = DiagnosticOutcome {
            id: uuid::Uuid::new_v4().to_string(),
            module_id: module_id.to_string(),
            category,
            target_key: target_key.to_string(),
            status,
            severity,
            confidence,
            summary,
            details,
            limitations,
            executed_at: chrono::Utc::now(),
            duration_ms: 0,
        };
        if let Some(sid) = session_id {
            self.store.save_diagnostic_result(sid, &outcome)?;
        }
        Ok(outcome)
    }

    /// Starts a new inspection session, runs discovery if not yet cached, compares
    /// optional advertised specs, and persists the snapshot inside a SQLite transaction.
    pub async fn start_new_session(&self, req: CreateSessionRequest) -> AppResult<SessionDetail> {
        let inv = match self.get_latest_inventory().await {
            Some(existing) => existing,
            None => self.run_hardware_discovery().await?,
        };

        let identity = self.identity.read().await.clone();
        let fp = compute_device_fingerprint(&inv);
        let session = self
            .store
            .create_session(&req, &identity.version, &fp)?;

        let mismatches: Vec<SpecMismatch> = req
            .advertised_spec
            .as_ref()
            .map(|adv| compare_advertised_spec(adv, &inv))
            .unwrap_or_default();

        self.store.save_hardware_inventory(
            &session.id,
            &inv,
            req.advertised_spec.as_ref(),
            &mismatches,
        )?;

        *self.active_session_id.write().await = Some(session.id.clone());
        tracing::info!(session_id = %session.id, mismatches = mismatches.len(), "Created inspection session");
        Ok(self.store.get_session_detail(&session.id)?)
    }

    pub fn list_sessions(&self) -> AppResult<Vec<InspectionSession>> {
        Ok(self.store.list_sessions()?)
    }

    pub async fn open_session(&self, session_id: &str) -> AppResult<SessionDetail> {
        let detail = self.store.get_session_detail(session_id)?;
        *self.active_session_id.write().await = Some(session_id.to_string());
        if let Some(inv) = &detail.inventory {
            *self.latest_inventory.write().await = Some(inv.clone());
        }
        Ok(detail)
    }

    pub async fn active_session(&self) -> AppResult<Option<SessionDetail>> {
        let id = self.active_session_id.read().await.clone();
        match id {
            Some(sid) => Ok(Some(self.store.get_session_detail(&sid)?)),
            None => Ok(None),
        }
    }

    pub fn update_session_progress(
        &self,
        session_id: &str,
        current_step: u8,
        status: SessionStatus,
        summary_notes: Option<&str>,
    ) -> AppResult<SessionDetail> {
        self.store
            .update_session_progress(session_id, current_step, status, summary_notes)?;
        Ok(self.store.get_session_detail(session_id)?)
    }

    pub fn compare_session_against_advertised(
        &self,
        session_id: &str,
        advertised: &AdvertisedSpec,
    ) -> AppResult<SessionDetail> {
        let detail = self.store.get_session_detail(session_id)?;
        let inv = detail.inventory.ok_or_else(|| {
            AppError::Validation("Session has no hardware inventory snapshot yet".to_string())
        })?;
        let mismatches = compare_advertised_spec(advertised, &inv);
        self.store
            .save_hardware_inventory(session_id, &inv, Some(advertised), &mismatches)?;
        Ok(self.store.get_session_detail(session_id)?)
    }

    pub fn export_session_to_file(&self, session_id: &str, dest_path: &Path) -> AppResult<String> {
        let bundle = self.store.export_session_bundle(session_id)?;
        if let Some(parent) = dest_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&bundle)?;
        std::fs::write(dest_path, json)?;
        Ok(dest_path.display().to_string())
    }

    pub fn import_session_from_file(&self, src_path: &Path) -> AppResult<SessionDetail> {
        let raw = std::fs::read_to_string(src_path)?;
        let bundle: ExportedSessionBundle = serde_json::from_str(&raw)?;
        let new_id = self.store.import_session_bundle(&bundle)?;
        Ok(self.store.get_session_detail(&new_id)?)
    }

    pub fn backup_database(&self, dest_path: &Path) -> AppResult<String> {
        self.store.backup_to(dest_path)?;
        Ok(dest_path.display().to_string())
    }
}

fn compute_device_fingerprint(inv: &SystemInventory) -> String {
    let mut hasher = Sha256::new();
    for val in [
        inv.system.manufacturer.as_deref().unwrap_or(""),
        inv.system.model.as_deref().unwrap_or(""),
        inv.system.serial_number.as_deref().unwrap_or(""),
        inv.system.uuid.as_deref().unwrap_or(""),
        inv.motherboard.serial_number.as_deref().unwrap_or(""),
        inv.cpu.brand.as_deref().unwrap_or(""),
    ] {
        hasher.update(val.as_bytes());
        hasher.update(b"|");
    }
    let digest = hasher.finalize();
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use chrono::Utc;
    use pchc_core::{
        BatterySummary, BiosInfo, CpuSummary, DataSource, DriverHealthSummary, FirmwareMode,
        InspectionProfile, MemorySummary, MotherboardInfo, PlatformEnvironment,
        SecurityFirmwareSummary, SmartAccessStatus, StorageSmartSnapshot, SystemIdentity,
        TestStatus,
    };
    use pchc_hal::BatteryReportHistoryEntry;

    struct MockTestHal;

    #[async_trait]
    impl HardwareDiscoveryHal for MockTestHal {
        fn backend_name(&self) -> &'static str {
            "MockTestHal"
        }
        fn is_bootable_environment(&self) -> bool {
            false
        }
        async fn discover_system(&self) -> Result<SystemInventory, HalError> {
            Ok(SystemInventory {
                captured_at: Utc::now(),
                platform: PlatformEnvironment {
                    os_name: "Windows".into(),
                    os_version: "11".into(),
                    os_build: Some("26100".into()),
                    architecture: "x86_64".into(),
                    hostname: Some("MOCK-LAB".into()),
                    is_elevated: false,
                    os_activation_status: Some("Licensed".into()),
                },
                system: SystemIdentity {
                    manufacturer: Some("Lenovo".into()),
                    model: Some("ThinkPad X1 Carbon Gen 11".into()),
                    serial_number: Some("PF99999".into()),
                    sku: None,
                    uuid: None,
                    chassis_type: Some("Notebook".into()),
                    sources: vec![DataSource::Smbios],
                },
                motherboard: MotherboardInfo {
                    manufacturer: Some("Lenovo".into()),
                    product: Some("21HM".into()),
                    version: None,
                    serial_number: None,
                },
                bios: BiosInfo {
                    vendor: Some("LENOVO".into()),
                    version: Some("N3XET50W".into()),
                    release_date: None,
                    firmware_mode: FirmwareMode::Uefi,
                },
                cpu: CpuSummary {
                    vendor: Some("GenuineIntel".into()),
                    brand: Some("13th Gen Intel Core i7-1365U".into()),
                    family: None,
                    model: None,
                    stepping: None,
                    physical_cores: Some(10),
                    logical_threads: Some(12),
                    base_clock_mhz: Some(1800),
                    max_clock_mhz: None,
                    l1_cache_kb: None,
                    l2_cache_kb: None,
                    l3_cache_kb: None,
                    virtualization_supported: Some(true),
                    virtualization_enabled_in_firmware: Some(true),
                    isa_features: vec![],
                },
                gpus: vec![],
                memory: MemorySummary {
                    total_physical_mb: Some(16384),
                    smbios_max_capacity_mb: None,
                    total_slots: Some(2),
                    populated_slots: 2,
                    channel_mode_hint: None,
                    ecc_supported: Some(false),
                    modules: vec![],
                },
                storage: vec![],
                displays: vec![],
                battery: BatterySummary {
                    present: false,
                    count: 0,
                    ac_online: Some(true),
                    charge_percent: None,
                    charging_state: None,
                    name: None,
                    manufacturer: None,
                    chemistry: None,
                    serial_number: None,
                    design_capacity_mwh: None,
                    full_charge_capacity_mwh: None,
                    cycle_count: None,
                    health_percent: None,
                },
                network_adapters: vec![],
                usb_controllers: vec![],
                audio_devices: vec![],
                webcams: vec![],
                sensors_and_extras: vec![],
                drivers: DriverHealthSummary {
                    total_pnp_devices: 10,
                    problem_devices: vec![],
                    unknown_devices_count: 0,
                },
                security_firmware: SecurityFirmwareSummary {
                    tpm_present: Some(true),
                    tpm_enabled: Some(true),
                    tpm_spec_version: Some("2.0".into()),
                    secure_boot_enabled: Some(true),
                    bitlocker_status: None,
                    defender_enabled: Some(true),
                    notes: vec![],
                },
                discovery_warnings: vec![],
            })
        }
    }

    #[async_trait]
    impl PlatformTelemetryHal for MockTestHal {
        async fn sample_cpu_telemetry(&self) -> Result<CpuTelemetrySnapshot, HalError> {
            Ok(CpuTelemetrySnapshot {
                total_usage_pct: Some(25.0),
                per_core_usage_pct: vec![],
                current_clock_mhz: Some(3200.0),
                max_clock_mhz: Some(4600.0),
                perf_limit_pct: Some(100.0),
                acpi_temp_celsius: Some(54.0),
                package_power_watts: None,
                note: None,
            })
        }
        async fn sample_gpu_telemetry(&self) -> Result<Vec<GpuTelemetrySnapshot>, HalError> {
            Ok(vec![])
        }
        async fn read_storage_smart(&self) -> Result<Vec<StorageSmartSnapshot>, HalError> {
            Ok(vec![StorageSmartSnapshot {
                device_index: 0,
                model: "Mock NVMe SSD".into(),
                serial_number: None,
                firmware_revision: None,
                interface_type: Some("NVMe".into()),
                capacity_bytes: Some(512_000_000_000),
                smart_status: SmartAccessStatus::Accessible,
                power_on_hours: Some(120),
                power_cycle_count: Some(10),
                host_reads_gb: Some(500),
                host_writes_gb: Some(400),
                reallocated_sectors: None,
                pending_sectors: None,
                uncorrectable_errors: None,
                nvme_percentage_used: Some(1),
                nvme_available_spare_pct: Some(100),
                temperature_celsius: Some(38),
                media_errors: Some(0),
                unsafe_shutdowns: Some(1),
                notes: vec![],
            }])
        }
        async fn read_battery_live(&self) -> Result<BatteryLiveSnapshot, HalError> {
            Ok(BatteryLiveSnapshot {
                present: false,
                count: 0,
                name: None,
                manufacturer: None,
                chemistry: None,
                serial_number: None,
                ac_online: Some(true),
                charging: None,
                discharging: None,
                critical: None,
                voltage_mv: None,
                rate_mw: None,
                current_capacity_mwh: None,
                design_capacity_mwh: None,
                full_charge_capacity_mwh: None,
                cycle_count: None,
                temperature_celsius: None,
                estimated_runtime_mins: None,
                notes: vec![],
            })
        }
        async fn run_battery_report_history(&self) -> Result<Vec<BatteryReportHistoryEntry>, HalError> {
            Ok(vec![])
        }
        async fn run_elevated_storage_smart(&self) -> Result<Vec<StorageSmartSnapshot>, HalError> {
            self.read_storage_smart().await
        }
    }

    #[async_trait]
    impl InteractivePeripheralHal for MockTestHal {
        async fn inspect_displays_detailed(&self) -> Result<Vec<DetailedDisplayInfo>, HalError> {
            Ok(vec![])
        }
        async fn inspect_input_capabilities(&self) -> Result<InputHardwareCapabilities, HalError> {
            Ok(InputHardwareCapabilities {
                keyboard_count: 1,
                mouse_count: 1,
                precision_touchpad_detected: true,
                hid_touchpad_names: vec!["Mock PTP".into()],
            })
        }
        async fn enumerate_cameras(&self) -> Result<Vec<CameraDeviceDescriptor>, HalError> {
            Ok(vec![])
        }
        async fn play_audio_test_signal(&self, _mode: AudioTestMode) -> Result<String, HalError> {
            Ok("Mock tone played".into())
        }
        async fn record_and_analyze_mic(&self, duration_ms: u64) -> Result<AudioMicSampleResult, HalError> {
            Ok(AudioMicSampleResult {
                duration_ms,
                sample_rate_hz: 48000,
                channels: 1,
                rms_level: 0.1,
                peak_level: 0.3,
                clipping_detected: false,
                playback_ready: true,
            })
        }
        async fn replay_last_mic_sample(&self) -> Result<(), HalError> {
            Ok(())
        }
        async fn list_mounted_volumes(&self) -> Result<Vec<MountedVolumeInfo>, HalError> {
            Ok(vec![])
        }
        async fn verify_removable_volume(&self, root_path: &str) -> Result<String, HalError> {
            Ok(format!("Verified {root_path}"))
        }
        async fn list_usb_ports(&self) -> Result<Vec<UsbPortTopologyEntry>, HalError> {
            Ok(vec![])
        }
        async fn inspect_network_and_bluetooth(&self) -> Result<NetworkEnvironmentSnapshot, HalError> {
            Ok(NetworkEnvironmentSnapshot {
                wifi: vec![],
                ethernet: vec![],
                bluetooth: pchc_hal::BluetoothRadioReport {
                    radio_present: false,
                    radio_name: None,
                    radio_address: None,
                    connectable: None,
                    discoverable: None,
                    devices: vec![],
                    note: None,
                },
            })
        }
        async fn ping_local_gateway(&self, target_ip: &str) -> Result<LocalNetworkPingResult, HalError> {
            Ok(LocalNetworkPingResult {
                target_ip: target_ip.into(),
                packets_sent: 4,
                packets_received: 4,
                packet_loss_pct: 0.0,
                avg_rtt_ms: Some(1.0),
            })
        }
        async fn probe_internet_reachability(&self) -> Result<LocalNetworkPingResult, HalError> {
            self.ping_local_gateway("1.1.1.1").await
        }
    }

    #[tokio::test]
    async fn facade_persists_session_and_diagnostics() -> AppResult<()> {
        let store = SqliteStore::open_in_memory()?;
        let mock = Arc::new(MockTestHal);
        let facade = AppFacade::initialize(
            mock.clone(),
            mock.clone(),
            mock,
            store,
            PathBuf::from("."),
            PathBuf::from("./logs"),
        )?;

        let detail = facade
            .start_new_session(CreateSessionRequest {
                profile: InspectionProfile::QuickCheck,
                shop_name: Some("Lab".into()),
                inspector_name: Some("Reza".into()),
                customer_name: None,
                advertised_spec: Some(AdvertisedSpec {
                    expected_model: Some("ThinkPad X1".into()),
                    expected_cpu: Some("i7-1365U".into()),
                    expected_ram_gb: Some(32),
                    expected_storage_gb: None,
                    expected_gpu: None,
                }),
            })
            .await?;

        assert_eq!(detail.mismatches.len(), 1);
        let bat = facade
            .run_diagnostic_module(Some(&detail.session.id), "battery_diagnostics", false)
            .await?;
        assert_eq!(bat.status, TestStatus::NotAvailable);
        let therm = facade
            .run_diagnostic_module(Some(&detail.session.id), "thermal_cooling_diagnostics", false)
            .await?;
        assert_eq!(therm.status, TestStatus::Pass);

        assert_eq!(facade.list_session_diagnostics(&detail.session.id)?.len(), 2);
        assert!(!facade.list_session_temperatures(&detail.session.id, 10)?.is_empty());
        Ok(())
    }
}
