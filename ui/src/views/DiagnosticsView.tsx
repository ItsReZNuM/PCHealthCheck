import React, { useEffect, useState } from "react";
import { Play, RefreshCw, Shield, Square } from "lucide-react";
import { api } from "../api/tauriClient";
import type {
  CameraDeviceDescriptor,
  DetailedDisplayInfo,
  DiagnosticOutcome,
  InputHardwareCapabilities,
  LiveTelemetrySnapshot,
  ModuleDescriptor,
  MountedVolumeInfo,
  NetworkEnvironmentSnapshot,
  PeripheralGuide,
  PortKind,
  SessionDetail,
  TestStatus,
  UsbPortTopologyEntry,
} from "../types/domain";
import { InteractiveAudioCamTab } from "./InteractiveAudioCamTab";
import { InteractiveDisplayTab } from "./InteractiveDisplayTab";
import { InteractiveInputTab } from "./InteractiveInputTab";
import { InteractivePortsNetTab } from "./InteractivePortsNetTab";

interface DiagnosticsViewProps {
  activeSession: SessionDetail | null;
  modules: ModuleDescriptor[];
  results: DiagnosticOutcome[];
  telemetry: LiveTelemetrySnapshot | null;
  onRefreshTelemetry: () => Promise<void>;
  onRunModule: (moduleId: string, elevatedSmart: boolean) => Promise<void>;
  onRunAll: () => Promise<void>;
  onCancel: () => Promise<void>;
  onOutcomeRecorded: (outcome: DiagnosticOutcome) => void;
  runningModuleId: string | null;
}

type DiagTab = "core" | "display" | "input" | "audio_cam" | "ports" | "network";

const statusBadgeClass = (status: TestStatus) => {
  switch (status) {
    case "PASS":
      return "badge-pass";
    case "FAIL":
      return "badge-fail";
    case "WARNING":
      return "badge-warn";
    case "NOT_AVAILABLE":
    case "NOT_SUPPORTED":
    case "SKIPPED":
    case "NOT_TESTED":
      return "badge-neutral";
    case "USER_VERIFICATION_REQUIRED":
      return "badge-info";
  }
};

