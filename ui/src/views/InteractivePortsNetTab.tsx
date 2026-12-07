import React, { useState } from "react";
import { RefreshCw, Wifi } from "lucide-react";
import { PeripheralGuideCard } from "../components/PeripheralGuideCard";
import type {
  LocalNetworkPingResult,
  MountedVolumeInfo,
  NetworkEnvironmentSnapshot,
  PeripheralGuide,
  PortKind,
  TestStatus,
  UsbPortTopologyEntry,
} from "../types/domain";

interface InteractivePortsNetTabProps {
  mode: "ports" | "network";
  portGuides: Array<[PortKind, PeripheralGuide]>;
  volumes: MountedVolumeInfo[];
  usbPorts: UsbPortTopologyEntry[];
  netSnapshot: NetworkEnvironmentSnapshot | null;
  onRefreshPorts: () => Promise<void>;
  onVerifyRemovableVolume: (rootPath: string) => Promise<string>;
  onRefreshNetwork: () => Promise<void>;
  onPingGateway: (ip: string) => Promise<LocalNetworkPingResult>;
  onProbeInternet: () => Promise<LocalNetworkPingResult>;
  onRecordPortStatus: (kind: PortKind, guide: PeripheralGuide, status: TestStatus) => Promise<void>;
  onRecordNetResult: (
    moduleId: string,
    targetKey: string,
    status: TestStatus,
    summary: string,
    details: Record<string, unknown>
  ) => Promise<void>;
}

