import React, { useEffect, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Download,
  FileSpreadsheet,
  FileText,
  Globe,
  RefreshCw,
  Save,
  ShieldAlert,
} from "lucide-react";
import { api } from "../api/tauriClient";
import type {
  GeneratedReportRecord,
  InspectionScoreSummary,
  ReportFormat,
  ScoringCategoryKey,
  ScoringWeightsConfig,
  SessionDetail,
} from "../types/domain";

interface ReportsViewProps {
  activeSession: SessionDetail | null;
  scores: InspectionScoreSummary | null;
  onRefreshScores: () => Promise<void>;
  onScoresUpdated: (summary: InspectionScoreSummary) => void;
}

const CATEGORY_LABELS: Record<ScoringCategoryKey, string> = {
  cpu: "CPU",
  gpu: "GPU",
  ram: "RAM",
  storage: "Storage",
  battery: "Battery",
  display: "Display",
  keyboard_touchpad: "Keyboard & Touchpad",
  audio_webcam: "Audio & Webcam",
  ports_connectivity: "Ports & Connectivity",
  thermal_cooling: "Thermal & Cooling",
  firmware_software: "Firmware & Software",
  physical_condition: "Physical Condition",
};

function scoreBadgeClass(score: number | null): string {
  if (score == null) return "badge-neutral";
  if (score >= 80) return "badge-pass";
  if (score >= 55) return "badge-warn";
  return "badge-fail";
}

