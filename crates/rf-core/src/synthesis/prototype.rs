//! Prototype (normalised g-value) filter synthesis.
//!
//! References for the closed forms and tables are listed in
//! `docs/rf-theory.md`. All prototypes are low-pass, terminated in 1 ohm, with
//! a cut-off of 1 rad/s. Element values are converted to real frequencies and
//! impedances in [`super::ladder`].

use std::f64::consts::PI;

use crate::error::{Error, Result};

use super::ResponseType;

/// Lowest-order Butterworth prototype.
///
/// `g[0]` is `g0 = 1`, `g[1..=n]` are the element values and `g[n+1]` is the
/// load term (1 for Butterworth).
pub fn butterworth_g(n: usize) -> Vec<f64> {
    let nf = n as f64;
    let mut g = Vec::with_capacity(n + 2);
    g.push(1.0);
    for k in 1..=n {
        let v = 2.0 * (((2 * k - 1) as f64) * PI / (2.0 * nf)).sin();
        g.push(v);
    }
    g.push(1.0);
    g
}

/// Chebyshev type I prototype with `ripple_db` passband ripple.
///
/// For even orders the load term is not unity, which is a real property of the
/// equal-element Chebyshev ladder. The caller decides how to terminate it; the
/// engine models the needed transformation explicitly and says so.
pub fn chebyshev_g(n: usize, ripple_db: f64) -> Result<Vec<f64>> {
    if !(ripple_db > 0.0 && ripple_db < 12.0) {
        return Err(Error::InvalidSpec(
            "Chebyshev passband ripple must be between 0 and 12 dB.".into(),
        ));
    }
    let nf = n as f64;
    let beta = (1.0 / (ripple_db / 17.37).tanh()).ln();
    let gamma = (beta / (2.0 * nf)).sinh();

    let mut a = vec![0.0; n + 1];
    let mut b = vec![0.0; n + 1];
    for k in 1..=n {
        a[k] = (((2 * k - 1) as f64) * PI / (2.0 * nf)).sin();
        let s = ((k as f64) * PI / nf).sin();
        b[k] = gamma * gamma + s * s;
    }

    let mut g = vec![1.0];
    g.push(2.0 * a[1] / gamma);
    for k in 2..=n {
        let v = 4.0 * a[k - 1] * a[k] / (b[k - 1] * g[k - 1]);
        g.push(v);
    }
    let load = if n % 2 == 1 {
        1.0
    } else {
        let c = 1.0 / (beta / 4.0).tanh();
        c * c
    };
    g.push(load);
    Ok(g)
}

/// Bessel (Thomson) prototypes up to order 10.
///
/// These are the standard 3 dB-bandwidth tables. The exact normalisation
/// convention differs between handbooks, so the engine re-normalises
/// numerically against its own simulation (see [`super::ladder::normalise_bessel`]).
const BESSEL_TABLE: [&[f64]; 10] = [
    &[2.0000],
    &[1.5774, 0.4226],
    &[1.2550, 0.5528, 0.1922],
    &[1.0598, 0.5116, 0.3181, 0.1104],
    &[0.9302, 0.4577, 0.3312, 0.2090, 0.0718],
    &[0.8377, 0.4116, 0.3157, 0.2364, 0.1480, 0.0505],
    &[0.7675, 0.3744, 0.2944, 0.2371, 0.1778, 0.1104, 0.0375],
    &[
        0.7112, 0.3432, 0.2737, 0.2297, 0.1867, 0.1397, 0.0855, 0.0289,
    ],
    &[
        0.6659, 0.3166, 0.2554, 0.2196, 0.1851, 0.1488, 0.1106, 0.0672, 0.0226,
    ],
    &[
        0.6275, 0.2939, 0.2395, 0.2093, 0.1802, 0.1506, 0.1203, 0.0888, 0.0534, 0.0179,
    ],
];

/// Bessel prototype with `g[0] = 1` and `g[n+1] = 1`.
pub fn bessel_g(n: usize) -> Result<Vec<f64>> {
    if !(1..=10).contains(&n) {
        return Err(Error::Synthesis(
            "Bessel synthesis is implemented for orders 1 to 10.".into(),
        ));
    }
    let mut g = vec![1.0];
    g.extend_from_slice(BESSEL_TABLE[n - 1]);
    g.push(1.0);
    Ok(g)
}

/// Prototype for a response type and order.
pub fn prototype_g(response: ResponseType, n: usize, ripple_db: f64) -> Result<Vec<f64>> {
    if n < 1 {
        return Err(Error::Synthesis("Filter order must be at least 1.".into()));
    }
    match response {
        ResponseType::Butterworth => Ok(butterworth_g(n)),
        ResponseType::ChebyshevI => chebyshev_g(n, ripple_db),
        ResponseType::Bessel => bessel_g(n),
    }
}

