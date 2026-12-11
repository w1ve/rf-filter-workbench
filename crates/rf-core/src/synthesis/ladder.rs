//! Ladder construction: prototype g-values to real element values.
//!
//! The transforms are the textbook reactance transformations:
//!
//! | family   | substitution                                      |
//! |----------|---------------------------------------------------|
//! | low-pass | `W = w / wc`                                      |
//! | high-pass| `W = -wc / w`                                     |
//! | band-pass| `W = (1/B)(w/w0 - w0/w)`                          |
//! | band-stop| `W = B*w0*w / (w0^2 - w^2)`                       |
//!
//! `B = (f2 - f1) / f0` is the fractional bandwidth and `f0 = sqrt(f1 f2)`.
//! Each low-pass series inductor becomes a series LC branch in a band-pass
//! design and a parallel LC branch in a band-stop design; each shunt capacitor
//! becomes the dual.

use std::f64::consts::PI;

use crate::network::{Branch, Network, Placement, SweepConfig};
use crate::synthesis::{Family, ResponseType};

/// Result of converting a prototype into a real ladder.
pub struct LadderBuild {
    pub network: Network,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
}

/// Build a ladder from prototype g-values.
///
/// * `f_low`, `f_high`: for low-pass `f_high` is the cut-off; for high-pass
///   `f_low` is the cut-off; for band-pass/band-stop both are the band edges.
pub fn build(
    g: &[f64],
    n: usize,
    family: Family,
    f_low_hz: f64,
    f_high_hz: f64,
    rs_ohm: f64,
    rl_ohm: f64,
) -> LadderBuild {
    let mut notes = Vec::new();
    let mut warnings = Vec::new();

    let (w, b, w0) = match family {
        Family::LowPass => (2.0 * PI * f_high_hz, 1.0, 0.0),
        Family::HighPass => (2.0 * PI * f_low_hz, 1.0, 0.0),
        Family::BandPass | Family::BandStop => {
            let f0 = (f_low_hz * f_high_hz).sqrt();
            let bw = f_high_hz - f_low_hz;
            (1.0, bw / f0, 2.0 * PI * f0)
        }
    };
    let r0 = rs_ohm;
    // Series-first alternation: this is the convention of the Chebyshev g-value
    // tables, where g(n+1) is the load term. For even orders it is required:
    // a shunt-first ladder cannot realise an equal-ripple even-order response.
    let first_is_series = true;

    let mut branches: Vec<Branch> = Vec::with_capacity(n);
    let mut nl = 0usize;
    let mut nc = 0usize;

    for k in 0..n {
        let gk = g[k + 1];
        let is_series = (k % 2 == 0) == first_is_series;
        match family {
            Family::LowPass => {
                if is_series {
                    nl += 1;
                    branches.push(Branch::series_inductor(format!("L{nl}"), gk * r0 / w));
                } else {
                    nc += 1;
                    branches.push(Branch::shunt_capacitor(format!("C{nc}"), gk / (r0 * w)));
                }
            }
            Family::HighPass => {
                if is_series {
                    nc += 1;
                    branches.push(Branch::series_capacitor(
                        format!("C{nc}"),
                        1.0 / (gk * r0 * w),
                    ));
                } else {
                    nl += 1;
                    branches.push(Branch::shunt_inductor(format!("L{nl}"), r0 / (gk * w)));
                }
            }
            Family::BandPass => {
                if is_series {
                    // Low-pass series L -> series LC at f0.
                    let l = gk * r0 / (b * w0);
                    let c = b / (gk * r0 * w0);
                    nl += 1;
                    nc += 1;
                    branches.push(Branch::series_resonator(format!("L{nl}+C{nc}"), l, c));
                } else {
                    // Low-pass shunt C -> parallel LC at f0, to ground.
                    let c = gk / (r0 * b * w0);
                    let l = b * r0 / (gk * w0);
                    nl += 1;
                    nc += 1;
                    let mut br = Branch::parallel_resonator(format!("L{nl}+C{nc}"), l, c);
                    br.placement = Placement::Shunt;
                    branches.push(br);
                }
            }
            Family::BandStop => {
                if is_series {
                    // Low-pass series L -> parallel LC in series.
                    let l = gk * r0 * b / w0;
                    let c = 1.0 / (gk * r0 * b * w0);
                    nl += 1;
                    nc += 1;
                    branches.push(Branch::parallel_resonator(format!("L{nl}+C{nc}"), l, c));
                } else {
                    // Low-pass shunt C -> series LC to ground.
                    let l = r0 / (gk * b * w0);
                    let c = gk * b / (r0 * w0);
                    nl += 1;
                    nc += 1;
                    let mut br = Branch::series_resonator(format!("L{nl}+C{nc}"), l, c);
                    br.placement = Placement::Shunt;
                    branches.push(br);
                }
            }
        }
    }

    // Terminating transformer. The prototype's load term is g[n+1]; when it is
    // not 1, or when the port impedances differ, an ideal transformer is needed
    // to terminate the ladder correctly.
    let g_load = g.get(n + 1).copied().unwrap_or(1.0);
    let ratio = (rs_ohm * g_load / rl_ohm).sqrt();
    let transformer_ratio = if (ratio - 1.0).abs() > 1e-6 {
        Some(ratio)
    } else {
        None
    };

    if let Some(r) = transformer_ratio {
        warnings.push(format!(
            "The ladder needs an output impedance transformation of {:.3}:1 ({:.1} ohm ladder : \
             {:.1} ohm load). The model includes an ideal transformer. A real build needs a \
             transformer, a resistive pad, or a design that accepts the mismatch loss.",
            r,
            r0 * g_load,
            rl_ohm
        ));
    }
    if (rs_ohm - rl_ohm).abs() > 0.01 * rs_ohm.max(rl_ohm) {
        warnings.push(format!(
            "Source ({:.1} ohm) and load ({:.1} ohm) impedances differ. The simulated S-parameters include \
             the mismatch loss of the ideal transformer, so a through connection shows the correct \
             mismatch attenuation.",
            rs_ohm, rl_ohm
        ));
    }

    match family {
        Family::LowPass => notes.push(format!(
            "Cut-off {:.4} MHz, {}-order low-pass ladder into {:.0} ohm.",
            f_high_hz / 1e6,
            n,
            r0
        )),
        Family::HighPass => notes.push(format!(
            "Cut-off {:.4} MHz, {}-order high-pass ladder into {:.0} ohm.",
            f_low_hz / 1e6,
            n,
            r0
        )),
        Family::BandPass => notes.push(format!(
            "{}-order band-pass, f0 = {:.4} MHz, bandwidth {:.4} MHz ({:.2} %).",
            n,
            (f_low_hz * f_high_hz).sqrt() / 1e6,
            (f_high_hz - f_low_hz) / 1e6,
            100.0 * (f_high_hz - f_low_hz) / (f_low_hz * f_high_hz).sqrt()
        )),
        Family::BandStop => notes.push(format!(
            "{}-order band-stop, f0 = {:.4} MHz, notch bandwidth {:.4} MHz ({:.2} %).",
            n,
            (f_low_hz * f_high_hz).sqrt() / 1e6,
            (f_high_hz - f_low_hz) / 1e6,
            100.0 * (f_high_hz - f_low_hz) / (f_low_hz * f_high_hz).sqrt()
        )),
    }

    let mut network = Network::new(rs_ohm, rl_ohm, branches);
    network.transformer_ratio = transformer_ratio;
    LadderBuild {
        network,
        notes,
        warnings,
    }
}

