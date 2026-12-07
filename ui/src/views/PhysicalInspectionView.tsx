import React, { useEffect, useState } from "react";
import { Camera, Save } from "lucide-react";
import { api } from "../api/tauriClient";
import type {
  EvidenceItem,
  PhysicalConditionSeverity,
  PhysicalInspectionEntry,
  SessionDetail,
} from "../types/domain";

interface PhysicalInspectionViewProps {
  activeSession: SessionDetail | null;
}

const SEVERITIES: PhysicalConditionSeverity[] = [
  "NONE",
  "MINOR",
  "MODERATE",
  "SEVERE",
  "CRITICAL",
  "SKIPPED",
];

export const PhysicalInspectionView: React.FC<PhysicalInspectionViewProps> = ({
  activeSession,
}) => {
  const [items, setItems] = useState<PhysicalInspectionEntry[]>([]);
  const [evidence, setEvidence] = useState<EvidenceItem[]>([]);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);

  useEffect(() => {
    void loadItems();
  }, [activeSession]);

  const loadItems = async () => {
    const sid = activeSession?.session.id ?? null;
    const loaded = await api.getPhysicalInspectionItems(sid);
    setItems(loaded);
    if (sid) {
      setEvidence(await api.listSessionEvidence(sid));
    }
  };

  const handleSaveItem = async (entry: PhysicalInspectionEntry) => {
    if (!activeSession) {
      setStatusMsg("Start or open an Inspection Session first to persist physical inspection items.");
      return;
    }
    const updated = await api.savePhysicalInspectionItem(activeSession.session.id, {
      ...entry,
      updated_at: new Date().toISOString(),
    });
    setItems(updated);
    setStatusMsg(`Saved "${entry.label}" (${entry.severity}).`);
  };

  const handlePhotoUpload = async (
    entry: PhysicalInspectionEntry,
    file: File | undefined
  ) => {
    if (!file || !activeSession) return;
    const buf = new Uint8Array(await file.arrayBuffer());
    const ev = await api.attachPhotoEvidence(
      activeSession.session.id,
      entry.item_key,
      file.name,
      Array.from(buf)
    );
    const updatedEntry: PhysicalInspectionEntry = {
      ...entry,
      evidence_ids: [...entry.evidence_ids, ev.id],
      updated_at: new Date().toISOString(),
    };
    const nextItems = await api.savePhysicalInspectionItem(
      activeSession.session.id,
      updatedEntry
    );
    setItems(nextItems);
    setEvidence(await api.listSessionEvidence(activeSession.session.id));
    setStatusMsg(`Attached photo ${file.name} (SHA-256: ${ev.sha256.slice(0, 12)}...).`);
  };

  return (
    <div className="stack-md">
      <div className="card">
        <div className="card-title">17-Item Physical &amp; Cosmetic Inspection</div>
        <div className="metric-sub">
          {activeSession
            ? `Session ${activeSession.session.id.slice(0, 8)} — rate severity, add notes, and attach local photo evidence with SHA-256 verification.`
            : "No active session selected. Start a New Inspection to save physical observations and photo evidence."}
        </div>
        {statusMsg && (
          <div className="metric-sub" style={{ color: "var(--pass)", marginTop: 6 }}>
            {statusMsg}
          </div>
        )}
      </div>

      <div className="stack-sm">
        {items.map((item) => (
          <div key={item.item_key} className="card stack-sm">
            <div className="row-wrap" style={{ justifyContent: "space-between" }}>
              <strong>{item.label}</strong>
              <div className="row-wrap">
                <select
                  className="select"
                  style={{ width: 150 }}
                  value={item.severity}
                  onChange={(e) => {
                    const sev = e.target.value as PhysicalConditionSeverity;
                    setItems((prev) =>
                      prev.map((x) =>
                        x.item_key === item.item_key ? { ...x, severity: sev } : x
                      )
                    );
                  }}
                >
                  {SEVERITIES.map((s) => (
                    <option key={s} value={s}>
                      {s}
                    </option>
                  ))}
                </select>
                <label className="btn" style={{ cursor: activeSession ? "pointer" : "not-allowed" }}>
                  <Camera size={13} /> Attach Photo ({item.evidence_ids.length})
                  <input
                    type="file"
                    accept="image/*"
                    style={{ display: "none" }}
                    disabled={!activeSession}
                    onChange={(e) => void handlePhotoUpload(item, e.target.files?.[0])}
                  />
                </label>
                <button
                  className="btn btn-primary"
                  disabled={!activeSession}
                  onClick={() => void handleSaveItem(item)}
                >
                  <Save size={13} /> Save
                </button>
              </div>
            </div>
            <input
              className="input"
              value={item.notes}
              onChange={(e) => {
                const val = e.target.value;
                setItems((prev) =>
                  prev.map((x) =>
                    x.item_key === item.item_key ? { ...x, notes: val } : x
                  )
                );
              }}
              placeholder="Optional inspector notes (location, size, observation)..."
            />
          </div>
        ))}
      </div>

      {evidence.length > 0 && (
        <div className="card stack-sm">
          <div className="card-title">Attached Evidence Vault ({evidence.length})</div>
          <table className="kv-table">
            <thead>
              <tr><th>Item</th><th>Kind</th><th>Local Path</th><th>SHA-256</th></tr>
            </thead>
            <tbody>
              {evidence.map((ev) => (
                <tr key={ev.id}>
                  <td>{ev.related_result_id ?? "General"}</td>
                  <td>{ev.kind}</td>
                  <td className="mono">{ev.file_path}</td>
                  <td className="mono">{ev.sha256.slice(0, 16)}...</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
};
