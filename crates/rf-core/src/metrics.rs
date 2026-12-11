//! Response metrics: insertion loss, ripple, return loss, cutoffs, stopband.

use serde::{Deserialize, Serialize};

use crate::network::{interpolate, Sweep};
use crate::synthesis::{Family, Requirements, ResponseType};

/// -3.0103 dB, the half-power point.
pub const HALF_POWER_DB: f64 = -3.010_299_956_6;

/// Measured or simulated performance of a filter against a specification.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FilterMetrics {
    /// Best S21 in the passband (dB, usually just below 0).
    pub passband_max_gain_db: f64,
    /// Worst S21 in the passband (dB).
    pub passband_min_gain_db: f64,
    /// Insertion loss in dB, positive for loss.
    pub insertion_loss_db: f64,
    /// Peak-to-peak passband variation in dB.
    pub passband_ripple_db: f64,
    /// Worst (lowest) return loss in the passband, dB positive.
    pub return_loss_min_db: f64,
    /// Worst VSWR in the passband.
    pub vswr_max: f64,
    /// Minimum attenuation across the specified stopband, dB positive,
    /// measured relative to the passband reference gain.
    pub stopband_min_attenuation_db: f64,
    pub cutoff_low_hz: Option<f64>,
    pub cutoff_high_hz: Option<f64>,
    pub bandwidth_hz: Option<f64>,
    pub center_freq_hz: Option<f64>,
    pub group_delay_s: Option<f64>,
    pub passband_low_hz: f64,
    pub passband_high_hz: f64,
    pub stopband_low_hz: Option<f64>,
    pub stopband_high_hz: Option<f64>,
}

/// Passband and stopband intervals for a design, in Hz.
pub struct Bands {
    pub pass: Vec<(f64, f64)>,
    pub stop: Vec<(f64, f64)>,
}

/// Work out the passband and stopband intervals, clipped to a sweep range.
pub fn bands_for(req: &Requirements, sweep_start: f64, sweep_stop: f64) -> Bands {
    let mut pass = Vec::new();
    let mut stop = Vec::new();
    match req.family {
        Family::LowPass => {
            pass.push((sweep_start, req.passband_high_hz));
            if let Some(fs) = req.stopband_low_hz {
                stop.push((fs, sweep_stop));
            }
        }
        Family::HighPass => {
            pass.push((req.passband_low_hz, sweep_stop));
            if let Some(fs) = req.stopband_high_hz {
                stop.push((sweep_start, fs));
            }
        }
        Family::BandPass => {
            pass.push((req.passband_low_hz, req.passband_high_hz));
            if let Some(fs) = req.stopband_low_hz {
                stop.push((sweep_start, fs));
            }
            if let Some(fs) = req.stopband_high_hz {
                stop.push((fs, sweep_stop));
            }
        }
        Family::BandStop => {
            pass.push((sweep_start, req.passband_low_hz));
            pass.push((req.passband_high_hz, sweep_stop));
            let lo = req.stopband_low_hz.unwrap_or(req.passband_low_hz);
            let hi = req.stopband_high_hz.unwrap_or(req.passband_high_hz);
            stop.push((lo, hi));
        }
    }
    Bands { pass, stop }
}

fn in_any(f: f64, intervals: &[(f64, f64)]) -> bool {
    intervals.iter().any(|&(a, b)| f >= a && f <= b)
}

/// Effective passband loss a response family can achieve at its own cutoff.
///
/// Butterworth and Bessel are defined by their -3 dB cutoff, so a passband
/// requirement must allow 3.01 dB at the band edge.
pub fn effective_passband_loss_db(response: ResponseType, requested_ripple_db: f64) -> f64 {
    match response {
        ResponseType::ChebyshevI => requested_ripple_db,
        ResponseType::Butterworth | ResponseType::Bessel => 3.0103,
    }
}