/// Prototype network in the normalised domain (1 ohm, 1 rad/s).
pub fn prototype_network(g: &[f64], n: usize) -> Network {
    let first_is_series = true;
    let mut branches = Vec::new();
    let mut nl = 0;
    let mut nc = 0;
    for k in 0..n {
        let gk = g[k + 1];
        if (k % 2 == 0) == first_is_series {
            nl += 1;
            branches.push(Branch::series_inductor(format!("L{nl}"), gk));
        } else {
            nc += 1;
            branches.push(Branch::shunt_capacitor(format!("C{nc}"), gk));
        }
    }
    Network::new(1.0, 1.0, branches)
}

/// Frequency (Hz) where the normalised prototype is 3.01 dB down.
fn prototype_half_power_hz(g: &[f64], n: usize) -> Option<f64> {
    let net = prototype_network(g, n);
    let cfg = SweepConfig::new(1e-4 / (2.0 * PI), 20.0 / (2.0 * PI), 20_000);
    let sw = net.sweep(&cfg).ok()?;
    let reference = sw.s21[0].db();
    let target = reference - 3.0103;
    for i in 1..sw.len() {
        let y0 = sw.s21[i - 1].db();
        let y1 = sw.s21[i].db();
        if y0 > target && y1 <= target {
            let t = (target - y0) / (y1 - y0);
            let f = sw.frequencies[i - 1] + t * (sw.frequencies[i] - sw.frequencies[i - 1]);
            return Some(2.0 * PI * f);
        }
    }
    None
}

