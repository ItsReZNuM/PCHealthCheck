export type TestStatus =
  | "PASS"
  | "FAIL"
  | "WARNING"
  | "SKIPPED"
  | "NOT_TESTED"
  | "NOT_AVAILABLE"
  | "USER_VERIFICATION_REQUIRED"
  | "NOT_SUPPORTED";

export type SessionStatus = "IN_PROGRESS" | "COMPLETED" | "INTERRUPTED" | "ARCHIVED";

export type InspectionProfile =
  | "QUICK_CHECK"
  | "STANDARD_INSPECTION"
  | "FULL_DIAGNOSTIC"
  | "EXTENDED_STRESS_TEST"
  | "CUSTOM_TEST";

export interface AppIdentity {
  product_name: string;
  short_name: string;
  version: string;
  is_provisional_name: boolean;
  edition: string;
}

export interface AppRuntimeInfo {
  identity: AppIdentity;
  backend_name: string;
  is_bootable_env: boolean;
  data_dir: string;
  logs_dir: string;
  db_path: string;
  recovered_interrupted_sessions: number;
}

export interface WorkflowStepDefinition {
  step_number: number;
  id: string;
  title: string;
  description: string;
  limitations: string;
  implemented_phase: number;
}

export interface SystemInventory {
  captured_at: string;
  platform: {
    os_name: string;
    os_version: string;
    os_build: string | null;
    architecture: string;
    hostname: string | null;
    is_elevated: boolean;
    os_activation_status: string | null;
  };
  system: {
    manufacturer: string | null;
    model: string | null;
    serial_number: string | null;
    sku: string | null;
    uuid: string | null;
    chassis_type: string | null;
    sources: string[];
  };
  motherboard: {
    manufacturer: string | null;
    product: string | null;
    version: string | null;
    serial_number: string | null;
  };
  bios: {
    vendor: string | null;
    version: string | null;
    release_date: string | null;
    firmware_mode: "UEFI" | "LEGACY_BIOS" | "UNKNOWN";
  };
  cpu: {
    vendor: string | null;
    brand: string | null;
    family: number | null;
    model: number | null;
    stepping: number | null;
    physical_cores: number | null;
    logical_threads: number | null;
    base_clock_mhz: number | null;
    max_clock_mhz: number | null;
    l1_cache_kb: number | null;
    l2_cache_kb: number | null;
    l3_cache_kb: number | null;
    virtualization_supported: boolean | null;
    virtualization_enabled_in_firmware: boolean | null;
    isa_features: string[];
  };
  gpus: Array<{
    name: string;
    vendor: string;
    kind: "INTEGRATED" | "DISCRETE" | "SOFTWARE_OR_VIRTUAL" | "UNKNOWN";
    vendor_id: number | null;
    device_id: number | null;
    dedicated_vram_mb: number | null;
    shared_memory_mb: number | null;
    driver_version: string | null;
    driver_date: string | null;
    pnp_device_id: string | null;
  }>;
  memory: {
    total_physical_mb: number | null;
    smbios_max_capacity_mb: number | null;
    total_slots: number | null;
    populated_slots: number;
    channel_mode_hint: string | null;
    ecc_supported: boolean | null;
    modules: Array<{
      slot_locator: string | null;
      bank_label: string | null;
      capacity_mb: number | null;
      memory_type: string | null;
      configured_speed_mts: number | null;
      max_speed_mts: number | null;
      manufacturer: string | null;
      part_number: string | null;
      serial_number: string | null;
      form_factor: string | null;
      data_width_bits: number | null;
      total_width_bits: number | null;
    }>;
  };
  storage: Array<{
    device_index: number | null;
    model: string;
    serial_number: string | null;
    firmware_revision: string | null;
    capacity_bytes: number | null;
    interface_type: string | null;
    media_type: string | null;
    is_removable: boolean;
    pnp_device_id: string | null;
  }>;
  displays: Array<{
    name: string;
    adapter_name: string | null;
    width_px: number | null;
    height_px: number | null;
    refresh_rate_hz: number | null;
    bits_per_color: number | null;
    is_primary: boolean;
    is_internal_guess: boolean | null;
  }>;
  battery: {
    present: boolean;
    count: number;
    ac_online: boolean | null;
    charge_percent: number | null;
    charging_state: string | null;
    name: string | null;
    manufacturer: string | null;
    chemistry: string | null;
    serial_number: string | null;
    design_capacity_mwh: number | null;
    full_charge_capacity_mwh: number | null;
    cycle_count: number | null;
    health_percent: number | null;
  };
  network_adapters: Array<{
    name: string;
    description: string | null;
    kind: "ETHERNET" | "WIFI" | "BLUETOOTH" | "VIRTUAL_OR_TUNNEL" | "OTHER";
    mac_address: string | null;
    is_up: boolean;
    link_speed_mbps: number | null;
  }>;
  usb_controllers: Array<{
    name: string;
    pnp_device_id: string;
    manufacturer: string | null;
    status_ok: boolean;
    problem_code: number | null;
  }>;
  audio_devices: Array<{
    id: string;
    name: string;
    direction: string;
    is_default: boolean;
    state: string;
  }>;
  webcams: Array<{
    name: string;
    pnp_device_id: string | null;
    status_ok: boolean;
  }>;
  sensors_and_extras: Array<{
    category: string;
    name: string;
    pnp_device_id: string | null;
    status_ok: boolean;
    problem_code: number | null;
  }>;
  drivers: {
    total_pnp_devices: number;
    problem_devices: Array<{
      name: string;
      pnp_device_id: string;
      class_name: string | null;
      problem_code: number;
    }>;
    unknown_devices_count: number;
  };
  security_firmware: {
    tpm_present: boolean | null;
    tpm_enabled: boolean | null;
    tpm_spec_version: string | null;
    secure_boot_enabled: boolean | null;
    bitlocker_status: string | null;
    defender_enabled: boolean | null;
    notes: string[];
  };
  discovery_warnings: string[];
}

