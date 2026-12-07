# Technical Research & Feasibility Analysis

**Document Status:** Phase 1 Deliverable  
**Target Platform (v1):** Windows 10 (1903+) / Windows 11 (x86_64)  
**Future Target:** Bootable Edition (Linux / Bare-metal Live USB)  
**Language / Toolchain:** Stable Rust (verified local toolchain `rustc 1.100.1` / `cargo 1.100.1`)

---

## 1. Executive Summary

This document evaluates the technical feasibility, Windows API coverage, Rust crate ecosystem, privilege requirements, security/privacy constraints, hardware/software limitations, and Bootable Edition reusability for building a professional PC & laptop hardware inspection and diagnostics suite.

Key architectural findings:
1. **No Kernel Driver by Default (Security & Windows 11 Compliance):** Legacy user-space hardware monitors relied on `WinRing0`, which is now on Microsoft's Vulnerable Driver Blocklist (CVE-2020-14979) and quarantined by Windows Defender. Our v1 architecture strictly avoids bundling unsigned or vulnerable kernel drivers. All core diagnostics operate in **Windows User Mode** via official Win32, WMI, COM/WinRT, PDH, DXGI, SetupAPI, Storage IOCTLs, and vendor user-mode SDKs (NVML, ADLX, IGCL). Where kernel-only telemetry (such as motherboard Super I/O fan RPM on desktops lacking ACPI/vendor exposure) is unavailable, the system explicitly reports `Insufficient Sensor Data` or `Manual Inspection Required`—never fabricating values. *(Optional future integration with signed sandboxed drivers like PawnIO may be evaluated separately as an opt-in plugin, never mandatory).*
2. **Strict OS Abstraction (`PlatformHAL`):** All Windows-specific dependencies (`windows`, `wmi`, PowerShell/CLI fallbacks like `powercfg`) are isolated behind trait-based platform crates so 100% of test orchestration, scoring, session persistence, evidence tracking, and report generation remain OS-agnostic and reusable for the future Bootable Edition.
3. **UI Framework Selection:** **Tauri 2** (with a pure-Rust decoupled core + native `wgpu`/`winit` auxiliary test window for high-precision GPU stress & display tests) is selected over **Slint** and **egui** for v1.

---

## 2. UI Framework Technical Comparison & Selection

We evaluated **Tauri 2**, **Slint**, and **egui** across six engineering criteria aligned with project requirements (Section 3 & Section 26).

### 2.1 Comparison Matrix

| Criterion | Tauri 2 (HTML/CSS/TS + Rust Core) | Slint (`.slint` DSL + Rust) | egui (`eframe` + Pure Rust) |
| :--- | :--- | :--- | :--- |
| **UI Quality & Polish** | **Excellent.** Full CSS3/Flex/Grid, crisp bundled `Inter` font (`@fontsource/inter`), subtle GPU-accelerated transitions, rich SVG diagrams (keyboard layouts, port connection guides), mature charting & print-preview rendering. | **Very Good.** Native vector rendering, smooth 60/120 FPS animations, declarative DSL. Complex data tables, dynamic inspection forms, and rich interactive wizards require substantial custom DSL work. | **Fair / Tool-like.** Immediate-mode aesthetic suits dev tools and debuggers, but achieving modern enterprise polish, subtle transitions, and complex multi-panel responsive forms is labor-intensive. |
| **Performance & Footprint** | **Very Good.** Installer ~8–15 MB; ~40–60 MB RAM idle (uses OS Edge WebView2). Heavy Rust diagnostics run on dedicated worker/Tokio threads and stream deltas via Tauri Events/Channels without blocking UI. | **Excellent.** Binary < 10 MB; < 25 MB RAM idle. Native Skia/`wgpu` rendering. | **Excellent.** Binary < 10 MB; < 25 MB RAM idle. Immediate-mode redraws can use higher CPU during animations unless repaint-on-event is tuned. |
| **Hardware Access** | **Full (via Rust Backend).** Frontend has zero direct OS access; all Win32/WMI/IOCTL/NVML/wgpu/audio/webcam calls execute in native Rust. Dedicated `wgpu`/`winit` native window can be spawned for GPU 3D stress & cycle-accurate display tests. | **Full (via Rust Backend).** Direct in-process Rust integration; can share `wgpu` textures cleanly. | **Full (In-Process).** Direct `wgpu` texture sharing (e.g., webcam frames, 3D stress viewport, live `egui_plot` graphs) in the same process. |
| **Security & Offline Posture** | **Strong with Hardening.** Tauri v2 Capabilities ACL restricts IPC commands; strict CSP (`default-src 'self'`, `connect-src 'none'`) guarantees zero outbound network calls. Requires WebView2 runtime on Windows 10/11 (built into Win11; offline bootstrapper/Fixed Version available for Win10). | **Very Strong.** Zero browser/DOM surface, zero external runtime dependency. | **Very Strong.** Zero browser/DOM surface, zero external runtime dependency. |
| **Accessibility & UI Testing** | **Excellent.** Native semantic HTML + ARIA, full keyboard tab/focus navigation, testable via standard WebDriver/Playwright + frontend unit tests. | **Moderate.** Basic accessibility support; automated UI testing tooling is less mature than web ecosystems. | **Limited.** AccessKit integration exists but complex forms/tables require manual accessibility wiring; UI automation tooling is nascent. |
| **Licensing** | **MIT / Apache-2.0** (Fully permissive for commercial & open-source). | **GPLv3 or Paid Commercial License** (Restrictive for closed-source commercial distribution). | **MIT / Apache-2.0** (Fully permissive). |
| **Bootable Edition Reuse** | **Backend 100% Reusable / UI Needs Swap.** WebView2 is Windows-only; a minimal Linux Bootable ISO would use WebKitGTK (~100 MB+) or swap the UI shell to `egui` over DRM/KMS. | **High.** Slint runs directly on Linux DRM/KMS framebuffer without X11/Wayland. | **Highest.** `egui` runs directly on Linux DRM/KMS/`wgpu` with minimal live-USB footprint. |

