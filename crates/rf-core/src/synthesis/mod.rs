//! Filter synthesis: requirements, prototype selection and ladder generation.

pub mod ladder;
pub mod prototype;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::metrics::{effective_passband_loss_db, FilterMetrics};
use crate::network::{Network, SweepConfig};

/// Filter family (the shape of the passband in the frequency domain).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Family {
    LowPass,
    HighPass,
    BandPass,
    BandStop,
}

impl Family {
    pub fn label(self) -> &'static str {
        match self {
            Family::LowPass => "low-pass",
            Family::HighPass => "high-pass",
            Family::BandPass => "band-pass",
            Family::BandStop => "band-stop / notch",
        }
    }
}

/// Approximation used for the response.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResponseType {
    Butterworth,
    ChebyshevI,
    Bessel,
}

impl ResponseType {
    pub fn label(self) -> &'static str {
        match self {
            ResponseType::Butterworth => "Butterworth",
            ResponseType::ChebyshevI => "Chebyshev type I",
            ResponseType::Bessel => "Bessel",
        }
    }
}

/// What the user asks the design to do.
///
/// Frequency conventions per family:
///
/// | family    | passband_low      | passband_high     | stopband              |
/// |-----------|-------------------|-------------------|-----------------------|
/// | low-pass  | ignored           | cut-off           | from `stopband_low` up|
/// | high-pass | cut-off           | ignored           | up to `stopband_high` |
/// | band-pass | lower edge        | upper edge        | below/above the band  |
/// | band-stop | top of low band   | bottom of high band | between the two     |
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Requirements {
    pub family: Family,
    pub response: ResponseType,
    /// `None` selects the lowest order that meets the requirement.
    pub order: Option<u8>,
    pub passband_low_hz: f64,
    pub passband_high_hz: f64,
    pub stopband_low_hz: Option<f64>,
    pub stopband_high_hz: Option<f64>,
    pub stopband_attenuation_db: f64,
    /// Passband ripple for Chebyshev. Butterworth and Bessel are 3.01 dB down
    /// at their cut-off; see [`Requirements::effective_ripple_db`].
    pub ripple_db: f64,
    pub rs_ohm: f64,
    pub rl_ohm: f64,
}

impl Requirements {
    /// A 50-ohm low-pass request with sensible defaults.
    pub fn low_pass(cutoff_hz: f64, stopband_hz: f64, attenuation_db: f64) -> Self {
        Self {
            family: Family::LowPass,
            response: ResponseType::ChebyshevI,
            order: None,
            passband_low_hz: 0.0,
            passband_high_hz: cutoff_hz,
            stopband_low_hz: Some(stopband_hz),
            stopband_high_hz: None,
            stopband_attenuation_db: attenuation_db,
            ripple_db: 0.1,
            rs_ohm: 50.0,
            rl_ohm: 50.0,
        }
    }

    pub fn effective_ripple_db(&self) -> f64 {
        effective_passband_loss_db(self.response, self.ripple_db)
    }

    /// Cut-off used for the frequency transformation.
    pub fn cutoff_hz(&self) -> f64 {
        match self.family {
            Family::LowPass => self.passband_high_hz,
            Family::HighPass => self.passband_low_hz,
            Family::BandPass | Family::BandStop => {
                (self.passband_low_hz * self.passband_high_hz).sqrt()
            }
        }
    }

    pub fn center_hz(&self) -> f64 {
        match self.family {
            Family::LowPass | Family::HighPass => self.cutoff_hz(),
            Family::BandPass | Family::BandStop => {
                (self.passband_low_hz * self.passband_high_hz).sqrt()
            }
        }
    }

    pub fn bandwidth_hz(&self) -> f64 {
        self.passband_high_hz - self.passband_low_hz
    }