export interface AdvertisedSpec {
  expected_model: string | null;
  expected_cpu: string | null;
  expected_ram_gb: number | null;
  expected_storage_gb: number | null;
  expected_gpu: string | null;
}

export interface SpecMismatch {
  field: string;
  advertised_value: string;
  actual_value: string;
  note: string;
}

export interface InspectionSession {
  id: string;
  created_at: string;
  updated_at: string;
  status: SessionStatus;
  profile: InspectionProfile;
  app_version: string;
  device_fingerprint: string;
  current_step: number;
  shop_name: string | null;
  inspector_name: string | null;
  customer_name: string | null;
  suggested_price: string | null;
  summary_notes: string | null;
}

export interface SessionDetail {
  session: InspectionSession;
  inventory: SystemInventory | null;
  advertised_spec: AdvertisedSpec | null;
  mismatches: SpecMismatch[];
}

export interface CreateSessionRequest {
  profile: InspectionProfile;
  shop_name: string | null;
  inspector_name: string | null;
  customer_name: string | null;
  advertised_spec: AdvertisedSpec | null;
}

export interface ModuleDescriptor {
  id: string;
  title: string;
  category: string;
  purpose: string;
  limitations: string[];
  requires_admin: boolean;
  estimated_duration_secs: number;
  implemented_phase: number;
}

export interface DiagnosticOutcome {
  id: string;
  module_id: string;
  category: string;
  target_key: string;
  status: TestStatus;
  severity: "INFO" | "LOW" | "MEDIUM" | "HIGH" | "CRITICAL";
  confidence: "LOW" | "MEDIUM" | "HIGH" | "DEFINITIVE";
  summary: string;
  details: Record<string, unknown>;
  limitations: string[];
  executed_at: string;
  duration_ms: number;
}

export interface TemperatureSample {
  sampled_at: string;
  sensor_id: string;
  sensor_label: string;
  component: "CPU" | "GPU" | "STORAGE" | "BATTERY" | "BOARD";
  value_celsius: number | null;
  fan_rpm: number | null;
  power_watts: number | null;
  clock_mhz: number | null;
  throttling_flags: string | null;
}

export interface LiveTelemetrySnapshot {
  cpu: {
    total_usage_pct: number | null;
    current_clock_mhz: number | null;
    max_clock_mhz: number | null;
    perf_limit_pct: number | null;
    acpi_temp_celsius: number | null;
    note: string | null;
  };
  gpus: Array<{
    adapter_index: number;
    name: string;
    vendor: string;
    vram_total_mb: number | null;
    vram_used_mb: number | null;
    temp_celsius: number | null;
    core_clock_mhz: number | null;
    power_watts: number | null;
    utilization_pct: number | null;
    fan_speed_pct: number | null;
    tdr_events_recent: number;
    source: string;
  }>;
  battery: {
    present: boolean;
    ac_online: boolean | null;
    charging: boolean | null;
    voltage_mv: number | null;
    rate_mw: number | null;
    temperature_celsius: number | null;
    design_capacity_mwh: number | null;
    full_charge_capacity_mwh: number | null;
    cycle_count: number | null;
  };
}

export type AudioTestMode =
  | "LEFT_CHANNEL"
  | "RIGHT_CHANNEL"
  | "STEREO_BALANCE"
  | "FREQUENCY_SWEEP"
  | "PURE_TONE1_KHZ";

