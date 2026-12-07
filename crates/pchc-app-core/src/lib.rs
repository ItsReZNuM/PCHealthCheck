//! UI-agnostic Application Core: Session Management, Workflow Engine,
//! Diagnostic Execution Coordination, Logging, and Facade Commands.

pub mod logging;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use pchc_core::{
    AdditionalHardwareItem, AdvertisedSpec, AppIdentity, AudioMicSampleResult, AudioTestMode,
    BenchmarkAndStressRecord, ConfidenceLevel, CreateSessionRequest, DiagnosticOutcome,
    EvidenceItem, ExportedSessionBundle, FirmwareSecurityReport, GenerateReportRequest,
    GeneratedReportRecord, InspectionCategory, InspectionScoreSummary, InspectionSession,
    ModuleDescriptor, OsHealthReport, PeripheralGuide, PhysicalConditionSeverity,
    PhysicalInspectionEntry, PortKind, RefurbishmentFinding, ScoringWeightsConfig, SessionDetail,
    SessionStatus, Severity, SpecMismatch, StressProgressSnapshot, StressRunConfig,
    SystemInventory, TemperatureSample, TestStatus, WorkflowStepDefinition, build_peripheral_guide,
    canonical_workflow_steps, compare_advertised_spec, default_physical_inspection_catalog,
};
use pchc_diagnostics::{
    DiagError, battery, cpu, gpu, phase3_module_descriptors, ram, refurbishment, storage, thermal,
};
use pchc_hal::{
    BatteryLiveSnapshot, CameraDeviceDescriptor, CpuTelemetrySnapshot, DetailedDisplayInfo,
    GpuTelemetrySnapshot, HalError, HardwareDiscoveryHal, InputHardwareCapabilities,
    InteractivePeripheralHal, LocalNetworkPingResult, MountedVolumeInfo,
    NetworkEnvironmentSnapshot, PlatformTelemetryHal, SystemAuditHal, UsbPortTopologyEntry,
};
use pchc_report::{ReportBundle, ReportError, generate_report_to_dir};
use pchc_scoring::{ScoringInput, compute_scores};
use pchc_storage::{SqliteStore, StorageError};
use pchc_stress::{StressEngine, StressError};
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

    #[error("stress engine error: {0}")]
    Stress(#[from] StressError),

    #[error("report error: {0}")]
    Report(#[from] ReportError),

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
    audit_hal: Arc<dyn SystemAuditHal>,
    stress_engine: Arc<StressEngine>,
    store: SqliteStore,
    data_dir: PathBuf,
    logs_dir: PathBuf,
    recovered_count: usize,
    latest_inventory: RwLock<Option<SystemInventory>>,
    active_session_id: RwLock<Option<String>>,
    active_cancel: RwLock<Option<CancellationToken>>,
    scoring_weights: RwLock<ScoringWeightsConfig>,
}

impl AppFacade {
    pub fn initialize(
        hal: Arc<dyn HardwareDiscoveryHal>,
        telemetry_hal: Arc<dyn PlatformTelemetryHal>,
        interactive_hal: Arc<dyn InteractivePeripheralHal>,
        audit_hal: Arc<dyn SystemAuditHal>,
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
            audit_hal,
            stress_engine: Arc::new(StressEngine::new()),
            store,
            data_dir,
            logs_dir,
            recovered_count,
            latest_inventory: RwLock::new(None),
            active_session_id: RwLock::new(None),
            active_cancel: RwLock::new(None),
            scoring_weights: RwLock::new(ScoringWeightsConfig::default()),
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

    // --- Phase 5: Stress, Benchmarking, Firmware/OS Audits, Physical & Refurbishment ---

    pub async fn get_stress_progress(&self) -> StressProgressSnapshot {
        self.stress_engine.get_progress().await
    }

    pub async fn set_stress_paused(&self, paused: bool) {
        self.stress_engine.set_paused(paused).await;
    }

    pub async fn stop_stress_test(&self) -> bool {
        self.stress_engine.stop_active().await
    }

    pub async fn run_stress_or_benchmark(
        &self,
        session_id: Option<&str>,
        config: StressRunConfig,
    ) -> AppResult<BenchmarkAndStressRecord> {
        let (record, samples) = self
            .stress_engine
            .run_stress_or_benchmark(self.telemetry_hal.as_ref(), config)
            .await?;
        if let Some(sid) = session_id {
            self.store.save_benchmark_or_stress(sid, &record)?;
            self.store.save_temperature_samples(sid, &samples)?;
        }
        Ok(record)
    }

    pub fn list_benchmarks_and_stress(
        &self,
        session_id: &str,
    ) -> AppResult<Vec<BenchmarkAndStressRecord>> {
        Ok(self.store.list_benchmark_and_stress(session_id)?)
    }

    pub async fn inspect_firmware_and_security(&self) -> AppResult<FirmwareSecurityReport> {
        let inv = self.get_latest_inventory().await;
        Ok(self.audit_hal.inspect_firmware_and_security(inv.as_ref()).await?)
    }

    pub async fn inspect_windows_os_and_logs(&self) -> AppResult<OsHealthReport> {
        let inv = self.get_latest_inventory().await;
        Ok(self.audit_hal.inspect_windows_os_and_logs(inv.as_ref()).await?)
    }

    pub async fn inspect_additional_hardware(&self) -> AppResult<Vec<AdditionalHardwareItem>> {
        let inv = self.get_latest_inventory().await;
        Ok(self.audit_hal.inspect_additional_hardware(inv.as_ref()).await?)
    }

    pub fn get_physical_inspection_items(
        &self,
        session_id: Option<&str>,
    ) -> AppResult<Vec<PhysicalInspectionEntry>> {
        let saved = match session_id {
            Some(sid) => self.store.list_physical_inspections(sid)?,
            None => Vec::new(),
        };
        let mut out = Vec::new();
        for (key, label) in default_physical_inspection_catalog() {
            if let Some(existing) = saved.iter().find(|s| s.item_key == key) {
                out.push(existing.clone());
            } else {
                out.push(PhysicalInspectionEntry {
                    item_key: key.to_string(),
                    label: label.to_string(),
                    severity: PhysicalConditionSeverity::None,
                    notes: String::new(),
                    evidence_ids: Vec::new(),
                    updated_at: chrono::Utc::now(),
                });
            }
        }
        Ok(out)
    }

    pub fn save_physical_inspection_item(
        &self,
        session_id: &str,
        entry: PhysicalInspectionEntry,
    ) -> AppResult<Vec<PhysicalInspectionEntry>> {
        self.store.upsert_physical_inspection(session_id, &entry)?;
        self.get_physical_inspection_items(Some(session_id))
    }

    /// Copies a user-selected photo into the local session evidence vault with SHA-256 hash.
    pub fn attach_photo_evidence_from_base64(
        &self,
        session_id: &str,
        item_key: &str,
        filename: &str,
        bytes: &[u8],
    ) -> AppResult<EvidenceItem> {
        if bytes.is_empty() {
            return Err(AppError::Validation("Empty photo attachment".to_string()));
        }
        let vault_dir = self.data_dir.join("evidence").join(session_id);
        std::fs::create_dir_all(&vault_dir)?;
        let safe_name = filename
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' { c } else { '_' })
            .collect::<String>();
        let ev_id = uuid::Uuid::new_v4().to_string();
        let dest = vault_dir.join(format!("{}_{}", &ev_id[..8], safe_name));
        std::fs::write(&dest, bytes)?;

        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let sha256: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();

        let item = EvidenceItem {
            id: ev_id,
            session_id: session_id.to_string(),
            related_result_id: Some(item_key.to_string()),
            kind: "PhysicalPhoto".to_string(),
            file_path: dest.display().to_string(),
            sha256,
            user_consented: true,
            created_at: chrono::Utc::now(),
        };
        self.store.save_evidence_item(&item)?;
        Ok(item)
    }

    pub fn list_session_evidence(&self, session_id: &str) -> AppResult<Vec<EvidenceItem>> {
        Ok(self.store.list_evidence_items(session_id)?)
    }

    pub fn add_repair_documentation_note(
        &self,
        session_id: &str,
        note: &str,
    ) -> AppResult<Vec<String>> {
        let trimmed = note.trim();
        if trimmed.is_empty() {
            return Err(AppError::Validation("Note cannot be empty".to_string()));
        }
        self.store.add_user_note(session_id, "repair_doc", trimmed)?;
        Ok(self.store.list_user_notes(session_id, "repair_doc")?)
    }

    pub fn list_repair_documentation_notes(&self, session_id: &str) -> AppResult<Vec<String>> {
        Ok(self.store.list_user_notes(session_id, "repair_doc")?)
    }

    pub async fn assess_refurbishment_history(
        &self,
        session_id: Option<&str>,
    ) -> AppResult<Vec<RefurbishmentFinding>> {
        let inv = self.get_latest_inventory().await;
        let (mismatches, diags, physical, notes) = match session_id {
            Some(sid) => {
                let detail = self.store.get_session_detail(sid)?;
                (
                    detail.mismatches,
                    self.store.list_diagnostic_results(sid)?,
                    self.store.list_physical_inspections(sid)?,
                    self.store.list_user_notes(sid, "repair_doc")?,
                )
            }
            None => (Vec::new(), Vec::new(), Vec::new(), Vec::new()),
        };
        let os_health = self
            .audit_hal
            .inspect_windows_os_and_logs(inv.as_ref())
            .await
            .ok();
        Ok(refurbishment::assess_refurbishment_history(
            refurbishment::RefurbishmentInput {
                inventory: inv.as_ref(),
                mismatches: &mismatches,
                diagnostics: &diags,
                physical_items: &physical,
                os_health: os_health.as_ref(),
                repair_documentation_notes: &notes,
            },
        ))
    }

    // --- Phase 6: Scoring Engine & Report Generation ---

    pub async fn get_scoring_weights(&self) -> ScoringWeightsConfig {
        self.scoring_weights.read().await.clone()
    }

    pub async fn update_scoring_weights(
        &self,
        weights: ScoringWeightsConfig,
    ) -> AppResult<ScoringWeightsConfig> {
        let sum: u16 = InspectionCategory::ALL
            .iter()
            .map(|c| u16::from(weights.weight_for(*c)))
            .sum();
        if sum == 0 {
            return Err(AppError::Validation(
                "At least one category weight must be greater than 0".to_string(),
            ));
        }
        *self.scoring_weights.write().await = weights.clone();
        Ok(weights)
    }

    pub async fn compute_session_scores(
        &self,
        session_id: Option<&str>,
    ) -> AppResult<InspectionScoreSummary> {
        let inv = self.get_latest_inventory().await;
        let (diags, physical) = match session_id {
            Some(sid) => (
                self.store.list_diagnostic_results(sid)?,
                self.store.list_physical_inspections(sid)?,
            ),
            None => (Vec::new(), Vec::new()),
        };
        let fw = self
            .audit_hal
            .inspect_firmware_and_security(inv.as_ref())
            .await
            .ok();
        let os = self
            .audit_hal
            .inspect_windows_os_and_logs(inv.as_ref())
            .await
            .ok();
        let weights = self.scoring_weights.read().await.clone();

        Ok(compute_scores(&ScoringInput {
            inventory: inv.as_ref(),
            diagnostics: &diags,
            physical_items: &physical,
            firmware_report: fw.as_ref(),
            os_report: os.as_ref(),
            weights: &weights,
            expected_total_checks: 14,
        }))
    }

    pub async fn generate_session_report(
        &self,
        session_id: &str,
        request: GenerateReportRequest,
    ) -> AppResult<GeneratedReportRecord> {
        let detail = self.store.get_session_detail(session_id)?;
        let inv = detail.inventory.or(self.get_latest_inventory().await);
        let diags = self.store.list_diagnostic_results(session_id)?;
        let benchmarks = self.store.list_benchmark_and_stress(session_id)?;
        let physical = self.store.list_physical_inspections(session_id)?;
        let evidence = self.store.list_evidence_items(session_id)?;
        let notes = self.store.list_user_notes(session_id, "repair_doc")?;
        let fw = self
            .audit_hal
            .inspect_firmware_and_security(inv.as_ref())
            .await
            .ok();
        let os = self
            .audit_hal
            .inspect_windows_os_and_logs(inv.as_ref())
            .await
            .ok();
        let weights = self.scoring_weights.read().await.clone();

        let scores = compute_scores(&ScoringInput {
            inventory: inv.as_ref(),
            diagnostics: &diags,
            physical_items: &physical,
            firmware_report: fw.as_ref(),
            os_report: os.as_ref(),
            weights: &weights,
            expected_total_checks: 14,
        });

        let refurb = refurbishment::assess_refurbishment_history(
            refurbishment::RefurbishmentInput {
                inventory: inv.as_ref(),
                mismatches: &detail.mismatches,
                diagnostics: &diags,
                physical_items: &physical,
                os_health: os.as_ref(),
                repair_documentation_notes: &notes,
            },
        );

        let identity = self.identity.read().await.clone();
        let bundle = ReportBundle {
            identity,
            generated_at: chrono::Utc::now(),
            session: detail.session,
            request,
            inventory: inv,
            mismatches: detail.mismatches,
            firmware: fw,
            os_health: os,
            diagnostics: diags,
            benchmarks,
            physical_items: physical,
            refurbishment: refurb,
            evidence,
            scores: scores.clone(),
        };

        let reports_dir = self.data_dir.join("reports");
        let rec = generate_report_to_dir(bundle, &reports_dir)?;
        self.store.save_report_record(&rec, &scores)?;
        Ok(rec)
    }

    pub fn list_session_reports(&self, session_id: &str) -> AppResult<Vec<GeneratedReportRecord>> {
        Ok(self.store.list_reports(session_id)?)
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

    #[async_trait]
    impl SystemAuditHal for MockTestHal {
        async fn inspect_firmware_and_security(
            &self,
            _inventory: Option<&SystemInventory>,
        ) -> Result<FirmwareSecurityReport, HalError> {
            Ok(FirmwareSecurityReport {
                firmware_mode: "Uefi".into(),
                bios_vendor: Some("LENOVO".into()),
                bios_version: Some("1.0".into()),
                secure_boot_enabled: Some(true),
                tpm_present: Some(true),
                tpm_enabled: Some(true),
                tpm_spec_version: Some("2.0".into()),
                virtualization_firmware_enabled: Some(true),
                driver_signature_enforced: Some(true),
                bitlocker_status: None,
                defender_realtime_enabled: Some(true),
                firewall_profiles_enabled: vec!["Public".into()],
                windows_activation: Some("Licensed".into()),
                pnp_error_count: 0,
                read_only_verified: true,
                notes: vec![],
            })
        }
        async fn inspect_windows_os_and_logs(
            &self,
            _inventory: Option<&SystemInventory>,
        ) -> Result<OsHealthReport, HalError> {
            Ok(OsHealthReport {
                os_name: "Windows 11".into(),
                os_version: "11".into(),
                os_build: Some("26100".into()),
                activation_status: Some("Licensed".into()),
                missing_or_problem_drivers: vec![],
                unknown_devices_count: 0,
                installed_hotfixes_count: Some(5),
                latest_hotfix_date: None,
                pending_reboot_for_update: Some(false),
                critical_events_30d: 0,
                unexpected_shutdowns_41_30d: 0,
                bsod_events_1001_30d: 0,
                minidump_files_count: 0,
                whea_hardware_errors_30d: 0,
                disk_fs_errors_30d: 0,
                system_drive_free_gb: Some(120.0),
                system_drive_total_gb: Some(500.0),
                startup_entries_count: 2,
                software_vs_hardware_summary: "Healthy".into(),
                notes: vec![],
            })
        }
        async fn inspect_additional_hardware(
            &self,
            _inventory: Option<&SystemInventory>,
        ) -> Result<Vec<AdditionalHardwareItem>, HalError> {
            Ok(vec![])
        }
    }

    #[tokio::test]
    async fn facade_persists_session_and_diagnostics() -> AppResult<()> {
        let store = SqliteStore::open_in_memory()?;
        let mock = Arc::new(MockTestHal);
        let facade = AppFacade::initialize(
            mock.clone(),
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
