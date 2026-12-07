# Development Roadmap & QA Verification Plan

**Document Status:** Phase 1 Deliverable  
**Development Methodology:** Phased incremental delivery. No phase advances without passing `cargo build`, unit/integration tests, regression checks, and documentation updates.

---

## Phase Overview

| Phase | Name | Primary Deliverables | Exit Gate |
| :-: | :--- | :--- | :--- |
| **1** | Research & Design *(Completed)* | `Technical Research.md`, `Feature Matrix.md`, `Architecture.md`, `Development Roadmap.md` | User approval of architecture & roadmap |
| **2** | Core Infrastructure & Discovery *(Completed)* | Cargo workspace, `pchc-core`, `pchc-hal`, `pchc-storage`, `pchc-platform-windows` (discovery), `pchc-app-core`, Tauri 2 Dark UI shell (`ui/`), bundled Inter font, `SessionManager`, `tracing` logging | App compiles, scans real hardware, passes unit/integration/UI/clippy tests |
| **3** | Core Automated Diagnostics & Thermal *(Completed)* | `pchc-diagnostics` (CPU, GPU via `wgpu` + NVML/DXGI, RAM, Storage SMART + safe temp-file bench, Battery IOCTLs + `powercfg /xml`, Thermal & 6-state Cooling Classifier), `pchc-elevated-probe`, live UI `DiagnosticsView` | All core diagnostics run non-blocking with cancellation; unit + mock-HAL + real-HW + Clippy tests pass |
| **4** | Interactive & Peripheral Diagnostics *(Completed)* | Display (`QueryDisplayConfig`/HDR + fullscreen patterns + clickable pixel defect map), Keyboard/Touchpad/Mouse (Raw Input PTP HID + visual ANSI map + NKRO), Audio (`cpal` WASAPI DSP + consent-gated mic), Webcam (Media Foundation + consent-gated preview), USB/Ports (8-field Peripheral Guide + `SafeTempTestFile`), Wi-Fi/Ethernet/LAN ICMP/Bluetooth | Interactive flows enforce consent, skip rules, and temp-file cleanup; live HAL + Clippy + UI build pass |
| **5** | Stress, Benchmarking, Firmware, OS, Physical & History *(Completed)* | `pchc-stress` (profiles, consent gate, conflict lock, 500ms thermal watchdog, native `winit`+`wgpu` 3D viewport), Read-only Firmware/Security/Drivers/Event Logs (`EvtQuery` 41/1001/WHEA/Disk), 17-item Physical Inspection + SHA-256 photo evidence vault, Additional Hardware, Refurbishment & History Assessment | Thermal cutoff & consent gates verified; live Windows audits + Clippy + UI build pass |
| **6** | Scoring, Evidence & Reporting *(Completed)* | `pchc-scoring` (12 weights, 8 indices, critical non-masking), `EvidenceManager` (SHA-256 vault), `pchc-report` (PDF, HTML, JSON, CSV + serial redaction + shop/inspector/signature) | Deterministic scoring unit tests + valid print-grade PDF/HTML/JSON/CSV generation verified |
| **7** | QA, Edge Cases & Reliability Hardening *(Completed)* | Full test suite across all 12 edge cases, leak/soak tests, crash recovery, sleep/resume, permission denied, real laptop/desktop matrix | Zero panics/`unwrap` in prod paths, zero memory leaks on 2-hour soak, all regression tests green |
| **8** | Packaging & Release *(Completed)* | MSI/NSIS Windows Installer config, Portable Zip Build (`scripts/package-release.ps1`), `pchc-elevated-probe` signing prep, Release Notes, User Guide, Troubleshooting Guide & Bootable Porting Guide | Release binaries & portable Zip verified; clean-VM MSI/NSIS install remains for CI/installer toolchain |

---

## Detailed Phase Breakdown

