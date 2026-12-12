//! Turning an ideal ladder into buildable parts, then re-simulating it.
//!
//! The sequence is fixed and visible to the user:
//!
//! 1. synthesise the ideal network,
//! 2. list commercial capacitor and standard-value candidates for every element,
//! 3. choose a set that keeps the response closest to the ideal one,
//! 4. re-simulate the complete realisable network,
//! 5. report the difference between ideal and realisable performance.
//!
//! The optimiser is a coordinate descent over one variable per branch. That is
//! deliberately simple: every accepted change can be explained by pointing at
//! one component, and a local minimum is reported rather than hidden.

use serde::{Deserialize, Serialize};

use crate::capacitor::{CapTechnology, CapacitorPart};
use crate::error::{Error, Result};
use crate::metrics::FilterMetrics;
use crate::network::{
    Branch, ComboKind, ElementKind, Network, Part, PartKind, Provenance, Sweep, SweepConfig,
};
use crate::power::{self, PowerConditions};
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
    /// Prefer real parts from the library over E-series values. A capacitor
    /// tries the nearest commercial values whose voltage ratings cover the
    /// estimated stress, and the plain coils are re-tuned to compensate. A set
    /// is kept only when it keeps the ideal response. If no value works, the
    /// calculated value is shown. A stocked inductor inside the search window
    /// is a candidate; a resonator coil must match exactly. A coil with no
    /// match is manual wound.
    #[serde(default)]
    pub prefer_stock_parts: bool,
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
            prefer_stock_parts: true,
        }
    }
}

/// One real part that fits a branch value and rating.
///
/// The build list turns this list into a drop-down, so the user can pick a
/// part from another maker without changing the electrical value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartChoice {
    pub part_id: String,
    pub kind: PartKind,
    pub label: String,
    pub value: f64,
    /// `F` for a capacitor, `H` for an inductor.
    pub unit: String,
    pub tolerance_pct: f64,
    pub voltage_v: Option<f64>,
    pub current_a: Option<f64>,
    pub provenance: Provenance,
    pub source: Option<String>,
    pub notes: Option<String>,
    pub details: std::collections::BTreeMap<String, String>,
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
    /// Inventory part that was chosen, when the user asked for real parts.
    #[serde(default)]
    pub part_id: Option<String>,
    /// Every library part that fits this position, for the build-list choice.
    /// Empty when no real part matches or the user turned stock parts off.
    #[serde(default)]
    pub alternatives: Vec<PartChoice>,
    /// True when the build list shows the calculated value because no
    /// commercial part was chosen for this position.
    #[serde(default)]
    pub calculated_only: bool,
    /// Coil choice of a resonator branch (`L1+C1`); `part_id` is then the
    /// capacitor. Empty for a plain inductor or capacitor branch.
    #[serde(default)]
    pub inductor_part_id: Option<String>,
    #[serde(default)]
    pub inductor_alternatives: Vec<PartChoice>,
}

/// The buildable design, its response and the comparison with the ideal.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RealizedDesign {
    pub network: Network,
    pub metrics: FilterMetrics,
    pub ideal_metrics: FilterMetrics,
    pub meets_spec: bool,
    /// How far the built design misses the requested passband or stopband, in
    /// dB. Zero when it meets the request. The UI uses this to separate a
    /// rounding-level miss (within the 0.5 dB match allowance) from a real one.
    #[serde(default)]
    pub spec_miss_db: f64,
    pub chosen: Vec<ChosenPart>,
    pub deviations: Vec<String>,
    pub warnings: Vec<String>,
    pub sweep: SweepConfig,
    /// Final cost (mean weighted squared dB error versus the ideal response).
    pub cost: f64,
    /// Worst difference between the built and ideal S21 in the passband, dB.
    #[serde(default)]
    pub passband_max_delta_db: f64,
    /// How many capacitor positions use a commercial part.
    #[serde(default)]
    pub commercial_capacitors: usize,
    /// How many capacitor positions the realised design has.
    #[serde(default)]
    pub capacitor_count: usize,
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
            crate::synthesis::Family::BandPass => {
                f >= req.passband_low_hz && f <= req.passband_high_hz
            }
            // A band-stop passband is the two ranges outside the notch.
            crate::synthesis::Family::BandStop => {
                f <= req.passband_low_hz || f >= req.passband_high_hz
            }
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

/// True when two part values are the same to better than 10 parts per million.
///
/// A selected part must not change the simulated response, so only an exact
/// value match is offered at a position. The tolerance absorbs the last digits
/// of a value typed into the inventory form.
fn same_value(a: f64, b: f64) -> bool {
    let scale = a.abs().max(b.abs()).max(1e-18);
    (a - b).abs() <= 1e-5 * scale
}

/// True when a part is RF-suitable and rated for the estimated stress.
fn cap_fits(p: &CapacitorPart, need_v: f64) -> bool {
    p.technology.suitable_for_rf()
        && p.voltage_v
            .map(|rated| rated >= need_v - 1e-9)
            .unwrap_or(false)
}

/// Drop parts rated far above the lowest rating that fits, so a low-power
/// filter does not get a doorknob when a 500 V part can do the job.
fn voltage_band(parts: Vec<&CapacitorPart>) -> Vec<&CapacitorPart> {
    let lowest = parts
        .iter()
        .filter_map(|p| p.voltage_v)
        .fold(f64::INFINITY, f64::min);
    if !lowest.is_finite() {
        return Vec::new();
    }
    let ceiling = lowest * VOLTAGE_BAND_RATIO;
    parts
        .into_iter()
        .filter(|p| {
            p.voltage_v
                .map(|rated| rated <= ceiling + 1e-9)
                .unwrap_or(false)
        })
        .collect()
}

fn choice_from_capacitor(p: &CapacitorPart) -> PartChoice {
    let mut details = std::collections::BTreeMap::new();
    details.insert("technology".into(), p.technology.label().into());
    if let Some(package) = &p.package {
        details.insert("package".into(), package.clone());
    }
    if let Some(esr) = p.esr_ohm {
        details.insert("esr_ohm".into(), format!("{esr}"));
    }
    if let Some(esl) = p.esl_h {
        details.insert("esl_h".into(), format!("{esl}"));
    }
    PartChoice {
        part_id: p.id.clone(),
        kind: PartKind::Capacitor,
        label: p.label.clone(),
        value: p.value_f,
        unit: "F".into(),
        tolerance_pct: p.tolerance_pct,
        voltage_v: p.voltage_v,
        current_a: p.irms_a,
        provenance: p.provenance,
        source: p.source.clone(),
        notes: p.notes.clone(),
        details,
    }
}

fn stock_coil(p: &Part, value: f64) -> Part {
    let mut coil = p.clone();
    coil.values = vec![value];
    coil.kind = PartKind::Inductor;
    coil
}

fn manual_coil(value: f64, tolerance_pct: f64) -> Part {
    let combo = Combo {
        kind: ComboKind::Single,
        values: vec![value],
        effective: value,
        error_pct: 0.0,
    };
    let mut part = make_part(PartKind::Inductor, &combo, tolerance_pct);
    part.label = format!("Manual wound, {}", crate::units::format_si(value, "H", 4));
    part.details.insert("winding".into(), "manual".into());
    part
}

