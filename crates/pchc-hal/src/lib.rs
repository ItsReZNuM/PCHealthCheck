//! Platform-agnostic Hardware Abstraction Layer (HAL) traits.
//!
//! Windows implementations reside in `pchc-platform-windows`.
//! A future Bootable Edition will implement these traits in `pchc-platform-linux`.

use async_trait::async_trait;
use pchc_core::SystemInventory;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum HalError {
    #[error("platform query failed: {0}")]
    QueryFailed(String),

    #[error("permission denied: {0}")]
    PermissionDenied(String),

    #[error("not supported on current platform: {0}")]
    NotSupported(String),
}

/// Abstract hardware discovery interface implemented per target OS.
#[async_trait]
pub trait HardwareDiscoveryHal: Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn is_bootable_environment(&self) -> bool;
    async fn discover_system(&self) -> Result<SystemInventory, HalError>;
}
