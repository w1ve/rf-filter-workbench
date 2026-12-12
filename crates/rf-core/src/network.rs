//! Lumped-element ladder network model and frequency sweeps.
//!
//! A network is a cascade of series or shunt two-terminal branches between a
//! source resistance and a load resistance. Each branch is modelled as
//!
//! ```text
//!      +--- r_series --- l_series --- c_series ---+
//!      |                                          |
//!      +-------- c_parallel || l_parallel ---------+
//! ```
//!
//! This single topology covers every part the engine produces:
//! an inductor (`l_series` plus loss `r_series` and parasitic `c_parallel`),
//! a capacitor (`c_series` plus ESR/ESL), a series LC resonator
//! (`l_series` + `c_series`) and a parallel LC resonator
//! (`l_parallel` + `c_parallel`).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f64::consts::PI;

use crate::cx::Cx;
use crate::error::{Error, Result};
use crate::twoport::{Abcd, SPars};

/// Placement of a two-terminal branch in the ladder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Placement {
    Series,
    Shunt,
}

/// Intended element type of a branch, used for designators and reporting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ElementKind {
    Inductor,
    Capacitor,
    SeriesLc,
    ParallelLc,
    Resistor,
}

impl ElementKind {
    pub fn is_reactive(self) -> bool {
        !matches!(self, ElementKind::Resistor)
    }

    pub fn label(self) -> &'static str {
        match self {
            ElementKind::Inductor => "inductor",
            ElementKind::Capacitor => "capacitor",
            ElementKind::SeriesLc => "series LC",
            ElementKind::ParallelLc => "parallel LC",
            ElementKind::Resistor => "resistor",
        }
    }
}

/// Where a component value came from. The UI shows this next to the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Provenance {
    /// Taken from a manufacturer datasheet or catalogue.
    ManufacturerDatasheet,
    /// Measured by the user on their own instrument.
    Measured,
    /// Typed in by the user.
    UserEntered,
    /// Clearly marked example value, not a manufacturer specification.
    Example,
    /// Source unknown; must not be presented as catalogue data.
    Unverified,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartKind {
    Capacitor,
    Inductor,
    Resistor,
}

/// How the physical part is built from the listed values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComboKind {
    Single,
    Series,
    Parallel,
}

/// A physical part choice attached to a branch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub part_id: Option<String>,
    pub kind: PartKind,
    /// Human label, e.g. `C0G 50 V 100 pF` or `T37-2, 14 turns`.
    pub label: String,
    /// Component values that make up the part (one for a single part).
    pub values: Vec<f64>,
    pub combo: ComboKind,
    pub tolerance_pct: f64,
    pub voltage_v: Option<f64>,
    pub current_a: Option<f64>,
    pub provenance: Provenance,
    /// Free-form construction details for the schematic and build sheet.
    pub details: BTreeMap<String, String>,
}

impl Part {
    pub fn new(kind: PartKind, label: impl Into<String>, value: f64) -> Self {
        Self {
            part_id: None,
            kind,
            label: label.into(),
            values: vec![value],
            combo: ComboKind::Single,
            tolerance_pct: 5.0,
            voltage_v: None,
            current_a: None,
            provenance: Provenance::UserEntered,
            details: BTreeMap::new(),
        }
    }
}

/// One series or shunt branch of the ladder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Branch {
    /// Reference designator. A resonator uses e.g. `L3+C3`.
    pub designator: String,
    pub placement: Placement,
    pub kind: ElementKind,
    pub l_series: Option<f64>,
    pub c_series: Option<f64>,
    pub l_parallel: Option<f64>,
    pub c_parallel: Option<f64>,
    pub r_series: Option<f64>,
    /// Ideal synthesis target (inductance or capacitance, in SI) before
    /// standard-value rounding. Kept so the UI can show ideal versus built.
    pub ideal: Option<f64>,
    pub part: Option<Part>,
    /// Coil choice for a series or parallel LC resonator. In that case `part`
    /// holds the capacitor. A plain inductor keeps its coil in `part`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inductor_part: Option<Part>,
    pub note: Option<String>,
}

impl Branch {
    pub fn series_inductor(designator: impl Into<String>, l_h: f64) -> Self {
        Self {
            designator: designator.into(),
            placement: Placement::Series,
            kind: ElementKind::Inductor,
            l_series: Some(l_h),
            c_series: None,
            l_parallel: None,
            c_parallel: None,
            r_series: None,
            ideal: Some(l_h),
            part: None,
            inductor_part: None,
            note: None,
        }
    }