### 2.2 Decision & Rationale

**Selected Primary UI Framework (v1 Windows): Tauri 2 + TypeScript (React or Svelte) + Bundled Inter Font + Auxiliary `wgpu` Native Window**

**Rationale:**
1. **Commercial & Licensing Safety:** Slint's GPLv3 / paid commercial model introduces legal/cost friction for proprietary or commercial refurbishment tooling. Tauri 2 (MIT/Apache-2.0) imposes zero royalties.
2. **Product-Grade UX & Accessibility:** A refurbishment inspection tool used daily by technicians requires clean multi-step workflows, searchable tables, photo attachments, interactive SVG keyboards/port maps, subtle status animations, dark-theme contrast precision, and full keyboard accessibility. Tauri 2 delivers this reliably while keeping **100% of hardware logic in Rust**.
3. **Decoupled Bootable Readiness:** Because Tauri is strictly a thin presentation shell communicating over a typed `AppFacade` (Commands + Events), **none** of the 30 diagnostic/engine crates depend on Tauri. In the future Bootable Edition, we can attach an `egui` (DRM/KMS) or Tauri/WebKitGTK frontend to the exact same `AppFacade` without rewriting diagnostics, scoring, or reporting.
4. **Precision Hardware Rendering Escape Hatch:** WebView2 is unsuitable for raw DX12/Vulkan GPU stress testing, exact VRAM allocation tests, or tear-free frame-time benchmarking. Therefore, GPU 2D/3D benchmarks, stress workloads, and optional cycle-accurate display pattern windows will spawn a native **`winit` + `wgpu`** surface controlled by the Rust backend.

---

## 3. Subsystem & Crate Feasibility Research

### 3.1 Core Platform, System Info & Hardware Discovery
- **Windows APIs:**
  - `GetSystemFirmwareTable('RSMB', 0, ...)` — Raw SMBIOS tables (System manufacturer/model/serial, motherboard/baseboard, BIOS/UEFI version, chassis, memory array & DIMM slots Type 16/17, portable battery Type 22, TPM/OEM structures). Works without Admin!
  - `SetupDiGetClassDevsW` / `CM_Get_DevNode_Status` (`cfgmgr32`) — PnP device enumeration, Device Manager problem codes (`CM_PROB_*`), missing drivers, unknown devices, USB/PCI/Monitor device instances.
  - WMI (`Win32_ComputerSystem`, `Win32_BaseBoard`, `Win32_BIOS`, `Win32_Processor`, `Win32_PhysicalMemory`, `Win32_VideoController`, `Win32_DiskDrive`, `Win32_PnPEntity`, `Win32_Battery`).
  - Registry (`HKLM\HARDWARE\DESCRIPTION\System`, `HKLM\SYSTEM\CurrentControlSet\Enum`).
