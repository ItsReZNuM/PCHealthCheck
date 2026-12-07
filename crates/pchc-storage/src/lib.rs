//! Local SQLite persistence with WAL mode, transactional migrations,
//! session recovery, backup, and portable JSON export/import.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use pchc_core::{
    AdvertisedSpec, BenchmarkAndStressRecord, ConfidenceLevel, CreateSessionRequest,
    DiagnosticOutcome, EvidenceItem, ExportedSessionBundle, GeneratedReportRecord,
    InspectionCategory, InspectionProfile, InspectionScoreSummary, InspectionSession,
    PhysicalConditionSeverity, PhysicalInspectionEntry, ReportFormat, SensorComponent,
    SessionDetail, SessionStatus, Severity, SpecMismatch, SystemInventory, TemperatureSample,
    TestStatus,
};
use rusqlite::{Connection, OptionalExtension, params};
use thiserror::Error;
use uuid::Uuid;

const CURRENT_SCHEMA_VERSION: u32 = 1;

const MIGRATION_001_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    status TEXT NOT NULL,
    profile TEXT NOT NULL,
    app_version TEXT NOT NULL,
    device_fingerprint TEXT NOT NULL,
    current_step INTEGER NOT NULL DEFAULT 1,
    shop_name TEXT,
    inspector_name TEXT,
    customer_name TEXT,
    suggested_price TEXT,
    summary_notes TEXT
);

