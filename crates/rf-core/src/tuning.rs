//! Measurement-guided tuning suggestions.
//!
//! The method is deliberately explainable:
//!
//! 1. compare the measured and modelled S21 on a common grid,
//! 2. compute how much each component moves S21 (a small-signal sensitivity),
//! 3. solve a least-squares fit for the relative change of each component,
//! 4. snap the result to preferred values and **re-simulate** it,
//! 5. report the predicted effect and how much of the error was explained.
//!
//! The user accepts or rejects every suggestion. Nothing here changes a design
//! or a measurement on its own.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::metrics::FilterMetrics;
use crate::network::{interpolate, Network, Sweep, SweepConfig};
use crate::standards::{Combo, ESeries};
use crate::synthesis::Requirements;

/// How well the suggestions explain the measurement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Confidence {
    High,
    Medium,
    Low,
}

impl Confidence {
    pub fn label(self) -> &'static str {
        match self {
            Confidence::High => "high",
            Confidence::Medium => "medium",
            Confidence::Low => "low",
        }
    }
}

/// One proposed component change.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TuningSuggestion {
    pub designator: String,
    pub unit: String,
    pub current_value: f64,
    pub suggested_value: f64,
    pub change_pct: f64,
    pub rationale: String,
}

/// The complete tuning proposal.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TuningReport {
    pub suggestions: Vec<TuningSuggestion>,
    pub confidence: Confidence,
    /// Fraction of the measured error the model could not explain (0..1).
    pub residual: f64,
    pub simulated_before: FilterMetrics,
    pub simulated_after: Option<FilterMetrics>,
    pub measured: Option<FilterMetrics>,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
}