/// Scale Bessel g-values so that the simulated response is exactly 3.01 dB
/// down at the requested cut-off.
///
/// Published Bessel tables use different normalisation conventions (delay,
/// 3 dB bandwidth, or equal termination). Re-normalising against the engine's
/// own simulation removes that ambiguity and is itself verified by tests.
pub fn normalise_bessel(g: &mut [f64], n: usize) -> Option<f64> {
    let mut k_total = 1.0;
    for _ in 0..3 {
        let w3 = prototype_half_power_hz(g, n)?;
        if !w3.is_finite() || w3 <= 0.0 {
            return None;
        }
        let k = w3;
        for v in g.iter_mut().skip(1).take(n) {
            *v *= k;
        }
        k_total *= k;
    }
    Some(k_total)
}

/// Apply the frequency transformation to a single low-pass prototype element.
/// Exposed for tests and for the UI's "show the transform" panel.
///
/// The eight parameters are the full description of one element; grouping them
/// into a struct would only move the same data behind a name.
#[allow(clippy::too_many_arguments)]
pub fn transformed_values(
    response: ResponseType,
    family: Family,
    gk: f64,
    n: usize,
    k: usize,
    f_low_hz: f64,
    f_high_hz: f64,
    r0: f64,
) -> Vec<(&'static str, f64)> {
    let _ = (response, n);
    let is_series = k.is_multiple_of(2);
    match family {
        Family::LowPass => {
            let w = 2.0 * PI * f_high_hz;
            if is_series {
                vec![("L", gk * r0 / w)]
            } else {
                vec![("C", gk / (r0 * w))]
            }
        }
        Family::HighPass => {
            let w = 2.0 * PI * f_low_hz;
            if is_series {
                vec![("C", 1.0 / (gk * r0 * w))]
            } else {
                vec![("L", r0 / (gk * w))]
            }
        }
        Family::BandPass => {
            let f0 = (f_low_hz * f_high_hz).sqrt();
            let b = (f_high_hz - f_low_hz) / f0;
            let w0 = 2.0 * PI * f0;
            if is_series {
                vec![("L", gk * r0 / (b * w0)), ("C", b / (gk * r0 * w0))]
            } else {
                vec![("C", gk / (r0 * b * w0)), ("L", b * r0 / (gk * w0))]
            }
        }
        Family::BandStop => {
            let f0 = (f_low_hz * f_high_hz).sqrt();
            let b = (f_high_hz - f_low_hz) / f0;
            let w0 = 2.0 * PI * f0;
            if is_series {
                vec![("L", gk * r0 * b / w0), ("C", 1.0 / (gk * r0 * b * w0))]
            } else {
                vec![("L", r0 / (gk * b * w0)), ("C", gk * b / (r0 * w0))]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthesis::prototype::butterworth_g;

    #[test]
    fn lowpass_third_order_elements() {
        let g = butterworth_g(3);
        let lb = build(&g, 3, Family::LowPass, 0.0, 30e6, 50.0, 50.0);
        assert_eq!(lb.network.branches.len(), 3);
        // g1 = 1, g2 = 2 at 30 MHz into 50 ohm.
        let l1 = lb.network.branches[0].l_series.unwrap();
        assert!((l1 * 1e6 - 0.2653).abs() < 1e-3, "L1 = {} uH", l1 * 1e6);
        let c1 = lb.network.branches[1].c_series.unwrap();
        assert!((c1 * 1e12 - 212.2).abs() < 0.5, "C1 = {} pF", c1 * 1e12);
        assert!(lb.network.transformer_ratio.is_none());
    }

    #[test]
    fn highpass_third_order_elements() {
        let g = butterworth_g(3);
        let lb = build(&g, 3, Family::HighPass, 30e6, 0.0, 50.0, 50.0);
        // Series capacitors first, shunt inductor second.
        assert_eq!(lb.network.branches[0].placement, Placement::Series);
        assert!(lb.network.branches[0].c_series.is_some());
        assert_eq!(lb.network.branches[1].placement, Placement::Shunt);
        assert!(lb.network.branches[1].l_series.is_some());
        assert!(lb.network.branches[1].impedance_at(60e6).im > 1.0);
    }

    #[test]
    fn bandpass_branches_resonate_at_center() {
        let g = butterworth_g(4);
        let lb = build(&g, 4, Family::BandPass, 6.9e6, 7.4e6, 50.0, 50.0);
        let f0 = (6.9e6f64 * 7.4e6).sqrt();
        for b in &lb.network.branches {
            let z = b.impedance_at(f0);
            if b.kind == crate::network::ElementKind::SeriesLc {
                assert!(z.mag() < 1.0, "series resonator at f0: {:?}", z);
            } else {
                assert!(z.mag() > 1000.0, "parallel resonator at f0: {:?}", z);
            }
        }
    }

    #[test]
    fn bandpass_has_expected_passband_and_rejection() {
        let g = butterworth_g(5);
        let lb = build(&g, 5, Family::BandPass, 6.9e6, 7.4e6, 50.0, 50.0);
        let f0 = (6.9e6f64 * 7.4e6).sqrt();
        let s0 = lb.network.spars_at(f0);
        assert!(s0.s21.db() > -1.0, "S21 at f0 = {} dB", s0.s21.db());
        let s_low = lb.network.spars_at(5.0e6);
        assert!(
            s_low.s21.db() < -20.0,
            "S21 at 5 MHz = {} dB",
            s_low.s21.db()
        );
        let s_hi = lb.network.spars_at(10.0e6);
        assert!(
            s_hi.s21.db() < -20.0,
            "S21 at 10 MHz = {} dB",
            s_hi.s21.db()
        );
    }

    #[test]
    fn bandstop_rejects_centre() {
        let g = butterworth_g(3);
        let lb = build(&g, 3, Family::BandStop, 6.9e6, 7.4e6, 50.0, 50.0);
        let f0 = (6.9e6f64 * 7.4e6).sqrt();
        let s0 = lb.network.spars_at(f0);
        assert!(s0.s21.db() < -20.0, "S21 in notch = {} dB", s0.s21.db());
        let s_pass = lb.network.spars_at(5.0e6);
        assert!(
            s_pass.s21.db() > -1.0,
            "S21 at 5 MHz = {} dB",
            s_pass.s21.db()
        );
    }

    #[test]
    fn unequal_impedance_adds_transformer() {
        let g = butterworth_g(3);
        let lb = build(&g, 3, Family::LowPass, 0.0, 30e6, 50.0, 200.0);
        let r = lb.network.transformer_ratio.unwrap();
        assert!((r - 0.5).abs() < 1e-6, "ratio = {r}");
        let s = lb.network.spars_at(1e6);
        assert!(s.s21.db() > -0.05, "S21 = {} dB", s.s21.db());
    }

    #[test]
    fn bessel_prototype_is_normalised_to_three_db() {
        let mut g = crate::synthesis::prototype::bessel_g(5).unwrap();
        normalise_bessel(&mut g, 5).unwrap();
        let net = prototype_network(&g, 5);
        let sw = net
            .sweep(&SweepConfig::new(
                1e-4 / (2.0 * PI),
                20.0 / (2.0 * PI),
                20_000,
            ))
            .unwrap();
        let target = sw.s21[0].db() - 3.0103;
        let mut found = None;
        for i in 1..sw.len() {
            let y0 = sw.s21[i - 1].db();
            let y1 = sw.s21[i].db();
            if y0 > target && y1 <= target {
                found = Some(sw.frequencies[i]);
                break;
            }
        }
        let f = found.expect("no crossing");
        let w = 2.0 * PI * f;
        assert!((w - 1.0).abs() < 0.02, "normalised cutoff w = {w}");
    }
}
