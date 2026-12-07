# Feature Matrix & Technical Capability Assessment

**Document Status:** Phase 1 Deliverable  
**Scope:** Complete breakdown of all 30 core modules + Refurbishment Assessment across Windows 10/11 and future Bootable Edition reusability.

**Legend:**
- **Admin:** `No` (Standard User) | `Optional` (More detail with Admin) | `Yes` (Targeted elevation prompt with explanation)
- **Peripheral:** `No` | `Yes (<Device>)` | `Conditional`
- **Bootable Reuse:** `Core 100%` (Pure Rust logic reusable as-is) | `HAL Swap` (Uses `PlatformHal` trait; Linux backend replaces Win32) | `Partial` (Windows-specific concept such as Windows Event Logs/Activation)

---

## 1. Hardware Discovery & System Identification

| Module / Capability | Windows API | Rust Crate(s) | Admin | Peripheral | Manual Verify | Auto Test | Accuracy | Hardware & Software Limitations | Bootable Reuse |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| System Mfg, Model, Serial, Baseboard, BIOS/UEFI | `GetSystemFirmwareTable('RSMB')`, WMI `Win32_ComputerSystem` / `BaseBoard` / `BIOS` | `smbioslib`, `wmi`, `windows` | No | No | Optional (sticker check) | Yes | High | OEMs sometimes leave placeholders (`"To be filled by O.E.M."`). Serial mismatch vs sticker needs human check. | HAL Swap (SMBIOS `/sys/firmware/dmi` identical data) |
| Advertised vs Actual Spec Comparison | Internal comparison engine + imported/manual baseline spec | `serde`, pure Rust | No | No | Yes (enter/select model spec) | Yes | High | No external internet DB query by default (offline-first); mismatch flagged for review, not fraud proof. | Core 100% |
| PnP Device & Controller Enumeration | `SetupDiGetClassDevsW`, `CM_Get_DevNode_Status` | `windows` | No | No | No | Yes | High | USB hubs or unpowered ports may not enumerate until a device is attached. | HAL Swap (`udev`/`sysfs`) |

---

## 2. CPU Diagnostics

| Capability | Windows API | Rust Crate(s) | Admin | Peripheral | Manual Verify | Auto Test | Accuracy | Hardware & Software Limitations | Bootable Reuse |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| Model, Cores, Threads, Cache, ISA | `CPUID`, `GetLogicalProcessorInformationEx` | `raw-cpuid`, `windows` | No | No | No | Yes | Very High | Hybrid P/E core efficiency class requires Win11/recent Win10 kernel reporting. | Core 100% (`raw-cpuid`) |
| Base, Live & Boost Clocks, Per-Core Load | PDH (`Processor Information`), `CallNtPowerInformation` | `windows`, `sysinfo` | No | No | No | Yes | High | PDH frequency reflects effective/nominal clock; exact per-core IA32_APERF/MPERF MSRs require ring-0. | HAL Swap (`cpufreq`/MSRs) |
| CPU Temperature & Package Power | WMI `MSAcpi_ThermalZoneTemperature` (limited) | `wmi`, `windows` | Optional (Yes for ACPI WMI) | No | No | Partial | Low–Med (Win user-mode) | Windows has no universal user-mode DTS/RAPL API without a kernel driver (WinRing0 blocked by Defender). Desktop boards often omit ACPI thermal zones. | HAL Swap (`coretemp`/`k10temp`/`rapl` 100% accurate on Linux) |
| Single/Multi-Core, Int/FP, Sustained Perf | Pure Rust compute kernels | `rayon`, `core_affinity` | No | No | No | Yes | Very High | Background Windows OS/AV tasks add slight variance; mitigate with process priority & idle check. | Core 100% |
| Thermal / Power Throttling & Stability | PDH `% Performance Limit`, clock drop tracking under load | `windows`, pure Rust | No | No | No | Yes | High | Exact PROCHOT/EDP reason flags need MSRs; user-mode infers throttling from sustained clock drops below base/boost envelope. | HAL Swap + Core 100% |
| Reference CPU Performance Comparison | Local offline reference table (normalized by TDP/chassis) | `serde`, pure Rust | No | No | No | Yes | Medium–High | Laptop thin-and-light vs desktop TDP limits vary; comparison must state power/chassis caveats. | Core 100% |

