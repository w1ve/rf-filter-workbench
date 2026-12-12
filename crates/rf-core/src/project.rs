//! Versioned project file format.
//!
//! A project is a single JSON document so that it stays portable between
//! Windows, macOS and Linux and can be read with any text editor. Measurements
//! are stored inside it; the file is self-contained and needs no database.

use serde::{Deserialize, Serialize};

use crate::coax::CoaxDesign;
use crate::error::{Error, Result};
use crate::network::Sweep;
use crate::power::{PowerConditions, PowerReport};
use crate::realize::{RealizeOptions, RealizedDesign};
use crate::synthesis::{Requirements, Synthesis};

/// Current project schema version.
pub const SCHEMA_VERSION: u32 = 2;

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Which instrument (or file) produced a measurement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MeasurementSource {
    Device,
    Imported,
    Mock,
}

impl MeasurementSource {
    pub fn label(self) -> &'static str {
        match self {
            MeasurementSource::Device => "NanoVNA",
            MeasurementSource::Imported => "imported file",
            MeasurementSource::Mock => "mock instrument",
        }
    }
}

/// Identity of the instrument that took the data.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeviceSummary {
    pub model: String,
    pub firmware: String,
    pub profile: String,
    pub serial: Option<String>,
}

/// What was known about calibration when the data was taken.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CalibrationInfo {
    /// Short status for display: "calibrated", "not calibrated", "unknown".
    pub status: String,
    /// Standards that were collected (SOLT terms as reported by the device).
    pub collected: Vec<String>,
    pub saved_slot: Option<u32>,
    /// Free text about the calibration plane and setup.
    pub note: String,
}

impl CalibrationInfo {
    pub fn unknown() -> Self {
        Self {
            status: "unknown".into(),
            collected: Vec::new(),
            saved_slot: None,
            note:
                "The instrument did not report a calibration state. Treat the data as uncalibrated."
                    .into(),
        }
    }
}

/// One stored measurement.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MeasurementRecord {
    pub id: String,
    pub label: String,
    pub taken_unix: u64,
    pub source: MeasurementSource,
    pub device: Option<DeviceSummary>,
    pub reference_ohm: f64,
    pub calibration: CalibrationInfo,
    pub sweep: Sweep,
    pub notes: String,
}

impl Default for MeasurementRecord {
    fn default() -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            taken_unix: now_unix(),
            source: MeasurementSource::Imported,
            device: None,
            reference_ohm: 50.0,
            calibration: CalibrationInfo::unknown(),
            sweep: empty_sweep(),
            notes: String::new(),
        }
    }
}

pub fn empty_sweep() -> Sweep {
    Sweep {
        start_hz: 0.0,
        stop_hz: 0.0,
        points: 0,
        frequencies: Vec::new(),
        s11: Vec::new(),
        s21: Vec::new(),
        s12: Vec::new(),
        s22: Vec::new(),
        zin: Vec::new(),
        zout: Vec::new(),
        group_delay_s: Vec::new(),
    }
}

/// A design or tuning step kept for the history.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Revision {
    pub id: String,
    pub label: String,
    pub created_unix: u64,
    pub note: String,
    pub requirements: Option<Requirements>,
    pub order: Option<u8>,
    pub component_changes: Vec<String>,
    pub measurement_id: Option<String>,
}

/// Settings that belong to the project rather than the application.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectSettings {
    pub realize: RealizeOptions,
    /// Designator of the air-core geometry used, if any.
    pub air_core_coil_mm: Option<(f64, f64, f64)>,
    /// Core ids referenced by this project.
    pub core_ids: Vec<String>,
}

/// The complete project document.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub notes: String,
    pub created_unix: u64,
    pub modified_unix: u64,
    pub requirements: Option<Requirements>,
    pub synthesis: Option<Synthesis>,
    pub realized: Option<RealizedDesign>,
    /// Coaxial stub design, when the project uses one instead of a ladder.
    pub coax: Option<CoaxDesign>,
    pub power_conditions: Option<PowerConditions>,
    pub power_report: Option<PowerReport>,
    pub measurements: Vec<MeasurementRecord>,
    pub revisions: Vec<Revision>,
    pub settings: ProjectSettings,
}

impl Default for Project {
    fn default() -> Self {
        let now = now_unix();
        Self {
            schema_version: SCHEMA_VERSION,
            id: format!("prj-{now}"),
            name: "Untitled filter".into(),
            notes: String::new(),
            created_unix: now,
            modified_unix: now,
            requirements: None,
            synthesis: None,
            realized: None,
            coax: None,
            power_conditions: None,
            power_report: None,
            measurements: Vec::new(),
            revisions: Vec::new(),
            settings: ProjectSettings::default(),
        }
    }
}

impl Project {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn touch(&mut self) {
        self.modified_unix = now_unix();
    }

    /// Serialise to pretty JSON.
    pub fn to_json(&self) -> Result<String> {
        let mut p = self.clone();
        p.schema_version = SCHEMA_VERSION;
        Ok(serde_json::to_string_pretty(&p)?)
    }

    /// Parse a project, migrating older schema versions.
    pub fn from_json(text: &str) -> Result<Self> {
        let mut value: serde_json::Value = serde_json::from_str(text)
            .map_err(|e| Error::Parse(format!("This file is not valid JSON: {e}")))?;
        let version = value
            .get("schema_version")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        if version > SCHEMA_VERSION {
            return Err(Error::Parse(format!(
                "This project was written by a newer version of RF Filter Workbench (schema {version}, \
                 this build understands up to {SCHEMA_VERSION}). Update the application."
            )));
        }
        migrate(&mut value, version)?;
        let mut p: Project = serde_json::from_value(value)
            .map_err(|e| Error::Parse(format!("Project data is incomplete: {e}")))?;
        p.schema_version = SCHEMA_VERSION;
        if p.id.is_empty() {
            p.id = format!("prj-{}", p.created_unix);
        }
        Ok(p)
    }

