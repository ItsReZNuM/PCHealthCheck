# System Architecture & Module Contracts

**Document Status:** Phase 1 Deliverable  
**Workspace Name (Provisional):** `pchc` (Centralized in `pchc-core::branding::AppIdentity` for seamless future product renaming)

---

## 1. Architectural Principles

1. **Hexagonal / Ports-and-Adapters Isolation:** All business logic, test orchestration, scoring, persistence, and reporting live in pure-Rust crates (`pchc-core`, `pchc-diagnostics`, `pchc-stress`, `pchc-scoring`, `pchc-storage`, `pchc-report`, `pchc-app-core`) with **zero dependency on Windows APIs or Tauri**.
2. **OS Abstraction (`pchc-hal`):** Windows 10/11 dependencies are strictly encapsulated inside `pchc-platform-windows`. A future Bootable Edition only needs a `pchc-platform-linux` crate implementing `pchc-hal` and an optional `pchc-ui-egui` (DRM/KMS) shell over `pchc-app-core`.
3. **Never Fabricate Data:** Missing sensors, blocked SMART, or declined elevation always emit explicit typed statuses (`NOT_AVAILABLE`, `NOT_SUPPORTED`, `InsufficientSensorData`)—never placeholder numbers.
4. **Non-Blocking Reactive Execution:** Long-running benchmarks, stress tests, and device watchers execute on bounded Tokio/Rayon worker threads and emit typed progress/telemetry events to the UI via channels.
5. **Mock Isolation:** Simulated/mock hardware adapters exist **only** in `#[cfg(test)]` or dedicated integration test crates—never compiled into production binaries.

---

## 2. Cargo Workspace Layout & Crate Dependency Graph

```text
pchc-workspace/
├── Cargo.toml
├── crates/
│   ├── pchc-core/               # Domain models, TestStatus, errors, AppIdentity, Evidence & Guide contracts
│   ├── pchc-hal/                # Platform-agnostic traits (SystemHal, CpuHal, GpuHal, StorageHal, ...)
│   ├── pchc-platform-windows/   # Win32, WMI, COM/WinRT, IOCTL, NVML, ADLX, IGCL, RawInput, WASAPI, MSMF
│   ├── pchc-elevated-probe/     # Small signed-ready CLI helper invoked on-demand for Admin-only IOCTLs
│   ├── pchc-diagnostics/        # All diagnostic modules + Refurbishment & Hardware History Assessment
│   ├── pchc-stress/             # Benchmark & Stress Testing Engine + thermal watchdog + scheduler
│   ├── pchc-scoring/            # 12-category configurable Scoring Engine & 8 health/completeness indices
│   ├── pchc-storage/            # SQLite persistence (rusqlite bundled), migrations, recovery, export/import
│   ├── pchc-report/             # PDF (typst/krilla), HTML, JSON, CSV generators + redaction filter
│   ├── pchc-render-window/      # Native winit + wgpu window for 2D/3D GPU stress & fullscreen display tests
│   └── pchc-app-core/           # Session Manager, 21-step Workflow Engine, Evidence Manager, AppFacade
├── apps/
│   └── pchc-desktop/            # Tauri 2 Rust host + capabilities + bundled assets
└── ui/                          # TypeScript + Vite + Dark Theme + Bundled Inter font (12 views)
```

### Dependency Rules
- `pchc-core` depends only on `serde`, `thiserror`, `chrono`, `uuid`, `sha2`.
- `pchc-hal` depends only on `pchc-core` (+ `async-trait` / `tokio::sync`).
- `pchc-diagnostics`, `pchc-stress`, `pchc-scoring`, `pchc-storage`, `pchc-report` depend on `pchc-core` and `pchc-hal`—**never** on `pchc-platform-windows` or `tauri`.
- `pchc-desktop` wires `pchc-platform-windows` into `pchc-app-core` at startup (dependency injection).

---

## 3. Mapping the 30 Required Modules (+ Refurbishment)