export interface AudioMicSampleResult {
  duration_ms: number;
  sample_rate_hz: number;
  channels: number;
  rms_level: number;
  peak_level: number;
  clipping_detected: boolean;
  playback_ready: boolean;
}

export type PortKind =
  | "USB_A"
  | "USB_C_DATA"
  | "USB_C_DP_ALT_MODE"
  | "USB_C_POWER_DELIVERY"
  | "THUNDERBOLT_USB4"
  | "HDMI"
  | "DISPLAY_PORT"
  | "MINI_DISPLAY_PORT"
  | "ETHERNET"
  | "SD_CARD"
  | "MICRO_SD_CARD"
  | "AUDIO_JACK35MM"
  | "HEADPHONE_JACK"
  | "MICROPHONE_JACK"
  | "OPTICAL_DRIVE"
  | "DOCKING_CONNECTOR";

export interface PeripheralGuide {
  target_name: string;
  objective: string;
  visual_asset_id: string;
  required_device: string;
  steps: string[];
  connection_state:
    | { state: "Idle" }
    | { state: "WaitingForDevice" }
    | { state: "Detected"; detail: string }
    | { state: "TimedOut" };
  status: TestStatus;
  allow_skip: boolean;
}

export interface DetailedDisplayInfo {
  name: string;
  adapter_name: string | null;
  connection_tech: string;
  width_px: number | null;
  height_px: number | null;
  refresh_rate_hz: number | null;
  bits_per_color: number | null;
  hdr_supported: boolean | null;
  hdr_enabled: boolean | null;
  brightness_percent: number | null;
  is_primary: boolean;
}

export interface InputHardwareCapabilities {
  keyboard_count: number;
  mouse_count: number;
  precision_touchpad_detected: boolean;
  hid_touchpad_names: string[];
}

export interface CameraDeviceDescriptor {
  index: number;
  friendly_name: string;
  symbolic_link: string | null;
}

export interface MountedVolumeInfo {
  root_path: string;
  label: string | null;
  drive_type: string;
  file_system: string | null;
  total_bytes: number | null;
  free_bytes: number | null;
}

export interface UsbPortTopologyEntry {
  hub_or_controller: string;
  port_index: number;
  connection_status: string;
  speed_label: string;
  is_type_c_hint: boolean | null;
}

export interface LocalNetworkPingResult {
  target_ip: string;
  packets_sent: number;
  packets_received: number;
  packet_loss_pct: number;
  avg_rtt_ms: number | null;
}

export interface NetworkEnvironmentSnapshot {
  wifi: Array<{
    interface_name: string;
    state: string;
    connected_ssid: string | null;
    phy_standard: string | null;
    signal_percent: number | null;
    rx_rate_mbps: number | null;
    tx_rate_mbps: number | null;
    visible_networks_count: number | null;
    permission_note: string | null;
  }>;
  ethernet: Array<{
    name: string;
    description: string | null;
    is_up: boolean;
    link_speed_mbps: number | null;
    ipv4_addresses: string[];
    gateway_ips: string[];
    dns_servers: string[];
  }>;
  bluetooth: {
    radio_present: boolean;
    radio_name: string | null;
    radio_address: string | null;
    connectable: boolean | null;
    discoverable: boolean | null;
    devices: Array<{
      name: string;
      address: string;
      connected: boolean;
      paired: boolean;
      class_of_device: number;
    }>;
    note: string | null;
  };
}

export type StressTestKind =
  | "CPU_STRESS"
  | "GPU_STRESS"
  | "RAM_STRESS"
  | "STORAGE_BENCHMARK"
  | "STORAGE_INTEGRITY"
  | "THERMAL_COMBINED_STRESS"
  | "NETWORK_LOCAL_STRESS"
  | "AUDIO_STRESS"
  | "BATTERY_DISCHARGE_MONITOR";

export type StressIntensity = "LOW" | "MEDIUM" | "HIGH";

export interface StressRunConfig {
  kind: StressTestKind;
  profile: InspectionProfile;
  duration_secs: number;
  intensity: StressIntensity;
  max_temp_cutoff_c: number;
  user_consented: boolean;
  launch_visual_gpu_window: boolean;
}

export interface StressProgressSnapshot {
  running: boolean;
  paused: boolean;
  active_kind: StressTestKind | null;
  elapsed_secs: number;
  total_secs: number;
  progress_pct: number;
  latest_cpu_temp_c: number | null;
  latest_gpu_temp_c: number | null;
  latest_clock_mhz: number | null;
  operations_metric: string;
  warning_or_abort: string | null;
}

export interface BenchmarkAndStressRecord {
  id: string;
  engine_type: string;
  test_name: string;
  config: Record<string, unknown>;
  metrics: Record<string, unknown>;
  reference_comparison: string | null;
  aborted_reason: string | null;
  executed_at: string;
  duration_ms: number;
}

