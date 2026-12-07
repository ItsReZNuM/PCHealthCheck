import React, { useState } from "react";
import { Download, FolderOpen } from "lucide-react";
import type { InspectionSession } from "../types/domain";

interface InspectionHistoryViewProps {
  sessions: InspectionSession[];
  onOpenSession: (id: string) => Promise<void>;
  onExportSession: (id: string) => Promise<string>;
}

export const InspectionHistoryView: React.FC<InspectionHistoryViewProps> = ({
  sessions,
  onOpenSession,
  onExportSession,
}) => {
  const [exportMessage, setExportMessage] = useState<string | null>(null);

  const handleExport = async (id: string) => {
    const path = await onExportSession(id);
    setExportMessage(`Exported session bundle to: ${path}`);
  };

  return (
    <div className="card stack-md">
      <div className="card-title">Inspection History (Local SQLite)</div>
      {exportMessage && (
        <div className="banner">
          <span className="mono">{exportMessage}</span>
        </div>
      )}
      {sessions.length === 0 ? (
        <div className="metric-sub">No inspection sessions stored yet.</div>
      ) : (
        <table className="kv-table">
          <thead>
            <tr>
              <th>Updated</th>
              <th>Profile</th>
              <th>Status</th>
              <th>Step</th>
              <th>Fingerprint</th>
              <th>Shop / Inspector</th>
              <th>Actions</th>
            </tr>
          </thead>
          <tbody>
            {sessions.map((s) => (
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
                <td className="mono">{s.device_fingerprint}</td>
                <td>
                  {[s.shop_name, s.inspector_name].filter(Boolean).join(" / ") || "—"}
                </td>
                <td>
                  <div className="row-wrap">
                    <button
                      className="btn"
                      style={{ padding: "4px 9px" }}
                      onClick={() => onOpenSession(s.id)}
                    >
                      <FolderOpen size={13} /> Open
                    </button>
                    <button
                      className="btn"
                      style={{ padding: "4px 9px" }}
                      onClick={() => handleExport(s.id)}
                    >
                      <Download size={13} /> Export JSON
                    </button>
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
};
