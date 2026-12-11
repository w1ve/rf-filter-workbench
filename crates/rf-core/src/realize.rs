//! Turning an ideal ladder into buildable parts, then re-simulating it.
//!
//! The sequence is fixed and visible to the user:
//!
//! 1. synthesise the ideal network,
//! 2. list standard-value candidates for every element,
//! 3. choose a set that keeps the response closest to the ideal one,
//! 4. re-simulate the complete realisable network,
//! 5. report the difference between ideal and realisable performance.
//!
//! The optimiser is a coordinate descent over one variable per branch. That is
//! deliberately simple: every accepted change can be explained by pointing at
//! one component, and a local minimum is reported rather than hidden.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::metrics::FilterMetrics;
use crate::network::{
    Branch, ComboKind, ElementKind, Network, Part, PartKind, Provenance, Sweep, SweepConfig,
};
use crate::standards::{self, Combo, ESeries};
use crate::synthesis::{Requirements, Synthesis};

/// How to convert ideal values into parts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RealizeOptions {
    pub series: ESeries,
    pub capacitor_tolerance_pct: f64,
    pub inductor_tolerance_pct: f64,
    /// Search window around the ideal value, as a fraction (0.25 = +-25 %).
    pub tolerance_frac: f64,
    /// Allow two-part series/parallel combinations.
    pub allow_combinations: bool,
    /// Re-optimise choices against the ideal response (rather than only
    /// rounding each value independently).
    pub optimize: bool,
    pub max_passes: usize,
    /// Snap inductors to preferred values. Off by default: a hand-wound
    /// inductor is adjusted by turns and does not need to follow E-series.
    pub round_inductors: bool,
}

impl Default for RealizeOptions {
    fn default() -> Self {
        Self {
            series: ESeries::E24,
            capacitor_tolerance_pct: 5.0,
            inductor_tolerance_pct: 5.0,
            tolerance_frac: 0.25,
            allow_combinations: true,
            optimize: true,
            max_passes: 3,
            round_inductors: false,
        }
    }
}

/// A component and what it was chosen for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChosenPart {
    pub designator: String,
    pub ideal_value: f64,
    pub chosen_value: f64,
    pub error_pct: f64,
    pub unit: String,
    pub description: String,
    pub combo: ComboKind,
    pub values: Vec<f64>,
}

/// The buildable design, its response and the comparison with the ideal.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RealizedDesign {
    pub network: Network,
    pub metrics: FilterMetrics,
    pub ideal_metrics: FilterMetrics,
    pub meets_spec: bool,
    pub chosen: Vec<ChosenPart>,
    pub deviations: Vec<String>,
    pub warnings: Vec<String>,
    pub sweep: SweepConfig,
    /// Final cost (mean weighted squared dB error versus the ideal response).
    pub cost: f64,
}

/// The single value a branch should be optimised against.
fn tunable_value(b: &Branch) -> Option<(f64, bool)> {
    // (value, is_capacitance)
    match b.kind {
        ElementKind::Inductor => b.l_series.map(|l| (l, false)),
        ElementKind::Capacitor => b.c_series.map(|c| (c, true)),
        ElementKind::SeriesLc => b.c_series.map(|c| (c, true)),
        ElementKind::ParallelLc => b.c_parallel.map(|c| (c, true)),
        ElementKind::Resistor => None,
    }
}

/// Set the tunable value while keeping a resonator at the same frequency.
fn with_value(b: &Branch, new_value: f64, is_cap: bool) -> Branch {
    let mut out = b.clone();
    match b.kind {
        ElementKind::Inductor => out.l_series = Some(new_value),
        ElementKind::Capacitor => out.c_series = Some(new_value),
        ElementKind::SeriesLc => {
            if is_cap {
                if let (Some(c_old), Some(l_old)) = (b.c_series, b.l_series) {
                    out.l_series = Some(l_old * c_old / new_value);
                }
                out.c_series = Some(new_value);
            } else {
                if let (Some(c_old), Some(l_old)) = (b.c_series, b.l_series) {
                    out.c_series = Some(c_old * l_old / new_value);
                }
                out.l_series = Some(new_value);
            }
        }
        ElementKind::ParallelLc => {
            if is_cap {
                if let (Some(c_old), Some(l_old)) = (b.c_parallel, b.l_parallel) {
                    out.l_parallel = Some(l_old * c_old / new_value);
                }
                out.c_parallel = Some(new_value);
            } else {
                if let (Some(c_old), Some(l_old)) = (b.c_parallel, b.l_parallel) {
                    out.c_parallel = Some(c_old * l_old / new_value);
                }
                out.l_parallel = Some(new_value);
            }
        }
        ElementKind::Resistor => {}
    }
    out
}

