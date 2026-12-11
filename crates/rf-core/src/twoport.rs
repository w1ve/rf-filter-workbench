//! Two-port network math: ABCD (chain) matrices and S-parameters.
//!
//! Conventions
//! -----------
//! * ABCD uses the standard definition `[V1; I1] = [[A,B],[C,D]] [V2; -I2]`.
//! * S-parameters use power waves with **real** reference impedances `Z01`,
//!   `Z02`. With equal references this reduces to the usual textbook form.
//!   Unnormalised S-parameters with unequal references give the correct
//!   mismatch loss of a through connection, which is what a VNA reports.
//! * All values are complex singles (`Cx`) in SI units.

use crate::cx::Cx;

/// ABCD (chain) matrix of a two-port.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Abcd {
    pub a: Cx,
    pub b: Cx,
    pub c: Cx,
    pub d: Cx,
}

impl Abcd {
    pub fn identity() -> Self {
        Self {
            a: Cx::ONE,
            b: Cx::ZERO,
            c: Cx::ZERO,
            d: Cx::ONE,
        }
    }

    /// Series impedance `Z`.
    pub fn series_impedance(z: Cx) -> Self {
        Self {
            a: Cx::ONE,
            b: z,
            c: Cx::ZERO,
            d: Cx::ONE,
        }
    }

    /// Shunt admittance `Y`.
    pub fn shunt_admittance(y: Cx) -> Self {
        Self {
            a: Cx::ONE,
            b: Cx::ZERO,
            c: y,
            d: Cx::ONE,
        }
    }

    /// Ideal transformer with voltage ratio `n` (V1/V2).
    pub fn transformer(n: f64) -> Self {
        Self {
            a: Cx::new(n, 0.0),
            b: Cx::ZERO,
            c: Cx::ZERO,
            d: Cx::new(1.0 / n, 0.0),
        }
    }

    /// Cascade: the signal passes through `self` and then through `next`.
    ///
    /// Matrix product `self * next`, which is the correct order for
    /// `[V1;I1] = M_self M_next [V2;-I2]`.
    pub fn cascade(&self, next: &Abcd) -> Self {
        Self {
            a: self.a * next.a + self.b * next.c,
            b: self.a * next.b + self.b * next.d,
            c: self.c * next.a + self.d * next.c,
            d: self.c * next.b + self.d * next.d,
        }
    }

    pub fn det(&self) -> Cx {
        self.a * self.d - self.b * self.c
    }

    /// Input impedance with load `zl` on port 2.
    pub fn input_impedance(&self, zl: Cx) -> Cx {
        (self.a * zl + self.b) * (self.c * zl + self.d).recip()
    }

    /// Output impedance seen looking into port 2 with source `zg` on port 1.
    pub fn output_impedance(&self, zg: Cx) -> Cx {
        (self.d * zg + self.b) * (self.c * zg + self.a).recip()
    }

    /// Convert to S-parameters for real reference impedances `z01`, `z02`.
    ///
    /// Returns `[S11, S21, S12, S22]`.
    pub fn to_s(&self, z01: f64, z02: f64) -> [Cx; 4] {
        let (z1, z2) = (Cx::new(z01, 0.0), Cx::new(z02, 0.0));
        let den = self.a * z2 + self.b + self.c * z1 * z2 + self.d * z1;
        if den.mag() < 1e-300 {
            return [Cx::ONE, Cx::ZERO, Cx::ZERO, Cx::ONE];
        }
        let k = Cx::new((z01 * z02).sqrt() * 2.0, 0.0);
        let s11 = (self.a * z2 + self.b - self.c * z1 * z2 - self.d * z1) * den.recip();
        let s21 = k * den.recip();
        let s12 = k * self.det() * den.recip();
        let s22 = (self.b - self.a * z2 - self.c * z1 * z2 + self.d * z1) * den.recip();
        [s11, s21, s12, s22]
    }
}

/// Scattering parameters of a two-port.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SPars {
    pub s11: Cx,
    pub s21: Cx,
    pub s12: Cx,
    pub s22: Cx,
}