---

## 3. GPU Diagnostics (NVIDIA / AMD / Intel)

| Capability | Windows API / SDK | Rust Crate(s) | Admin | Peripheral | Manual Verify | Auto Test | Accuracy | Hardware & Software Limitations | Bootable Reuse |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| GPU Discovery, VRAM, Driver, PCIe | DXGI `IDXGIAdapter3`, `D3DKMTQueryStatistics`, SetupAPI | `windows`, `wgpu` | No | No | No | Yes | Very High | Hybrid laptops may sleep dGPU (Optimus/Enduro) until a 3D workload wakes it. | HAL Swap (DRM/PCI) |
| NVIDIA Telemetry (Temp, Hotspot, Clock, Power, Fan, PCIe) | `nvml.dll` | `nvml-wrapper` | No | No | No | Yes | Very High | Requires installed NVIDIA driver; consumer GeForce blocks some ECC/power fields. | Core 100% (`nvml` on Linux too) |
| AMD Telemetry (Temp, Hotspot, Mem Temp, Clock, Power, Fan) | `amdadlx64.dll` (ADLX) | `adlx` | No | No | No | Yes | Very High | Requires AMD Adrenalin/ADLX runtime; legacy pre-Polaris cards unsupported. | HAL Swap (`amdgpu` sysfs) |
| Intel Telemetry (Clock, Power, Temp, Usage) | `ControlLib.dll` (IGCL) + DXGI/D3DKMT fallback | Custom FFI (`libloading`), `windows` | No | No | No | Yes | Medium–High | Older Intel Gen6–11 iGPUs lack full IGCL sensor coverage; fallback reports DXGI/D3DKMT usage only. | HAL Swap (`i915`/`xe` sysfs) |
| 2D / 3D Rendering, Benchmark & Frame Time | DirectX 12 / Vulkan via `wgpu` + `winit` | `wgpu`, `winit` | No | No | Visual check for artifacts | Yes | Very High | Needs functional GPU driver; Microsoft Basic Display Adapter limits 3D tests. | Core 100% (`wgpu` Vulkan) |
| VRAM Integrity Test | `wgpu` buffer pattern write/compute verify/readback | `wgpu` | No | No | No | Yes | Medium | OS/WDDM reserves portion of VRAM and virtualizes allocations; catches gross bit errors/crashes, not 100% physical VRAM cells. | Core 100% (better on Linux DRM) |
| GPU Stress Test, Safety Cutoff & Cooling Estimation | `wgpu` shader load + NVML/ADLX/IGCL polling + Event Log 4101 | `wgpu`, vendor crates, `windows` | No | No | Consent required | Yes | High (with sensors) | Cooling degradation estimation states confidence & reasons; never asserts dust/paste without inspection. | Core 100% |

---

## 4. RAM Diagnostics

| Capability | Windows API | Rust Crate(s) | Admin | Peripheral | Manual Verify | Auto Test | Accuracy | Hardware & Software Limitations | Bootable Reuse |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| Capacity, Per-DIMM, DDR Type, Speed, Slots, ECC | `GetSystemFirmwareTable('RSMB')` (Type 16/17), `Win32_PhysicalMemory` | `smbioslib`, `wmi`, `windows` | No | No | No | Yes | High | Soldered LPDDR often omits individual slot serials; Dual-Channel inferred from populated channels. | HAL Swap (SMBIOS identical) |
| Bandwidth & Latency Curve | Pure Rust multi-thread SIMD/pointer-chase | `rayon`, `core_affinity` | No | No | No | Yes | High | OS background activity & CPU cache prefetchers require large (>L3) buffers and multiple passes. | Core 100% |
| User-Mode Memory Integrity Test | `VirtualAlloc` + `VirtualLock` + pattern verification | `windows`, pure Rust | No | No | No | Yes | **Limited (Low–Med)** | **Critical:** Windows virtual memory cannot test OS/kernel-locked RAM or guarantee physical coverage; explicitly warns Bootable Edition is needed for deep RAM verification. | Core 100% (far higher coverage in Bootable) |