    pub fn shunt_capacitor(designator: impl Into<String>, c_f: f64) -> Self {
        Self {
            designator: designator.into(),
            placement: Placement::Shunt,
            kind: ElementKind::Capacitor,
            l_series: None,
            c_series: Some(c_f),
            l_parallel: None,
            c_parallel: None,
            r_series: None,
            ideal: Some(c_f),
            part: None,
            inductor_part: None,
            note: None,
        }
    }

    pub fn series_capacitor(designator: impl Into<String>, c_f: f64) -> Self {
        Self {
            placement: Placement::Series,
            ..Self::shunt_capacitor(designator, c_f)
        }
    }

    pub fn shunt_inductor(designator: impl Into<String>, l_h: f64) -> Self {
        Self {
            placement: Placement::Shunt,
            ..Self::series_inductor(designator, l_h)
        }
    }

    pub fn series_resonator(designator: impl Into<String>, l_h: f64, c_f: f64) -> Self {
        Self {
            designator: designator.into(),
            placement: Placement::Series,
            kind: ElementKind::SeriesLc,
            l_series: Some(l_h),
            c_series: Some(c_f),
            l_parallel: None,
            c_parallel: None,
            r_series: None,
            ideal: Some(l_h),
            part: None,
            inductor_part: None,
            note: None,
        }
    }

    pub fn parallel_resonator(designator: impl Into<String>, l_h: f64, c_f: f64) -> Self {
        Self {
            designator: designator.into(),
            placement: Placement::Series,
            kind: ElementKind::ParallelLc,
            l_series: None,
            c_series: None,
            l_parallel: Some(l_h),
            c_parallel: Some(c_f),
            r_series: None,
            ideal: Some(l_h),
            part: None,
            inductor_part: None,
            note: None,
        }
    }

    /// Two-terminal impedance at `f_hz`.
    pub fn impedance_at(&self, f_hz: f64) -> Cx {
        let w = 2.0 * PI * f_hz.max(1e-6);
        let has_series =
            self.r_series.is_some() || self.l_series.is_some() || self.c_series.is_some();
        let has_parallel = self.c_parallel.is_some() || self.l_parallel.is_some();

        let mut zs = Cx::new(self.r_series.unwrap_or(0.0), 0.0);
        if let Some(l) = self.l_series {
            zs += Cx::j(w * l);
        }
        if let Some(c) = self.c_series {
            if c > 0.0 {
                zs += Cx::new(0.0, -1.0 / (w * c));
            }
        }

        let mut yp = Cx::ZERO;
        if let Some(c) = self.c_parallel {
            yp += Cx::j(w * c);
        }
        if let Some(l) = self.l_parallel {
            if l > 0.0 {
                yp += Cx::new(0.0, -1.0 / (w * l));
            }
        }

        let z = match (has_series, has_parallel) {
            (true, true) => (zs.recip() + yp).recip(),
            (true, false) => zs,
            (false, true) => yp.recip(),
            (false, false) => Cx::ZERO,
        };
        // Clamp so that a resonance (or a DC short) cannot overflow the ABCD
        // cascade into NaN. 1e12 ohm is an open and 1e-12 ohm a short in any
        // practical 1-432 MHz lumped design.
        clamp_impedance(z)
    }

    pub fn admittance_at(&self, f_hz: f64) -> Cx {
        self.impedance_at(f_hz).recip()
    }

    /// Scale every reactive element (used for Bessel normalisation).
    pub fn scale_reactive(&mut self, k: f64) {
        if let Some(v) = self.l_series.as_mut() {
            *v *= k;
        }
        if let Some(v) = self.c_series.as_mut() {
            *v *= k;
        }
        if let Some(v) = self.l_parallel.as_mut() {
            *v *= k;
        }
        if let Some(v) = self.c_parallel.as_mut() {
            *v *= k;
        }
    }

    /// Set the physical part and rebuild the electrical model from it, keeping
    /// the topology. The part's parasistic data is applied by the caller.
    pub fn set_part(&mut self, part: Part) {
        self.part = Some(part);
    }

    /// Set the coil choice of a resonator branch.
    pub fn set_inductor_part(&mut self, part: Part) {
        self.inductor_part = Some(part);
    }
}

/// A complete two-port filter network.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Network {
    pub rs_ohm: f64,
    pub rl_ohm: f64,
    /// Ideal output transformer turns ratio `n = V_ladder / V_load`.
    /// Present when the prototype's load term is not unity or when the two
    /// port impedances differ. This is a modelling device; see the warnings.
    pub transformer_ratio: Option<f64>,
    pub branches: Vec<Branch>,
}

