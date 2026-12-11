//! NanoVNA device layer.
//!
//! Structure:
//!
//! * [`transport`] – byte transport (serial, scripted test transport, none)
//! * [`legacy`] – text/shell protocol used by NanoVNA-H, -H4, -F and -F V2
//! * [`v2`] – binary register/FIFO protocol used by NanoVNA V2 / SAA-2 / LiteVNA
//! * [`mock`] – synthetic instrument that needs no hardware
//! * [`discovery`] – serial port enumeration and VID/PID hints
//!
//! Every adapter reports what it *knows*: a model that is not identified gets a
//! conservative point limit, and parameters the hardware cannot measure are
//! reported as unavailable instead of being filled with invented data.
//!
//! Protocol evidence and tested combinations live in
//! `docs/nanovna-compatibility.md`.

pub mod discovery;
pub mod error;
pub mod legacy;
pub mod mock;
pub mod transport;
pub mod v2;

use serde::{Deserialize, Serialize};

pub use error::{DeviceError, Result};
pub use transport::{ScriptedTransport, Transport};

/// Which protocol family to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProtocolChoice {
    /// Probe the instrument (default).
    Auto,
    /// NanoVNA-H / -H4 / -F text protocol.
    Legacy,
    /// NanoVNA V2 / SAA-2 / LiteVNA binary protocol.
    V2,
    /// Synthetic instrument for development and demonstrations.
    Mock,
}

impl ProtocolChoice {
    pub fn label(self) -> &'static str {
        match self {
            ProtocolChoice::Auto => "auto-detect",
            ProtocolChoice::Legacy => "NanoVNA text (H/H4/F)",
            ProtocolChoice::V2 => "NanoVNA V2 binary",
            ProtocolChoice::Mock => "mock instrument",
        }
    }
}

/// What a connected instrument can actually do.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Capabilities {
    pub s11: bool,
    pub s21: bool,
    /// No NanoVNA model measures S12/S22 with one source; reverse parameters
    /// need the device under test to be physically turned around.
    pub s12: bool,
    pub s22: bool,
    pub reverse_requires_swap: bool,
    /// Can the host start and finish a calibration over the link?
    pub host_calibration: bool,
    /// Can the host read the calibration state?
    pub readable_cal_status: bool,
    pub min_points: usize,
    pub max_points: usize,
    pub max_freq_hz: f64,
    /// Can the instrument return raw (uncalibrated) samples?
    pub raw_samples: bool,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self {
            s11: true,
            s21: true,
            s12: false,
            s22: false,
            reverse_requires_swap: true,
            host_calibration: false,
            readable_cal_status: false,
            min_points: 11,
            max_points: 101,
            max_freq_hz: 900e6,
            raw_samples: false,
        }
    }
}

/// Identification result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub model: String,
    pub firmware: String,
    pub profile: String,
    pub serial: Option<String>,
    pub capabilities: Capabilities,
    /// True only for a combination that has been tested on hardware. Nothing in
    /// this build is hardware-verified yet; see docs/nanovna-compatibility.md.
    pub hardware_verified: bool,
    pub notes: Vec<String>,
}

/// One calibration state report from the instrument.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CalibrationStatus {
    /// "calibrated", "not calibrated", "partial" or "not accessible".
    pub status: String,
    pub standards: Vec<String>,
    /// True only when the instrument says correction is being applied.
    pub applied: bool,
    pub detail: String,
}

impl CalibrationStatus {
    pub fn not_accessible(reason: impl Into<String>) -> Self {
        Self {
            status: "not accessible".into(),
            standards: Vec::new(),
            applied: false,
            detail: reason.into(),
        }
    }

    pub fn is_calibrated(&self) -> bool {
        self.applied && self.status.eq_ignore_ascii_case("calibrated")
    }
}

/// A complete sweep from the instrument.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Acquisition {
    pub frequencies: Vec<f64>,
    pub s11: Vec<rf_core::cx::Cx>,
    pub s21: Vec<rf_core::cx::Cx>,
    pub calibrated: bool,
    pub calibration_note: String,
    pub notes: Vec<String>,
}

