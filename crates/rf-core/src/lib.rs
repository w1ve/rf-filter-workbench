//! RF Filter Workbench RF engine.
//!
//! All internal calculations use SI units (Hz, H, F, ohm, s). Conversions for
//! display happen at the UI or report boundary.
//!
//! The engine is deliberately independent of the UI and of any instrument.
//! Layers:
//!
//! * [`cx`] / [`units`] – complex arithmetic and unit helpers
//! * [`twoport`] / [`network`] – ABCD cascade and S-parameter conversion
//! * [`synthesis`] – prototype (g-value) filter synthesis and ladder generation
//! * [`realize`] – standard-value selection and re-optimisation of the ladder
//! * [`metrics`] / [`analysis`] – response metrics, Monte Carlo, sensitivity
//! * [`inductor`] / [`capacitor`] – practical component models
//! * [`coax`] – coaxial stub filters for the HF bands
//! * [`power`] – transmitter power-handling estimates
//! * [`touchstone`] / [`project`] – interchange and persistence
//!
//! Model limits are stated in `docs/rf-model.md`.

pub mod analysis;
pub mod bands;
pub mod capacitor;
pub mod capacitor_catalog;
pub mod coax;
pub mod core_catalog;
pub mod cx;
pub mod error;
pub mod inductor;
pub mod inventory;
pub mod metrics;
pub mod network;
pub mod power;
pub mod project;
pub mod realize;
pub mod standards;
pub mod synthesis;
pub mod touchstone;
pub mod tuning;
pub mod twoport;
pub mod units;

pub use error::{Error, Result};

/// Crate version, reported by diagnostics.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