---

## 5. Storage Diagnostics (SATA HDD/SSD, NVMe, External)

| Capability | Windows API | Rust Crate(s) | Admin | Peripheral | Manual Verify | Auto Test | Accuracy | Hardware & Software Limitations | Bootable Reuse |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| Model, Serial, Capacity, FW, Interface | `IOCTL_STORAGE_QUERY_PROPERTY`, WMI `MSFT_PhysicalDisk` | `windows`, `wmi` | No (most fields) | External if testing external | No | Yes | Very High | RAID/IRST controllers may mask individual drive model/serials. | HAL Swap (`/dev/nvme*`, `/dev/sd*`) |
| SMART & NVMe Health Logs (POH, Wear, Spare, Errors, Temp) | `IOCTL_STORAGE_PROTOCOL_SPECIFIC_DATA` (NVMe), `IOCTL_ATA_PASS_THROUGH` / `SMART_RCV_DRIVE_DATA` (SATA), `IOCTL_SCSI_PASS_THROUGH` (USB SAT) | `windows` | **Yes** | External if testing external | No | Yes | Very High | Blocked by standard user perms, cheap USB-SATA bridges without SAT, or hardware RAID. Exact block reason must be reported. | HAL Swap |
| Non-Destructive Perf Benchmark (Seq R/W, 4K Rand R, Latency) | `CreateFileW` (`FILE_FLAG_NO_BUFFERING \| FILE_FLAG_WRITE_THROUGH`) on temp file | `windows`, std | No (on writable vol) | No | No | Yes | High | Requires sufficient free disk space (e.g., 2 GB temp file); SLC cache on TLC/QLC SSDs affects sustained write speed. | Core 100% |

---

## 6. Battery & Charger Diagnostics

| Capability | Windows API | Rust Crate(s) | Admin | Peripheral | Manual Verify | Auto Test | Accuracy | Hardware & Software Limitations | Bootable Reuse |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| Design/Full/Current Capacity, Cycles, Voltage, Temp, Rate, Wear | `IOCTL_BATTERY_QUERY_TAG` / `_INFORMATION` / `_STATUS`, `powercfg /batteryreport /xml` | `windows`, `quick-xml` | No (report usually standard user) | Charger for charge test | Plug/unplug check | Yes | High | Many cheap aftermarket batteries omit temperature or cycle count (`0` or unsupported); report missing fields honestly. | HAL Swap (`/sys/class/power_supply/BAT*`) |
| Charge/Discharge Stability & Sudden Drop Detection | Periodic `IOCTL_BATTERY_QUERY_STATUS` sampling | `windows`, pure Rust | No | Charger | Yes (unplug/replug) | Partial | High | Requires time window (e.g., 2–5 min discharge/charge); sudden drop test detects abnormal voltage/SoC cliffs. | Core 100% + HAL |
| AC Adapter Detection & Adequacy | `GetSystemPowerStatus`, Battery ChargeRate, WMI/UCSI (if exposed) | `windows` | No | Charger | Yes | Partial | Medium | Windows does **not** expose OEM charger authenticity or exact PD wattage on most laptops; never claim OEM without cryptographic/EC evidence. | HAL Swap |

---

## 7. Display Diagnostics

| Capability | Windows API | Rust Crate(s) | Admin | Peripheral | Manual Verify | Auto Test | Accuracy | Hardware & Software Limitations | Bootable Reuse |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| Resolution, Refresh Rate, Color Depth, HDR, Connection Type, EDID | `QueryDisplayConfig`, `IDXGIOutput6`, EDID Registry | `windows` | No | External monitor if testing external | No | Yes | Very High | HDR capability vs HDR currently enabled in Windows Settings must be distinguished. | HAL Swap (DRM/EDID) |
| Brightness Control Check | DXVA2 `Get/SetMonitorBrightness` (DDC/CI), WMI `WmiMonitorBrightness` | `windows`, `wmi` | No | No | Visual verify | Yes | High | External monitors often disable DDC/CI in OSD settings. | HAL Swap (`/sys/class/backlight`) |
| Dead/Stuck/Bright Pixel, Bleeding, Uniformity, Banding, Ghosting | Fullscreen borderless window (Tauri / `wgpu` surface) | `wgpu`/`winit` or WebGL2 | No | No | **Yes** (click defective pixels) | Visual pattern only | User-dependent | Software cannot physically see panel defects without a camera; clickable coordinate map captures exact proof. | Core 100% |