export const ReportsView: React.FC<ReportsViewProps> = ({
  activeSession,
  scores,
  onRefreshScores,
  onScoresUpdated,
}) => {
  const [weightsConfig, setWeightsConfig] = useState<ScoringWeightsConfig | null>(null);
  const [reports, setReports] = useState<GeneratedReportRecord[]>([]);
  const [loading, setLoading] = useState(false);
  const [savingWeights, setSavingWeights] = useState(false);
  const [exportingFormat, setExportingFormat] = useState<ReportFormat | null>(null);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  // Report Metadata Form
  const [shopName, setShopName] = useState("");
  const [inspectorName, setInspectorName] = useState("");
  const [customerName, setCustomerName] = useState("");
  const [suggestedPrice, setSuggestedPrice] = useState("");
  const [signatureText, setSignatureText] = useState("");
  const [summaryNotes, setSummaryNotes] = useState("");
  const [recommendationsText, setRecommendationsText] = useState("");
  const [redactSensitive, setRedactSensitive] = useState(false);

  const sessionId = activeSession?.session.id ?? null;

  useEffect(() => {
    void loadWeightsAndReports();
  }, [sessionId]);

  const loadWeightsAndReports = async () => {
    setLoading(true);
    setErrorMsg(null);
    try {
      const [w, repList] = await Promise.all([
        api.getScoringWeights(),
        sessionId ? api.listSessionReports(sessionId) : Promise.resolve([]),
      ]);
      setWeightsConfig(w);
      setReports(repList);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  const handleWeightChange = (key: ScoringCategoryKey, raw: string) => {
    if (!weightsConfig) return;
    const parsed = Math.max(0, Math.min(100, Math.round(Number(raw) || 0)));
    setWeightsConfig({
      weights: {
        ...weightsConfig.weights,
        [key]: parsed,
      },
    });
  };

  const handleSaveWeights = async () => {
    if (!weightsConfig) return;
    setSavingWeights(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      const saved = await api.updateScoringWeights(weightsConfig);
      setWeightsConfig(saved);
      const updatedScores = await api.computeSessionScores(sessionId);
      onScoresUpdated(updatedScores);
      setStatusMsg("Scoring weights updated and health indices recalculated.");
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setSavingWeights(false);
    }
  };

  const handleExport = async (format: ReportFormat) => {
    if (!sessionId) {
      setErrorMsg("Create or open an inspection session before exporting a report.");
      return;
    }
    setExportingFormat(format);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      const technicalRecommendations = recommendationsText
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter((line) => line.length > 0);

      const record = await api.generateSessionReport(sessionId, {
        format,
        redact_sensitive: redactSensitive,
        shop_name: shopName.trim() || null,
        inspector_name: inspectorName.trim() || null,
        customer_name: customerName.trim() || null,
        suggested_price: suggestedPrice.trim() || null,
        summary_notes: summaryNotes.trim() || null,
        signature_text: signatureText.trim() || null,
        technical_recommendations: technicalRecommendations,
      });

      setReports(await api.listSessionReports(sessionId));
      setStatusMsg(
        `Generated ${record.format} report (${record.redacted_sensitive ? "Redacted" : "Full"}) at: ${record.file_path}`
      );
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setExportingFormat(null);
    }
  };

  const configuredSum = weightsConfig
    ? Object.values(weightsConfig.weights).reduce((acc, v) => acc + v, 0)
    : 0;

  return (
    <div className="stack-md">
      <div className="card">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <div>
            <div className="card-title">Transparent Scoring &amp; Report Generator</div>
            <div className="metric-sub">
              12-category weighted scoring with non-masking critical safeguards and offline PDF, HTML, JSON &amp; CSV export.
            </div>
          </div>
          <button
            className="btn btn-primary"
            onClick={() => void onRefreshScores()}
            disabled={loading}
          >
            <RefreshCw size={14} className={loading ? "spin" : ""} />
            Recompute Scores
          </button>
        </div>
      </div>

      {errorMsg && (
        <div className="banner banner-fail" role="alert">
          <AlertTriangle size={18} color="#ef4444" />
          <div>{errorMsg}</div>
        </div>
      )}

      {statusMsg && (
        <div className="banner banner-pass">
          <CheckCircle2 size={18} color="#22c55e" />
          <div className="mono" style={{ fontSize: 12 }}>{statusMsg}</div>
        </div>
      )}

      {scores?.is_provisional && (
        <div className="banner banner-warn">
          <AlertTriangle size={18} color="#f59e0b" />
          <div>
            <strong>Provisional Score Notice:</strong> Inspection completeness is below 100% or contains
            unverified/skipped tests. Skipped and untested checks never receive passing credit.
          </div>
        </div>
      )}

      {scores && scores.critical_issues.length > 0 && (
        <div className="banner banner-fail">
          <ShieldAlert size={18} color="#ef4444" />
          <div className="stack-md" style={{ gap: 4 }}>
            <div>
              <strong>
                {scores.critical_issues.length} Critical Issue(s) Detected (Non-Masking Guard Active):
              </strong>
            </div>
            {scores.critical_issues.map((issue, idx) => (
              <div key={`${issue.source}-${idx}`} style={{ fontSize: 12 }}>
                <span className="badge badge-fail" style={{ marginRight: 6 }}>
                  {issue.severity}
                </span>
                <strong>{issue.title}</strong> ({CATEGORY_LABELS[issue.category] ?? issue.category}):{" "}
                {issue.detail}
              </div>
            ))}
          </div>
        </div>
      )}

      {scores && (
        <div className="grid-cards">
          <div className="card">
            <div className="card-title">
              <span>Overall Health Score</span>
              <span className={`badge ${scoreBadgeClass(scores.overall_health_score)}`}>
                {scores.is_provisional ? "PROVISIONAL" : "FINAL"}
              </span>
            </div>
            <div className="metric-value">{scores.overall_health_score.toFixed(1)} / 100</div>
            <div className="metric-sub">{scores.overall_explanation}</div>
          </div>

          <div className="card">
            <div className="card-title">
              <span>Inspection Completeness</span>
              <span className="badge badge-info">COVERAGE</span>
            </div>
            <div className="metric-value">{scores.inspection_completeness_pct.toFixed(1)}%</div>
            <div className="metric-sub">{scores.completeness_explanation}</div>
          </div>

          <div className="card">
            <div className="card-title">
              <span>Hardware Health</span>
              <span className={`badge ${scoreBadgeClass(scores.hardware_health_score)}`}>HW</span>
            </div>
            <div className="metric-value">{scores.hardware_health_score.toFixed(1)} / 100</div>
            <div className="metric-sub">{scores.hardware_explanation}</div>
          </div>

          <div className="card">
            <div className="card-title">
              <span>Software &amp; Firmware</span>
              <span className={`badge ${scoreBadgeClass(scores.software_health_score)}`}>SW</span>
            </div>
            <div className="metric-value">{scores.software_health_score.toFixed(1)} / 100</div>
            <div className="metric-sub">{scores.software_explanation}</div>
          </div>

          <div className="card">
            <div className="card-title">
              <span>Physical Condition</span>
              <span className={`badge ${scoreBadgeClass(scores.physical_condition_score)}`}>
                COSMETIC
              </span>
            </div>
            <div className="metric-value">{scores.physical_condition_score.toFixed(1)} / 100</div>
            <div className="metric-sub">{scores.physical_explanation}</div>
          </div>

          <div className="card">
            <div className="card-title">
              <span>Battery Health</span>
              <span className={`badge ${scoreBadgeClass(scores.battery_health_score)}`}>
                BATTERY
              </span>
            </div>
            <div className="metric-value">
              {scores.battery_health_score != null
                ? `${scores.battery_health_score.toFixed(1)} / 100`
                : "N/A"}
            </div>
            <div className="metric-sub">{scores.battery_explanation}</div>
          </div>

          <div className="card">
            <div className="card-title">
              <span>Thermal Health</span>
              <span className={`badge ${scoreBadgeClass(scores.thermal_health_score)}`}>
                THERMAL
              </span>
            </div>
            <div className="metric-value">
              {scores.thermal_health_score != null
                ? `${scores.thermal_health_score.toFixed(1)} / 100`
                : "N/A"}
            </div>
            <div className="metric-sub">{scores.thermal_explanation}</div>
          </div>

          <div className="card">
            <div className="card-title">
              <span>Critical Failures</span>
              <span
                className={`badge ${
                  scores.critical_issues.length > 0 ? "badge-fail" : "badge-pass"
                }`}
              >
                {scores.critical_issues.length > 0 ? "ALERT" : "CLEAR"}
              </span>
            </div>
            <div className="metric-value">{scores.critical_issues.length}</div>
            <div className="metric-sub">
              {scores.critical_issues.length > 0
                ? "Critical failures cap overall health score and cannot be averaged away."
                : "No critical hardware, SMART, thermal, or security failures detected."}
            </div>
          </div>
        </div>
      )}

      <div className="card stack-md">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <div>
            <div className="card-title">12-Category Breakdown &amp; Configurable Weights</div>
            <div className="metric-sub">
              Configured Weight Total: <strong>{configuredSum}</strong> (dynamically re-normalized across available hardware).
            </div>
          </div>
          <button
            className="btn btn-primary"
            onClick={() => void handleSaveWeights()}
            disabled={savingWeights || !weightsConfig}
          >
            <Save size={14} />
            {savingWeights ? "Saving..." : "Save Weights & Recompute"}
          </button>
        </div>

        <div style={{ overflowX: "auto" }}>
          <table className="kv-table">
            <thead>
              <tr>
                <th>Category</th>
                <th>Config Weight</th>
                <th>Effective %</th>
                <th>Score</th>
                <th>Pass / Warn / Fail / Skip / N/A</th>
                <th>Calculation Explanation</th>
              </tr>
            </thead>
            <tbody>
              {(scores?.categories ?? []).map((cat) => (
                <tr key={cat.category}>
                  <td style={{ fontWeight: 600 }}>
                    {CATEGORY_LABELS[cat.category] ?? cat.category}
                  </td>
                  <td>
                    <input
                      type="number"
                      className="input"
                      style={{ width: 72, padding: "4px 6px" }}
                      min={0}
                      max={100}
                      step={1}
                      value={
                        weightsConfig?.weights[cat.category] ?? cat.configured_weight
                      }
                      onChange={(e) => handleWeightChange(cat.category, e.target.value)}
                      aria-label={`Weight for ${CATEGORY_LABELS[cat.category] ?? cat.category}`}
                    />
                  </td>
                  <td className="mono">{cat.effective_weight_pct.toFixed(1)}%</td>
                  <td>
                    <span className={`badge ${scoreBadgeClass(cat.score)}`}>
                      {cat.score != null ? `${cat.score.toFixed(1)}` : "N/A"}
                    </span>
                    {cat.contains_estimates && (
                      <span className="badge badge-warn" style={{ marginLeft: 4 }}>
                        EST
                      </span>
                    )}
                  </td>
                  <td className="mono" style={{ fontSize: 12 }}>
                    {cat.passed_count} / {cat.warning_count} / {cat.failed_count} /{" "}
                    {cat.skipped_count} / {cat.not_available_count}
                  </td>
                  <td style={{ fontSize: 12 }}>{cat.explanation}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>

      <div className="grid-2">
        <div className="card stack-md">
          <div className="card-title">Report Metadata &amp; Export Options</div>
          {!activeSession && (
            <div className="banner banner-warn">
              <AlertTriangle size={16} color="#f59e0b" />
              <div>
                Open or create an inspection session first to generate and archive reports.
              </div>
            </div>
          )}

          <div className="grid-2">
            <div>
              <label className="field-label" htmlFor="rep-shop">
                Shop / Refurbisher Name
              </label>
              <input
                id="rep-shop"
                className="input"
                placeholder="Optional shop header"
                value={shopName}
                onChange={(e) => setShopName(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label" htmlFor="rep-inspector">
                Inspector / Technician Name
              </label>
              <input
                id="rep-inspector"
                className="input"
                placeholder="Technician name"
                value={inspectorName}
                onChange={(e) => setInspectorName(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label" htmlFor="rep-customer">
                Customer / Buyer Name
              </label>
              <input
                id="rep-customer"
                className="input"
                placeholder="Optional customer name"
                value={customerName}
                onChange={(e) => setCustomerName(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label" htmlFor="rep-price">
                Suggested Price / Valuation
              </label>
              <input
                id="rep-price"
                className="input"
                placeholder="e.g. $480 / Grade A"
                value={suggestedPrice}
                onChange={(e) => setSuggestedPrice(e.target.value)}
              />
            </div>
          </div>

          <div>
            <label className="field-label" htmlFor="rep-sig">
              Inspector Sign-Off / Signature Text
            </label>
            <input
              id="rep-sig"
              className="input"
              placeholder="e.g. Verified offline by Senior Refurb Technician"
              value={signatureText}
              onChange={(e) => setSignatureText(e.target.value)}
            />
          </div>

          <div>
            <label className="field-label" htmlFor="rep-summary">
              Summary Notes
            </label>
            <textarea
              id="rep-summary"
              className="input"
              rows={2}
              placeholder="Overall diagnostic summary notes for buyer or QA file..."
              value={summaryNotes}
              onChange={(e) => setSummaryNotes(e.target.value)}
            />
          </div>

          <div>
            <label className="field-label" htmlFor="rep-recs">
              Technical Recommendations (One per line)
            </label>
            <textarea
              id="rep-recs"
              className="input"
              rows={3}
              placeholder="Replace thermal paste&#10;Re-test USB-C Alt Mode with external DP display"
              value={recommendationsText}
              onChange={(e) => setRecommendationsText(e.target.value)}
            />
          </div>

          <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13 }}>
            <input
              type="checkbox"
              checked={redactSensitive}
              onChange={(e) => setRedactSensitive(e.target.checked)}
            />
            Redact sensitive identifiers (serial numbers, MAC addresses, Windows hostname/username)
          </label>

          <div className="row-wrap">
            <button
              className="btn btn-primary"
              disabled={!activeSession || exportingFormat !== null}
              onClick={() => void handleExport("PDF")}
            >
              <FileText size={14} />
              {exportingFormat === "PDF" ? "Generating PDF..." : "Export PDF"}
            </button>
            <button
              className="btn"
              disabled={!activeSession || exportingFormat !== null}
              onClick={() => void handleExport("HTML")}
            >
              <Globe size={14} />
              {exportingFormat === "HTML" ? "Generating HTML..." : "Export HTML"}
            </button>
            <button
              className="btn"
              disabled={!activeSession || exportingFormat !== null}
              onClick={() => void handleExport("JSON")}
            >
              <Download size={14} />
              {exportingFormat === "JSON" ? "Generating JSON..." : "Export JSON"}
            </button>
            <button
              className="btn"
              disabled={!activeSession || exportingFormat !== null}
              onClick={() => void handleExport("CSV")}
            >
              <FileSpreadsheet size={14} />
              {exportingFormat === "CSV" ? "Generating CSV..." : "Export CSV"}
            </button>
          </div>
        </div>

        <div className="card stack-md">
          <div className="card-title">
            <span>Generated Reports Archive</span>
            <span className="badge badge-info">{reports.length} File(s)</span>
          </div>
          {reports.length === 0 ? (
            <div className="metric-sub">
              No reports exported for this session yet. Choose PDF, HTML, JSON, or CSV to generate one locally.
            </div>
          ) : (
            <div style={{ overflowX: "auto" }}>
              <table className="kv-table">
                <thead>
                  <tr>
                    <th>Generated</th>
                    <th>Format</th>
                    <th>Score / Coverage</th>
                    <th>Privacy</th>
                    <th>Saved File Path</th>
                  </tr>
                </thead>
                <tbody>
                  {reports.map((rep) => (
                    <tr key={rep.id}>
                      <td className="mono" style={{ fontSize: 11 }}>
                        {new Date(rep.generated_at).toLocaleString()}
                      </td>
                      <td>
                        <span className="badge badge-info">{rep.format}</span>
                      </td>
                      <td className="mono" style={{ fontSize: 12 }}>
                        {rep.overall_score.toFixed(1)} ({rep.completeness_pct.toFixed(0)}%)
                      </td>
                      <td>
                        <span
                          className={`badge ${
                            rep.redacted_sensitive ? "badge-warn" : "badge-neutral"
                          }`}
                        >
                          {rep.redacted_sensitive ? "REDACTED" : "FULL"}
                        </span>
                      </td>
                      <td className="mono" style={{ fontSize: 11, wordBreak: "break-all" }}>
                        {rep.file_path}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