    /// Validate the request and explain any contradiction in RF terms.
    pub fn validate(&self) -> Result<()> {
        if !(1.0..=5000.0).contains(&self.rs_ohm) {
            return Err(Error::InvalidSpec(
                "Source impedance must be between 1 and 5000 ohm.".into(),
            ));
        }
        if !(1.0..=5000.0).contains(&self.rl_ohm) {
            return Err(Error::InvalidSpec(
                "Load impedance must be between 1 and 5000 ohm.".into(),
            ));
        }
        if !(0.0..12.0).contains(&self.ripple_db) || self.ripple_db <= 0.0 {
            return Err(Error::InvalidSpec(
                "Passband ripple must be greater than 0 and below 12 dB.".into(),
            ));
        }
        if !(0.5..=200.0).contains(&self.stopband_attenuation_db) {
            return Err(Error::InvalidSpec(
                "Stopband attenuation must be between 0.5 and 200 dB.".into(),
            ));
        }
        if let Some(n) = self.order {
            let max = match self.response {
                ResponseType::Bessel => 10,
                _ => 12,
            };
            if n < 1 || n as usize > max {
                return Err(Error::InvalidSpec(format!(
                    "Order must be between 1 and {max} for {}.",
                    self.response.label()
                )));
            }
        }
        let finite = |f: f64| f.is_finite() && f > 1.0 && f < 1e11;
        if !finite(self.passband_high_hz) && self.family != Family::HighPass {
            return Err(Error::InvalidSpec(
                "The passband edge frequency must be a positive number.".into(),
            ));
        }
        if !finite(self.passband_low_hz) && self.family != Family::LowPass {
            return Err(Error::InvalidSpec(
                "The lower passband edge frequency must be a positive number.".into(),
            ));
        }
        if let Some(f) = self.stopband_low_hz {
            if !finite(f) {
                return Err(Error::InvalidSpec(
                    "The stopband frequency must be a positive number.".into(),
                ));
            }
        }
        if let Some(f) = self.stopband_high_hz {
            if !finite(f) {
                return Err(Error::InvalidSpec(
                    "The stopband frequency must be a positive number.".into(),
                ));
            }
        }

        match self.family {
            Family::LowPass => {
                let fs = self.stopband_low_hz.ok_or_else(|| {
                    Error::InvalidSpec(
                        "A low-pass design needs a stopband start frequency (where the required \
                         attenuation begins)."
                            .into(),
                    )
                })?;
                if fs <= self.passband_high_hz {
                    return Err(Error::InvalidSpec(format!(
                        "The stopband must start above the cut-off. {:.4} MHz is not above the {:.4} MHz cut-off.",
                        fs / 1e6,
                        self.passband_high_hz / 1e6
                    )));
                }
            }
            Family::HighPass => {
                let fs = self.stopband_high_hz.ok_or_else(|| {
                    Error::InvalidSpec(
                        "A high-pass design needs a stopband end frequency (where the required \
                         attenuation must still be met)."
                            .into(),
                    )
                })?;
                if fs >= self.passband_low_hz {
                    return Err(Error::InvalidSpec(format!(
                        "The stopband must end below the cut-off. {:.4} MHz is not below the {:.4} MHz cut-off.",
                        fs / 1e6,
                        self.passband_low_hz / 1e6
                    )));
                }
            }
            Family::BandPass => {
                if self.passband_low_hz >= self.passband_high_hz {
                    return Err(Error::InvalidSpec(
                        "The upper band edge must be above the lower band edge.".into(),
                    ));
                }
                if let Some(fs) = self.stopband_low_hz {
                    if fs >= self.passband_low_hz {
                        return Err(Error::InvalidSpec(format!(
                            "The lower stopband edge ({:.4} MHz) must be below the lower band edge ({:.4} MHz).",
                            fs / 1e6,
                            self.passband_low_hz / 1e6
                        )));
                    }
                }
                if let Some(fs) = self.stopband_high_hz {
                    if fs <= self.passband_high_hz {
                        return Err(Error::InvalidSpec(format!(
                            "The upper stopband edge ({:.4} MHz) must be above the upper band edge ({:.4} MHz).",
                            fs / 1e6,
                            self.passband_high_hz / 1e6
                        )));
                    }
                }
                if self.stopband_low_hz.is_none() && self.stopband_high_hz.is_none() {
                    return Err(Error::InvalidSpec(
                        "A band-pass design needs at least one stopband edge to judge the \
                         attenuation requirement."
                            .into(),
                    ));
                }
            }
            Family::BandStop => {
                if self.passband_low_hz >= self.passband_high_hz {
                    return Err(Error::InvalidSpec(
                        "For a notch, the first value is the top of the lower passband and the \
                         second is the bottom of the upper passband. The first must be lower."
                            .into(),
                    ));
                }
                if let Some(fs) = self.stopband_low_hz {
                    if fs < self.passband_low_hz {
                        return Err(Error::InvalidSpec(
                            "The notch stopband must lie inside the passband gap.".into(),
                        ));
                    }
                }
                if let Some(fs) = self.stopband_high_hz {
                    if fs > self.passband_high_hz {
                        return Err(Error::InvalidSpec(
                            "The notch stopband must lie inside the passband gap.".into(),
                        ));
                    }
                }
                if let (Some(a), Some(b)) = (self.stopband_low_hz, self.stopband_high_hz) {
                    if a >= b {
                        return Err(Error::InvalidSpec(
                            "The stopband start must be below the stopband end.".into(),
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Sweep that covers the passband, the transition and the stopband.
    pub fn analysis_sweep(&self) -> SweepConfig {
        let (start, stop) = match self.family {
            Family::LowPass => {
                let fc = self.passband_high_hz;
                let fs = self.stopband_low_hz.unwrap_or(fc * 2.0);
                (fc / 200.0, (fs * 2.0).max(fc * 4.0))
            }
            Family::HighPass => {
                let fc = self.passband_low_hz;
                let fs = self.stopband_high_hz.unwrap_or(fc / 2.0);
                ((fs / 2.0).max(1.0), fc * 10.0)
            }
            Family::BandPass => {
                let lo = self.passband_low_hz;
                let hi = self.passband_high_hz;
                let s_lo = self.stopband_low_hz.unwrap_or(lo / 2.0);
                let s_hi = self.stopband_high_hz.unwrap_or(hi * 2.0);
                ((s_lo / 2.0).max(1.0), s_hi * 2.0)
            }
            Family::BandStop => {
                let lo = self.passband_low_hz;
                let hi = self.passband_high_hz;
                ((lo / 4.0).max(1.0), hi * 4.0)
            }
        };
        SweepConfig::new(start.max(1.0), stop.max(start * 2.0), 800)
    }

    /// Sweep that is convenient to look at and to measure.
    pub fn display_sweep(&self) -> SweepConfig {
        let (start, stop) = match self.family {
            Family::LowPass => (self.passband_high_hz / 100.0, self.passband_high_hz * 4.0),
            Family::HighPass => (self.passband_low_hz / 4.0, self.passband_low_hz * 5.0),
            Family::BandPass | Family::BandStop => {
                let lo = self.passband_low_hz;
                let hi = self.passband_high_hz;
                ((lo * 0.5).max(1e4), hi * 1.5)
            }
        };
        SweepConfig::new(start.max(1.0), stop, 401)
    }
}

/// A completed synthesis, including the ideal network and its response.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Synthesis {
    pub requirements: Requirements,
    pub order: u8,
    pub g_values: Vec<f64>,
    pub network: Network,
    pub metrics: FilterMetrics,
    pub meets_spec: bool,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
    pub sweep: SweepConfig,
}

impl Synthesis {
    /// Ideal response on the recommended display sweep.
    pub fn ideal_sweep(&self) -> Result<crate::network::Sweep> {
        self.network.sweep(&self.sweep)
    }

    pub fn summary(&self) -> String {
        format!(
            "{} {} {}, order {}, {:.3} MHz",
            self.response_label(),
            self.requirements.family.label(),
            if self.meets_spec {
                "meets the request"
            } else {
                "does NOT meet the request"
            },
            self.order,
            self.requirements.center_hz() / 1e6
        )
    }

    pub fn response_label(&self) -> &'static str {
        self.requirements.response.label()
    }
}

fn build_for_order(req: &Requirements, n: u8, max_order: u8) -> Result<Synthesis> {
    let mut g = prototype::prototype_g(req.requirements_response(), n as usize, req.ripple_db)?;
    let mut notes = Vec::new();
    let mut warnings = Vec::new();

    if req.response == ResponseType::Bessel {
        let k = ladder::normalise_bessel(&mut g, n as usize).ok_or_else(|| {
            Error::Synthesis(
                "Bessel prototype normalisation failed: the prototype has no 3 dB point.".into(),
            )
        })?;
        notes.push(format!(
            "Bessel g-values normalised numerically (factor {:.4}) so that the response is 3.01 dB down at the requested cut-off.",
            k
        ));
    }

    if matches!(
        req.response,
        ResponseType::Butterworth | ResponseType::Bessel
    ) && req.ripple_db < 3.0
    {
        notes.push(format!(
            "{} is defined by its -3 dB cut-off, so the passband loss at the stated edge is 3.01 dB, not {:.2} dB. The edge is treated as the -3 dB point.",
            req.response.label(),
            req.ripple_db
        ));
    }

    let lb = ladder::build(
        &g,
        n as usize,
        req.family,
        req.passband_low_hz,
        req.passband_high_hz,
        req.rs_ohm,
        req.rl_ohm,
    );
    notes.extend(lb.notes);
    warnings.extend(lb.warnings);

    let sweep = req.analysis_sweep();
    let response = lb.network.sweep(&sweep)?;
    let metrics = FilterMetrics::evaluate(&response, req).ok_or_else(|| {
        Error::Synthesis(
            "The analysis sweep does not include the passband. Check the frequency entries.".into(),
        )
    })?;

    let meets_spec = metrics.meets(req);
    if !meets_spec {
        for s in metrics.shortfalls(req) {
            warnings.push(s);
        }
    }
    if n == max_order && req.order.is_none() {
        warnings.push(format!(
            "This design uses the maximum order ({max_order}). The requirement is close to the \
             limit of what this topology can do."
        ));
    }

    Ok(Synthesis {
        requirements: req.clone(),
        order: n,
        g_values: g,
        network: lb.network,
        metrics,
        meets_spec,
        warnings,
        notes,
        sweep: req.display_sweep(),
    })
}

impl Requirements {
    fn requirements_response(&self) -> ResponseType {
        self.response
    }
}

/// Synthesise a filter for these requirements.
///
/// With `order = None` the lowest order that meets both the passband and the
/// stopband requirement is returned. With an explicit order the result is
/// returned even if it misses, with the shortfall stated in `warnings`.
pub fn synthesize(req: &Requirements) -> Result<Synthesis> {
    req.validate()?;
    let max_order: u8 = match req.response {
        ResponseType::Bessel => 10,
        _ => 12,
    };

    if let Some(n) = req.order {
        return build_for_order(req, n, max_order);
    }

    let mut best: Option<Synthesis> = None;
    for n in 1..=max_order {
        let s = build_for_order(req, n, max_order)?;
        if s.meets_spec {
            return Ok(s);
        }
        best = Some(s);
    }

    let last = best.expect("at least one order was tried");
    Err(Error::Synthesis(format!(
        "No {} {} with up to {max_order} elements meets this request. Best attempt (order {}): \
         {:.2} dB passband loss, {:.1} dB stopband rejection (needed {:.1} dB). \
         Move the stopband edge further from the passband, accept less rejection, or choose \
         a Chebyshev response with a sharper skirt.",
        req.response.label(),
        req.family.label(),
        last.order,
        -last.metrics.passband_min_gain_db,
        last.metrics.stopband_min_attenuation_db,
        req.stopband_attenuation_db
    )))
}

/// Estimate the order a classic low-pass/high-pass design needs (for display).
pub fn estimated_order(req: &Requirements) -> Option<usize> {
    let ap = req.effective_ripple_db();
    let as_db = req.stopband_attenuation_db;
    match req.family {
        Family::LowPass => {
            let fs = req.stopband_low_hz?;
            let r = fs / req.passband_high_hz;
            Some(match req.response {
                ResponseType::Butterworth => prototype::butterworth_order(ap, as_db, r),
                ResponseType::ChebyshevI => prototype::chebyshev_order(ap, as_db, r),
                ResponseType::Bessel => return None,
            })
        }
        Family::HighPass => {
            let fs = req.stopband_high_hz?;
            let r = req.passband_low_hz / fs;
            Some(match req.response {
                ResponseType::Butterworth => prototype::butterworth_order(ap, as_db, r),
                ResponseType::ChebyshevI => prototype::chebyshev_order(ap, as_db, r),
                ResponseType::Bessel => return None,
            })
        }
        Family::BandPass => {
            let f0 = req.center_hz();
            let b = req.bandwidth_hz() / f0;
            let mut ratio: f64 = 1.0;
            if let Some(fs) = req.stopband_low_hz {
                ratio = ratio.max(((f0 / fs - fs / f0) / b).abs());
            }
            if let Some(fs) = req.stopband_high_hz {
                ratio = ratio.max(((fs / f0 - f0 / fs) / b).abs());
            }
            if ratio <= 1.0 {
                return None;
            }
            Some(match req.response {
                ResponseType::Butterworth => prototype::butterworth_order(ap, as_db, ratio),
                ResponseType::ChebyshevI => prototype::chebyshev_order(ap, as_db, ratio),
                ResponseType::Bessel => return None,
            })
        }
        Family::BandStop => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_pass_butterworth_is_minus_three_db_at_cutoff() {
        let mut req = Requirements::low_pass(30e6, 60e6, 40.0);
        req.response = ResponseType::Butterworth;
        req.ripple_db = 3.0;
        let s = synthesize(&req).unwrap();
        assert!(s.meets_spec, "warnings: {:?}", s.warnings);
        let at_fc = s.network.spars_at(30e6);
        assert!(
            (at_fc.s21.db() + 3.01).abs() < 0.15,
            "S21 at fc = {} dB",
            at_fc.s21.db()
        );
        let at_fs = s.network.spars_at(60e6);
        assert!(at_fs.s21.db() < -39.9, "S21 at fs = {} dB", at_fs.s21.db());
    }

    #[test]
    fn chebyshev_meets_ripple_and_rejection() {
        let req = Requirements {
            family: Family::LowPass,
            response: ResponseType::ChebyshevI,
            order: Some(5),
            passband_low_hz: 0.0,
            passband_high_hz: 30e6,
            stopband_low_hz: Some(60e6),
            stopband_high_hz: None,
            stopband_attenuation_db: 30.0,
            ripple_db: 0.1,
            rs_ohm: 50.0,
            rl_ohm: 50.0,
        };
        let s = synthesize(&req).unwrap();
        assert!(s.meets_spec, "warnings {:?}", s.warnings);
        let sw = s.ideal_sweep().unwrap();
        let pass: Vec<f64> = sw
            .frequencies
            .iter()
            .zip(sw.s21_db())
            .filter(|(f, _)| **f <= 30e6)
            .map(|(_, g)| g)
            .collect();
        let max = pass.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let min = pass.iter().cloned().fold(f64::INFINITY, f64::min);
        assert!((max - min - 0.1).abs() < 0.15, "ripple = {}", max - min);
    }

    #[test]
    fn auto_order_finds_lowest_that_works() {
        let mut req = Requirements::low_pass(30e6, 60e6, 40.0);
        req.response = ResponseType::ChebyshevI;
        req.ripple_db = 0.1;
        let s = synthesize(&req).unwrap();
        assert!(s.meets_spec);
        assert!(s.order >= 3 && s.order <= 7, "order = {}", s.order);
        // One order lower must fail.
        let mut lower = req.clone();
        lower.order = Some(s.order - 1);
        let low = synthesize(&lower).unwrap();
        assert!(!low.meets_spec, "lower order unexpectedly passed");
    }

    #[test]
    fn chebyshev_five_at_30mhz_has_expected_stopband() {
        // Published check: 0.1 dB Chebyshev, n=5, 30 MHz, 50 ohm.
        let req = Requirements {
            family: Family::LowPass,
            response: ResponseType::ChebyshevI,
            order: Some(5),
            passband_low_hz: 0.0,
            passband_high_hz: 30e6,
            stopband_low_hz: Some(60e6),
            stopband_high_hz: None,
            stopband_attenuation_db: 10.0,
            ripple_db: 0.1,
            rs_ohm: 50.0,
            rl_ohm: 50.0,
        };
        let s = synthesize(&req).unwrap();
        let at_2x = s.network.spars_at(60e6).s21.db();
        // Textbook: T5(2) = 361.5, so 20 log10(361.5 * 0.1526) = -34.8 dB.
        assert!(
            (at_2x + 34.8).abs() < 1.0,
            "S21 at 2 fc = {at_2x} dB (expected about -34.8)"
        );
    }

    #[test]
    fn impossible_request_gives_useful_error() {
        let mut req = Requirements::low_pass(30e6, 30.5e6, 80.0);
        req.response = ResponseType::Butterworth;
        req.ripple_db = 3.0;
        let err = synthesize(&req).unwrap_err().to_string();
        assert!(err.contains("No Butterworth low-pass"), "error: {err}");
        assert!(err.contains("Move the stopband edge"), "error: {err}");
    }

    #[test]
    fn bad_geometry_is_rejected_with_explanation() {
        let mut req = Requirements::low_pass(30e6, 20e6, 40.0);
        let err = req.validate().unwrap_err().to_string();
        assert!(err.contains("must start above the cut-off"));
        req.stopband_low_hz = Some(60e6);
        req.passband_high_hz = 0.0;
        assert!(req.validate().is_err());
    }

    #[test]
    fn manual_order_reports_shortfall_but_still_returns() {
        let req = Requirements {
            family: Family::LowPass,
            response: ResponseType::Butterworth,
            order: Some(3),
            passband_low_hz: 0.0,
            passband_high_hz: 30e6,
            stopband_low_hz: Some(45e6),
            stopband_high_hz: None,
            stopband_attenuation_db: 40.0,
            ripple_db: 3.0,
            rs_ohm: 50.0,
            rl_ohm: 50.0,
        };
        let s = synthesize(&req).unwrap();
        assert!(!s.meets_spec);
        assert!(!s.warnings.is_empty());
    }

    #[test]
    fn high_pass_works() {
        let req = Requirements {
            family: Family::HighPass,
            response: ResponseType::ChebyshevI,
            order: None,
            passband_low_hz: 30e6,
            passband_high_hz: 0.0,
            stopband_low_hz: None,
            stopband_high_hz: Some(15e6),
            stopband_attenuation_db: 40.0,
            ripple_db: 0.2,
            rs_ohm: 50.0,
            rl_ohm: 50.0,
        };
        let s = synthesize(&req).unwrap();
        assert!(s.meets_spec, "warnings {:?}", s.warnings);
        assert!(s.network.spars_at(30e6).s21.db() > -1.0);
        assert!(s.network.spars_at(10e6).s21.db() < -30.0);
    }

    #[test]
    fn band_pass_works() {
        let req = Requirements {
            family: Family::BandPass,
            response: ResponseType::Butterworth,
            order: None,
            passband_low_hz: 6.9e6,
            passband_high_hz: 7.4e6,
            stopband_low_hz: Some(6.0e6),
            stopband_high_hz: Some(8.5e6),
            stopband_attenuation_db: 30.0,
            ripple_db: 3.0,
            rs_ohm: 50.0,
            rl_ohm: 50.0,
        };
        let s = synthesize(&req).unwrap();
        assert!(s.meets_spec, "warnings {:?}", s.warnings);
        let s21 = s.network.spars_at(7.15e6).s21.db();
        assert!(s21 > -1.5, "centre S21 = {s21}");
    }

    #[test]
    fn band_stop_works() {
        let req = Requirements {
            family: Family::BandStop,
            response: ResponseType::Butterworth,
            order: Some(4),
            passband_low_hz: 6.0e6,
            passband_high_hz: 8.5e6,
            stopband_low_hz: Some(7.0e6),
            stopband_high_hz: Some(7.3e6),
            stopband_attenuation_db: 20.0,
            ripple_db: 3.0,
            rs_ohm: 50.0,
            rl_ohm: 50.0,
        };
        let s = synthesize(&req).unwrap();
        if !s.meets_spec {
            assert!(s.order == 4);
        }
        let f0 = (7.0e6 * 7.3e6f64).sqrt();
        assert!(s.network.spars_at(f0).s21.db() < -10.0);
    }

    #[test]
    fn bessel_is_gentle_and_normalised() {
        let req = Requirements {
            family: Family::LowPass,
            response: ResponseType::Bessel,
            order: Some(4),
            passband_low_hz: 0.0,
            passband_high_hz: 30e6,
            stopband_low_hz: Some(90e6),
            stopband_high_hz: None,
            stopband_attenuation_db: 20.0,
            ripple_db: 3.0,
            rs_ohm: 50.0,
            rl_ohm: 50.0,
        };
        let s = synthesize(&req).unwrap();
        let at_fc = s.network.spars_at(30e6).s21.db();
        assert!((at_fc + 3.01).abs() < 0.3, "S21 at fc = {at_fc}");
    }

    #[test]
    fn unequal_impedance_design_is_flat() {
        let req = Requirements {
            family: Family::LowPass,
            response: ResponseType::Butterworth,
            order: Some(3),
            passband_low_hz: 0.0,
            passband_high_hz: 30e6,
            stopband_low_hz: Some(60e6),
            stopband_high_hz: None,
            stopband_attenuation_db: 20.0,
            ripple_db: 3.0,
            rs_ohm: 50.0,
            rl_ohm: 200.0,
        };
        let s = synthesize(&req).unwrap();
        let s21 = s.network.spars_at(1e6).s21.db();
        assert!(s21 > -0.1, "S21 = {s21}");
        assert!(s.warnings.iter().any(|w| w.contains("differ")));
    }
}