| # | Module Name | Crate & Component | Primary Responsibility |
| :-: | :--- | :--- | :--- |
| 1 | Hardware Discovery | `pchc-diagnostics::discovery` | Full initial scan, device tree, advertised vs actual mismatch detection |
| 2 | System Information | `pchc-diagnostics::sysinfo` | OEM, model, serial, baseboard, BIOS/UEFI metadata |
| 3 | CPU Diagnostics | `pchc-diagnostics::cpu` | Topology, ISA, clocks, single/multi/int/fp, cache, throttling, ref comparison |
| 4 | GPU Diagnostics | `pchc-diagnostics::gpu` | NVIDIA/AMD/Intel telemetry, VRAM integrity, 2D/3D, frame time, cooling est. |
| 5 | RAM Diagnostics | `pchc-diagnostics::ram` | SMBIOS DIMMs, channels, ECC, bandwidth/latency, user-mode pattern check + caveat |
| 6 | Storage Diagnostics | `pchc-diagnostics::storage` | SATA/NVMe/Ext SMART, wear/errors/temp, non-destructive temp-file bench |
| 7 | Battery Diagnostics | `pchc-diagnostics::battery` | Battery IOCTLs + `powercfg /xml`, wear %, charge/discharge stability, adapter est. |
| 8 | Display Diagnostics | `pchc-diagnostics::display` | EDID/DXGI/HDR/DDC-CI + fullscreen color/gradient/ghosting + pixel defect map |
| 9 | Keyboard Diagnostics | `pchc-diagnostics::input::keyboard` | Raw Input per-key, modifiers, numpad, media, stuck/repeat/NKRO interactive map |
| 10 | Touchpad Diagnostics | `pchc-diagnostics::input::touchpad` | Precision Touchpad HID multi-touch, gestures, clicks, palm rejection |
| 11 | Mouse Diagnostics | `pchc-diagnostics::input::mouse` | L/R/M/side buttons, V/H scroll, double-click, polling/tracking |
| 12 | Audio Diagnostics | `pchc-diagnostics::audio` | WASAPI playback synthesis (L/R/sweep/tone), consent-gated mic record/playback |
| 13 | Webcam Diagnostics | `pchc-diagnostics::webcam` | MSMF discovery, live preview, resolution/FPS, focus/exposure, camera switch |
| 14 | USB Diagnostics | `pchc-diagnostics::usb` | Controller/port enumeration, USB-A/C speed, plug watcher, safe temp-file R/W |
| 15 | Port Diagnostics | `pchc-diagnostics::ports` | Per-port checklist (HDMI, DP, TB, USB4, Ethernet, SD/microSD, Audio, Dock, ODD) |
| 16 | Network Diagnostics | `pchc-diagnostics::network` | Wi-Fi, Bluetooth pairing, Ethernet link/IP/DNS/GW, local vs internet split |
| 17 | Thermal Diagnostics | `pchc-diagnostics::thermal` | Aggregated CPU/GPU/SSD/Battery thermal telemetry & delta tracking |
| 18 | Cooling Diagnostics | `pchc-diagnostics::cooling` | 6-state cooling health classifier with confidence & evidence |
| 19 | Sensor Diagnostics | `pchc-diagnostics::sensors` | ALS, Accelerometer, Gyro, Mag, Lid/Hall, Fingerprint, IR Cam, GPS, NFC |
| 20 | Physical Inspection | `pchc-diagnostics::physical` | 17-item visual checklist (severity, notes, photo attachments) |
| 21 | Firmware Diagnostics | `pchc-diagnostics::firmware` | Read-only UEFI/BIOS mode, version, boot config |
| 22 | Security Diagnostics | `pchc-diagnostics::security` | Secure Boot, TPM, Virtualization, BitLocker, Defender, Firewall, Driver Sig |
| 23 | Driver Diagnostics | `pchc-diagnostics::drivers` | Missing/unsigned drivers, unknown devices, Device Manager `CM_PROB_*` codes |
| 24 | Windows Diagnostics | `pchc-diagnostics::windows_os` | Build, Activation, Updates, Event Logs (41/BSOD/WHEA/Disk), FS, Startup |
| 25 | Benchmark Engine | `pchc-stress::benchmark` | CPU, GPU, RAM, Storage repeatable benchmarks & baseline comparison |
| 26 | Stress Testing Engine | `pchc-stress::stress` | Profiles, duration/intensity, consent gate, conflict lock, thermal safety stop |
| 27 | Scoring Engine | `pchc-scoring` | 12 configurable categories, 8 indices, transparent calculation explanations |
| 28 | Report Generator | `pchc-report` | PDF, HTML, JSON, CSV + business metadata + serial redaction |
| 29 | Session Manager | `pchc-app-core::session` | Create, save, resume, cancel, compare sessions + 21-step workflow state |
| 30 | Evidence Manager | `pchc-app-core::evidence` | Photos, pixel defect maps, logs, thermal curves, SHA-256 integrity hashes |
| + | Refurbishment & History | `pchc-diagnostics::refurbishment` | Evidence-based repair/part-replacement estimation + confidence & error margin |