fn choice_from_inductor(p: &Part) -> PartChoice {
    PartChoice {
        part_id: p.part_id.clone().unwrap_or_default(),
        kind: PartKind::Inductor,
        label: p.label.clone(),
        value: p.values.first().copied().unwrap_or(0.0),
        unit: "H".into(),
        tolerance_pct: p.tolerance_pct,
        voltage_v: p.voltage_v,
        current_a: p.current_a,
        provenance: p.provenance,
        source: p.details.get("source").cloned(),
        notes: p.details.get("notes").cloned(),
        details: p.details.clone(),
    }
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

/// A commercial capacitor may move this far from the calculated value before
/// the match is refused. 2.0 means half to twice the ideal value.
const COMMERCIAL_WINDOW: f64 = 2.0;
/// Try the nearest values at a capacitor position. More values slow the
/// response search.
const MAX_CAP_CANDIDATES: usize = 8;
/// Grid points for a hand-wound coil during compensation.
const INDUCTOR_GRID_POINTS: usize = 41;
/// A commercial capacitor set is accepted only when the response stays this
/// close to the ideal response. These are the same figures the notes report.
const MATCH_PASSBAND_DB: f64 = 0.5;
const MATCH_EDGE_PCT: f64 = 2.0;
const MATCH_STOPBAND_DB: f64 = 1.0;
const COMPENSATION_PASSES: usize = 5;
/// A design that already meets its request may miss it by this much after a
/// part change and still count as the same filter.
const MATCH_SPEC_DB: f64 = 0.5;
/// A part rated above this multiple of the lowest rating in the value window
/// is not offered. This stops a 15 kV doorknob from being chosen when a 500 V
/// part can do the job.
const VOLTAGE_BAND_RATIO: f64 = 4.0;
/// Warn when even the lowest-rated part that fits is above this multiple of
/// the estimated stress (peak voltage plus design margin).
const OVER_SPECIFIED_RATIO: f64 = 20.0;

/// How far a value is from the calculated one, as a ratio. Zero means equal.
fn closeness(value: f64, target: f64) -> f64 {
    if value > 0.0 && target > 0.0 {
        (value / target).ln().abs()
    } else {
        f64::INFINITY
    }
}

fn combo_at(value: f64, target: f64) -> Combo {
    Combo {
        kind: ComboKind::Single,
        values: vec![value],
        effective: value,
        error_pct: if target > 0.0 {
            100.0 * (value - target) / target
        } else {
            0.0
        },
    }
}

/// Commercial capacitor values that fit one position.
///
/// A value is usable when at least one part of that value is RF-suitable and
/// rated for the estimated peak voltage. Parts far above the lowest usable
/// rating are dropped, so a 15 kV doorknob does not win over a 500 V part.
/// Values are nearest first. An empty list means no commercial part can be
/// used at this position.
fn commercial_cap_values(stock: &[CapacitorPart], ideal: f64, need_v: f64) -> Vec<f64> {
    if ideal <= 0.0 || !ideal.is_finite() {
        return Vec::new();
    }
    let (lo, hi) = (ideal / COMMERCIAL_WINDOW, ideal * COMMERCIAL_WINDOW);
    let usable = stock
        .iter()
        .filter(|p| p.value_f >= lo && p.value_f <= hi && cap_fits(p, need_v));
    let mut values: Vec<f64> = voltage_band(usable.collect())
        .into_iter()
        .map(|p| p.value_f)
        .collect();
    values.sort_by(|a, b| {
        closeness(*a, ideal)
            .partial_cmp(&closeness(*b, ideal))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    values.dedup_by(|a, b| same_value(*a, *b));
    values.truncate(MAX_CAP_CANDIDATES);
    values
}

/// Preferred-value grid for a coil that can be wound to any value.
fn inductor_grid(ideal: f64) -> Vec<f64> {
    if ideal <= 0.0 || !ideal.is_finite() {
        return Vec::new();
    }
    (0..INDUCTOR_GRID_POINTS)
        .map(|k| {
            let t = k as f64 / (INDUCTOR_GRID_POINTS - 1) as f64;
            ideal * 2f64.powf(-1.0 + 2.0 * t)
        })
        .collect()
}

/// How close the buildable network is to the ideal response.
#[derive(Clone, Copy, Debug)]
struct ResponseMatch {
    passband_max_delta_db: f64,
    cutoff_shift_pct: f64,
    stopband_loss_db: f64,
    /// True when the specification is not made worse than it has to be. When
    /// the ideal design already misses the specification, the relative limits
    /// above are the only test; a short design must still be able to use parts.
    spec_ok: bool,
}

impl ResponseMatch {
    /// True when a buyer would get the same filter behaviour.
    fn equivalent(self) -> bool {
        self.spec_ok
            && self.passband_max_delta_db <= MATCH_PASSBAND_DB
            && self.cutoff_shift_pct <= MATCH_EDGE_PCT
            && self.stopband_loss_db <= MATCH_STOPBAND_DB
    }
}

/// A set of commercial capacitor values that keeps the response.
struct CapSet {
    network: Network,
    matched: ResponseMatch,
    commercial: Vec<bool>,
    cost: f64,
}

fn response_match(ideal: &Sweep, built: &Sweep, req: &Requirements) -> ResponseMatch {
    let ideal_db = ideal.s21_db();
    let built_db = built.s21_db();
    let bands = crate::metrics::bands_for(req, built.start_hz, built.stop_hz);
    let n = ideal_db.len().min(built_db.len());
    let mut passband_max_delta_db: f64 = 0.0;
    let mut found_pass = false;
    for i in 0..n {
        let f = built.frequencies[i];
        if bands.pass.iter().any(|(a, b)| f >= *a && f <= *b) {
            found_pass = true;
            let d = (built_db[i] - ideal_db[i]).abs();
            if !d.is_finite() {
                // A dead passband must not score as a perfect match.
                passband_max_delta_db = f64::INFINITY;
                break;
            }
            if d > passband_max_delta_db {
                passband_max_delta_db = d;
            }
        }
    }
    if !found_pass {
        passband_max_delta_db = f64::INFINITY;
    }
    let ideal_metrics = FilterMetrics::evaluate(ideal, req).unwrap_or_default();
    let built_metrics = FilterMetrics::evaluate(built, req).unwrap_or_default();
    let mut cutoff_shift_pct: f64 = 0.0;
    for (a, b) in [
        (ideal_metrics.cutoff_low_hz, built_metrics.cutoff_low_hz),
        (ideal_metrics.cutoff_high_hz, built_metrics.cutoff_high_hz),
    ] {
        if let Some(a) = a {
            match b {
                Some(b) if a > 0.0 && b.is_finite() => {
                    let d = 100.0 * (b - a) / a;
                    if d.abs() > cutoff_shift_pct {
                        cutoff_shift_pct = d.abs();
                    }
                }
                // The edge left the sweep: treat it as a real change, not a
                // perfect 0 % shift.
                _ => cutoff_shift_pct = f64::INFINITY,
            }
        }
    }
    let stopband_loss_db = (ideal_metrics.stopband_min_attenuation_db
        - built_metrics.stopband_min_attenuation_db)
        .max(0.0);
    let spec_ok = if ideal_metrics.meets(req) {
        -built_metrics.passband_min_gain_db <= req.effective_ripple_db() + MATCH_SPEC_DB
            && built_metrics.stopband_min_attenuation_db
                >= req.stopband_attenuation_db - MATCH_SPEC_DB
    } else {
        true
    };
    ResponseMatch {
        passband_max_delta_db,
        cutoff_shift_pct,
        stopband_loss_db,
        spec_ok,
    }
}

/// Re-tune the plain inductors after the capacitor values are fixed.
///
/// Only hand-wound coils are free. A resonator coil is already tied to its
/// capacitor by [`with_value`], so changing it again would move the resonance.
fn compensate_plain_inductors(
    net: &mut Network,
    ideal: &Sweep,
    req: &Requirements,
    cfg: &SweepConfig,
    opts: &RealizeOptions,
) {
    let inductors: Vec<usize> = net
        .branches
        .iter()
        .enumerate()
        .filter(|(_, b)| b.kind == ElementKind::Inductor && b.l_series.is_some())
        .map(|(i, _)| i)
        .collect();
    if inductors.is_empty() {
        return;
    }
    let mut best = cost_of(net, ideal, req, cfg);
    for pass in 0..COMPENSATION_PASSES {
        let mut improved = false;
        for &i in &inductors {
            let current = match net.branches[i].l_series {
                Some(v) if v > 0.0 => v,
                _ => continue,
            };
            let base = net.branches[i].clone();
            // A user who asked for E-series coils must get them here too. This
            // path is easy to miss because the coordinate descent already
            // honoured the option.
            let values: Vec<f64> = if opts.round_inductors {
                standards::candidates(opts.series, current, opts.tolerance_frac, false, 18)
                    .into_iter()
                    .map(|c| c.effective)
                    .filter(|v| *v > 0.0)
                    .collect()
            } else if pass == 0 {
                inductor_grid(current)
            } else if pass < 3 {
                (0..=20)
                    .map(|k| current * (0.9 + 0.01 * k as f64))
                    .collect()
            } else {
                (0..=8)
                    .map(|k| current * (0.98 + 0.005 * k as f64))
                    .collect()
            };
            let mut best_local = best;
            let mut best_value = current;
            for value in values {
                let mut branch = base.clone();
                branch.l_series = Some(value);
                let mut trial = net.clone();
                trial.branches[i] = branch;
                let cost = cost_of(&trial, ideal, req, cfg);
                if cost < best_local - 1e-12 {
                    best_local = cost;
                    best_value = value;
                }
            }
            if best_value != current {
                net.branches[i].l_series = Some(best_value);
                best = best_local;
                improved = true;
            }
        }
        if !improved {
            break;
        }
    }
}

/// Choose commercial or standard values for a synthesised design and re-simulate.
pub fn realize(synth: &Synthesis, opts: &RealizeOptions) -> Result<RealizedDesign> {
    realize_with_stock(synth, opts, &[], None)
}

/// The search state shared by the two cleanup passes.
struct PartSearch<'a> {
    ideal: &'a Sweep,
    req: &'a Requirements,
    cfg: &'a SweepConfig,
    opts: &'a RealizeOptions,
    /// Every commercial value per branch, nearest first.
    cap_values: &'a [Vec<f64>],
    /// The calculated value per branch.
    calculated: &'a [f64],
}

/// The match when the network keeps the ideal response, else nothing.
fn keeps_response(net: &Network, search: &PartSearch) -> Option<ResponseMatch> {
    let sweep = net.sweep(search.cfg).ok()?;
    let matched = response_match(search.ideal, &sweep, search.req);
    matched.equivalent().then_some(matched)
}

/// Try one commercial value at one capacitor position.
fn trial_with_cap(net: &Network, i: usize, value: f64, search: &PartSearch) -> Network {
    let mut trial = net.clone();
    trial.branches[i] = with_value(&trial.branches[i], value, true);
    if search.opts.optimize {
        compensate_plain_inductors(
            &mut trial,
            search.ideal,
            search.req,
            search.cfg,
            search.opts,
        );
    }
    trial
}

/// Put a commercial value back at every position that lost it, when the
/// value keeps the response. Values are tried nearest first, so the nearest
/// value that works is the one that comes back.
fn repair_caps(
    net: &mut Network,
    search: &PartSearch,
    commercial: &mut [bool],
    reasons: &mut [Option<String>],
) -> bool {
    let mut repaired = false;
    for i in 0..net.branches.len() {
        if commercial[i] || search.cap_values[i].is_empty() {
            continue;
        }
        for &value in &search.cap_values[i] {
            let trial = trial_with_cap(net, i, value, search);
            if keeps_response(&trial, search).is_some() {
                *net = trial;
                commercial[i] = true;
                reasons[i] = None;
                repaired = true;
                break;
            }
        }
    }
    repaired
}

/// Move a commercial capacitor to a nearer value when the response allows it.
///
/// The optimiser picks by response cost, which can prefer a value farther
/// from the calculated one. A buyer would rather have the nearest value that
/// works. A value is accepted only when it is nearer than the current one, so
/// every change lowers the distance.
fn prefer_nearest_capacitors(net: &mut Network, search: &PartSearch, commercial: &[bool]) -> bool {
    let mut moved = false;
    // The branch is replaced while its index is in use, so an iterator would
    // borrow the vector twice.
    #[allow(clippy::needless_range_loop)]
    for i in 0..net.branches.len() {
        if !commercial[i] || search.cap_values[i].is_empty() {
            continue;
        }
        let Some((current, true)) = tunable_value(&net.branches[i]) else {
            continue;
        };
        let current_distance = closeness(current, search.calculated[i]);
        for &value in &search.cap_values[i] {
            if closeness(value, search.calculated[i]) >= current_distance - 1e-12 {
                break;
            }
            let trial = trial_with_cap(net, i, value, search);
            if keeps_response(&trial, search).is_some() {
                *net = trial;
                moved = true;
                break;
            }
        }
    }
    moved
}

/// Choose values, preferring real inventory capacitors that can take the stress.
///
/// `stock` is the user's capacitor inventory plus any catalogue parts. When
/// `opts.prefer_stock_parts` is set, each capacitor branch gets up to
/// [`MAX_CAP_CANDIDATES`] commercial values between half and twice the
/// calculated value whose voltage rating covers the estimated peak voltage plus
/// the design margin. Parts rated far above the lowest usable rating are
/// dropped, so a low-power filter gets a low-voltage part when one fits. The
/// plain coils are re-tuned to keep the response. If no part qualifies, or no
/// set of parts keeps the response, the branch keeps its calculated value and a
/// warning says why. E-series values are used when the stock is empty or the
/// stress estimate fails.
pub fn realize_with_stock(
    synth: &Synthesis,
    opts: &RealizeOptions,
    stock: &[CapacitorPart],
    conditions: Option<&PowerConditions>,
) -> Result<RealizedDesign> {
    realize_with_parts(synth, opts, stock, &[], conditions)
}

/// Like [`realize_with_stock`], with the inventoried inductors that can be
/// used for a branch. A plain inductor accepts a stocked coil inside the
/// search window. A resonator coil must match the tuned value exactly, because
/// a different value would move the resonance.
///
/// An inductor position with no matching stocked coil becomes a manual-wound
/// position: the build list names it and points at the winding designer.
pub fn realize_with_parts(
    synth: &Synthesis,
    opts: &RealizeOptions,
    stock: &[CapacitorPart],
    stock_inductors: &[Part],
    conditions: Option<&PowerConditions>,
) -> Result<RealizedDesign> {
    let req = &synth.requirements;
    let cfg = synth.sweep;
    let ideal_net = synth.network.clone();
    let ideal_sweep = ideal_net.sweep(&cfg)?;
    let ideal_metrics = synth.metrics.clone();

    let mut net = ideal_net.clone();
    let mut warnings: Vec<String> = Vec::new();

    // Voltage each capacitor branch must survive. The estimate uses the ideal
    // network at the stated power; the value check below then only offers parts
    // with a rating above that figure.
    let cond = conditions.cloned().unwrap_or_default();
    let cutoff = if req.passband_high_hz > 0.0 {
        req.passband_high_hz
    } else {
        req.passband_low_hz
    };
    let f_lo = if req.passband_low_hz > 0.0 {
        req.passband_low_hz
    } else {
        cutoff * 0.8
    };
    let f_hi = if req.passband_high_hz > 0.0 {
        req.passband_high_hz
    } else {
        cutoff * 1.2
    };
    let stress = power::analyze(&ideal_net, &cond, f_lo, f_hi, &[]).ok();
    let margin = 1.0 + cond.design_margin_pct.max(0.0) / 100.0;
    let required_v = |designator: &str| -> Option<f64> {
        let report = stress.as_ref()?;
        let branch = report
            .branches
            .iter()
            .find(|b| b.designator == designator)?;
        Some(branch.v_peak * margin)
    };
    // Without a stress estimate no part can be shown to work, so fall back to
    // E-series values rather than guess.
    let stock_ok = opts.prefer_stock_parts && !stock.is_empty() && stress.is_some();
    if opts.prefer_stock_parts && !stock.is_empty() && stress.is_none() {
        warnings.push(
            "The power estimate did not run, so no real parts were chosen. Check the passband edges."
                .to_string(),
        );
    }
    // Every commercial value for a position, nearest first. The final gate may
    // need a value other than the one the optimiser liked best.
    let mut cap_values: Vec<Vec<f64>> = vec![Vec::new(); net.branches.len()];
    // Why a capacitor position has no commercial part. The text becomes a
    // notice, so the calculated value is never mistaken for a bought part.
    let mut cap_reason: Vec<Option<String>> = vec![None; net.branches.len()];

    // Candidate lists per branch. Capacitors come first so the coils know
    // whether they may be re-tuned to compensate for a commercial value.
    let mut candidate_lists: Vec<Vec<Combo>> = vec![Vec::new(); net.branches.len()];
    for i in 0..net.branches.len() {
        let b = &net.branches[i];
        let (value, is_cap) = match tunable_value(b) {
            Some(v) => v,
            None => continue,
        };
        if !is_cap {
            continue;
        }
        let list = if stock_ok {
            let need_v = required_v(&b.designator).unwrap_or(0.0);
            let values = commercial_cap_values(stock, value, need_v);
            if values.is_empty() {
                cap_reason[i] = Some(format!(
                    "no commercial capacitor rated for at least {:.0} V is between {} and {}",
                    need_v,
                    crate::units::format_si(value / COMMERCIAL_WINDOW, "F", 4),
                    crate::units::format_si(value * COMMERCIAL_WINDOW, "F", 4)
                ));
                // Keep the calculated value. The user asked for the original
                // number when no bought part can do the job.
                vec![combo_at(value, value)]
            } else {
                let combos: Vec<Combo> = values.iter().map(|v| combo_at(*v, value)).collect();
                cap_values[i] = values;
                combos
            }
        } else {
            standards::candidates(
                opts.series,
                value,
                opts.tolerance_frac,
                opts.allow_combinations,
                18,
            )
        };
        candidate_lists[i] = list;
    }

    let compensation_active = stock_ok && opts.optimize && cap_values.iter().any(|v| !v.is_empty());

    for (i, slot) in candidate_lists
        .iter_mut()
        .enumerate()
        .take(net.branches.len())
    {
        let b = &net.branches[i];
        let (value, is_cap) = match tunable_value(b) {
            Some(v) => v,
            None => continue,
        };
        if is_cap {
            continue;
        }
        let list = if opts.round_inductors {
            standards::candidates(opts.series, value, opts.tolerance_frac, false, 18)
        } else {
            // A stocked coil inside the search window is a real choice. When
            // a commercial capacitor is in use, a hand-wound coil may take
            // any value in the compensation window instead.
            let mut stock_values: Vec<f64> = if opts.prefer_stock_parts {
                stock_inductors
                    .iter()
                    .filter_map(|p| p.values.first().copied())
                    .filter(|v| *v > 0.0 && (*v - value).abs() <= value * opts.tolerance_frac)
                    .collect()
            } else {
                Vec::new()
            };
            stock_values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            stock_values.dedup_by(|a, b| same_value(*a, *b));
            let mut values = stock_values;
            if compensation_active {
                values.extend(inductor_grid(value));
                values.push(value);
            } else if values.is_empty() {
                // A hand-wound inductor is wound to the calculated value: do not
                // snap it to a preferred number unless the user asked for it.
                values.push(value);
            }
            values.sort_by(|a, b| {
                closeness(*a, value)
                    .partial_cmp(&closeness(*b, value))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            values.dedup_by(|a, b| same_value(*a, *b));
            values.into_iter().map(|v| combo_at(v, value)).collect()
        };
        *slot = list;
    }

    for (i, list) in candidate_lists.iter().enumerate().take(net.branches.len()) {
        if list.is_empty() {
            if let Some((value, _)) = tunable_value(&net.branches[i]) {
                warnings.push(format!(
                    "{}: no {} value is within {:.0} % of {}. The next preferred value is far away; check the value range.",
                    net.branches[i].designator,
                    opts.series.label(),
                    opts.tolerance_frac * 100.0,
                    standards::fmt(value)
                ));
            }
        }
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
        let passes = if compensation_active {
            opts.max_passes.max(6)
        } else {
            opts.max_passes
        };
        for _ in 0..passes {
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

    // A commercial value must keep the response. When the optimised network
    // is too far from the ideal, put capacitor positions back to their
    // calculated values. Try the most commercial parts first.
    let mut commercial_caps: Vec<bool> =
        cap_values.iter().map(|values| !values.is_empty()).collect();
    let mut final_match = response_match(&ideal_sweep, &net.sweep(&cfg)?, req);
    let mut choices_stale = false;
    // The calculated value per branch, used to rank commercial values.
    let calculated: Vec<f64> = synth
        .network
        .branches
        .iter()
        .map(|b| tunable_value(b).map(|(v, _)| v).unwrap_or(0.0))
        .collect();
    let variable_caps: Vec<usize> = (0..net.branches.len())
        .filter(|&i| {
            !cap_values[i].is_empty()
                && match (
                    tunable_value(&net.branches[i]),
                    tunable_value(&synth.network.branches[i]),
                ) {
                    (Some((a, true)), Some((b, true))) => (a - b).abs() > 1e-9 * b.abs().max(1e-18),
                    _ => false,
                }
        })
        .collect();
    if !variable_caps.is_empty() && !final_match.equivalent() {
        // Fewest commercial positions first; response cost picks among sets
        // with the same count. The cleanup pass then moves each value to the
        // nearest one that still keeps the response.
        let mut selected: Option<CapSet> = None;
        for count in (0..=variable_caps.len()).rev() {
            let mut best_at_count: Option<CapSet> = None;
            for mask in 0..(1usize << variable_caps.len()) {
                if mask.count_ones() as usize != count {
                    continue;
                }
                let mut trial = synth.network.clone();
                let mut flags: Vec<bool> =
                    cap_values.iter().map(|values| !values.is_empty()).collect();
                for &i in &variable_caps {
                    flags[i] = false;
                }
                for (bit, &i) in variable_caps.iter().enumerate() {
                    let use_commercial = mask & (1usize << bit) != 0;
                    flags[i] = use_commercial;
                    let value = if use_commercial {
                        tunable_value(&net.branches[i]).map(|(v, _)| v)
                    } else {
                        tunable_value(&synth.network.branches[i]).map(|(v, _)| v)
                    };
                    if let Some(value) = value {
                        trial.branches[i] = with_value(&trial.branches[i], value, true);
                    }
                }
                if count > 0 && opts.optimize {
                    compensate_plain_inductors(&mut trial, &ideal_sweep, req, &cfg, opts);
                }
                let sweep = match trial.sweep(&cfg) {
                    Ok(s) => s,
                    Err(_) => continue,
                };
                let m = response_match(&ideal_sweep, &sweep, req);
                if !m.equivalent() {
                    continue;
                }
                let cost = cost_of(&trial, &ideal_sweep, req, &cfg);
                let better = best_at_count.as_ref().is_none_or(|b| cost < b.cost);
                if better {
                    best_at_count = Some(CapSet {
                        network: trial,
                        matched: m,
                        commercial: flags,
                        cost,
                    });
                }
            }
            if let Some(best) = best_at_count {
                selected = Some(best);
                break;
            }
        }
        if let Some(best) = selected {
            net = best.network;
            final_match = best.matched;
            commercial_caps = best.commercial;
            best_cost = best.cost;
            choices_stale = true;
            for i in 0..net.branches.len() {
                if !cap_values[i].is_empty() && !commercial_caps[i] {
                    cap_reason[i] = Some(if let Some(v) = cap_values[i].first().copied() {
                        format!(
                            "no commercial value kept the response within {:.1} dB in the passband and {:.0} % at the edges. The nearest library value was {}, but it changed the filter behaviour",
                            MATCH_PASSBAND_DB,
                            MATCH_EDGE_PCT,
                            crate::units::format_si(v, "F", 4)
                        )
                    } else {
                        format!(
                            "no commercial value kept the response within {:.1} dB in the passband and {:.0} % at the edges",
                            MATCH_PASSBAND_DB, MATCH_EDGE_PCT
                        )
                    });
                }
            }
        }
    }

    // Clean up the accepted set. A position the gate put back gets every
    // library value tried on top of the set, nearest first. A commercial
    // position then moves to the nearest value that still keeps the response.
    // The passes feed each other, so repeat until neither changes.
    let search = PartSearch {
        ideal: &ideal_sweep,
        req,
        cfg: &cfg,
        opts,
        cap_values: &cap_values,
        calculated: &calculated,
    };
    for _ in 0..=MAX_CAP_CANDIDATES {
        let moved = prefer_nearest_capacitors(&mut net, &search, &commercial_caps);
        let repaired = repair_caps(&mut net, &search, &mut commercial_caps, &mut cap_reason);
        if moved || repaired {
            choices_stale = true;
            final_match = response_match(&ideal_sweep, &net.sweep(&cfg)?, req);
            best_cost = cost_of(&net, &ideal_sweep, req, &cfg);
        }
        if !moved && !repaired {
            break;
        }
    }
    if choices_stale {
        // The repaired or reverted network uses one value per branch, so the
        // descriptions must match it rather than an earlier combination.
        for (i, choice) in choices.iter_mut().enumerate().take(net.branches.len()) {
            if let Some((value, _)) = tunable_value(&net.branches[i]) {
                *choice = Some(combo_at(value, value));
            }
        }
    }

    // Attach parts and build the comparison table. The loop mutates the branch
    // it indexes, so it cannot hold an iterator over the same vector.
    let mut chosen = Vec::new();
    let mut stock_count = 0usize;
    let mut cap_count = 0usize;
    let mut inductor_count = 0usize;
    let mut inductor_stock_count = 0usize;
    let mut manual_inductors: Vec<String> = Vec::new();
    let mut cap_notes: Vec<String> = Vec::new();
    let mut compensation_notes: Vec<String> = Vec::new();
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
        let mut part = make_part(kind, &combo, tol);

        let mut chosen_stock: Option<String> = None;
        let mut alternatives: Vec<PartChoice> = Vec::new();
        let mut chosen_inductor: Option<String> = None;
        let mut inductor_alternatives: Vec<PartChoice> = Vec::new();
        if is_cap {
            cap_count += 1;
            if commercial_caps[i] {
                let need_v = required_v(&net.branches[i].designator).unwrap_or(0.0);
                let mut matches: Vec<&CapacitorPart> = stock
                    .iter()
                    .filter(|p| same_value(p.value_f, value_now) && cap_fits(p, need_v))
                    .collect();
                matches.sort_by(|a, b| {
                    a.voltage_v
                        .unwrap_or(f64::INFINITY)
                        .partial_cmp(&b.voltage_v.unwrap_or(f64::INFINITY))
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                if let Some(cap) = matches.first() {
                    part.part_id = Some(cap.id.clone());
                    if !cap.label.is_empty() {
                        part.label = cap.label.clone();
                    }
                    part.voltage_v = cap.voltage_v;
                    part.current_a = cap.irms_a;
                    part.tolerance_pct = cap.tolerance_pct;
                    part.provenance = cap.provenance;
                    if let Some(esr) = cap.esr_ohm {
                        part.details.insert("esr_ohm".into(), format!("{esr}"));
                    }
                    if let Some(src) = &cap.source {
                        part.details.insert("source".into(), src.clone());
                    }
                    if let Some(note) = &cap.notes {
                        part.details.insert("notes".into(), note.clone());
                    }
                    chosen_stock = Some(cap.id.clone());
                    stock_count += 1;
                    let need = required_v(&net.branches[i].designator).unwrap_or(0.0);
                    let rating = cap.voltage_v.unwrap_or(0.0);
                    if rating > need.max(1.0) * OVER_SPECIFIED_RATIO {
                        let volt =
                            |v: f64| crate::units::format_si(v, "V", if v >= 1e3 { 1 } else { 0 });
                        warnings.push(format!(
                            "{}: {} is rated {}, but the estimated stress with the design margin is only {}. The chosen part is over-specified. Check the part list before you buy.",
                            net.branches[i].designator,
                            cap.id,
                            volt(rating),
                            volt(need)
                        ));
                    }
                    if (value_now - ideal).abs() > 1e-9 * ideal.abs().max(1e-18) {
                        let unit = "F";
                        cap_notes.push(format!(
                            "{}: calculated {}, using {} {} ({}).",
                            net.branches[i].designator,
                            crate::units::format_si(ideal, unit, 4),
                            cap.id,
                            cap.label,
                            if ideal > 0.0 {
                                format!("{:+.2} %", 100.0 * (value_now - ideal) / ideal)
                            } else {
                                "0.00 %".to_string()
                            }
                        ));
                    }
                    if cap.technology == CapTechnology::RfCeramic {
                        warnings.push(format!(
                            "{}: {} is not NP0 or silver mica. Its capacitance changes with temperature; check the drift before you build.",
                            net.branches[i].designator, cap.id
                        ));
                    }
                }
            }
            if stock_ok {
                // Every capacitor that has the same value and can take the
                // stress is a valid choice for this position. The UI shows a
                // drop-down when there is more than one. The voltage band rule
                // is the same as the automatic pick: do not offer a doorknob
                // when a low-voltage part can do the job.
                let need_v = required_v(&net.branches[i].designator).unwrap_or(0.0);
                let matching = voltage_band(
                    stock
                        .iter()
                        .filter(|p| same_value(p.value_f, value_now) && cap_fits(p, need_v))
                        .collect(),
                );
                let mut seen: Vec<&str> = Vec::new();
                for candidate in matching {
                    if seen.contains(&candidate.id.as_str()) {
                        continue;
                    }
                    seen.push(candidate.id.as_str());
                    alternatives.push(choice_from_capacitor(candidate));
                }
                alternatives.sort_by(|a, b| {
                    a.label
                        .to_lowercase()
                        .cmp(&b.label.to_lowercase())
                        .then_with(|| {
                            a.voltage_v
                                .unwrap_or(f64::INFINITY)
                                .partial_cmp(&b.voltage_v.unwrap_or(f64::INFINITY))
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                });
            }
        } else {
            inductor_count += 1;
            let matches: Vec<&Part> = if opts.prefer_stock_parts {
                stock_inductors
                    .iter()
                    .filter(|p| {
                        p.values
                            .first()
                            .copied()
                            .map(|v| same_value(v, value_now))
                            .unwrap_or(false)
                    })
                    .collect()
            } else {
                Vec::new()
            };
            if let Some(stock_part) = matches.first() {
                chosen_stock = stock_part.part_id.clone();
                part = stock_coil(stock_part, value_now);
                inductor_stock_count += 1;
                for candidate in matches {
                    alternatives.push(choice_from_inductor(candidate));
                }
            } else {
                part = manual_coil(value_now, opts.inductor_tolerance_pct);
                manual_inductors.push(net.branches[i].designator.clone());
            }
            if (value_now - ideal).abs() > 0.001 * ideal.abs().max(1e-18) {
                compensation_notes.push(format!(
                    "{}: adjusted from {} to {} ({}).",
                    net.branches[i].designator,
                    crate::units::format_si(ideal, "H", 4),
                    crate::units::format_si(value_now, "H", 4),
                    if ideal > 0.0 {
                        format!("{:+.2} %", 100.0 * (value_now - ideal) / ideal)
                    } else {
                        "0.00 %".to_string()
                    }
                ));
            }
        }
        // A resonator has two parts: `part` is the capacitor, and the coil
        // sits beside it. Use a stocked coil only when its value is exact;
        // changing it would move the resonance.
        if matches!(
            net.branches[i].kind,
            ElementKind::SeriesLc | ElementKind::ParallelLc
        ) {
            inductor_count += 1;
            let ideal_l = synth
                .network
                .branches
                .get(i)
                .and_then(|b| b.l_series.or(b.l_parallel));
            let now_l = net.branches[i].l_series.or(net.branches[i].l_parallel);
            if let (Some(ideal_l), Some(now_l)) = (ideal_l, now_l) {
                if (now_l - ideal_l).abs() > 0.001 * ideal_l.abs().max(1e-18) {
                    compensation_notes.push(format!(
                        "{}: coil adjusted from {} to {} to keep the resonance ({}).",
                        net.branches[i].designator,
                        crate::units::format_si(ideal_l, "H", 4),
                        crate::units::format_si(now_l, "H", 4),
                        if ideal_l > 0.0 {
                            format!("{:+.2} %", 100.0 * (now_l - ideal_l) / ideal_l)
                        } else {
                            "0.00 %".to_string()
                        }
                    ));
                }
            }
            if let Some(coil_value) = now_l {
                let matches: Vec<&Part> = if opts.prefer_stock_parts {
                    stock_inductors
                        .iter()
                        .filter(|p| {
                            p.values
                                .first()
                                .copied()
                                .map(|v| same_value(v, coil_value))
                                .unwrap_or(false)
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                if let Some(stock_part) = matches.first() {
                    chosen_inductor = stock_part.part_id.clone();
                    inductor_stock_count += 1;
                    for candidate in &matches {
                        inductor_alternatives.push(choice_from_inductor(candidate));
                    }
                    net.branches[i].set_inductor_part(stock_coil(stock_part, coil_value));
                } else {
                    manual_inductors.push(net.branches[i].designator.clone());
                    net.branches[i]
                        .set_inductor_part(manual_coil(coil_value, opts.inductor_tolerance_pct));
                }
            }
        }
        net.branches[i].set_part(part);
        let calculated_only = is_cap && stock_ok && chosen_stock.is_none();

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
            part_id: chosen_stock,
            alternatives,
            calculated_only,
            inductor_part_id: chosen_inductor,
            inductor_alternatives,
        });
    }

    let realized_sweep = net.sweep(&cfg)?;
    let metrics = FilterMetrics::evaluate(&realized_sweep, req).ok_or_else(|| {
        Error::Synthesis(
            "Cannot evaluate the realisable network: the sweep misses the passband.".into(),
        )
    })?;

    let mut deviations = Vec::new();
    // A low-pass has one edge, a high-pass has the other, and a band filter
    // has two. Never print a NaN for an edge that does not exist.
    if let (Some(a), Some(b)) = (ideal_metrics.cutoff_low_hz, metrics.cutoff_low_hz) {
        deviations.push(format!(
            "Lower -3 dB edge: ideal {:.4} MHz, built {:.4} MHz",
            a / 1e6,
            b / 1e6
        ));
    }
    if let (Some(a), Some(b)) = (ideal_metrics.cutoff_high_hz, metrics.cutoff_high_hz) {
        deviations.push(format!(
            "Upper -3 dB edge: ideal {:.4} MHz, built {:.4} MHz",
            a / 1e6,
            b / 1e6
        ));
    }
    deviations.push(format!(
        "Worst -3 dB edge shift: {:.2} %",
        final_match.cutoff_shift_pct
    ));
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
    if final_match.passband_max_delta_db.is_finite() {
        deviations.push(format!(
            "Passband match: worst point {:.2} dB from the ideal response.",
            final_match.passband_max_delta_db
        ));
    }

    if opts.prefer_stock_parts && stock.is_empty() && cap_count > 0 {
        warnings.push(
            "Real parts are preferred, but no capacitor is in the inventory or the \
             catalogue. E-series values are used. Add parts in Components > Capacitor library."
                .to_string(),
        );
    } else if stock_count > 0 {
        deviations.push(format!(
            "Commercial capacitors: {} of {} positions use a library part.{}",
            stock_count,
            cap_count,
            if compensation_notes.is_empty() {
                ""
            } else {
                " The coils are adjusted to keep the response."
            }
        ));
        deviations.extend(cap_notes);
        deviations.extend(compensation_notes);
    } else if stock_ok && cap_count > 0 && cap_values.iter().any(|v| !v.is_empty()) {
        // At least one position had a candidate and none could be used. If no
        // position had a candidate, the per-position reasons are enough.
        warnings.push(format!(
            "No commercial capacitor kept the response within {:.1} dB in the passband and {:.0} % at the edges. The calculated values are shown.",
            MATCH_PASSBAND_DB, MATCH_EDGE_PCT
        ));
    }
    for (i, reason) in cap_reason.iter().enumerate() {
        if let Some(reason) = reason {
            let value = tunable_value(&net.branches[i])
                .map(|(v, _)| v)
                .unwrap_or(0.0);
            warnings.push(format!(
                "{}: {}. The calculated value {} is kept. Use a custom part or a series/parallel combination.",
                net.branches[i].designator,
                reason,
                crate::units::format_si(value, "F", 4)
            ));
        }
    }
    if !manual_inductors.is_empty() {
        warnings.push(format!(
            "{}: no stocked inductor matches the tuned value. These positions are manual \
             wound; open Components > Inductor design to get the turns for your core.",
            manual_inductors.join(", ")
        ));
    }
    if inductor_stock_count > 0 {
        deviations.push(format!(
            "Stocked coils: {} of {} inductors use a stocked part.",
            inductor_stock_count, inductor_count
        ));
    }
    if metrics.stopband_min_attenuation_db + 0.5 < ideal_metrics.stopband_min_attenuation_db {
        warnings.push(format!(
            "The buildable values cost {:.1} dB of stopband rejection compared with the ideal network.",
            ideal_metrics.stopband_min_attenuation_db - metrics.stopband_min_attenuation_db
        ));
    }

    let pass_miss = (-metrics.passband_min_gain_db - req.effective_ripple_db()).max(0.0);
    let stop_miss = (req.stopband_attenuation_db - metrics.stopband_min_attenuation_db).max(0.0);
    Ok(RealizedDesign {
        meets_spec: metrics.meets(req),
        spec_miss_db: pass_miss.max(stop_miss),
        network: net,
        metrics,
        ideal_metrics,
        chosen,
        deviations,
        warnings,
        sweep: cfg,
        cost: best_cost,
        passband_max_delta_db: final_match.passband_max_delta_db,
        commercial_capacitors: stock_count,
        capacitor_count: cap_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capacitor::CapacitorPart;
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

    fn stock_at_ideal_values(s: &Synthesis, voltage_v: f64) -> Vec<CapacitorPart> {
        use crate::capacitor::CapTechnology;
        s.network
            .branches
            .iter()
            .filter_map(|b| {
                b.c_series.map(|c| {
                    let mut p = CapacitorPart::new(
                        format!("STK-{}", b.designator),
                        c,
                        CapTechnology::SilverMica,
                    );
                    p.label = format!("STK-{} {:.0} pF", b.designator, c * 1e12);
                    p.voltage_v = Some(voltage_v);
                    p.source = Some("https://www.cde.com/resources/catalogs/STD-DIPPED.pdf".into());
                    p
                })
            })
            .collect()
    }

    fn cap_count(r: &RealizedDesign) -> usize {
        r.network
            .branches
            .iter()
            .filter(|b| b.kind == ElementKind::Capacitor)
            .count()
    }

    #[test]
    fn stock_parts_are_preferred_when_they_fit() {
        let s = synthesize(&spec()).unwrap();
        let stock = stock_at_ideal_values(&s, 500.0);
        let r = realize_with_stock(&s, &RealizeOptions::default(), &stock, None).unwrap();
        let used: Vec<&str> = r
            .chosen
            .iter()
            .filter_map(|c| c.part_id.as_deref())
            .collect();
        assert_eq!(used.len(), cap_count(&r), "every capacitor needs a part");
        assert!(used.iter().all(|id| id.starts_with("STK-")));
        assert!(r
            .deviations
            .iter()
            .any(|d| d.contains("Commercial capacitors")));
        let branch = r
            .network
            .branches
            .iter()
            .find(|b| b.part.as_ref().and_then(|p| p.part_id.as_ref()).is_some())
            .unwrap();
        let part = branch.part.as_ref().unwrap();
        assert_eq!(part.voltage_v, Some(500.0));
        assert!(part.details.get("source").unwrap().starts_with("https://"));
    }

    fn stock_scaled(s: &Synthesis, scale: f64, voltage_v: f64, prefix: &str) -> Vec<CapacitorPart> {
        use crate::capacitor::CapTechnology;
        s.network
            .branches
            .iter()
            .filter_map(|b| {
                b.c_series.map(|c| {
                    let mut p = CapacitorPart::new(
                        format!("{prefix}-{}", b.designator),
                        c * scale,
                        CapTechnology::SilverMica,
                    );
                    p.label = format!("{prefix}-{}", b.designator);
                    p.voltage_v = Some(voltage_v);
                    p.source = Some("https://www.cde.com/resources/catalogs/STD-DIPPED.pdf".into());
                    p
                })
            })
            .collect()
    }

    #[test]
    fn low_power_design_avoids_a_doorknob_when_a_lower_voltage_part_fits() {
        let s = synthesize(&spec()).unwrap();
        let mut stock = stock_scaled(&s, 1.10, 500.0, "LOW");
        stock.extend(stock_scaled(&s, 1.0, 15_000.0, "HIGH"));
        let cold = PowerConditions {
            forward_power_w: 10.0,
            ..Default::default()
        };
        let r = realize_with_stock(&s, &RealizeOptions::default(), &stock, Some(&cold)).unwrap();
        let used: Vec<&str> = r
            .chosen
            .iter()
            .filter_map(|c| c.part_id.as_deref())
            .collect();
        assert_eq!(used.len(), cap_count(&r), "every capacitor needs a part");
        assert!(
            used.iter().all(|id| id.starts_with("LOW-")),
            "a 15 kV part was chosen at 10 W: {used:?}"
        );
        assert!(
            !r.warnings.iter().any(|w| w.contains("over-specified")),
            "warnings: {:?}",
            r.warnings
        );
    }

    fn catalogue_parts() -> Vec<CapacitorPart> {
        crate::capacitor_catalog::parts()
            .iter()
            .map(crate::capacitor_catalog::capacitor_part)
            .collect()
    }

    #[test]
    fn catalogue_hf_design_uses_low_voltage_parts() {
        let s = synthesize(&spec()).unwrap();
        let cond = PowerConditions {
            forward_power_w: 100.0,
            ..Default::default()
        };
        let r = realize_with_stock(
            &s,
            &RealizeOptions::default(),
            &catalogue_parts(),
            Some(&cond),
        )
        .unwrap();
        let used: Vec<(String, f64)> = r
            .chosen
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                c.part_id.as_ref().map(|id| {
                    (
                        id.clone(),
                        r.network.branches[i]
                            .part
                            .as_ref()
                            .and_then(|p| p.voltage_v)
                            .unwrap_or(0.0),
                    )
                })
            })
            .collect();
        assert_eq!(used.len(), cap_count(&r), "every capacitor needs a part");
        assert!(
            used.iter().all(|(_, v)| *v <= 3600.0),
            "a low-power HF design should not use a 15 kV part: {used:?}"
        );
    }

    #[test]
    fn catalogue_vhf_qrp_flags_a_doorknob_when_it_is_the_only_fit() {
        let mut vhf = spec();
        vhf.passband_high_hz = 144e6;
        vhf.stopband_low_hz = Some(288e6);
        vhf.order = None;
        let s = synthesize(&vhf).unwrap();
        let cond = PowerConditions {
            forward_power_w: 5.0,
            ..Default::default()
        };
        let r = realize_with_stock(
            &s,
            &RealizeOptions::default(),
            &catalogue_parts(),
            Some(&cond),
        )
        .unwrap();
        for (i, c) in r.chosen.iter().enumerate() {
            let rating = r.network.branches[i]
                .part
                .as_ref()
                .and_then(|p| p.voltage_v)
                .unwrap_or(0.0);
            if rating > 10_000.0 {
                assert!(
                    r.warnings
                        .iter()
                        .any(|w| w.starts_with(&c.designator) && w.contains("over-specified")),
                    "{} with {rating} V has no warning: {:?}",
                    c.designator,
                    r.warnings
                );
            }
        }
    }

    #[test]
    fn a_branch_with_no_real_part_keeps_the_calculated_value() {
        let s = synthesize(&spec()).unwrap();
        // Parts far outside the commercial window: no part may be chosen and
        // the calculated value must be shown, not an E-series replacement.
        let stock = stock_scaled(&s, 4.0, 500.0, "FAR");
        let r = realize_with_stock(&s, &RealizeOptions::default(), &stock, None).unwrap();
        assert!(
            r.chosen.iter().all(|c| c.part_id.is_none()),
            "no far part may be chosen"
        );
        for c in r.chosen.iter().filter(|c| c.unit == "F") {
            assert!(
                c.calculated_only,
                "{} must say it is calculated",
                c.designator
            );
            assert!(
                (c.chosen_value - c.ideal_value).abs() <= 1e-12 * c.ideal_value,
                "{} changed from its calculated value",
                c.designator
            );
        }
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains("no commercial capacitor")),
            "warnings: {:?}",
            r.warnings
        );
        assert!(
            r.warnings.iter().any(|w| w.contains("calculated value")),
            "warnings: {:?}",
            r.warnings
        );
    }

    #[test]
    fn a_part_far_above_the_stress_is_flagged() {
        let s = synthesize(&spec()).unwrap();
        let stock = stock_at_ideal_values(&s, 15_000.0);
        let cold = PowerConditions {
            forward_power_w: 10.0,
            ..Default::default()
        };
        let r = realize_with_stock(&s, &RealizeOptions::default(), &stock, Some(&cold)).unwrap();
        assert_eq!(
            r.chosen.iter().filter(|c| c.part_id.is_some()).count(),
            cap_count(&r)
        );
        assert!(
            r.warnings.iter().any(|w| w.contains("over-specified")),
            "warnings: {:?}",
            r.warnings
        );
    }

    #[test]
    fn stock_parts_with_a_low_rating_are_rejected_at_high_power() {
        let s = synthesize(&spec()).unwrap();
        let stock = stock_at_ideal_values(&s, 500.0);
        let hot = PowerConditions {
            forward_power_w: 1500.0,
            ..PowerConditions::default()
        };
        let r = realize_with_stock(&s, &RealizeOptions::default(), &stock, Some(&hot)).unwrap();
        let used: Vec<&str> = r
            .chosen
            .iter()
            .filter_map(|c| c.part_id.as_deref())
            .collect();
        assert!(
            used.is_empty(),
            "500 V parts must not be used at 1500 W: {used:?}"
        );
        assert!(r.warnings.iter().any(|w| w.contains("rated for")));
    }

    #[test]
    fn stock_is_ignored_when_the_option_is_off() {
        let s = synthesize(&spec()).unwrap();
        let stock = stock_at_ideal_values(&s, 500.0);
        let opts = RealizeOptions {
            prefer_stock_parts: false,
            ..Default::default()
        };
        let r = realize_with_stock(&s, &opts, &stock, None).unwrap();
        assert!(r.chosen.iter().all(|c| c.part_id.is_none()));
    }

    fn stock_at_ideal_values_twice(
        s: &Synthesis,
        prefixes: [&str; 2],
        voltage_v: f64,
    ) -> Vec<CapacitorPart> {
        use crate::capacitor::CapTechnology;
        let mut out = Vec::new();
        for b in &s.network.branches {
            let Some(c) = b.c_series else { continue };
            for prefix in prefixes {
                let mut p = CapacitorPart::new(
                    format!("{prefix}-{}", b.designator),
                    c,
                    CapTechnology::SilverMica,
                );
                p.label = format!("{prefix} {} {:.0} pF", b.designator, c * 1e12);
                p.voltage_v = Some(voltage_v);
                p.source = Some("https://www.cde.com/resources/catalogs/STD-DIPPED.pdf".into());
                out.push(p);
            }
        }
        out
    }

    fn stock_inductors_for(s: &Synthesis, prefix: &str, voltage_v: Option<f64>) -> Vec<Part> {
        s.network
            .branches
            .iter()
            .filter(|b| b.kind == ElementKind::Inductor)
            .filter_map(|b| {
                b.l_series.map(|l| {
                    let mut p =
                        Part::new(PartKind::Inductor, format!("{prefix} {:.3} uH", l * 1e6), l);
                    p.part_id = Some(format!("{prefix}-{}", b.designator));
                    p.voltage_v = voltage_v;
                    p
                })
            })
            .collect()
    }

    #[test]
    fn a_stocked_inductor_is_used_when_its_value_matches() {
        let s = synthesize(&spec()).unwrap();
        let coils = stock_inductors_for(&s, "STOCK", None);
        let r = realize_with_parts(&s, &RealizeOptions::default(), &[], &coils, None).unwrap();
        let inductors: Vec<&ChosenPart> = r.chosen.iter().filter(|c| c.unit == "H").collect();
        assert!(!inductors.is_empty());
        for c in inductors {
            assert!(
                c.part_id.as_deref().unwrap_or("").starts_with("STOCK-"),
                "{} did not use the stocked coil",
                c.designator
            );
            assert!(!c.alternatives.is_empty());
            for choice in &c.alternatives {
                assert!(choice.part_id.starts_with("STOCK-"));
                assert!((choice.value - c.chosen_value).abs() < 1e-18);
            }
        }
        assert!(
            r.deviations
                .iter()
                .any(|d| d.contains("inductors use a stocked part")),
            "deviations: {:?}",
            r.deviations
        );
        assert!(!r.warnings.iter().any(|w| w.contains("manual wound")));
    }

    #[test]
    fn a_stocked_inductor_inside_the_window_is_chosen() {
        let s = synthesize(&spec()).unwrap();
        let coils: Vec<Part> = stock_inductors_for(&s, "NEAR", None)
            .into_iter()
            .map(|mut p| {
                let value = p.values[0] * 1.10;
                p.values = vec![value];
                p.part_id = p.part_id.map(|id| format!("{id}-110"));
                p
            })
            .collect();
        let r = realize_with_parts(&s, &RealizeOptions::default(), &[], &coils, None).unwrap();
        for c in r.chosen.iter().filter(|c| c.unit == "H") {
            assert!(
                c.part_id.as_deref().unwrap_or("").starts_with("NEAR-"),
                "{} did not use the nearby stocked coil",
                c.designator
            );
            assert!(
                (c.chosen_value - c.ideal_value).abs() / c.ideal_value > 0.05,
                "{} kept the ideal value instead of the stock value",
                c.designator
            );
        }
        assert!(!r.warnings.iter().any(|w| w.contains("manual wound")));
    }

    #[test]
    fn an_inductor_without_a_stocked_match_is_manual_wound() {
        let s = synthesize(&spec()).unwrap();
        let r = realize(&s, &RealizeOptions::default()).unwrap();
        let mut checked = 0;
        for (i, c) in r.chosen.iter().enumerate() {
            if c.unit != "H" {
                continue;
            }
            checked += 1;
            let part = r.network.branches[i]
                .part
                .as_ref()
                .expect("manual-wound part");
            assert_eq!(
                part.details.get("winding").map(String::as_str),
                Some("manual")
            );
            assert!(part.part_id.is_none());
            assert!(part.label.contains("Manual wound"));
            assert!(c.part_id.is_none());
        }
        assert!(checked > 0);
        assert!(
            r.warnings.iter().any(|w| w.contains("manual wound")),
            "warnings: {:?}",
            r.warnings
        );
    }

    #[test]
    fn a_capacitor_position_lists_every_matching_maker() {
        let s = synthesize(&spec()).unwrap();
        let stock = stock_at_ideal_values_twice(&s, ["ATC", "CDE"], 500.0);
        let r = realize_with_stock(&s, &RealizeOptions::default(), &stock, None).unwrap();
        let caps: Vec<&ChosenPart> = r.chosen.iter().filter(|c| c.unit == "F").collect();
        assert!(!caps.is_empty());
        for c in caps {
            assert!(
                c.alternatives.len() >= 2,
                "{}: {:?}",
                c.designator,
                c.alternatives
            );
            assert!(
                c.alternatives.iter().any(|a| a.part_id.starts_with("ATC")),
                "{} has no ATC part",
                c.designator
            );
            assert!(
                c.alternatives.iter().any(|a| a.part_id.starts_with("CDE")),
                "{} has no CDE part",
                c.designator
            );
            for a in &c.alternatives {
                assert_eq!(a.unit, "F");
                assert!((a.value - c.chosen_value).abs() < 1e-18);
                assert!(a.voltage_v.unwrap() >= 500.0);
            }
        }
    }

    #[test]
    fn a_low_power_choice_does_not_offer_a_doorknob() {
        let s = synthesize(&spec()).unwrap();
        let mut stock = stock_at_ideal_values_twice(&s, ["LOW", "LOW2"], 500.0);
        stock.extend(stock_at_ideal_values_twice(&s, ["HIGH", "HIGH2"], 15_000.0));
        let cold = PowerConditions {
            forward_power_w: 10.0,
            ..Default::default()
        };
        let r = realize_with_stock(&s, &RealizeOptions::default(), &stock, Some(&cold)).unwrap();
        for c in r.chosen.iter().filter(|c| c.unit == "F") {
            assert!(
                c.alternatives.len() >= 2,
                "{} has too few choices",
                c.designator
            );
            for a in &c.alternatives {
                assert!(
                    a.voltage_v.unwrap_or(0.0) <= 2000.0,
                    "{} offered {} V at 10 W",
                    c.designator,
                    a.voltage_v.unwrap_or(0.0)
                );
            }
        }
    }

    #[test]
    fn capacitor_choices_respect_the_stress_rating() {
        let s = synthesize(&spec()).unwrap();
        let mut stock = stock_at_ideal_values_twice(&s, ["LOW", "LOW2"], 500.0);
        stock.extend(stock_at_ideal_values_twice(&s, ["HIGH", "HIGH2"], 15_000.0));
        let hot = PowerConditions {
            forward_power_w: 1500.0,
            ..Default::default()
        };
        let r = realize_with_stock(&s, &RealizeOptions::default(), &stock, Some(&hot)).unwrap();
        let caps: Vec<&ChosenPart> = r.chosen.iter().filter(|c| c.unit == "F").collect();
        assert!(!caps.is_empty());
        for c in caps {
            assert!(
                c.alternatives.len() >= 2,
                "{} has too few choices",
                c.designator
            );
            for a in &c.alternatives {
                assert!(
                    a.voltage_v.unwrap_or(0.0) >= 10_000.0,
                    "{} offered {} V at 1500 W",
                    c.designator,
                    a.voltage_v.unwrap_or(0.0)
                );
            }
        }
    }

    fn bandpass_spec() -> Requirements {
        Requirements {
            family: Family::BandPass,
            response: ResponseType::ChebyshevI,
            order: Some(4),
            passband_low_hz: 14.0e6,
            passband_high_hz: 14.35e6,
            stopband_low_hz: Some(13.0e6),
            stopband_high_hz: Some(15.5e6),
            stopband_attenuation_db: 30.0,
            ripple_db: 0.1,
            rs_ohm: 50.0,
            rl_ohm: 50.0,
        }
    }

    fn is_resonator(b: &Branch) -> bool {
        matches!(b.kind, ElementKind::SeriesLc | ElementKind::ParallelLc)
    }

    #[test]
    fn a_resonator_without_a_stocked_coil_is_manual_wound() {
        let s = synthesize(&bandpass_spec()).unwrap();
        let r = realize(&s, &RealizeOptions::default()).unwrap();
        let resonators: Vec<&Branch> = r
            .network
            .branches
            .iter()
            .filter(|b| is_resonator(b))
            .collect();
        assert!(
            !resonators.is_empty(),
            "the band-pass ladder needs resonators"
        );
        for branch in resonators {
            let coil = branch.inductor_part.as_ref().expect("coil part");
            assert_eq!(
                coil.details.get("winding").map(String::as_str),
                Some("manual")
            );
            assert!(coil.part_id.is_none());
            let chosen = r
                .chosen
                .iter()
                .find(|c| c.designator == branch.designator)
                .unwrap();
            assert!(chosen.inductor_part_id.is_none());
            assert!(chosen.inductor_alternatives.is_empty());
        }
        assert!(r.warnings.iter().any(|w| w.contains("manual wound")));
    }

    #[test]
    fn a_resonator_uses_a_stocked_coil_with_the_same_value() {
        let s = synthesize(&bandpass_spec()).unwrap();
        let baseline = realize(&s, &RealizeOptions::default()).unwrap();
        let mut coils = Vec::new();
        for (i, branch) in baseline
            .network
            .branches
            .iter()
            .filter(|b| is_resonator(b))
            .enumerate()
        {
            let value = branch.l_series.or(branch.l_parallel).unwrap();
            let mut part = Part::new(
                PartKind::Inductor,
                format!("COIL-{i} {:.3} uH", value * 1e6),
                value,
            );
            part.part_id = Some(format!("COIL-{i}"));
            coils.push(part);
        }
        assert!(!coils.is_empty());
        let r = realize_with_parts(&s, &RealizeOptions::default(), &[], &coils, None).unwrap();
        for branch in r.network.branches.iter().filter(|b| is_resonator(b)) {
            let coil = branch.inductor_part.as_ref().expect("coil part");
            assert!(
                coil.part_id.as_deref().unwrap_or("").starts_with("COIL-"),
                "{} did not use a stocked coil",
                branch.designator
            );
            let chosen = r
                .chosen
                .iter()
                .find(|c| c.designator == branch.designator)
                .unwrap();
            assert_eq!(chosen.inductor_part_id, coil.part_id);
            assert_eq!(chosen.inductor_alternatives.len(), 1);
        }
        assert!(!r.warnings.iter().any(|w| w.contains("manual wound")));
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

#[cfg(test)]
mod commercial_tests {
    use super::*;
    use crate::capacitor::{CapTechnology, CapacitorPart};
    use crate::synthesis::{synthesize, Family, Requirements, ResponseType};

    fn lp() -> Requirements {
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

    fn bp() -> Requirements {
        Requirements {
            family: Family::BandPass,
            response: ResponseType::ChebyshevI,
            order: None,
            passband_low_hz: 14.0e6,
            passband_high_hz: 14.35e6,
            stopband_low_hz: Some(14.0e6 * 0.82),
            stopband_high_hz: Some(14.35e6 * 1.22),
            stopband_attenuation_db: 40.0,
            ripple_db: 0.1,
            rs_ohm: 50.0,
            rl_ohm: 50.0,
        }
    }

    fn catalogue_parts() -> Vec<CapacitorPart> {
        crate::capacitor_catalog::parts()
            .iter()
            .map(crate::capacitor_catalog::capacitor_part)
            .collect()
    }

    #[test]
    fn catalogue_capacitors_are_compensated() {
        let s = synthesize(&lp()).unwrap();
        let cond = PowerConditions {
            forward_power_w: 100.0,
            ..Default::default()
        };
        let r = realize_with_stock(
            &s,
            &RealizeOptions::default(),
            &catalogue_parts(),
            Some(&cond),
        )
        .unwrap();
        assert!(r.capacitor_count >= 2);
        assert_eq!(
            r.commercial_capacitors, r.capacitor_count,
            "warnings: {:?}",
            r.warnings
        );
        assert!(
            !r.chosen.iter().any(|c| c.calculated_only),
            "a commercial part was reported as calculated"
        );
        assert!(
            r.chosen.iter().any(|c| {
                c.unit == "H" && (c.chosen_value - c.ideal_value).abs() > 0.01 * c.ideal_value
            }),
            "no coil was adjusted"
        );
        assert!(
            r.passband_max_delta_db <= MATCH_PASSBAND_DB,
            "passband moved by {} dB",
            r.passband_max_delta_db
        );
        assert!(
            r.deviations.iter().any(|d| d.contains("Passband match")),
            "deviations: {:?}",
            r.deviations
        );
        assert!(
            r.spec_miss_db <= 0.5,
            "the parts missed the request by {} dB",
            r.spec_miss_db
        );
        assert!(
            r.deviations
                .iter()
                .any(|d| d.contains("adjusted from") || d.contains("coil adjusted")),
            "deviations: {:?}",
            r.deviations
        );
    }

    #[test]
    fn a_band_pass_keeps_calculated_pf_values() {
        let s = synthesize(&bp()).unwrap();
        let cold = PowerConditions {
            forward_power_w: 1.0,
            ..Default::default()
        };
        let mut part = CapacitorPart::new("TEN-NF", 10e-9, CapTechnology::SilverMica);
        part.label = "10 nF 500 V".into();
        part.voltage_v = Some(500.0);
        let r = realize_with_stock(&s, &RealizeOptions::default(), &[part], Some(&cold)).unwrap();
        let caps: Vec<&ChosenPart> = r.chosen.iter().filter(|c| c.unit == "F").collect();
        assert!(caps.len() >= 2);
        assert!(
            caps.iter().any(|c| c.calculated_only),
            "the pF positions must stay calculated"
        );
        for c in caps.iter().filter(|c| c.calculated_only) {
            assert!(
                (c.chosen_value - c.ideal_value).abs() <= 1e-12 * c.ideal_value,
                "{} changed from its calculated value",
                c.designator
            );
            assert_eq!(
                c.values.len(),
                1,
                "{} has a stale combination",
                c.designator
            );
            assert!(
                (c.values[0] - c.chosen_value).abs() <= 1e-12 * c.chosen_value,
                "{} says {} but the built value is {}",
                c.designator,
                c.values[0],
                c.chosen_value
            );
        }
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains("no commercial capacitor")),
            "warnings: {:?}",
            r.warnings
        );
    }

    #[test]
    fn a_far_commercial_value_is_reverted() {
        let s = synthesize(&lp()).unwrap();
        let stock: Vec<CapacitorPart> = s
            .network
            .branches
            .iter()
            .filter_map(|b| {
                b.c_series.map(|c| {
                    let mut p = CapacitorPart::new(
                        format!("FAR-{}", b.designator),
                        c * 1.8,
                        CapTechnology::SilverMica,
                    );
                    p.label = format!("FAR-{}", b.designator);
                    p.voltage_v = Some(500.0);
                    p
                })
            })
            .collect();
        let r = realize_with_stock(&s, &RealizeOptions::default(), &stock, None).unwrap();
        assert_eq!(r.commercial_capacitors, 0, "a 1.8x shift was accepted");
        assert!(
            r.chosen
                .iter()
                .filter(|c| c.unit == "F")
                .all(|c| c.calculated_only),
            "a changed capacitor was not marked calculated"
        );
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains("no commercial value kept the response")),
            "warnings: {:?}",
            r.warnings
        );
    }

    #[test]
    fn a_design_that_already_misses_spec_can_still_use_parts() {
        // A manual order can be too low. The ideal design is short of the
        // request, so the commercial check must compare with that design. The
        // 10 nF position can use its part; the pF positions cannot and must
        // keep their calculated values.
        let mut req = bp();
        req.order = Some(3);
        req.stopband_attenuation_db = 80.0;
        let s = synthesize(&req).unwrap();
        assert!(!s.metrics.meets(&req), "this design was meant to be short");
        let mut pf = CapacitorPart::new("TEN-PF", 10e-12, CapTechnology::SilverMica);
        pf.label = "10 pF 500 V".into();
        pf.voltage_v = Some(500.0);
        let mut nf = CapacitorPart::new("TEN-NF", 10e-9, CapTechnology::SilverMica);
        nf.label = "10 nF 500 V".into();
        nf.voltage_v = Some(500.0);
        let cold = PowerConditions {
            forward_power_w: 1.0,
            ..Default::default()
        };
        let r = realize_with_stock(&s, &RealizeOptions::default(), &[pf, nf], Some(&cold)).unwrap();
        assert_eq!(
            r.commercial_capacitors, 1,
            "the 10 nF part was lost: warnings {:?}",
            r.warnings
        );
        let caps: Vec<&ChosenPart> = r.chosen.iter().filter(|c| c.unit == "F").collect();
        assert_eq!(
            caps.iter().filter(|c| c.calculated_only).count(),
            2,
            "the pF positions must keep their calculated values"
        );
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains("nearest library value was 10.0000 pF")),
            "warnings: {:?}",
            r.warnings
        );
    }

    #[test]
    fn turning_the_optimiser_off_keeps_the_coils_fixed() {
        let s = synthesize(&lp()).unwrap();
        let opts = RealizeOptions {
            optimize: false,
            ..Default::default()
        };
        let r = realize_with_stock(
            &s,
            &opts,
            &catalogue_parts(),
            Some(&PowerConditions {
                forward_power_w: 100.0,
                ..Default::default()
            }),
        )
        .unwrap();
        // A value that is close enough may still pass without tuning. What
        // must not happen is a coil move while the optimiser is off.
        for c in r.chosen.iter().filter(|c| c.unit == "H") {
            assert!(
                (c.chosen_value - c.ideal_value).abs() <= 1e-12 * c.ideal_value,
                "{} moved while the optimiser was off",
                c.designator
            );
        }
    }

    fn scaled_stock(s: &Synthesis, scale: f64, prefix: &str) -> Vec<CapacitorPart> {
        s.network
            .branches
            .iter()
            .filter_map(|b| {
                b.c_series.map(|c| {
                    let mut p = CapacitorPart::new(
                        format!("{prefix}-{}", b.designator),
                        c * scale,
                        CapTechnology::SilverMica,
                    );
                    p.label = format!("{prefix}-{}", b.designator);
                    p.voltage_v = Some(500.0);
                    p
                })
            })
            .collect()
    }

    #[test]
    fn the_nearest_library_value_wins() {
        // Both values keep the response. The 5 % value is nearer to the
        // calculated value than the 10 % value, so it must win. The direct
        // pass test below proves the cleanup, not just the starting choice.
        let s = synthesize(&lp()).unwrap();
        let mut stock = scaled_stock(&s, 1.05, "NEAR");
        stock.extend(scaled_stock(&s, 0.90, "FAR"));
        let cond = PowerConditions {
            forward_power_w: 100.0,
            ..Default::default()
        };
        let r = realize_with_stock(&s, &RealizeOptions::default(), &stock, Some(&cond)).unwrap();
        assert_eq!(r.commercial_capacitors, r.capacitor_count);
        for c in r.chosen.iter().filter(|c| c.unit == "F") {
            assert!(
                c.part_id.as_deref().unwrap_or("").starts_with("NEAR-"),
                "{} used {} instead of the nearer part",
                c.designator,
                c.part_id.as_deref().unwrap_or("none")
            );
        }
    }

    #[test]
    fn a_farther_value_moves_back_to_the_nearest_one() {
        // Start every capacitor at the 10 % value and offer the 2 % value.
        // The cleanup pass must move the set to the nearer value.
        let s = synthesize(&lp()).unwrap();
        let opts = RealizeOptions::default();
        let ideal_sweep = s.network.sweep(&s.sweep).unwrap();
        let calculated: Vec<f64> = s
            .network
            .branches
            .iter()
            .map(|b| tunable_value(b).map(|(v, _)| v).unwrap_or(0.0))
            .collect();
        let cap_values: Vec<Vec<f64>> = calculated
            .iter()
            .map(|c| {
                if *c > 0.0 {
                    vec![c * 1.02, c * 1.10]
                } else {
                    Vec::new()
                }
            })
            .collect();
        let mut net = s.network.clone();
        for (i, b) in net.branches.iter_mut().enumerate() {
            if b.c_series.is_some() {
                b.c_series = Some(calculated[i] * 1.10);
            }
        }
        let search = PartSearch {
            ideal: &ideal_sweep,
            req: &s.requirements,
            cfg: &s.sweep,
            opts: &opts,
            cap_values: &cap_values,
            calculated: &calculated,
        };
        let commercial = vec![true; net.branches.len()];
        assert!(
            prefer_nearest_capacitors(&mut net, &search, &commercial),
            "the cleanup pass did not move a value"
        );
        for (i, b) in net.branches.iter().enumerate() {
            if let Some((value, true)) = tunable_value(b) {
                assert!(
                    (value - calculated[i] * 1.02).abs() <= 1e-9 * value,
                    "{} stayed at {} instead of the nearer value",
                    b.designator,
                    value
                );
            }
        }
    }

    #[test]
    fn commercial_coils_honour_the_series_option() {
        let s = synthesize(&lp()).unwrap();
        let opts = RealizeOptions {
            round_inductors: true,
            ..Default::default()
        };
        let r = realize_with_stock(
            &s,
            &opts,
            &catalogue_parts(),
            Some(&PowerConditions {
                forward_power_w: 100.0,
                ..Default::default()
            }),
        )
        .unwrap();
        assert!(r.commercial_capacitors >= 1, "no commercial capacitor");
        for c in r.chosen.iter().filter(|c| c.unit == "H") {
            if (c.chosen_value - c.ideal_value).abs() <= 1e-12 * c.ideal_value {
                continue;
            }
            let list =
                standards::candidates(opts.series, c.ideal_value, opts.tolerance_frac, false, 18);
            assert!(
                list.iter().any(|v| same_value(v.effective, c.chosen_value)),
                "{} = {} nH is not an {:?} value (ideal {} nH)",
                c.designator,
                c.chosen_value * 1e9,
                opts.series,
                c.ideal_value * 1e9
            );
        }
    }
}