    /// Add a measurement and return its id.
    pub fn add_measurement(&mut self, mut m: MeasurementRecord) -> String {
        if m.id.is_empty() {
            m.id = format!("meas-{}", now_unix());
        }
        let id = m.id.clone();
        self.measurements.push(m);
        self.touch();
        id
    }

    pub fn measurement(&self, id: &str) -> Option<&MeasurementRecord> {
        self.measurements.iter().find(|m| m.id == id)
    }

    /// A short line for project lists.
    pub fn summary(&self) -> String {
        match (&self.requirements, &self.synthesis) {
            (Some(r), Some(s)) => format!(
                "{} {}, order {}, {:.3} MHz",
                r.response.label(),
                r.family.label(),
                s.order,
                r.center_hz() / 1e6
            ),
            _ => "no design yet".to_string(),
        }
    }
}

fn migrate(value: &mut serde_json::Value, from: u32) -> Result<()> {
    let mut v = from;
    if v == 0 {
        if let Some(obj) = value.as_object_mut() {
            obj.insert("schema_version".into(), serde_json::json!(1));
        }
        v = 1;
    }
    if v == 1 {
        // Schema 2 adds an optional coax design. Old files need no change.
        v = 2;
    }
    if v != SCHEMA_VERSION {
        return Err(Error::Parse(format!(
            "No migration path from schema {v} to {SCHEMA_VERSION}."
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthesis::{synthesize, Family, Requirements, ResponseType};

    fn sample_project() -> Project {
        let req = Requirements {
            family: Family::LowPass,
            response: ResponseType::ChebyshevI,
            order: Some(5),
            passband_low_hz: 0.0,
            passband_high_hz: 30e6,
            stopband_low_hz: Some(45e6),
            stopband_high_hz: None,
            stopband_attenuation_db: 40.0,
            ripple_db: 0.2,
            rs_ohm: 50.0,
            rl_ohm: 50.0,
        };
        let synth = synthesize(&req).unwrap();
        let realized = crate::realize::realize(&synth, &Default::default()).unwrap();
        let mut p = Project::new("Test");
        p.requirements = Some(req);
        p.synthesis = Some(synth);
        p.realized = Some(realized);
        p
    }

    #[test]
    fn round_trip_is_lossless() {
        let p = sample_project();
        let text = p.to_json().unwrap();
        let q = Project::from_json(&text).unwrap();
        assert_eq!(q.name, p.name);
        assert_eq!(q.schema_version, SCHEMA_VERSION);
        assert_eq!(
            q.realized.unwrap().network.branches.len(),
            p.realized.unwrap().network.branches.len()
        );
    }

    #[test]
    fn old_file_without_schema_version_is_migrated() {
        let text = r#"{"name":"Old","notes":"x","measurements":[],"revisions":[]}"#;
        let p = Project::from_json(text).unwrap();
        assert_eq!(p.schema_version, SCHEMA_VERSION);
        assert_eq!(p.name, "Old");
    }

    #[test]
    fn schema_one_file_migrates_to_two() {
        let text = r#"{"schema_version":1,"name":"One","requirements":null}"#;
        let p = Project::from_json(text).unwrap();
        assert_eq!(p.schema_version, SCHEMA_VERSION);
        assert!(p.coax.is_none());
    }

    #[test]
    fn newer_schema_is_refused() {
        let text = r#"{"schema_version": 99, "name": "Future"}"#;
        let e = Project::from_json(text).unwrap_err().to_string();
        assert!(e.contains("newer version"), "{e}");
    }

    #[test]
    fn corrupt_json_is_reported_clearly() {
        let e = Project::from_json("{not json").unwrap_err().to_string();
        assert!(e.contains("not valid JSON"));
    }

    #[test]
    fn coax_design_round_trips_and_is_optional() {
        use crate::coax::{self, CoaxFamily, CoaxRequest, StubTermination};
        use crate::network::SweepConfig;
        let b = crate::bands::find("20m").unwrap();
        let req = CoaxRequest {
            family: CoaxFamily::BandPass,
            cable_id: "belden-8267".into(),
            band_id: "20m".into(),
            passband_low_hz: b.low_hz,
            passband_high_hz: b.high_hz,
            stopband_low_hz: b.low_hz * 0.95,
            stopband_high_hz: b.high_hz * 1.05,
            passband_loss_db: 1.0,
            stopband_attenuation_db: 15.0,
            stub_count: 0,
            stub_termination: StubTermination::Open,
            stub_spacing_m: 0.0,
            through_length_m: 0.05,
            system_z0_ohm: 50.0,
            sweep: SweepConfig::new(1e6, 30e6, 401),
        };
        let design = coax::design(&req).unwrap();
        let mut p = Project::new("Coax");
        p.coax = Some(design);
        let text = p.to_json().unwrap();
        let q = Project::from_json(&text).unwrap();
        assert_eq!(q.coax.unwrap().filter.stubs.len(), 2);
        let old = Project::from_json(r#"{"name":"Old"}"#).unwrap();
        assert!(old.coax.is_none());
    }

    #[test]
    fn measurement_ids_are_unique_and_found() {
        let mut p = Project::new("x");
        let m = MeasurementRecord {
            sweep: empty_sweep(),
            ..MeasurementRecord::default()
        };
        let id = p.add_measurement(m);
        assert!(p.measurement(&id).is_some());
    }
}