/// Cost of a candidate network against the ideal response and the spec.
fn cost_of(net: &Network, ideal: &Sweep, req: &Requirements, cfg: &SweepConfig) -> f64 {
    let sw = match net.sweep(cfg) {
        Ok(s) => s,
        Err(_) => return f64::INFINITY,
    };
    let n = sw.len().min(ideal.len());
    if n == 0 {
        return f64::INFINITY;
    }
    let mut acc = 0.0;
    let mut wsum = 0.0;
    for i in 0..n {
        let f = sw.frequencies[i];
        let in_pass = match req.family {
            crate::synthesis::Family::LowPass => f <= req.passband_high_hz,
            crate::synthesis::Family::HighPass => f >= req.passband_low_hz,
            _ => f >= req.passband_low_hz && f <= req.passband_high_hz,
        };
        let w = if in_pass { 1.0 } else { 0.35 };
        let d = (sw.s21[i].db() - ideal.s21[i].db()).clamp(-60.0, 60.0);
        acc += w * d * d;
        wsum += w;
    }
    let mut cost = acc / wsum.max(1e-12);

    if let Some(m) = FilterMetrics::evaluate(&sw, req) {
        let allowed = req.effective_ripple_db();
        let over = (-m.passband_min_gain_db - allowed).max(0.0);
        cost += 40.0 * over * over;
        let short = (req.stopband_attenuation_db - m.stopband_min_attenuation_db).max(0.0);
        cost += 40.0 * short * short;
    }
    cost
}

fn make_part(kind: PartKind, combo: &Combo, tolerance_pct: f64) -> Part {
    let unit = match kind {
        PartKind::Capacitor => "F",
        PartKind::Inductor => "H",
        PartKind::Resistor => "ohm",
    };
    let mut p = Part::new(kind, combo.description_unit(unit), combo.effective);
    p.values = combo.values.clone();
    p.combo = combo.kind;
    p.tolerance_pct = tolerance_pct;
    p.provenance = Provenance::UserEntered;
    p
}

