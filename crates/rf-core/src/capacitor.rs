//! RF capacitor data and models.
//!
//! Nothing here is a catalogue: a part carries its own provenance, and the
//! engine only uses data the user has entered or imported.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

use crate::cx::Cx;
use crate::network::Provenance;

/// Capacitor technology, used for suitability warnings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CapTechnology {
    C0g,
    SilverMica,
    Porcelain,
    RfCeramic,
    Film,
    X7r,
    Unknown,
}

impl CapTechnology {
    pub fn label(self) -> &'static str {
        match self {
            CapTechnology::C0g => "C0G/NP0 ceramic",
            CapTechnology::SilverMica => "silver mica",
            CapTechnology::Porcelain => "porcelain",
            CapTechnology::RfCeramic => "RF ceramic",
            CapTechnology::Film => "film",
            CapTechnology::X7r => "X7R ceramic",
            CapTechnology::Unknown => "unknown",
        }
    }

    /// Is this technology sensible in a tuned RF filter?
    pub fn suitable_for_rf(self) -> bool {
        !matches!(self, CapTechnology::X7r | CapTechnology::Unknown)
    }

    /// Typical voltage de-rating warning threshold.
    pub fn temperature_stable(self) -> bool {
        matches!(
            self,
            CapTechnology::C0g
                | CapTechnology::SilverMica
                | CapTechnology::Porcelain
                | CapTechnology::RfCeramic
        )
    }
}

/// A capacitor the user has in stock or has selected.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapacitorPart {
    pub id: String,
    pub label: String,
    pub value_f: f64,
    pub tolerance_pct: f64,
    pub voltage_v: Option<f64>,
    pub technology: CapTechnology,
    /// Equivalent series resistance at `esr_ref_hz`.
    pub esr_ohm: Option<f64>,
    pub esr_ref_hz: Option<f64>,
    /// Equivalent series inductance in henries.
    pub esl_h: Option<f64>,
    /// Rated RF current, amperes RMS.
    pub irms_a: Option<f64>,
    pub package: Option<String>,
    pub source: Option<String>,
    pub provenance: Provenance,
    pub notes: Option<String>,
}

impl CapacitorPart {
    pub fn new(id: impl Into<String>, value_f: f64, technology: CapTechnology) -> Self {
        Self {
            id: id.into(),
            label: String::new(),
            value_f,
            tolerance_pct: 5.0,
            voltage_v: None,
            technology,
            esr_ohm: None,
            esr_ref_hz: None,
            esl_h: None,
            irms_a: None,
            package: None,
            source: None,
            provenance: Provenance::UserEntered,
            notes: None,
        }
    }

    /// Impedance of the real part, including ESR and ESL.
    pub fn impedance_at(&self, f_hz: f64) -> Cx {
        let w = 2.0 * PI * f_hz.max(1e-6);
        let esr = self.esr_ohm.unwrap_or(0.0);
        let esl = self.esl_h.unwrap_or(0.0);
        Cx::new(esr, w * esl - 1.0 / (w * self.value_f.max(1e-18)))
    }

    /// Warnings about using this part in a 1-432 MHz filter.
    pub fn warnings(&self, f_hz: f64) -> Vec<String> {
        let mut w = Vec::new();
        if !self.technology.suitable_for_rf() {
            w.push(format!(
                "{} capacitors have a large temperature coefficient, poor tolerance and loss at \
                 RF. Use C0G/NP0, silver mica or a suitable film part in a filter.",
                self.technology.label()
            ));
        }
        if let Some(esl) = self.esl_h {
            let f_srf = 1.0 / (2.0 * PI * (esl * self.value_f).max(1e-30).sqrt());
            if f_hz > 0.5 * f_srf {
                w.push(format!(
                    "{} is within a factor of two of its package self-resonance ({:.1} MHz). \
                     Above that it behaves like an inductor.",
                    self.label,
                    f_srf / 1e6
                ));
            }
        }
        if self.voltage_v.is_none() {
            w.push(
                "No voltage rating recorded for this part. Power analysis cannot check it.".into(),
            );
        }
        if self.provenance == Provenance::Unverified {
            w.push("Part data has no verified source.".into());
        }
        w
    }
}

/// Parallel combination of two values (used by the standard-value chooser).
pub fn parallel(a: f64, b: f64) -> f64 {
    a * b / (a + b)
}

/// Series combination of two values.
pub fn series(a: f64, b: f64) -> f64 {
    a + b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn esr_only_capacitor_is_resistive_at_low_frequency() {
        let mut c = CapacitorPart::new("C1", 100e-12, CapTechnology::C0g);
        c.esr_ohm = Some(0.1);
        let z = c.impedance_at(1e6);
        assert!((z.re - 0.1).abs() < 1e-12);
        assert!(z.im < -1000.0);
    }

    #[test]
    fn esl_makes_the_part_inductive_above_resonance() {
        let mut c = CapacitorPart::new("C1", 100e-12, CapTechnology::C0g);
        c.esl_h = Some(1e-9);
        let f0 = 1.0 / (2.0 * PI * (1e-9f64 * 100e-12).sqrt());
        let z = c.impedance_at(f0 * 3.0);
        assert!(z.im > 0.0, "im = {}", z.im);
    }

    #[test]
    fn x7r_is_flagged() {
        let c = CapacitorPart::new("C1", 100e-9, CapTechnology::X7r);
        assert!(c.warnings(7e6).iter().any(|w| w.contains("X7R")));
    }

    #[test]
    fn combinations() {
        assert!((parallel(100.0, 100.0) - 50.0).abs() < 1e-12);
        assert!((series(100.0, 100.0) - 200.0).abs() < 1e-12);
    }
}
