//! Core domain models, status contracts, branding identity, and error types.
//!
//! This crate has zero OS or UI framework dependencies so all diagnostic,
//! scoring, persistence, and reporting logic remains portable to a future
//! Bootable Edition.

pub mod branding;
pub mod diagnostics;
pub mod error;
pub mod inventory;
pub mod peripherals;
pub mod phase5;
pub mod phase6;
pub mod session;
pub mod status;
pub mod workflow;

pub use branding::AppIdentity;
pub use diagnostics::*;
pub use error::{CoreError, CoreResult};
pub use inventory::*;
pub use peripherals::*;
pub use phase5::*;
pub use phase6::*;
pub use session::*;
pub use status::*;
pub use workflow::*;