- **Rust Crates:** `windows` (Microsoft official projection), `wmi`, `smbioslib`, `sysinfo`, `pci-ids` / embedded PCI/USB ID lookup tables (for offline vendor/device name resolution).
- **Privileges & Limitations:** Standard user works for almost all discovery. Some serial numbers or physical memory slot fields may be omitted by OEM BIOS (`"To be filled by O.E.M."` / `"Default string"`), which must be reported honestly as unavailable rather than parsed blindly.

### 3.2 CPU Diagnostics
- **Windows APIs & Instructions:**
  - x86/x86_64 `CPUID` instruction (brand string, vendor, family/model/stepping, cache topology L1/L2/L3, ISA extensions AVX/AVX2/AVX-512/AES-NI/VMX/SVM).
  - `GetLogicalProcessorInformationEx` (physical cores, SMT/hyperthreading, NUMA, hybrid P-core/E-core efficiency classes).
  - `CallNtPowerInformation(ProcessorInformation, ...)` (max/current frequency, throttling limits).
  - PDH (`PdhOpenQueryW`, `\Processor Information(*)\Processor Frequency`, `% Processor Utility`, `% Performance Limit`).
  - *Thermal & Power limitation:* Windows does **not** provide a universal user-mode API for per-core CPU package temperature or RAPL wattage without a kernel driver. `MSAcpi_ThermalZoneTemperature` (WMI `root\WMI`) works only on laptops/boards whose ACPI exposes thermal zones (often requires Admin and updates coarsely). Intel/AMD/NVIDIA vendor tools or optional signed driver (`PawnIO`) are needed for direct MSR/DTS/RAPL access.
- **Rust Crates:** `raw-cpuid`, `windows` (`Win32::System::Power`, `Win32::System::Performance`), `rayon` (multi-core benchmark & stress worker pool), `core_affinity` (pinning single-core & per-core tests).
- **Bootable Reuse:** `raw-cpuid` and pure-Rust integer/FP compute kernels are 100% reusable; Linux Bootable reads `/sys/class/hwmon`, `coretemp`/`k10temp`, and `/sys/class/powercap/intel-rapl` natively with zero driver issues.

### 3.3 GPU Diagnostics
- **Windows APIs & Vendor SDKs:**
  - **Discovery & Basic Telemetry (All Vendors):** DXGI (`IDXGIFactory6`, `IDXGIAdapter3`, `QueryVideoMemoryInfo`), `D3DKMTQueryStatistics` (per-adapter engine utilization & dedicated/shared VRAM via WDDM), SetupAPI display class.
  - **NVIDIA:** `nvml-wrapper` dynamically loads `nvml.dll` (bundled with NVIDIA drivers). Exposes GPU temp, hotspot (where supported), core/mem clocks, power draw/limit, fan RPM/%, PCIe link gen/width, VRAM total/used, ECC errors, throttling reasons (`nvmlClocksThrottleReasons*`), driver version. Standard user works!
  - **AMD:** `adlx` (dynamic loading of `amdadlx64.dll`). Exposes GPU/hotspot/memory temp, clocks, wattage, fan RPM, VRAM usage, utilization.
  - **Intel:** Intel Graphics Control Library (`igcl` via FFI/dynamic load of `ControlLib.dll`) + WDDM/DXGI fallback.
  - **Compute / 2D / 3D / VRAM / Stress / Frame Time:** `wgpu` (DirectX 12 / Vulkan backend on Windows). Measures shader throughput, memory bandwidth copy tests, frame-time percentiles (1% low, 0.1% low, jitter), and detects TDR/device-lost driver crashes (`DeviceLost` callback + Windows Event Log `Display` warning ID 4101).
- **Important Technical Limits:**
  - **VRAM Integrity Test:** User-mode `wgpu` / DirectX cannot pin physical VRAM addresses like `memtest_vulkan` does only partially or Linux bare-metal DMA; `wgpu` buffer pattern write/readback tests the allocated virtual GPU memory range (catching severe faulty VRAM/bus corruption or driver crashes), while noting the user-mode allocation limit (OS reserves some VRAM).
  - **Artifact Detection:** Automated visual artifact detection in arbitrary 3D scenes is unreliable without reference checksums; we can implement **compute/render checksum verification** (deterministic offscreen render / compute hash comparison against golden reference) PLUS visual inspection prompts for the technician!