impl FilterMetrics {
    /// Evaluate a sweep against a requirement set.
    ///
    /// Returns `None` when the sweep does not contain any passband sample: a
    /// metric must never be invented from an empty set.
    pub fn evaluate(sweep: &Sweep, req: &Requirements) -> Option<Self> {
        if sweep.is_empty() {
            return None;
        }
        let bands = bands_for(req, sweep.start_hz, sweep.stop_hz);
        let s21_db = sweep.s21_db();
        let mut pass_idx = Vec::new();
        let mut stop_idx = Vec::new();
        for (i, &f) in sweep.frequencies.iter().enumerate() {
            if in_any(f, &bands.pass) {
                pass_idx.push(i);
            }
            if in_any(f, &bands.stop) {
                stop_idx.push(i);
            }
        }
        if pass_idx.is_empty() {
            return None;
        }
        let max_gain = pass_idx
            .iter()
            .map(|&i| s21_db[i])
            .fold(f64::NEG_INFINITY, f64::max);
        let min_gain = pass_idx
            .iter()
            .map(|&i| s21_db[i])
            .fold(f64::INFINITY, f64::min);
        let rl_min = pass_idx
            .iter()
            .map(|&i| crate::units::return_loss_db(sweep.s11[i].mag()))
            .fold(f64::INFINITY, f64::min);
        let vswr_max = pass_idx
            .iter()
            .map(|&i| crate::units::vswr_from_gamma(sweep.s11[i].mag()))
            .fold(0.0f64, f64::max);

        let stop_atten = if stop_idx.is_empty() {
            0.0
        } else {
            stop_idx
                .iter()
                .map(|&i| max_gain - s21_db[i])
                .fold(f64::INFINITY, f64::min)
        };

        // Cutoffs relative to the passband reference.
        let curves: Vec<f64> = s21_db.iter().map(|g| g - max_gain).collect();
        let crossings = crossings_at(&sweep.frequencies, &curves, HALF_POWER_DB);
        let (cutoff_low, cutoff_high) = match req.family {
            Family::LowPass => (None, crossings.last().copied()),
            Family::HighPass => (crossings.first().copied(), None),
            Family::BandPass | Family::BandStop => (
                crossings.iter().copied().reduce(f64::min),
                crossings.iter().copied().reduce(f64::max),
            ),
        };

        let bandwidth = match (cutoff_low, cutoff_high) {
            (Some(lo), Some(hi)) if hi > lo => Some(hi - lo),
            _ => None,
        };
        let center = match (cutoff_low, cutoff_high) {
            (Some(lo), Some(hi)) if hi > lo => Some((lo * hi).sqrt()),
            _ => None,
        };
        let gd = if let Some(c) = center {
            interpolate(&sweep.frequencies, &sweep.group_delay_s, c)
        } else {
            let mid = sweep.frequencies[sweep.frequencies.len() / 2];
            interpolate(&sweep.frequencies, &sweep.group_delay_s, mid)
        };

        Some(Self {
            passband_max_gain_db: max_gain,
            passband_min_gain_db: min_gain,
            insertion_loss_db: -max_gain,
            passband_ripple_db: max_gain - min_gain,
            return_loss_min_db: rl_min,
            vswr_max,
            stopband_min_attenuation_db: stop_atten,
            cutoff_low_hz: cutoff_low,
            cutoff_high_hz: cutoff_high,
            bandwidth_hz: bandwidth,
            center_freq_hz: center,
            group_delay_s: gd,
            passband_low_hz: bands.pass.first().map(|b| b.0).unwrap_or(0.0),
            passband_high_hz: bands.pass.last().map(|b| b.1).unwrap_or(0.0),
            stopband_low_hz: req.stopband_low_hz,
            stopband_high_hz: req.stopband_high_hz,
        })
    }

    /// Does this response meet the specification?
    pub fn meets(&self, req: &Requirements) -> bool {
        let eff = effective_passband_loss_db(req.response, req.ripple_db);
        let passband_ok = -self.passband_min_gain_db <= eff + 0.02;
        let stopband_ok = self.stopband_min_attenuation_db >= req.stopband_attenuation_db - 0.02;
        passband_ok && stopband_ok
    }

    /// Reasons why the response does not meet the specification.
    pub fn shortfalls(&self, req: &Requirements) -> Vec<String> {
        let mut out = Vec::new();
        let eff = effective_passband_loss_db(req.response, req.ripple_db);
        if -self.passband_min_gain_db > eff + 0.02 {
            out.push(format!(
                "passband loss {:.2} dB exceeds the {:.2} dB allowance",
                -self.passband_min_gain_db, eff
            ));
        }
        if self.stopband_min_attenuation_db < req.stopband_attenuation_db - 0.02 {
            out.push(format!(
                "stopband attenuation {:.1} dB is below the {:.1} dB requirement",
                self.stopband_min_attenuation_db, req.stopband_attenuation_db
            ));
        }
        out
    }
}

/// All frequencies where `ys` crosses `level`, linearly interpolated.
pub fn crossings_at(xs: &[f64], ys: &[f64], level: f64) -> Vec<f64> {
    let mut out = Vec::new();
    for i in 1..xs.len().min(ys.len()) {
        let y0 = ys[i - 1];
        let y1 = ys[i];
        if (y0 - level).abs() < 1e-12 {
            out.push(xs[i - 1]);
            continue;
        }
        if (y0 < level && y1 > level) || (y0 > level && y1 < level) {
            let t = (level - y0) / (y1 - y0);
            out.push(xs[i - 1] + t * (xs[i] - xs[i - 1]));
        }
    }
    out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_interpolates() {
        let xs = vec![1.0, 2.0, 3.0, 4.0];
        let ys = vec![0.0, -1.0, -3.0, -5.0];
        let c = crossings_at(&xs, &ys, -3.0);
        assert_eq!(c.len(), 1);
        assert!((c[0] - 3.0).abs() < 1e-9);
    }

    #[test]
    fn effective_loss_for_butterworth_is_three_db() {
        assert_eq!(
            effective_passband_loss_db(ResponseType::Butterworth, 0.1),
            3.0103
        );
        assert_eq!(
            effective_passband_loss_db(ResponseType::ChebyshevI, 0.5),
            0.5
        );
    }
}