---

## 4. Core Domain Contracts (`pchc-core`)

### 4.1 Mandatory Test Status Enum
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TestStatus {
    Pass,
    Fail,
    Warning,
    Skipped,
    NotTested,
    NotAvailable,
    UserVerificationRequired,
    NotSupported,
}
```
- **Rule:** `Skipped`, `NotTested`, `NotAvailable`, and `NotSupported` are never counted as `Pass` and never trigger hardware `Fail`.

### 4.2 Standardized Diagnostic Module Contract
```rust
#[async_trait]
pub trait DiagnosticModule: Send + Sync {
    fn id(&self) -> &'static str;
    fn category(&self) -> InspectionCategory;
    fn descriptor(&self) -> ModuleDescriptor; // Purpose, limitations, admin requirement, estimated duration
    fn peripheral_guide(&self) -> Option<PeripheralGuide>;
    async fn run(
        &self,
        ctx: &DiagnosticContext,
        cancel: CancellationToken,
        progress: mpsc::Sender<DiagnosticEvent>,
    ) -> Result<DiagnosticOutcome, DiagnosticError>;
}
```

### 4.3 Interactive Peripheral Connection Guide Contract
Every peripheral-dependent test provides a `PeripheralGuide` rendered uniformly by the UI:
1. `target_name`: Component or port name (e.g., `"USB-C Port #1 (Right Side)"`)
2. `objective`: Purpose of the test (e.g., `"Verify USB 3.2 data transfer and DisplayPort Alt Mode"`)
3. `visual_asset_id`: Built-in offline SVG diagram identifier
4. `required_device`: Exact equipment needed (e.g., `"USB-C Flash Drive or USB-C External Monitor"`)
5. `steps`: Ordered step-by-step instructions
6. `connection_state`: Live stream (`WaitingForDevice`, `Detected(DeviceSummary)`, `TimedOut`)
7. `status`: `TestStatus`
8. `allow_skip`: Always `true` with optional skip reason

### 4.4 Non-Destructive Temp File RAII Guard
All storage and USB/SD write tests use `SafeTempTestFile`:
- Creates a uniquely named file (`__pchc_test_<uuid>.tmp`) only in a verified writable directory with sufficient free space.
- Never enumerates, modifies, or deletes existing user files.
- Implements `Drop` to delete the temp file immediately on completion, cancellation, or error, plus records pending temp paths in SQLite so crash recovery cleans up leftovers on next launch.

---

## 5. Cooling Classification & Refurbishment Assessment Contracts

### 5.1 Cooling Diagnostics Output (6 Explicit States)
```rust
pub enum CoolingAssessment {
    CoolingPerformanceAppearsNormal,
    PossibleCoolingDegradation,
    PossibleFanMalfunction,
    AbnormalTemperatureBehavior,
    InsufficientSensorData,
    ManualInspectionRequired,
}
```
Every cooling result includes `confidence: ConfidenceLevel (High | Medium | Low)`, `metrics_used: Vec<String>`, `reasons: Vec<String>`, and `caveats: Vec<String>`.

### 5.2 Refurbishment & Hardware History Assessment Output
```rust
pub struct RefurbishmentFinding {
    pub area: String,                  // e.g., "Battery Replacement Likelihood"
    pub assessment: String,            // Non-assertive technical observation
    pub evidence: Vec<String>,         // e.g., ["SSD POH: 2,410h", "Battery Cycles: 4", "Battery Wear: 2%"]
    pub confidence: ConfidenceLevel,
    pub technical_explanation: String,
    pub error_margin_note: String,     // e.g., "Battery may have been replaced or firmware reset; cannot confirm OEM service date."
    pub recommended_followup: String,  // e.g., "Inspect bottom case screws and battery label physically."
}
```

---

## 6. Benchmark & Stress Testing Scheduler (`pchc-stress`)

1. **Mutual Exclusion Lock:** Maintains an active `ResourceLock` (`Cpu`, `Gpu`, `Memory`, `Storage(drive_id)`, `Network`). Prevents running conflicting benchmarks concurrently (e.g., Storage Benchmark cannot run during CPU Stress Test), while allowing explicit `CombinedThermalStress` profiles.
2. **Pre-Run Safety Gate:** Heavy stress tests (`CpuStress`, `GpuStress`, `ThermalStress`, `BatteryDischarge`) require explicit `UserConsentAck` displaying duration, intensity, and thermal cutoff thresholds.
3. **Thermal Safety Watchdog:** Polls CPU/GPU/SSD/Battery sensors every 500 ms. Immediately aborts and transitions to safe cooldown if any sensor exceeds configured safety thresholds (e.g., CPU/GPU ≥ 98 °C or vendor TjMax - 3 °C, Battery ≥ 52 °C, NVMe ≥ 78 °C) or if a GPU driver TDR (`DeviceLost`) occurs. If thermal sensors are unavailable, enforces a strict conservative time cap and warns the user before starting.

---

## 7. Scoring Engine (`pchc-scoring`)

### 7.1 Configurable Category Weights (Default Total = 100%)
| Category | Default Weight | Category | Default Weight |
| :--- | :---: | :--- | :---: |
| CPU | 10% | Keyboard & Touchpad | 7% |
| GPU | 10% | Audio & Webcam | 5% |
| RAM | 8% | Ports & Connectivity | 7% |
| Storage | 12% | Thermal & Cooling | 10% |
| Battery | 10% | Firmware & Software | 5% |
| Display | 10% | Physical Condition | 6% |

### 7.2 Eight Separate Output Indices
1. **Overall Health Score** (`0–100`): Weighted average of **tested** hardware/software/physical categories, penalized/capped if critical failures exist.
2. **Inspection Completeness** (`0–100%`): Percentage of applicable tests that reached a conclusive state (`Pass`, `Fail`, `Warning`) vs `Skipped` / `NotTested` / `UserVerificationRequired`.
3. **Hardware Health** (`0–100`)
4. **Software Health** (`0–100`)
5. **Physical Condition** (`0–100`)
6. **Battery Health** (`0–100` — derived from FullCharge/Design capacity + cycle/stability checks)
7. **Thermal Health** (`0–100` — derived from idle/load delta, throttling, cooling assessment)
8. **Critical Issues** (`Vec<CriticalIssue>` — never hidden inside averages!)

### 7.3 Mandatory Scoring Rules
- `Skipped` / `NotTested` items receive **0 contribution to Completeness** and are **excluded from claiming verified health** (with an explicit cap/warning if Completeness < threshold, e.g., Overall Health displays `"88/100 (Provisional — 62% Inspected)"`).
- `NotAvailable` / `NotSupported` (e.g., desktop with no battery, no dGPU) re-normalizes remaining category weights dynamically so missing optional hardware never penalizes a healthy desktop!
- Missing sensor telemetry (`InsufficientSensorData`) never counts as `Fail`.
- Any `Critical` severity failure (e.g., SMART Uncorrectable Errors, GPU driver crash under load, Battery swelling, Severe liquid corrosion) caps the category score and surfaces prominently in `Critical Issues` and `Overall Health` breakdown, with a human-readable `calculation_breakdown` for every score.

---

## 8. Database Schema (`pchc-storage` — SQLite WAL)

```sql
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

