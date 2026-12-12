//! Preferred (E-series) component values and series/parallel combinations.
//!
//! The engine never rounds an ideal value and assumes the filter still works:
//! values from here are only candidates, and every candidate set is
//! re-simulated before it is reported.

use serde::{Deserialize, Serialize};

use crate::network::ComboKind;

/// IEC 60063 preferred number series.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ESeries {
    E6,
    E12,
    E24,
    E48,
    E96,
}

const E6: &[f64] = &[1.0, 1.5, 2.2, 3.3, 4.7, 6.8];
const E12: &[f64] = &[1.0, 1.2, 1.5, 1.8, 2.2, 2.7, 3.3, 3.9, 4.7, 5.6, 6.8, 8.2];
const E24: &[f64] = &[
    1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6,
    6.2, 6.8, 7.5, 8.2, 9.1,
];
const E48: &[f64] = &[
    1.00, 1.05, 1.10, 1.15, 1.21, 1.27, 1.33, 1.40, 1.47, 1.54, 1.62, 1.69, 1.78, 1.87, 1.96, 2.05,
    2.15, 2.26, 2.37, 2.49, 2.61, 2.74, 2.87, 3.01, 3.16, 3.32, 3.48, 3.65, 3.83, 4.02, 4.22, 4.42,
    4.64, 4.87, 5.11, 5.36, 5.62, 5.90, 6.19, 6.49, 6.81, 7.15, 7.50, 7.87, 8.25, 8.66, 9.09, 9.53,
];
const E96: &[f64] = &[
    1.00, 1.02, 1.05, 1.07, 1.10, 1.13, 1.15, 1.18, 1.21, 1.24, 1.27, 1.30, 1.33, 1.37, 1.40, 1.43,
    1.47, 1.50, 1.54, 1.58, 1.62, 1.65, 1.69, 1.74, 1.78, 1.82, 1.87, 1.91, 1.96, 2.00, 2.05, 2.10,
    2.15, 2.21, 2.26, 2.32, 2.37, 2.43, 2.49, 2.55, 2.61, 2.67, 2.74, 2.80, 2.87, 2.94, 3.01, 3.09,
    3.16, 3.24, 3.32, 3.40, 3.48, 3.57, 3.65, 3.74, 3.83, 3.92, 4.02, 4.12, 4.22, 4.32, 4.42, 4.53,
    4.64, 4.75, 4.87, 4.99, 5.11, 5.23, 5.36, 5.49, 5.62, 5.76, 5.90, 6.04, 6.19, 6.34, 6.49, 6.65,
    6.81, 6.98, 7.15, 7.32, 7.50, 7.68, 7.87, 8.06, 8.25, 8.45, 8.66, 8.87, 9.09, 9.31, 9.53, 9.76,
];

impl ESeries {
    pub fn mantissas(self) -> &'static [f64] {
        match self {
            ESeries::E6 => E6,
            ESeries::E12 => E12,
            ESeries::E24 => E24,
            ESeries::E48 => E48,
            ESeries::E96 => E96,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ESeries::E6 => "E6",
            ESeries::E12 => "E12",
            ESeries::E24 => "E24",
            ESeries::E48 => "E48",
            ESeries::E96 => "E96",
        }
    }

    /// All preferred values in the decade that contains `value`.
    pub fn decade_values(self, value: f64) -> Vec<f64> {
        if value <= 0.0 || !value.is_finite() {
            return Vec::new();
        }
        let exp = value.log10().floor();
        let decade = 10f64.powf(exp);
        self.mantissas().iter().map(|m| m * decade).collect()
    }

    /// All preferred values between `min` and `max`.
    pub fn values_between(self, min: f64, max: f64) -> Vec<f64> {
        let mut out = Vec::new();
        if !(min.is_finite() && max.is_finite()) || min <= 0.0 || max <= min {
            return out;
        }
        let mut exp = min.log10().floor();
        let top = max.log10().ceil();
        while exp <= top {
            let decade = 10f64.powf(exp);
            for &m in self.mantissas() {
                let v = m * decade;
                if v >= min && v <= max {
                    out.push(v);
                }
            }
            exp += 1.0;
        }
        out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-15 * a.abs().max(1.0));
        out
    }

    /// Nearest preferred value to `value`.
    pub fn nearest(self, value: f64) -> f64 {
        if value <= 0.0 || !value.is_finite() {
            return value;
        }
        let decade_vals = self.decade_values(value);
        let mut best = decade_vals[0];
        let mut best_d = f64::INFINITY;
        for &v in decade_vals.iter() {
            let d = (v.ln() - value.ln()).abs();
            if d < best_d {
                best_d = d;
                best = v;
            }
        }
        best
    }
}

/// One realisable part or part combination.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Combo {
    pub kind: ComboKind,
    /// The individual standard values used.
    pub values: Vec<f64>,
    /// The resulting value, in the same unit as the target.
    pub effective: f64,
    /// Signed error versus the ideal value, in percent.
    pub error_pct: f64,
}

impl Combo {
    pub fn description(&self) -> String {
        self.description_unit("")
    }

    /// Human description with a unit suffix on every value.
    ///
    /// `description_unit("pF")` gives `51 pF + 100 pF in series`; the plain
    /// [`Combo::description`] is kept for callers that supply their own unit.
    pub fn description_unit(&self, unit: &str) -> String {
        let show = |v: f64| crate::units::format_si(v, unit, 4);
        match self.kind {
            ComboKind::Single => format!("single {}", show(self.effective)),
            ComboKind::Series => format!(
                "{} in series",
                self.values
                    .iter()
                    .map(|v| show(*v))
                    .collect::<Vec<_>>()
                    .join(" + ")
            ),
            ComboKind::Parallel => format!(
                "{} in parallel",
                self.values
                    .iter()
                    .map(|v| show(*v))
                    .collect::<Vec<_>>()
                    .join(" || ")
            ),
        }
    }
}