/// Choose standard values for a synthesised design and re-simulate.
pub fn realize(synth: &Synthesis, opts: &RealizeOptions) -> Result<RealizedDesign> {
    let req = &synth.requirements;
    let cfg = synth.sweep;
    let ideal_net = synth.network.clone();
    let ideal_sweep = ideal_net.sweep(&cfg)?;
    let ideal_metrics = synth.metrics.clone();

    let mut net = ideal_net.clone();
    let mut warnings: Vec<String> = Vec::new();

    // Candidate lists per branch.
    let mut candidate_lists: Vec<Vec<Combo>> = Vec::with_capacity(net.branches.len());
    for b in &net.branches {
        let (value, is_cap) = match tunable_value(b) {
            Some(v) => v,
            None => {
                candidate_lists.push(Vec::new());
                continue;
            }
        };
        let allow_combos = opts.allow_combinations && is_cap;
        let is_inductor = !is_cap;
        let mut list =
            standards::candidates(opts.series, value, opts.tolerance_frac, allow_combos, 18);
        if is_inductor && !opts.round_inductors {
            // A hand-wound inductor is wound to a value: do not snap it to a
            // preferred number unless the user asked for stock parts.
            list = vec![Combo {
                kind: ComboKind::Single,
                values: vec![value],
                effective: value,
                error_pct: 0.0,
            }];
        }
        if list.is_empty() {
            warnings.push(format!(
                "{}: no {} value is within {:.0} % of {}. The next preferred value is far away; check the value range.",
                b.designator,
                opts.series.label(),
                opts.tolerance_frac * 100.0,
                standards::fmt(value)
            ));
        }
        candidate_lists.push(list);
    }

    // Start from the closest preferred value for every branch, so that the
    // optimiser only ever compares realisable choices.
    let mut choices: Vec<Option<Combo>> = vec![None; net.branches.len()];
    for i in 0..net.branches.len() {
        if let Some(first) = candidate_lists[i].first().cloned() {
            if let Some((value, is_cap)) = tunable_value(&net.branches[i]) {
                if first.kind != ComboKind::Single
                    || (first.effective - value).abs() > 1e-15 * value.max(1e-18)
                {
                    net.branches[i] = with_value(&net.branches[i], first.effective, is_cap);
                }
            }
            choices[i] = Some(first);
        }
    }

    // Coordinate descent.
    let mut best_cost = cost_of(&net, &ideal_sweep, req, &cfg);
    if opts.optimize {
        for _ in 0..opts.max_passes {
            let mut improved = false;
            for i in 0..net.branches.len() {
                let list = candidate_lists[i].clone();
                if list.is_empty() {
                    continue;
                }
                let (value, is_cap) = match tunable_value(&net.branches[i]) {
                    Some(v) => v,
                    None => continue,
                };
                let base_branch = net.branches[i].clone();
                let mut best_local = best_cost;
                let mut best_choice: Option<(Combo, Branch)> = None;
                for combo in &list {
                    if (combo.effective - value).abs() <= 1e-15 * value.max(1e-18) {
                        continue;
                    }
                    let candidate_branch = with_value(&base_branch, combo.effective, is_cap);
                    let mut trial = net.clone();
                    trial.branches[i] = candidate_branch.clone();
                    let c = cost_of(&trial, &ideal_sweep, req, &cfg);
                    if c < best_local - 1e-9 {
                        best_local = c;
                        best_choice = Some((combo.clone(), candidate_branch));
                    }
                }
                if let Some((combo, branch)) = best_choice {
                    net.branches[i] = branch;
                    choices[i] = Some(combo);
                    best_cost = best_local;
                    improved = true;
                }
            }
            if !improved {
                break;
            }
        }
    }

    // Attach parts and build the comparison table. The loop mutates the branch
    // it indexes, so it cannot hold an iterator over the same vector.
    let mut chosen = Vec::new();
    #[allow(clippy::needless_range_loop)]
    for i in 0..net.branches.len() {
        let (value_now, is_cap) = match tunable_value(&net.branches[i]) {
            Some(v) => v,
            None => continue,
        };
        let ideal = synth
            .network
            .branches
            .get(i)
            .and_then(tunable_value)
            .map(|(v, _)| v)
            .unwrap_or(value_now);
        let kind = if is_cap {
            PartKind::Capacitor
        } else {
            PartKind::Inductor
        };
        let combo = choices[i].clone().unwrap_or(Combo {
            kind: ComboKind::Single,
            values: vec![value_now],
            effective: value_now,
            error_pct: 0.0,
        });
        let tol = if is_cap {
            opts.capacitor_tolerance_pct
        } else {
            opts.inductor_tolerance_pct
        };
        let part = make_part(kind, &combo, tol);
        net.branches[i].set_part(part);

        chosen.push(ChosenPart {
            designator: net.branches[i].designator.clone(),
            ideal_value: ideal,
            chosen_value: value_now,
            error_pct: if ideal != 0.0 {
                100.0 * (value_now - ideal) / ideal
            } else {
                0.0
            },
            unit: if is_cap { "F".into() } else { "H".into() },
            description: combo.description_unit(if is_cap { "F" } else { "H" }),
            combo: combo.kind,
            values: combo.values.clone(),
        });
    }

    let realized_sweep = net.sweep(&cfg)?;
    let metrics = FilterMetrics::evaluate(&realized_sweep, req).ok_or_else(|| {
        Error::Synthesis(
            "Cannot evaluate the realisable network: the sweep misses the passband.".into(),
        )
    })?;

    let mut deviations = Vec::new();
    deviations.push(format!(
        "-3 dB point: ideal {:.4} MHz, built {:.4} MHz",
        ideal_metrics
            .cutoff_high_hz
            .map(|f| f / 1e6)
            .unwrap_or(f64::NAN),
        metrics.cutoff_high_hz.map(|f| f / 1e6).unwrap_or(f64::NAN)
    ));
    if let (Some(a), Some(b)) = (ideal_metrics.cutoff_high_hz, metrics.cutoff_high_hz) {
        let d = 100.0 * (b - a) / a;
        deviations.push(format!("-3 dB point shift: {d:+.2} %"));
    }
    deviations.push(format!(
        "Insertion loss: ideal {:.2} dB, built {:.2} dB",
        -ideal_metrics.passband_max_gain_db, -metrics.passband_max_gain_db
    ));
    deviations.push(format!(
        "Stopband rejection: ideal {:.1} dB, built {:.1} dB",
        ideal_metrics.stopband_min_attenuation_db, metrics.stopband_min_attenuation_db
    ));
    deviations.push(format!(
        "Passband ripple: ideal {:.3} dB, built {:.3} dB",
        ideal_metrics.passband_ripple_db, metrics.passband_ripple_db
    ));

    if !opts.round_inductors {
        warnings.push(
            "Inductors keep their computed values; wind them to the stated turns. Set \
             'round inductors to preferred values' if you must use a stock value."
                .to_string(),
        );
    }
    if metrics.stopband_min_attenuation_db + 0.5 < ideal_metrics.stopband_min_attenuation_db {
        warnings.push(format!(
            "Standard values cost {:.1} dB of stopband rejection compared with the ideal network.",
            ideal_metrics.stopband_min_attenuation_db - metrics.stopband_min_attenuation_db
        ));
    }

    Ok(RealizedDesign {
        meets_spec: metrics.meets(req),
        network: net,
        metrics,
        ideal_metrics,
        chosen,
        deviations,
        warnings,
        sweep: cfg,
        cost: best_cost,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthesis::{synthesize, Family, Requirements, ResponseType};

    fn spec() -> Requirements {
        Requirements {
            family: Family::LowPass,
            response: ResponseType::ChebyshevI,
            order: Some(5),
            passband_low_hz: 0.0,
            passband_high_hz: 30e6,
            stopband_low_hz: Some(60e6),
            stopband_high_hz: None,
            stopband_attenuation_db: 30.0,
            ripple_db: 0.2,
            rs_ohm: 50.0,
            rl_ohm: 50.0,
        }
    }

    #[test]
    fn realization_keeps_the_response_close() {
        let s = synthesize(&spec()).unwrap();
        let r = realize(&s, &RealizeOptions::default()).unwrap();
        assert!(r.chosen.len() >= 5);
        assert!(r.metrics.stopband_min_attenuation_db > 25.0);
        assert!((r.metrics.cutoff_high_hz.unwrap() - 30e6).abs() < 3e6);
        assert!(
            r.meets_spec,
            "warnings: {:?} deviations: {:?}",
            r.warnings, r.deviations
        );
    }

    #[test]
    fn every_chosen_value_is_a_preferred_value_or_exact() {
        let s = synthesize(&spec()).unwrap();
        let opts = RealizeOptions {
            round_inductors: true,
            ..RealizeOptions::default()
        };
        let r = realize(&s, &opts).unwrap();
        let e24 = ESeries::E24;
        for c in &r.chosen {
            for v in &c.values {
                let nearest = e24.nearest(*v);
                let err = (nearest - v).abs() / v;
                assert!(
                    err < 0.01,
                    "{} uses {:e}, which is not an E24 value",
                    c.designator,
                    v
                );
            }
        }
    }

    #[test]
    fn inductors_stay_exact_by_default() {
        let s = synthesize(&spec()).unwrap();
        let r = realize(&s, &RealizeOptions::default()).unwrap();
        for (i, c) in r.chosen.iter().enumerate() {
            let is_l = r.network.branches[i].kind == ElementKind::Inductor;
            if is_l {
                assert!((c.chosen_value - c.ideal_value).abs() < 1e-18);
            }
        }
    }

    #[test]
    fn options_change_the_result_explainably() {
        let s = synthesize(&spec()).unwrap();
        let tight = RealizeOptions {
            series: ESeries::E96,
            tolerance_frac: 0.05,
            ..Default::default()
        };
        let r = realize(&s, &tight).unwrap();
        assert!(r.meets_spec, "warnings: {:?}", r.warnings);
        assert!(r.metrics.stopband_min_attenuation_db > 28.0);
    }

    #[test]
    fn resonator_value_change_preserves_resonance() {
        let b = Branch::series_resonator("L1+C1", 1e-6, 100e-12);
        let f0a = crate::units::lc_resonance_hz(1e-6, 100e-12);
        let b2 = with_value(&b, 110e-12, true);
        let f0b = crate::units::lc_resonance_hz(b2.l_series.unwrap(), b2.c_series.unwrap());
        assert!((f0a - f0b).abs() / f0a < 1e-9);
    }
}
