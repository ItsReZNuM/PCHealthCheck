use serde::{Deserialize, Serialize};

/// Mandatory 8-state diagnostic outcome defined by project specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TestStatus {
    Pass,
    Fail,
    Warning,
    Skipped,
    NotTested,
    NotAvailable,
    UserVerificationRequired,
    NotSupported,
}

impl TestStatus {
    /// Returns true only when the test reached a conclusive result.
    pub fn is_conclusive(self) -> bool {
        matches!(self, Self::Pass | Self::Fail | Self::Warning)
    }
}

/// Severity classification for findings and issues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Severity {
    Info,
    Low,
    Medium,
    High,
    Critical,
}

/// Confidence level for heuristic, thermal, and refurbishment assessments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConfidenceLevel {
    Low,
    Medium,
    High,
    Definitive,
}

/// The 12 scoring categories with configurable default weights summing to 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InspectionCategory {
    Cpu,
    Gpu,
    Ram,
    Storage,
    Battery,
    Display,
    KeyboardTouchpad,
    AudioWebcam,
    PortsConnectivity,
    ThermalCooling,
    FirmwareSoftware,
    PhysicalCondition,
}

impl InspectionCategory {
    pub const ALL: [Self; 12] = [
        Self::Cpu,
        Self::Gpu,
        Self::Ram,
        Self::Storage,
        Self::Battery,
        Self::Display,
        Self::KeyboardTouchpad,
        Self::AudioWebcam,
        Self::PortsConnectivity,
        Self::ThermalCooling,
        Self::FirmwareSoftware,
        Self::PhysicalCondition,
    ];

    pub fn default_weight(self) -> u8 {
        match self {
            Self::Cpu => 10,
            Self::Gpu => 10,
            Self::Ram => 8,
            Self::Storage => 12,
            Self::Battery => 10,
            Self::Display => 10,
            Self::KeyboardTouchpad => 7,
            Self::AudioWebcam => 5,
            Self::PortsConnectivity => 7,
            Self::ThermalCooling => 10,
            Self::FirmwareSoftware => 5,
            Self::PhysicalCondition => 6,
        }
    }
}

/// Required interactive guide structure for every peripheral-dependent test.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeripheralGuide {
    pub target_name: String,
    pub objective: String,
    pub visual_asset_id: String,
    pub required_device: String,
    pub steps: Vec<String>,
    pub connection_state: PeripheralConnectionState,
    pub status: TestStatus,
    pub allow_skip: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "state", content = "detail")]
pub enum PeripheralConnectionState {
    Idle,
    WaitingForDevice,
    Detected(String),
    TimedOut,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_category_weights_sum_to_100() {
        let total: u16 = InspectionCategory::ALL
            .iter()
            .map(|c| u16::from(c.default_weight()))
            .sum();
        assert_eq!(total, 100);
    }

    #[test]
    fn skipped_is_not_conclusive() {
        assert!(!TestStatus::Skipped.is_conclusive());
        assert!(!TestStatus::NotTested.is_conclusive());
        assert!(TestStatus::Pass.is_conclusive());
        assert!(TestStatus::Fail.is_conclusive());
        assert!(TestStatus::Warning.is_conclusive());
    }
}
