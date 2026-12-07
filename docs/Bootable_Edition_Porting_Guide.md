# Bootable Edition Porting Guide

## 1. Architectural Readiness Summary
PC Health & Refurb Inspector isolates all Windows-specific API calls inside `crates/pchc-platform-windows` and `crates/pchc-elevated-probe`. Every domain, diagnostic, stress, scoring, reporting, persistence, and orchestration crate compiles without Windows API dependencies:

- **OS-Agnostic Crates (Zero Windows APIs):**
  - `pchc-core` — Domain types, 8-state `TestStatus`, 12 `InspectionCategory` weights, workflow definitions, and scoring/report models.
  - `pchc-hal` — Four `async_trait` hardware abstraction contracts (`HardwareDiscoveryHal`, `PlatformTelemetryHal`, `InteractivePeripheralHal`, `SystemAuditHal`).
  - `pchc-diagnostics` — Pure-Rust CPU/GPU/RAM/Storage/Battery/Thermal diagnostic logic & refurbishment correlation engine.
  - `pchc-stress` — Workload scheduler, conflict mutex, thermal watchdog, sleep-gap classifier, and `wgpu`/`winit` viewport.
  - `pchc-scoring` — 12-category weighted scoring engine & critical failure non-masking rules.
  - `pchc-report` — Print-grade PDF (`printpdf`), HTML, JSON, CSV generators and PII/serial redaction.
  - `pchc-storage` — Embedded SQLite WAL repository, migrations, crash recovery, and portable `.pchc.json` bundles.
  - `pchc-app-core` — UI-agnostic `AppFacade` orchestrating sessions, logging, evidence hashing, and diagnostics over `Arc<dyn ...Hal>`.

## 2. Target Crate Layout for Bootable Edition

1. Add `crates/pchc-platform-linux` implementing the four `pchc-hal` traits.
2. Add `apps/pchc-bootable-kiosk` hosting an `egui` (`eframe` / `winit` over DRM/KMS or Wayland/X11) kiosk UI directly bound to `pchc_app_core::AppFacade`.

## 3. HAL Implementation Mapping (`pchc-platform-linux`)

| HAL Trait / Capability | Windows Implementation (`pchc-platform-windows`) | Linux Bootable Replacement (`pchc-platform-linux`) |
| :--- | :--- | :--- |
| `HardwareDiscoveryHal::is_bootable_environment` | Returns `false` | Return `true` |
| System / BIOS / DIMM SMBIOS (`RSMB`) | `GetSystemFirmwareTable` + `smbios-lib` | Read `/sys/firmware/dmi/tables/DMI` + `smbios-lib` |
| CPU Topology, Clocks & Temp | `raw-cpuid`, PDH, WMI ACPI ThermalZone | `raw-cpuid`, `/sys/devices/system/cpu/*`, `hwmon` (`coretemp` / `k10temp`) |
| GPU Telemetry & Display | DXGI, `nvml-wrapper`, Win32 `QueryDisplayConfig` | DRM/KMS (`libdrm` / `/sys/class/drm`), `nvml-wrapper` (Linux), `amdgpu` `hwmon` |
| Storage SMART (No UAC needed as root) | `pchc-elevated-probe` (`IOCTL_STORAGE_*`) | Direct `/dev/nvme*` (`NVME_IOCTL_ADMIN_CMD`) & `/dev/sd*` (`SG_IO` / `HDIO_DRIVE_CMD`) |
| Battery & Power | `IOCTL_BATTERY_*` + `powercfg` XML | `/sys/class/power_supply/BAT*/*` & `AC*` |
| Thermal & Fan RPM | GPU fan + ACPI zone | Direct `/sys/class/hwmon/hwmon*/temp*_input` and `fan*_input` |
| USB & Peripheral Hotplug | `WM_DEVICECHANGE` + SetupAPI | `udev` / `netlink` socket + `/sys/bus/usb/devices/*` |
| Input (Keyboard / Touchpad / Mouse) | Win32 Raw Input / HID | `/dev/input/event*` via `evdev` |
| Audio & Webcam | `cpal` (WASAPI) + Media Foundation (`nokhwa`) | `cpal` (ALSA/PipeWire) + `v4l2` (`nokhwa` V4L2 backend) |
| Network & Bluetooth | Win32 `wlanapi` + `IcmpSendEcho` + WinRT BT | `nl80211` / `wpa_supplicant` + ICMP raw socket + BlueZ D-Bus |
| Firmware & Security | Read-only Registry / WMI / Event Logs | `/sys/firmware/efi/efivars`, `/sys/class/tpm/tpm0`, `dmidecode` / `dmesg` |
| Physical RAM Testing | User-mode bounded buffer (with caveat) | Bare-metal `mlockall` / hugepage / early initramfs multi-pass pattern sweep |

## 4. Packaging a UEFI Bootable Live-USB Image
1. Compile `pchc-bootable-kiosk` statically or against minimal glibc/musl target (`x86_64-unknown-linux-gnu` or `-musl`).
2. Bundle Linux kernel (with `nvme`, `ahci`, `usb_storage`, `drm`, `iwlwifi`, `btusb`, `uvcvideo`, `snd_hda_intel`, `hwmon` drivers) + minimal initramfs auto-launching `pchc-bootable-kiosk` on TTY1 / DRM-KMS.
3. Include FAT32 EFI System Partition (`\EFI\BOOT\BOOTX64.EFI` via `systemd-boot` or `GRUB2`) and a writable persistent data partition (`PCHCDATA`) for SQLite sessions and exported reports.
4. Provide a bridge workflow using existing `.pchc.json` export/import so Windows and Bootable inspection sessions can be merged cleanly.