### 3.4 RAM Diagnostics
- **Windows APIs:**
  - `GetPhysicallyInstalledSystemMemory`, `GlobalMemoryStatusEx`.
  - SMBIOS Type 16 & 17 (`smbioslib` via `GetSystemFirmwareTable`) + WMI `Win32_PhysicalMemory`: total capacity, per-DIMM size, form factor, DDR generation, configured/max speed, manufacturer, part number, serial, slot locator, channel heuristics, ECC width (`DataWidth` vs `TotalWidth`).
- **Rust Logic:**
  - Multi-threaded cache-bypassing memory bandwidth (`Read`, `Write`, `Copy`, `Triad`), pointer-chasing latency test (L1/L2/L3/DRAM curve), and user-mode pattern integrity test (Walking 1s/0s, Checkerboard, PRBS, Moving Inversions) on locked/pinned virtual memory (`VirtualLock` within safe limits so OS doesn't OOM).
- **Critical Accuracy Disclaimer (Mandatory per Section 8):** Windows runs with virtual memory and kernel reservations; a user-mode app **cannot** lock 100% of physical RAM or bypass CPU caching completely for hardware-level rowhammer/bit-flip testing. Complete physical RAM verification requires the future Bootable Edition (or Windows Memory Diagnostic reboot).

### 3.5 Storage Diagnostics (SATA HDD/SSD, NVMe, External)
- **Windows APIs (`DeviceIoControl` on `\\.\PhysicalDriveN`):**
  - `IOCTL_STORAGE_QUERY_PROPERTY` (`StorageDeviceProperty`, `StorageAdapterProperty`, `StorageDeviceTemperatureProperty`, `StorageProtocolSpecificData` for NVMe Identify Controller & Health Information Log `0x02`!).
  - `IOCTL_ATA_PASS_THROUGH` / `SMART_RCV_DRIVE_DATA` (`\\.\PhysicalDriveN`) for SATA/ATA SMART attributes (Reallocated Sectors `0x05`, POH `0x09`, Power Cycles `0x0C`, Pending `0xC5`, Uncorrectable `0xC6`, Temperature `0xC2`/`0xBE`, Host Reads/Writes).
  - *USB External Bridges:* Many USB-to-SATA/NVMe enclosures require SAT (`IOCTL_SCSI_PASS_THROUGH` ATA Pass-Through 12/16) or vendor-specific SCSI commands; some cheap USB bridges block SMART completely. When blocked, we report the exact reason (e.g., `Access Denied — Elevation Required`, `USB Bridge Does Not Support SAT/NVMe Passthrough`, or `RAID Controller Hides Physical Drive SMART`).
- **Privileges:** Opening `\\.\PhysicalDriveN` for `IOCTL_STORAGE_QUERY_PROPERTY` works for some properties without Admin, **but raw SMART / NVMe Health Log IOCTLs on Windows generally require Administrator privileges** (`GENERIC_READ | GENERIC_WRITE` on physical drive handle). Our app must explain this clearly and request targeted elevation when scanning SMART.
- **Performance Benchmarks:** Unbuffered I/O (`FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH`) on a **dedicated temporary file** inside a user-accessible or chosen volume (never raw disk sectors!), deleted automatically via RAII guard (`Drop` + crash-recovery cleanup). Measures Sequential Read/Write, 4K Random Read (QD1 & QD32), and I/O latency distribution.

### 3.6 Battery & Charger Diagnostics
- **Windows APIs:**
  - `SetupDiGetClassDevsW(GUID_DEVINTERFACE_BATTERY)` + `CreateFileW` + `DeviceIoControl`:
    - `IOCTL_BATTERY_QUERY_TAG`
    - `IOCTL_BATTERY_QUERY_INFORMATION` (`BatteryInformation` -> DesignedCapacity, FullChargedCapacity, Chemistry, CycleCount; `BatteryTemperature`; `BatteryEstimatedTime`; `BatteryManufactureDate`; `BatterySerialNumber`)
    - `IOCTL_BATTERY_QUERY_STATUS` (PowerState flags: Online/Charging/Discharging/Critical, Voltage in mV, Current Capacity in mWh, Rate in mW).
  - `GetSystemPowerStatus` (quick AC line status, percentage, battery flag).
  - Fallback/Historical: `powercfg /batteryreport /xml` (note: `/xml` outputs machine-readable XML directly, avoiding fragile HTML scraping! Requires checking Windows 10/11 support and works with standard user or elevated depending on policy).
  - *Charger / AC Adapter Limitations:* Windows standard Battery IOCTLs do **not** reliably report USB-C PD negotiated wattage or OEM charger serial/authenticity unless exposed via proprietary OEM WMI/EC or UCSI/USB-PD drivers. Therefore, wattage adequacy is assessed by comparing observed charge rate + system load against battery capacity and AC online status, and OEM authenticity is **never** asserted without verifiable firmware/ACPI evidence.

### 3.7 Display Diagnostics
- **Windows APIs:**
  - `EnumDisplayDevicesW`, `EnumDisplaySettingsExW` (native resolution, refresh rate, color depth), `QueryDisplayConfig` / `DisplayConfigGetDeviceInfo` (monitor friendly name, connection technology: eDP, HDMI, DP, USB-C, VGA; EDID via Registry `HKLM\SYSTEM\CurrentControlSet\Enum\DISPLAY\...\Device Parameters\EDID`).
  - DXGI `IDXGIOutput6::GetDesc1` (HDR support, color space, bits per color, min/max luminance).
  - `GetMonitorBrightness` / `SetMonitorBrightness` (DXVA2 DDC/CI for external monitors, WMI `WmiMonitorBrightness` for internal laptop panels).
- **Interactive Tests:** Borderless fullscreen window rendering pure RGB/Black/White/Gray patterns, gradient ramps (8-bit vs 10-bit banding), high-FPS moving block test (ghosting/overdrive/refresh verification), and interactive click-to-mark defective pixels with `(x, y, display_id, defect_type)` coordinates stored as evidence.

### 3.8 Input Diagnostics (Keyboard, Touchpad, Mouse)
- **Windows APIs:**
  - **Keyboard:** Win32 `WM_KEYDOWN`/`WM_SYSKEYDOWN`/`WM_KEYUP` + Raw Input (`RID_INPUT` `RIM_TYPEKEYBOARD`, `MakeCode`, `Flags` E0/E1) to capture PrintScreen, Fn-emitted media keys, L/R modifiers, key repeat, stuck keys (key down > threshold without keyup), and simultaneous key presses (NKRO / ghosting detection). *Limitation:* Hardware `Fn` key itself is handled by the Embedded Controller (EC) and rarely emits a scancode to Windows unless mapped; documented as a hardware limitation.
  - **Touchpad:** Windows Precision Touchpad (PTP) exposes raw HID Digitizer reports (`Usage Page 0x0D`, `Usage 0x05`) via `RegisterRawInputDevices` + `HidP_GetCaps`/`HidP_GetUsageValue` (exact contact X/Y, contact count up to 5+ fingers, tip switch, confidence/palm rejection bit!). Legacy Synaptics/ELAN touchpads without PTP fall back to `WM_POINTER` / `WM_GESTURE` / `RAWMOUSE` + user verification.
  - **Mouse:** `RAWMOUSE` (`usButtonFlags` for L/R/M/X1/X2, vertical & horizontal wheel `RI_MOUSE_HWHEEL`, raw delta `lLastX/lLastY` for polling rate & sensor tracking).
- **Rust Crates:** `windows` (`Win32::UI::Input`, `Win32::Devices::HumanInterfaceDevice`).

### 3.9 Audio & Webcam Diagnostics
- **Audio:**
  - **Crate:** `cpal` (WASAPI backend on Windows) + `windows` (`IMMDeviceEnumerator` for jack detection / endpoint form factor: Speakers vs Headphones vs Microphone Array, and `IAudioSessionManager2` / `IAudioEndpointVolume`).
  - **Logic:** Pure-Rust DSP (`sin` tone generator, frequency sweep 20 Hz–20 kHz, explicit L/R channel isolation, RMS/peak/clipping detector for loopback/mic). Recording and playback occur **only** after explicit user button click; buffers stay in RAM unless the user explicitly chooses to save an evidence clip.
- **Webcam:**
  - **Crate:** `nokhwa` (`input-native` feature using Microsoft Media Foundation / MSMF). Fallback: WinRT `Windows.Media.Capture` / `MediaFrameSourceGroup` (also identifies IR cameras vs RGB cameras!).
  - **Metrics:** Device enumeration, supported resolutions & FPS profiles, live frame preview, measured actual FPS, frame drop count, image brightness/sharpness variance (for focus/exposure heuristics). Camera activates **only** on user action and never writes images to disk without explicit user consent.

### 3.10 Ports, USB, Network, Bluetooth & Wireless
- **USB & Ports (`USB-A`, `USB-C`, `Thunderbolt`, `USB4`, `HDMI`, `DP`, `Ethernet`, `SD`, `3.5mm`):**
  - **Windows APIs:**
    - USB Host Controllers, Root Hubs, and Port capabilities via `IOCTL_USB_GET_NODE_INFORMATION`, `IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX_V2` (distinguishes USB 2.0 / 3.0 / 3.2 Gen 1/2 / SuperSpeed+!), and `UcmCx` / ACPI `_UPC`/`_PLD` or USB4 Connection Manager (`USB4` devices in PnP tree). *Limitation:* Windows does not always reliably expose physical port count or USB-A vs USB-C connector type if BIOS ACPI `_UPC` tables are incomplete; we inspect ACPI/PnP where available and allow technician port mapping/verification.
    - Pure-Rust `nusb` / Win32 `WM_DEVICECHANGE` (`DBT_DEVICEARRIVAL` / `DBT_DEVICEREMOVECOMPLETE`) for real-time plug/unplug detection during interactive tests!
    - USB flash drive read/write verification creates a temporary file on the mounted drive letter and removes it via RAII cleanup, never touching existing files.
    - HDMI/DP/USB-C DP Alt Mode detected via `QueryDisplayConfig` + DXGI output arrival events.
    - SD/microSD detected via `IOCTL_STORAGE_QUERY_PROPERTY` (`BusTypeSd` / `BusTypeMmc` / USB card reader arrival) + safe temp file read/write test.
    - Ethernet link speed & media state via `GetIfTable2` (`MIB_IF_ROW2`, `TransmitLinkSpeed`, `MediaConnectState`).
- **Wi-Fi & Bluetooth:**
  - **Wi-Fi:** Native Wifi API (`WlanOpenHandle`, `WlanEnumInterfaces`, `WlanQueryInterface`, `WlanGetAvailableNetworkList` — SSID, BSSID, PHY type 802.11ax/ac/n, RSSI signal %, link speed). Local network throughput/latency separated from internet checks: local gateway ICMP ping (`IcmpSendEcho` via `windows::Win32::NetworkManagement::IpHelper`, no raw sockets/Admin needed!) and local TCP/HTTP loopback or LAN target test vs optional user-initiated internet check.
  - **Bluetooth:** WinRT `Windows.Devices.Bluetooth` + `BluetoothAdapter::GetDefaultAsync` (BLE/BR-EDR support, radio state) + `DeviceInformation::FindAllAsync` / `DeviceWatcher` for live pairing/connection verification with a user's Bluetooth headset or mouse.

### 3.11 Cooling, Sensors, Firmware, Security, OS & Drivers, Additional Hardware
- **Sensors:** WinRT `Windows.Devices.Sensors` (`LightSensor`, `Accelerometer`, `Gyrometer`, `Magnetometer`, `Inclinometer`) + Windows Biometric Framework (`WinBioEnumBiometricUnits` for Fingerprint) + `Win32_SystemEnclosure` / Lid / Power button events (`WM_POWERBROADCAST`, `RegisterPowerSettingNotification(GUID_LIDSWITCH_STATE_CHANGE)`).
- **Firmware & Security:**
  - `IsSecureBootEnabled` / `GetFirmwareEnvironmentVariableW` or WMI/Registry (`HKLM\SYSTEM\CurrentControlSet\Control\SecureBoot\State\UEFISecureBootEnabled`) + `GetFirmwareType` (UEFI vs BIOS).
  - TPM: `Tbsi_GetDeviceInfo` (`tbs.dll`) or WMI `root\CIMV2\Security\MicrosoftTpm` (`Win32_Tpm` — requires Admin!).
  - Virtualization: `CPUID` leaf 1/0x80000001 + `IsProcessorFeaturePresent(PF_VIRT_FIRMWARE_ENABLED)`.
  - Encryption/AV/Firewall: WMI `Win32_EncryptableVolume` (`root\CIMV2\Security\MicrosoftVolumeEncryption`, Admin), `MSFT_MpComputerStatus` (`root\Microsoft\Windows\Defender`), Windows Firewall API (`INetFwPolicy2`), `SoftwareLicensingProduct` (Activation).
- **OS & Drivers:**
  - `RtlGetVersion` (accurate Windows 10/11 build without manifest lie), `EvtQuery` (`wevtapi` Windows Event Log API for Critical/Error Kernel-Power ID 41 unexpected shutdowns, BugCheck ID 1001 BSODs, Disk/NTFS errors, WHEA hardware errors!), `SetupAPI` for unsigned/error/missing drivers, minidump scan (`C:\Windows\Minidump` read-only metadata check).
- **Refurbishment & Hardware History Assessment:**
  - Pure Rust rule + evidence engine correlating SMBIOS serials, OS/drive POH, battery cycle/wear vs SSD POH discrepancy (e.g., 2,500h SSD POH with 3-cycle aftermarket battery -> likely battery replacement), thermal throttling signatures, DevMgr/WHEA history, and technician physical inspection findings. Every assessment outputs `{evidence, confidence, technical_explanation, error_margin, recommended_followup}`.

### 3.12 Local Persistence & Report Generation
- **Database:** `rusqlite` with `bundled` SQLite + `WAL` mode + `PRAGMA foreign_keys = ON` + embedded schema migrations (`refinery` or custom versioned transactional SQL migrations). Zero external DB server needed.
- **PDF & Reports:**
  - **JSON / CSV:** `serde_json` and `csv` crates.
  - **HTML:** Pure-Rust templating (e.g., `askama` or `minijinja`) with embedded CSS & bundled Inter font base64/inline for standalone portable single-file HTML reports.
  - **PDF:** **`typst` (`typst` / `typst-pdf`)** OR **`krilla`** / **`printpdf`**.
    - *Recommendation:* **`typst`** (embedded Typst engine, Apache-2.0) or **`krilla`** (MIT/Apache-2.0). `typst` excels at multi-page inspection reports with automatic pagination, tables, header/footer branding, embedded evidence thumbnails, signature blocks, and Inter font embedding without manual coordinate math. *(Fallback/lightweight option if compile size/dependencies of full `typst` are excessive: `krilla` + simple layout helper or `printpdf`.)* We will verify `typst` vs `krilla` binary impact in Phase 2/6, keeping both behind the `ReportRenderer` trait.

---

## 4. Privilege & Elevation Model (Principle of Least Privilege)

The application launches as a **standard non-admin user** by default. Only specific operations that Windows strictly gates behind `SeLoadDriverPrivilege` or raw physical device handles require Administrator elevation:
- Raw SATA/NVMe SMART IOCTLs (`\\.\PhysicalDriveN`)
- ACPI Thermal Zone WMI (`root\WMI` `MSAcpi_ThermalZoneTemperature`)
- `Win32_Tpm` & `Win32_EncryptableVolume` (BitLocker) WMI namespaces
- `Security` Event Log (though `System` & `Application` logs work as standard user on most configs)

**Design:** When an elevated capability is reached, the UI clearly explains **why** elevation is needed and allows either:
1. Running a short-lived, single-purpose elevated helper (`pchc-elevated-probe.exe` via `ShellExecuteExW("runas")` communicating over an authenticated local pipe / temp JSON with strict schema validation), OR
2. Skipping the elevated probe and recording `NOT AVAILABLE (Elevation Declined)`—never blocking the rest of the inspection.

---

## 5. Bootable Edition Migration Path (Future Architecture Readiness)

To guarantee smooth porting to a future **Linux Live-USB Bootable Edition**:
1. **Zero Windows Types in Core:** `pchc-core` never imports `windows` or `winapi`. All hardware descriptors, telemetry frames, test results, and errors are plain Rust structs (`serde`-serializable).
2. **`PlatformHal` Trait Boundary:** Windows implementations live strictly in `pchc-platform-windows`. A future `pchc-platform-linux` crate will implement the same traits using `sysfs` (`/sys/class/hwmon`, `/sys/class/power_supply`, `/sys/class/drm`), `libudev`, `smartctl`/`nvme` ioctls, `alsa`, `v4l2`, `bluez`, and direct `mmap`/`memtester`-style physical memory access.
3. **Pure-Rust Compute/Stress/Scoring/DB/Reports:** CPU/GPU (`wgpu` Vulkan), storage file I/O benchmarks, audio DSP, scoring engine, SQLite, and PDF/HTML/JSON/CSV generators compile unchanged on Linux!