### Phase 2: Infrastructure, Database & Discovery
1. **Workspace Setup:** Initialize Cargo workspace (`pchc-core`, `pchc-hal`, `pchc-platform-windows`, `pchc-storage`, `pchc-app-core`, `pchc-desktop`). Configure strict Clippy lints (`unwrap_used = "deny"` in non-test crates, documented `unsafe` blocks only in `pchc-platform-windows`).
2. **Database (`pchc-storage`):** Implement SQLite schema, WAL mode, transactional migrations, crash recovery detection, and `.pchc-bundle` export/import/backup.
3. **Logging:** Structured local rotating logs (`tracing` + `tracing-appender`) with sensitive-data scrubbing option.
4. **Hardware Discovery:** Implement `GetSystemFirmwareTable('RSMB')`, SetupAPI/PnP tree, WMI fallback, and Advertised vs Actual spec comparison.
5. **UI Shell (`ui/`):** Tauri 2 + TypeScript + Dark Theme design tokens + bundled Inter font + all 12 navigation views (wired to real backend commands—no stubbed fake data!).
6. **Tests:** Unit tests for SMBIOS parser, SQLite CRUD/migrations/rollback, session recovery, and `AppIdentity` config.

### Phase 3: Core Hardware & Thermal Diagnostics
1. **CPU:** `raw-cpuid`, `GetLogicalProcessorInformationEx`, PDH frequency/throttling, single/multi-core & int/fp kernels, cache latency, reference comparison with TDP/chassis caveats.
2. **GPU:** DXGI/WDDM adapter discovery + dynamic loading of `nvml-wrapper`, `adlx`, and Intel IGCL; VRAM allocation check.
3. **RAM:** SMBIOS Type 16/17 DIMM parsing, bandwidth/latency curve, user-mode pattern check with explicit Bootable caveat.
4. **Storage:** Targeted `pchc-elevated-probe` for SATA/NVMe/USB-SAT SMART logs; clear block-reason diagnostics when Admin/RAID/USB-bridge prevents SMART; non-destructive `SafeTempTestFile` benchmark.
5. **Battery:** `IOCTL_BATTERY_*` + `powercfg /batteryreport /xml` + AC adapter adequacy estimation.
6. **Thermal & Cooling:** Multi-sensor time-series sampler (`temperature_samples` table) + 6-state Cooling Classifier.
7. **Tests:** Mock-HAL tests for no-dGPU, multi-GPU, multi-SSD, no-battery (desktop), missing sensors, and blocked SMART; real hardware validation on dev machine.

### Phase 4: Interactive & Peripheral Diagnostics
1. **Peripheral Guide Framework:** Reusable 8-field guide component + Windows `WM_DEVICECHANGE` / `nusb` plug-and-play watcher + `SafeTempTestFile` RAII guard.
2. **Display:** Multi-monitor EDID/HDR/DDC-CI inspection + fullscreen borderless pattern suite + clickable defective pixel coordinate map.
3. **Input:** Raw Input interactive keyboard map (stuck/repeat/NKRO), Precision Touchpad HID multi-touch visualizer & gesture checks, mouse polling & horizontal/vertical scroll.
4. **Audio & Webcam:** `cpal` internal tone/sweep/L-R playback; consent-gated mic record/playback; `nokhwa` MSMF live preview/FPS/focus/camera-switch with strict zero-auto-save privacy enforcement.
5. **Ports, Network & Bluetooth:** Per-port checklist (USB-A, USB-C Data/DP/PD, TB/USB4, HDMI, DP, Ethernet, SD/microSD, Audio jacks), Wi-Fi Native API, Ethernet `IcmpSendEcho`, local vs internet split, WinRT Bluetooth pairing flow.
6. **Tests:** Device sudden-disconnect handling, permission-denied mic/cam/Wi-Fi location handling, UI keyboard accessibility tests.

