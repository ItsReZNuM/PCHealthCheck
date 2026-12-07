import React, { useEffect, useRef, useState } from "react";
import { Camera, Mic, Play, Volume2 } from "lucide-react";
import type {
  AudioMicSampleResult,
  AudioTestMode,
  CameraDeviceDescriptor,
  TestStatus,
} from "../types/domain";

interface InteractiveAudioCamTabProps {
  cameras: CameraDeviceDescriptor[];
  onRefreshCameras: () => Promise<void>;
  onPlaySignal: (mode: AudioTestMode) => Promise<string>;
  onRecordMic: () => Promise<AudioMicSampleResult>;
  onReplayMic: () => Promise<void>;
  onRecordResult: (
    moduleId: string,
    category: string,
    targetKey: string,
    status: TestStatus,
    summary: string,
    details: Record<string, unknown>
  ) => Promise<void>;
}

export const InteractiveAudioCamTab: React.FC<InteractiveAudioCamTabProps> = ({
  cameras,
  onRefreshCameras,
  onPlaySignal,
  onRecordMic,
  onReplayMic,
  onRecordResult,
}) => {
  const [audioLog, setAudioLog] = useState<string | null>(null);
  const [micConsent, setMicConsent] = useState(false);
  const [micResult, setMicResult] = useState<AudioMicSampleResult | null>(null);
  const [audioBusy, setAudioBusy] = useState(false);

  // Webcam state (consent-gated, zero unsolicited storage)
  const [camConsent, setCamConsent] = useState(false);
  const [camActive, setCamActive] = useState(false);
  const [selectedCamIdx, setSelectedCamIdx] = useState(0);
  const [camMetrics, setCamMetrics] = useState<{
    width: number;
    height: number;
    fps: number;
    brightness: number;
    sharpness: number;
  } | null>(null);
  const [camError, setCamError] = useState<string | null>(null);

  const videoRef = useRef<HTMLVideoElement | null>(null);
  const streamRef = useRef<MediaStream | null>(null);

  useEffect(() => {
    return () => {
      stopCameraStream();
    };
  }, []);

  const stopCameraStream = () => {
    if (streamRef.current) {
      for (const track of streamRef.current.getTracks()) {
        track.stop();
      }
      streamRef.current = null;
    }
    if (videoRef.current) {
      videoRef.current.srcObject = null;
    }
    setCamActive(false);
  };

  const startCameraPreview = async (idx: number) => {
    setCamError(null);
    stopCameraStream();
    if (!navigator.mediaDevices?.getUserMedia) {
      setCamError("WebView mediaDevices API unavailable.");
      return;
    }
    try {
      const devices = await navigator.mediaDevices.enumerateDevices();
      const videoDevs = devices.filter((d) => d.kind === "videoinput");
      const chosen = videoDevs[idx];
      const stream = await navigator.mediaDevices.getUserMedia({
        video: chosen?.deviceId ? { deviceId: { exact: chosen.deviceId } } : true,
        audio: false,
      });
      streamRef.current = stream;
      if (videoRef.current) {
        videoRef.current.srcObject = stream;
        await videoRef.current.play();
      }
      setCamActive(true);
    } catch (err) {
      setCamError(err instanceof Error ? err.message : String(err));
    }
  };

  useEffect(() => {
    if (!camActive) return;
    let frames = 0;
    let lastTs = performance.now();
    const canvas = document.createElement("canvas");
    const ctx = canvas.getContext("2d", { willReadFrequently: true });

    const timer = window.setInterval(() => {
      const v = videoRef.current;
      if (!v || v.videoWidth === 0 || !ctx) return;
      frames += 1;
      const now = performance.now();
      const elapsed = (now - lastTs) / 1000;
      if (elapsed >= 1.0) {
        canvas.width = 160;
        canvas.height = 90;
        ctx.drawImage(v, 0, 0, 160, 90);
        const img = ctx.getImageData(0, 0, 160, 90).data;
        let lumaSum = 0;
        let edgeSum = 0;
        for (let i = 0; i < img.length; i += 4) {
          const luma = 0.299 * img[i] + 0.587 * img[i + 1] + 0.114 * img[i + 2];
          lumaSum += luma;
          if (i >= 4) {
            const prev = 0.299 * img[i - 4] + 0.587 * img[i - 3] + 0.114 * img[i - 2];
            edgeSum += Math.abs(luma - prev);
          }
        }
        const pxCount = img.length / 4;
        setCamMetrics({
          width: v.videoWidth,
          height: v.videoHeight,
          fps: Math.round((frames / elapsed) * 10) / 10,
          brightness: Math.round(lumaSum / pxCount),
          sharpness: Math.round((edgeSum / pxCount) * 10) / 10,
        });
        frames = 0;
        lastTs = now;
      }
    }, 100);

    return () => window.clearInterval(timer);
  }, [camActive]);

  const triggerAudio = async (mode: AudioTestMode) => {
    setAudioBusy(true);
    try {
      const msg = await onPlaySignal(mode);
      setAudioLog(msg);
    } finally {
      setAudioBusy(false);
    }
  };

  const triggerMicRecord = async () => {
    setAudioBusy(true);
    try {
      const res = await onRecordMic();
      setMicResult(res);
      setAudioLog(
        `Captured ${res.duration_ms}ms in RAM @ ${res.sample_rate_hz} Hz (RMS: ${(
          res.rms_level * 100
        ).toFixed(1)}%, Peak: ${(res.peak_level * 100).toFixed(1)}%, Clipping: ${
          res.clipping_detected
        }).`
      );
    } finally {
      setAudioBusy(false);
    }
  };

  return (
    <div className="stack-md">
      <div className="card stack-sm">
        <div className="card-title">
          <span>Audio Output &amp; Microphone Diagnostics (WASAPI DSP)</span>
          <Volume2 size={16} />
        </div>
        <div className="metric-sub">
          Pure-Rust signal synthesis tests Left/Right stereo separation and frequency sweep without
          external media files. Microphone recording stays strictly in RAM and requires explicit consent.
        </div>

        <div className="row-wrap">
          <button className="btn" disabled={audioBusy} onClick={() => triggerAudio("LEFT_CHANNEL")}>
            <Play size={13} /> Left Channel
          </button>
          <button className="btn" disabled={audioBusy} onClick={() => triggerAudio("RIGHT_CHANNEL")}>
            <Play size={13} /> Right Channel
          </button>
          <button className="btn" disabled={audioBusy} onClick={() => triggerAudio("STEREO_BALANCE")}>
            <Play size={13} /> L→R Stereo Sweep
          </button>
          <button className="btn" disabled={audioBusy} onClick={() => triggerAudio("FREQUENCY_SWEEP")}>
            <Play size={13} /> 150Hz–6kHz Sweep
          </button>
          <button className="btn" disabled={audioBusy} onClick={() => triggerAudio("PURE_TONE1_KHZ")}>
            <Play size={13} /> 1 kHz Tone
          </button>
        </div>

        <div
          style={{
            padding: 12,
            borderRadius: 8,
            background: "var(--bg-canvas)",
            border: "1px solid var(--border-subtle)",
          }}
          className="stack-sm"
        >
          <label style={{ display: "inline-flex", alignItems: "center", gap: 8, fontSize: 13 }}>
            <input
              type="checkbox"
              checked={micConsent}
              onChange={(e) => setMicConsent(e.target.checked)}
            />
            I consent to temporarily capture 2.5 seconds of microphone audio in volatile RAM (never saved to disk).
          </label>
          <div className="row-wrap">
            <button
              className="btn btn-primary"
              disabled={!micConsent || audioBusy}
              onClick={triggerMicRecord}
            >
              <Mic size={14} /> Record 2.5s Mic Sample
            </button>
            <button
              className="btn"
              disabled={!micResult?.playback_ready || audioBusy}
              onClick={onReplayMic}
            >
              <Play size={14} /> Replay Captured Sample
            </button>
          </div>
          {audioLog && <div className="mono" style={{ color: "var(--accent)", fontSize: 12 }}>{audioLog}</div>}
        </div>

        <div className="row-wrap">
          <button
            className="btn btn-primary"
            onClick={() =>
              onRecordResult(
                "audio_diagnostics",
                "audio_webcam",
                "audio",
                micResult?.clipping_detected ? "WARNING" : "PASS",
                micResult?.clipping_detected
                  ? "Audio playback verified, but microphone clipping was detected."
                  : "Speaker stereo output and microphone verified.",
                { micResult }
              )
            }
          >
            Confirm Audio PASS
          </button>
          <button
            className="btn"
            onClick={() =>
              onRecordResult(
                "audio_diagnostics",
                "audio_webcam",
                "audio",
                "FAIL",
                "Audio speaker or microphone failed inspection.",
                { micResult }
              )
            }
          >
            Mark FAIL
          </button>
          <button
            className="btn"
            onClick={() =>
              onRecordResult(
                "audio_diagnostics",
                "audio_webcam",
                "audio",
                "SKIPPED",
                "Audio verification skipped by user.",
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
          <div className="card-title" style={{ margin: 0 }}>
            Webcam Diagnostics ({cameras.length} Media Foundation Camera(s))
          </div>
          <button className="btn" onClick={onRefreshCameras}>
            Refresh Cameras
          </button>
        </div>

        {cameras.length === 0 ? (
          <div className="metric-sub">
            No video capture devices reported by Microsoft Media Foundation.
          </div>
        ) : (
          <div className="stack-sm">
            <div className="row-wrap">
              <select
                className="select"
                style={{ maxWidth: 340 }}
                value={selectedCamIdx}
                onChange={(e) => {
                  const next = Number(e.target.value);
                  setSelectedCamIdx(next);
                  if (camActive) void startCameraPreview(next);
                }}
              >
                {cameras.map((c) => (
                  <option key={c.index} value={c.index}>
                    #{c.index + 1}: {c.friendly_name}
                  </option>
                ))}
              </select>
              {!camActive ? (
                <button
                  className="btn btn-primary"
                  disabled={!camConsent}
                  onClick={() => startCameraPreview(selectedCamIdx)}
                >
                  <Camera size={14} /> Start Live Preview
                </button>
              ) : (
                <button className="btn" onClick={stopCameraStream}>
                  Stop Camera
                </button>
              )}
            </div>

            <label style={{ display: "inline-flex", alignItems: "center", gap: 8, fontSize: 13 }}>
              <input
                type="checkbox"
                checked={camConsent}
                onChange={(e) => setCamConsent(e.target.checked)}
              />
              I consent to open live webcam preview (frames are analyzed in memory only and never saved).
            </label>

            {camError && <div className="banner banner-warn">{camError}</div>}

            <div className="grid-2">
              <video
                ref={videoRef}
                muted
                playsInline
                style={{
                  width: "100%",
                  maxHeight: 240,
                  background: "#05080f",
                  borderRadius: 8,
                  border: "1px solid var(--border-subtle)",
                }}
              />
              <div className="card" style={{ background: "var(--bg-canvas)" }}>
                <div className="card-title">Live Frame Telemetry</div>
                {camMetrics ? (
                  <table className="kv-table">
                    <tbody>
                      <tr><th>Resolution</th><td>{camMetrics.width} × {camMetrics.height}</td></tr>
                      <tr><th>Measured Rate</th><td>{camMetrics.fps} FPS</td></tr>
                      <tr><th>Mean Luma</th><td>{camMetrics.brightness} / 255 {camMetrics.brightness < 10 ? "(Check privacy shutter!)" : ""}</td></tr>
                      <tr><th>Edge Sharpness</th><td>{camMetrics.sharpness}</td></tr>
                    </tbody>
                  </table>
                ) : (
                  <div className="metric-sub">Start preview to measure live resolution, FPS, exposure, and focus sharpness.</div>
                )}
              </div>
            </div>
          </div>
        )}

        <div className="row-wrap">
          <button
            className="btn btn-primary"
            disabled={cameras.length === 0}
            onClick={() =>
              onRecordResult(
                "webcam_diagnostics",
                "audio_webcam",
                "webcam",
                "PASS",
                `Webcam verified (${cameras[selectedCamIdx]?.friendly_name ?? "Camera"}).`,
                { cameras, camMetrics }
              )
            }
          >
            Confirm Webcam PASS
          </button>
          <button
            className="btn"
            onClick={() =>
              onRecordResult(
                "webcam_diagnostics",
                "audio_webcam",
                "webcam",
                cameras.length === 0 ? "NOT_AVAILABLE" : "FAIL",
                cameras.length === 0 ? "No internal or external webcam present." : "Webcam failed visual inspection.",
                { cameras, camMetrics }
              )
            }
          >
            {cameras.length === 0 ? "Record NOT_AVAILABLE" : "Mark FAIL"}
          </button>
          <button
            className="btn"
            onClick={() =>
              onRecordResult(
                "webcam_diagnostics",
                "audio_webcam",
                "webcam",
                "SKIPPED",
                "Webcam verification skipped by user.",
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
