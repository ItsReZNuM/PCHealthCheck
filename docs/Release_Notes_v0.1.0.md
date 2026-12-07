# Release Notes — PC Health & Refurb Inspector v0.1.0

## Release Summary
First complete v0.1.0 implementation covering Phases 1 through 8 on Windows 10 and Windows 11 (`x86_64-pc-windows-msvc`).

## Highlights Included in v0.1.0
- **OS-Agnostic Layered Workspace**: Strict separation across `pchc-core`, `pchc-hal`, `pchc-diagnostics`, `pchc-stress`, `pchc-scoring`, `pchc-report`, `pchc-storage`, `pchc-app-core`, `pchc-platform-windows`, `pchc-elevated-probe`, and `pchc-desktop`.
- **Full Hardware Discovery & Advertised Spec Audit**: SMBIOS, CPUID, DXGI, SetupAPI/PnP, WMI, and advertised-vs-actual discrepancy tracking.
- **Core Automated Diagnostics**: CPU kernels, GPU compute/VRAM check, RAM latency/bandwidth (with explicit user-mode caveat), Storage SMART + safe non-destructive temp-file benchmark, Battery IOCTLs + `powercfg` history, and 6-state Cooling Classifier.
- **Interactive Peripheral Workflows**: 8-field guided framework for Display pixel/HDR inspection, Keyboard/Touchpad/Mouse Raw Input tests, Audio/Mic DSP, Webcam live preview (zero auto-save), USB safe temp-file check, and Wi-Fi/Ethernet/LAN/Bluetooth checks.
- **Consent-Gated Stress & Benchmark Engine**: Configurable load profiles, mutual-exclusion conflict locks, 500 ms thermal cutoff watchdog, sleep/suspend gap filtering, and optional `winit`+`wgpu` 3D viewport.
- **Firmware, Security, OS Logs & Refurbishment Assessment**: Read-only audit of UEFI, Secure Boot, TPM, Virtualization, Defender, Firewall, BitLocker, PnP `CM_PROB_*` errors, Event Logs (`Kernel-Power 41`, `BugCheck 1001`, `WHEA`, `Disk`), 17-item physical defect grading with SHA-256 photo vault, and evidence-backed refurbishment history notes.
- **Transparent Scoring & Offline Reporting**: Configurable 12-category scoring with dynamic weight normalization, 8 indices, critical failure non-masking guard, and local PDF, HTML, JSON, and CSV export with optional serial/PII redaction.
- **Packaging & Documentation**: True single-file standalone native Windows executable (`dist/PCHealthCheck.exe` via `apps/pchc-native` + `egui`/`eframe` + static MSVC CRT `+crt-static` + self-elevating SMART probe), portable ZIP packaging script (`scripts/package-release.ps1`) with SHA-256 checksums, User Guide, Troubleshooting Guide, and Bootable Edition Porting Guide.

## Security & Code Signing Notes
- Pure native Win32/OpenGL desktop UI with zero embedded browser or `localhost` server (`connect-src 'none'` also enforced on the optional Tauri shell).
- Clippy workspace lints deny `unwrap_used`, `expect_used`, and `panic` across production crates.
- Before public distribution to third-party customer machines, sign `PCHealthCheck.exe` with an Authenticode code-signing certificate so SmartScreen/UAC prompts display your verified publisher identity.
