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
