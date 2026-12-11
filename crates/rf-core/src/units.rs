//! Engineering unit conversions.
//!
//! Rule for the whole code base: values are stored in SI base units. Decibels
//! are only used where the quantity is genuinely a dB ratio, and every field
//! name that carries a dB value ends in `_db`.

use std::f64::consts::PI;

/// Speed of light in vacuum, m/s.
pub const C0: f64 = 299_792_458.0;
/// Permeability of free space, H/m.
pub const MU0: f64 = 1.256_637_062_12e-6;
/// Permittivity of free space, F/m.
pub const EPS0: f64 = 8.854_187_817e-12;

/// Copper resistivity at 20 °C, ohm·m.
pub const RHO_COPPER_20C: f64 = 1.724e-8;

/// Free-space wavelength in metres.
pub fn wavelength_m(f_hz: f64) -> f64 {
    C0 / f_hz
}

/// Skin depth in metres for a conductor.
pub fn skin_depth_m(rho_ohm_m: f64, mu_r: f64, f_hz: f64) -> f64 {
    if f_hz <= 0.0 {
        return f64::INFINITY;
    }
    (rho_ohm_m / (PI * f_hz * MU0 * mu_r)).sqrt()
}

/// Copper resistivity at a given temperature (linear model, 0.00393 /K).
pub fn copper_resistivity(temp_c: f64) -> f64 {
    RHO_COPPER_20C * (1.0 + 0.00393 * (temp_c - 20.0))
}

/// Voltage ratio to dB.
pub fn db20(ratio: f64) -> f64 {
    if ratio <= 0.0 {
        -300.0
    } else {
        20.0 * ratio.log10()
    }
}

/// Power ratio to dB.
pub fn db10(ratio: f64) -> f64 {
    if ratio <= 0.0 {
        -300.0
    } else {
        10.0 * ratio.log10()
    }
}

/// dB to voltage ratio.
pub fn from_db20(db: f64) -> f64 {
    pow10(db / 20.0)
}

/// dB to power ratio.
pub fn from_db10(db: f64) -> f64 {
    pow10(db / 10.0)
}

fn pow10(x: f64) -> f64 {
    10f64.powf(x)
}

/// VSWR from return-loss magnitude in dB (a positive number, e.g. 20 dB).
pub fn vswr_from_return_loss_db(rl_db: f64) -> f64 {
    if rl_db >= 300.0 {
        return 1.0;
    }
    let g = from_db20(-rl_db.abs());
    vswr_from_gamma(g)
}

/// VSWR from reflection coefficient magnitude.
pub fn vswr_from_gamma(gamma: f64) -> f64 {
    let g = gamma.abs().min(0.999_999);
    (1.0 + g) / (1.0 - g)
}

/// Reflection coefficient magnitude from VSWR.
pub fn gamma_from_vswr(vswr: f64) -> f64 {
    if vswr <= 1.0 {
        return 0.0;
    }
    (vswr - 1.0) / (vswr + 1.0)
}

/// Return loss in dB (positive) from a reflection coefficient magnitude.
pub fn return_loss_db(gamma_mag: f64) -> f64 {
    if gamma_mag <= 0.0 {
        return 300.0;
    }
    -20.0 * gamma_mag.log10()
}

/// Impedance in rectangular form from magnitude and phase in degrees.
pub fn z_from_polar(mag: f64, phase_deg: f64) -> crate::cx::Cx {
    crate::cx::Cx::from_polar(mag, phase_deg.to_radians())
}

/// Reactance of an inductor in ohms.
pub fn xl(f_hz: f64, l_h: f64) -> f64 {
    2.0 * PI * f_hz * l_h
}

/// Reactance magnitude of a capacitor in ohms (a positive number).
pub fn xc(f_hz: f64, c_f: f64) -> f64 {
    if f_hz <= 0.0 || c_f <= 0.0 {
        return f64::INFINITY;
    }
    1.0 / (2.0 * PI * f_hz * c_f)
}

/// Resonant frequency of an LC pair in Hz.
pub fn lc_resonance_hz(l_h: f64, c_f: f64) -> f64 {
    if l_h <= 0.0 || c_f <= 0.0 {
        return 0.0;
    }
    1.0 / (2.0 * PI * (l_h * c_f).sqrt())
}

/// Peak voltage for a sine of `power_w` delivered into `r_ohm`.
pub fn v_peak_for_power(power_w: f64, r_ohm: f64) -> f64 {
    (2.0 * power_w * r_ohm).sqrt()
}

/// RMS voltage for a sine of `power_w` delivered into `r_ohm`.
pub fn v_rms_for_power(power_w: f64, r_ohm: f64) -> f64 {
    (power_w * r_ohm).sqrt()
}

/// Format a value with an SI prefix, e.g. `1.234 nF`.
///
/// `digits` is the number of fractional digits after scaling.
pub fn format_si(value: f64, unit: &str, digits: usize) -> String {
    if !value.is_finite() {
        return format!("-- {unit}");
    }
    let a = value.abs();
    let (scale, prefix) = if a == 0.0 {
        (1.0, "")
    } else if a >= 1e9 {
        (1e9, "G")
    } else if a >= 1e6 {
        (1e6, "M")
    } else if a >= 1e3 {
        (1e3, "k")
    } else if a >= 1.0 {
        (1.0, "")
    } else if a >= 1e-3 {
        (1e-3, "m")
    } else if a >= 1e-6 {
        (1e-6, "u")
    } else if a >= 1e-9 {
        (1e-9, "n")
    } else {
        (1e-12, "p")
    };
    format!("{:.*} {}{}", digits, value / scale, prefix, unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vswr_round_trip() {
        for vswr in [1.0, 1.2, 1.5, 2.0, 3.0] {
            let g = gamma_from_vswr(vswr);
            assert!((vswr_from_gamma(g) - vswr).abs() < 1e-9);
        }
    }

    #[test]
    fn return_loss_of_open_is_zero() {
        assert!((return_loss_db(1.0)).abs() < 1e-9);
    }

    #[test]
    fn skin_depth_of_copper_at_10mhz() {
        // Published value: about 20.6 um at 10 MHz for copper.
        let d = skin_depth_m(RHO_COPPER_20C, 1.0, 10e6);
        assert!((d * 1e6 - 20.9).abs() < 1.0, "got {} um", d * 1e6);
    }

    #[test]
    fn lc_resonance_at_10mhz() {
        let f = lc_resonance_hz(1e-6, 253.3e-12);
        assert!((f - 10.0e6).abs() < 5e3);
    }

    #[test]
    fn si_formatting() {
        assert_eq!(format_si(1.234e-9, "F", 3), "1.234 nF");
        assert_eq!(format_si(4.7e-6, "H", 1), "4.7 uH");
    }
}