/// Closed-form order estimate for a low-pass Butterworth response.
///
/// `ap_db` is the attenuation allowed at the passband edge and `as_db` the
/// attenuation required at the stopband edge.
pub fn butterworth_order(ap_db: f64, as_db: f64, ws_over_wp: f64) -> usize {
    let num = (crate::units::from_db10(as_db) - 1.0).max(0.0).sqrt();
    let den = (crate::units::from_db10(ap_db) - 1.0).max(1e-12).sqrt();
    let ratio = (num / den).max(1.0);
    let n = ratio.log10() / ws_over_wp.log10();
    n.ceil().max(1.0) as usize
}

/// Closed-form order estimate for a Chebyshev type I response.
pub fn chebyshev_order(ap_db: f64, as_db: f64, ws_over_wp: f64) -> usize {
    let num = crate::units::from_db10(as_db) - 1.0;
    let den = crate::units::from_db10(ap_db) - 1.0;
    if ws_over_wp <= 1.0 || den <= 0.0 {
        return 1;
    }
    let arg = (num / den).max(0.0).sqrt();
    let n = arg.acosh() / ws_over_wp.acosh();
    (n.ceil().max(1.0)) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn butterworth_third_order_matches_textbook() {
        let g = butterworth_g(3);
        assert!(close(g[1], 1.0, 1e-9));
        assert!(close(g[2], 2.0, 1e-9));
        assert!(close(g[3], 1.0, 1e-9));
        assert!(close(g[4], 1.0, 1e-9));
    }

    #[test]
    fn butterworth_fifth_order_matches_textbook() {
        let g = butterworth_g(5);
        assert!(close(g[1], 0.6180, 1e-4));
        assert!(close(g[2], 1.6180, 1e-4));
        assert!(close(g[3], 2.0000, 1e-4));
        assert!(close(g[4], 1.6180, 1e-4));
        assert!(close(g[5], 0.6180, 1e-4));
    }

    #[test]
    fn chebyshev_third_order_point_five_db_matches_pozar() {
        // Pozar, Microwave Engineering, Table 8.4: g1=1.5963, g2=1.0967, g3=1.5963
        let g = chebyshev_g(3, 0.5).unwrap();
        assert!(close(g[1], 1.5963, 1e-3));
        assert!(close(g[2], 1.0967, 1e-3));
        assert!(close(g[3], 1.5963, 1e-3));
        assert!(close(g[4], 1.0, 1e-9));
    }

    #[test]
    fn chebyshev_fifth_order_point_one_db() {
        // Matthaei closed form for 0.1 dB ripple, n = 5.
        let g = chebyshev_g(5, 0.1).unwrap();
        let expected = [1.1468, 1.3712, 1.9750, 1.3712, 1.1468];
        for (i, e) in expected.iter().enumerate() {
            assert!(
                close(g[i + 1], *e, 2e-3),
                "g{} = {} want {}",
                i + 1,
                g[i + 1],
                e
            );
        }
    }

    #[test]
    fn chebyshev_even_order_has_non_unity_load() {
        let g = chebyshev_g(2, 0.5).unwrap();
        // Matthaei's closed form: g1 = 2 a1 / gamma, g2 = 4 a1 a2 / (b1 g1).
        assert!(close(g[1], 1.4030, 1e-3), "g1 = {}", g[1]);
        assert!(
            close(g[2], std::f64::consts::FRAC_1_SQRT_2, 1e-3),
            "g2 = {}",
            g[2]
        );
        assert!(g[3] > 1.9, "load term = {}", g[3]);
    }

    #[test]
    fn bessel_lengths_and_termination() {
        for n in 1..=10 {
            let g = bessel_g(n).unwrap();
            assert_eq!(g.len(), n + 2);
            assert_eq!(g[0], 1.0);
            assert_eq!(g[n + 1], 1.0);
        }
        assert!(bessel_g(11).is_err());
    }

    #[test]
    fn order_estimates_are_sane() {
        // 3 dB at 30 MHz, 40 dB at 60 MHz (ratio 2): Butterworth n = 7.
        let n = butterworth_order(3.0, 40.0, 2.0);
        assert!((6..=8).contains(&n), "butterworth n = {n}");
        // 0.5 dB at 30 MHz, 40 dB at 45 MHz: the closed form gives 7.
        let n = chebyshev_order(0.5, 40.0, 1.5);
        assert!((6..=8).contains(&n), "chebyshev n = {n}");
        assert!(butterworth_order(3.0, 40.0, 1.5) >= 10);
    }
}
