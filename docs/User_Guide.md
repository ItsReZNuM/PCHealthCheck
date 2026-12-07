# User Guide — PC Health & Refurb Inspector

## 1. Overview
PC Health & Refurb Inspector is an offline-first Windows 10 / Windows 11 desktop application for technical hardware inspection, automated diagnostics, stress validation, physical grading, and customer-ready reporting on used, refurbished, and second-hand laptops and desktops.

## 2. Deployment Modes

### Single-File Standalone Portable Edition (Recommended for Clean / Bare Windows 10 & 11)
1. Copy `PCHealthCheck.exe` anywhere on your PC or USB technician flash drive (zero installation, zero WebView2, zero VC++ Redistributable, zero companion files needed).
2. Double-click `PCHealthCheck.exe`.
3. A `pchc_data/` directory is automatically created next to `PCHealthCheck.exe` (or under `%LOCALAPPDATA%\PCHealthCheck` if launched from a read-only folder) for local SQLite WAL databases, logs, evidence photos, and generated reports.
4. Elevated SMART probing works out of the box from the same executable via self-relaunch (`--elevated-smart-probe`) when UAC is approved.

### Optional Tauri Desktop Installer (`apps/pchc-desktop`)
- Built using `scripts\package-release.ps1 -BuildTauriInstallers` when `cargo-tauri`, NSIS, and WiX Toolset are installed.

### Offline & Privacy Guarantees
- **Zero Telemetry:** Enforced by Tauri CSP (`connect-src 'none'`). The application never phones home, uploads hardware serials, or checks remote servers.
- **Local Storage:** Session databases (`SQLite` WAL mode), SHA-256 hashed photo evidence, logs, and exported reports reside exclusively on your local disk.
- **No Auto-Saved Webcam/Mic Captures:** Webcam previews and microphone samples require explicit user action and are never silently saved.

## 3. Recommended Inspection Workflow (12 Views)

1. **Dashboard**: View device overview, overall health score, inspection completeness, critical failure alerts, and crash-recovery notices if a previous session was interrupted.
2. **New Inspection**: Choose an inspection profile (`QuickCheck`, `StandardInspection`, `FullDiagnostic`, `ExtendedStressTest`, or `Custom`) and optionally enter seller-advertised specifications (model, CPU, RAM, storage, GPU) to highlight discrepancies.
3. **Hardware Overview**: Inspect normalized SMBIOS, CPU, GPU, DIMM, Storage, Display, Battery, Network, USB, PnP Driver, and Security summaries.
4. **Diagnostics**:
   - **Automated Core Checks**: CPU, GPU, RAM (with explicit user-mode memory coverage caveat), Storage SMART & non-destructive temp-file benchmark, Battery & Powercfg XML, and Thermal/Cooling 6-state classifier.
   - **Elevated SMART Probe**: Click **Run Elevated SMART** when running as a standard user if raw SATA/NVMe SMART IOCTLs report access denied; this triggers a UAC prompt for the minimal `pchc-elevated-probe.exe` helper without elevating the entire UI.
   - **Interactive & Peripheral Tabs**: Step-by-step guided tests for Display pixels/HDR, Keyboard/Touchpad/Mouse Raw Input, Audio/Mic DSP, Webcam preview, USB/Ports (safe non-destructive flash drive verification), and Network/Bluetooth. Every peripheral test can be skipped cleanly (`SKIPPED`) and never grants passing credit for skipped items.
5. **Stress Testing & Benchmarking**:
   - Heavy workloads (`CpuStress`, `GpuStress`, `ThermalCombinedStress`, `BatteryDischargeMonitor`) require explicit user consent and run under a mutual-exclusion conflict lock with a 500 ms thermal safety watchdog (`max_temp_cutoff_c`) and suspend/sleep gap detection.
   - Optional native `winit` + `wgpu` 3D GPU render viewport tracks frame pacing and TDR Event ID 4101 errors.
6. **Physical Inspection & Hardware History**:
   - Record defects across the 17-item cosmetic/structural checklist and attach photos (stored in local SHA-256 vault).
   - Review read-only UEFI/Secure Boot/TPM/BitLocker/Defender/Event Log correlation findings and log repair history notes.
7. **Reports**:
   - Review all 8 health indices, inspect plain-English calculation explanations, customize the 12 category weights, and export print-grade **PDF**, **HTML**, **JSON**, or **CSV** reports.
   - Enable **Redact sensitive identifiers** before sharing buyer-facing reports to strip serial numbers, MAC addresses, and Windows hostname/username metadata.
8. **Inspection History & Settings**:
   - Reopen past sessions, export/import `.pchc.json` portable bundles, back up SQLite storage, or customize the provisional product branding name.
