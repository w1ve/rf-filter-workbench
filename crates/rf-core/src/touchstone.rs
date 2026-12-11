//! Touchstone (.s1p / .s2p) reading and writing.
//!
//! Supported: `RI`, `MA` and `DB` data formats, `Hz`/`kHz`/`MHz`/`GHz`
//! frequency units, `S` parameters, comment lines and records split over
//! several lines. `Y` and `Z` parameter files are rejected with a clear error
//! rather than being mis-read.

use serde::{Deserialize, Serialize};

use crate::cx::Cx;
use crate::error::{Error, Result};

/// Parsed Touchstone data.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Touchstone {
    pub ports: usize,
    pub reference_ohm: f64,
    pub frequencies: Vec<f64>,
    pub s11: Vec<Cx>,
    pub s21: Vec<Cx>,
    pub s12: Vec<Cx>,
    pub s22: Vec<Cx>,
    pub comments: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Ri,
    Ma,
    Db,
}

impl Touchstone {
    pub fn point_count(&self) -> usize {
        self.frequencies.len()
    }

    pub fn s21_db(&self) -> Vec<f64> {
        self.s21.iter().map(|s| s.db()).collect()
    }

    /// Reject data that cannot have come from a NanoVNA or a sane source.
    pub fn validate(&self, max_hz: f64) -> Result<()> {
        if self.frequencies.len() < 2 {
            return Err(Error::Parse(
                "Touchstone file has fewer than two frequency points.".into(),
            ));
        }
        if self.frequencies.iter().any(|f| !f.is_finite() || *f <= 0.0) {
            return Err(Error::Parse(
                "Touchstone file contains a non-positive or invalid frequency.".into(),
            ));
        }
        if !self.reference_ohm.is_finite() || self.reference_ohm <= 0.0 {
            return Err(Error::Parse(
                "Touchstone reference impedance must be a positive number.".into(),
            ));
        }
        let top = self.frequencies[self.frequencies.len() - 1];
        if top > max_hz {
            return Err(Error::Parse(format!(
                "Touchstone data reaches {:.3} GHz, above the {:.3} GHz limit this build accepts.",
                top / 1e9,
                max_hz / 1e9
            )));
        }
        Ok(())
    }
}

/// Parse a Touchstone file. Port count is detected from the data layout.
pub fn parse(text: &str) -> Result<Touchstone> {
    let mut freq_scale = 1.0f64;
    let mut format = Format::Ri;
    let mut z0 = 50.0f64;
    let mut comments = Vec::new();
    let mut numbers: Vec<f64> = Vec::new();
    let mut saw_option = false;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('!') {
            comments.push(rest.trim().to_string());
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            saw_option = true;
            let mut it = rest.split_whitespace();
            while let Some(tok) = it.next() {
                match tok.to_ascii_uppercase().as_str() {
                    "HZ" => freq_scale = 1.0,
                    "KHZ" => freq_scale = 1e3,
                    "MHZ" => freq_scale = 1e6,
                    "GHZ" => freq_scale = 1e9,
                    "S" => {}
                    "Y" | "Z" | "H" | "G" => {
                        return Err(Error::Parse(format!(
                            "Touchstone {tok}-parameter files are not supported; convert the file \
                             to S-parameters first."
                        )))
                    }
                    "RI" => format = Format::Ri,
                    "MA" => format = Format::Ma,
                    "DB" => format = Format::Db,
                    "R" => {
                        if let Some(v) = it.next() {
                            z0 = v.parse::<f64>().map_err(|_| {
                                Error::Parse(format!("Invalid reference resistance '{v}'."))
                            })?;
                        }
                    }
                    other => {
                        if other.parse::<f64>().is_ok() {
                            // Numeric token after R.
                        }
                    }
                }
            }
            continue;
        }
        // Strip trailing comments.
        let data_part = line.split('!').next().unwrap_or("");
        for tok in data_part.split_whitespace() {
            let v = tok
                .parse::<f64>()
                .map_err(|_| Error::Parse(format!("Invalid number '{tok}' in Touchstone data.")))?;
            numbers.push(v);
        }
    }

    if numbers.is_empty() {
        return Err(Error::Parse(
            "No numeric data found in the Touchstone file.".into(),
        ));
    }
    if !saw_option {
        // Touchstone defaults: Hz, S, MA, R 50.
        format = Format::Ma;
    }

    let (ports, per_point) = if numbers.len().is_multiple_of(9) {
        (2usize, 9usize)
    } else if numbers.len().is_multiple_of(3) {
        (1usize, 3usize)
    } else {
        return Err(Error::Parse(format!(
            "Touchstone data has {} numbers, which is not a whole number of 1-port (3) or 2-port \
             (9) records.",
            numbers.len()
        )));
    };

    let mut frequencies = Vec::new();
    let mut s11 = Vec::new();
    let mut s21 = Vec::new();
    let mut s12 = Vec::new();
    let mut s22 = Vec::new();

    for rec in numbers.chunks_exact(per_point) {
        frequencies.push(rec[0] * freq_scale);
        let conv = |a: f64, b: f64| -> Cx {
            match format {
                Format::Ri => Cx::new(a, b),
                Format::Ma => Cx::from_polar(a.abs(), b.to_radians()),
                Format::Db => Cx::from_polar(crate::units::from_db20(a), b.to_radians()),
            }
        };
        s11.push(conv(rec[1], rec[2]));
        if ports == 2 {
            s21.push(conv(rec[3], rec[4]));
            s12.push(conv(rec[5], rec[6]));
            s22.push(conv(rec[7], rec[8]));
        } else {
            s21.push(Cx::ZERO);
            s12.push(Cx::ZERO);
            s22.push(Cx::ZERO);
        }
    }

    Ok(Touchstone {
        ports,
        reference_ohm: z0,
        frequencies,
        s11,
        s21,
        s12,
        s22,
        comments,
    })
}