export interface FirmwareSecurityReport {
  firmware_mode: string;
  bios_vendor: string | null;
  bios_version: string | null;
  secure_boot_enabled: boolean | null;
  tpm_present: boolean | null;
  tpm_enabled: boolean | null;
  tpm_spec_version: string | null;
  virtualization_firmware_enabled: boolean | null;
  driver_signature_enforced: boolean | null;
  bitlocker_status: string | null;
  defender_realtime_enabled: boolean | null;
  firewall_profiles_enabled: string[];
  windows_activation: string | null;
  pnp_error_count: number;
  read_only_verified: boolean;
  notes: string[];
}

export interface OsHealthReport {
  os_name: string;
  os_version: string;
  os_build: string | null;
  activation_status: string | null;
  missing_or_problem_drivers: string[];
  unknown_devices_count: number;
  installed_hotfixes_count: number | null;
  latest_hotfix_date: string | null;
  pending_reboot_for_update: boolean | null;
  critical_events_30d: number;
  unexpected_shutdowns_41_30d: number;
  bsod_events_1001_30d: number;
  minidump_files_count: number;
  whea_hardware_errors_30d: number;
  disk_fs_errors_30d: number;
  system_drive_free_gb: number | null;
  system_drive_total_gb: number | null;
  startup_entries_count: number;
  software_vs_hardware_summary: string;
  notes: string[];
}

export interface AdditionalHardwareItem {
  key: string;
  name: string;
  detected: boolean;
  auto_capable: boolean;
  status: TestStatus;
  detail: string;
}

export type PhysicalConditionSeverity =
  | "NONE"
  | "MINOR"
  | "MODERATE"
  | "SEVERE"
  | "CRITICAL"
  | "SKIPPED";

export interface PhysicalInspectionEntry {
  item_key: string;
  label: string;
  severity: PhysicalConditionSeverity;
  notes: string;
  evidence_ids: string[];
  updated_at: string;
}

export interface EvidenceItem {
  id: string;
  session_id: string;
  related_result_id: string | null;
  kind: string;
  file_path: string;
  sha256: string;
  user_consented: boolean;
  created_at: string;
}

export interface RefurbishmentFinding {
  area: string;
  assessment: string;
  evidence: string[];
  confidence: "LOW" | "MEDIUM" | "HIGH" | "DEFINITIVE";
  technical_explanation: string;
  error_margin_note: string;
  recommended_followup: string;
}

export type ScoringCategoryKey =
  | "cpu"
  | "gpu"
  | "ram"
  | "storage"
  | "battery"
  | "display"
  | "keyboard_touchpad"
  | "audio_webcam"
  | "ports_connectivity"
  | "thermal_cooling"
  | "firmware_software"
  | "physical_condition";

export interface ScoringWeightsConfig {
  weights: Record<ScoringCategoryKey, number>;
}

export interface CriticalIssue {
  source: string;
  category: ScoringCategoryKey;
  title: string;
  detail: string;
  severity: string;
}

export interface CategoryScoreBreakdown {
  category: ScoringCategoryKey;
  configured_weight: number;
  effective_weight_pct: number;
  score: number | null;
  status_summary: string;
  tested_count: number;
  passed_count: number;
  warning_count: number;
  failed_count: number;
  skipped_count: number;
  not_available_count: number;
  contains_estimates: boolean;
  explanation: string;
}

export interface InspectionScoreSummary {
  overall_health_score: number;
  inspection_completeness_pct: number;
  hardware_health_score: number;
  software_health_score: number;
  physical_condition_score: number;
  battery_health_score: number | null;
  thermal_health_score: number | null;
  critical_issues: CriticalIssue[];
  categories: CategoryScoreBreakdown[];
  is_provisional: boolean;
  overall_explanation: string;
  completeness_explanation: string;
  hardware_explanation: string;
  software_explanation: string;
  physical_explanation: string;
  battery_explanation: string;
  thermal_explanation: string;
}

export type ReportFormat = "PDF" | "HTML" | "JSON" | "CSV";

export interface GenerateReportRequest {
  format: ReportFormat;
  redact_sensitive: boolean;
  shop_name: string | null;
  inspector_name: string | null;
  customer_name: string | null;
  suggested_price: string | null;
  summary_notes: string | null;
  signature_text: string | null;
  technical_recommendations: string[];
}

export interface GeneratedReportRecord {
  id: string;
  session_id: string;
  format: ReportFormat;
  file_path: string;
  redacted_sensitive: boolean;
  overall_score: number;
  completeness_pct: number;
  generated_at: string;
}
