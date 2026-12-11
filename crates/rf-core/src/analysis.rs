//! Tolerance (Monte Carlo) and sensitivity analysis.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::metrics::FilterMetrics;
use crate::network::{Network, SweepConfig};
use crate::synthesis::Requirements;

/// Component tolerances used by the Monte Carlo run, in percent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToleranceSpec {
    pub capacitor_pct: f64,
    pub inductor_pct: f64,
    /// Peak of the distribution relative to the tolerance (default 3 sigma).
    pub sigma_divisor: f64,
    /// Truncate samples at this many sigma.
    pub clip_sigma: f64,
}

impl Default for ToleranceSpec {
    fn default() -> Self {
        Self {
            capacitor_pct: 5.0,
            inductor_pct: 5.0,
            sigma_divisor: 3.0,
            clip_sigma: 3.0,
        }
    }
}

/// Result of a tolerance run.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToleranceResult {
    pub runs: usize,
    pub frequencies: Vec<f64>,
    pub min_db: Vec<f64>,
    pub max_db: Vec<f64>,
    pub mean_db: Vec<f64>,
    pub p05_db: Vec<f64>,
    pub p95_db: Vec<f64>,
    /// Fraction of runs that met the specification.
    pub pass_rate: f64,
    /// Metrics of the run with the lowest stopband rejection.
    pub worst_case: Option<FilterMetrics>,
    pub notes: Vec<String>,
}

/// Deterministic SplitMix64 generator, so results are reproducible.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed ^ 0x2545_F491_4F6C_DD1D)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn uniform(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64 + 0.5) / ((1u64 << 53) as f64)
    }

    /// Standard normal via Box-Muller.
    fn normal(&mut self) -> f64 {
        let u1 = self.uniform();
        let u2 = self.uniform();
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

/// Run a Monte Carlo tolerance analysis.
pub fn monte_carlo(
    net: &Network,
    cfg: &SweepConfig,
    req: &Requirements,
    tol: &ToleranceSpec,
    runs: usize,
    seed: u64,
) -> Result<ToleranceResult> {
    if runs == 0 || runs > 5000 {
        return Err(Error::InvalidSpec(
            "Monte Carlo runs must be between 1 and 5000.".into(),
        ));
    }
    let base = net.sweep(cfg)?;
    let points = base.len();
    let mut rng = Rng::new(seed);
    let mut curves: Vec<Vec<f64>> = Vec::with_capacity(runs);
    let mut passes = 0usize;
    let mut worst: Option<(f64, FilterMetrics)> = None;

    for _ in 0..runs {
        let mut trial = net.clone();
        for b in trial.branches.iter_mut() {
            let pct = if b.kind == crate::network::ElementKind::Inductor {
                tol.inductor_pct
            } else {
                tol.capacitor_pct
            };
            if pct <= 0.0 {
                continue;
            }
            let sigma = pct / tol.sigma_divisor.max(0.5) / 100.0;
            let z = rng.normal().clamp(-tol.clip_sigma, tol.clip_sigma);
            let k = 1.0 + z * sigma;
            if k > 0.0 {
                b.scale_reactive(k);
            }
        }
        let sw = trial.sweep(cfg)?;
        let curve = sw.s21_db();
        if let Some(m) = FilterMetrics::evaluate(&sw, req) {
            if m.meets(req) {
                passes += 1;
            }
            let score = m.stopband_min_attenuation_db;
            if worst.as_ref().map(|(s, _)| score < *s).unwrap_or(true) {
                worst = Some((score, m));
            }
        }
        curves.push(curve);
    }

    let mut frequencies = base.frequencies.clone();
    if frequencies.len() != points {
        frequencies.truncate(points);
    }

    let mut min_db = vec![f64::INFINITY; points];
    let mut max_db = vec![f64::NEG_INFINITY; points];
    let mut mean_db = vec![0.0; points];
    let mut sorted_at: Vec<Vec<f64>> = vec![Vec::with_capacity(runs); points];
    for c in &curves {
        for i in 0..points.min(c.len()) {
            let v = c[i];
            if v < min_db[i] {
                min_db[i] = v;
            }
            if v > max_db[i] {
                max_db[i] = v;
            }
            mean_db[i] += v;
            sorted_at[i].push(v);
        }
    }
    let mut p05 = vec![0.0; points];
    let mut p95 = vec![0.0; points];
    for i in 0..points {
        mean_db[i] /= curves.len().max(1) as f64;
        sorted_at[i].sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        p05[i] = percentile(&sorted_at[i], 0.05);
        p95[i] = percentile(&sorted_at[i], 0.95);
    }

    Ok(ToleranceResult {
        runs,
        frequencies,
        min_db,
        max_db,
        mean_db,
        p05_db: p05,
        p95_db: p95,
        pass_rate: passes as f64 / runs as f64,
        worst_case: worst.map(|(_, m)| m),
        notes: vec![
            format!(
                "Each run draws every reactive element from a normal distribution with sigma = \
                 tolerance/3, clipped at 3 sigma ({} runs, seed {seed}).",
                runs
            ),
            "Source and load resistances are held at their nominal values.".to_string(),
        ],
    })
}

/// Effect of one component on the response.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SensitivityEntry {
    pub designator: String,
    pub kind: String,
    /// Relative change applied (e.g. 0.05 for +5 %).
    pub step: f64,
    pub delta_cutoff_pct: Option<f64>,
    pub delta_stopband_db: f64,
    pub delta_insertion_loss_db: f64,
    pub influence: f64,
}

