import React from "react";
import { RefreshCw } from "lucide-react";
import type { SystemInventory } from "../types/domain";

interface HardwareOverviewViewProps {
  inventory: SystemInventory | null;
  scanning: boolean;
  onRefresh: () => void;
}

const fmtBytesGb = (bytes: number | null) =>
  bytes != null ? `${(bytes / 1_000_000_000).toFixed(1)} GB` : "Unknown";

export const HardwareOverviewView: React.FC<HardwareOverviewViewProps> = ({
  inventory,
  scanning,
  onRefresh,
}) => {
  if (!inventory) {
    return (
      <div className="card stack-md">
        <div>
          <div className="card-title">Hardware Overview</div>
          <div className="metric-sub">
            No hardware inventory has been captured yet. Click below to run a live offline Windows hardware scan.
          </div>
        </div>
        <div>
          <button className="btn btn-primary" onClick={onRefresh} disabled={scanning}>
            <RefreshCw size={15} className={scanning ? "spin" : ""} />
            {scanning ? "Scanning..." : "Scan System Hardware"}
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="stack-md">
      <div className="row-wrap" style={{ justifyContent: "space-between" }}>
        <div className="metric-sub">
          Captured at {new Date(inventory.captured_at).toLocaleString()} · Sources:{" "}
          {inventory.system.sources.join(", ")}
        </div>
        <button className="btn" onClick={onRefresh} disabled={scanning}>
          <RefreshCw size={14} className={scanning ? "spin" : ""} />
          {scanning ? "Rescanning..." : "Rescan Hardware"}
        </button>
      </div>

      <div className="grid-2">
        <div className="card">
          <div className="card-title">System, Motherboard &amp; BIOS</div>
          <table className="kv-table">
            <tbody>
              <tr><th>Manufacturer</th><td>{inventory.system.manufacturer ?? "Unavailable"}</td></tr>
              <tr><th>Model / SKU</th><td>{inventory.system.model ?? "Unavailable"} {inventory.system.sku ? `(${inventory.system.sku})` : ""}</td></tr>
              <tr><th>Serial Number</th><td className="mono">{inventory.system.serial_number ?? "Unavailable / OEM Omitted"}</td></tr>
              <tr><th>Chassis</th><td>{inventory.system.chassis_type ?? "Unknown"}</td></tr>
              <tr><th>Motherboard</th><td>{inventory.motherboard.manufacturer ?? "?"} {inventory.motherboard.product ?? "Unknown"}</td></tr>
              <tr><th>Board Serial</th><td className="mono">{inventory.motherboard.serial_number ?? "Unavailable"}</td></tr>
              <tr><th>BIOS / UEFI</th><td>{inventory.bios.vendor ?? "?"} · {inventory.bios.version ?? "?"} ({inventory.bios.release_date ?? "N/A"})</td></tr>
              <tr><th>Boot Mode</th><td><span className="badge badge-info">{inventory.bios.firmware_mode}</span></td></tr>
            </tbody>
          </table>
        </div>

        <div className="card">
          <div className="card-title">Processor (CPU)</div>
          <table className="kv-table">
            <tbody>
              <tr><th>Brand</th><td>{inventory.cpu.brand ?? "Unknown"}</td></tr>
              <tr><th>Vendor</th><td>{inventory.cpu.vendor ?? "Unknown"}</td></tr>
              <tr><th>Cores / Threads</th><td>{inventory.cpu.physical_cores ?? "?"} Physical / {inventory.cpu.logical_threads ?? "?"} Logical</td></tr>
              <tr><th>Base / Max Clock</th><td>{inventory.cpu.base_clock_mhz ?? "?"} MHz / {inventory.cpu.max_clock_mhz ?? "?"} MHz</td></tr>
              <tr><th>Cache (L1/L2/L3)</th><td>{inventory.cpu.l1_cache_kb ?? "?"} KB / {inventory.cpu.l2_cache_kb ?? "?"} KB / {inventory.cpu.l3_cache_kb ?? "?"} KB</td></tr>
              <tr><th>Virtualization</th><td>Supported: {String(inventory.cpu.virtualization_supported ?? "Unknown")} · Firmware Enabled: {String(inventory.cpu.virtualization_enabled_in_firmware ?? "Unknown")}</td></tr>
              <tr><th>ISA Extensions</th><td className="mono">{inventory.cpu.isa_features.join(", ") || "None"}</td></tr>
            </tbody>
          </table>
        </div>
      </div>

      <div className="grid-2">
        <div className="card">
          <div className="card-title">Graphics Adapters ({inventory.gpus.length})</div>
          {inventory.gpus.length === 0 ? (
            <div className="metric-sub">No DXGI graphics adapters reported.</div>
          ) : (
            <table className="kv-table">
              <thead>
                <tr><th>Adapter</th><th>Kind</th><th>VRAM</th><th>Driver</th></tr>
              </thead>
              <tbody>
                {inventory.gpus.map((g, idx) => (
                  <tr key={idx}>
                    <td>{g.name} <span className="metric-sub">({g.vendor})</span></td>
                    <td><span className="badge badge-neutral">{g.kind}</span></td>
                    <td>{g.dedicated_vram_mb != null ? `${g.dedicated_vram_mb} MB` : "N/A"}</td>
                    <td className="mono">{g.driver_version ?? "N/A"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>

        <div className="card">
          <div className="card-title">Memory (RAM) — {inventory.memory.total_physical_mb ?? "?"} MB</div>
          <div className="metric-sub" style={{ marginBottom: 8 }}>
            Slots: {inventory.memory.populated_slots}/{inventory.memory.total_slots ?? "?"} populated ·{" "}
            {inventory.memory.channel_mode_hint ?? "Channel mode unknown"} · ECC:{" "}
            {inventory.memory.ecc_supported ? "Yes" : "No"}
          </div>
          <table className="kv-table">
            <thead>
              <tr><th>Slot</th><th>Size</th><th>Type</th><th>Speed</th><th>Manufacturer</th></tr>
            </thead>
            <tbody>
              {inventory.memory.modules.map((m, idx) => (
                <tr key={idx}>
                  <td className="mono">{m.slot_locator ?? `DIMM ${idx}`}</td>
                  <td>{m.capacity_mb != null ? `${m.capacity_mb} MB` : "?"}</td>
                  <td>{m.memory_type ?? "?"}</td>
                  <td>{m.configured_speed_mts ?? m.max_speed_mts ?? "?"} MT/s</td>
                  <td>{m.manufacturer ?? "Unknown"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>

      <div className="grid-2">
        <div className="card">
          <div className="card-title">Storage Drives ({inventory.storage.length})</div>
          <table className="kv-table">
            <thead>
              <tr><th>Model</th><th>Type</th><th>Interface</th><th>Capacity</th><th>FW</th></tr>
            </thead>
            <tbody>
              {inventory.storage.map((d, idx) => (
                <tr key={idx}>
                  <td>{d.model}</td>
                  <td>{d.media_type ?? "Unknown"}</td>
                  <td>{d.interface_type ?? "Unknown"}</td>
                  <td>{fmtBytesGb(d.capacity_bytes)}</td>
                  <td className="mono">{d.firmware_revision ?? "N/A"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>

        <div className="card">
          <div className="card-title">Displays ({inventory.displays.length}) &amp; Battery</div>
          <table className="kv-table">
            <thead>
              <tr><th>Display</th><th>Resolution</th><th>Refresh</th><th>Primary</th></tr>
            </thead>
            <tbody>
              {inventory.displays.map((disp, idx) => (
                <tr key={idx}>
                  <td>{disp.name}</td>
                  <td>{disp.width_px ?? "?"} × {disp.height_px ?? "?"}</td>
                  <td>{disp.refresh_rate_hz ?? "?"} Hz</td>
                  <td>{disp.is_primary ? "Yes" : "No"}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <div className="metric-sub" style={{ marginTop: 10 }}>
            Battery: {inventory.battery.present
              ? `${inventory.battery.name ?? "Battery"} · Design ${
                  inventory.battery.design_capacity_mwh ?? "?"
                } mWh · Full ${inventory.battery.full_charge_capacity_mwh ?? "?"} mWh · Cycles: ${
                  inventory.battery.cycle_count ?? "N/A"
                }`
              : "No battery detected"}
          </div>
        </div>
      </div>

      <div className="grid-2">
        <div className="card">
          <div className="card-title">Network, USB Controllers, Audio &amp; Webcams</div>
          <table className="kv-table">
            <tbody>
              <tr>
                <th>Network Adapters</th>
                <td>
                  {inventory.network_adapters
                    .filter((n) => n.kind !== "VIRTUAL_OR_TUNNEL")
                    .map((n) => `${n.name} [${n.kind}, ${n.is_up ? "UP" : "DOWN"}]`)
                    .join(" · ") || "None"}
                </td>
              </tr>
              <tr>
                <th>USB Controllers</th>
                <td>{inventory.usb_controllers.map((u) => u.name).join(" · ") || "None"}</td>
              </tr>
              <tr>
                <th>Audio Endpoints</th>
                <td>{inventory.audio_devices.map((a) => `${a.name} (${a.direction})`).join(" · ") || "None"}</td>
              </tr>
              <tr>
                <th>Webcams</th>
                <td>{inventory.webcams.map((w) => w.name).join(" · ") || "None detected"}</td>
              </tr>
              <tr>
                <th>Extra Hardware / Sensors</th>
                <td>
                  {inventory.sensors_and_extras
                    .map((s) => `${s.category}: ${s.name}`)
                    .join(" · ") || "None detected"}
                </td>
              </tr>
            </tbody>
          </table>
        </div>

        <div className="card">
          <div className="card-title">Security, Firmware &amp; PnP Drivers</div>
          <table className="kv-table">
            <tbody>
              <tr><th>TPM</th><td>Present: {String(inventory.security_firmware.tpm_present ?? "Unknown")} · Enabled: {String(inventory.security_firmware.tpm_enabled ?? "Unknown")} · Spec: {inventory.security_firmware.tpm_spec_version ?? "N/A"}</td></tr>
              <tr><th>Secure Boot</th><td>{inventory.security_firmware.secure_boot_enabled == null ? "Unknown" : inventory.security_firmware.secure_boot_enabled ? "Enabled" : "Disabled"}</td></tr>
              <tr><th>BitLocker</th><td>{inventory.security_firmware.bitlocker_status ?? "Requires elevation / Unavailable"}</td></tr>
              <tr><th>Defender RT</th><td>{inventory.security_firmware.defender_enabled == null ? "Unknown" : inventory.security_firmware.defender_enabled ? "Enabled" : "Disabled"}</td></tr>
              <tr><th>OS Activation</th><td>{inventory.platform.os_activation_status ?? "Unknown"}</td></tr>
              <tr>
                <th>PnP Problem Devices</th>
                <td>
                  {inventory.drivers.problem_devices.length === 0
                    ? "None"
                    : inventory.drivers.problem_devices
                        .map((p) => `${p.name} (Code ${p.problem_code})`)
                        .join(", ")}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
};
