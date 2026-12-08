use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use pchc_app_core::{AppFacade, AppRuntimeInfo, LiveTelemetrySnapshot};
use pchc_core::{
    AdditionalHardwareItem, AudioMicSampleResult, BenchmarkAndStressRecord, CreateSessionRequest,
    DiagnosticOutcome, EvidenceItem, FirmwareSecurityReport, GeneratedReportRecord,
    InspectionCategory, InspectionProfile, InspectionScoreSummary, InspectionSession,
    ModuleDescriptor, OsHealthReport, PeripheralGuide, PhysicalInspectionEntry, PortKind,
    RefurbishmentFinding, ScoringWeightsConfig, SessionDetail, StressIntensity,
    StressProgressSnapshot, StressTestKind, SystemInventory, WorkflowStepDefinition,
};
use pchc_hal::{
    CameraDeviceDescriptor, DetailedDisplayInfo, InputHardwareCapabilities, LocalNetworkPingResult,
    MountedVolumeInfo, NetworkEnvironmentSnapshot, UsbPortTopologyEntry,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    GuidedWizard,
    FreeExplorer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavRoute {
    Dashboard,
    NewInspection,
    HardwareOverview,
    Diagnostics,
    StressTesting,
    Benchmarking,
    PhysicalInspection,
    HardwareHistory,
    Reports,
    History,
    Settings,
    About,
}

impl NavRoute {
    pub const ALL: [Self; 12] = [
        Self::Dashboard,
        Self::NewInspection,
        Self::HardwareOverview,
        Self::Diagnostics,
        Self::StressTesting,
        Self::Benchmarking,
        Self::PhysicalInspection,
        Self::HardwareHistory,
        Self::Reports,
        Self::History,
        Self::Settings,
        Self::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::NewInspection => "New Inspection",
            Self::HardwareOverview => "Hardware Overview",
            Self::Diagnostics => "Diagnostics",
            Self::StressTesting => "Stress Testing",
            Self::Benchmarking => "Benchmarking",
            Self::PhysicalInspection => "Physical Inspection",
            Self::HardwareHistory => "Hardware History",
            Self::Reports => "Reports",
            Self::History => "Inspection History",
            Self::Settings => "Settings",
            Self::About => "About",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagTab {
    Core,
    Display,
    Input,
    AudioCam,
    PortsNet,
}

pub struct BootstrapPayload {
    pub runtime: AppRuntimeInfo,
    pub steps: Vec<WorkflowStepDefinition>,
    pub modules: Vec<ModuleDescriptor>,
    pub port_guides: Vec<(PortKind, PeripheralGuide)>,
    pub inventory: Option<SystemInventory>,
    pub sessions: Vec<InspectionSession>,
    pub active_session: Option<SessionDetail>,
    pub diagnostics: Vec<DiagnosticOutcome>,
    pub weights: ScoringWeightsConfig,
}

pub struct SessionOpenedPayload {
    pub detail: SessionDetail,
    pub diagnostics: Vec<DiagnosticOutcome>,
    pub benchmarks: Vec<BenchmarkAndStressRecord>,
    pub physical: Vec<PhysicalInspectionEntry>,
    pub evidence: Vec<EvidenceItem>,
    pub notes: Vec<String>,
    pub reports: Vec<GeneratedReportRecord>,
}

pub enum BackendMsg {
    Bootstrap(Box<BootstrapPayload>),
    Inventory(Box<SystemInventory>),
    Telemetry(LiveTelemetrySnapshot),
    SessionStarted {
        detail: Box<SessionDetail>,
        sessions: Vec<InspectionSession>,
    },
    SessionOpened(Box<SessionOpenedPayload>),
    DiagnosticOutcome(DiagnosticOutcome),
    Displays(Vec<DetailedDisplayInfo>),
    InputCaps(InputHardwareCapabilities),
    Cameras(Vec<CameraDeviceDescriptor>),
    AudioFeedback(String),
    MicSample(AudioMicSampleResult),
    MountedVolumes(Vec<MountedVolumeInfo>),
    UsbPorts(Vec<UsbPortTopologyEntry>),
    NetworkEnv(NetworkEnvironmentSnapshot),
    PingResult(LocalNetworkPingResult),
    StressProgress(StressProgressSnapshot),
    StressFinished(BenchmarkAndStressRecord),
    FirmwareReport(FirmwareSecurityReport),
    OsHealthReport(OsHealthReport),
    AdditionalHardware(Vec<AdditionalHardwareItem>),
    PhysicalItems(Vec<PhysicalInspectionEntry>),
    EvidenceItems(Vec<EvidenceItem>),
    RepairNotes(Vec<String>),
    RefurbFindings(Vec<RefurbishmentFinding>),
    Scores(InspectionScoreSummary),
    WeightsSaved(ScoringWeightsConfig),
    ReportGenerated(GeneratedReportRecord),
    IdentityUpdated(pchc_core::AppIdentity),
    StatusInfo(String),
    Error(String),
}

pub struct NativeAppState {
    pub facade: Arc<AppFacade>,
    pub rt: Arc<tokio::runtime::Runtime>,
    pub tx: Sender<BackendMsg>,
    pub rx: Receiver<BackendMsg>,

    pub mode: AppMode,
    pub unlocked_free_mode: bool,
    pub wizard_step: usize,
    pub wizard_auto_triggered_step: Option<usize>,

    pub route: NavRoute,
    pub diag_tab: DiagTab,
    pub runtime: Option<AppRuntimeInfo>,
    pub steps: Vec<WorkflowStepDefinition>,
    pub modules: Vec<ModuleDescriptor>,
    pub port_guides: Vec<(PortKind, PeripheralGuide)>,
    pub inventory: Option<SystemInventory>,
    pub telemetry: Option<LiveTelemetrySnapshot>,
    pub sessions: Vec<InspectionSession>,
    pub active_session: Option<SessionDetail>,
    pub diagnostics: Vec<DiagnosticOutcome>,
    pub scores: Option<InspectionScoreSummary>,
    pub weights_config: ScoringWeightsConfig,
    pub weight_inputs: HashMap<InspectionCategory, u8>,

    pub busy_label: Option<String>,
    pub status_msg: Option<String>,
    pub error_msg: Option<String>,

    // New Inspection form
    pub new_profile: InspectionProfile,
    pub new_shop: String,
    pub new_inspector: String,
    pub new_customer: String,
    pub adv_model: String,
    pub adv_cpu: String,
    pub adv_ram_gb: String,
    pub adv_storage_gb: String,
    pub adv_gpu: String,

    // Core diagnostics
    pub elevated_smart: bool,

    // Interactive peripheral state
    pub displays: Vec<DetailedDisplayInfo>,
    pub display_pattern_idx: Option<usize>,
    pub overlay_peek_holding: bool,
    pub was_peeking_last_frame: bool,
    pub dead_pixel_notes: String,
    pub input_caps: Option<InputHardwareCapabilities>,
    pub tested_vkeys: BTreeSet<u16>,
    pub active_vkeys: BTreeSet<u16>,
    pub show_numpad: bool,
    pub mouse_left_ok: bool,
    pub mouse_right_ok: bool,
    pub mouse_middle_ok: bool,
    pub scroll_delta_total: f32,
    pub cameras: Vec<CameraDeviceDescriptor>,
    pub mic_consent: bool,
    pub last_mic: Option<AudioMicSampleResult>,
    pub audio_feedback: Option<String>,
    pub mounted_volumes: Vec<MountedVolumeInfo>,
    pub usb_ports: Vec<UsbPortTopologyEntry>,
    pub network_env: Option<NetworkEnvironmentSnapshot>,
    pub gateway_ip: String,
    pub last_ping: Option<LocalNetworkPingResult>,

    // Stress & benchmarking
    pub stress_kind: StressTestKind,
    pub stress_intensity: StressIntensity,
    pub stress_duration_secs: u64,
    pub stress_cutoff_c: f32,
    pub stress_consent: bool,
    pub stress_gpu_window: bool,
    pub stress_progress: Option<StressProgressSnapshot>,
    pub benchmarks: Vec<BenchmarkAndStressRecord>,
    pub last_stress_poll: Option<std::time::Instant>,

    // Physical & Hardware History
    pub physical_items: Vec<PhysicalInspectionEntry>,
    pub evidence_items: Vec<EvidenceItem>,
    pub selected_photo_item: String,
    pub photo_file_path: String,
    pub firmware_report: Option<FirmwareSecurityReport>,
    pub os_report: Option<OsHealthReport>,
    pub extra_hardware: Vec<AdditionalHardwareItem>,
    pub repair_notes: Vec<String>,
    pub new_repair_note: String,
    pub refurb_findings: Vec<RefurbishmentFinding>,

    // Reports & Settings
    pub rep_shop: String,
    pub rep_inspector: String,
    pub rep_customer: String,
    pub rep_price: String,
    pub rep_signature: String,
    pub rep_summary: String,
    pub rep_recommendations: String,
    pub rep_redact: bool,
    pub reports: Vec<GeneratedReportRecord>,
    pub product_name_input: String,
    pub import_bundle_path: String,
}

impl NativeAppState {
    pub fn new(facade: Arc<AppFacade>, rt: Arc<tokio::runtime::Runtime>) -> Self {
        let (tx, rx) = mpsc::channel();
        let default_weights = ScoringWeightsConfig::default();
        let mut weight_inputs = HashMap::new();
        for cat in InspectionCategory::ALL {
            weight_inputs.insert(cat, default_weights.weight_for(cat));
        }

        let mut app = Self {
            facade,
            rt,
            tx,
            rx,
            mode: AppMode::GuidedWizard,
            unlocked_free_mode: false,
            wizard_step: 0,
            wizard_auto_triggered_step: None,
            route: NavRoute::Dashboard,
            diag_tab: DiagTab::Core,
            runtime: None,
            steps: Vec::new(),
            modules: Vec::new(),
            port_guides: Vec::new(),
            inventory: None,
            telemetry: None,
            sessions: Vec::new(),
            active_session: None,
            diagnostics: Vec::new(),
            scores: None,
            weights_config: default_weights,
            weight_inputs,
            busy_label: Some("Initializing hardware inventory...".into()),
            status_msg: None,
            error_msg: None,
            new_profile: InspectionProfile::StandardInspection,
            new_shop: String::new(),
            new_inspector: String::new(),
            new_customer: String::new(),
            adv_model: String::new(),
            adv_cpu: String::new(),
            adv_ram_gb: String::new(),
            adv_storage_gb: String::new(),
            adv_gpu: String::new(),
            elevated_smart: false,
            displays: Vec::new(),
            display_pattern_idx: None,
            overlay_peek_holding: false,
            was_peeking_last_frame: false,
            dead_pixel_notes: String::new(),
            input_caps: None,
            tested_vkeys: BTreeSet::new(),
            active_vkeys: BTreeSet::new(),
            show_numpad: false,
            mouse_left_ok: false,
            mouse_right_ok: false,
            mouse_middle_ok: false,
            scroll_delta_total: 0.0,
            cameras: Vec::new(),
            mic_consent: false,
            last_mic: None,
            audio_feedback: None,
            mounted_volumes: Vec::new(),
            usb_ports: Vec::new(),
            network_env: None,
            gateway_ip: "192.168.1.1".into(),
            last_ping: None,
            stress_kind: StressTestKind::CpuStress,
            stress_intensity: StressIntensity::Medium,
            stress_duration_secs: 15,
            stress_cutoff_c: 92.0,
            stress_consent: false,
            stress_gpu_window: false,
            stress_progress: None,
            benchmarks: Vec::new(),
            last_stress_poll: None,
            physical_items: Vec::new(),
            evidence_items: Vec::new(),
            selected_photo_item: "screen_scratches".into(),
            photo_file_path: String::new(),
            firmware_report: None,
            os_report: None,
            extra_hardware: Vec::new(),
            repair_notes: Vec::new(),
            new_repair_note: String::new(),
            refurb_findings: Vec::new(),
            rep_shop: String::new(),
            rep_inspector: String::new(),
            rep_customer: String::new(),
            rep_price: String::new(),
            rep_signature: String::new(),
            rep_summary: String::new(),
            rep_recommendations: String::new(),
            rep_redact: false,
            reports: Vec::new(),
            product_name_input: String::new(),
            import_bundle_path: String::new(),
        };

        app.trigger_bootstrap();
        app
    }

    pub fn spawn_task<F>(&self, busy: Option<&str>, fut: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let _ = busy;
        self.rt.spawn(fut);
    }

    pub fn active_session_id(&self) -> Option<String> {
        self.active_session.as_ref().map(|d| d.session.id.clone())
    }

    pub fn trigger_bootstrap(&mut self) {
        self.busy_label = Some("Scanning hardware & loading local database...".into());
        let facade = Arc::clone(&self.facade);
        let tx = self.tx.clone();
        self.spawn_task(None, async move {
            let runtime = facade.runtime_info().await;
            let steps = facade.workflow_steps();
            let modules = facade.phase3_diagnostic_modules();
            let port_guides = facade.build_default_port_guides();
            let weights = facade.get_scoring_weights().await;
            let sessions = facade.list_sessions().unwrap_or_default();
            let active_session = facade.active_session().await.ok().flatten();
            let diagnostics = match &active_session {
                Some(s) => facade.list_session_diagnostics(&s.session.id).unwrap_or_default(),
                None => Vec::new(),
            };
            let mut inventory = facade.get_latest_inventory().await;
            if inventory.is_none() {
                inventory = facade.run_hardware_discovery().await.ok();
            }

            let _ = tx.send(BackendMsg::Bootstrap(Box::new(BootstrapPayload {
                runtime,
                steps,
                modules,
                port_guides,
                inventory,
                sessions,
                active_session,
                diagnostics,
                weights,
            })));
            if let Ok(t) = facade.sample_live_telemetry().await {
                let _ = tx.send(BackendMsg::Telemetry(t));
            }
            if let Ok(sc) = facade.compute_session_scores(None).await {
                let _ = tx.send(BackendMsg::Scores(sc));
            }
        });
    }

    pub fn trigger_discovery(&mut self) {
        self.busy_label = Some("Running hardware discovery...".into());
        let facade = Arc::clone(&self.facade);
        let tx = self.tx.clone();
        let sid = self.active_session_id();
        self.spawn_task(None, async move {
            match facade.run_hardware_discovery().await {
                Ok(inv) => {
                    let _ = tx.send(BackendMsg::Inventory(Box::new(inv)));
                    if let Ok(sc) = facade.compute_session_scores(sid.as_deref()).await {
                        let _ = tx.send(BackendMsg::Scores(sc));
                    }
                }
                Err(e) => {
                    let _ = tx.send(BackendMsg::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_refresh_telemetry(&mut self) {
        let facade = Arc::clone(&self.facade);
        let tx = self.tx.clone();
        self.spawn_task(None, async move {
            match facade.sample_live_telemetry().await {
                Ok(t) => {
                    let _ = tx.send(BackendMsg::Telemetry(t));
                }
                Err(e) => {
                    let _ = tx.send(BackendMsg::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_refresh_scores(&mut self) {
        let facade = Arc::clone(&self.facade);
        let tx = self.tx.clone();
        let sid = self.active_session_id();
        self.spawn_task(None, async move {
            match facade.compute_session_scores(sid.as_deref()).await {
                Ok(sc) => {
                    let _ = tx.send(BackendMsg::Scores(sc));
                }
                Err(e) => {
                    let _ = tx.send(BackendMsg::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_module(&mut self, module_id: &str, label: &str, elevated_smart: bool) {
        self.busy_label = Some(format!("Running {label}..."));
        let facade = Arc::clone(&self.facade);
        let tx = self.tx.clone();
        let sid = self.active_session_id();
        let mod_id = module_id.to_string();
        self.spawn_task(None, async move {
            match facade
                .run_diagnostic_module(sid.as_deref(), &mod_id, elevated_smart)
                .await
            {
                Ok(out) => {
                    let _ = tx.send(BackendMsg::DiagnosticOutcome(out));
                    if let Ok(sc) = facade.compute_session_scores(sid.as_deref()).await {
                        let _ = tx.send(BackendMsg::Scores(sc));
                    }
                }
                Err(e) => {
                    let _ = tx.send(BackendMsg::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_system_audits(&mut self) {
        self.busy_label = Some("Inspecting UEFI/Security, Windows Event Logs & Hardware History...".into());
        let facade = Arc::clone(&self.facade);
        let tx = self.tx.clone();
        let sid = self.active_session_id();
        self.spawn_task(None, async move {
            match facade.inspect_firmware_and_security().await {
                Ok(fw) => {
                    let _ = tx.send(BackendMsg::FirmwareReport(fw));
                }
                Err(e) => {
                    let _ = tx.send(BackendMsg::Error(e.to_string()));
                }
            }
            match facade.inspect_windows_os_and_logs().await {
                Ok(os) => {
                    let _ = tx.send(BackendMsg::OsHealthReport(os));
                }
                Err(e) => {
                    let _ = tx.send(BackendMsg::Error(e.to_string()));
                }
            }
            if let Ok(ex) = facade.inspect_additional_hardware().await {
                let _ = tx.send(BackendMsg::AdditionalHardware(ex));
            }
            if let Ok(findings) = facade.assess_refurbishment_history(sid.as_deref()).await {
                let _ = tx.send(BackendMsg::RefurbFindings(findings));
            }
        });
    }

    pub fn trigger_start_session(&mut self, req: CreateSessionRequest) {
        self.busy_label = Some("Creating inspection session...".into());
        let facade = Arc::clone(&self.facade);
        let tx = self.tx.clone();
        self.spawn_task(None, async move {
            match facade.start_new_session(req).await {
                Ok(detail) => {
                    let sid = detail.session.id.clone();
                    let sessions = facade.list_sessions().unwrap_or_default();
                    let _ = tx.send(BackendMsg::SessionStarted {
                        detail: Box::new(detail),
                        sessions,
                    });
                    if let Ok(sc) = facade.compute_session_scores(Some(&sid)).await {
                        let _ = tx.send(BackendMsg::Scores(sc));
                    }
                }
                Err(e) => {
                    let _ = tx.send(BackendMsg::Error(e.to_string()));
                }
            }
        });
    }

    pub fn trigger_open_session(&mut self, id: String) {
        self.busy_label = Some("Loading session...".into());
        let facade = Arc::clone(&self.facade);
        let tx = self.tx.clone();
        self.spawn_task(None, async move {
            match facade.open_session(&id).await {
                Ok(detail) => {
                    let diagnostics = facade.list_session_diagnostics(&id).unwrap_or_default();
                    let benchmarks = facade.list_benchmarks_and_stress(&id).unwrap_or_default();
                    let physical = facade
                        .get_physical_inspection_items(Some(&id))
                        .unwrap_or_default();
                    let evidence = facade.list_session_evidence(&id).unwrap_or_default();
                    let notes = facade
                        .list_repair_documentation_notes(&id)
                        .unwrap_or_default();
                    let reports = facade.list_session_reports(&id).unwrap_or_default();
                    let _ = tx.send(BackendMsg::SessionOpened(Box::new(SessionOpenedPayload {
                        detail,
                        diagnostics,
                        benchmarks,
                        physical,
                        evidence,
                        notes,
                        reports,
                    })));
                    if let Ok(sc) = facade.compute_session_scores(Some(&id)).await {
                        let _ = tx.send(BackendMsg::Scores(sc));
                    }
                }
                Err(e) => {
                    let _ = tx.send(BackendMsg::Error(e.to_string()));
                }
            }
        });
    }

    pub fn poll_messages(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                BackendMsg::Bootstrap(payload) => {
                    let BootstrapPayload {
                        runtime,
                        steps,
                        modules,
                        port_guides,
                        inventory,
                        sessions,
                        active_session,
                        diagnostics,
                        weights,
                    } = *payload;
                    self.product_name_input = runtime.identity.product_name.clone();
                    self.runtime = Some(runtime);
                    self.steps = steps;
                    self.modules = modules;
                    self.port_guides = port_guides;
                    self.inventory = inventory;
                    self.sessions = sessions;
                    self.active_session = active_session;
                    self.diagnostics = diagnostics;
                    self.weights_config = weights.clone();
                    for cat in InspectionCategory::ALL {
                        self.weight_inputs.insert(cat, weights.weight_for(cat));
                    }
                    self.busy_label = None;
                }
                BackendMsg::Inventory(inv) => {
                    self.inventory = Some(*inv);
                    self.busy_label = None;
                    self.status_msg = Some("Hardware discovery completed.".into());
                }
                BackendMsg::Telemetry(t) => {
                    self.telemetry = Some(t);
                }
                BackendMsg::SessionStarted { detail, sessions } => {
                    let detail = *detail;
                    if let Some(ref inv) = detail.inventory {
                        self.inventory = Some(inv.clone());
                    }
                    self.active_session = Some(detail);
                    self.sessions = sessions;
                    self.diagnostics.clear();
                    self.benchmarks.clear();
                    self.reports.clear();
                    self.busy_label = None;
                    if self.mode == AppMode::GuidedWizard {
                        if self.wizard_step == 0 {
                            self.wizard_step = 1;
                            self.wizard_auto_triggered_step = None;
                        }
                    } else {
                        self.route = NavRoute::Diagnostics;
                    }
                    self.status_msg = Some("Inspection session started.".into());
                }
                BackendMsg::SessionOpened(payload) => {
                    let SessionOpenedPayload {
                        detail,
                        diagnostics,
                        benchmarks,
                        physical,
                        evidence,
                        notes,
                        reports,
                    } = *payload;
                    if let Some(ref inv) = detail.inventory {
                        self.inventory = Some(inv.clone());
                    }
                    self.active_session = Some(detail);
                    self.diagnostics = diagnostics;
                    self.benchmarks = benchmarks;
                    self.physical_items = physical;
                    self.evidence_items = evidence;
                    self.repair_notes = notes;
                    self.reports = reports;
                    self.busy_label = None;
                    self.route = NavRoute::Dashboard;
                    self.status_msg = Some("Session opened.".into());
                }
                BackendMsg::DiagnosticOutcome(out) => {
                    self.diagnostics.retain(|d| {
                        !(d.module_id == out.module_id && d.target_key == out.target_key)
                    });
                    self.diagnostics.insert(0, out);
                    self.busy_label = None;
                }
                BackendMsg::Displays(d) => {
                    self.displays = d;
                    self.busy_label = None;
                }
                BackendMsg::InputCaps(c) => {
                    self.input_caps = Some(c);
                    self.busy_label = None;
                }
                BackendMsg::Cameras(cams) => {
                    self.cameras = cams;
                    self.busy_label = None;
                }
                BackendMsg::AudioFeedback(msg) => {
                    self.audio_feedback = Some(msg);
                    self.busy_label = None;
                }
                BackendMsg::MicSample(sample) => {
                    self.last_mic = Some(sample);
                    self.busy_label = None;
                }
                BackendMsg::MountedVolumes(vols) => {
                    self.mounted_volumes = vols;
                    self.busy_label = None;
                }
                BackendMsg::UsbPorts(ports) => {
                    self.usb_ports = ports;
                    self.busy_label = None;
                }
                BackendMsg::NetworkEnv(net) => {
                    self.network_env = Some(net);
                    self.busy_label = None;
                }
                BackendMsg::PingResult(ping) => {
                    self.last_ping = Some(ping);
                    self.busy_label = None;
                }
                BackendMsg::StressProgress(p) => {
                    self.stress_progress = Some(p);
                }
                BackendMsg::StressFinished(rec) => {
                    self.benchmarks.insert(0, rec);
                    self.busy_label = None;
                    self.status_msg = Some("Benchmark / stress run completed.".into());
                }
                BackendMsg::FirmwareReport(fw) => {
                    self.firmware_report = Some(fw);
                    self.busy_label = None;
                }
                BackendMsg::OsHealthReport(os) => {
                    self.os_report = Some(os);
                    self.busy_label = None;
                }
                BackendMsg::AdditionalHardware(items) => {
                    self.extra_hardware = items;
                    self.busy_label = None;
                }
                BackendMsg::PhysicalItems(items) => {
                    self.physical_items = items;
                    self.busy_label = None;
                }
                BackendMsg::EvidenceItems(ev) => {
                    self.evidence_items = ev;
                    self.busy_label = None;
                }
                BackendMsg::RepairNotes(notes) => {
                    self.repair_notes = notes;
                    self.busy_label = None;
                }
                BackendMsg::RefurbFindings(findings) => {
                    self.refurb_findings = findings;
                    self.busy_label = None;
                }
                BackendMsg::Scores(sc) => {
                    self.scores = Some(sc);
                    self.busy_label = None;
                }
                BackendMsg::WeightsSaved(w) => {
                    self.weights_config = w.clone();
                    for cat in InspectionCategory::ALL {
                        self.weight_inputs.insert(cat, w.weight_for(cat));
                    }
                    self.busy_label = None;
                    self.status_msg = Some("Scoring weights updated.".into());
                }
                BackendMsg::ReportGenerated(rep) => {
                    let msg = format!(
                        "Report saved ({:?}): {}",
                        rep.format, rep.file_path
                    );
                    self.reports.insert(0, rep);
                    self.busy_label = None;
                    self.status_msg = Some(msg);
                }
                BackendMsg::IdentityUpdated(id) => {
                    if let Some(ref mut rt) = self.runtime {
                        rt.identity = id;
                    }
                    self.busy_label = None;
                    self.status_msg = Some("Product name updated.".into());
                }
                BackendMsg::StatusInfo(s) => {
                    self.busy_label = None;
                    self.status_msg = Some(s);
                }
                BackendMsg::Error(e) => {
                    self.busy_label = None;
                    self.error_msg = Some(e);
                }
            }
        }
    }
}