/// Rank components by how much a small change alters the response.
pub fn sensitivity(
    net: &Network,
    cfg: &SweepConfig,
    req: &Requirements,
    step: f64,
) -> Result<Vec<SensitivityEntry>> {
    let base = FilterMetrics::evaluate(&net.sweep(cfg)?, req)
        .ok_or_else(|| Error::Measurement("Sensitivity sweep misses the passband.".into()))?;
    let mut out = Vec::new();
    for i in 0..net.branches.len() {
        let mut trial = net.clone();
        trial.branches[i].scale_reactive(1.0 + step);
        let sw = trial.sweep(cfg)?;
        let m = match FilterMetrics::evaluate(&sw, req) {
            Some(m) => m,
            None => continue,
        };
        let d_cutoff = match (base.cutoff_high_hz, m.cutoff_high_hz) {
            (Some(a), Some(b)) if a > 0.0 => Some(100.0 * (b - a) / a),
            _ => match (base.cutoff_low_hz, m.cutoff_low_hz) {
                (Some(a), Some(b)) if a > 0.0 => Some(100.0 * (b - a) / a),
                _ => None,
            },
        };
        let d_stop = m.stopband_min_attenuation_db - base.stopband_min_attenuation_db;
        let d_il = m.insertion_loss_db - base.insertion_loss_db;
        let influence =
            d_cutoff.map(|d| d.abs()).unwrap_or(0.0) + d_stop.abs() * 0.5 + d_il.abs() * 3.0;
        out.push(SensitivityEntry {
            designator: net.branches[i].designator.clone(),
            kind: net.branches[i].kind.label().to_string(),
            step,
            delta_cutoff_pct: d_cutoff,
            delta_stopband_db: d_stop,
            delta_insertion_loss_db: d_il,
            influence,
        });
    }
    out.sort_by(|a, b| {
        b.influence
            .partial_cmp(&a.influence)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthesis::{synthesize, Family, ResponseType};

    fn design() -> (Network, SweepConfig, Requirements) {
        let req = Requirements {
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
        };
        let s = synthesize(&req).unwrap();
        (s.network, s.sweep, req)
    }

    #[test]
    fn monte_carlo_is_reproducible() {
        let (net, cfg, req) = design();
        let a = monte_carlo(&net, &cfg, &req, &ToleranceSpec::default(), 60, 42).unwrap();
        let b = monte_carlo(&net, &cfg, &req, &ToleranceSpec::default(), 60, 42).unwrap();
        assert_eq!(a.min_db.len(), b.min_db.len());
        assert_eq!(a.pass_rate, b.pass_rate);
        for i in 0..a.min_db.len() {
            assert!((a.min_db[i] - b.min_db[i]).abs() < 1e-12);
        }
    }

    #[test]
    fn monte_carlo_envelope_contains_nominal() {
        let (net, cfg, req) = design();
        let r = monte_carlo(&net, &cfg, &req, &ToleranceSpec::default(), 100, 7).unwrap();
        for i in 0..r.frequencies.len() {
            assert!(r.min_db[i] <= r.mean_db[i] + 1e-9);
            assert!(r.max_db[i] >= r.mean_db[i] - 1e-9);
            assert!(r.p05_db[i] >= r.min_db[i] - 1e-9);
            assert!(r.p95_db[i] <= r.max_db[i] + 1e-9);
        }
        assert!(r.pass_rate > 0.0, "pass rate = {}", r.pass_rate);
    }

    #[test]
    fn sensitivity_names_the_tuned_components() {
        let (net, cfg, req) = design();
        let s = sensitivity(&net, &cfg, &req, 0.05).unwrap();
        assert_eq!(s.len(), 5);
        assert!(s[0].influence >= s[1].influence);
    }
}
