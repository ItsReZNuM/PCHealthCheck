import { invoke } from "@tauri-apps/api/core";
import type {
  AdvertisedSpec,
  AppIdentity,
  AppRuntimeInfo,
  CreateSessionRequest,
  DiagnosticOutcome,
  InspectionSession,
  LiveTelemetrySnapshot,
  ModuleDescriptor,
  SessionDetail,
  SessionStatus,
  SystemInventory,
  TemperatureSample,
  WorkflowStepDefinition,
} from "../types/domain";

export const api = {
  getRuntimeInfo: () => invoke<AppRuntimeInfo>("get_runtime_info"),
  updateProductName: (newName: string) =>
    invoke<AppIdentity>("update_product_name", { newName }),
  getWorkflowSteps: () => invoke<WorkflowStepDefinition[]>("get_workflow_steps"),
  getPhase3Modules: () => invoke<ModuleDescriptor[]>("get_phase3_modules"),
  sampleLiveTelemetry: () => invoke<LiveTelemetrySnapshot>("sample_live_telemetry"),
  runDiagnosticModule: (
    sessionId: string | null,
    moduleId: string,
    useElevatedSmart = false
  ) =>
    invoke<DiagnosticOutcome>("run_diagnostic_module", {
      sessionId,
      moduleId,
      useElevatedSmart,
    }),
  cancelActiveDiagnostic: () => invoke<boolean>("cancel_active_diagnostic"),
  listSessionDiagnostics: (sessionId: string) =>
    invoke<DiagnosticOutcome[]>("list_session_diagnostics", { sessionId }),
  listSessionTemperatures: (sessionId: string, limit = 50) =>
    invoke<TemperatureSample[]>("list_session_temperatures", { sessionId, limit }),
  runHardwareDiscovery: () => invoke<SystemInventory>("run_hardware_discovery"),
  getLatestInventory: () => invoke<SystemInventory | null>("get_latest_inventory"),
  startNewSession: (request: CreateSessionRequest) =>
    invoke<SessionDetail>("start_new_session", { request }),
  listSessions: () => invoke<InspectionSession[]>("list_sessions"),
  openSession: (sessionId: string) =>
    invoke<SessionDetail>("open_session", { sessionId }),
  getActiveSession: () => invoke<SessionDetail | null>("get_active_session"),
  updateSessionProgress: (
    sessionId: string,
    currentStep: number,
    status: SessionStatus,
    summaryNotes: string | null
  ) =>
    invoke<SessionDetail>("update_session_progress", {
      sessionId,
      currentStep,
      status,
      summaryNotes,
    }),
  compareAdvertisedSpec: (sessionId: string, advertised: AdvertisedSpec) =>
    invoke<SessionDetail>("compare_advertised_spec", { sessionId, advertised }),
  exportSessionBundle: (sessionId: string, filename?: string) =>
    invoke<string>("export_session_bundle", { sessionId, filename: filename ?? null }),
  backupDatabase: () => invoke<string>("backup_database"),
};