impl SPars {
    pub fn from_abcd(m: &Abcd, z01: f64, z02: f64) -> Self {
        let s = m.to_s(z01, z02);
        Self {
            s11: s[0],
            s21: s[1],
            s12: s[2],
            s22: s[3],
        }
    }

    /// Insertion loss in dB (positive means loss), from |S21|.
    pub fn insertion_loss_db(&self) -> f64 {
        -self.s21.db()
    }

    /// Return loss of port 1 in dB (positive).
    pub fn return_loss_db(&self) -> f64 {
        crate::units::return_loss_db(self.s11.mag())
    }

    pub fn vswr_in(&self) -> f64 {
        crate::units::vswr_from_gamma(self.s11.mag())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn identity_has_zero_return_loss_and_unit_transmission() {
        let s = Abcd::identity().to_s(50.0, 50.0);
        assert!(close(s[0].mag(), 0.0, 1e-12));
        assert!(close(s[1].mag(), 1.0, 1e-12));
        assert!(close(s[3].mag(), 0.0, 1e-12));
    }

    #[test]
    fn series_50_ohm_into_50_ohm_gives_3_5db() {
        // 50 ohm series between 50 ohm terminations: divider 50/150 = 1/3,
        // but S21 is 2/3 because it is referenced to the available voltage.
        let m = Abcd::series_impedance(Cx::new(50.0, 0.0));
        let s = m.to_s(50.0, 50.0);
        assert!(close(s[1].mag(), 2.0 / 3.0, 1e-12));
        assert!(close(s[0].re, 1.0 / 3.0, 1e-12));
    }

    #[test]
    fn shunt_50_ohm_into_50_ohm_gives_3_5db() {
        let y = Cx::new(1.0 / 50.0, 0.0);
        let s = Abcd::shunt_admittance(y).to_s(50.0, 50.0);
        assert!(close(s[1].mag(), 2.0 / 3.0, 1e-12));
        assert!(close(s[0].re, -1.0 / 3.0, 1e-12));
    }

    #[test]
    fn lossless_network_is_unitary() {
        // A lossless LC low-pass must have |S11|^2 + |S21|^2 = 1.
        let mut m = Abcd::identity();
        m = m.cascade(&Abcd::series_impedance(Cx::j(37.0)));
        m = m.cascade(&Abcd::shunt_admittance(Cx::j(0.004)));
        m = m.cascade(&Abcd::series_impedance(Cx::j(88.0)));
        let s = m.to_s(50.0, 50.0);
        let sum = s[0].mag2() + s[1].mag2();
        assert!(close(sum, 1.0, 1e-9), "sum = {sum}");
    }

    #[test]
    fn reciprocal_network_has_equal_cross_terms() {
        let mut m = Abcd::series_impedance(Cx::j(10.0));
        m = m.cascade(&Abcd::shunt_admittance(Cx::new(0.01, 0.002)));
        let s = m.to_s(50.0, 50.0);
        assert!(close(s[1].re, s[2].re, 1e-12));
        assert!(close(s[1].im, s[2].im, 1e-12));
    }

    #[test]
    fn transformer_matches_reference_impedances() {
        // n = sqrt(50/200) = 0.5 makes a 200 ohm load look like 50 ohm.
        let m = Abcd::transformer(0.5);
        let s = m.to_s(50.0, 200.0);
        assert!(s[0].mag() < 1e-9, "S11 = {:?}", s[0]);
        assert!(close(s[1].mag(), 1.0, 1e-9));
        assert!(close(m.input_impedance(Cx::new(200.0, 0.0)).re, 50.0, 1e-9));
    }

    #[test]
    fn through_with_unequal_references_shows_mismatch_loss() {
        let s = Abcd::identity().to_s(50.0, 100.0);
        // 2*sqrt(50*100)/150 = 0.9428
        assert!(close(s[1].mag(), 0.9428, 1e-3));
    }

    #[test]
    fn cascade_order_is_correct() {
        // Two series resistors in cascade must equal one series of the sum.
        let a = Abcd::series_impedance(Cx::new(10.0, 0.0));
        let b = Abcd::series_impedance(Cx::new(25.0, 0.0));
        let c = a.cascade(&b);
        assert!(close(c.b.re, 35.0, 1e-12));
    }
}
