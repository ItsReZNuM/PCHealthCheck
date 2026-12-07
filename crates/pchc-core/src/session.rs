use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::inventory::{AdvertisedSpec, SpecMismatch, SystemInventory};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionStatus {
    InProgress,
    Completed,
    Interrupted,
    Archived,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum InspectionProfile {
    QuickCheck,
    StandardInspection,
    FullDiagnostic,
    ExtendedStressTest,
    CustomTest,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectionSession {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub status: SessionStatus,
    pub profile: InspectionProfile,
    pub app_version: String,
    pub device_fingerprint: String,
    pub current_step: u8,
    pub shop_name: Option<String>,
    pub inspector_name: Option<String>,
    pub customer_name: Option<String>,
    pub suggested_price: Option<String>,
    pub summary_notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSessionRequest {
    pub profile: InspectionProfile,
    pub shop_name: Option<String>,
    pub inspector_name: Option<String>,
    pub customer_name: Option<String>,
    pub advertised_spec: Option<AdvertisedSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionDetail {
    pub session: InspectionSession,
    pub inventory: Option<SystemInventory>,
    pub advertised_spec: Option<AdvertisedSpec>,
    pub mismatches: Vec<SpecMismatch>,
}

/// Full portable JSON export of a session for backup/import/cross-device comparison.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedSessionBundle {
    pub schema_version: u32,
    pub exported_at: DateTime<Utc>,
    pub detail: SessionDetail,
}