impl Acquisition {
    pub fn to_sweep(&self, reference_ohm: f64) -> rf_core::network::Sweep {
        let mut sw = rf_core::project::empty_sweep();
        sw.points = self.frequencies.len();
        sw.start_hz = self.frequencies.first().copied().unwrap_or(0.0);
        sw.stop_hz = self.frequencies.last().copied().unwrap_or(0.0);
        sw.frequencies = self.frequencies.clone();
        sw.s11 = self.s11.clone();
        sw.s21 = self.s21.clone();
        sw.s12 = self.s21.clone();
        sw.s22 = self.s11.clone();
        sw.zin = self
            .s11
            .iter()
            .map(|g| {
                let z0 = rf_core::cx::Cx::new(reference_ohm, 0.0);
                z0 * (rf_core::cx::Cx::ONE + *g) * (rf_core::cx::Cx::ONE - *g).recip()
            })
            .collect();
        sw.zout = vec![rf_core::cx::Cx::ZERO; self.frequencies.len()];
        sw.group_delay_s = rf_core::network::group_delay(&sw.frequencies, &sw.s21);
        sw
    }
}

/// A calibration standard the host can collect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CalStandard {
    Open,
    Short,
    Load,
    Thru,
    Isolation,
}

impl CalStandard {
    pub fn command(self) -> &'static str {
        match self {
            CalStandard::Open => "open",
            CalStandard::Short => "short",
            CalStandard::Load => "load",
            CalStandard::Thru => "thru",
            CalStandard::Isolation => "isoln",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CalStandard::Open => "OPEN",
            CalStandard::Short => "SHORT",
            CalStandard::Load => "LOAD",
            CalStandard::Thru => "THRU",
            CalStandard::Isolation => "ISOLATION",
        }
    }
}

/// The device abstraction every adapter implements.
pub trait NanoVnaDevice: Send {
    fn info(&self) -> &DeviceInfo;
    fn capabilities(&self) -> &Capabilities;
    fn configure_sweep(&mut self, start_hz: f64, stop_hz: f64, points: usize) -> Result<()>;
    fn acquire(&mut self) -> Result<Acquisition>;
    fn calibration_status(&mut self) -> Result<CalibrationStatus>;
    /// Start a host-side calibration collection. Adapters that cannot do this
    /// return an error that explains why.
    fn collect_standard(&mut self, standard: CalStandard) -> Result<()> {
        Err(DeviceError::Unsupported(format!(
            "{}: host-side calibration of the {} standard is not supported by this instrument.",
            self.info().model,
            standard.label()
        )))
    }
    fn finish_calibration(&mut self) -> Result<()> {
        Err(DeviceError::Unsupported(
            "This instrument does not accept a host-computed calibration.".into(),
        ))
    }
    fn save_calibration(&mut self, slot: u32) -> Result<()>;
    fn recall_calibration(&mut self, slot: u32) -> Result<()>;
    fn reset_calibration(&mut self) -> Result<()>;
    /// Adapter name for diagnostics.
    fn describe(&self) -> String;
}

/// Probe an instrument and build the right adapter.
pub fn open(
    mut transport: Box<dyn Transport>,
    choice: ProtocolChoice,
) -> Result<Box<dyn NanoVnaDevice>> {
    match choice {
        ProtocolChoice::Legacy => Ok(Box::new(legacy::LegacyAdapter::new(transport)?)),
        ProtocolChoice::V2 => Ok(Box::new(v2::V2Adapter::new(transport)?)),
        ProtocolChoice::Mock => Ok(Box::new(mock::MockDevice::new(protocol_choice_mock()))),
        ProtocolChoice::Auto => {
            let detected = transport::probe_family(&mut *transport)?;
            match detected {
                transport::Family::V2 => Ok(Box::new(v2::V2Adapter::new(transport)?)),
                transport::Family::Legacy => Ok(Box::new(legacy::LegacyAdapter::new(transport)?)),
                transport::Family::Unknown => Err(DeviceError::Protocol(
                    "The instrument did not answer the identification probe. Choose the protocol \
                     manually: NanoVNA-H/-H4/-F use the text protocol, NanoVNA V2/SAA-2/LiteVNA use \
                     the binary protocol."
                        .into(),
                )),
            }
        }
    }
}

fn protocol_choice_mock() -> mock::MockSpec {
    mock::MockSpec::default()
}

/// dB ratio to linear magnitude.
pub(crate) fn db_to_lin(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}
