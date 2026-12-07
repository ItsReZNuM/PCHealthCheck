import React, { useEffect, useState } from "react";
import {
  Activity,
  AlertCircle,
  ClipboardCheck,
  Cpu,
  FileText,
  Flame,
  Gauge,
  History,
  Info,
  LayoutDashboard,
  PlusCircle,
  Settings,
  Wrench,
} from "lucide-react";
import { api } from "./api/tauriClient";
import { NAV_ITEMS } from "./navigation";
import type {
  AppRuntimeInfo,
  CreateSessionRequest,
  DiagnosticOutcome,
  InspectionScoreSummary,
  InspectionSession,
  LiveTelemetrySnapshot,
  ModuleDescriptor,
  SessionDetail,
  SystemInventory,
  WorkflowStepDefinition,
} from "./types/domain";
import { AboutView } from "./views/AboutView";
import { BenchmarkingView } from "./views/BenchmarkingView";
import { DashboardView } from "./views/DashboardView";
import { DiagnosticsView } from "./views/DiagnosticsView";
import { HardwareHistoryView } from "./views/HardwareHistoryView";
import { HardwareOverviewView } from "./views/HardwareOverviewView";
import { InspectionHistoryView } from "./views/InspectionHistoryView";
import { NewInspectionView } from "./views/NewInspectionView";
import { PhysicalInspectionView } from "./views/PhysicalInspectionView";
import { ReportsView } from "./views/ReportsView";
import { SettingsView } from "./views/SettingsView";
import { StressTestingView } from "./views/StressTestingView";

const NAV_ICONS: Record<string, React.ReactNode> = {
  dashboard: <LayoutDashboard size={16} />,
  new_inspection: <PlusCircle size={16} />,
  hardware_overview: <Cpu size={16} />,
  diagnostics: <Activity size={16} />,
  stress_testing: <Flame size={16} />,
  benchmarking: <Gauge size={16} />,
  physical_inspection: <ClipboardCheck size={16} />,
  hardware_history: <Wrench size={16} />,
  reports: <FileText size={16} />,
  history: <History size={16} />,
  settings: <Settings size={16} />,
  about: <Info size={16} />,
};