impl Network {
    pub fn new(rs_ohm: f64, rl_ohm: f64, branches: Vec<Branch>) -> Self {
        Self {
            rs_ohm,
            rl_ohm,
            transformer_ratio: None,
            branches,
        }
    }

    /// Number of reactive elements (this is the "order" for reporting).
    pub fn reactive_element_count(&self) -> usize {
        self.branches
            .iter()
            .filter(|b| b.kind.is_reactive())
            .count()
    }

    pub fn abcd_at(&self, f_hz: f64) -> Abcd {
        let mut m = Abcd::identity();
        for b in &self.branches {
            let z = b.impedance_at(f_hz);
            let stage = match b.placement {
                Placement::Series => Abcd::series_impedance(z),
                Placement::Shunt => Abcd::shunt_admittance(z.recip()),
            };
            m = m.cascade(&stage);
        }
        if let Some(n) = self.transformer_ratio {
            m = m.cascade(&Abcd::transformer(n));
        }
        m
    }

    pub fn spars_at(&self, f_hz: f64) -> SPars {
        SPars::from_abcd(&self.abcd_at(f_hz), self.rs_ohm, self.rl_ohm)
    }

    pub fn input_impedance_at(&self, f_hz: f64) -> Cx {
        self.abcd_at(f_hz)
            .input_impedance(Cx::new(self.rl_ohm, 0.0))
    }

    pub fn output_impedance_at(&self, f_hz: f64) -> Cx {
        self.abcd_at(f_hz)
            .output_impedance(Cx::new(self.rs_ohm, 0.0))
    }

    /// Sweep the network. Points are linear in frequency, like a NanoVNA.
    pub fn sweep(&self, cfg: &SweepConfig) -> Result<Sweep> {
        cfg.validate()?;
        let freqs = cfg.frequencies();
        let n = freqs.len();
        let mut s11 = Vec::with_capacity(n);
        let mut s21 = Vec::with_capacity(n);
        let mut s12 = Vec::with_capacity(n);
        let mut s22 = Vec::with_capacity(n);
        let mut zin = Vec::with_capacity(n);
        let mut zout = Vec::with_capacity(n);

        for &f in &freqs {
            let m = self.abcd_at(f);
            let s = SPars::from_abcd(&m, self.rs_ohm, self.rl_ohm);
            s11.push(s.s11);
            s21.push(s.s21);
            s12.push(s.s12);
            s22.push(s.s22);
            zin.push(m.input_impedance(Cx::new(self.rl_ohm, 0.0)));
            zout.push(m.output_impedance(Cx::new(self.rs_ohm, 0.0)));
        }

        let gd = group_delay(&freqs, &s21);
        Ok(Sweep {
            start_hz: cfg.start_hz,
            stop_hz: cfg.stop_hz,
            points: n,
            frequencies: freqs,
            s11,
            s21,
            s12,
            s22,
            zin,
            zout,
            group_delay_s: gd,
        })
    }

    /// Clone the network with a single element scaled (Monte Carlo helper).
    pub fn with_scaled_branch(&self, index: usize, k: f64) -> Network {
        let mut net = self.clone();
        if let Some(b) = net.branches.get_mut(index) {
            b.scale_reactive(k);
        }
        net
    }
}

/// Bound a branch impedance so the cascade stays finite.
pub fn clamp_impedance(z: Cx) -> Cx {
    let m = z.mag();
    if !m.is_finite() || m > 1e12 {
        return Cx::new(1e12, 0.0);
    }
    if m < 1e-12 {
        return Cx::new(1e-12, 0.0);
    }
    z
}

/// Sweep request, mirrors the instrument settings.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SweepConfig {
    pub start_hz: f64,
    pub stop_hz: f64,
    pub points: usize,
}

