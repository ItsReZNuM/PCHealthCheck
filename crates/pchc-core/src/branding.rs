use serde::{Deserialize, Serialize};

/// Centralized product branding configuration so the provisional name can be
/// changed in one place across UI, logs, database records, and reports.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppIdentity {
    pub product_name: String,
    pub short_name: String,
    pub version: String,
    pub is_provisional_name: bool,
    pub edition: String,
}

impl Default for AppIdentity {
    fn default() -> Self {
        Self {
            product_name: "PC Health & Refurb Inspector".to_string(),
            short_name: "PCHC".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            is_provisional_name: true,
            edition: "Windows Desktop Edition (v1)".to_string(),
        }
    }
}
