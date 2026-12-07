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
  InspectionSession,
  SessionDetail,
  SystemInventory,
  WorkflowStepDefinition,
} from "./types/domain";
import { AboutView } from "./views/AboutView";
import { DashboardView } from "./views/DashboardView";
import { HardwareOverviewView } from "./views/HardwareOverviewView";
import { InspectionHistoryView } from "./views/InspectionHistoryView";
import { NewInspectionView } from "./views/NewInspectionView";
import { RoadmapSectionView } from "./views/RoadmapSectionView";
import { SettingsView } from "./views/SettingsView";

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
  const [inventory, setInventory] = useState<SystemInventory | null>(null);
  const [sessions, setSessions] = useState<InspectionSession[]>([]);
  const [activeSession, setActiveSession] = useState<SessionDetail | null>(null);
  const [scanning, setScanning] = useState(false);
  const [creatingSession, setCreatingSession] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    void bootstrap();
  }, []);

  const bootstrap = async () => {
    try {
      const [rt, wf, inv, sessList, active] = await Promise.all([
        api.getRuntimeInfo(),
        api.getWorkflowSteps(),
        api.getLatestInventory(),
        api.listSessions(),
        api.getActiveSession(),
      ]);
      setRuntime(rt);
      setSteps(wf);
      setInventory(inv);
      setSessions(sessList);
      setActiveSession(active);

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
      if (detail.inventory) {
        setInventory(detail.inventory);
      }
      setSessions(await api.listSessions());
      setRoute("dashboard");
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
      if (detail.inventory) {
        setInventory(detail.inventory);
      }
      setRoute("dashboard");
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  };

  const handleUpdateProductName = async (newName: string) => {
    const updated = await api.updateProductName(newName);
    setRuntime((prev) => (prev ? { ...prev, identity: updated } : prev));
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
          <RoadmapSectionView
            sectionTitle="Diagnostics"
            targetPhase={3}
            summary="Automated CPU, GPU, RAM, Storage SMART, Battery, and Thermal diagnostics (Phase 3) plus interactive Display, Input, Audio, Webcam, USB, and Network tests (Phase 4) will run here."
            relatedSteps={steps.filter((s) => s.implemented_phase === 3 || s.implemented_phase === 4)}
          />
        );
      case "stress_testing":
        return (
          <RoadmapSectionView
            sectionTitle="Stress Testing"
            targetPhase={5}
            summary="Controlled CPU, GPU (wgpu), RAM, Storage, and Combined Thermal stress workloads with mandatory user consent, conflict locks, and 500ms thermal safety cutoffs."
            relatedSteps={steps.filter((s) => s.id === "thermal_inspection")}
          />
        );
      case "benchmarking":
        return (
          <RoadmapSectionView
            sectionTitle="Benchmarking"
            targetPhase={5}
            summary="Repeatable CPU, GPU, Memory bandwidth/latency, and non-destructive Storage benchmarks with hardware-class reference comparisons."
            relatedSteps={[]}
          />
        );
      case "physical_inspection":
        return (
          <RoadmapSectionView
            sectionTitle="Physical Inspection"
            targetPhase={5}
            summary="17-item visual and mechanical inspection checklist (screen scratches, hinges, screws, liquid marks, battery swelling) with severity ratings and local photo evidence."
            relatedSteps={steps.filter((s) => s.id === "physical_inspection")}
          />
        );
      case "hardware_history":
        return (
          <RoadmapSectionView
            sectionTitle="Hardware History & Refurbishment Assessment"
            targetPhase={5}
            summary="Evidence-backed refurbishment and part-replacement likelihood analysis with confidence levels, technical explanations, and error margins."
            relatedSteps={steps.filter((s) => s.id === "final_review")}
          />
        );
      case "reports":
        return (
          <RoadmapSectionView
            sectionTitle="Reports & Scoring"
            targetPhase={6}
            summary="Transparent 12-category scoring engine and local PDF, HTML, JSON, and CSV report generator with optional serial/PII redaction."
            relatedSteps={steps.filter((s) => s.implemented_phase === 6)}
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

        <nav className="nav-list">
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
