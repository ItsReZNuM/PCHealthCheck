# PC Health & Refurb Inspector (Provisional Name)

A local-first desktop hardware inspection, diagnostics, and reporting suite written in Stable Rust for evaluating used, refurbished, and second-hand laptops and desktops on Windows 10 and Windows 11.

The core diagnostic, scoring, persistence, and reporting crates are strictly decoupled from Windows APIs and Tauri to allow porting to a future Linux Bootable Edition.

## Key Capabilities

- **Full Hardware Discovery:** SMBIOS, CPUID, DXGI, SetupAPI/PnP, WASAPI, IP Helper, and WMI inventory with optional advertised-vs-actual spec comparison.
- **Non-Blocking Diagnostics:** Dedicated worker execution with explicit 8-state outcomes (`PASS`, `FAIL`, `WARNING`, `SKIPPED`, `NOT_TESTED`, `NOT_AVAILABLE`, `USER_VERIFICATION_REQUIRED`, `NOT_SUPPORTED`).
- **Interactive Peripheral Guides:** Step-by-step instructions and safe temporary-file verification for user-assisted and peripheral-dependent tests (USB, Display, Keyboard/Touchpad/Mouse, Audio/Mic, Webcam, Network/Bluetooth).
- **Stress Engine & Safety Watchdogs:** Configurable CPU, GPU, RAM, thermal, and battery stress workloads with consent gating, conflict locks, 500 ms thermal cutoff, sleep/suspend gap handling, and optional `winit`+`wgpu` 3D viewport.
- **Physical Grading & Refurbishment Correlation:** 17-item visual defect workflow with local SHA-256 photo vault, read-only UEFI/Security/Event Log audits, and evidence-backed refurbishment findings.
- **Scoring & Offline Reporting:** Transparent 12-category weighted scoring (8 health indices, non-masking critical issue guard) and local PDF, HTML, JSON, and CSV export with optional serial/PII redaction.
- **Offline-First & Local Persistence:** Local SQLite storage (WAL mode), session crash recovery, portable `.pchc.json` session export/import, and strict CSP (`connect-src 'none'`).

## Architecture Overview

- `crates/pchc-core` — Platform-independent domain models, status contracts, workflow definitions, and scoring/report schemas.
- `crates/pchc-hal` — OS-agnostic Hardware Abstraction Layer traits (`HardwareDiscoveryHal`, `PlatformTelemetryHal`, `InteractivePeripheralHal`, `SystemAuditHal`).
- `crates/pchc-diagnostics` — Automated hardware diagnostic engines and refurbishment assessment logic.
- `crates/pchc-stress` — Stress workload engine, thermal watchdog, sleep-gap classifier, and 3D render viewport.
- `crates/pchc-scoring` — 12-category weighted scoring engine with dynamic weight normalization.
- `crates/pchc-report` — Print-ready PDF, HTML, JSON, and CSV report generator with PII/serial redaction.
- `crates/pchc-storage` — Local SQLite repository (WAL mode), migrations, crash recovery, and backups.
- `crates/pchc-app-core` — Session management, rotating logging, evidence hashing, and application facade.
- `crates/pchc-platform-windows` — Windows 10/11 user-mode HAL implementation.
- `crates/pchc-elevated-probe` — Minimal UAC-elevated helper for raw SATA/NVMe SMART IOCTLs (also embedded as a self-elevation mode inside `PCHealthCheck.exe`).
- `apps/pchc-native` — **Primary single-file standalone native Windows desktop application** (`PCHealthCheck.exe`) built with `egui` / `eframe` and static CRT (`+crt-static`), requiring zero WebView2, browser, or runtime prerequisites.
- `apps/pchc-desktop` & `ui/` — Optional Tauri 2 + TypeScript UI shell over the same `AppFacade`.

## Prerequisites & Build

- Rust Stable (`x86_64-pc-windows-msvc`)
- Visual Studio 2022 C++ Build Tools (for static MSVC linking)
- *(Optional, for the `pchc-desktop` Tauri UI only)* Node.js 20+ and npm

```powershell
# Build the standalone single-file native Windows app (`dist\PCHealthCheck.exe`) and portable ZIP
powershell -ExecutionPolicy Bypass -File .\scripts\package-release.ps1

# Run full lints & workspace tests
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p pchc-native -p pchc-platform-windows -p pchc-app-core -p pchc-core -p pchc-scoring -p pchc-report -p pchc-stress -p pchc-diagnostics -p pchc-storage
```

## Screenshots

Screenshots for each module will be placed under `docs/screenshots/` as development progresses.

### Dashboard
<!-- Replace with: ![Dashboard](docs/screenshots/01-dashboard.png) -->
_Screenshot slot: `docs/screenshots/01-dashboard.png`_

### New Inspection & Workflow
<!-- Replace with: ![New Inspection](docs/screenshots/02-new-inspection.png) -->
_Screenshot slot: `docs/screenshots/02-new-inspection.png`_

### Hardware Overview
<!-- Replace with: ![Hardware Overview](docs/screenshots/03-hardware-overview.png) -->
_Screenshot slot: `docs/screenshots/03-hardware-overview.png`_

### Diagnostics
<!-- Replace with: ![Diagnostics](docs/screenshots/04-diagnostics.png) -->
_Screenshot slot: `docs/screenshots/04-diagnostics.png`_

### Stress Testing & Thermal Monitoring
<!-- Replace with: ![Stress Testing](docs/screenshots/05-stress-thermal.png) -->
_Screenshot slot: `docs/screenshots/05-stress-thermal.png`_

### Physical Inspection
<!-- Replace with: ![Physical Inspection](docs/screenshots/06-physical-inspection.png) -->
_Screenshot slot: `docs/screenshots/06-physical-inspection.png`_

### Reports & Export
<!-- Replace with: ![Reports](docs/screenshots/07-reports.png) -->
_Screenshot slot: `docs/screenshots/07-reports.png`_

## Documentation

- [User Guide](docs/User_Guide.md)
- [Troubleshooting Guide](docs/Troubleshooting_Guide.md)
- [Bootable Edition Porting Guide](docs/Bootable_Edition_Porting_Guide.md)
- [Release Notes (v0.1.0)](docs/Release_Notes_v0.1.0.md)
- [Technical Research](Technical%20Research.md)
- [Feature Matrix](Feature%20Matrix.md)
- [Architecture](Architecture.md)
- [Development Roadmap](Development%20Roadmap.md)

## Commit Convention

This repository follows Conventional Commits (`feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`).