CREATE TABLE IF NOT EXISTS hardware_inventory (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    captured_at TEXT NOT NULL,
    system_json TEXT NOT NULL,
    advertised_spec_json TEXT,
    mismatches_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS diagnostic_results (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    module_id TEXT NOT NULL,
    category TEXT NOT NULL,
    target_key TEXT NOT NULL,
    status TEXT NOT NULL,
    severity TEXT NOT NULL,
    confidence TEXT NOT NULL,
    summary TEXT NOT NULL,
    details_json TEXT NOT NULL,
    limitations_json TEXT NOT NULL,
    executed_at TEXT NOT NULL,
    duration_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS benchmark_results (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    engine_type TEXT NOT NULL,
    test_name TEXT NOT NULL,
    config_json TEXT NOT NULL,
    metrics_json TEXT NOT NULL,
    reference_comparison_json TEXT,
    aborted_reason TEXT,
    executed_at TEXT NOT NULL,
    duration_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS temperature_samples (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    sampled_at TEXT NOT NULL,
    sensor_id TEXT NOT NULL,
    sensor_label TEXT NOT NULL,
    component TEXT NOT NULL,
    value_celsius REAL,
    fan_rpm INTEGER,
    power_watts REAL,
    clock_mhz REAL,
    throttling_flags TEXT
);

CREATE TABLE IF NOT EXISTS manual_inspections (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    group_name TEXT NOT NULL,
    item_key TEXT NOT NULL,
    condition_severity TEXT NOT NULL,
    notes TEXT,
    metadata_json TEXT,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS user_notes (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    scope TEXT NOT NULL,
    content TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS evidence_items (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    related_result_id TEXT,
    kind TEXT NOT NULL,
    file_path TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    user_consented INTEGER NOT NULL CHECK (user_consented IN (0, 1)),
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS reports (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    format TEXT NOT NULL,
    file_path TEXT NOT NULL,
    redacted_sensitive INTEGER NOT NULL DEFAULT 0,
    scores_snapshot_json TEXT NOT NULL,
    generated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_inventory_session ON hardware_inventory(session_id, captured_at);
CREATE INDEX IF NOT EXISTS idx_diag_session ON diagnostic_results(session_id, module_id);
CREATE INDEX IF NOT EXISTS idx_temp_session ON temperature_samples(session_id, sampled_at);
"#;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("session not found: {0}")]
    NotFound(String),

    #[error("data integrity error: {0}")]
    Integrity(String),
}

pub type StorageResult<T> = Result<T, StorageError>;

#[derive(Clone)]
pub struct SqliteStore {
    conn: Arc<Mutex<Connection>>,
    db_path: Option<PathBuf>,
}

impl SqliteStore {
    /// Opens or creates a SQLite database on disk with WAL mode and migrations applied.
    pub fn open(path: impl AsRef<Path>) -> StorageResult<Self> {
        let path_ref = path.as_ref();
        if let Some(parent) = path_ref.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path_ref)?;
        Self::init_connection(conn, Some(path_ref.to_path_buf()))
    }

    /// Opens an in-memory SQLite database (used in automated unit tests).
    pub fn open_in_memory() -> StorageResult<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init_connection(conn, None)
    }

    fn init_connection(conn: Connection, db_path: Option<PathBuf>) -> StorageResult<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        if db_path.is_some() {
            conn.pragma_update(None, "journal_mode", "WAL")?;
            conn.pragma_update(None, "synchronous", "NORMAL")?;
        }
        let mut store = Self {
            conn: Arc::new(Mutex::new(conn)),
            db_path,
        };
        store.run_migrations()?;
        Ok(store)
    }

    pub fn db_path(&self) -> Option<&Path> {
        self.db_path.as_deref()
    }

    fn with_conn<T>(&self, f: impl FnOnce(&mut Connection) -> StorageResult<T>) -> StorageResult<T> {
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| StorageError::Integrity("database mutex poisoned".to_string()))?;
        f(&mut guard)
    }

    fn run_migrations(&mut self) -> StorageResult<()> {
        self.with_conn(|conn| {
            let integrity: String =
                conn.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))?;
            if integrity != "ok" {
                return Err(StorageError::Integrity(format!(
                    "SQLite integrity check failed: {integrity}"
                )));
            }

            let has_migrations: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='schema_migrations')",
                [],
                |r| r.get(0),
            )?;

            let current_version: u32 = if has_migrations {
                conn.query_row(
                    "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                    [],
                    |r| r.get(0),
                )?
            } else {
                0
            };

            if current_version < CURRENT_SCHEMA_VERSION {
                let tx = conn.transaction()?;
                tx.execute_batch(MIGRATION_001_SQL)?;
                tx.execute(
                    "INSERT OR REPLACE INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                    params![CURRENT_SCHEMA_VERSION, Utc::now().to_rfc3339()],
                )?;
                tx.commit()?;
            }
            Ok(())
        })
    }

    pub fn create_session(
        &self,
        req: &CreateSessionRequest,
        app_version: &str,
        device_fingerprint: &str,
    ) -> StorageResult<InspectionSession> {
        let now = Utc::now();
        let session = InspectionSession {
            id: Uuid::new_v4().to_string(),
            created_at: now,
            updated_at: now,
            status: SessionStatus::InProgress,
            profile: req.profile,
            app_version: app_version.to_string(),
            device_fingerprint: device_fingerprint.to_string(),
            current_step: 1,
            shop_name: req.shop_name.clone(),
            inspector_name: req.inspector_name.clone(),
            customer_name: req.customer_name.clone(),
            suggested_price: None,
            summary_notes: None,
        };

        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                r#"
                INSERT INTO sessions (
                    id, created_at, updated_at, status, profile, app_version,
                    device_fingerprint, current_step, shop_name, inspector_name,
                    customer_name, suggested_price, summary_notes
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                "#,
                params![
                    session.id,
                    session.created_at.to_rfc3339(),
                    session.updated_at.to_rfc3339(),
                    serde_json::to_string(&session.status)?,
                    serde_json::to_string(&session.profile)?,
                    session.app_version,
                    session.device_fingerprint,
                    i64::from(session.current_step),
                    session.shop_name,
                    session.inspector_name,
                    session.customer_name,
                    session.suggested_price,
                    session.summary_notes,
                ],
            )?;
            tx.commit()?;
            Ok(session)
        })
    }

    pub fn save_hardware_inventory(
        &self,
        session_id: &str,
        inventory: &SystemInventory,
        advertised: Option<&AdvertisedSpec>,
        mismatches: &[SpecMismatch],
    ) -> StorageResult<()> {
        let inv_id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let sys_json = serde_json::to_string(inventory)?;
        let adv_json = advertised.map(serde_json::to_string).transpose()?;
        let mis_json = serde_json::to_string(mismatches)?;

        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            let updated = tx.execute(
                "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
                params![now, session_id],
            )?;
            if updated == 0 {
                return Err(StorageError::NotFound(session_id.to_string()));
            }
            tx.execute(
                r#"
                INSERT INTO hardware_inventory (
                    id, session_id, captured_at, system_json, advertised_spec_json, mismatches_json
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                "#,
                params![
                    inv_id,
                    session_id,
                    inventory.captured_at.to_rfc3339(),
                    sys_json,
                    adv_json,
                    mis_json
                ],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn update_session_progress(
        &self,
        session_id: &str,
        current_step: u8,
        status: SessionStatus,
        summary_notes: Option<&str>,
    ) -> StorageResult<()> {
        let now = Utc::now().to_rfc3339();
        let status_json = serde_json::to_string(&status)?;
        self.with_conn(|conn| {
            let affected = conn.execute(
                "UPDATE sessions SET current_step = ?1, status = ?2, summary_notes = COALESCE(?3, summary_notes), updated_at = ?4 WHERE id = ?5",
                params![i64::from(current_step), status_json, summary_notes, now, session_id],
            )?;
            if affected == 0 {
                return Err(StorageError::NotFound(session_id.to_string()));
            }
            Ok(())
        })
    }

    /// Marks previously open `IN_PROGRESS` sessions as `INTERRUPTED` on startup for crash recovery.
    pub fn mark_stale_in_progress_as_interrupted(&self) -> StorageResult<usize> {
        let in_prog = serde_json::to_string(&SessionStatus::InProgress)?;
        let interrupted = serde_json::to_string(&SessionStatus::Interrupted)?;
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let count = conn.execute(
                "UPDATE sessions SET status = ?1, updated_at = ?2 WHERE status = ?3",
                params![interrupted, now, in_prog],
            )?;
            Ok(count)
        })
    }

    pub fn list_sessions(&self) -> StorageResult<Vec<InspectionSession>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                r#"
                SELECT id, created_at, updated_at, status, profile, app_version,
                       device_fingerprint, current_step, shop_name, inspector_name,
                       customer_name, suggested_price, summary_notes
                FROM sessions
                ORDER BY updated_at DESC
                "#,
            )?;
            let rows = stmt.query_map([], map_session_row)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn get_session_detail(&self, session_id: &str) -> StorageResult<SessionDetail> {
        self.with_conn(|conn| {
            let session = conn
                .query_row(
                    r#"
                    SELECT id, created_at, updated_at, status, profile, app_version,
                           device_fingerprint, current_step, shop_name, inspector_name,
                           customer_name, suggested_price, summary_notes
                    FROM sessions WHERE id = ?1
                    "#,
                    params![session_id],
                    map_session_row,
                )
                .optional()?
                .ok_or_else(|| StorageError::NotFound(session_id.to_string()))?;

            let inv_row: Option<(String, Option<String>, String)> = conn
                .query_row(
                    r#"
                    SELECT system_json, advertised_spec_json, mismatches_json
                    FROM hardware_inventory
                    WHERE session_id = ?1
                    ORDER BY captured_at DESC
                    LIMIT 1
                    "#,
                    params![session_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;

            let (inventory, advertised_spec, mismatches) = match inv_row {
                Some((sys_s, adv_s, mis_s)) => (
                    Some(serde_json::from_str(&sys_s)?),
                    adv_s.map(|s| serde_json::from_str(&s)).transpose()?,
                    serde_json::from_str(&mis_s)?,
                ),
                None => (None, None, Vec::new()),
            };

            Ok(SessionDetail {
                session,
                inventory,
                advertised_spec,
                mismatches,
            })
        })
    }

    pub fn export_session_bundle(&self, session_id: &str) -> StorageResult<ExportedSessionBundle> {
        let detail = self.get_session_detail(session_id)?;
        Ok(ExportedSessionBundle {
            schema_version: CURRENT_SCHEMA_VERSION,
            exported_at: Utc::now(),
            detail,
        })
    }

    pub fn import_session_bundle(&self, bundle: &ExportedSessionBundle) -> StorageResult<String> {
        if bundle.schema_version != CURRENT_SCHEMA_VERSION {
            return Err(StorageError::Integrity(format!(
                "unsupported bundle schema version {}",
                bundle.schema_version
            )));
        }
        let mut s = bundle.detail.session.clone();
        // Assign a fresh ID if one already exists to avoid overwriting local sessions.
        let exists = self.with_conn(|conn| {
            let found: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM sessions WHERE id = ?1)",
                params![s.id],
                |r| r.get(0),
            )?;
            Ok(found)
        })?;
        if exists {
            s.id = Uuid::new_v4().to_string();
        }

        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                r#"
                INSERT INTO sessions (
                    id, created_at, updated_at, status, profile, app_version,
                    device_fingerprint, current_step, shop_name, inspector_name,
                    customer_name, suggested_price, summary_notes
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                "#,
                params![
                    s.id,
                    s.created_at.to_rfc3339(),
                    s.updated_at.to_rfc3339(),
                    serde_json::to_string(&s.status)?,
                    serde_json::to_string(&s.profile)?,
                    s.app_version,
                    s.device_fingerprint,
                    i64::from(s.current_step),
                    s.shop_name,
                    s.inspector_name,
                    s.customer_name,
                    s.suggested_price,
                    s.summary_notes,
                ],
            )?;
            if let Some(inv) = &bundle.detail.inventory {
                tx.execute(
                    r#"
                    INSERT INTO hardware_inventory (
                        id, session_id, captured_at, system_json, advertised_spec_json, mismatches_json
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                    "#,
                    params![
                        Uuid::new_v4().to_string(),
                        s.id,
                        inv.captured_at.to_rfc3339(),
                        serde_json::to_string(inv)?,
                        bundle
                            .detail
                            .advertised_spec
                            .as_ref()
                            .map(serde_json::to_string)
                            .transpose()?,
                        serde_json::to_string(&bundle.detail.mismatches)?,
                    ],
                )?;
            }
            tx.commit()?;
            Ok(s.id)
        })
    }

    pub fn backup_to(&self, dest_path: impl AsRef<Path>) -> StorageResult<()> {
        let dest = dest_path.as_ref();
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        self.with_conn(|conn| {
            let mut backup_conn = Connection::open(dest)?;
            let backup = rusqlite::backup::Backup::new(conn, &mut backup_conn)?;
            backup.run_to_completion(100, std::time::Duration::from_millis(10), None)?;
            Ok(())
        })
    }

    pub fn save_diagnostic_result(
        &self,
        session_id: &str,
        outcome: &DiagnosticOutcome,
    ) -> StorageResult<()> {
        let now = Utc::now().to_rfc3339();
        let cat_json = serde_json::to_string(&outcome.category)?;
        let status_json = serde_json::to_string(&outcome.status)?;
        let sev_json = serde_json::to_string(&outcome.severity)?;
        let conf_json = serde_json::to_string(&outcome.confidence)?;
        let details_json = serde_json::to_string(&outcome.details)?;
        let lim_json = serde_json::to_string(&outcome.limitations)?;
        let exec_at = outcome.executed_at.to_rfc3339();

        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            let updated = tx.execute(
                "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
                params![now, session_id],
            )?;
            if updated == 0 {
                return Err(StorageError::NotFound(session_id.to_string()));
            }
            // Replace any prior result for the same (session_id, module_id, target_key) on repeat runs
            tx.execute(
                "DELETE FROM diagnostic_results WHERE session_id = ?1 AND module_id = ?2 AND target_key = ?3",
                params![session_id, outcome.module_id, outcome.target_key],
            )?;
            tx.execute(
                r#"
                INSERT INTO diagnostic_results (
                    id, session_id, module_id, category, target_key, status,
                    severity, confidence, summary, details_json, limitations_json,
                    executed_at, duration_ms
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                "#,
                params![
                    outcome.id,
                    session_id,
                    outcome.module_id,
                    cat_json,
                    outcome.target_key,
                    status_json,
                    sev_json,
                    conf_json,
                    outcome.summary,
                    details_json,
                    lim_json,
                    exec_at,
                    i64::try_from(outcome.duration_ms).unwrap_or(i64::MAX),
                ],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_diagnostic_results(&self, session_id: &str) -> StorageResult<Vec<DiagnosticOutcome>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                r#"
                SELECT id, module_id, category, target_key, status, severity,
                       confidence, summary, details_json, limitations_json,
                       executed_at, duration_ms
                FROM diagnostic_results
                WHERE session_id = ?1
                ORDER BY executed_at DESC
                "#,
            )?;
            let rows = stmt.query_map(params![session_id], |row| {
                let cat_s: String = row.get(2)?;
                let status_s: String = row.get(4)?;
                let sev_s: String = row.get(5)?;
                let conf_s: String = row.get(6)?;
                let det_s: String = row.get(8)?;
                let lim_s: String = row.get(9)?;
                let exec_s: String = row.get(10)?;
                let dur_i: i64 = row.get(11)?;

                Ok(DiagnosticOutcome {
                    id: row.get(0)?,
                    module_id: row.get(1)?,
                    category: parse_json_col::<InspectionCategory>(&cat_s)?,
                    target_key: row.get(3)?,
                    status: parse_json_col::<TestStatus>(&status_s)?,
                    severity: parse_json_col::<Severity>(&sev_s)?,
                    confidence: parse_json_col::<ConfidenceLevel>(&conf_s)?,
                    summary: row.get(7)?,
                    details: parse_json_col::<serde_json::Value>(&det_s)?,
                    limitations: parse_json_col::<Vec<String>>(&lim_s)?,
                    executed_at: parse_rfc3339(&exec_s)?,
                    duration_ms: u64::try_from(dur_i).unwrap_or(0),
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn save_temperature_samples(
        &self,
        session_id: &str,
        samples: &[TemperatureSample],
    ) -> StorageResult<()> {
        if samples.is_empty() {
            return Ok(());
        }
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            for s in samples {
                tx.execute(
                    r#"
                    INSERT INTO temperature_samples (
                        session_id, sampled_at, sensor_id, sensor_label, component,
                        value_celsius, fan_rpm, power_watts, clock_mhz, throttling_flags
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                    "#,
                    params![
                        session_id,
                        s.sampled_at.to_rfc3339(),
                        s.sensor_id,
                        s.sensor_label,
                        serde_json::to_string(&s.component)?,
                        s.value_celsius.map(f64::from),
                        s.fan_rpm.map(i64::from),
                        s.power_watts.map(f64::from),
                        s.clock_mhz.map(f64::from),
                        s.throttling_flags,
                    ],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_temperature_samples(
        &self,
        session_id: &str,
        limit: usize,
    ) -> StorageResult<Vec<TemperatureSample>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                r#"
                SELECT sampled_at, sensor_id, sensor_label, component,
                       value_celsius, fan_rpm, power_watts, clock_mhz, throttling_flags
                FROM temperature_samples
                WHERE session_id = ?1
                ORDER BY id DESC
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![session_id, limit as i64], |row| {
                let ts_s: String = row.get(0)?;
                let comp_s: String = row.get(3)?;
                let val_c: Option<f64> = row.get(4)?;
                let fan_i: Option<i64> = row.get(5)?;
                let pow_w: Option<f64> = row.get(6)?;
                let clk_m: Option<f64> = row.get(7)?;
                Ok(TemperatureSample {
                    sampled_at: parse_rfc3339(&ts_s)?,
                    sensor_id: row.get(1)?,
                    sensor_label: row.get(2)?,
                    component: parse_json_col::<SensorComponent>(&comp_s)?,
                    value_celsius: val_c.map(|v| v as f32),
                    fan_rpm: fan_i.and_then(|v| u32::try_from(v).ok()),
                    power_watts: pow_w.map(|v| v as f32),
                    clock_mhz: clk_m.map(|v| v as f32),
                    throttling_flags: row.get(8)?,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn save_benchmark_or_stress(
        &self,
        session_id: &str,
        rec: &BenchmarkAndStressRecord,
    ) -> StorageResult<()> {
        let now = Utc::now().to_rfc3339();
        let cfg_s = serde_json::to_string(&rec.config)?;
        let met_s = serde_json::to_string(&rec.metrics)?;
        let exec_s = rec.executed_at.to_rfc3339();
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            let updated = tx.execute(
                "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
                params![now, session_id],
            )?;
            if updated == 0 {
                return Err(StorageError::NotFound(session_id.to_string()));
            }
            tx.execute(
                r#"
                INSERT INTO benchmark_results (
                    id, session_id, engine_type, test_name, config_json, metrics_json,
                    reference_comparison_json, aborted_reason, executed_at, duration_ms
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                "#,
                params![
                    rec.id,
                    session_id,
                    rec.engine_type,
                    rec.test_name,
                    cfg_s,
                    met_s,
                    rec.reference_comparison,
                    rec.aborted_reason,
                    exec_s,
                    i64::try_from(rec.duration_ms).unwrap_or(i64::MAX),
                ],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_benchmark_and_stress(
        &self,
        session_id: &str,
    ) -> StorageResult<Vec<BenchmarkAndStressRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                r#"
                SELECT id, engine_type, test_name, config_json, metrics_json,
                       reference_comparison_json, aborted_reason, executed_at, duration_ms
                FROM benchmark_results
                WHERE session_id = ?1
                ORDER BY executed_at DESC
                "#,
            )?;
            let rows = stmt.query_map(params![session_id], |row| {
                let cfg_s: String = row.get(3)?;
                let met_s: String = row.get(4)?;
                let exec_s: String = row.get(7)?;
                let dur_i: i64 = row.get(8)?;
                Ok(BenchmarkAndStressRecord {
                    id: row.get(0)?,
                    engine_type: row.get(1)?,
                    test_name: row.get(2)?,
                    config: parse_json_col(&cfg_s)?,
                    metrics: parse_json_col(&met_s)?,
                    reference_comparison: row.get(5)?,
                    aborted_reason: row.get(6)?,
                    executed_at: parse_rfc3339(&exec_s)?,
                    duration_ms: u64::try_from(dur_i).unwrap_or(0),
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn upsert_physical_inspection(
        &self,
        session_id: &str,
        entry: &PhysicalInspectionEntry,
    ) -> StorageResult<()> {
        let sev_s = serde_json::to_string(&entry.severity)?;
        let meta_s = serde_json::to_string(&serde_json::json!({
            "label": entry.label,
            "evidence_ids": entry.evidence_ids
        }))?;
        let now = entry.updated_at.to_rfc3339();

        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "DELETE FROM manual_inspections WHERE session_id = ?1 AND group_name = 'Physical' AND item_key = ?2",
                params![session_id, entry.item_key],
            )?;
            tx.execute(
                r#"
                INSERT INTO manual_inspections (
                    id, session_id, group_name, item_key, condition_severity, notes, metadata_json, updated_at
                ) VALUES (?1, ?2, 'Physical', ?3, ?4, ?5, ?6, ?7)
                "#,
                params![
                    Uuid::new_v4().to_string(),
                    session_id,
                    entry.item_key,
                    sev_s,
                    entry.notes,
                    meta_s,
                    now,
                ],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_physical_inspections(
        &self,
        session_id: &str,
    ) -> StorageResult<Vec<PhysicalInspectionEntry>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                r#"
                SELECT item_key, condition_severity, notes, metadata_json, updated_at
                FROM manual_inspections
                WHERE session_id = ?1 AND group_name = 'Physical'
                "#,
            )?;
            let rows = stmt.query_map(params![session_id], |row| {
                let sev_s: String = row.get(1)?;
                let notes: Option<String> = row.get(2)?;
                let meta_s: Option<String> = row.get(3)?;
                let upd_s: String = row.get(4)?;
                let meta: serde_json::Value = meta_s
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default();
                let item_key: String = row.get(0)?;
                let label = meta
                    .get("label")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&item_key)
                    .to_string();
                let evidence_ids = meta
                    .get("evidence_ids")
                    .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
                    .unwrap_or_default();

                Ok(PhysicalInspectionEntry {
                    item_key,
                    label,
                    severity: parse_json_col::<PhysicalConditionSeverity>(&sev_s)?,
                    notes: notes.unwrap_or_default(),
                    evidence_ids,
                    updated_at: parse_rfc3339(&upd_s)?,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn save_evidence_item(&self, item: &EvidenceItem) -> StorageResult<()> {
        self.with_conn(|conn| {
            conn.execute(
                r#"
                INSERT INTO evidence_items (
                    id, session_id, related_result_id, kind, file_path, sha256, user_consented, created_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                "#,
                params![
                    item.id,
                    item.session_id,
                    item.related_result_id,
                    item.kind,
                    item.file_path,
                    item.sha256,
                    i64::from(u8::from(item.user_consented)),
                    item.created_at.to_rfc3339(),
                ],
            )?;
            Ok(())
        })
    }

    pub fn list_evidence_items(&self, session_id: &str) -> StorageResult<Vec<EvidenceItem>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                r#"
                SELECT id, session_id, related_result_id, kind, file_path, sha256, user_consented, created_at
                FROM evidence_items
                WHERE session_id = ?1
                ORDER BY created_at DESC
                "#,
            )?;
            let rows = stmt.query_map(params![session_id], |row| {
                let consented_i: i64 = row.get(6)?;
                let created_s: String = row.get(7)?;
                Ok(EvidenceItem {
                    id: row.get(0)?,
                    session_id: row.get(1)?,
                    related_result_id: row.get(2)?,
                    kind: row.get(3)?,
                    file_path: row.get(4)?,
                    sha256: row.get(5)?,
                    user_consented: consented_i != 0,
                    created_at: parse_rfc3339(&created_s)?,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn add_user_note(&self, session_id: &str, scope: &str, content: &str) -> StorageResult<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO user_notes (id, session_id, scope, content, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    Uuid::new_v4().to_string(),
                    session_id,
                    scope,
                    content,
                    Utc::now().to_rfc3339(),
                ],
            )?;
            Ok(())
        })
    }

    pub fn list_user_notes(&self, session_id: &str, scope: &str) -> StorageResult<Vec<String>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT content FROM user_notes WHERE session_id = ?1 AND scope = ?2 ORDER BY created_at DESC",
            )?;
            let rows = stmt.query_map(params![session_id, scope], |r| r.get::<_, String>(0))?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn save_report_record(
        &self,
        rec: &GeneratedReportRecord,
        scores_snapshot: &InspectionScoreSummary,
    ) -> StorageResult<()> {
        let fmt_s = serde_json::to_string(&rec.format)?;
        let snap_s = serde_json::to_string(scores_snapshot)?;
        self.with_conn(|conn| {
            conn.execute(
                r#"
                INSERT INTO reports (
                    id, session_id, format, file_path, redacted_sensitive,
                    scores_snapshot_json, generated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                "#,
                params![
                    rec.id,
                    rec.session_id,
                    fmt_s,
                    rec.file_path,
                    i64::from(u8::from(rec.redacted_sensitive)),
                    snap_s,
                    rec.generated_at.to_rfc3339(),
                ],
            )?;
            Ok(())
        })
    }

    pub fn list_reports(&self, session_id: &str) -> StorageResult<Vec<GeneratedReportRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                r#"
                SELECT id, session_id, format, file_path, redacted_sensitive,
                       scores_snapshot_json, generated_at
                FROM reports
                WHERE session_id = ?1
                ORDER BY generated_at DESC
                "#,
            )?;
            let rows = stmt.query_map(params![session_id], |row| {
                let fmt_s: String = row.get(2)?;
                let red_i: i64 = row.get(4)?;
                let snap_s: String = row.get(5)?;
                let gen_s: String = row.get(6)?;
                let snap = parse_json_col::<InspectionScoreSummary>(&snap_s)?;
                Ok(GeneratedReportRecord {
                    id: row.get(0)?,
                    session_id: row.get(1)?,
                    format: parse_json_col::<ReportFormat>(&fmt_s)?,
                    file_path: row.get(3)?,
                    redacted_sensitive: red_i != 0,
                    overall_score: snap.overall_health_score,
                    completeness_pct: snap.inspection_completeness_pct,
                    generated_at: parse_rfc3339(&gen_s)?,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }
}

fn parse_rfc3339(raw: &str) -> rusqlite::Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))
}

fn parse_json_col<T: serde::de::DeserializeOwned>(raw: &str) -> rusqlite::Result<T> {
    serde_json::from_str(raw)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))
}

fn map_session_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<InspectionSession> {
    let created_s: String = row.get(1)?;
    let updated_s: String = row.get(2)?;
    let status_s: String = row.get(3)?;
    let profile_s: String = row.get(4)?;
    let step_i: i64 = row.get(7)?;
    let step_u8 = u8::try_from(step_i).unwrap_or(1);

    Ok(InspectionSession {
        id: row.get(0)?,
        created_at: parse_rfc3339(&created_s)?,
        updated_at: parse_rfc3339(&updated_s)?,
        status: parse_json_col::<SessionStatus>(&status_s)?,
        profile: parse_json_col::<InspectionProfile>(&profile_s)?,
        app_version: row.get(5)?,
        device_fingerprint: row.get(6)?,
        current_step: step_u8,
        shop_name: row.get(8)?,
        inspector_name: row.get(9)?,
        customer_name: row.get(10)?,
        suggested_price: row.get(11)?,
        summary_notes: row.get(12)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pchc_core::{
        BatterySummary, BiosInfo, CpuSummary, DataSource, DriverHealthSummary, FirmwareMode,
        MemorySummary, MotherboardInfo, PlatformEnvironment, SecurityFirmwareSummary,
        SystemIdentity,
    };

    fn sample_inventory() -> SystemInventory {
        SystemInventory {
            captured_at: Utc::now(),
            platform: PlatformEnvironment {
                os_name: "Windows".into(),
                os_version: "11".into(),
                os_build: Some("26100".into()),
                architecture: "x86_64".into(),
                hostname: Some("TEST-BENCH".into()),
                is_elevated: false,
                os_activation_status: None,
            },
            system: SystemIdentity {
                manufacturer: Some("Dell".into()),
                model: Some("Latitude 7430".into()),
                serial_number: Some("ABC1234".into()),
                sku: None,
                uuid: None,
                chassis_type: Some("Notebook".into()),
                sources: vec![DataSource::Smbios],
            },
            motherboard: MotherboardInfo {
                manufacturer: Some("Dell".into()),
                product: Some("0X1234".into()),
                version: None,
                serial_number: None,
            },
            bios: BiosInfo {
                vendor: Some("Dell".into()),
                version: Some("1.18.0".into()),
                release_date: None,
                firmware_mode: FirmwareMode::Uefi,
            },
            cpu: CpuSummary {
                vendor: Some("GenuineIntel".into()),
                brand: Some("12th Gen Intel Core i7-1265U".into()),
                family: None,
                model: None,
                stepping: None,
                physical_cores: Some(10),
                logical_threads: Some(12),
                base_clock_mhz: Some(1800),
                max_clock_mhz: None,
                l1_cache_kb: None,
                l2_cache_kb: None,
                l3_cache_kb: None,
                virtualization_supported: Some(true),
                virtualization_enabled_in_firmware: Some(true),
                isa_features: vec!["AVX2".into()],
            },
            gpus: vec![],
            memory: MemorySummary {
                total_physical_mb: Some(16384),
                smbios_max_capacity_mb: None,
                total_slots: Some(2),
                populated_slots: 2,
                channel_mode_hint: Some("Dual Channel".into()),
                ecc_supported: Some(false),
                modules: vec![],
            },
            storage: vec![],
            displays: vec![],
            battery: BatterySummary {
                present: true,
                count: 1,
                ac_online: Some(true),
                charge_percent: Some(92),
                charging_state: Some("Charging".into()),
                name: None,
                manufacturer: None,
                chemistry: None,
                serial_number: None,
                design_capacity_mwh: Some(58000),
                full_charge_capacity_mwh: Some(51000),
                cycle_count: Some(120),
                health_percent: Some(87.9),
            },
            network_adapters: vec![],
            usb_controllers: vec![],
            audio_devices: vec![],
            webcams: vec![],
            sensors_and_extras: vec![],
            drivers: DriverHealthSummary {
                total_pnp_devices: 42,
                problem_devices: vec![],
                unknown_devices_count: 0,
            },
            security_firmware: SecurityFirmwareSummary {
                tpm_present: Some(true),
                tpm_enabled: Some(true),
                tpm_spec_version: Some("2.0".into()),
                secure_boot_enabled: Some(true),
                bitlocker_status: None,
                defender_enabled: None,
                notes: vec![],
            },
            discovery_warnings: vec![],
        }
    }

    #[test]
    fn session_lifecycle_export_import_and_recovery() -> StorageResult<()> {
        let store = SqliteStore::open_in_memory()?;
        let req = CreateSessionRequest {
            profile: InspectionProfile::StandardInspection,
            shop_name: Some("Refurb Lab".into()),
            inspector_name: Some("Ali".into()),
            customer_name: None,
            advertised_spec: None,
        };
        let created = store.create_session(&req, "0.1.0", "fp-xyz")?;
        let inv = sample_inventory();
        store.save_hardware_inventory(&created.id, &inv, None, &[])?;

        let detail = store.get_session_detail(&created.id)?;
        assert_eq!(detail.session.id, created.id);
        assert!(detail.inventory.is_some());

        // Recovery marks in-progress sessions as interrupted on restart
        let recovered = store.mark_stale_in_progress_as_interrupted()?;
        assert_eq!(recovered, 1);
        let after_crash = store.get_session_detail(&created.id)?;
        assert_eq!(after_crash.session.status, SessionStatus::Interrupted);

        // Export and re-import creates a distinct duplicate without collision
        let bundle = store.export_session_bundle(&created.id)?;
        let imported_id = store.import_session_bundle(&bundle)?;
        assert_ne!(imported_id, created.id);
        assert_eq!(store.list_sessions()?.len(), 2);
        Ok(())
    }
}
