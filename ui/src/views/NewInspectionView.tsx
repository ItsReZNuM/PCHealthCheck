import React, { useState } from "react";
import { Play } from "lucide-react";
import type { CreateSessionRequest, InspectionProfile, WorkflowStepDefinition } from "../types/domain";

interface NewInspectionViewProps {
  steps: WorkflowStepDefinition[];
  creating: boolean;
  onStartSession: (req: CreateSessionRequest) => Promise<void>;
}

export const NewInspectionView: React.FC<NewInspectionViewProps> = ({
  steps,
  creating,
  onStartSession,
}) => {
  const [profile, setProfile] = useState<InspectionProfile>("STANDARD_INSPECTION");
  const [shopName, setShopName] = useState("");
  const [inspectorName, setInspectorName] = useState("");
  const [customerName, setCustomerName] = useState("");
  const [expectedModel, setExpectedModel] = useState("");
  const [expectedCpu, setExpectedCpu] = useState("");
  const [expectedRamGb, setExpectedRamGb] = useState("");
  const [expectedStorageGb, setExpectedStorageGb] = useState("");
  const [expectedGpu, setExpectedGpu] = useState("");

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const hasAdv =
      expectedModel.trim() ||
      expectedCpu.trim() ||
      expectedRamGb.trim() ||
      expectedStorageGb.trim() ||
      expectedGpu.trim();

    await onStartSession({
      profile,
      shop_name: shopName.trim() || null,
      inspector_name: inspectorName.trim() || null,
      customer_name: customerName.trim() || null,
      advertised_spec: hasAdv
        ? {
            expected_model: expectedModel.trim() || null,
            expected_cpu: expectedCpu.trim() || null,
            expected_ram_gb: expectedRamGb.trim() ? Number(expectedRamGb) : null,
            expected_storage_gb: expectedStorageGb.trim() ? Number(expectedStorageGb) : null,
            expected_gpu: expectedGpu.trim() || null,
          }
        : null,
    });
  };

  return (
    <div className="grid-2">
      <form className="card stack-md" onSubmit={handleSubmit}>
        <div>
          <div className="card-title">Create New Inspection Session</div>
          <p className="metric-sub" style={{ margin: 0 }}>
            Starts a locally persisted SQLite session and captures a full baseline hardware snapshot.
          </p>
        </div>

        <div>
          <label className="field-label" htmlFor="profile-select">
            Inspection Profile
          </label>
          <select
            id="profile-select"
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

        <div className="grid-cards" style={{ gridTemplateColumns: "1fr 1fr" }}>
          <div>
            <label className="field-label" htmlFor="shop-input">Shop / Lab Name (Optional)</label>
            <input
              id="shop-input"
              className="input"
              value={shopName}
              onChange={(e) => setShopName(e.target.value)}
              placeholder="e.g. Refurb Lab Tehran"
            />
          </div>
          <div>
            <label className="field-label" htmlFor="inspector-input">Inspector Name (Optional)</label>
            <input
              id="inspector-input"
              className="input"
              value={inspectorName}
              onChange={(e) => setInspectorName(e.target.value)}
              placeholder="Technician name"
            />
          </div>
        </div>

        <div>
          <label className="field-label" htmlFor="customer-input">Customer / Asset Tag (Optional)</label>
          <input
            id="customer-input"
            className="input"
            value={customerName}
            onChange={(e) => setCustomerName(e.target.value)}
            placeholder="Optional customer reference"
          />
        </div>

        <div style={{ borderTop: "1px solid var(--border-subtle)", paddingTop: 12 }}>
          <div className="card-title">Advertised Spec Comparison (Optional)</div>
          <p className="metric-sub" style={{ marginTop: 0, marginBottom: 10 }}>
            If supplied, differences against discovered hardware are recorded as observations for review.
          </p>
          <div className="grid-cards" style={{ gridTemplateColumns: "1fr 1fr", gap: 10 }}>
            <div>
              <label className="field-label" htmlFor="exp-model">Expected Model</label>
              <input
                id="exp-model"
                className="input"
                value={expectedModel}
                onChange={(e) => setExpectedModel(e.target.value)}
                placeholder="e.g. ThinkPad T14"
              />
            </div>
            <div>
              <label className="field-label" htmlFor="exp-cpu">Expected CPU</label>
              <input
                id="exp-cpu"
                className="input"
                value={expectedCpu}
                onChange={(e) => setExpectedCpu(e.target.value)}
                placeholder="e.g. i7-1265U"
              />
            </div>
            <div>
              <label className="field-label" htmlFor="exp-ram">Expected RAM (GB)</label>
              <input
                id="exp-ram"
                type="number"
                min={1}
                className="input"
                value={expectedRamGb}
                onChange={(e) => setExpectedRamGb(e.target.value)}
                placeholder="e.g. 16"
              />
            </div>
            <div>
              <label className="field-label" htmlFor="exp-storage">Expected Storage (GB)</label>
              <input
                id="exp-storage"
                type="number"
                min={1}
                className="input"
                value={expectedStorageGb}
                onChange={(e) => setExpectedStorageGb(e.target.value)}
                placeholder="e.g. 512"
              />
            </div>
            <div style={{ gridColumn: "1 / -1" }}>
              <label className="field-label" htmlFor="exp-gpu">Expected GPU</label>
              <input
                id="exp-gpu"
                className="input"
                value={expectedGpu}
                onChange={(e) => setExpectedGpu(e.target.value)}
                placeholder="e.g. RTX 3060"
              />
            </div>
          </div>
        </div>

        <button className="btn btn-primary" type="submit" disabled={creating}>
          <Play size={15} />
          {creating ? "Initializing Session & Scanning..." : "Start Inspection Session"}
        </button>
      </form>

      <div className="card">
        <div className="card-title">21-Step Inspection Workflow</div>
        <div className="stack-sm" style={{ maxHeight: 580, overflowY: "auto" }}>
          {steps.map((step) => (
            <div
              key={step.id}
              style={{
                padding: "9px 11px",
                borderRadius: "var(--radius-sm)",
                background: "var(--bg-canvas)",
                border: "1px solid var(--border-subtle)",
              }}
            >
              <div className="row-wrap" style={{ justifyContent: "space-between" }}>
                <strong>
                  {step.step_number}. {step.title}
                </strong>
                <span
                  className={`badge ${
                    step.implemented_phase <= 2 ? "badge-pass" : "badge-neutral"
                  }`}
                >
                  Phase {step.implemented_phase}
                </span>
              </div>
              <div className="metric-sub">{step.description}</div>
              <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 3 }}>
                Limitation: {step.limitations}
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
};