---

## 8. Keyboard, Touchpad & Mouse Diagnostics

| Capability | Windows API | Rust Crate(s) | Admin | Peripheral | Manual Verify | Auto Test | Accuracy | Hardware & Software Limitations | Bootable Reuse |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| Per-Key, Modifiers, Numpad, Media, Release, Repeat, Stuck, Simultaneous (NKRO) | Raw Input (`RIM_TYPEKEYBOARD`) + `WM_KEYDOWN`/`KEYUP` | `windows` | No | External KB if testing external | **Yes** | Assisted | High | `Fn` key itself is intercepted by laptop EC and rarely emits a scancode; OS-intercepted keys (`Win+L`, `Ctrl+Alt+Del`) noted as restricted. | HAL Swap (`evdev`) |
| Touchpad Cursor, Clicks, Tap, Multi-Touch, Gestures, Palm Rejection | Raw HID Digitizer (`UsagePage 0x0D, Usage 0x05`) + `HidP_*` + `WM_POINTER` | `windows` | No | No | **Yes** | Assisted | High (PTP) / Med (Legacy) | Non-Precision (legacy PS/2) touchpads only emit mouse deltas; multi-finger/palm bits require Precision Touchpad HID reports. | HAL Swap (`libinput`/`evdev`) |
| Mouse Buttons, Vertical/Horiz Scroll, Double-Click, Tracking | Raw Input (`RIM_TYPEMOUSE`, `RAWMOUSE`) | `windows` | No | Mouse | **Yes** | Assisted | Very High | Horizontal tilt wheel varies by mouse model (`RI_MOUSE_HWHEEL`). | HAL Swap (`evdev`) |

---

## 9. Audio & Webcam Diagnostics

| Capability | Windows API | Rust Crate(s) | Admin | Peripheral | Manual Verify | Auto Test | Accuracy | Hardware & Software Limitations | Bootable Reuse |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| Audio Output (Speakers, L/R, Sweep, Tone) | WASAPI via `cpal` + `IMMDeviceEnumerator` | `cpal`, `windows` | No | Headphones/speakers for jack | **Yes** (hear L/R) | Signal gen: Yes | High | Software confirms DAC/driver playback; human confirms physical speaker crackle/L-R balance. | Core 100% (`cpal` ALSA/PipeWire) |
| Microphone Input, Playback, Clipping Detection | WASAPI input via `cpal` | `cpal`, pure Rust DSP | No | Ext mic for mic jack | **Yes** (consent + listen) | Level/clip: Yes | High | **Privacy:** Mic access requires explicit click + Windows microphone privacy permission enabled. Zero auto-save. | Core 100% |
| Webcam Detection, Preview, Res, FPS, Focus, Exposure, Stability, Switching | Microsoft Media Foundation (MSMF) / WinRT `MediaFrameSourceGroup` | `nokhwa` (`input-native`), `windows` | No | Ext webcam if no internal | **Yes** (visual check) | Stream/FPS: Yes | High | **Privacy:** Windows Camera privacy toggle or physical privacy shutter blocks frames (`All-Black` detector warns user). | HAL Swap (`nokhwa` V4L2) |

---

## 10. Ports, USB, Network & Connectivity