export const App: React.FC = () => {
  const [route, setRoute] = useState<string>("dashboard");
  const [runtime, setRuntime] = useState<AppRuntimeInfo | null>(null);
  const [steps, setSteps] = useState<WorkflowStepDefinition[]>([]);
  const [phase3Modules, setPhase3Modules] = useState<ModuleDescriptor[]>([]);
  const [inventory, setInventory] = useState<SystemInventory | null>(null);
  const [sessions, setSessions] = useState<InspectionSession[]>([]);
  const [activeSession, setActiveSession] = useState<SessionDetail | null>(null);
  const [diagnostics, setDiagnostics] = useState<DiagnosticOutcome[]>([]);
  const [telemetry, setTelemetry] = useState<LiveTelemetrySnapshot | null>(null);
  const [scores, setScores] = useState<InspectionScoreSummary | null>(null);
  const [runningModuleId, setRunningModuleId] = useState<string | null>(null);
  const [scanning, setScanning] = useState(false);
  const [creatingSession, setCreatingSession] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    void bootstrap();
  }, []);

  useEffect(() => {
    if (route === "reports" || route === "dashboard") {
      void refreshScores(activeSession?.session.id ?? null);
    }
  }, [route, activeSession?.session.id]);

  const refreshScores = async (sessionId: string | null) => {
    try {
      setScores(await api.computeSessionScores(sessionId));
    } catch {
      // Score calculation can fail gracefully if runtime has not scanned yet.
    }
  };

  const bootstrap = async () => {
    try {
      const [rt, wf, p3Mods, inv, sessList, active] = await Promise.all([
        api.getRuntimeInfo(),
        api.getWorkflowSteps(),
        api.getPhase3Modules(),
        api.getLatestInventory(),
        api.listSessions(),
        api.getActiveSession(),
      ]);
      setRuntime(rt);
      setSteps(wf);
      setPhase3Modules(p3Mods);
      setInventory(inv);
      setSessions(sessList);
      setActiveSession(active);
      if (active) {
        setDiagnostics(await api.listSessionDiagnostics(active.session.id));
      }
      await refreshScores(active?.session.id ?? null);

      if (!inv) {
        setScanning(true);
        const fresh = await api.runHardwareDiscovery();
        setInventory(fresh);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setScanning(false);
    }
  };

  const handleRunDiscovery = async () => {
    setErrorMsg(null);
    setScanning(true);
    try {
      const inv = await api.runHardwareDiscovery();
      setInventory(inv);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setScanning(false);
    }
  };

  const handleStartSession = async (req: CreateSessionRequest) => {
    setErrorMsg(null);
    setCreatingSession(true);
    try {
      const detail = await api.startNewSession(req);
      setActiveSession(detail);
      setDiagnostics([]);
      if (detail.inventory) {
        setInventory(detail.inventory);
      }
      setSessions(await api.listSessions());
      await refreshScores(detail.session.id);
      setRoute("diagnostics");
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setCreatingSession(false);
    }
  };

  const handleOpenSession = async (id: string) => {
    setErrorMsg(null);
    try {
      const detail = await api.openSession(id);
      setActiveSession(detail);
      setDiagnostics(await api.listSessionDiagnostics(id));
      if (detail.inventory) {
        setInventory(detail.inventory);
      }
      await refreshScores(id);
      setRoute("dashboard");
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  };

  const handleUpdateProductName = async (newName: string) => {
    const updated = await api.updateProductName(newName);
    setRuntime((prev) => (prev ? { ...prev, identity: updated } : prev));
  };

  const handleRefreshTelemetry = async () => {
    setErrorMsg(null);
    try {
      setTelemetry(await api.sampleLiveTelemetry());
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  };

  const handleRunModule = async (moduleId: string, elevatedSmart: boolean) => {
    setErrorMsg(null);
    setRunningModuleId(moduleId);
    try {
      const outcome = await api.runDiagnosticModule(
        activeSession?.session.id ?? null,
        moduleId,
        elevatedSmart
      );
      setDiagnostics((prev) => [
        outcome,
        ...prev.filter((p) => p.module_id !== outcome.module_id),
      ]);
      setTelemetry(await api.sampleLiveTelemetry());
      await refreshScores(activeSession?.session.id ?? null);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setRunningModuleId(null);
    }
  };

  const handleRunAllPhase3 = async () => {
    for (const mod of phase3Modules) {
      await handleRunModule(mod.id, false);
    }
  };

  const handleCancelDiagnostic = async () => {
    await api.cancelActiveDiagnostic();
    setRunningModuleId(null);
  };

  const currentNav = NAV_ITEMS.find((n) => n.id === route) ?? NAV_ITEMS[0];

  const renderContent = () => {
    switch (route) {
      case "dashboard":
        return (
          <DashboardView
            runtime={runtime}
            inventory={inventory}
            activeSession={activeSession}
            sessions={sessions}
            diagnostics={diagnostics}
            telemetry={telemetry}
            scores={scores}
            scanning={scanning}
            onRunDiscovery={handleRunDiscovery}
            onNavigate={setRoute}
          />
        );
      case "new_inspection":
        return (
          <NewInspectionView
            steps={steps}
            creating={creatingSession}
            onStartSession={handleStartSession}
          />
        );
      case "hardware_overview":
        return (
          <HardwareOverviewView
            inventory={inventory}
            scanning={scanning}
            onRefresh={handleRunDiscovery}
          />
        );
      case "diagnostics":
        return (
          <DiagnosticsView
            activeSession={activeSession}
            modules={phase3Modules}
            results={diagnostics}
            telemetry={telemetry}
            onRefreshTelemetry={handleRefreshTelemetry}
            onRunModule={handleRunModule}
            onRunAll={handleRunAllPhase3}
            onCancel={handleCancelDiagnostic}
            onOutcomeRecorded={(outcome) =>
              setDiagnostics((prev) => [
                outcome,
                ...prev.filter(
                  (p) => !(p.module_id === outcome.module_id && p.target_key === outcome.target_key)
                ),
              ])
            }
            runningModuleId={runningModuleId}
          />
        );
      case "stress_testing":
        return <StressTestingView activeSession={activeSession} />;
      case "benchmarking":
        return (
          <BenchmarkingView
            activeSession={activeSession}
            diagnostics={diagnostics}
            onRunDiagnostic={(id) => handleRunModule(id, false)}
            runningModuleId={runningModuleId}
          />
        );
      case "physical_inspection":
        return <PhysicalInspectionView activeSession={activeSession} />;
      case "hardware_history":
        return <HardwareHistoryView activeSession={activeSession} />;
      case "reports":
        return (
          <ReportsView
            activeSession={activeSession}
            scores={scores}
            onRefreshScores={() => refreshScores(activeSession?.session.id ?? null)}
            onScoresUpdated={setScores}
          />
        );
      case "history":
        return (
          <InspectionHistoryView
            sessions={sessions}
            onOpenSession={handleOpenSession}
            onExportSession={(id) => api.exportSessionBundle(id)}
          />
        );
      case "settings":
        return (
          <SettingsView
            runtime={runtime}
            onUpdateProductName={handleUpdateProductName}
            onBackupDb={() => api.backupDatabase()}
          />
        );
      case "about":
        return <AboutView runtime={runtime} />;
      default:
        return null;
    }
  };

  return (
    <div className="app-shell">
      <aside className="sidebar" aria-label="Primary Navigation">
        <div className="brand-header">
          <div className="brand-title">
            {runtime?.identity.product_name ?? "PC Health & Refurb Inspector"}
          </div>
          <div className="brand-sub">
            <span>v{runtime?.identity.version ?? "0.1.0"}</span>
            <span>·</span>
            <span>{runtime?.identity.is_provisional_name ? "Provisional" : "Custom"}</span>
          </div>
        </div>

        <nav
          className="nav-list"
          onKeyDown={(e) => {
            if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
            const buttons = Array.from(
              e.currentTarget.querySelectorAll<HTMLButtonElement>("button.nav-item")
            );
            const idx = buttons.indexOf(document.activeElement as HTMLButtonElement);
            if (idx === -1) return;
            e.preventDefault();
            const nextIdx =
              e.key === "ArrowDown"
                ? (idx + 1) % buttons.length
                : e.key === "ArrowUp"
                ? (idx - 1 + buttons.length) % buttons.length
                : e.key === "Home"
                ? 0
                : buttons.length - 1;
            buttons[nextIdx]?.focus();
          }}
        >
          {NAV_ITEMS.map((item) => {
            const active = route === item.id;
            return (
              <button
                key={item.id}
                type="button"
                className={`nav-item ${active ? "active" : ""}`}
                onClick={() => setRoute(item.id)}
                aria-current={active ? "page" : undefined}
              >
                <span className="nav-item-left">
                  {NAV_ICONS[item.id]}
                  <span>{item.label}</span>
                </span>
                {item.phase > 2 && <span className="phase-tag">P{item.phase}</span>}
              </button>
            );
          })}
        </nav>
      </aside>

      <main className="main-area">
        <header className="topbar">
          <div className="topbar-title">{currentNav.label}</div>
          <div className="topbar-meta">
            {activeSession && (
              <span className="badge badge-info">
                Session {activeSession.session.id.slice(0, 8)} · Step {activeSession.session.current_step}/21
              </span>
            )}
            <span className="badge badge-neutral">OFFLINE MODE</span>
            <span
              className={`badge ${
                inventory?.platform.is_elevated ? "badge-warn" : "badge-neutral"
              }`}
            >
              {inventory?.platform.is_elevated ? "ADMIN" : "STANDARD USER"}
            </span>
          </div>
        </header>

        <div className="content-scroll">
          {errorMsg && (
            <div className="banner banner-fail" role="alert">
              <AlertCircle size={18} color="#ef4444" />
              <div>
                <strong>Operation Error:</strong> {errorMsg}
              </div>
            </div>
          )}
          {renderContent()}
        </div>
      </main>
    </div>
  );
};
