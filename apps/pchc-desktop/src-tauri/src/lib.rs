use std::path::PathBuf;
use std::sync::Arc;

use pchc_app_core::{AppFacade, AppRuntimeInfo, LiveTelemetrySnapshot, logging::init_logging};
use pchc_core::{
    AdditionalHardwareItem, AdvertisedSpec, AppIdentity, AudioMicSampleResult, AudioTestMode,
    BenchmarkAndStressRecord, ConfidenceLevel, CreateSessionRequest, DiagnosticOutcome,
    EvidenceItem, FirmwareSecurityReport, GenerateReportRequest, GeneratedReportRecord,
    InspectionCategory, InspectionScoreSummary, InspectionSession, ModuleDescriptor,
    OsHealthReport, PeripheralGuide, PhysicalInspectionEntry, PortKind, RefurbishmentFinding,
    ScoringWeightsConfig, SessionDetail, SessionStatus, Severity, StressProgressSnapshot,
    StressRunConfig, SystemInventory, TemperatureSample, TestStatus, WorkflowStepDefinition,
};
use pchc_hal::{
    CameraDeviceDescriptor, DetailedDisplayInfo, InputHardwareCapabilities,
    LocalNetworkPingResult, MountedVolumeInfo, NetworkEnvironmentSnapshot, UsbPortTopologyEntry,
};
use pchc_platform_windows::WindowsDiscoveryHal;
use pchc_storage::SqliteStore;
use tauri::{Manager, State};
use tracing_appender::non_blocking::WorkerGuard;

struct DesktopState {
    facade: Arc<AppFacade>,
    _log_guard: WorkerGuard,
}

#[tauri::command]
async fn get_runtime_info(state: State<'_, DesktopState>) -> Result<AppRuntimeInfo, String> {
    Ok(state.facade.runtime_info().await)
}