| Capability | Windows API | Rust Crate(s) | Admin | Peripheral | Manual Verify | Auto Test | Accuracy | Hardware & Software Limitations | Bootable Reuse |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| USB-A / USB-C / USB4 / TB Enumeration & Speed Check | `IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX_V2`, `nusb`, `WM_DEVICECHANGE`, SetupAPI | `nusb`, `windows` | No | **Yes** (USB drive / hub) | Port matching | Yes (on plug) | High | Windows doesn't always know *which physical port* is which without ACPI `_PLD`; interactive prompt guides per-port plug-in + safe temp file R/W test. | HAL Swap (`nusb` + `udev`) |
| USB-C Data vs DP Alt Mode vs Power Delivery | `QueryDisplayConfig` (DP Alt), USB tree (Data), Battery ChargeRate (PD) | `windows` | No | **Yes** (USB-C drive, monitor, PD charger) | Partial | Partial | Medium–High | Full PD contract voltage/current negotiation is often hidden from Windows user mode unless UCSI debug driver exposes it. | HAL Swap (`typec` sysfs) |
| HDMI / DP / MiniDP | `QueryDisplayConfig`, `IDXGIOutput`, `WM_DISPLAYCHANGE` | `windows` | No | **Yes** (Monitor/TV) | **Yes** (confirm picture) | Signal detect: Yes | Very High | Audio-over-HDMI verified via WASAPI endpoint arrival. | HAL Swap (DRM connectors) |
| SD / microSD Card Reader | `IOCTL_STORAGE_QUERY_PROPERTY`, `WM_DEVICECHANGE` | `windows` | No | **Yes** (SD/microSD card) | No | Yes (temp file R/W) | High | Some internal PCIe card readers only appear in Device Manager once a card is inserted. | HAL Swap |
| 3.5mm Audio / Headphone / Mic Jacks | `IMMDeviceEnumerator`, `IKsJackDescription` | `windows` | No | **Yes** (Headset/mic) | **Yes** | Jack sense: Partial | Medium–High | Realtek/Conexant drivers sometimes bundle combo jack detection or disable jack-sense polling; manual verify fallback provided. | HAL Swap (ALSA jack sense) |
| Ethernet Link, Speed, IP, Gateway, DNS, Packet Loss, Local Throughput | `GetIfTable2`, `GetAdaptersAddresses`, `IcmpSendEcho`, TCP/UDP sockets | `windows`, `tokio` | No | **Yes** (LAN cable + router) | No | Yes | Very High | Local throughput requires a local LAN peer/iperf-style target or tests gateway RTT/loss separately from internet. | Core 100% + HAL |
| Wi-Fi Adapter, Standards, RSSI, Link Speed, Local vs Internet | Native Wifi API (`WlanOpenHandle`, `WlanQueryInterface`, `WlanGetAvailableNetworkList`) | `windows` | No | Wi-Fi AP | No | Yes | Very High | Location permission in Win11 may be required for `WlanGetAvailableNetworkList` SSID scan! Warn user clearly if denied. | HAL Swap (`nl80211`) |
| Bluetooth Radio & Pairing Test | WinRT `Windows.Devices.Bluetooth`, `DeviceWatcher` | `windows` | No | **Yes** (BT headset/mouse) | **Yes** (pair/confirm) | Discovery: Yes | High | Requires Bluetooth radio enabled; actual audio/HID pass verified via paired device arrival. | HAL Swap (BlueZ) |

---

## 11. Cooling, Sensors, Firmware, Security, OS, Physical & Additional Hardware

