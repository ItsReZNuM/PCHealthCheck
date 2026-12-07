import React, { useEffect, useRef, useState } from "react";
import { Maximize2, RefreshCw } from "lucide-react";
import type { DetailedDisplayInfo, TestStatus } from "../types/domain";

interface PixelMark {
  display_name: string;
  x_px: number;
  y_px: number;
  defect_type: "DEAD" | "STUCK" | "BRIGHT";
  pattern_name: string;
}

interface InteractiveDisplayTabProps {
  displays: DetailedDisplayInfo[];
  onRefreshDisplays: () => Promise<void>;
  onRecordResult: (
    status: TestStatus,
    summary: string,
    details: Record<string, unknown>
  ) => Promise<void>;
}

const PATTERNS = [
  { id: "black", label: "Pure Black (Bleed / Bright Pixels)", bg: "#000000" },
  { id: "white", label: "Pure White (Dead Pixels / Uniformity)", bg: "#ffffff" },
  { id: "red", label: "Pure Red (Subpixel Check)", bg: "#ff0000" },
  { id: "green", label: "Pure Green (Subpixel Check)", bg: "#00ff00" },
  { id: "blue", label: "Pure Blue (Subpixel Check)", bg: "#0000ff" },
  { id: "gray50", label: "50% Gray (Color Uniformity / DSE)", bg: "#808080" },
  {
    id: "gradient",
    label: "Gradient Ramp (Banding Check)",
    bg: "linear-gradient(90deg, #000000 0%, #ffffff 100%)",
  },
  { id: "ghosting", label: "Motion Ghosting / Flicker", bg: "#0f172a" },
] as const;

