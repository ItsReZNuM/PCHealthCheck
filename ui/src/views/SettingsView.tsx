import React, { useState } from "react";
import { Database, Save } from "lucide-react";
import type { AppRuntimeInfo } from "../types/domain";

interface SettingsViewProps {
  runtime: AppRuntimeInfo | null;
  onUpdateProductName: (newName: string) => Promise<void>;
  onBackupDb: () => Promise<string>;
}

export const SettingsView: React.FC<SettingsViewProps> = ({
  runtime,
  onUpdateProductName,
  onBackupDb,
}) => {
  const [nameInput, setNameInput] = useState(runtime?.identity.product_name ?? "");
  const [statusMsg, setStatusMsg] = useState<string | null>(null);

  const handleRename = async (e: React.FormEvent) => {
    e.preventDefault();
    await onUpdateProductName(nameInput);
    setStatusMsg("Product branding updated in active runtime.");
  };

  const handleBackup = async () => {
    const dest = await onBackupDb();
    setStatusMsg(`SQLite database backed up to: ${dest}`);
  };

  return (
    <div className="grid-2">
      <form className="card stack-md" onSubmit={handleRename}>
        <div className="card-title">Branding &amp; Appearance</div>
        <div>
          <label className="field-label" htmlFor="brand-name-input">
            Product Name (Provisional / Configurable)
          </label>
          <input
            id="brand-name-input"
            className="input"
            value={nameInput}
            onChange={(e) => setNameInput(e.target.value)}
          />
        </div>
        <div className="metric-sub">
          Theme: Dark Theme (Locked per specification) · Language: English · Bundled Inter Font (Offline)
        </div>
        <div>
          <button className="btn btn-primary" type="submit">
            <Save size={14} /> Apply Product Name
          </button>
        </div>
        {statusMsg && <div className="metric-sub" style={{ color: "var(--pass)" }}>{statusMsg}</div>}
      </form>

      <div className="card stack-md">
        <div className="card-title">Local Storage &amp; Privacy</div>
        <table className="kv-table">
          <tbody>
            <tr><th>Database Path</th><td className="mono">{runtime?.db_path ?? "—"}</td></tr>
            <tr><th>Logs Directory</th><td className="mono">{runtime?.logs_dir ?? "—"}</td></tr>
            <tr><th>Network Policy</th><td>Strict Offline (`connect-src 'none'`; zero telemetry uploads)</td></tr>
          </tbody>
        </table>
        <div>
          <button className="btn" onClick={handleBackup}>
            <Database size={14} /> Create SQLite Backup
          </button>
        </div>
      </div>
    </div>
  );
};
