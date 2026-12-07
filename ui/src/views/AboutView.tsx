import React from "react";
import type { AppRuntimeInfo } from "../types/domain";

export const AboutView: React.FC<{ runtime: AppRuntimeInfo | null }> = ({ runtime }) => (
  <div className="card stack-md">
    <div className="card-title">About Application</div>
    <table className="kv-table">
      <tbody>
        <tr><th>Product Name</th><td>{runtime?.identity.product_name ?? "PC Health & Refurb Inspector"}</td></tr>
        <tr><th>Version</th><td className="mono">{runtime?.identity.version ?? "0.1.0"}</td></tr>
        <tr><th>Edition</th><td>{runtime?.identity.edition ?? "Windows Desktop Edition"}</td></tr>
        <tr><th>HAL Backend</th><td className="mono">{runtime?.backend_name ?? "—"}</td></tr>
        <tr><th>Bootable Mode</th><td>{runtime?.is_bootable_env ? "Yes (Live USB)" : "No (Windows User-Mode; Bootable-ready HAL architecture)"}</td></tr>
      </tbody>
    </table>
    <p className="metric-sub" style={{ margin: 0 }}>
      Built in Stable Rust + Tauri 2 with strict local-only persistence, zero hidden network calls,
      and full separation between OS hardware abstraction and diagnostic/scoring engines.
    </p>
  </div>
);
