import React from "react";
import type { WorkflowStepDefinition } from "../types/domain";

interface RoadmapSectionViewProps {
  sectionTitle: string;
  targetPhase: number;
  summary: string;
  relatedSteps: WorkflowStepDefinition[];
}

export const RoadmapSectionView: React.FC<RoadmapSectionViewProps> = ({
  sectionTitle,
  targetPhase,
  summary,
  relatedSteps,
}) => (
  <div className="card stack-md">
    <div className="row-wrap" style={{ justifyContent: "space-between" }}>
      <div>
        <div className="card-title">{sectionTitle}</div>
        <div className="metric-value">Scheduled for Phase {targetPhase}</div>
      </div>
      <span className="badge badge-neutral">NOT YET IMPLEMENTED</span>
    </div>
    <p className="metric-sub" style={{ margin: 0 }}>
      {summary} Per engineering policy, no simulated buttons or placeholder test results are rendered
      before the underlying Rust diagnostic modules are implemented and verified.
    </p>
    {relatedSteps.length > 0 && (
      <div className="stack-sm">
        {relatedSteps.map((s) => (
          <div
            key={s.id}
            style={{
              padding: "10px 12px",
              borderRadius: "var(--radius-sm)",
              border: "1px solid var(--border-subtle)",
              background: "var(--bg-canvas)",
            }}
          >
            <div className="row-wrap" style={{ justifyContent: "space-between" }}>
              <strong>
                Step {s.step_number}: {s.title}
              </strong>
              <span className="badge badge-info">Phase {s.implemented_phase}</span>
            </div>
            <div className="metric-sub">{s.description}</div>
          </div>
        ))}
      </div>
    )}
  </div>
);
