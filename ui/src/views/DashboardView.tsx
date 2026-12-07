import React from "react";
import {
  AlertTriangle,
  Battery,
  CheckCircle2,
  Cpu,
  HardDrive,
  Monitor,
  RefreshCw,
  ShieldAlert,
} from "lucide-react";
import type {
  AppRuntimeInfo,
  DiagnosticOutcome,
  InspectionSession,
  LiveTelemetrySnapshot,
  SessionDetail,
  SystemInventory,
} from "../types/domain";

interface DashboardViewProps {
  runtime: AppRuntimeInfo | null;
  inventory: SystemInventory | null;
  activeSession: SessionDetail | null;
  sessions: InspectionSession[];
  diagnostics: DiagnosticOutcome[];
  telemetry: LiveTelemetrySnapshot | null;
  scanning: boolean;
  onRunDiscovery: () => void;
  onNavigate: (route: string) => void;
}

export const DashboardView: React.FC<DashboardViewProps> = ({
  runtime,
  inventory,
  activeSession,
  sessions,
  diagnostics,
  telemetry,
  scanning,
  onRunDiscovery,
  onNavigate,
}) => {
  const internalDisks = inventory?.storage.filter((s) => !s.is_removable) ?? [];
  const pnpProblems = inventory?.drivers.problem_devices.length ?? 0;

  return (
    <div className="stack-md">
      {runtime && runtime.recovered_interrupted_sessions > 0 && (
        <div className="banner banner-warn">
          <AlertTriangle size={18} color="#f59e0b" />
          <div>
            <strong>Session Recovery Notice:</strong> {runtime.recovered_interrupted_sessions}{" "}
            previous in-progress inspection(s) were marked as <code>INTERRUPTED</code>. Open{" "}
            <button
              className="btn"
              style={{ padding: "2px 8px", marginLeft: 4 }}
              onClick={() => onNavigate("history")}
            >
              Inspection History
            </button>{" "}
            to resume.
          </div>
        </div>
      )}

      {activeSession && activeSession.mismatches.length > 0 && (
        <div className="banner banner-warn">
          <AlertTriangle size={18} color="#f59e0b" />
          <div>
            <strong>Advertised vs Actual Spec Differences ({activeSession.mismatches.length}):</strong>{" "}
            {activeSession.mismatches.map((m) => `${m.field}: expected "${m.advertised_value}", found "${m.actual_value}"`).join(" | ")}
          </div>
        </div>
      )}

      <div className="card">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <div>
            <div className="card-title">Device Overview</div>
            <div className="metric-value">
              {inventory
                ? `${inventory.system.manufacturer ?? "Unknown OEM"} ${
                    inventory.system.model ?? "System"
                  }`
                : "Hardware Scan Not Run Yet"}
            </div>
            <div className="metric-sub">
              {inventory
                ? `OS: ${inventory.platform.os_version} (Build ${
                    inventory.platform.os_build ?? "N/A"
                  }) · BIOS: ${inventory.bios.version ?? "N/A"} (${
                    inventory.bios.firmware_mode
                  }) · Elevation: ${
                    inventory.platform.is_elevated ? "Administrator" : "Standard User"
                  }`
                : "Run an offline hardware discovery scan to inspect physical components."}
            </div>
          </div>
          <div className="row-wrap">
            <button
              className="btn btn-primary"
              onClick={onRunDiscovery}
              disabled={scanning}
            >
              <RefreshCw size={15} className={scanning ? "spin" : ""} />
              {scanning ? "Scanning Hardware..." : "Run Hardware Scan"}
            </button>
            <button className="btn" onClick={() => onNavigate("new_inspection")}>
              Start New Inspection
            </button>
          </div>
        </div>
      </div>

      <div className="grid-cards">
        <div className="card">
          <div className="card-title">
            <span>Overall Health Score</span>
            <span className="badge badge-neutral">PHASE 6</span>
          </div>
          <div className="metric-value">Not Calculated</div>
          <div className="metric-sub">
            Scoring Engine activates in Phase 6 after diagnostic modules execute. No synthetic score shown.
          </div>
        </div>

        <div className="card">
          <div className="card-title">
            <span>Inspection Completeness</span>
            <span className="badge badge-info">
              {activeSession ? `Step ${activeSession.session.current_step}/21` : "No Active Session"}
            </span>
          </div>
          <div className="metric-value">
            {activeSession ? `${Math.round((activeSession.session.current_step / 21) * 100)}%` : "0%"}
          </div>
          <div className="metric-sub">
            {activeSession
              ? `Profile: ${activeSession.session.profile} (${activeSession.session.status})`
              : "Create or resume a session to track 21-step workflow progress."}
          </div>
        </div>

        <div className="card">
          <div className="card-title">
            <span>Critical &amp; Driver Issues</span>
            {inventory ? (
              pnpProblems > 0 ? (
                <span className="badge badge-warn">{pnpProblems} PnP Error(s)</span>
              ) : (
                <span className="badge badge-pass">0 PnP Errors</span>
              )
            ) : (
              <span className="badge badge-neutral">NOT TESTED</span>
            )}
          </div>
          <div className="metric-value">
            {inventory ? `${pnpProblems} Device Issue(s)` : "N/A"}
          </div>
          <div className="metric-sub">
            {inventory
              ? `${inventory.drivers.total_pnp_devices} PnP devices scanned · ${inventory.drivers.unknown_devices_count} unknown device(s)`
              : "Waiting for hardware discovery."}
          </div>
        </div>

        <div className="card">
          <div className="card-title">
            <span>CPU &amp; GPU Thermal</span>
            <span className="badge badge-info">LIVE</span>
          </div>
          <div className="metric-value">
            {telemetry
              ? `${
                  telemetry.cpu.acpi_temp_celsius != null
                    ? `${telemetry.cpu.acpi_temp_celsius.toFixed(0)}°C`
                    : "CPU N/A"
                } / ${
                  telemetry.gpus[0]?.temp_celsius != null
                    ? `${telemetry.gpus[0].temp_celsius.toFixed(0)}°C`
                    : "GPU N/A"
                }`
              : "Not Polled"}
          </div>
          <div className="metric-sub">
            {diagnostics.length > 0
              ? `${diagnostics.length} Phase 3 diagnostic module(s) executed in active session.`
              : "Open Diagnostics to poll live sensors or run thermal & cooling tests."}
          </div>
        </div>
      </div>

      {inventory && (
        <div className="grid-cards">
          <div className="card">
            <div className="card-title">
              <span>Processor</span>
              <Cpu size={15} />
            </div>
            <div style={{ fontWeight: 600 }}>
              {inventory.cpu.brand ?? inventory.cpu.vendor ?? "Unknown CPU"}
            </div>
            <div className="metric-sub">
              {inventory.cpu.physical_cores ?? "?"} Cores / {inventory.cpu.logical_threads ?? "?"}{" "}
              Threads · Base {inventory.cpu.base_clock_mhz ?? "?"} MHz
            </div>
          </div>

          <div className="card">
            <div className="card-title">
              <span>Graphics &amp; Displays</span>
              <Monitor size={15} />
            </div>
            <div style={{ fontWeight: 600 }}>
              {inventory.gpus.length > 0 ? inventory.gpus[0].name : "No GPU Reported"}
            </div>
            <div className="metric-sub">
              {inventory.gpus.length} adapter(s) · {inventory.displays.length} active display(s)
            </div>
          </div>

          <div className="card">
            <div className="card-title">
              <span>Battery Status</span>
              <Battery size={15} />
            </div>
            <div style={{ fontWeight: 600 }}>
              {inventory.battery.present
                ? `${inventory.battery.charge_percent ?? "?"}% · ${
                    inventory.battery.charging_state ?? "Present"
                  }`
                : "No Battery Detected (Desktop / AC Only)"}
            </div>
            <div className="metric-sub">
              {inventory.battery.present
                ? `Health: ${
                    inventory.battery.health_percent != null
                      ? `${inventory.battery.health_percent.toFixed(1)}%`
                      : "Unavailable (check WMI/Phase 3 IOCTL)"
                  }`
                : "Not applicable on battery-less desktop systems."}
            </div>
          </div>

          <div className="card">
            <div className="card-title">
              <span>Storage Drives</span>
              <HardDrive size={15} />
            </div>
            <div style={{ fontWeight: 600 }}>
              {internalDisks.length > 0
                ? internalDisks[0].model
                : `${inventory.storage.length} drive(s) detected`}
            </div>
            <div className="metric-sub">
              {inventory.storage.length} physical disk(s) · SMART diagnostics scheduled in Phase 3
            </div>
          </div>
        </div>
      )}

      <div className="grid-2">
        <div className="card">
          <div className="card-title">
            <span>Recent Inspection Sessions</span>
            <button className="btn" style={{ padding: "3px 9px" }} onClick={() => onNavigate("history")}>
              View All
            </button>
          </div>
          {sessions.length === 0 ? (
            <div className="metric-sub">No saved inspection sessions in local SQLite yet.</div>
          ) : (
            <table className="kv-table">
              <thead>
                <tr>
                  <th>Date</th>
                  <th>Profile</th>
                  <th>Status</th>
                  <th>Step</th>
                </tr>
              </thead>
              <tbody>
                {sessions.slice(0, 5).map((s) => (
                  <tr key={s.id}>
                    <td className="mono">{new Date(s.updated_at).toLocaleString()}</td>
                    <td>{s.profile}</td>
                    <td>
                      <span
                        className={`badge ${
                          s.status === "COMPLETED"
                            ? "badge-pass"
                            : s.status === "INTERRUPTED"
                            ? "badge-warn"
                            : "badge-info"
                        }`}
                      >
                        {s.status}
                      </span>
                    </td>
                    <td>{s.current_step}/21</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>

        <div className="card">
          <div className="card-title">
            <span>Discovery Warnings &amp; Security Notes</span>
            <ShieldAlert size={15} />
          </div>
          {!inventory ? (
            <div className="metric-sub">Run hardware discovery to see real platform warnings.</div>
          ) : inventory.discovery_warnings.length === 0 &&
            inventory.security_firmware.notes.length === 0 ? (
            <div className="row-wrap" style={{ color: "var(--pass)" }}>
              <CheckCircle2 size={16} />
              <span>Hardware discovery completed with no platform warnings.</span>
            </div>
          ) : (
            <ul style={{ margin: 0, paddingLeft: 18, color: "var(--text-secondary)" }}>
              {inventory.discovery_warnings.map((w, i) => (
                <li key={`w-${i}`}>{w}</li>
              ))}
              {inventory.security_firmware.notes.map((n, i) => (
                <li key={`n-${i}`}>{n}</li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </div>
  );
};