### Phase 5: Stress, Benchmarking, Firmware, OS & Refurbishment
1. **Native Render Window (`pchc-render-window`):** `winit` + `wgpu` 2D/3D workloads, frame-time percentile telemetry (avg, 1% low, 0.1% low), deterministic render hash artifact check, TDR Event ID 4101 watcher.
2. **Stress & Benchmark Engine (`pchc-stress`):** Profiles (`Quick Check`, `Standard Inspection`, `Full Diagnostic`, `Extended Stress Test`, `Custom`), resource conflict locks, pre-run consent modal, 500 ms thermal safety watchdog.
3. **Firmware, Security, Drivers & Windows OS:** Read-only UEFI/Secure Boot/TPM/Virtualization/BitLocker/Defender/Firewall/Activation, SetupAPI `CM_PROB_*` driver errors, Event Log (`Kernel-Power 41`, `BugCheck 1001`, `WHEA`, `Disk/NTFS`) separating software faults from hardware defects.
4. **Physical Inspection & Additional Hardware:** 17-item visual defect workflow + photo attachments; Fingerprint/IR/ALS/Motion/Lid/Sleep-Wake/Optical/Docking checks.
5. **Refurbishment & Hardware History Assessment:** Correlation engine producing evidence-backed findings with confidence, technical explanation, error margin, and follow-up suggestions.
6. **Tests:** Stress cancellation & thermal cutoff simulation tests, Event Log parser unit tests, refusal-to-mutate-firmware checks.

### Phase 6: Scoring, Evidence & Reporting
1. **Scoring Engine (`pchc-scoring`):** 12 configurable category weights, dynamic normalization for `NOT_AVAILABLE` hardware, 8 output indices, critical issue non-masking, transparent calculation explanations.
2. **Evidence Manager (`pchc-app-core`):** Local evidence vault with SHA-256 verification and consent tracking.
3. **Report Generator (`pchc-report`):** Print-grade PDF (`typst-pdf` / `krilla`), self-contained HTML, JSON, CSV; shop/inspector/customer/price/notes/signature fields; serial & PII redaction toggle.
4. **Tests:** Exhaustive scoring boundary tests (all skipped, critical fail with high averages, desktop no battery, missing sensors), report schema & PDF generation verification.

### Phase 7: QA, Reliability & Edge Cases
Verify all mandatory scenarios from Section 29:
- **Edge Cases:** No dGPU; No battery (desktop); Multi-GPU (iGPU+dGPU); Multi-SSD; Unknown hardware; Broken/missing driver; Inaccessible sensor; Partial/blocked SMART; Limited user permissions; Mid-test peripheral unplug; Display resolution change mid-test; System sleep during active test.
- **Reliability:** 2-hour continuous telemetry soak test (verify flat RSS memory & <2% idle CPU overhead), repeated session create/save/resume cycles, forced process kill + SQLite WAL crash recovery test.
- **UI & Security Audit:** Keyboard-only navigation test, CSP/offline network check (`netstat` / zero outbound packets), `cargo audit` dependency vulnerability scan.

### Phase 8: Packaging & Documentation
- Windows MSI / NSIS installer (with offline WebView2 handling) + Portable Zip build.
- Final User Manual, Troubleshooting Guide, and **Bootable Edition Porting Guide** (`pchc-platform-linux` implementation checklist).

---

## Future Phase (Out of v1 Scope, Enabled by Architecture): Bootable Edition
Because `pchc-core`, `pchc-hal`, `pchc-diagnostics`, `pchc-stress`, `pchc-scoring`, `pchc-storage`, and `pchc-report` are OS-agnostic:
1. Implement `pchc-platform-linux` over `sysfs`, `hwmon`, `udev`, `nvme`/`smart` ioctls, `v4l2`, `alsa`, `evdev`, `bluez`, and direct bare-metal RAM testing.
2. Attach an `egui` (DRM/KMS) kiosk shell over `pchc-app-core`.
3. Package into a minimal signed/UEFI-compatible Linux Live-USB image.