// Gaussian elimination indexes the matrix on purpose; iterator forms would be
// harder to check against the textbook algorithm.
#[allow(clippy::needless_range_loop)]
fn solve_small(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for col in 0..n {
        let mut pivot = col;
        for r in (col + 1)..n {
            if a[r][col].abs() > a[pivot][col].abs() {
                pivot = r;
            }
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        let d = a[col][col];
        if d.abs() < 1e-18 {
            continue;
        }
        for r in (col + 1)..n {
            let factor = a[r][col] / d;
            if factor != 0.0 {
                for c in col..n {
                    a[r][c] -= factor * a[col][c];
                }
                b[r] -= factor * b[col];
            }
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let mut s = b[i];
        for j in (i + 1)..n {
            s -= a[i][j] * x[j];
        }
        x[i] = if a[i][i].abs() > 1e-18 {
            s / a[i][i]
        } else {
            0.0
        };
    }
    x
}

/// Compare simulated and measured response and propose component changes.
// The normal equations and prediction loops index by design; iterator forms
// would obscure which matrix entry is being touched.
#[allow(clippy::needless_range_loop)]
pub fn suggest(net: &Network, measured: &Sweep, req: &Requirements) -> Result<TuningReport> {
    if measured.len() < 8 {
        return Err(Error::Measurement(
            "At least eight measured points are needed to suggest a change.".into(),
        ));
    }
    let start = measured.start_hz.max(req.passband_low_hz.max(1.0));
    let stop = measured.stop_hz.min(req.analysis_sweep().stop_hz);
    if stop <= start {
        return Err(Error::Measurement(
            "The measurement frequency range does not overlap the design's analysis range.".into(),
        ));
    }
    let cfg = SweepConfig::new(start, stop, 180);
    let base = net.sweep(&cfg)?;
    let sim_metrics = FilterMetrics::evaluate(&base, req).ok_or_else(|| {
        Error::Measurement("The simulation has no passband points in the measured range.".into())
    })?;
    let meas_metrics = FilterMetrics::evaluate(measured, req);

    // Error vector, measured minus simulated.
    let mut err = Vec::with_capacity(base.len());
    let mut keep = Vec::with_capacity(base.len());
    let mut weights: Vec<f64> = Vec::with_capacity(base.len());
    for (i, &f) in base.frequencies.iter().enumerate() {
        if let Some(m) = interpolate(&measured.frequencies, &measured.s21_db(), f) {
            let w = if f <= req.passband_high_hz && f >= req.passband_low_hz {
                1.0
            } else {
                0.5
            };
            err.push(w * (m - base.s21[i].db()));
            weights.push(w);
            keep.push(i);
        }
    }
    if err.len() < 8 {
        return Err(Error::Measurement(
            "Fewer than eight measured points fall inside the design band.".into(),
        ));
    }

    // Sensitivity matrix: per unit relative change of each branch.
    let step = 0.02;
    let mut columns: Vec<Vec<f64>> = Vec::new();
    for b in 0..net.branches.len() {
        if !net.branches[b].kind.is_reactive() {
            columns.push(vec![0.0; keep.len()]);
            continue;
        }
        let mut trial = net.clone();
        trial.branches[b].scale_reactive(1.0 + step);
        let sw = trial.sweep(&cfg)?;
        let mut col = Vec::with_capacity(keep.len());
        for (k, &i) in keep.iter().enumerate() {
            let d = sw.s21[i].db() - base.s21[i].db();
            col.push(weights[k] * d / step);
        }
        columns.push(col);
    }

    // Normal equations with Tikhonov damping, plus one extra unknown that
    // absorbs a constant dB offset between model and measurement. Without it a
    // small insertion-loss difference is blamed on the component values, and
    // the fit asks for changes far outside a tuning range.
    let m = net.branches.len();
    let n = m + 1;
    let offset_row = m;
    let mut ata = vec![vec![0.0; n]; n];
    let mut atb = vec![0.0; n];
    for i in 0..n {
        for j in 0..n {
            let mut s = 0.0;
            for k in 0..keep.len() {
                let a = if i == offset_row {
                    weights[k]
                } else {
                    columns[i][k]
                };
                let b = if j == offset_row {
                    weights[k]
                } else {
                    columns[j][k]
                };
                s += a * b;
            }
            ata[i][j] = s;
        }
        let mut s = 0.0;
        for k in 0..keep.len() {
            let a = if i == offset_row {
                weights[k]
            } else {
                columns[i][k]
            };
            s += a * err[k];
        }
        atb[i] = s;
    }
    let trace: f64 = (0..m).map(|i| ata[i][i]).sum();
    let lambda = 1e-3 * (trace / m.max(1) as f64).max(1e-6);
    for i in 0..m {
        ata[i][i] += lambda;
    }
    let x = solve_small(ata, atb);
    let offset = x.get(offset_row).copied().unwrap_or(0.0);

    // Predict and check the residual.
    let mut predicted: Vec<f64> = (0..keep.len()).map(|k| weights[k] * offset).collect();
    #[allow(clippy::needless_range_loop)]
    for k in 0..keep.len() {
        for j in 0..m {
            predicted[k] += columns[j][k] * x[j];
        }
    }
    let err_energy: f64 = err.iter().map(|e| e * e).sum::<f64>().sqrt();
    let resid_energy: f64 = err
        .iter()
        .zip(predicted.iter())
        .map(|(e, p)| (e - p) * (e - p))
        .sum::<f64>()
        .sqrt();

    // Correlated columns can spread one physical fault over several parts.
    // Prefer a single-component explanation when it fits nearly as well.
    let mut best_single: Option<(usize, f64, f64)> = None;
    for j in 0..m {
        let dot: f64 = columns[j].iter().zip(err.iter()).map(|(a, e)| a * e).sum();
        let norm: f64 = columns[j].iter().map(|a| a * a).sum();
        if norm < 1e-12 {
            continue;
        }
        let xj = dot / norm;
        // Each single-component fit also gets its own constant offset, in the
        // same weighted sense as the full solve.
        let mut numer = 0.0;
        let mut denom = 0.0;
        for k in 0..keep.len() {
            numer += weights[k] * (err[k] - columns[j][k] * xj);
            denom += weights[k] * weights[k];
        }
        let off: f64 = numer / denom.max(1e-12);
        let res: f64 = err
            .iter()
            .zip(columns[j].iter())
            .map(|(e, a)| {
                let r = e - a * xj - off;
                r * r
            })
            .sum::<f64>()
            .sqrt();
        if best_single.map(|(_, _, r)| res < r).unwrap_or(true) {
            best_single = Some((j, xj, res));
        }
    }
    let use_single = match best_single {
        Some((_, _, r)) => r <= resid_energy * 1.15 + 1e-9,
        None => false,
    };
    // Below this the two curves match to within measurement noise; a relative
    // residual of noise divided by noise says nothing.
    let residual = if err_energy > 0.05 {
        let numer = if use_single {
            best_single.map(|(_, _, r)| r).unwrap_or(resid_energy)
        } else {
            resid_energy
        };
        (numer / err_energy).clamp(0.0, 1.0)
    } else {
        0.0
    };

    // Which components to report. A fit change is the model's estimate of how
    // far the built part sits from the design value, so the correction has the
    // opposite sign: the part must move back toward the design.
    let mut ranked: Vec<(usize, f64)> = (0..m)
        .map(|j| (j, x[j]))
        .filter(|(j, xj)| xj.abs() >= 0.005 && net.branches[*j].kind.is_reactive())
        .collect();
    ranked.sort_by(|a, b| {
        b.1.abs()
            .partial_cmp(&a.1.abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    ranked.truncate(3);
    let single_ok = match best_single {
        Some((_, xj, _)) => xj.abs() >= 0.005,
        None => false,
    };
    let report: Vec<(usize, f64)> = if use_single && single_ok {
        best_single
            .map(|(j, xj, _)| vec![(j, -xj)])
            .unwrap_or_default()
    } else {
        ranked.into_iter().map(|(j, xj)| (j, -xj)).collect()
    };

    // Turn the fitted changes into preferred values, and re-simulate.
    let series = ESeries::E24;
    let mut trial_net = net.clone();
    let mut suggestions = Vec::new();
    let mut rejected: Vec<String> = Vec::new();
    for (j, change) in report.clone() {
        if change.abs() < 0.005 {
            continue;
        }
        // A component change beyond this is not a tuning adjustment; it means
        // the shape of the response differs, not the value of one part.
        if change.abs() > 0.35 {
            rejected.push(format!(
                "The fit would need a {:+.0} % change to {} ({}). That is not a tuning \
                 adjustment: the measured response differs in shape from the model. Check the \
                 calibration plane, cables and connectors before changing parts.",
                100.0 * change,
                net.branches[j].designator,
                net.branches[j].kind.label()
            ));
            continue;
        }
        let current = tunable(&net.branches[j]);
        let Some(current) = current else { continue };
        // A hand-wound inductor is set by turns and spacing, not by an E-series
        // value, so the corrected value is kept as it is. Capacitors snap.
        let target = current * (1.0 + change);
        let value = if net.branches[j].kind == crate::network::ElementKind::Inductor {
            target
        } else {
            series.nearest(target)
        };
        let combo: Combo = value.into_combo(current);
        if (combo.effective - current).abs() <= 1e-15 * current.max(1e-18) {
            continue;
        }
        let pct = 100.0 * (combo.effective - current) / current;
        suggestions.push(TuningSuggestion {
            designator: net.branches[j].designator.clone(),
            unit: if net.branches[j].kind == crate::network::ElementKind::Inductor {
                "H".into()
            } else {
                "F".into()
            },
            current_value: current,
            suggested_value: combo.effective,
            change_pct: pct,
            rationale: format!(
                "The measured response is consistent with this part being about {:+.1} % away \
                 from the design value. The fit uses S21 only and explains {:.0} % of the \
                 difference.",
                -100.0 * change,
                100.0 * (1.0 - residual)
            ),
        });
        set_tunable(&mut trial_net.branches[j], combo.effective);
    }

    let after = if suggestions.is_empty() {
        None
    } else {
        let sw = trial_net.sweep(&cfg)?;
        FilterMetrics::evaluate(&sw, req)
    };

    let max_change = suggestions
        .iter()
        .map(|s| s.change_pct.abs())
        .fold(0.0f64, f64::max);
    let confidence = if suggestions.is_empty() {
        Confidence::Low
    } else if residual < 0.35 && max_change < 15.0 {
        Confidence::High
    } else if residual < 0.6 && max_change < 25.0 {
        Confidence::Medium
    } else {
        Confidence::Low
    };

    let mut notes = vec![
        "The fit compares measured and simulated S21 only; it does not adjust the model's \
         parasitics."
            .to_string(),
        "Change one component at a time where possible, re-measure, and keep each version as a \
         revision."
            .to_string(),
    ];
    let mut warnings = rejected;
    if residual > 0.7 {
        warnings.push(
            "More than 70 % of the difference is not explained by component values. Check the \
             calibration plane, cables, connectors, enclosure and the reference plane before \
             changing parts."
                .to_string(),
        );
    }
    if max_change > 20.0 {
        warnings.push(format!(
            "One suggestion asks for a {max_change:.0} % change. A change that large usually means \
             a construction problem rather than a component tolerance."
        ));
    }
    if measured.frequencies.len() >= 2 {
        let span = measured.stop_hz / measured.start_hz;
        if span > 200.0 {
            notes.push(
                "The measurement spans more than two decades; sweep narrower around the filter \
                 for a better fit."
                    .to_string(),
            );
        }
    }
    if suggestions.is_empty() && warnings.is_empty() {
        notes.push(
            "No preferred value improves the fit by more than 0.5 %. The design is as close as \
             standard values allow."
                .to_string(),
        );
    }

    Ok(TuningReport {
        suggestions,
        confidence,
        residual,
        simulated_before: sim_metrics,
        simulated_after: after,
        measured: meas_metrics,
        notes,
        warnings,
    })
}

fn tunable(b: &crate::network::Branch) -> Option<f64> {
    match b.kind {
        crate::network::ElementKind::Inductor => b.l_series,
        crate::network::ElementKind::Capacitor => b.c_series,
        crate::network::ElementKind::SeriesLc => b.c_series,
        crate::network::ElementKind::ParallelLc => b.c_parallel,
        crate::network::ElementKind::Resistor => None,
    }
}

fn set_tunable(b: &mut crate::network::Branch, value: f64) {
    match b.kind {
        crate::network::ElementKind::Inductor => b.l_series = Some(value),
        crate::network::ElementKind::Capacitor => b.c_series = Some(value),
        crate::network::ElementKind::SeriesLc => {
            if let (Some(c_old), Some(l_old)) = (b.c_series, b.l_series) {
                b.l_series = Some(l_old * c_old / value);
            }
            b.c_series = Some(value);
        }
        crate::network::ElementKind::ParallelLc => {
            if let (Some(c_old), Some(l_old)) = (b.c_parallel, b.l_parallel) {
                b.l_parallel = Some(l_old * c_old / value);
            }
            b.c_parallel = Some(value);
        }
        crate::network::ElementKind::Resistor => {}
    }
}

trait IntoCombo {
    fn into_combo(self, target: f64) -> Combo;
}

impl IntoCombo for f64 {
    fn into_combo(self, target: f64) -> Combo {
        Combo {
            kind: crate::network::ComboKind::Single,
            values: vec![self],
            effective: self,
            error_pct: if target != 0.0 {
                100.0 * (self - target) / target
            } else {
                0.0
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthesis::{synthesize, Family, ResponseType};

    fn design_and_measure(scale_l: f64) -> (Network, Sweep, Requirements) {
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
        let s = synthesize(&req).unwrap();
        // "Measured" data comes from the same topology with one inductor 8 % low.
        let mut physical = s.network.clone();
        physical.branches[0].l_series = Some(physical.branches[0].l_series.unwrap() * scale_l);
        let meas = physical.sweep(&s.sweep).unwrap();
        (s.network, meas, req)
    }

    #[test]
    fn finds_the_component_that_is_off_value() {
        let (net, meas, req) = design_and_measure(0.92);
        let r = suggest(&net, &meas, &req).unwrap();
        assert!(!r.suggestions.is_empty());
        // The ladder is symmetric, so L1 and L3 are interchangeable.
        assert!(
            r.suggestions[0].designator == "L1" || r.suggestions[0].designator == "L3",
            "{:?}",
            r.suggestions
        );
        // The E24 grid quantises the step: from 355 nH the next value up is
        // 360 nH, so a correct direction is a small percentage change.
        assert!(r.suggestions[0].change_pct > 1.0, "{:?}", r.suggestions);
        assert!(r.residual < 0.5, "residual = {}", r.residual);
    }

    #[test]
    fn a_matching_measurement_produces_no_change() {
        let (net, meas, req) = design_and_measure(1.0);
        let r = suggest(&net, &meas, &req).unwrap();
        assert!(r.suggestions.is_empty(), "{:?}", r.suggestions);
        assert!(r.notes.iter().any(|n| n.contains("No preferred value")));
    }

    #[test]
    fn large_unexplained_error_lowers_confidence() {
        let (net, _, req) = design_and_measure(1.0);
        // Build a measurement of a completely different filter.
        let mut other = net.clone();
        for b in other.branches.iter_mut() {
            b.scale_reactive(1.6);
        }
        let meas = other.sweep(&SweepConfig::new(1e6, 120e6, 401)).unwrap();
        let r = suggest(&net, &meas, &req).unwrap();
        assert!(r.confidence != Confidence::High);
    }

    #[test]
    fn short_measurement_is_rejected() {
        let (net, _, req) = design_and_measure(1.0);
        let mut meas = net.sweep(&SweepConfig::new(1e6, 2e6, 5)).unwrap();
        meas.s21 = meas.s21.iter().map(|_| crate::cx::Cx::ONE).collect();
        let e = suggest(&net, &meas, &req);
        assert!(e.is_err());
    }
}