CREATE TABLE sessions (
    id TEXT PRIMARY KEY,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    status TEXT NOT NULL,              -- InProgress | Completed | Interrupted | Archived
    profile TEXT NOT NULL,             -- QuickCheck | Standard | Full | Stress | Custom
    app_version TEXT NOT NULL,
    device_fingerprint TEXT NOT NULL,
    current_step INTEGER NOT NULL DEFAULT 1,
    shop_name TEXT,
    inspector_name TEXT,
    customer_name TEXT,
    suggested_price TEXT,
    summary_notes TEXT,
    signature_ref TEXT
);

CREATE TABLE hardware_inventory (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    captured_at TEXT NOT NULL,
    system_json TEXT NOT NULL,         -- Normalized SystemInventory JSON
    advertised_spec_json TEXT,         -- Optional baseline for mismatch check
    mismatches_json TEXT NOT NULL
);

CREATE TABLE diagnostic_results (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    module_id TEXT NOT NULL,
    category TEXT NOT NULL,
    target_key TEXT NOT NULL,          -- e.g. "nvme0", "usb-port-1", "cpu"
    status TEXT NOT NULL,              -- TestStatus enum
    severity TEXT NOT NULL,            -- Info | Low | Medium | High | Critical
    confidence TEXT NOT NULL,          -- Definitive | High | Medium | Low
    summary TEXT NOT NULL,
    details_json TEXT NOT NULL,
    limitations_json TEXT NOT NULL,
    executed_at TEXT NOT NULL,
    duration_ms INTEGER NOT NULL
);

