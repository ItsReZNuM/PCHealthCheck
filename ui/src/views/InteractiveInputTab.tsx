import React, { useEffect, useRef, useState } from "react";
import type { InputHardwareCapabilities, TestStatus } from "../types/domain";

interface InteractiveInputTabProps {
  capabilities: InputHardwareCapabilities | null;
  onRefreshCaps: () => Promise<void>;
  onRecordResult: (
    moduleId: string,
    category: string,
    targetKey: string,
    status: TestStatus,
    summary: string,
    details: Record<string, unknown>
  ) => Promise<void>;
}

const KEY_ROWS: Array<Array<{ code: string; label: string; w?: number }>> = [
  [
    { code: "Escape", label: "Esc" },
    { code: "F1", label: "F1" }, { code: "F2", label: "F2" }, { code: "F3", label: "F3" }, { code: "F4", label: "F4" },
    { code: "F5", label: "F5" }, { code: "F6", label: "F6" }, { code: "F7", label: "F7" }, { code: "F8", label: "F8" },
    { code: "F9", label: "F9" }, { code: "F10", label: "F10" }, { code: "F11", label: "F11" }, { code: "F12", label: "F12" },
    { code: "Delete", label: "Del" },
  ],
  [
    { code: "Backquote", label: "`" },
    { code: "Digit1", label: "1" }, { code: "Digit2", label: "2" }, { code: "Digit3", label: "3" },
    { code: "Digit4", label: "4" }, { code: "Digit5", label: "5" }, { code: "Digit6", label: "6" },
    { code: "Digit7", label: "7" }, { code: "Digit8", label: "8" }, { code: "Digit9", label: "9" },
    { code: "Digit0", label: "0" }, { code: "Minus", label: "-" }, { code: "Equal", label: "=" },
    { code: "Backspace", label: "Bksp", w: 2 },
  ],
  [
    { code: "Tab", label: "Tab", w: 1.5 },
    { code: "KeyQ", label: "Q" }, { code: "KeyW", label: "W" }, { code: "KeyE", label: "E" },
    { code: "KeyR", label: "R" }, { code: "KeyT", label: "T" }, { code: "KeyY", label: "Y" },
    { code: "KeyU", label: "U" }, { code: "KeyI", label: "I" }, { code: "KeyO", label: "O" },
    { code: "KeyP", label: "P" }, { code: "BracketLeft", label: "[" }, { code: "BracketRight", label: "]" },
    { code: "Backslash", label: "\\", w: 1.5 },
  ],
  [
    { code: "CapsLock", label: "Caps", w: 1.75 },
    { code: "KeyA", label: "A" }, { code: "KeyS", label: "S" }, { code: "KeyD", label: "D" },
    { code: "KeyF", label: "F" }, { code: "KeyG", label: "G" }, { code: "KeyH", label: "H" },
    { code: "KeyJ", label: "J" }, { code: "KeyK", label: "K" }, { code: "KeyL", label: "L" },
    { code: "Semicolon", label: ";" }, { code: "Quote", label: "'" },
    { code: "Enter", label: "Enter", w: 2.25 },
  ],
  [
    { code: "ShiftLeft", label: "LShift", w: 2.25 },
    { code: "KeyZ", label: "Z" }, { code: "KeyX", label: "X" }, { code: "KeyC", label: "C" },
    { code: "KeyV", label: "V" }, { code: "KeyB", label: "B" }, { code: "KeyN", label: "N" },
    { code: "KeyM", label: "M" }, { code: "Comma", label: "," }, { code: "Period", label: "." },
    { code: "Slash", label: "/" }, { code: "ShiftRight", label: "RShift", w: 2.25 },
    { code: "ArrowUp", label: "Up" },
  ],
  [
    { code: "ControlLeft", label: "LCtrl", w: 1.3 },
    { code: "MetaLeft", label: "Win", w: 1.2 },
    { code: "AltLeft", label: "LAlt", w: 1.2 },
    { code: "Space", label: "Space", w: 5.5 },
    { code: "AltRight", label: "RAlt", w: 1.2 },
    { code: "ControlRight", label: "RCtrl", w: 1.3 },
    { code: "ArrowLeft", label: "Left" },
    { code: "ArrowDown", label: "Down" },
    { code: "ArrowRight", label: "Right" },
  ],
];

