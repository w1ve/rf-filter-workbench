//! Minimal complex arithmetic.
//!
//! A local type is used instead of a general-purpose complex crate so that the
//! value that crosses the Tauri command boundary is exactly the value used in
//! the engine, and so that JSON is compact and explicit (`{"re":..,"im":..}`).

use serde::{Deserialize, Serialize};
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// Complex number with `f64` parts. Real-part convention: `im` is positive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cx {
    pub re: f64,
    pub im: f64,
}

impl Cx {
    pub const ZERO: Cx = Cx { re: 0.0, im: 0.0 };
    pub const ONE: Cx = Cx { re: 1.0, im: 0.0 };

    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    /// Pure imaginary value `j*x`.
    pub fn j(x: f64) -> Self {
        Self { re: 0.0, im: x }
    }

    pub fn from_polar(mag: f64, ang_rad: f64) -> Self {
        Self {
            re: mag * ang_rad.cos(),
            im: mag * ang_rad.sin(),
        }
    }

    pub fn is_zero(self) -> bool {
        self.re == 0.0 && self.im == 0.0
    }

    pub fn mag2(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    pub fn mag(self) -> f64 {
        self.re.hypot(self.im)
    }

    pub fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }

    pub fn conj(self) -> Self {
        Self {
            re: self.re,
            im: -self.im,
        }
    }

    /// Reciprocal with a floor, so that a resonant short does not yield NaN.
    pub fn recip(self) -> Self {
        let d = self.mag2();
        if d < 1e-300 {
            return Self { re: 1e300, im: 0.0 };
        }
        Self {
            re: self.re / d,
            im: -self.im / d,
        }
    }

    /// Magnitude in dB (20 log10 |z|). Returns -300 dB for zero.
    pub fn db(self) -> f64 {
        let m = self.mag();
        if m <= 0.0 {
            -300.0
        } else {
            20.0 * m.log10()
        }
    }

    pub fn phase_deg(self) -> f64 {
        self.arg().to_degrees()
    }

    pub fn scale(self, k: f64) -> Self {
        Self {
            re: self.re * k,
            im: self.im * k,
        }
    }

    pub fn is_finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }

    pub fn approx_eq(self, other: Self, tol: f64) -> bool {
        (self.re - other.re).abs() <= tol && (self.im - other.im).abs() <= tol
    }
}

impl From<f64> for Cx {
    fn from(v: f64) -> Self {
        Self { re: v, im: 0.0 }
    }
}

impl Add for Cx {
    type Output = Cx;
    fn add(self, o: Cx) -> Cx {
        Cx::new(self.re + o.re, self.im + o.im)
    }
}

impl Sub for Cx {
    type Output = Cx;
    fn sub(self, o: Cx) -> Cx {
        Cx::new(self.re - o.re, self.im - o.im)
    }
}

impl Neg for Cx {
    type Output = Cx;
    fn neg(self) -> Cx {
        Cx::new(-self.re, -self.im)
    }
}

impl Mul for Cx {
    type Output = Cx;
    fn mul(self, o: Cx) -> Cx {
        Cx::new(
            self.re * o.re - self.im * o.im,
            self.re * o.im + self.im * o.re,
        )
    }
}

impl Mul<f64> for Cx {
    type Output = Cx;
    fn mul(self, k: f64) -> Cx {
        self.scale(k)
    }
}

impl Div for Cx {
    type Output = Cx;
    fn div(self, o: Cx) -> Cx {
        let d = o.mag2();
        Cx::new(
            (self.re * o.re + self.im * o.im) / d,
            (self.im * o.re - self.re * o.im) / d,
        )
    }
}

impl AddAssign for Cx {
    fn add_assign(&mut self, o: Cx) {
        *self = *self + o;
    }
}

impl SubAssign for Cx {
    fn sub_assign(&mut self, o: Cx) {
        *self = *self - o;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiply_and_divide() {
        let a = Cx::new(3.0, 4.0);
        let b = Cx::new(1.0, -2.0);
        assert!((a.mag() - 5.0).abs() < 1e-12);
        let c = a * b;
        assert!((c.re - 11.0).abs() < 1e-12);
        assert!((c.im + 2.0).abs() < 1e-12);
        let d = c / b;
        assert!(d.approx_eq(a, 1e-12));
    }

    #[test]
    fn reciprocal_of_tiny_is_finite() {
        let r = Cx::ZERO.recip();
        assert!(r.is_finite());
    }

    #[test]
    fn db_of_half_is_minus_six() {
        assert!((Cx::new(0.5, 0.0).db() + 6.0206).abs() < 1e-3);
    }
}
