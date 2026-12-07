use std::path::PathBuf;
use std::sync::Arc;

use pchc_app_core::{AppFacade, AppRuntimeInfo, LiveTelemetrySnapshot, logging::init_logging};
use pchc_core::{
    AdvertisedSpec, AppIdentity, CreateSessionRequest, DiagnosticOutcome, InspectionSession,
    ModuleDescriptor, SessionDetail, SessionStatus, SystemInventory, TemperatureSample,
    WorkflowStepDefinition,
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