export const InteractivePortsNetTab: React.FC<InteractivePortsNetTabProps> = ({
  mode,
  portGuides,
  volumes,
  usbPorts,
  netSnapshot,
  onRefreshPorts,
  onVerifyRemovableVolume,
  onRefreshNetwork,
  onPingGateway,
  onProbeInternet,
  onRecordPortStatus,
  onRecordNetResult,
}) => {
  const [portStatuses, setPortStatuses] = useState<Record<string, TestStatus>>({});
  const [volumeTestLog, setVolumeTestLog] = useState<string | null>(null);
  const [lanPing, setLanPing] = useState<LocalNetworkPingResult | null>(null);
  const [inetPing, setInetPing] = useState<LocalNetworkPingResult | null>(null);
  const [customIp, setCustomIp] = useState("");
  const [netError, setNetError] = useState<string | null>(null);

  if (mode === "ports") {
    const removableVols = volumes.filter((v) => v.drive_type === "Removable");
    const connectedUsbCount = usbPorts.filter((u) => u.connection_status !== "Empty").length;

    return (
      <div className="stack-md">
        <div className="card stack-sm">
          <div className="row-wrap" style={{ justifyContent: "space-between" }}>
            <div>
              <div className="card-title" style={{ margin: 0 }}>
                Live USB Hub Topology &amp; Removable Media
              </div>
              <div className="metric-sub">
                {usbPorts.length} hub ports enumerated ({connectedUsbCount} active) ·{" "}
                {removableVols.length} removable volume(s) mounted
              </div>
            </div>
            <button className="btn" onClick={onRefreshPorts}>
              <RefreshCw size={14} /> Refresh Plugged Devices
            </button>
          </div>

          {removableVols.length > 0 && (
            <div className="stack-sm">
              {removableVols.map((v) => (
                <div key={v.root_path} className="row-wrap" style={{ justifyContent: "space-between" }}>
                  <span className="mono">
                    {v.root_path} [{v.label ?? "No Label"}] · {v.file_system ?? "?"} · Free{" "}
                    {v.free_bytes != null ? `${(v.free_bytes / 1e9).toFixed(2)} GB` : "?"}
                  </span>
                  <button
                    className="btn btn-primary"
                    onClick={async () => {
                      const msg = await onVerifyRemovableVolume(v.root_path);
                      setVolumeTestLog(msg);
                    }}
                  >
                    Run Safe Temp File R/W Test
                  </button>
                </div>
              ))}
            </div>
          )}

          {volumeTestLog && (
            <div className="mono" style={{ color: "var(--pass)", fontSize: 12 }}>
              {volumeTestLog}
            </div>
          )}

          {usbPorts.length > 0 && (
            <details>
              <summary style={{ cursor: "pointer", fontSize: 12, color: "var(--accent)" }}>
                Inspect Enumerated USB Hub Ports ({usbPorts.length})
              </summary>
              <table className="kv-table" style={{ marginTop: 8 }}>
                <thead>
                  <tr><th>Hub</th><th>Port</th><th>Status</th><th>Speed</th></tr>
                </thead>
                <tbody>
                  {usbPorts.map((p, idx) => (
                    <tr key={idx}>
                      <td>{p.hub_or_controller}</td>
                      <td>#{p.port_index}</td>
                      <td>{p.connection_status}</td>
                      <td>{p.speed_label}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </details>
          )}
        </div>

        {portGuides.map(([kind, guide]) => {
          const effectiveGuide = {
            ...guide,
            status: portStatuses[kind] ?? guide.status,
          };
          const detectionText =
            (kind === "USB_A" || kind === "USB_C_DATA" || kind === "SD_CARD") &&
            removableVols.length > 0
              ? `Detected removable volume(s): ${removableVols.map((v) => v.root_path).join(", ")}`
              : kind === "ETHERNET" && netSnapshot?.ethernet.some((e) => e.is_up)
              ? "Detected Ethernet Link UP"
              : undefined;

          return (
            <PeripheralGuideCard
              key={kind}
              guide={effectiveGuide}
              detectionLabel={detectionText}
              actionButton={
                <button className="btn" onClick={onRefreshPorts}>
                  <RefreshCw size={13} /> Detect
                </button>
              }
              onMarkStatus={async (st) => {
                setPortStatuses((prev) => ({ ...prev, [kind]: st }));
                await onRecordPortStatus(kind, effectiveGuide, st);
              }}
            />
          );
        })}
      </div>
    );
  }

  // Network & Bluetooth mode
  const detectedGw = netSnapshot?.ethernet.find((e) => e.gateway_ips.length > 0)?.gateway_ips[0] ?? "";

  return (
    <div className="stack-md">
      <div className="card stack-sm">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <div className="card-title" style={{ margin: 0 }}>
            <span>Wi-Fi, Ethernet &amp; Bluetooth Diagnostics</span>
          </div>
          <button className="btn" onClick={onRefreshNetwork}>
            <RefreshCw size={14} /> Refresh Network &amp; BT
          </button>
        </div>

        {netSnapshot && (
          <div className="grid-2">
            <div className="card" style={{ background: "var(--bg-canvas)" }}>
              <div className="card-title">
                <span>Wi-Fi Interfaces ({netSnapshot.wifi.length})</span>
                <Wifi size={14} />
              </div>
              {netSnapshot.wifi.length === 0 ? (
                <div className="metric-sub">No Wi-Fi adapter detected.</div>
              ) : (
                netSnapshot.wifi.map((w, i) => (
                  <div key={i} className="stack-sm" style={{ fontSize: 13 }}>
                    <strong>{w.interface_name}</strong>
                    <div>State: {w.state} · SSID: {w.connected_ssid ?? "Not connected"}</div>
                    <div>
                      Standard: {w.phy_standard ?? "N/A"} · Signal: {w.signal_percent ?? "?"}% ·
                      RX/TX: {w.rx_rate_mbps ?? "?"}/{w.tx_rate_mbps ?? "?"} Mbps
                    </div>
                    {w.permission_note && (
                      <div style={{ color: "var(--warn)", fontSize: 12 }}>{w.permission_note}</div>
                    )}
                  </div>
                ))
              )}
            </div>

            <div className="card" style={{ background: "var(--bg-canvas)" }}>
              <div className="card-title">Ethernet Interfaces ({netSnapshot.ethernet.length})</div>
              {netSnapshot.ethernet.length === 0 ? (
                <div className="metric-sub">No physical Ethernet NIC detected.</div>
              ) : (
                netSnapshot.ethernet.map((e, i) => (
                  <div key={i} className="stack-sm" style={{ fontSize: 13, marginBottom: 8 }}>
                    <strong>{e.name}</strong> ({e.is_up ? "UP" : "DOWN"} · {e.link_speed_mbps ?? "?"} Mbps)
                    <div className="mono" style={{ fontSize: 12 }}>
                      IP: {e.ipv4_addresses.join(", ") || "None"} · GW: {e.gateway_ips.join(", ") || "None"} · DNS:{" "}
                      {e.dns_servers.join(", ") || "None"}
                    </div>
                  </div>
                ))
              )}
            </div>
          </div>
        )}
      </div>

      <div className="card stack-sm">
        <div className="card-title">Local LAN Ping vs Optional Internet Reachability</div>
        <div className="metric-sub">
          Hardware/local network tests run ICMP echo strictly to your local gateway/router without
          requiring internet access. Internet reachability (1.1.1.1) runs only if explicitly clicked.
        </div>
        <div className="row-wrap">
          <input
            className="input"
            style={{ maxWidth: 220 }}
            value={customIp || detectedGw}
            onChange={(e) => setCustomIp(e.target.value)}
            placeholder="Gateway IPv4 (e.g. 192.168.1.1)"
          />
          <button
            className="btn btn-primary"
            onClick={async () => {
              setNetError(null);
              try {
                const target = (customIp || detectedGw).trim();
                if (!target) {
                  setNetError("Enter a local gateway/router IPv4 address first.");
                  return;
                }
                setLanPing(await onPingGateway(target));
              } catch (err) {
                setNetError(err instanceof Error ? err.message : String(err));
              }
            }}
          >
            Test Local Gateway Ping
          </button>
          <button
            className="btn"
            onClick={async () => {
              setNetError(null);
              try {
                setInetPing(await onProbeInternet());
              } catch (err) {
                setNetError(err instanceof Error ? err.message : String(err));
              }
            }}
          >
            Optional: Test Internet (1.1.1.1)
          </button>
        </div>
        {netError && <div className="banner banner-warn">{netError}</div>}
        {lanPing && (
          <div className="mono" style={{ fontSize: 12, color: "var(--pass)" }}>
            LAN ({lanPing.target_ip}): {lanPing.packets_received}/{lanPing.packets_sent} received · Loss{" "}
            {lanPing.packet_loss_pct.toFixed(0)}% · Avg RTT {lanPing.avg_rtt_ms?.toFixed(1) ?? "N/A"} ms
          </div>
        )}
        {inetPing && (
          <div className="mono" style={{ fontSize: 12, color: "var(--accent)" }}>
            Internet ({inetPing.target_ip}): {inetPing.packets_received}/{inetPing.packets_sent} received · Loss{" "}
            {inetPing.packet_loss_pct.toFixed(0)}% · Avg RTT {inetPing.avg_rtt_ms?.toFixed(1) ?? "N/A"} ms
          </div>
        )}

        <div className="row-wrap" style={{ borderTop: "1px solid var(--border-subtle)", paddingTop: 10 }}>
          <button
            className="btn btn-primary"
            onClick={() =>
              onRecordNetResult(
                "network_diagnostics",
                "network",
                "PASS",
                "Network interfaces and local connectivity verified.",
                { netSnapshot, lanPing, inetPing }
              )
            }
          >
            Confirm Network PASS
          </button>
          <button
            className="btn"
            onClick={() =>
              onRecordNetResult(
                "network_diagnostics",
                "network",
                "FAIL",
                "Network adapter or local connectivity failed.",
                { netSnapshot, lanPing }
              )
            }
          >
            Mark FAIL
          </button>
          <button
            className="btn"
            onClick={() =>
              onRecordNetResult(
                "network_diagnostics",
                "network",
                "SKIPPED",
                "Network inspection skipped by user.",
                {}
              )
            }
          >
            Skip
          </button>
        </div>
      </div>

      <div className="card stack-sm">
        <div className="card-title">Bluetooth Radio &amp; Pairing Verification</div>
        <div className="metric-sub">
          Radio Present: <strong>{netSnapshot?.bluetooth.radio_present ? "Yes" : "No"}</strong>{" "}
          {netSnapshot?.bluetooth.radio_name ? `(${netSnapshot.bluetooth.radio_name})` : ""} ·
          Paired Devices: <strong>{netSnapshot?.bluetooth.devices.length ?? 0}</strong>
        </div>
        {netSnapshot?.bluetooth.note && (
          <div className="metric-sub">{netSnapshot.bluetooth.note}</div>
        )}
        {netSnapshot && netSnapshot.bluetooth.devices.length > 0 && (
          <table className="kv-table">
            <thead>
              <tr><th>Device</th><th>Address</th><th>Connected</th><th>Paired</th></tr>
            </thead>
            <tbody>
              {netSnapshot.bluetooth.devices.map((d, i) => (
                <tr key={i}>
                  <td>{d.name}</td>
                  <td className="mono">{d.address}</td>
                  <td>{d.connected ? "Yes" : "No"}</td>
                  <td>{d.paired ? "Yes" : "No"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <div className="metric-sub">
          To verify Bluetooth hardware, put a headset or mouse in pairing mode, pair via Windows Bluetooth
          settings, then click Refresh Network &amp; BT above to confirm detection.
        </div>
        <div className="row-wrap">
          <button
            className="btn btn-primary"
            onClick={() =>
              onRecordNetResult(
                "bluetooth_diagnostics",
                "bluetooth",
                netSnapshot?.bluetooth.radio_present ? "PASS" : "NOT_AVAILABLE",
                netSnapshot?.bluetooth.radio_present
                  ? "Bluetooth radio and device pairing verified."
                  : "No Bluetooth radio present.",
                { bluetooth: netSnapshot?.bluetooth }
              )
            }
          >
            {netSnapshot?.bluetooth.radio_present ? "Confirm Bluetooth PASS" : "Record NOT_AVAILABLE"}
          </button>
          <button
            className="btn"
            onClick={() =>
              onRecordNetResult(
                "bluetooth_diagnostics",
                "bluetooth",
                "FAIL",
                "Bluetooth radio or pairing failed.",
                { bluetooth: netSnapshot?.bluetooth }
              )
            }
          >
            Mark FAIL
          </button>
          <button
            className="btn"
            onClick={() =>
              onRecordNetResult(
                "bluetooth_diagnostics",
                "bluetooth",
                "SKIPPED",
                "Bluetooth pairing check skipped by user.",
                {}
              )
            }
          >
            Skip
          </button>
        </div>
      </div>
    </div>
  );
};
