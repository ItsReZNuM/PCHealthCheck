import React, { useEffect, useState } from "react";
import { Plus, RefreshCw, ShieldCheck, Wrench } from "lucide-react";
import { api } from "../api/tauriClient";
import type {
  AdditionalHardwareItem,
  FirmwareSecurityReport,
  OsHealthReport,
  RefurbishmentFinding,
  SessionDetail,
  TestStatus,
} from "../types/domain";

interface HardwareHistoryViewProps {
  activeSession: SessionDetail | null;
}

export const HardwareHistoryView: React.FC<HardwareHistoryViewProps> = ({ activeSession }) => {
  const [fw, setFw] = useState<FirmwareSecurityReport | null>(null);
  const [os, setOs] = useState<OsHealthReport | null>(null);
  const [extraHw, setExtraHw] = useState<AdditionalHardwareItem[]>([]);
  const [findings, setFindings] = useState<RefurbishmentFinding[]>([]);
  const [repairNotes, setRepairNotes] = useState<string[]>([]);
  const [noteInput, setNoteInput] = useState("");
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    void loadAll();
  }, [activeSession]);

  const loadAll = async () => {
    setLoading(true);
    try {
      const sid = activeSession?.session.id ?? null;
      const [fwRes, osRes, extraRes, refurbRes, notesRes] = await Promise.all([
        api.inspectFirmwareAndSecurity(),
        api.inspectWindowsOsAndLogs(),
        api.inspectAdditionalHardware(),
        api.assessRefurbishmentHistory(sid),
        sid ? api.listRepairDocumentationNotes(sid) : Promise.resolve([]),
      ]);
      setFw(fwRes);
      setOs(osRes);
      setExtraHw(extraRes);
      setFindings(refurbRes);
      setRepairNotes(notesRes);
    } finally {
      setLoading(false);
    }
  };

  const handleAddNote = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeSession || !noteInput.trim()) return;
    const updated = await api.addRepairDocumentationNote(
      activeSession.session.id,
      noteInput
    );
    setRepairNotes(updated);
    setNoteInput("");
    setFindings(await api.assessRefurbishmentHistory(activeSession.session.id));
  };

  const recordExtraStatus = async (item: AdditionalHardwareItem, status: TestStatus) => {
    await api.recordInteractiveOutcome({
      sessionId: activeSession?.session.id ?? null,
      moduleId: "additional_hardware",
      category: "ports_connectivity",
      targetKey: `extra:${item.key}`,
      status,
      severity: status === "FAIL" ? "MEDIUM" : "INFO",
      confidence: "HIGH",
      summary: `${item.name}: ${status} (${item.detail})`,
      details: { item },
      limitations: [],
    });
    setExtraHw((prev) =>
      prev.map((x) => (x.key === item.key ? { ...x, status } : x))
    );
  };

  return (
    <div className="stack-md">
      <div className="row-wrap" style={{ justifyContent: "space-between" }}>
        <div className="metric-sub">
          Read-only Firmware/Security audit, Windows OS &amp; Event Log fault separation, Additional
          Hardware checklist, and Refurbishment &amp; History Assessment.
        </div>
        <button className="btn" onClick={loadAll} disabled={loading}>
          <RefreshCw size={14} className={loading ? "spin" : ""} /> Refresh Audit &amp; History
        </button>
      </div>

      <div className="card stack-sm">
        <div className="card-title">
          <span>Refurbishment &amp; Hardware History Assessment</span>
          <Wrench size={15} />
        </div>
        <div className="metric-sub">
          Every assessment states supporting evidence, confidence, technical explanation, and error margin.
          Unverified repair/cleaning history is never stated as fact.
        </div>
        {findings.map((f, idx) => (
          <div
            key={idx}
            style={{
              padding: 12,
              borderRadius: 8,
              background: "var(--bg-canvas)",
              border: "1px solid var(--border-subtle)",
            }}
            className="stack-sm"
          >
            <div className="row-wrap" style={{ justifyContent: "space-between" }}>
              <strong>{f.area}</strong>
              <span className="badge badge-info">Confidence: {f.confidence}</span>
            </div>
            <div>{f.assessment}</div>
            {f.evidence.length > 0 && (
              <div className="mono" style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                Evidence: {f.evidence.join(" | ")}
              </div>
            )}
            <div className="metric-sub">Explanation: {f.technical_explanation}</div>
            <div className="metric-sub">Error Margin / Caveat: {f.error_margin_note}</div>
            <div className="metric-sub" style={{ color: "var(--accent)" }}>
              Recommended Follow-up: {f.recommended_followup}
            </div>
          </div>
        ))}

        {activeSession && (
          <form className="row-wrap" onSubmit={handleAddNote} style={{ marginTop: 6 }}>
            <input
              className="input"
              style={{ flex: 1 }}
              value={noteInput}
              onChange={(e) => setNoteInput(e.target.value)}
              placeholder="Attach seller/repair invoice note (e.g. 'Seller stated battery replaced 2026-09')..."
            />
            <button className="btn btn-primary" type="submit">
              <Plus size={14} /> Add Repair Doc
            </button>
          </form>
        )}
        {repairNotes.length > 0 && (
          <ul style={{ margin: 0, paddingLeft: 18, fontSize: 12, color: "var(--text-secondary)" }}>
            {repairNotes.map((n, i) => (
              <li key={i}>{n}</li>
            ))}
          </ul>
        )}
      </div>

      <div className="grid-2">
        {fw && (
          <div className="card stack-sm">
            <div className="card-title">
              <span>Firmware &amp; Security (Read-Only)</span>
              <ShieldCheck size={15} />
            </div>
            <table className="kv-table">
              <tbody>
                <tr><th>Boot Mode</th><td>{fw.firmware_mode}</td></tr>
                <tr><th>BIOS</th><td>{fw.bios_vendor ?? "?"} {fw.bios_version ?? "?"}</td></tr>
                <tr><th>Secure Boot</th><td>{fw.secure_boot_enabled == null ? "Unknown" : fw.secure_boot_enabled ? "Enabled" : "Disabled"}</td></tr>
                <tr><th>TPM</th><td>Present: {String(fw.tpm_present ?? "Unknown")} · Enabled: {String(fw.tpm_enabled ?? "Unknown")} · {fw.tpm_spec_version ?? ""}</td></tr>
                <tr><th>Virtualization</th><td>{String(fw.virtualization_firmware_enabled ?? "Unknown")}</td></tr>
                <tr><th>Driver Signature</th><td>{fw.driver_signature_enforced ? "Enforced" : "Test-Signing / Disabled"}</td></tr>
                <tr><th>BitLocker</th><td>{fw.bitlocker_status ?? "Requires Elevation / Unavailable"}</td></tr>
                <tr><th>Defender RT</th><td>{String(fw.defender_realtime_enabled ?? "Unknown")}</td></tr>
                <tr><th>Firewall Profiles</th><td>{fw.firewall_profiles_enabled.join(", ") || "None / Unknown"}</td></tr>
                <tr><th>Activation</th><td>{fw.windows_activation ?? "Unknown"}</td></tr>
              </tbody>
            </table>
          </div>
        )}

        {os && (
          <div className="card stack-sm">
            <div className="card-title">Windows OS, Drivers &amp; Event Logs (30d)</div>
            <div className="metric-sub" style={{ color: "var(--text-primary)" }}>
              {os.software_vs_hardware_summary}
            </div>
            <table className="kv-table">
              <tbody>
                <tr><th>OS / Build</th><td>{os.os_version} ({os.os_build ?? "?"})</td></tr>
                <tr><th>System Drive</th><td>{os.system_drive_free_gb?.toFixed(1) ?? "?"} GB free / {os.system_drive_total_gb?.toFixed(1) ?? "?"} GB total</td></tr>
                <tr><th>Windows Updates</th><td>{os.installed_hotfixes_count ?? "?"} hotfixes · Pending reboot: {String(os.pending_reboot_for_update ?? "Unknown")}</td></tr>
                <tr><th>Kernel-Power 41 (Unexpected)</th><td>{os.unexpected_shutdowns_41_30d}</td></tr>
                <tr><th>BSOD (1001) / Minidumps</th><td>{os.bsod_events_1001_30d} event(s) / {os.minidump_files_count} .dmp file(s)</td></tr>
                <tr><th>WHEA Hardware Errors</th><td>{os.whea_hardware_errors_30d}</td></tr>
                <tr><th>Disk / NTFS Errors</th><td>{os.disk_fs_errors_30d}</td></tr>
                <tr><th>Critical System Events</th><td>{os.critical_events_30d}</td></tr>
                <tr><th>Startup Run Entries</th><td>{os.startup_entries_count}</td></tr>
              </tbody>
            </table>
          </div>
        )}
      </div>

      <div className="card stack-sm">
        <div className="card-title">Additional Hardware &amp; Sensors ({extraHw.length})</div>
        <table className="kv-table">
          <thead>
            <tr><th>Component</th><th>Detected</th><th>Status</th><th>Details</th><th>Verify</th></tr>
          </thead>
          <tbody>
            {extraHw.map((item) => (
              <tr key={item.key}>
                <td>{item.name}</td>
                <td>{item.detected ? "Yes" : "No"}</td>
                <td><span className="badge badge-neutral">{item.status}</span></td>
                <td>{item.detail}</td>
                <td>
                  <div className="row-wrap">
                    <button
                      className="btn"
                      style={{ padding: "3px 8px" }}
                      onClick={() => void recordExtraStatus(item, "PASS")}
                    >
                      Pass
                    </button>
                    <button
                      className="btn"
                      style={{ padding: "3px 8px" }}
                      onClick={() => void recordExtraStatus(item, "FAIL")}
                    >
                      Fail
                    </button>
                    <button
                      className="btn"
                      style={{ padding: "3px 8px" }}
                      onClick={() => void recordExtraStatus(item, "SKIPPED")}
                    >
                      Skip
                    </button>
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
};
