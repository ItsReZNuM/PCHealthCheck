# Troubleshooting Guide — PC Health & Refurb Inspector

## 1. Storage SMART Shows `ACCESS_DENIED` or `BLOCKED`
- **Cause**: Windows blocks raw `IOCTL_STORAGE_QUERY_PROPERTY`, `ATA_PASS_THROUGH`, and `NVME_PASS_THROUGH` queries for unprivileged user accounts, certain RAID controllers (e.g., Intel RST/VMD in RAID mode), or USB-to-SATA bridges that strip SMART commands.
- **Resolution**:
  1. Use the **Run Elevated SMART** option in **Diagnostics** to launch `pchc-elevated-probe.exe` via UAC for read-only SMART collection.
  2. If SMART remains blocked under elevation, verify controller mode in BIOS/Device Manager or test USB enclosures individually; the report explicitly records `NOT_AVAILABLE` / `WARNING` with the block reason instead of assuming disk health.

## 2. Wi-Fi Nearby Networks Count Is Empty or Returns Permission Denied
- **Cause**: Starting with Windows 11 24H2, Windows Location privacy policy restricts programmatic Wi-Fi BSSID/SSID scanning unless Location Services are enabled for desktop apps.
- **Resolution**: Check **Windows Settings -> Privacy & security -> Location** if Wi-Fi environment scanning is required, or confirm connected Wi-Fi adapter status and local gateway ICMP connectivity independently.

## 3. Webcam Preview or Microphone Test Fails with Access Denied
- **Cause**: Windows Camera or Microphone privacy toggles are turned off globally or for desktop apps.
- **Resolution**: Enable access in **Windows Settings -> Privacy & security -> Camera / Microphone**, or mark the test `SKIPPED` / record the privacy block without affecting hardware discovery.

## 4. CPU Package Temperature or Fan RPM Reports `N/A`
- **Cause**: Windows does not expose a standard user-mode MSR/EC interface for per-core temperatures or motherboard SuperIO fan tachometers across all OEMs. ACPI thermal zones are frequently absent on desktops or inside VMs.
- **Resolution**: The Thermal & Cooling module automatically falls back to GPU telemetry (`NVML` / `DXGI`) and cooling behavior classification without inventing fake `0°C` readings. Physical verification in BIOS/UEFI or future Bootable Edition `hwmon` sensors covers systems lacking Windows ACPI thermal exposure.

## 5. Desktop Starts with `Session Recovery Notice` (`INTERRUPTED`)
- **Cause**: A prior inspection session exited unexpectedly (crash, forced termination, or power loss) while in `IN_PROGRESS` state.
- **Resolution**: SQLite WAL crash recovery preserves all committed diagnostic outcomes, temperature samples, and physical inspection notes up to the moment of exit. Open **Inspection History** and reopen the interrupted session to continue.

## 6. WebView2 Runtime Missing on Legacy Windows 10
- **Cause**: Older offline Windows 10 builds may not include the Evergreen Microsoft Edge WebView2 Runtime.
- **Resolution**: Install Microsoft's Evergreen WebView2 Standalone Installer before launching `pchc-desktop.exe`.

## 7. Logs & Crash Diagnostics Location
- Structured daily rotating logs are written locally next to the configured `logs/` directory shown in **Settings -> Local Storage & Privacy**.
