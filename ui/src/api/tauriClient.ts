import { invoke } from "@tauri-apps/api/core";
import type {
  AdditionalHardwareItem,
  AdvertisedSpec,
  AppIdentity,
  AppRuntimeInfo,
  AudioMicSampleResult,
  AudioTestMode,
  BenchmarkAndStressRecord,
  CameraDeviceDescriptor,
  CreateSessionRequest,
  DetailedDisplayInfo,
  DiagnosticOutcome,
  EvidenceItem,
  FirmwareSecurityReport,
  GeneratedReportRecord,
  GenerateReportRequest,
  InputHardwareCapabilities,
  InspectionScoreSummary,
  InspectionSession,
  LiveTelemetrySnapshot,
  LocalNetworkPingResult,
  ModuleDescriptor,
  MountedVolumeInfo,
  NetworkEnvironmentSnapshot,
  OsHealthReport,
  PeripheralGuide,
  PhysicalInspectionEntry,
  PortKind,
  RefurbishmentFinding,
  ScoringWeightsConfig,
  SessionDetail,
  SessionStatus,
  StressProgressSnapshot,
  StressRunConfig,
  SystemInventory,
  TemperatureSample,
  TestStatus,
  UsbPortTopologyEntry,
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
  getPortGuides: () => invoke<Array<[PortKind, PeripheralGuide]>>("get_port_guides"),
  inspectDisplaysDetailed: () => invoke<DetailedDisplayInfo[]>("inspect_displays_detailed"),
  inspectInputCapabilities: () =>
    invoke<InputHardwareCapabilities>("inspect_input_capabilities"),
  enumerateCameras: () => invoke<CameraDeviceDescriptor[]>("enumerate_cameras"),
  playAudioTestSignal: (mode: AudioTestMode) =>
    invoke<string>("play_audio_test_signal", { mode }),
  recordAndAnalyzeMic: (durationMs = 2500) =>
    invoke<AudioMicSampleResult>("record_and_analyze_mic", { durationMs }),
  replayLastMicSample: () => invoke<void>("replay_last_mic_sample"),
  listMountedVolumes: () => invoke<MountedVolumeInfo[]>("list_mounted_volumes"),
  verifyRemovableVolume: (rootPath: string) =>
    invoke<string>("verify_removable_volume", { rootPath }),
  listUsbPorts: () => invoke<UsbPortTopologyEntry[]>("list_usb_ports"),
  inspectNetworkAndBluetooth: () =>
    invoke<NetworkEnvironmentSnapshot>("inspect_network_and_bluetooth"),
  pingLocalGateway: (targetIp: string) =>
    invoke<LocalNetworkPingResult>("ping_local_gateway", { targetIp }),
  probeInternetReachability: () =>
    invoke<LocalNetworkPingResult>("probe_internet_reachability"),
  recordInteractiveOutcome: (payload: {
    sessionId: string | null;
    moduleId: string;
    category: string;
    targetKey: string;
    status: TestStatus;
    severity: "INFO" | "LOW" | "MEDIUM" | "HIGH" | "CRITICAL";
    confidence: "LOW" | "MEDIUM" | "HIGH" | "DEFINITIVE";
    summary: string;
    details: Record<string, unknown>;
    limitations: string[];
  }) => invoke<DiagnosticOutcome>("record_interactive_outcome", payload),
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
  getStressProgress: () => invoke<StressProgressSnapshot>("get_stress_progress"),
  setStressPaused: (paused: boolean) => invoke<void>("set_stress_paused", { paused }),
  stopStressTest: () => invoke<boolean>("stop_stress_test"),
  runStressOrBenchmark: (sessionId: string | null, config: StressRunConfig) =>
    invoke<BenchmarkAndStressRecord>("run_stress_or_benchmark", { sessionId, config }),
  listBenchmarksAndStress: (sessionId: string) =>
    invoke<BenchmarkAndStressRecord[]>("list_benchmarks_and_stress", { sessionId }),
  inspectFirmwareAndSecurity: () =>
    invoke<FirmwareSecurityReport>("inspect_firmware_and_security"),
  inspectWindowsOsAndLogs: () => invoke<OsHealthReport>("inspect_windows_os_and_logs"),
  inspectAdditionalHardware: () =>
    invoke<AdditionalHardwareItem[]>("inspect_additional_hardware"),
  getPhysicalInspectionItems: (sessionId: string | null) =>
    invoke<PhysicalInspectionEntry[]>("get_physical_inspection_items", { sessionId }),
  savePhysicalInspectionItem: (sessionId: string, entry: PhysicalInspectionEntry) =>
    invoke<PhysicalInspectionEntry[]>("save_physical_inspection_item", { sessionId, entry }),
  attachPhotoEvidence: (
    sessionId: string,
    itemKey: string,
    filename: string,
    bytes: number[]
  ) =>
    invoke<EvidenceItem>("attach_photo_evidence", {
      sessionId,
      itemKey,
      filename,
      bytes,
    }),
  listSessionEvidence: (sessionId: string) =>
    invoke<EvidenceItem[]>("list_session_evidence", { sessionId }),
  addRepairDocumentationNote: (sessionId: string, note: string) =>
    invoke<string[]>("add_repair_documentation_note", { sessionId, note }),
  listRepairDocumentationNotes: (sessionId: string) =>
    invoke<string[]>("list_repair_documentation_notes", { sessionId }),
  assessRefurbishmentHistory: (sessionId: string | null) =>
    invoke<RefurbishmentFinding[]>("assess_refurbishment_history", { sessionId }),
  getScoringWeights: () => invoke<ScoringWeightsConfig>("get_scoring_weights"),
  updateScoringWeights: (weights: ScoringWeightsConfig) =>
    invoke<ScoringWeightsConfig>("update_scoring_weights", { weights }),
  computeSessionScores: (sessionId: string | null) =>
    invoke<InspectionScoreSummary>("compute_session_scores", { sessionId }),
  generateSessionReport: (sessionId: string, request: GenerateReportRequest) =>
    invoke<GeneratedReportRecord>("generate_session_report", { sessionId, request }),
  listSessionReports: (sessionId: string) =>
    invoke<GeneratedReportRecord[]>("list_session_reports", { sessionId }),
};