export const DiagnosticsView: React.FC<DiagnosticsViewProps> = ({
  activeSession,
  modules,
  results,
  telemetry,
  onRefreshTelemetry,
  onRunModule,
  onRunAll,
  onCancel,
  onOutcomeRecorded,
  runningModuleId,
}) => {
  const [tab, setTab] = useState<DiagTab>("core");
  const [elevatedPromptVisible, setElevatedPromptVisible] = useState(false);

  // Phase 4 state
  const [displays, setDisplays] = useState<DetailedDisplayInfo[]>([]);
  const [inputCaps, setInputCaps] = useState<InputHardwareCapabilities | null>(null);
  const [cameras, setCameras] = useState<CameraDeviceDescriptor[]>([]);
  const [portGuides, setPortGuides] = useState<Array<[PortKind, PeripheralGuide]>>([]);
  const [volumes, setVolumes] = useState<MountedVolumeInfo[]>([]);
  const [usbPorts, setUsbPorts] = useState<UsbPortTopologyEntry[]>([]);
  const [netSnap, setNetSnap] = useState<NetworkEnvironmentSnapshot | null>(null);

  useEffect(() => {
    void loadInteractiveInitial();
  }, []);

  const loadInteractiveInitial = async () => {
    const [disp, inp, cams, guides, vols, usb, net] = await Promise.all([
      api.inspectDisplaysDetailed().catch(() => []),
      api.inspectInputCapabilities().catch(() => null),
      api.enumerateCameras().catch(() => []),
      api.getPortGuides().catch(() => []),
      api.listMountedVolumes().catch(() => []),
      api.listUsbPorts().catch(() => []),
      api.inspectNetworkAndBluetooth().catch(() => null),
    ]);
    setDisplays(disp);
    setInputCaps(inp);
    setCameras(cams);
    setPortGuides(guides);
    setVolumes(vols);
    setUsbPorts(usb);
    setNetSnap(net);
  };

  const recordInteractive = async (
    moduleId: string,
    category: string,
    targetKey: string,
    status: TestStatus,
    summary: string,
    details: Record<string, unknown>,
    limitations: string[] = []
  ) => {
    const outcome = await api.recordInteractiveOutcome({
      sessionId: activeSession?.session.id ?? null,
      moduleId,
      category,
      targetKey,
      status,
      severity: status === "FAIL" ? "HIGH" : status === "WARNING" ? "MEDIUM" : "INFO",
      confidence: "HIGH",
      summary,
      details,
      limitations,
    });
    onOutcomeRecorded(outcome);
  };

  const findResult = (moduleId: string) =>
    results.find((r) => r.module_id === moduleId) ?? null;

  const storageResult = findResult("storage_diagnostics");
  const smartElevationNeeded = Boolean(
    storageResult?.details &&
      (storageResult.details as { smart_elevation_needed?: boolean }).smart_elevation_needed
  );

  const TABS: Array<{ id: DiagTab; label: string }> = [
    { id: "core", label: "Core Hardware (Phase 3)" },
    { id: "display", label: "Display & Pixels" },
    { id: "input", label: "Keyboard, Touchpad & Mouse" },
    { id: "audio_cam", label: "Audio & Webcam" },
    { id: "ports", label: "Ports & USB" },
    { id: "network", label: "Network & Bluetooth" },
  ];

  return (
    <div className="stack-md">
      <div className="row-wrap">
        {TABS.map((t) => (
          <button
            key={t.id}
            className={`btn ${tab === t.id ? "btn-primary" : ""}`}
            onClick={() => setTab(t.id)}
          >
            {t.label}
          </button>
        ))}
      </div>

      {tab === "core" && (
        <>
          <div className="card">
            <div className="row-wrap" style={{ justifyContent: "space-between" }}>
              <div>
                <div className="card-title">Core Hardware &amp; Thermal Diagnostics (Phase 3)</div>
                <div className="metric-sub">
                  {activeSession
                    ? `Active Session ${activeSession.session.id.slice(0, 8)} — results are persisted to SQLite.`
                    : "No active session selected — results execute live (start a session to persist them)."}
                </div>
              </div>
              <div className="row-wrap">
                <button className="btn" onClick={onRefreshTelemetry} disabled={Boolean(runningModuleId)}>
                  <RefreshCw size={14} /> Poll Live Sensors
                </button>
                {runningModuleId ? (
                  <button className="btn" onClick={onCancel}>
                    <Square size={14} /> Cancel Active Test
                  </button>
                ) : (
                  <button className="btn btn-primary" onClick={onRunAll}>
                    <Play size={14} /> Run All Core Diagnostics
                  </button>
                )}
              </div>
            </div>
          </div>

          {telemetry && (
            <div className="grid-cards">
              <div className="card">
                <div className="card-title">Live CPU Telemetry</div>
                <div className="metric-value">
                  {telemetry.cpu.total_usage_pct != null
                    ? `${telemetry.cpu.total_usage_pct.toFixed(1)}%`
                    : "N/A"}
                </div>
                <div className="metric-sub">
                  Clock: {telemetry.cpu.current_clock_mhz?.toFixed(0) ?? "?"} /{" "}
                  {telemetry.cpu.max_clock_mhz?.toFixed(0) ?? "?"} MHz · ACPI Temp:{" "}
                  {telemetry.cpu.acpi_temp_celsius != null
                    ? `${telemetry.cpu.acpi_temp_celsius.toFixed(1)} °C`
                    : "Unavailable"}
                </div>
              </div>

              <div className="card">
                <div className="card-title">Live GPU Telemetry</div>
                <div className="metric-value">
                  {telemetry.gpus[0]?.temp_celsius != null
                    ? `${telemetry.gpus[0].temp_celsius.toFixed(1)} °C`
                    : telemetry.gpus[0]
                    ? "Sensor N/A"
                    : "No GPU"}
                </div>
                <div className="metric-sub">
                  {telemetry.gpus[0]
                    ? `${telemetry.gpus[0].name} (${telemetry.gpus[0].source}) · Clock ${
                        telemetry.gpus[0].core_clock_mhz ?? "?"
                      } MHz · TDRs: ${telemetry.gpus[0].tdr_events_recent}`
                    : "Waiting for telemetry"}
                </div>
              </div>

              <div className="card">
                <div className="card-title">Live Battery IOCTL</div>
                <div className="metric-value">
                  {telemetry.battery.present
                    ? telemetry.battery.voltage_mv != null
                      ? `${(telemetry.battery.voltage_mv / 1000).toFixed(2)} V`
                      : "Present"
                    : "No Battery"}
                </div>
                <div className="metric-sub">
                  {telemetry.battery.present
                    ? `Rate: ${
                        telemetry.battery.rate_mw != null
                          ? `${(telemetry.battery.rate_mw / 1000).toFixed(1)} W`
                          : "?"
                      } · Cycles: ${telemetry.battery.cycle_count ?? "N/A"}`
                    : "Desktop / AC only"}
                </div>
              </div>
            </div>
          )}

          {(smartElevationNeeded || elevatedPromptVisible) && (
            <div className="banner banner-warn">
              <Shield size={18} color="#f59e0b" />
              <div className="stack-sm" style={{ flex: 1 }}>
                <div>
                  <strong>Administrator Permission Required for Raw Storage SMART:</strong> Windows blocks
                  direct <code>\\.\PhysicalDriveN</code> SMART/NVMe IOCTLs for standard users. Clicking
                  below launches only the read-only <code>pchc-elevated-probe</code> helper via UAC.
                </div>
                <div className="row-wrap">
                  <button
                    className="btn btn-primary"
                    disabled={Boolean(runningModuleId)}
                    onClick={() => onRunModule("storage_diagnostics", true)}
                  >
                    <Shield size={14} /> Run Elevated SMART Probe + Benchmark
                  </button>
                  {elevatedPromptVisible && (
                    <button className="btn" onClick={() => setElevatedPromptVisible(false)}>
                      Dismiss
                    </button>
                  )}
                </div>
              </div>
            </div>
          )}

          <div className="stack-sm">
            {modules.map((m) => {
              const outcome = findResult(m.id);
              const isRunning = runningModuleId === m.id;
              return (
                <div key={m.id} className="card stack-sm">
                  <div className="row-wrap" style={{ justifyContent: "space-between" }}>
                    <div>
                      <div className="row-wrap">
                        <strong>{m.title}</strong>
                        {outcome ? (
                          <span className={`badge ${statusBadgeClass(outcome.status)}`}>
                            {outcome.status}
                          </span>
                        ) : (
                          <span className="badge badge-neutral">NOT_TESTED</span>
                        )}
                      </div>
                      <div className="metric-sub">{m.purpose}</div>
                    </div>
                    <div className="row-wrap">
                      {m.id === "storage_diagnostics" && (
                        <button
                          className="btn"
                          disabled={Boolean(runningModuleId)}
                          onClick={() => setElevatedPromptVisible(true)}
                        >
                          <Shield size={14} /> Elevated SMART
                        </button>
                      )}
                      <button
                        className="btn btn-primary"
                        disabled={Boolean(runningModuleId)}
                        onClick={() => onRunModule(m.id, false)}
                      >
                        {isRunning ? (
                          <>
                            <RefreshCw size={14} className="spin" /> Running...
                          </>
                        ) : outcome ? (
                          <>
                            <RefreshCw size={14} /> Repeat
                          </>
                        ) : (
                          <>
                            <Play size={14} /> Run Test
                          </>
                        )}
                      </button>
                    </div>
                  </div>
                  {outcome && (
                    <div
                      style={{
                        padding: "10px 12px",
                        borderRadius: "var(--radius-sm)",
                        background: "var(--bg-canvas)",
                        border: "1px solid var(--border-subtle)",
                      }}
                    >
                      <div style={{ fontWeight: 500 }}>{outcome.summary}</div>
                      {outcome.limitations.length > 0 && (
                        <div style={{ fontSize: 12, color: "var(--text-muted)", marginTop: 4 }}>
                          Limitations: {outcome.limitations.join(" | ")}
                        </div>
                      )}
                      <details style={{ marginTop: 6 }}>
                        <summary style={{ cursor: "pointer", fontSize: 12, color: "var(--accent)" }}>
                          Inspect Raw Diagnostic Metrics (JSON)
                        </summary>
                        <pre className="mono" style={{ marginTop: 6, maxHeight: 220, overflow: "auto", whiteSpace: "pre-wrap" }}>
                          {JSON.stringify(outcome.details, null, 2)}
                        </pre>
                      </details>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </>
      )}

      {tab === "display" && (
        <InteractiveDisplayTab
          displays={displays}
          onRefreshDisplays={async () => setDisplays(await api.inspectDisplaysDetailed())}
          onRecordResult={(status, summary, details) =>
            recordInteractive("display_diagnostics", "display", "display", status, summary, details)
          }
        />
      )}

      {tab === "input" && (
        <InteractiveInputTab
          capabilities={inputCaps}
          onRefreshCaps={async () => setInputCaps(await api.inspectInputCapabilities())}
          onRecordResult={(mod, cat, key, status, summary, details) =>
            recordInteractive(mod, cat, key, status, summary, details)
          }
        />
      )}

      {tab === "audio_cam" && (
        <InteractiveAudioCamTab
          cameras={cameras}
          onRefreshCameras={async () => setCameras(await api.enumerateCameras())}
          onPlaySignal={(mode) => api.playAudioTestSignal(mode)}
          onRecordMic={() => api.recordAndAnalyzeMic(2500)}
          onReplayMic={() => api.replayLastMicSample()}
          onRecordResult={(mod, cat, key, status, summary, details) =>
            recordInteractive(mod, cat, key, status, summary, details)
          }
        />
      )}

      {(tab === "ports" || tab === "network") && (
        <InteractivePortsNetTab
          mode={tab}
          portGuides={portGuides}
          volumes={volumes}
          usbPorts={usbPorts}
          netSnapshot={netSnap}
          onRefreshPorts={async () => {
            const [v, u, n] = await Promise.all([
              api.listMountedVolumes(),
              api.listUsbPorts(),
              api.inspectNetworkAndBluetooth(),
            ]);
            setVolumes(v);
            setUsbPorts(u);
            setNetSnap(n);
          }}
          onVerifyRemovableVolume={(root) => api.verifyRemovableVolume(root)}
          onRefreshNetwork={async () => setNetSnap(await api.inspectNetworkAndBluetooth())}
          onPingGateway={(ip) => api.pingLocalGateway(ip)}
          onProbeInternet={() => api.probeInternetReachability()}
          onRecordPortStatus={async (kind, guide, status) => {
            await recordInteractive(
              "port_diagnostics",
              "ports_connectivity",
              `port:${kind}`,
              status,
              `${guide.target_name} marked ${status}`,
              { guide }
            );
          }}
          onRecordNetResult={(mod, key, status, summary, details) =>
            recordInteractive(mod, "ports_connectivity", key, status, summary, details)
          }
        />
      )}
    </div>
  );
};
