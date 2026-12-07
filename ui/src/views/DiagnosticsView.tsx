import React, { useState } from "react";
import { Play, RefreshCw, Shield, Square } from "lucide-react";
import type {
  DiagnosticOutcome,
  LiveTelemetrySnapshot,
  ModuleDescriptor,
  SessionDetail,
  TestStatus,
  WorkflowStepDefinition,
} from "../types/domain";

interface DiagnosticsViewProps {
  activeSession: SessionDetail | null;
  modules: ModuleDescriptor[];
  results: DiagnosticOutcome[];
  telemetry: LiveTelemetrySnapshot | null;
  phase4Steps: WorkflowStepDefinition[];
  onRefreshTelemetry: () => Promise<void>;
  onRunModule: (moduleId: string, elevatedSmart: boolean) => Promise<void>;
  onRunAll: () => Promise<void>;
  onCancel: () => Promise<void>;
  runningModuleId: string | null;
}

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
  phase4Steps,
  onRefreshTelemetry,
  onRunModule,
  onRunAll,
  onCancel,
  runningModuleId,
}) => {
  const [elevatedPromptVisible, setElevatedPromptVisible] = useState(false);

  const findResult = (moduleId: string) =>
    results.find((r) => r.module_id === moduleId) ?? null;

  const storageResult = findResult("storage_diagnostics");
  const smartElevationNeeded = Boolean(
    storageResult?.details &&
      (storageResult.details as { smart_elevation_needed?: boolean }).smart_elevation_needed
  );

  return (
    <div className="stack-md">
      <div className="card">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <div>
            <div className="card-title">Core Hardware &amp; Thermal Diagnostics (Phase 3)</div>
            <div className="metric-sub">
              {activeSession
                ? `Active Session ${activeSession.session.id.slice(0, 8)} — results are persisted to SQLite.`
                : "No active session selected — results will execute live (start a session to persist them)."}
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
                  } · Cycles: ${telemetry.battery.cycle_count ?? "N/A"} · Temp: ${
                    telemetry.battery.temperature_celsius != null
                      ? `${telemetry.battery.temperature_celsius.toFixed(1)} °C`
                      : "N/A"
                  }`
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
                    {outcome && (
                      <span className="badge badge-neutral">
                        Confidence: {outcome.confidence} · {outcome.duration_ms} ms
                      </span>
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
                    <pre
                      className="mono"
                      style={{
                        marginTop: 6,
                        maxHeight: 220,
                        overflow: "auto",
                        whiteSpace: "pre-wrap",
                      }}
                    >
                      {JSON.stringify(outcome.details, null, 2)}
                    </pre>
                  </details>
                </div>
              )}

              {!outcome && m.limitations.length > 0 && (
                <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                  Known limits: {m.limitations.join(" | ")}
                </div>
              )}
            </div>
          );
        })}
      </div>

      <div className="card stack-sm">
        <div className="card-title">Interactive &amp; Peripheral Diagnostics (Scheduled Phase 4)</div>
        <div className="metric-sub">
          Display, Keyboard, Touchpad, Audio, Webcam, Network, Bluetooth, and Guided Port tests will
          appear here in Phase 4 with step-by-step peripheral connection guides.
        </div>
        <div className="row-wrap">
          {phase4Steps.map((s) => (
            <span key={s.id} className="badge badge-neutral">
              {s.step_number}. {s.title}
            </span>
          ))}
        </div>
      </div>
    </div>
  );
};