#[tauri::command]
async fn update_product_name(
    state: State<'_, DesktopState>,
    new_name: String,
) -> Result<AppIdentity, String> {
    state
        .facade
        .update_product_name(new_name)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_workflow_steps(state: State<'_, DesktopState>) -> Vec<WorkflowStepDefinition> {
    state.facade.workflow_steps()
}

#[tauri::command]
fn get_phase3_modules(state: State<'_, DesktopState>) -> Vec<ModuleDescriptor> {
    state.facade.phase3_diagnostic_modules()
}

#[tauri::command]
async fn sample_live_telemetry(
    state: State<'_, DesktopState>,
) -> Result<LiveTelemetrySnapshot, String> {
    state
        .facade
        .sample_live_telemetry()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_diagnostic_module(
    state: State<'_, DesktopState>,
    session_id: Option<String>,
    module_id: String,
    use_elevated_smart: bool,
) -> Result<DiagnosticOutcome, String> {
    state
        .facade
        .run_diagnostic_module(session_id.as_deref(), &module_id, use_elevated_smart)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cancel_active_diagnostic(state: State<'_, DesktopState>) -> Result<bool, String> {
    Ok(state.facade.cancel_active_diagnostic().await)
}

#[tauri::command]
fn list_session_diagnostics(
    state: State<'_, DesktopState>,
    session_id: String,
) -> Result<Vec<DiagnosticOutcome>, String> {
    state
        .facade
        .list_session_diagnostics(&session_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_session_temperatures(
    state: State<'_, DesktopState>,
    session_id: String,
    limit: Option<usize>,
) -> Result<Vec<TemperatureSample>, String> {
    state
        .facade
        .list_session_temperatures(&session_id, limit.unwrap_or(50))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_port_guides(state: State<'_, DesktopState>) -> Vec<(PortKind, PeripheralGuide)> {
    state.facade.build_default_port_guides()
}

#[tauri::command]
async fn inspect_displays_detailed(
    state: State<'_, DesktopState>,
) -> Result<Vec<DetailedDisplayInfo>, String> {
    state
        .facade
        .inspect_displays_detailed()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn inspect_input_capabilities(
    state: State<'_, DesktopState>,
) -> Result<InputHardwareCapabilities, String> {
    state
        .facade
        .inspect_input_capabilities()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn enumerate_cameras(
    state: State<'_, DesktopState>,
) -> Result<Vec<CameraDeviceDescriptor>, String> {
    state
        .facade
        .enumerate_cameras()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn play_audio_test_signal(
    state: State<'_, DesktopState>,
    mode: AudioTestMode,
) -> Result<String, String> {
    state
        .facade
        .play_audio_test_signal(mode)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn record_and_analyze_mic(
    state: State<'_, DesktopState>,
    duration_ms: Option<u64>,
) -> Result<AudioMicSampleResult, String> {
    state
        .facade
        .record_and_analyze_mic(duration_ms.unwrap_or(2500))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn replay_last_mic_sample(state: State<'_, DesktopState>) -> Result<(), String> {
    state
        .facade
        .replay_last_mic_sample()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_mounted_volumes(
    state: State<'_, DesktopState>,
) -> Result<Vec<MountedVolumeInfo>, String> {
    state
        .facade
        .list_mounted_volumes()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn verify_removable_volume(
    state: State<'_, DesktopState>,
    root_path: String,
) -> Result<String, String> {
    state
        .facade
        .verify_removable_volume(&root_path)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_usb_ports(
    state: State<'_, DesktopState>,
) -> Result<Vec<UsbPortTopologyEntry>, String> {
    state
        .facade
        .list_usb_ports()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn inspect_network_and_bluetooth(
    state: State<'_, DesktopState>,
) -> Result<NetworkEnvironmentSnapshot, String> {
    state
        .facade
        .inspect_network_and_bluetooth()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn ping_local_gateway(
    state: State<'_, DesktopState>,
    target_ip: String,
) -> Result<LocalNetworkPingResult, String> {
    state
        .facade
        .ping_local_gateway(&target_ip)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn probe_internet_reachability(
    state: State<'_, DesktopState>,
) -> Result<LocalNetworkPingResult, String> {
    state
        .facade
        .probe_internet_reachability()
        .await
        .map_err(|e| e.to_string())
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
fn record_interactive_outcome(
    state: State<'_, DesktopState>,
    session_id: Option<String>,
    module_id: String,
    category: InspectionCategory,
    target_key: String,
    status: TestStatus,
    severity: Severity,
    confidence: ConfidenceLevel,
    summary: String,
    details: serde_json::Value,
    limitations: Vec<String>,
) -> Result<DiagnosticOutcome, String> {
    state
        .facade
        .record_interactive_outcome(
            session_id.as_deref(),
            &module_id,
            category,
            &target_key,
            status,
            severity,
            confidence,
            summary,
            details,
            limitations,
        )
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_stress_progress(state: State<'_, DesktopState>) -> Result<StressProgressSnapshot, String> {
    Ok(state.facade.get_stress_progress().await)
}

#[tauri::command]
async fn set_stress_paused(state: State<'_, DesktopState>, paused: bool) -> Result<(), String> {
    state.facade.set_stress_paused(paused).await;
    Ok(())
}

#[tauri::command]
async fn stop_stress_test(state: State<'_, DesktopState>) -> Result<bool, String> {
    Ok(state.facade.stop_stress_test().await)
}

#[tauri::command]
async fn run_stress_or_benchmark(
    state: State<'_, DesktopState>,
    session_id: Option<String>,
    config: StressRunConfig,
) -> Result<BenchmarkAndStressRecord, String> {
    state
        .facade
        .run_stress_or_benchmark(session_id.as_deref(), config)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_benchmarks_and_stress(
    state: State<'_, DesktopState>,
    session_id: String,
) -> Result<Vec<BenchmarkAndStressRecord>, String> {
    state
        .facade
        .list_benchmarks_and_stress(&session_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn inspect_firmware_and_security(
    state: State<'_, DesktopState>,
) -> Result<FirmwareSecurityReport, String> {
    state
        .facade
        .inspect_firmware_and_security()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn inspect_windows_os_and_logs(
    state: State<'_, DesktopState>,
) -> Result<OsHealthReport, String> {
    state
        .facade
        .inspect_windows_os_and_logs()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn inspect_additional_hardware(
    state: State<'_, DesktopState>,
) -> Result<Vec<AdditionalHardwareItem>, String> {
    state
        .facade
        .inspect_additional_hardware()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_physical_inspection_items(
    state: State<'_, DesktopState>,
    session_id: Option<String>,
) -> Result<Vec<PhysicalInspectionEntry>, String> {
    state
        .facade
        .get_physical_inspection_items(session_id.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn save_physical_inspection_item(
    state: State<'_, DesktopState>,
    session_id: String,
    entry: PhysicalInspectionEntry,
) -> Result<Vec<PhysicalInspectionEntry>, String> {
    state
        .facade
        .save_physical_inspection_item(&session_id, entry)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn attach_photo_evidence(
    state: State<'_, DesktopState>,
    session_id: String,
    item_key: String,
    filename: String,
    bytes: Vec<u8>,
) -> Result<EvidenceItem, String> {
    state
        .facade
        .attach_photo_evidence_from_base64(&session_id, &item_key, &filename, &bytes)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_session_evidence(
    state: State<'_, DesktopState>,
    session_id: String,
) -> Result<Vec<EvidenceItem>, String> {
    state
        .facade
        .list_session_evidence(&session_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn add_repair_documentation_note(
    state: State<'_, DesktopState>,
    session_id: String,
    note: String,
) -> Result<Vec<String>, String> {
    state
        .facade
        .add_repair_documentation_note(&session_id, &note)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_repair_documentation_notes(
    state: State<'_, DesktopState>,
    session_id: String,
) -> Result<Vec<String>, String> {
    state
        .facade
        .list_repair_documentation_notes(&session_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn assess_refurbishment_history(
    state: State<'_, DesktopState>,
    session_id: Option<String>,
) -> Result<Vec<RefurbishmentFinding>, String> {
    state
        .facade
        .assess_refurbishment_history(session_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_scoring_weights(state: State<'_, DesktopState>) -> Result<ScoringWeightsConfig, String> {
    Ok(state.facade.get_scoring_weights().await)
}

#[tauri::command]
async fn update_scoring_weights(
    state: State<'_, DesktopState>,
    weights: ScoringWeightsConfig,
) -> Result<ScoringWeightsConfig, String> {
    state
        .facade
        .update_scoring_weights(weights)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn compute_session_scores(
    state: State<'_, DesktopState>,
    session_id: Option<String>,
) -> Result<InspectionScoreSummary, String> {
    state
        .facade
        .compute_session_scores(session_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn generate_session_report(
    state: State<'_, DesktopState>,
    session_id: String,
    request: GenerateReportRequest,
) -> Result<GeneratedReportRecord, String> {
    state
        .facade
        .generate_session_report(&session_id, request)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_session_reports(
    state: State<'_, DesktopState>,
    session_id: String,
) -> Result<Vec<GeneratedReportRecord>, String> {
    state
        .facade
        .list_session_reports(&session_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_hardware_discovery(
    state: State<'_, DesktopState>,
) -> Result<SystemInventory, String> {
    state
        .facade
        .run_hardware_discovery()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_latest_inventory(
    state: State<'_, DesktopState>,
) -> Result<Option<SystemInventory>, String> {
    Ok(state.facade.get_latest_inventory().await)
}

#[tauri::command]
async fn start_new_session(
    state: State<'_, DesktopState>,
    request: CreateSessionRequest,
) -> Result<SessionDetail, String> {
    state
        .facade
        .start_new_session(request)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_sessions(state: State<'_, DesktopState>) -> Result<Vec<InspectionSession>, String> {
    state.facade.list_sessions().map_err(|e| e.to_string())
}

#[tauri::command]
async fn open_session(
    state: State<'_, DesktopState>,
    session_id: String,
) -> Result<SessionDetail, String> {
    state
        .facade
        .open_session(&session_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_active_session(
    state: State<'_, DesktopState>,
) -> Result<Option<SessionDetail>, String> {
    state
        .facade
        .active_session()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn update_session_progress(
    state: State<'_, DesktopState>,
    session_id: String,
    current_step: u8,
    status: SessionStatus,
    summary_notes: Option<String>,
) -> Result<SessionDetail, String> {
    state
        .facade
        .update_session_progress(&session_id, current_step, status, summary_notes.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn compare_advertised_spec(
    state: State<'_, DesktopState>,
    session_id: String,
    advertised: AdvertisedSpec,
) -> Result<SessionDetail, String> {
    state
        .facade
        .compare_session_against_advertised(&session_id, &advertised)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn export_session_bundle(
    state: State<'_, DesktopState>,
    session_id: String,
    filename: Option<String>,
) -> Result<String, String> {
    let runtime = state.facade.runtime_info().await;
    let export_dir = PathBuf::from(runtime.data_dir).join("exports");
    let fname = filename.unwrap_or_else(|| format!("session_{session_id}.pchc.json"));
    let dest = export_dir.join(fname);
    state
        .facade
        .export_session_to_file(&session_id, &dest)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn backup_database(state: State<'_, DesktopState>) -> Result<String, String> {
    let runtime = state.facade.runtime_info().await;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dest = PathBuf::from(runtime.data_dir)
        .join("backups")
        .join(format!("pchc_backup_{stamp}.sqlite3"));
    state
        .facade
        .backup_database(&dest)
        .map_err(|e| e.to_string())
}

#[allow(clippy::expect_used)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_local_data_dir()
                .unwrap_or_else(|_| PathBuf::from("./pchc_data"));
            let logs_dir = app_data_dir.join("logs");
            let db_path = app_data_dir.join("pchc.sqlite3");

            let log_guard = init_logging(&logs_dir)?;
            let store = SqliteStore::open(&db_path)?;
            let hal = Arc::new(WindowsDiscoveryHal::new());
            let facade = Arc::new(AppFacade::initialize(
                hal.clone(),
                hal.clone(),
                hal.clone(),
                hal,
                store,
                app_data_dir,
                logs_dir,
            )?);

            app.manage(DesktopState {
                facade,
                _log_guard: log_guard,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_runtime_info,
            update_product_name,
            get_workflow_steps,
            get_phase3_modules,
            sample_live_telemetry,
            run_diagnostic_module,
            cancel_active_diagnostic,
            list_session_diagnostics,
            list_session_temperatures,
            get_port_guides,
            inspect_displays_detailed,
            inspect_input_capabilities,
            enumerate_cameras,
            play_audio_test_signal,
            record_and_analyze_mic,
            replay_last_mic_sample,
            list_mounted_volumes,
            verify_removable_volume,
            list_usb_ports,
            inspect_network_and_bluetooth,
            ping_local_gateway,
            probe_internet_reachability,
            record_interactive_outcome,
            get_stress_progress,
            set_stress_paused,
            stop_stress_test,
            run_stress_or_benchmark,
            list_benchmarks_and_stress,
            inspect_firmware_and_security,
            inspect_windows_os_and_logs,
            inspect_additional_hardware,
            get_physical_inspection_items,
            save_physical_inspection_item,
            attach_photo_evidence,
            list_session_evidence,
            add_repair_documentation_note,
            list_repair_documentation_notes,
            assess_refurbishment_history,
            get_scoring_weights,
            update_scoring_weights,
            compute_session_scores,
            generate_session_report,
            list_session_reports,
            run_hardware_discovery,
            get_latest_inventory,
            start_new_session,
            list_sessions,
            open_session,
            get_active_session,
            update_session_progress,
            compare_advertised_spec,
            export_session_bundle,
            backup_database,
        ])
        .run(tauri::generate_context!())
        .expect("failed to launch Tauri desktop application");
}