export const InteractiveDisplayTab: React.FC<InteractiveDisplayTabProps> = ({
  displays,
  onRefreshDisplays,
  onRecordResult,
}) => {
  const [patternIdx, setPatternIdx] = useState(0);
  const [fullscreenOpen, setFullscreenOpen] = useState(false);
  const [defectType, setDefectType] = useState<"DEAD" | "STUCK" | "BRIGHT">("DEAD");
  const [marks, setMarks] = useState<PixelMark[]>([]);
  const [motionX, setMotionX] = useState(0);
  const overlayRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!fullscreenOpen || PATTERNS[patternIdx].id !== "ghosting") {
      return;
    }
    let raf = 0;
    const start = performance.now();
    const tick = (now: number) => {
      const elapsed = (now - start) / 1000;
      const w = Math.max(window.innerWidth - 140, 200);
      setMotionX((elapsed * 420) % w);
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [fullscreenOpen, patternIdx]);

  useEffect(() => {
    if (!fullscreenOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setFullscreenOpen(false);
        if (document.fullscreenElement) {
          void document.exitFullscreen().catch(() => {});
        }
      } else if (e.key === "ArrowRight" || e.key === " ") {
        e.preventDefault();
        setPatternIdx((p) => (p + 1) % PATTERNS.length);
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        setPatternIdx((p) => (p - 1 + PATTERNS.length) % PATTERNS.length);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [fullscreenOpen]);

  const openPatternOverlay = async (idx: number) => {
    setPatternIdx(idx);
    setFullscreenOpen(true);
    setTimeout(() => {
      if (overlayRef.current?.requestFullscreen) {
        void overlayRef.current.requestFullscreen().catch(() => {});
      }
    }, 30);
  };

  const handleOverlayClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).closest(".overlay-toolbar")) return;
    const x = Math.round(e.clientX * (window.devicePixelRatio || 1));
    const y = Math.round(e.clientY * (window.devicePixelRatio || 1));
    const primaryName = displays.find((d) => d.is_primary)?.name ?? displays[0]?.name ?? "Primary Display";
    setMarks((prev) => [
      ...prev,
      {
        display_name: primaryName,
        x_px: x,
        y_px: y,
        defect_type: defectType,
        pattern_name: PATTERNS[patternIdx].id,
      },
    ]);
  };

  return (
    <div className="stack-md">
      <div className="card stack-sm">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <div className="card-title" style={{ margin: 0 }}>
            Detected Displays ({displays.length})
          </div>
          <button className="btn" onClick={onRefreshDisplays}>
            <RefreshCw size={14} /> Refresh Displays
          </button>
        </div>

        <table className="kv-table">
          <thead>
            <tr>
              <th>Display</th>
              <th>Interface</th>
              <th>Resolution &amp; Hz</th>
              <th>Color / HDR</th>
              <th>Brightness</th>
            </tr>
          </thead>
          <tbody>
            {displays.map((d, i) => (
              <tr key={i}>
                <td>
                  {d.name} {d.is_primary && <span className="badge badge-info">PRIMARY</span>}
                </td>
                <td>{d.connection_tech}</td>
                <td>
                  {d.width_px ?? "?"} × {d.height_px ?? "?"} @ {d.refresh_rate_hz ?? "?"} Hz
                </td>
                <td>
                  {d.bits_per_color ?? "?"}-bit · HDR Supported: {String(d.hdr_supported ?? "N/A")} · Enabled:{" "}
                  {String(d.hdr_enabled ?? "N/A")}
                </td>
                <td>{d.brightness_percent != null ? `${d.brightness_percent}%` : "N/A (External/OSD)"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <div className="card stack-sm">
        <div className="card-title">Fullscreen Display Inspection &amp; Defective Pixel Mapper</div>
        <div className="metric-sub">
          Launch any fullscreen test pattern below. Click anywhere on the screen during a pattern to record
          the exact pixel coordinates of a dead, stuck, or bright pixel. Use Left/Right arrows or Space to cycle
          patterns, and Esc to exit.
        </div>

        <div className="row-wrap">
          <label className="field-label" style={{ margin: 0 }}>
            Click Marker Mode:
          </label>
          <select
            className="select"
            style={{ width: 220 }}
            value={defectType}
            onChange={(e) => setDefectType(e.target.value as "DEAD" | "STUCK" | "BRIGHT")}
          >
            <option value="DEAD">Dead Pixel (Black)</option>
            <option value="STUCK">Stuck Pixel (R/G/B)</option>
            <option value="BRIGHT">Bright / Hot Pixel</option>
          </select>
        </div>

        <div className="row-wrap">
          {PATTERNS.map((p, idx) => (
            <button key={p.id} className="btn" onClick={() => openPatternOverlay(idx)}>
              <Maximize2 size={13} /> {p.label}
            </button>
          ))}
        </div>

        {marks.length > 0 && (
          <div className="stack-sm">
            <div className="row-wrap" style={{ justifyContent: "space-between" }}>
              <strong>Recorded Pixel Defects ({marks.length}):</strong>
              <button className="btn" onClick={() => setMarks([])}>
                Clear Marks
              </button>
            </div>
            <div className="mono" style={{ fontSize: 12 }}>
              {marks.map((m, i) => (
                <div key={i}>
                  #{i + 1}: {m.defect_type} at ({m.x_px}, {m.y_px}) on {m.display_name} [{m.pattern_name}]
                </div>
              ))}
            </div>
          </div>
        )}

        <div className="row-wrap" style={{ borderTop: "1px solid var(--border-subtle)", paddingTop: 10 }}>
          <button
            className="btn btn-primary"
            onClick={() =>
              onRecordResult(
                marks.length > 0 ? "WARNING" : "PASS",
                marks.length > 0
                  ? `Display inspection completed with ${marks.length} marked pixel defect(s).`
                  : "Display inspection passed with zero marked panel defects.",
                { displays, pixel_marks: marks }
              )
            }
          >
            Save Display Result ({marks.length > 0 ? "WARNING w/ Marks" : "PASS"})
          </button>
          <button
            className="btn"
            onClick={() =>
              onRecordResult(
                "FAIL",
                `Display panel failed visual inspection (${marks.length} defect mark(s)).`,
                { displays, pixel_marks: marks }
              )
            }
          >
            Mark FAIL
          </button>
          <button
            className="btn"
            onClick={() =>
              onRecordResult("SKIPPED", "Display visual inspection skipped by user.", { displays })
            }
          >
            Skip
          </button>
        </div>
      </div>

      {fullscreenOpen && (
        <div
          ref={overlayRef}
          onClick={handleOverlayClick}
          style={{
            position: "fixed",
            inset: 0,
            zIndex: 9999,
            background: PATTERNS[patternIdx].bg,
            cursor: "crosshair",
            userSelect: "none",
          }}
        >
          {PATTERNS[patternIdx].id === "ghosting" && (
            <div
              style={{
                position: "absolute",
                top: "42%",
                left: motionX,
                width: 110,
                height: 70,
                background: "#38bdf8",
                border: "3px solid #ffffff",
                borderRadius: 6,
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                color: "#090d16",
                fontWeight: 700,
              }}
            >
              MOTION
            </div>
          )}

          {marks.map((m, idx) => (
            <div
              key={idx}
              style={{
                position: "absolute",
                left: m.x_px / (window.devicePixelRatio || 1) - 8,
                top: m.y_px / (window.devicePixelRatio || 1) - 8,
                width: 16,
                height: 16,
                borderRadius: "50%",
                border: "2px solid #f59e0b",
                pointerEvents: "none",
              }}
            />
          ))}

          <div
            className="overlay-toolbar"
            style={{
              position: "fixed",
              bottom: 18,
              left: "50%",
              transform: "translateX(-50%)",
              background: "rgba(9, 13, 22, 0.86)",
              border: "1px solid #324364",
              borderRadius: 10,
              padding: "8px 14px",
              display: "flex",
              alignItems: "center",
              gap: 10,
              color: "#f1f5f9",
            }}
          >
            <span style={{ fontSize: 12 }}>
              {PATTERNS[patternIdx].label} · Click screen to mark {defectType} pixel ({marks.length} marked)
            </span>
            <button
              className="btn"
              onClick={() => setPatternIdx((p) => (p + 1) % PATTERNS.length)}
            >
              Next Pattern
            </button>
            <button
              className="btn btn-primary"
              onClick={() => {
                setFullscreenOpen(false);
                if (document.fullscreenElement) {
                  void document.exitFullscreen().catch(() => {});
                }
              }}
            >
              Exit (Esc)
            </button>
          </div>
        </div>
      )}
    </div>
  );
};
