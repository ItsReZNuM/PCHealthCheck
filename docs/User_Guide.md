# User Guide — PC Health & Refurb Inspector

## 1. Overview
PC Health & Refurb Inspector is an offline-first Windows 10 / Windows 11 desktop application for technical hardware inspection, automated diagnostics, stress validation, physical grading, and customer-ready reporting on used, refurbished, and second-hand laptops and desktops.

## 2. Deployment Modes

### Portable Edition (Recommended for Bench & Field Technicians)
1. Extract `PCHealthCheck-v0.1.0-windows-x64-portable.zip` to a writable folder or USB technician drive.
2. Keep `pchc-desktop.exe` and `pchc-elevated-probe.exe` in the same directory.
3. Launch `pchc-desktop.exe`.

### Windows Installer (NSIS / MSI)
- Built from `apps/pchc-desktop/src-tauri` using `cargo tauri build --bundles nsis,msi` when NSIS and WiX Toolset are installed.
- Uses per-machine installation (`installMode: perMachine`).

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