export const InteractiveInputTab: React.FC<InteractiveInputTabProps> = ({
  capabilities,
  onRefreshCaps,
  onRecordResult,
}) => {
  const [capturingKb, setCapturingKb] = useState(false);
  const [testedKeys, setTestedKeys] = useState<Record<string, boolean>>({});
  const [activeKeys, setActiveKeys] = useState<Record<string, number>>({});
  const [maxSimultaneous, setMaxSimultaneous] = useState(0);
  const [repeatCount, setRepeatCount] = useState(0);
  const [stuckKeys, setStuckKeys] = useState<string[]>([]);
  const [lastKeyLog, setLastKeyLog] = useState<string>("Click 'Start Keyboard Capture' and press keys.");

  // Touchpad & Mouse states
  const [pointerPos, setPointerPos] = useState({ x: 0, y: 0 });
  const [buttonsSeen, setButtonsSeen] = useState({ left: false, middle: false, right: false, dbl: false });
  const [scrollDelta, setScrollDelta] = useState({ v: 0, h: 0 });
  const [activePointers, setActivePointers] = useState(0);
  const [gesturesConfirmed, setGesturesConfirmed] = useState({
    tapToClick: false,
    twoFingerScroll: false,
    pinchZoom: false,
    threeFourFinger: false,
    palmRejection: false,
  });

  const activeRef = useRef(activeKeys);
  activeRef.current = activeKeys;

  useEffect(() => {
    if (!capturingKb) return;
    const onDown = (e: KeyboardEvent) => {
      e.preventDefault();
      if (e.repeat) {
        setRepeatCount((c) => c + 1);
      }
      setTestedKeys((prev) => ({ ...prev, [e.code]: true }));
      setActiveKeys((prev) => {
        const next = prev[e.code] ? prev : { ...prev, [e.code]: Date.now() };
        const count = Object.keys(next).length;
        setMaxSimultaneous((m) => Math.max(m, count));
        return next;
      });
      setLastKeyLog(`DOWN ${e.code} (${e.key}) · Simultaneous: ${Object.keys(activeRef.current).length + 1}`);
    };
    const onUp = (e: KeyboardEvent) => {
      e.preventDefault();
      setActiveKeys((prev) => {
        const next = { ...prev };
        delete next[e.code];
        return next;
      });
      setLastKeyLog(`UP ${e.code}`);
    };
    window.addEventListener("keydown", onDown);
    window.addEventListener("keyup", onUp);
    const timer = window.setInterval(() => {
      const now = Date.now();
      const stuck = Object.entries(activeRef.current)
        .filter(([, ts]) => now - ts > 4000)
        .map(([code]) => code);
      if (stuck.length > 0) setStuckKeys(stuck);
    }, 500);

    return () => {
      window.removeEventListener("keydown", onDown);
      window.removeEventListener("keyup", onUp);
      window.clearInterval(timer);
    };
  }, [capturingKb]);

  const testedCount = Object.keys(testedKeys).length;

  return (
    <div className="stack-md">
      <div className="card stack-sm">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <div>
            <div className="card-title" style={{ margin: 0 }}>
              Interactive Keyboard Diagnostics
            </div>
            <div className="metric-sub">
              Tested Keys: <strong>{testedCount}</strong> · Max Simultaneous (NKRO):{" "}
              <strong>{maxSimultaneous}</strong> · Key Repeats: <strong>{repeatCount}</strong> ·{" "}
              Hardware Keyboards: <strong>{capabilities?.keyboard_count ?? "?"}</strong>
            </div>
          </div>
          <div className="row-wrap">
            <button
              className={`btn ${capturingKb ? "" : "btn-primary"}`}
              onClick={() => setCapturingKb((v) => !v)}
            >
              {capturingKb ? "Stop Keyboard Capture" : "Start Keyboard Capture"}
            </button>
            <button
              className="btn"
              onClick={() => {
                setTestedKeys({});
                setActiveKeys({});
                setMaxSimultaneous(0);
                setRepeatCount(0);
                setStuckKeys([]);
              }}
            >
              Reset Keys
            </button>
          </div>
        </div>

        <div className="mono" style={{ color: "var(--accent)", fontSize: 12 }}>
          {lastKeyLog}
        </div>
        {stuckKeys.length > 0 && (
          <div className="banner banner-warn">
            Potential stuck key(s) held &gt; 4s: {stuckKeys.join(", ")}
          </div>
        )}

        <div className="stack-sm" style={{ overflowX: "auto", padding: 8, background: "var(--bg-canvas)", borderRadius: 8 }}>
          {KEY_ROWS.map((row, rIdx) => (
            <div key={rIdx} style={{ display: "flex", gap: 4 }}>
              {row.map((k) => {
                const isActive = Boolean(activeKeys[k.code]);
                const isTested = Boolean(testedKeys[k.code]);
                return (
                  <div
                    key={k.code}
                    style={{
                      flex: k.w ?? 1,
                      minWidth: (k.w ?? 1) * 34,
                      height: 36,
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "center",
                      borderRadius: 5,
                      fontSize: 11,
                      fontWeight: 600,
                      border: `1px solid ${
                        isActive ? "#38bdf8" : isTested ? "#10b981" : "#23304a"
                      }`,
                      background: isActive
                        ? "rgba(56, 189, 248, 0.25)"
                        : isTested
                        ? "rgba(16, 185, 129, 0.16)"
                        : "#131b2c",
                      color: isActive ? "#38bdf8" : isTested ? "#10b981" : "#94a3b8",
                    }}
                  >
                    {k.label}
                  </div>
                );
              })}
            </div>
          ))}
        </div>

        <div className="metric-sub" style={{ fontSize: 11 }}>
          Limitation: Hardware Fn key is handled by laptop Embedded Controller and rarely emits an OS scancode;
          OS-reserved combos (Win+L, Ctrl+Alt+Del) are intercepted by Windows.
        </div>

        <div className="row-wrap">
          <button
            className="btn btn-primary"
            onClick={() =>
              onRecordResult(
                "keyboard_diagnostics",
                "keyboard_touchpad",
                "keyboard",
                stuckKeys.length > 0 ? "WARNING" : "PASS",
                `Keyboard verified (${testedCount} keys tested, max ${maxSimultaneous} simultaneous keys).`,
                { tested_keys: Object.keys(testedKeys), max_simultaneous: maxSimultaneous, stuck_keys: stuckKeys }
              )
            }
          >
            Confirm Keyboard PASS
          </button>
          <button
            className="btn"
            onClick={() =>
              onRecordResult(
                "keyboard_diagnostics",
                "keyboard_touchpad",
                "keyboard",
                "FAIL",
                `Keyboard failed physical verification (${testedCount} keys tested, stuck: ${stuckKeys.join(", ") || "none"}).`,
                { tested_keys: Object.keys(testedKeys), stuck_keys: stuckKeys }
              )
            }
          >
            Mark FAIL
          </button>
          <button
            className="btn"
            onClick={() =>
              onRecordResult(
                "keyboard_diagnostics",
                "keyboard_touchpad",
                "keyboard",
                "SKIPPED",
                "Keyboard inspection skipped by user.",
                {}
              )
            }
          >
            Skip
          </button>
        </div>
      </div>

      <div className="card stack-sm">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <div>
            <div className="card-title" style={{ margin: 0 }}>
              Touchpad &amp; Mouse Diagnostics
            </div>
            <div className="metric-sub">
              Precision Touchpad HID: <strong>{capabilities?.precision_touchpad_detected ? "Detected (0x0D:0x05)" : "Not Detected"}</strong> · Mice Detected:{" "}
              <strong>{capabilities?.mouse_count ?? "?"}</strong>
            </div>
          </div>
          <button className="btn" onClick={onRefreshCaps}>
            Refresh Input HID
          </button>
        </div>

        <div
          tabIndex={0}
          onPointerMove={(e) => setPointerPos({ x: Math.round(e.nativeEvent.offsetX), y: Math.round(e.nativeEvent.offsetY) })}
          onPointerDown={(e) => {
            setActivePointers((p) => p + 1);
            if (e.button === 0) setButtonsSeen((b) => ({ ...b, left: true }));
            if (e.button === 1) setButtonsSeen((b) => ({ ...b, middle: true }));
            if (e.button === 2) setButtonsSeen((b) => ({ ...b, right: true }));
          }}
          onPointerUp={() => setActivePointers((p) => Math.max(0, p - 1))}
          onDoubleClick={() => setButtonsSeen((b) => ({ ...b, dbl: true }))}
          onContextMenu={(e) => e.preventDefault()}
          onWheel={(e) =>
            setScrollDelta((s) => ({
              v: Math.round(s.v + e.deltaY),
              h: Math.round(s.h + e.deltaX),
            }))
          }
          style={{
            height: 150,
            borderRadius: 8,
            border: "1px dashed var(--border-strong)",
            background: "var(--bg-canvas)",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            justifyContent: "center",
            gap: 6,
            cursor: "crosshair",
            userSelect: "none",
          }}
        >
          <strong>Touchpad / Mouse Test Surface</strong>
          <div className="mono" style={{ fontSize: 12 }}>
            Pos: ({pointerPos.x}, {pointerPos.y}) · Active Pointers: {activePointers} · V-Scroll: {scrollDelta.v} · H-Scroll: {scrollDelta.h}
          </div>
          <div className="row-wrap">
            <span className={`badge ${buttonsSeen.left ? "badge-pass" : "badge-neutral"}`}>Left Click</span>
            <span className={`badge ${buttonsSeen.middle ? "badge-pass" : "badge-neutral"}`}>Middle Click</span>
            <span className={`badge ${buttonsSeen.right ? "badge-pass" : "badge-neutral"}`}>Right Click</span>
            <span className={`badge ${buttonsSeen.dbl ? "badge-pass" : "badge-neutral"}`}>Double Click</span>
          </div>
        </div>

        <div className="row-wrap">
          {(
            [
              ["tapToClick", "Tap to Click"],
              ["twoFingerScroll", "Two-Finger Scroll"],
              ["pinchZoom", "Pinch to Zoom"],
              ["threeFourFinger", "3/4-Finger Gestures"],
              ["palmRejection", "Palm Rejection"],
            ] as const
          ).map(([key, label]) => (
            <label key={key} style={{ display: "inline-flex", alignItems: "center", gap: 6, fontSize: 13 }}>
              <input
                type="checkbox"
                checked={gesturesConfirmed[key]}
                onChange={(e) =>
                  setGesturesConfirmed((prev) => ({ ...prev, [key]: e.target.checked }))
                }
              />
              {label}
            </label>
          ))}
        </div>

        <div className="row-wrap">
          <button
            className="btn btn-primary"
            onClick={() =>
              onRecordResult(
                "touchpad_mouse_diagnostics",
                "keyboard_touchpad",
                "touchpad_mouse",
                "PASS",
                "Touchpad & mouse input verified by technician.",
                { capabilities, buttonsSeen, scrollDelta, gesturesConfirmed }
              )
            }
          >
            Confirm Touchpad &amp; Mouse PASS
          </button>
          <button
            className="btn"
            onClick={() =>
              onRecordResult(
                "touchpad_mouse_diagnostics",
                "keyboard_touchpad",
                "touchpad_mouse",
                "FAIL",
                "Touchpad or mouse failed physical input check.",
                { capabilities, buttonsSeen, scrollDelta, gesturesConfirmed }
              )
            }
          >
            Mark FAIL
          </button>
          <button
            className="btn"
            onClick={() =>
              onRecordResult(
                "touchpad_mouse_diagnostics",
                "keyboard_touchpad",
                "touchpad_mouse",
                "SKIPPED",
                "Touchpad & mouse inspection skipped by user.",
                {}
              )
            }
          >
            Skip
          </button>
        </div>
      </div>
    </div>
  );
};