pub fn fmt(v: f64) -> String {
    crate::units::format_si(v, "", 4).trim().to_string()
}

/// Candidate parts within `tolerance_frac` of `target`, best first.
///
/// Single parts come first at equal error, then series, then parallel pairs.
pub fn candidates(
    series: ESeries,
    target: f64,
    tolerance_frac: f64,
    allow_combinations: bool,
    max: usize,
) -> Vec<Combo> {
    if target <= 0.0 || !target.is_finite() {
        return Vec::new();
    }
    let tol = tolerance_frac.clamp(0.001, 0.95);
    let lo = target * (1.0 - tol);
    let hi = target * (1.0 + tol);
    let mut out: Vec<Combo> = Vec::new();

    // Singles.
    for v in series.values_between(lo, hi) {
        out.push(Combo {
            kind: ComboKind::Single,
            values: vec![v],
            effective: v,
            error_pct: 100.0 * (v - target) / target,
        });
    }

    if allow_combinations {
        // Two-part combinations are only offered for capacitors, so the rules
        // here are the capacitor rules: a parallel pair adds, a series pair is
        // the product over the sum.
        // Operands may sit outside the window; the combination must land in it.
        let operands = series.values_between(target * 0.25, target * 4.0);
        for (i, &a) in operands.iter().enumerate() {
            for &b in operands.iter().skip(i) {
                let s = a + b;
                if s >= lo && s <= hi {
                    out.push(Combo {
                        kind: ComboKind::Parallel,
                        values: vec![a, b],
                        effective: s,
                        error_pct: 100.0 * (s - target) / target,
                    });
                }
                let p = a * b / (a + b);
                if p >= lo && p <= hi {
                    out.push(Combo {
                        kind: ComboKind::Series,
                        values: vec![a, b],
                        effective: p,
                        error_pct: 100.0 * (p - target) / target,
                    });
                }
            }
        }
    }

    out.sort_by(|x, y| {
        x.error_pct
            .abs()
            .partial_cmp(&y.error_pct.abs())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| rank(x.kind).cmp(&rank(y.kind)))
    });
    out.dedup_by(|a, b| (a.effective - b.effective).abs() < 1e-12 * target);
    out.truncate(max);
    out
}

fn rank(k: ComboKind) -> u8 {
    match k {
        ComboKind::Single => 0,
        ComboKind::Series => 1,
        ComboKind::Parallel => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn e24_tables_are_complete() {
        assert_eq!(ESeries::E6.mantissas().len(), 6);
        assert_eq!(ESeries::E12.mantissas().len(), 12);
        assert_eq!(ESeries::E24.mantissas().len(), 24);
        assert_eq!(ESeries::E48.mantissas().len(), 48);
        assert_eq!(ESeries::E96.mantissas().len(), 96);
    }

    #[test]
    fn nearest_works_across_decades() {
        assert!((ESeries::E24.nearest(97e-12) - 91e-12).abs() < 1e-18);
        assert!((ESeries::E24.nearest(104e-12) - 100e-12).abs() < 1e-18);
        assert!((ESeries::E24.nearest(4.7e-6) - 4.7e-6).abs() < 1e-18);
    }

    #[test]
    fn candidates_include_a_parallel_pair() {
        // 100 pF from 68 pF + 33 pF in parallel (101 pF), or from 220 pF in
        // series with 180 pF (99 pF).
        let c = candidates(ESeries::E24, 100e-12, 0.10, true, 40);
        assert!(!c.is_empty());
        assert!(c.iter().any(|x| x.kind == ComboKind::Parallel));
        assert!(c.iter().any(|x| x.kind == ComboKind::Series));
        assert!(c[0].error_pct.abs() <= 1.0);
    }

    #[test]
    fn capacitor_combination_labels_match_the_physics() {
        // A parallel pair adds; a series pair is the product over the sum.
        // The build list prints this label, so a swap would build the wrong part.
        let c = candidates(ESeries::E24, 311e-12, 0.10, true, 60);
        let mut pairs = 0;
        for x in &c {
            if x.values.len() != 2 {
                continue;
            }
            pairs += 1;
            let (a, b) = (x.values[0], x.values[1]);
            let expected = match x.kind {
                ComboKind::Parallel => a + b,
                ComboKind::Series => a * b / (a + b),
                ComboKind::Single => a,
            };
            assert!(
                (expected - x.effective).abs() < 1e-12 * x.effective.max(1e-15),
                "{:?} claims {} but the values give {}",
                x,
                x.effective,
                expected
            );
        }
        assert!(pairs >= 2, "expected two-part candidates for 311 pF");
    }

    #[test]
    fn all_candidates_are_within_tolerance() {
        for target in [47e-12, 1e-6, 2.2e-9, 470e-12] {
            let c = candidates(ESeries::E24, target, 0.05, true, 50);
            for x in c {
                assert!(x.error_pct.abs() <= 5.0 + 1e-6, "{:?} for {}", x, target);
            }
        }
    }

    #[test]
    fn no_candidates_when_target_is_impossible() {
        assert!(candidates(ESeries::E6, 0.0, 0.1, true, 10).is_empty());
        assert!(candidates(ESeries::E6, -1.0, 0.1, true, 10).is_empty());
    }

    #[test]
    fn values_between_respects_bounds() {
        let v = ESeries::E12.values_between(10.0, 100.0);
        assert!(v.iter().all(|&x| (10.0..=100.0).contains(&x)));
        assert!(v.len() >= 12);
    }
}