fn fmt(v: f64) -> String {
    format!("{v:.10e}")
}

/// Write a 2-port Touchstone text block.
pub fn write_s2p(
    frequencies: &[f64],
    s11: &[Cx],
    s21: &[Cx],
    s12: &[Cx],
    s22: &[Cx],
    z0: f64,
    comment: &str,
) -> Result<String> {
    let n = frequencies.len();
    if n == 0 || s11.len() != n || s21.len() != n || s12.len() != n || s22.len() != n {
        return Err(Error::Measurement(
            "Cannot export Touchstone: the arrays do not match in length.".into(),
        ));
    }
    let mut out = String::new();
    for line in comment.lines() {
        out.push_str("! ");
        out.push_str(line);
        out.push('\n');
    }
    out.push_str(&format!("# Hz S RI R {z0:.6}\n"));
    for i in 0..n {
        out.push_str(&format!(
            "{} {} {} {} {} {} {} {} {}\n",
            fmt(frequencies[i]),
            fmt(s11[i].re),
            fmt(s11[i].im),
            fmt(s21[i].re),
            fmt(s21[i].im),
            fmt(s12[i].re),
            fmt(s12[i].im),
            fmt(s22[i].re),
            fmt(s22[i].im)
        ));
    }
    Ok(out)
}

/// Write a 1-port Touchstone text block.
pub fn write_s1p(frequencies: &[f64], s11: &[Cx], z0: f64, comment: &str) -> Result<String> {
    if frequencies.is_empty() || s11.len() != frequencies.len() {
        return Err(Error::Measurement(
            "Cannot export S1P: the arrays do not match in length.".into(),
        ));
    }
    let mut out = String::new();
    for line in comment.lines() {
        out.push_str("! ");
        out.push_str(line);
        out.push('\n');
    }
    out.push_str(&format!("# Hz S RI R {z0:.6}\n"));
    for i in 0..frequencies.len() {
        out.push_str(&format!(
            "{} {} {}\n",
            fmt(frequencies[i]),
            fmt(s11[i].re),
            fmt(s11[i].im)
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const S2P: &str = "\
! Test data
# Hz S RI R 50
1000000 0.1 -0.2 0.7 -0.1 0.7 -0.1 -0.05 0.01
2000000 0.2 -0.3 0.6 -0.2 0.6 -0.2 -0.06 0.02
";

    #[test]
    fn parses_two_port_ri() {
        let t = parse(S2P).unwrap();
        assert_eq!(t.ports, 2);
        assert_eq!(t.point_count(), 2);
        assert!((t.frequencies[1] - 2e6).abs() < 1e-3);
        assert!((t.s21[0].re - 0.7).abs() < 1e-12);
        assert_eq!(t.reference_ohm, 50.0);
    }

    #[test]
    fn parses_mhz_ma_and_db() {
        let ma = "# MHz S MA R 50\n1 0.5 90 0.5 0 0.5 0 0.5 0\n";
        let t = parse(ma).unwrap();
        assert!((t.frequencies[0] - 1e6).abs() < 1e-6);
        assert!((t.s11[0].im - 0.5).abs() < 1e-12);

        let db = "# MHz S DB R 50\n1 -6.0206 0 -6.0206 0 0 0 0 0\n";
        let t = parse(db).unwrap();
        assert!((t.s11[0].mag() - 0.5).abs() < 1e-4);
    }

    #[test]
    fn parses_one_port() {
        let s1p = "# Hz S RI R 50\n1e6 0.3 -0.4\n2e6 0.1 0.0\n";
        let t = parse(s1p).unwrap();
        assert_eq!(t.ports, 1);
        assert_eq!(t.point_count(), 2);
        assert!((t.s11[0].mag() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn rejects_z_parameters() {
        let txt = "# Hz Z RI R 50\n1e6 50 0\n";
        assert!(parse(txt)
            .unwrap_err()
            .to_string()
            .contains("not supported"));
    }

    #[test]
    fn reports_bad_data() {
        assert!(parse("hello").is_err());
        assert!(parse("# Hz S RI\n1 2 3 4 5").is_err());
    }

    #[test]
    fn round_trip_through_writer() {
        let t = parse(S2P).unwrap();
        let text = write_s2p(
            &t.frequencies,
            &t.s11,
            &t.s21,
            &t.s12,
            &t.s22,
            50.0,
            "round trip",
        )
        .unwrap();
        let u = parse(&text).unwrap();
        assert_eq!(u.point_count(), t.point_count());
        for i in 0..t.point_count() {
            assert!((u.s21[i].mag() - t.s21[i].mag()).abs() < 1e-9);
        }
    }

    #[test]
    fn validation_catches_short_files() {
        let one = parse("# Hz S RI R 50\n1e6 0.1 0.0\n").unwrap();
        assert!(one.validate(500e6).is_err());
    }
}