impl SweepConfig {
    pub fn new(start_hz: f64, stop_hz: f64, points: usize) -> Self {
        Self {
            start_hz,
            stop_hz,
            points,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if !(self.start_hz.is_finite() && self.stop_hz.is_finite()) {
            return Err(Error::InvalidSpec(
                "Sweep frequencies must be finite numbers.".into(),
            ));
        }
        if self.start_hz <= 0.0 {
            return Err(Error::InvalidSpec(
                "Sweep start frequency must be greater than zero.".into(),
            ));
        }
        if self.stop_hz <= self.start_hz {
            return Err(Error::InvalidSpec(
                "Sweep stop frequency must be above the start frequency.".into(),
            ));
        }
        if !(2..=100_000).contains(&self.points) {
            return Err(Error::InvalidSpec(
                "Sweep must have between 2 and 100000 points.".into(),
            ));
        }
        Ok(())
    }

    pub fn frequencies(&self) -> Vec<f64> {
        let n = self.points.max(1);
        if n == 1 {
            return vec![self.start_hz];
        }
        let step = (self.stop_hz - self.start_hz) / (n - 1) as f64;
        (0..n).map(|i| self.start_hz + step * i as f64).collect()
    }

    pub fn step_hz(&self) -> f64 {
        if self.points <= 1 {
            0.0
        } else {
            (self.stop_hz - self.start_hz) / (self.points - 1) as f64
        }
    }
}

/// A simulated or measured frequency sweep.
///
/// Measured data is stored in the same structure so that overlays and metrics
/// use one code path. `source` is not part of the struct: the project record
/// carries provenance so imported data can never be mistaken for a live sweep.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sweep {
    pub start_hz: f64,
    pub stop_hz: f64,
    pub points: usize,
    pub frequencies: Vec<f64>,
    pub s11: Vec<Cx>,
    pub s21: Vec<Cx>,
    pub s12: Vec<Cx>,
    pub s22: Vec<Cx>,
    pub zin: Vec<Cx>,
    pub zout: Vec<Cx>,
    pub group_delay_s: Vec<f64>,
}

impl Sweep {
    pub fn len(&self) -> usize {
        self.frequencies.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frequencies.is_empty()
    }

    pub fn s21_db(&self) -> Vec<f64> {
        self.s21.iter().map(|s| s.db()).collect()
    }

    pub fn s11_db(&self) -> Vec<f64> {
        self.s11.iter().map(|s| s.db()).collect()
    }

    pub fn s21_phase_deg(&self) -> Vec<f64> {
        self.s21.iter().map(|s| s.phase_deg()).collect()
    }

    pub fn return_loss_db(&self) -> Vec<f64> {
        self.s11
            .iter()
            .map(|s| crate::units::return_loss_db(s.mag()))
            .collect()
    }

    pub fn vswr(&self) -> Vec<f64> {
        self.s11
            .iter()
            .map(|s| crate::units::vswr_from_gamma(s.mag()))
            .collect()
    }

    /// Linear interpolation of S21 magnitude in dB at an arbitrary frequency.
    pub fn s21_db_at(&self, f_hz: f64) -> Option<f64> {
        let y = self.s21_db();
        interpolate(&self.frequencies, &y, f_hz)
    }

    /// Index of the sample nearest `f_hz`.
    pub fn nearest_index(&self, f_hz: f64) -> usize {
        let mut best = 0;
        let mut best_d = f64::INFINITY;
        for (i, &f) in self.frequencies.iter().enumerate() {
            let d = (f - f_hz).abs();
            if d < best_d {
                best_d = d;
                best = i;
            }
        }
        best
    }
}

pub fn interpolate(xs: &[f64], ys: &[f64], x: f64) -> Option<f64> {
    if xs.len() < 2 || xs.len() != ys.len() {
        return None;
    }
    if x < xs[0] || x > xs[xs.len() - 1] {
        return None;
    }
    let mut lo = 0usize;
    let mut hi = xs.len() - 1;
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if xs[mid] <= x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let x0 = xs[lo];
    let x1 = xs[hi];
    if (x1 - x0).abs() < f64::EPSILON {
        return Some(ys[lo]);
    }
    let t = (x - x0) / (x1 - x0);
    Some(ys[lo] + t * (ys[hi] - ys[lo]))
}

/// Group delay in seconds, `-d(phi)/d(omega)` with the phase unwrapped.
pub fn group_delay(freqs: &[f64], s21: &[Cx]) -> Vec<f64> {
    let n = freqs.len();
    if n < 2 {
        return vec![0.0; n];
    }
    let mut phase: Vec<f64> = s21.iter().map(|s| s.arg()).collect();
    // Unwrap forward.
    for i in 1..n {
        let mut d = phase[i] - phase[i - 1];
        while d > PI {
            d -= 2.0 * PI;
        }
        while d < -PI {
            d += 2.0 * PI;
        }
        phase[i] = phase[i - 1] + d;
    }
    let mut out = vec![0.0; n];
    for (i, slot) in out.iter_mut().enumerate() {
        let (a, b) = if i == 0 {
            (0, 1)
        } else if i == n - 1 {
            (n - 2, n - 1)
        } else {
            (i - 1, i + 1)
        };
        let dw = 2.0 * PI * (freqs[b] - freqs[a]);
        *slot = if dw.abs() > 0.0 {
            (phase[a] - phase[b]) / dw
        } else {
            0.0
        };
    }
    out
}

