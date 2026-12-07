use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::status::{InspectionCategory, Severity, TestStatus};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoringWeightsConfig {
    pub weights: HashMap<InspectionCategory, u8>,
}

impl Default for ScoringWeightsConfig {
    fn default() -> Self {
        let mut weights = HashMap::new();
        for cat in InspectionCategory::ALL {
            weights.insert(cat, cat.default_weight());
        }
        Self { weights }
    }
}

impl ScoringWeightsConfig {
    pub fn weight_for(&self, cat: InspectionCategory) -> u8 {
        self.weights.get(&cat).copied().unwrap_or_else(|| cat.default_weight())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CriticalIssue {
    pub source: String,
    pub category: InspectionCategory,
    pub title: String,
    pub detail: String,
    pub severity: Severity,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryScoreBreakdown {
    pub category: InspectionCategory,
    pub configured_weight: u8,
    pub effective_weight_pct: f32,
    pub score: Option<f32>, // None when category is NotApplicable or 0 conclusive tests
    pub status_summary: String,
    pub tested_count: usize,
    pub passed_count: usize,
    pub warning_count: usize,
    pub failed_count: usize,
    pub skipped_count: usize,
    pub not_available_count: usize,
    pub contains_estimates: bool,
    pub explanation: String,
}

/// Complete 8-index scoring snapshot (Section 24).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectionScoreSummary {
    pub overall_health_score: f32,
    pub inspection_completeness_pct: f32,
    pub hardware_health_score: f32,
    pub software_health_score: f32,
    pub physical_condition_score: f32,
    pub battery_health_score: Option<f32>,
    pub thermal_health_score: Option<f32>,
    pub critical_issues: Vec<CriticalIssue>,
    pub categories: Vec<CategoryScoreBreakdown>,
    pub is_provisional: bool,
    pub overall_explanation: String,
    pub completeness_explanation: String,
    pub hardware_explanation: String,
    pub software_explanation: String,
    pub physical_explanation: String,
    pub battery_explanation: String,
    pub thermal_explanation: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReportFormat {
    Pdf,
    Html,
    Json,
    Csv,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerateReportRequest {
    pub format: ReportFormat,
    pub redact_sensitive: bool,
    pub shop_name: Option<String>,
    pub inspector_name: Option<String>,
    pub customer_name: Option<String>,
    pub suggested_price: Option<String>,
    pub summary_notes: Option<String>,
    pub signature_text: Option<String>,
    pub technical_recommendations: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratedReportRecord {
    pub id: String,
    pub session_id: String,
    pub format: ReportFormat,
    pub file_path: String,
    pub redacted_sensitive: bool,
    pub overall_score: f32,
    pub completeness_pct: f32,
    pub generated_at: DateTime<Utc>,
}

/// Helper summarizing counts by TestStatus for report sections.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusTally {
    pub status: TestStatus,
    pub count: usize,
}
