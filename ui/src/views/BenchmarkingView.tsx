import React, { useEffect, useState } from "react";
import { Gauge, Play } from "lucide-react";
import { api } from "../api/tauriClient";
import type { BenchmarkAndStressRecord, DiagnosticOutcome, SessionDetail } from "../types/domain";

interface BenchmarkingViewProps {
  activeSession: SessionDetail | null;
  diagnostics: DiagnosticOutcome[];
  onRunDiagnostic: (moduleId: string) => Promise<void>;
  runningModuleId: string | null;
}

export const BenchmarkingView: React.FC<BenchmarkingViewProps> = ({
  activeSession,
  diagnostics,
  onRunDiagnostic,
  runningModuleId,
}) => {
  const [records, setRecords] = useState<BenchmarkAndStressRecord[]>([]);

  useEffect(() => {
    if (activeSession) {
      void api.listBenchmarksAndStress(activeSession.session.id).then(setRecords).catch(() => {});
    }
  }, [activeSession]);

  const cpuDiag = diagnostics.find((d) => d.module_id === "cpu_diagnostics");
  const gpuDiag = diagnostics.find((d) => d.module_id === "gpu_diagnostics");
  const ramDiag = diagnostics.find((d) => d.module_id === "ram_diagnostics");
  const storageDiag = diagnostics.find((d) => d.module_id === "storage_diagnostics");

  return (
    <div className="stack-md">
      <div className="card">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <div>
            <div className="card-title">
              <span>Hardware Benchmark Suite</span>
              <Gauge size={15} />
            </div>
            <div className="metric-sub">
              Runs deterministic, repeatable benchmarks with mutual-exclusion locking (no simultaneous
              overlapping runs that distort results).
            </div>
          </div>
          <div className="row-wrap">
            {(
              [
                ["cpu_diagnostics", "CPU Benchmark"],
                ["gpu_diagnostics", "GPU Benchmark"],
                ["ram_diagnostics", "RAM Bandwidth"],
                ["storage_diagnostics", "Storage Benchmark"],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                className="btn btn-primary"
                disabled={Boolean(runningModuleId)}
                onClick={() => onRunDiagnostic(id)}
              >
                <Play size={13} /> {runningModuleId === id ? "Running..." : label}
              </button>
            ))}
          </div>
        </div>
      </div>

      <div className="grid-cards">
        <div className="card">
          <div className="card-title">CPU Compute</div>
          <div className="metric-value">
            {cpuDiag
              ? `${Number((cpuDiag.details as { single_core_int_mops?: number }).single_core_int_mops ?? 0).toFixed(0)} MOPS (1T)`
              : "Not Run"}
          </div>
          <div className="metric-sub">
            {cpuDiag
              ? `Multi-core: ${Number((cpuDiag.details as { multi_core_int_mops?: number }).multi_core_int_mops ?? 0).toFixed(0)} MOPS · ${(cpuDiag.details as { reference_tier?: string }).reference_tier ?? ""}`
              : "Execute CPU Benchmark above."}
          </div>
        </div>

        <div className="card">
          <div className="card-title">GPU Render &amp; Compute</div>
          <div className="metric-value">
            {gpuDiag
              ? `${Number((gpuDiag.details as { fps_1pct_low?: number }).fps_1pct_low ?? 0).toFixed(1)} FPS (1% Low)`
              : "Not Run"}
          </div>
          <div className="metric-sub">
            {gpuDiag
              ? `Avg frame: ${Number((gpuDiag.details as { avg_frame_time_ms?: number }).avg_frame_time_ms ?? 0).toFixed(2)} ms`
              : "Execute GPU Benchmark above."}
          </div>
        </div>

        <div className="card">
          <div className="card-title">RAM Bandwidth &amp; Latency</div>
          <div className="metric-value">
            {ramDiag
              ? `${Number((ramDiag.details as { read_bandwidth_gb_s?: number }).read_bandwidth_gb_s ?? 0).toFixed(1)} GB/s`
              : "Not Run"}
          </div>
          <div className="metric-sub">
            {ramDiag
              ? `Write: ${Number((ramDiag.details as { write_bandwidth_gb_s?: number }).write_bandwidth_gb_s ?? 0).toFixed(1)} GB/s · Latency: ${Number((ramDiag.details as { dram_latency_ns?: number }).dram_latency_ns ?? 0).toFixed(1)} ns`
              : "Execute RAM Bandwidth above."}
          </div>
        </div>

        <div className="card">
          <div className="card-title">Storage I/O (Non-Destructive)</div>
          <div className="metric-value">
            {storageDiag && (storageDiag.details as { benchmark?: { seq_read_mb_s?: number } }).benchmark
              ? `${Number((storageDiag.details as { benchmark: { seq_read_mb_s: number } }).benchmark.seq_read_mb_s).toFixed(0)} MB/s`
              : "Not Run"}
          </div>
          <div className="metric-sub">
            {storageDiag && (storageDiag.details as { benchmark?: { seq_write_mb_s?: number; rand_4k_read_mb_s?: number } }).benchmark
              ? `Write: ${Number((storageDiag.details as { benchmark: { seq_write_mb_s: number } }).benchmark.seq_write_mb_s).toFixed(0)} MB/s · 4K Rand: ${Number((storageDiag.details as { benchmark: { rand_4k_read_mb_s: number } }).benchmark.rand_4k_read_mb_s).toFixed(1)} MB/s`
              : "Execute Storage Benchmark above."}
          </div>
        </div>
      </div>

      {records.length > 0 && (
        <div className="card stack-sm">
          <div className="card-title">Engine Benchmark &amp; Stress History ({records.length})</div>
          <table className="kv-table">
            <thead>
              <tr><th>Time</th><th>Workload</th><th>Duration</th><th>Metrics</th></tr>
            </thead>
            <tbody>
              {records.map((r) => (
                <tr key={r.id}>
                  <td className="mono">{new Date(r.executed_at).toLocaleString()}</td>
                  <td>{r.test_name}</td>
                  <td>{(r.duration_ms / 1000).toFixed(1)}s</td>
                  <td className="mono">{JSON.stringify(r.metrics)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
};