| Capability | Windows API | Rust Crate(s) | Admin | Peripheral | Manual Verify | Auto Test | Accuracy | Hardware & Software Limitations | Bootable Reuse |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| Cooling & Thermal Classification (6 States) | Aggregated CPU/GPU/SSD/Battery temps + clocks + fan RPM (if exposed) | Pure Rust analysis | Optional | No | When sensors missing | Yes | High (laptops w/ sensors) / Limited (no fan RPM) | Never guesses dust/paste; reports `Insufficient Sensor Data` or `Manual Inspection Required` if fan/CPU sensors absent. | Core 100% |
| Sensors (ALS, Accel, Gyro, Mag, Lid/Hall, Fingerprint, IR Cam) | WinRT `Windows.Devices.Sensors`, `WinBioEnumBiometricUnits`, `RegisterPowerSettingNotification` | `windows` | No | Physical tilt/lid/finger | **Yes** | Partial | High | Many desktops & budget laptops lack motion/ALS sensors -> classified `NOT AVAILABLE` (not `FAIL`). | HAL Swap (`iio`/fprintd) |
| Firmware & Security (UEFI, Secure Boot, TPM, Virt, BitLocker, Defender, Firewall) | `GetFirmwareType`, Registry/WMI (`Win32_Tpm`, `Win32_EncryptableVolume`), `Tbsi_GetDeviceInfo`, `INetFwPolicy2` | `windows`, `wmi` | Optional (`Yes` for BitLocker/WMI TPM) | No | No | Yes (Read-Only) | Very High | **Never modifies firmware.** Standard user uses TBS/Registry where possible; elevated probe fetches full TPM/BitLocker status. | Partial (UEFI/TPM yes; Defender/BitLocker Win-only) |
| OS & Drivers (Build, Activation, DevMgr Errors, Event Logs BSOD/41/WHEA, FS/Disk) | `RtlGetVersion`, `SetupAPI`, `EvtQuery` (`wevtapi`), `GetDiskFreeSpaceExW` | `windows`, `wmi` | Optional | No | No | Yes | Very High | Clearly separates software/driver faults (Code 28/43, corrupt Windows Update) from hardware WHEA/disk errors. | Partial (Windows-specific) |
| Physical Inspection (17 Items + Severity + Notes + Photos) | Local file picker / optional consent-based camera capture | `rusqlite`, `image` | No | Optional camera | **Yes (100% user)** | No | User-driven | Strictly manual technician workflow; photos stored locally as linked evidence. | Core 100% |
| Refurbishment & Hardware History Assessment | Pure Rust correlation engine (SMBIOS, SMART POH/TBW, Battery cycles, Physical marks) | Pure Rust | No | No | Optional repair docs | Yes | Probabilistic | Must output `{evidence, confidence, explanation, error_margin, followup}`. Never states unverified service history as fact. | Core 100% |
| Optical Drive / Sleep-Wake / Hibernate / Power Button / Docking | `RegisterPowerSettingNotification`, `IOCTL_STORAGE_CHECK_VERIFY`, `WM_POWERBROADCAST` | `windows` | No | Disc / Dock | **Yes** | Partial | Medium–High | Sleep/Resume test registers wake timestamp & checks post-resume device errors (e.g. Wi-Fi/touchpad Code 43 after Modern Standby). | HAL Swap |

---

## 12. Engines: Benchmark, Stress, Scoring, Reporting, Storage & Privacy

| Module | Implementation / Crate(s) | Admin | Hardware/Software Limitations | Bootable Reuse |
| :--- | :--- | :--- | :--- | :--- |
| **Benchmark & Stress Engine** | Pure Rust scheduler (`tokio` + `rayon` + `wgpu` + temp-file I/O). Enforces mutual exclusion (never runs overlapping CPU/GPU/Storage tests that skew scores unless specifically configured as Combined Thermal Stress), user consent dialog, and thermal safety cutoffs. | No | Requires temperature telemetry for auto thermal cutoff; if unavailable, displays warning & enforces strict max duration cap. | Core 100% |
| **Scoring Engine** | Pure Rust deterministic weighted evaluator (12 configurable categories, 8 distinct indices). Enforces non-masking critical issue flags and separates `Inspection Completeness` from `Overall Health Score`. | No | Scores degrade conservatively on `SKIPPED`/`NOT_TESTED` in Completeness without falsely penalizing Health as hardware failure. | Core 100% |
| **Report Generator** | `typst` / `typst-pdf` (or `krilla`) for print-grade PDF, `minijinja` for self-contained HTML, `serde_json` for JSON, `csv` for CSV. Includes serial/PII redaction toggle. | No | Zero external font/network dependencies; Inter font bundled inside binary/assets. | Core 100% |
| **Session & Evidence Manager** | `rusqlite` (`bundled` SQLite, WAL mode, transactional migrations, crash recovery, JSON/ZIP session export/import/backup). Evidence SHA-256 integrity hashes. | No | All data stays strictly local. | Core 100% |