CREATE TABLE benchmark_results (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    engine_type TEXT NOT NULL,         -- Benchmark | Stress
    test_name TEXT NOT NULL,
    config_json TEXT NOT NULL,
    metrics_json TEXT NOT NULL,
    reference_comparison_json TEXT,
    aborted_reason TEXT,
    executed_at TEXT NOT NULL,
    duration_ms INTEGER NOT NULL
);

CREATE TABLE temperature_samples (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    sampled_at TEXT NOT NULL,
    sensor_id TEXT NOT NULL,
    sensor_label TEXT NOT NULL,
    component TEXT NOT NULL,           -- CPU | GPU | Storage | Battery | Board
    value_celsius REAL,
    fan_rpm INTEGER,
    power_watts REAL,
    clock_mhz REAL,
    throttling_flags TEXT
);

CREATE TABLE manual_inspections (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    group_name TEXT NOT NULL,          -- Physical | DisplayPixels | Ports | AdditionalHw
    item_key TEXT NOT NULL,
    condition_severity TEXT NOT NULL,  -- None | Minor | Moderate | Severe | Critical | Skipped
    notes TEXT,
    metadata_json TEXT,                -- e.g. defective pixel coordinates [(x,y,type)]
    updated_at TEXT NOT NULL
);

CREATE TABLE user_notes (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    scope TEXT NOT NULL,
    content TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE evidence_items (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    related_result_id TEXT,
    kind TEXT NOT NULL,                -- Photo | PixelMap | LogExtract | BatteryReportXml | CrashDumpMeta
    file_path TEXT NOT NULL,           -- Relative to local session evidence vault
    sha256 TEXT NOT NULL,
    user_consented INTEGER NOT NULL CHECK (user_consented IN (0, 1)),
    created_at TEXT NOT NULL
);

CREATE TABLE reports (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    format TEXT NOT NULL,              -- PDF | HTML | JSON | CSV
    file_path TEXT NOT NULL,
    redacted_sensitive INTEGER NOT NULL DEFAULT 0,
    scores_snapshot_json TEXT NOT NULL,
    generated_at TEXT NOT NULL
);
```

- **Integrity & Recovery:** Every multi-record write runs inside a SQLite transaction. Incomplete sessions (`status = 'InProgress'`) trigger a recovery prompt on next startup. Export/Import bundles a session's SQLite JSON snapshot + evidence files into a verified `.pchc-bundle` archive.

---

## 9. 21-Step Inspection Workflow (`pchc-app-core`)

1. System Identification → 2. Hardware Discovery → 3. CPU Diagnostics → 4. GPU Diagnostics → 5. RAM Diagnostics → 6. Storage Diagnostics → 7. Battery Diagnostics → 8. Display Inspection → 9. Keyboard Inspection → 10. Touchpad Inspection → 11. Audio Inspection → 12. Webcam Inspection → 13. Network Inspection → 14. Port Inspection → 15. Thermal Inspection → 16. Firmware Inspection → 17. Software Inspection → 18. Physical Inspection → 19. Additional Hardware → 20. Final Review (including Refurbishment & History Assessment + Scoring breakdown) → 21. Report Generation.

Every step supports: Run All, Run Selected, Skip, Repeat, Stop/Cancel, Save & Resume Later, and Cross-Device Session Comparison.

---

## 10. UI & Privacy Architecture

- **12 Top-Level Navigation Routes:** `Dashboard`, `New Inspection`, `Hardware Overview`, `Diagnostics`, `Stress Testing`, `Benchmarking`, `Physical Inspection`, `Hardware History`, `Reports`, `Inspection History`, `Settings`, `About`.
- **Visual Design:** English-only UI, Dark Theme only, bundled `Inter` font (`@fontsource/inter`), subtle micro-animations (`prefers-reduced-motion` respected), clear status badges for all 8 `TestStatus` states, zero fake/placeholder metrics.
- **Security & Privacy:**
  - Tauri CSP: `default-src 'self'; img-src 'self' asset: blob:; connect-src 'none';` (strictly offline!).
  - Mic & Webcam streams activate **only** on explicit button click and purge RAM buffers immediately on stop unless explicitly saved by user.
  - Zero automatic driver installation, zero registry/firmware modifications, zero background telemetry uploads.
