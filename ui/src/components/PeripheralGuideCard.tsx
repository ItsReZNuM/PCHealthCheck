import React from "react";
import type { PeripheralGuide, TestStatus } from "../types/domain";

interface PeripheralGuideCardProps {
  guide: PeripheralGuide;
  detectionLabel?: string;
  actionButton?: React.ReactNode;
  onMarkStatus: (status: TestStatus) => void;
}

const renderPortSvg = (assetId: string) => {
  const stroke = "#38bdf8";
  const muted = "#64748b";
  if (assetId.includes("usb_c") || assetId.includes("thunderbolt")) {
    return (
      <svg width="72" height="44" viewBox="0 0 72 44" aria-hidden="true">
        <rect x="8" y="12" width="56" height="20" rx="10" fill="none" stroke={stroke} strokeWidth="2" />
        <rect x="18" y="20" width="36" height="4" rx="2" fill={muted} />
      </svg>
    );
  }
  if (assetId.includes("usb_a")) {
    return (
      <svg width="72" height="44" viewBox="0 0 72 44" aria-hidden="true">
        <rect x="8" y="10" width="56" height="24" rx="3" fill="none" stroke={stroke} strokeWidth="2" />
        <rect x="14" y="14" width="44" height="7" fill={muted} />
      </svg>
    );
  }
  if (assetId.includes("video")) {
    return (
      <svg width="72" height="44" viewBox="0 0 72 44" aria-hidden="true">
        <polygon points="10,12 62,12 62,25 55,32 17,32 10,25" fill="none" stroke={stroke} strokeWidth="2" />
        <line x1="20" y1="22" x2="52" y2="22" stroke={muted} strokeWidth="3" />
      </svg>
    );
  }
  if (assetId.includes("ethernet")) {
    return (
      <svg width="72" height="44" viewBox="0 0 72 44" aria-hidden="true">
        <path d="M14 10 H58 V30 H44 V36 H28 V30 H14 Z" fill="none" stroke={stroke} strokeWidth="2" />
        <line x1="22" y1="14" x2="22" y2="20" stroke={muted} strokeWidth="2" />
        <line x1="30" y1="14" x2="30" y2="20" stroke={muted} strokeWidth="2" />
        <line x1="38" y1="14" x2="38" y2="20" stroke={muted} strokeWidth="2" />
        <line x1="46" y1="14" x2="46" y2="20" stroke={muted} strokeWidth="2" />
      </svg>
    );
  }
  if (assetId.includes("audio_jack")) {
    return (
      <svg width="72" height="44" viewBox="0 0 72 44" aria-hidden="true">
        <circle cx="36" cy="22" r="14" fill="none" stroke={stroke} strokeWidth="2" />
        <circle cx="36" cy="22" r="6" fill={muted} />
      </svg>
    );
  }
  return (
    <svg width="72" height="44" viewBox="0 0 72 44" aria-hidden="true">
      <rect x="10" y="10" width="52" height="24" rx="4" fill="none" stroke={stroke} strokeWidth="2" />
      <rect x="20" y="18" width="32" height="8" rx="2" fill={muted} />
    </svg>
  );
};

export const PeripheralGuideCard: React.FC<PeripheralGuideCardProps> = ({
  guide,
  detectionLabel,
  actionButton,
  onMarkStatus,
}) => {
  const statusClass =
    guide.status === "PASS"
      ? "badge-pass"
      : guide.status === "FAIL"
      ? "badge-fail"
      : guide.status === "WARNING"
      ? "badge-warn"
      : "badge-neutral";

  const connLabel =
    detectionLabel ??
    (guide.connection_state.state === "Detected"
      ? guide.connection_state.detail
      : guide.connection_state.state);

  return (
    <div className="card stack-sm">
      <div className="row-wrap" style={{ justifyContent: "space-between" }}>
        <div className="row-wrap">
          {renderPortSvg(guide.visual_asset_id)}
          <div>
            <div style={{ fontWeight: 600, fontSize: 15 }}>{guide.target_name}</div>
            <div className="metric-sub">{guide.objective}</div>
          </div>
        </div>
        <span className={`badge ${statusClass}`}>{guide.status}</span>
      </div>

      <table className="kv-table">
        <tbody>
          <tr>
            <th>Required Device</th>
            <td>{guide.required_device}</td>
          </tr>
          <tr>
            <th>Connection Detection</th>
            <td className="mono">{connLabel}</td>
          </tr>
          <tr>
            <th>Step-by-Step Guide</th>
            <td>
              <ol style={{ margin: 0, paddingLeft: 18 }}>
                {guide.steps.map((s, idx) => (
                  <li key={idx}>{s}</li>
                ))}
              </ol>
            </td>
          </tr>
        </tbody>
      </table>

      <div className="row-wrap">
        {actionButton}
        <button className="btn btn-primary" onClick={() => onMarkStatus("PASS")}>
          Mark PASS
        </button>
        <button className="btn" onClick={() => onMarkStatus("WARNING")}>
          Mark WARNING
        </button>
        <button className="btn" onClick={() => onMarkStatus("FAIL")}>
          Mark FAIL
        </button>
        {guide.allow_skip && (
          <button className="btn" onClick={() => onMarkStatus("SKIPPED")}>
            Skip (Not Available)
          </button>
        )}
      </div>
    </div>
  );
};
