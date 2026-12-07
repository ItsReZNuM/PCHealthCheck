import React, { useEffect, useState } from "react";
import { AlertTriangle, Flame, Pause, Play, Square } from "lucide-react";
import { api } from "../api/tauriClient";
import type {
  BenchmarkAndStressRecord,
  InspectionProfile,
  SessionDetail,
  StressIntensity,
  StressProgressSnapshot,
  StressTestKind,
} from "../types/domain";

interface StressTestingViewProps {
  activeSession: SessionDetail | null;
}

export const StressTestingView: React.FC<StressTestingViewProps> = ({ activeSession }) => {
  const [kind, setKind] = useState<StressTestKind>("CPU_STRESS");
  const [profile, setProfile] = useState<InspectionProfile>("STANDARD_INSPECTION");
  const [durationSecs, setDurationSecs] = useState(15);
  const [intensity, setIntensity] = useState<StressIntensity>("MEDIUM");
  const [maxCutoffC, setMaxCutoffC] = useState(92);
  const [launchVisualGpu, setLaunchVisualGpu] = useState(true);
  const [consentAck, setConsentAck] = useState(false);

  const [progress, setProgress] = useState<StressProgressSnapshot | null>(null);
  const [history, setHistory] = useState<BenchmarkAndStressRecord[]>([]);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    if (activeSession) {
      void api.listBenchmarksAndStress(activeSession.session.id).then(setHistory).catch(() => {});
    }
  }, [activeSession]);

  useEffect(() => {
    const timer = window.setInterval(() => {
      void api
        .getStressProgress()
        .then(setProgress)
        .catch(() => {});
    }, 500);
    return () => window.clearInterval(timer);
  }, []);

  const handleStart = async () => {
    setErrorMsg(null);
    try {
      const rec = await api.runStressOrBenchmark(activeSession?.session.id ?? null, {
        kind,
        profile,
        duration_secs: durationSecs,
        intensity,
        max_temp_cutoff_c: maxCutoffC,
        user_consented: consentAck,
        launch_visual_gpu_window: launchVisualGpu,
      });
      setHistory((prev) => [rec, ...prev]);
      setProgress(await api.getStressProgress());
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="stack-md">
      <div className="banner banner-warn">
        <AlertTriangle size={18} color="#f59e0b" />
        <div>
          <strong>Thermal &amp; Power Safety Warning:</strong> Stress tests place sustained load on
          CPU/GPU/RAM. Ensure AC power and unobstructed airflow. Thermal watchdog automatically aborts
          if any available CPU/GPU sensor reaches <strong>{maxCutoffC} °C</strong>. If temperature
          sensors are unavailable on this board, keep duration conservative and monitor exhaust heat.
        </div>
      </div>

      {errorMsg && <div className="banner banner-fail">{errorMsg}</div>}

      <div className="grid-2">
        <div className="card stack-md">
          <div className="card-title">
            <span>Stress Test Configuration</span>
            <Flame size={15} />
          </div>

          <div className="grid-cards" style={{ gridTemplateColumns: "1fr 1fr", gap: 10 }}>
            <div>
              <label className="field-label" htmlFor="stress-kind">Workload</label>
              <select
                id="stress-kind"
                className="select"
                value={kind}
                onChange={(e) => setKind(e.target.value as StressTestKind)}
              >
                <option value="CPU_STRESS">CPU Stress Test</option>
                <option value="GPU_STRESS">GPU Stress Test (wgpu)</option>
                <option value="RAM_STRESS">RAM Stress Test</option>
                <option value="THERMAL_COMBINED_STRESS">Combined Thermal Stress</option>
                <option value="BATTERY_DISCHARGE_MONITOR">Battery Discharge Monitor</option>
              </select>
            </div>
            <div>
              <label className="field-label" htmlFor="stress-prof">Profile</label>
              <select
                id="stress-prof"
                className="select"
                value={profile}
                onChange={(e) => setProfile(e.target.value as InspectionProfile)}
              >
                <option value="QUICK_CHECK">Quick Check</option>
                <option value="STANDARD_INSPECTION">Standard Inspection</option>
                <option value="FULL_DIAGNOSTIC">Full Diagnostic</option>
                <option value="EXTENDED_STRESS_TEST">Extended Stress Test</option>
                <option value="CUSTOM_TEST">Custom Test</option>
              </select>
            </div>
            <div>
              <label className="field-label" htmlFor="stress-dur">Duration (seconds)</label>
              <input
                id="stress-dur"
                type="number"
                min={5}
                max={1800}
                className="input"
                value={durationSecs}
                onChange={(e) => setDurationSecs(Number(e.target.value))}
              />
            </div>
            <div>
              <label className="field-label" htmlFor="stress-int">Intensity</label>
              <select
                id="stress-int"
                className="select"
                value={intensity}
                onChange={(e) => setIntensity(e.target.value as StressIntensity)}
              >
                <option value="LOW">Low</option>
                <option value="MEDIUM">Medium</option>
                <option value="HIGH">High</option>
              </select>
            </div>
            <div>
              <label className="field-label" htmlFor="stress-cutoff">Thermal Safety Cutoff (°C)</label>
              <input
                id="stress-cutoff"
                type="number"
                min={70}
                max={102}
                className="input"
                value={maxCutoffC}
                onChange={(e) => setMaxCutoffC(Number(e.target.value))}
              />
            </div>
          </div>

          {(kind === "GPU_STRESS" || kind === "THERMAL_COMBINED_STRESS") && (
            <label style={{ display: "inline-flex", alignItems: "center", gap: 8, fontSize: 13 }}>
              <input
                type="checkbox"
                checked={launchVisualGpu}
                onChange={(e) => setLaunchVisualGpu(e.target.checked)}
              />
              Open native 3D wgpu stress viewport window
            </label>
          )}

          <label style={{ display: "inline-flex", alignItems: "center", gap: 8, fontSize: 13 }}>
            <input
              type="checkbox"
              checked={consentAck}
              onChange={(e) => setConsentAck(e.target.checked)}
            />
            I confirm thermal/power safety conditions and consent to start this heavy stress workload.
          </label>

          <div className="row-wrap">
            {!progress?.running ? (
              <button
                className="btn btn-primary"
                disabled={!consentAck}
                onClick={handleStart}
              >
                <Play size={14} /> Start Stress Test
              </button>
            ) : (
              <>
                <button
                  className="btn"
                  onClick={() => api.setStressPaused(!progress.paused)}
                >
                  <Pause size={14} /> {progress.paused ? "Resume" : "Pause"}
                </button>
                <button className="btn" onClick={() => api.stopStressTest()}>
                  <Square size={14} /> Stop Immediately
                </button>
              </>
            )}
          </div>
        </div>

        <div className="card stack-md">
          <div className="card-title">Live Stress Telemetry &amp; Watchdog</div>
          <div className="metric-value">
            {progress ? `${progress.progress_pct.toFixed(0)}%` : "0%"}
          </div>
          <div
            style={{
              height: 10,
              borderRadius: 999,
              background: "var(--bg-canvas)",
              overflow: "hidden",
              border: "1px solid var(--border-subtle)",
            }}
          >
            <div
              style={{
                width: `${progress?.progress_pct ?? 0}%`,
                height: "100%",
                background: progress?.warning_or_abort ? "var(--warn)" : "var(--accent)",
                transition: "width 250ms ease",
              }}
            />
          </div>
          <table className="kv-table">
            <tbody>
              <tr><th>State</th><td>{progress?.running ? (progress.paused ? "PAUSED" : "RUNNING") : "IDLE"}</td></tr>
              <tr><th>Elapsed / Total</th><td>{progress?.elapsed_secs.toFixed(1) ?? "0.0"}s / {progress?.total_secs ?? 0}s</td></tr>
              <tr><th>CPU Temp</th><td>{progress?.latest_cpu_temp_c != null ? `${progress.latest_cpu_temp_c.toFixed(1)} °C` : "Unavailable"}</td></tr>
              <tr><th>GPU Temp</th><td>{progress?.latest_gpu_temp_c != null ? `${progress.latest_gpu_temp_c.toFixed(1)} °C` : "Unavailable"}</td></tr>
              <tr><th>CPU Clock</th><td>{progress?.latest_clock_mhz != null ? `${progress.latest_clock_mhz.toFixed(0)} MHz` : "Unavailable"}</td></tr>
              <tr><th>Throughput</th><td className="mono">{progress?.operations_metric ?? "Idle"}</td></tr>
            </tbody>
          </table>
          {progress?.warning_or_abort && (
            <div className="banner banner-warn">{progress.warning_or_abort}</div>
          )}
        </div>
      </div>

      <div className="card stack-sm">
        <div className="card-title">Recorded Stress &amp; Benchmark Runs ({history.length})</div>
        {history.length === 0 ? (
          <div className="metric-sub">No stress runs stored for the active session yet.</div>
        ) : (
          <table className="kv-table">
            <thead>
              <tr><th>Time</th><th>Type</th><th>Workload</th><th>Duration</th><th>Metrics</th><th>Abort / Status</th></tr>
            </thead>
            <tbody>
              {history.map((h) => (
                <tr key={h.id}>
                  <td className="mono">{new Date(h.executed_at).toLocaleString()}</td>
                  <td>{h.engine_type}</td>
                  <td>{h.test_name}</td>
                  <td>{(h.duration_ms / 1000).toFixed(1)}s</td>
                  <td className="mono">{JSON.stringify(h.metrics)}</td>
                  <td>{h.aborted_reason ?? "Completed"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
};