/// Convenience: build designators for a list of branches.
pub fn designators(count_l: usize, count_c: usize) -> (Vec<String>, Vec<String>) {
    (
        (1..=count_l).map(|i| format!("L{i}")).collect(),
        (1..=count_c).map(|i| format!("C{i}")).collect(),
    )
}

/// Helper used by the report and build-sheet code.
pub fn summary_map(net: &Network) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    m.insert("Zs".to_string(), format!("{} ohm", net.rs_ohm));
    m.insert("Zl".to_string(), format!("{} ohm", net.rl_ohm));
    m.insert(
        "elements".to_string(),
        net.reactive_element_count().to_string(),
    );
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lp_network() -> Network {
        // 50 MHz, 5th-order Butterworth low-pass for 50 ohm.
        // Butterworth n = 5, fc = 50 MHz, 50 ohm: g = 0.618, 1.618, 2, 1.618, 0.618.
        let mut branches = vec![
            Branch::series_inductor("L1", 0.0984e-6),
            Branch::shunt_capacitor("C1", 103.0e-12),
            Branch::series_inductor("L2", 0.2575e-6),
            Branch::shunt_capacitor("C2", 103.0e-12),
            Branch::series_inductor("L3", 0.0984e-6),
        ];
        for b in &mut branches {
            b.ideal = None;
        }
        Network::new(50.0, 50.0, branches)
    }

    #[test]
    fn ideal_inductor_is_purely_reactive() {
        let b = Branch::series_inductor("L1", 1e-6);
        let z = b.impedance_at(10e6);
        assert!(z.re.abs() < 1e-12);
        assert!((z.im - 2.0 * PI * 10e6 * 1e-6).abs() < 1e-6);
    }

    #[test]
    fn parallel_resonator_is_open_at_resonance() {
        let l = 1e-6;
        let c = 253.3e-12;
        let b = Branch::parallel_resonator("L1+C1", l, c);
        let f0 = crate::units::lc_resonance_hz(l, c);
        let z = b.impedance_at(f0);
        assert!(z.mag() > 1e6, "|Z| = {}", z.mag());
    }

    #[test]
    fn dc_of_lowpass_is_transparent() {
        let net = lp_network();
        let s = net.spars_at(1e3);
        assert!(s.s21.mag() > 0.999);
        assert!(s.s11.mag() < 0.01);
    }

    #[test]
    fn lowpass_attenuates_above_cutoff() {
        let net = lp_network();
        let s = net.spars_at(150e6);
        assert!(s.s21.db() < -40.0, "S21 = {} dB", s.s21.db());
    }

    #[test]
    fn sweep_is_monotonic_in_frequency() {
        let net = lp_network();
        let cfg = SweepConfig::new(1e6, 100e6, 101);
        let sw = net.sweep(&cfg).unwrap();
        assert_eq!(sw.len(), 101);
        assert!(sw.frequencies[0] < sw.frequencies[100]);
        assert!((sw.frequencies[1] - sw.frequencies[0] - cfg.step_hz()).abs() < 1e-6);
    }

    #[test]
    fn invalid_sweep_is_rejected() {
        let net = lp_network();
        assert!(net.sweep(&SweepConfig::new(0.0, 1e6, 10)).is_err());
        assert!(net.sweep(&SweepConfig::new(1e6, 1e6, 10)).is_err());
        assert!(net.sweep(&SweepConfig::new(1e6, 2e6, 0)).is_err());
    }

    #[test]
    fn transformer_moves_load_to_design_impedance() {
        let mut net = Network::new(50.0, 200.0, vec![Branch::series_inductor("L1", 1e-9)]);
        net.transformer_ratio = Some(0.5);
        let z = net.input_impedance_at(1e3);
        // 0.5 turns ratio -> ladder sees 0.25 * 200 = 50 ohm, series L at 1 kHz is ~0.
        assert!((z.re - 50.0).abs() < 1.0, "zin = {:?}", z);
    }

    #[test]
    fn group_delay_of_a_line_is_positive() {
        let net = lp_network();
        let sw = net.sweep(&SweepConfig::new(1e6, 20e6, 51)).unwrap();
        for gd in &sw.group_delay_s {
            assert!(*gd > 0.0);
        }
    }
}
