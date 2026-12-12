//! Coaxial stub filters for the HF bands.
//!
//! A shunt stub on a through line notches when its input impedance is low. An
//! open stub is a short at odd quarter-waves; a shorted stub is a short at
//! half-waves. The K2TR plans use these two rules to notch the other HF bands
//! and leave the wanted band open.
//!
//! References:
//! * K2TR, "Coax Stub Filters", K1TTT technical reference.
//! * K1TTT, "Analysis of Single Coax Stub" and "Analysis of pairs of Coax
//!   Stubs".
//!
//! The model is a cascade of transmission-line sections and shunt stubs.
//! Cable loss is estimated from a 10 MHz loss figure and scaled by sqrt(f).
//! Connector parasitics, radiation and the exact physical layout are not
//! modelled. See `docs/coax-stub-filters.md`.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

use crate::bands;
use crate::cx::Cx;
use crate::error::{Error, Result};
use crate::network::{clamp_impedance, group_delay, interpolate, Sweep, SweepConfig};
use crate::twoport::{Abcd, SPars};

const C_M_PER_S: f64 = 299_792_458.0;
const FT_PER_M: f64 = 3.280_839_895;
const K2TR_VF: f64 = 0.66;
const CLASSIC_BANDS: [&str; 6] = ["160m", "80m", "40m", "20m", "15m", "10m"];

/// Schema version of the cable library.
pub const COAX_LIBRARY_SCHEMA: u32 = 1;

/// How the far end of a stub is terminated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StubTermination {
    Open,
    Short,
}

impl StubTermination {
    pub fn label(self) -> &'static str {
        match self {
            StubTermination::Open => "open",
            StubTermination::Short => "shorted",
        }
    }
}

/// What the stub network is designed to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoaxFamily {
    BandStop,
    BandPass,
}

impl CoaxFamily {
    pub fn label(self) -> &'static str {
        match self {
            CoaxFamily::BandStop => "band-stop / notch",
            CoaxFamily::BandPass => "band-pass",
        }
    }
}

/// One cable in the library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoaxCable {
    pub id: String,
    pub manufacturer: String,
    pub model: String,
    pub z0_ohm: f64,
    pub velocity_factor: f64,
    /// Typical loss at 10 MHz. Used only to estimate the notch depth.
    pub loss_db_per_100m_at_10mhz: f64,
    /// Where the numbers come from. Never present a typical value as a
    /// manufacturer guarantee.
    pub provenance: String,
    pub notes: String,
}

/// The cable library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoaxLibrary {
    pub schema_version: u32,
    pub cables: Vec<CoaxCable>,
}

#[allow(clippy::too_many_arguments)] // One row of a published cable table.
fn cable(
    id: &str,
    manufacturer: &str,
    model: &str,
    z0_ohm: f64,
    velocity_factor: f64,
    loss: f64,
    provenance: &str,
    notes: &str,
) -> CoaxCable {
    CoaxCable {
        id: id.into(),
        manufacturer: manufacturer.into(),
        model: model.into(),
        z0_ohm,
        velocity_factor,
        loss_db_per_100m_at_10mhz: loss,
        provenance: provenance.into(),
        notes: notes.into(),
    }
}

/// Built-in cable data. VF values are the usual published figures; the loss
/// column is a typical 10 MHz value for the notch-depth estimate.
pub fn library() -> CoaxLibrary {
    CoaxLibrary {
        schema_version: COAX_LIBRARY_SCHEMA,
        cables: vec![
            cable(
                "belden-9258",
                "Belden",
                "9258 RG-8X",
                50.0,
                0.82,
                2.6,
                "Typical published VF; verify against the datasheet. Loss is a typical 10 MHz figure.",
                "Flexible RG-8X. Common HF jumper and stub cable.",
            ),
            cable(
                "belden-9913",
                "Belden",
                "9913",
                50.0,
                0.84,
                1.3,
                "Typical published VF; verify against the datasheet. Loss is a typical 10 MHz figure.",
                "Low-loss solid polyethylene. Do not flex repeatedly.",
            ),
            cable(
                "belden-8267",
                "Belden",
                "8267 RG-213/U",
                50.0,
                0.66,
                2.0,
                "Typical published VF; verify against the datasheet. Loss is a typical 10 MHz figure.",
                "Solid polyethylene. The K2TR reference cable.",
            ),
            cable(
                "belden-8237",
                "Belden",
                "8237 RG-8/U",
                50.0,
                0.66,
                2.0,
                "Typical published VF; verify against the datasheet. Loss is a typical 10 MHz figure.",
                "Solid polyethylene. K2TR used RG-8.",
            ),
            cable(
                "belden-8262",
                "Belden",
                "8262 RG-58/U",
                50.0,
                0.66,
                4.9,
                "Typical published VF; verify against the datasheet. Loss is a typical 10 MHz figure.",
                "Small flexible cable. Higher loss gives a shallower notch.",
            ),
            cable(
                "belden-8261",
                "Belden",
                "8261 RG-11/U",
                75.0,
                0.66,
                1.6,
                "Typical published VF; verify against the datasheet. Loss is a typical 10 MHz figure.",
                "75 ohm. The ports will not match a 50 ohm system.",
            ),
            cable(
                "belden-1694a",
                "Belden",
                "1694A RG-6",
                75.0,
                0.82,
                1.8,
                "Typical published VF; verify against the datasheet. Loss is a typical 10 MHz figure.",
                "75 ohm video cable with a foam dielectric.",
            ),
            cable(
                "generic-rg6",
                "Generic",
                "RG-6",
                75.0,
                0.75,
                2.0,
                "Typical (K1TTT note)",
                "Foam dielectric. Velocity factor varies between makers.",
            ),
            cable(
                "generic-rg59",
                "Generic",
                "RG-59",
                75.0,
                0.66,
                3.0,
                "Typical (K1TTT note)",
                "75 ohm. Small and lossy; watch the power rating.",
            ),
            cable(
                "times-lmr400",
                "Times Microwave",
                "LMR-400",
                50.0,
                0.85,
                2.3,
                "Typical published VF; verify against the datasheet. Loss is a typical 10 MHz figure.",
                "Low-loss foam cable. Common HF feedline.",
            ),
            cable(
                "times-lmr240",
                "Times Microwave",
                "LMR-240",
                50.0,
                0.84,
                3.3,
                "Typical published VF; verify against the datasheet. Loss is a typical 10 MHz figure.",
                "Smaller LMR cable for short runs.",
            ),
            cable(
                "andrew-ldf4",
                "CommScope / Andrew",
                "LDF4-50A",
                50.0,
                0.88,
                0.7,
                "Typical published VF; verify against the datasheet. Loss is a typical 10 MHz figure.",
                "Heliax. Low loss and stiff; use the correct connectors.",
            ),
            cable(
                "catv-hardline",
                "Generic",
                "CATV hardline",
                75.0,
                0.82,
                0.8,
                "Typical (K2TR note: VF 0.81 to 0.83)",
                "75 ohm hardline. Check the connectors and the power rating.",
            ),
            cable(
                "belden-1671a",
                "Belden",
                "1671A RG-405",
                50.0,
                0.70,
                8.0,
                "Typical published VF; verify against the datasheet. Loss is a typical 10 MHz figure.",
                "Semi-rigid cable for small filters.",
            ),
        ],
    }
}

/// Find a cable by id.
pub fn find_cable(id: &str) -> Option<CoaxCable> {
    library().cables.into_iter().find(|c| c.id == id)
}

/// One stub in a design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoaxStub {
    pub designator: String,
    pub termination: StubTermination,
    pub length_m: f64,
    pub z0_ohm: f64,
    pub velocity_factor: f64,
    pub loss_db_per_100m_at_10mhz: f64,
    pub note: String,
}

/// A complete stub filter. The through line and the stubs normally use the
/// same cable; the model keeps the values per stub so a mixed build can be
/// described later.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoaxFilter {
    pub family: CoaxFamily,
    pub cable_id: String,
    pub cable_label: String,
    pub through_z0_ohm: f64,
    pub through_length_m: f64,
    pub stub_spacing_m: f64,
    pub stubs: Vec<CoaxStub>,
    pub system_z0_ohm: f64,
    pub design_freq_hz: f64,
    pub passband_low_hz: f64,
    pub passband_high_hz: f64,
    pub stopband_low_hz: f64,
    pub stopband_high_hz: f64,
    pub passband_loss_db: f64,
    pub stopband_attenuation_db: f64,
    pub target_notches_hz: Vec<f64>,
    /// "K2TR plan", "Computed notch" or "Computed band-pass".
    pub source: String,
    pub plan_id: String,
    pub plan_notes: String,
    pub sweep: SweepConfig,
}

/// A K2TR stub plan. Lengths are in feet for VF 0.66 and are scaled to the
/// selected cable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoaxPlan {
    pub id: String,
    pub band_id: String,
    pub name: String,
    pub family: CoaxFamily,
    pub lengths_ft_vf066: Vec<f64>,
    pub terminations: Vec<StubTermination>,
    pub notches_mhz: Vec<f64>,
    pub notes: String,
}

fn plan(
    id: &str,
    band_id: &str,
    name: &str,
    lengths: Vec<f64>,
    terminations: Vec<StubTermination>,
    notches: Vec<f64>,
    notes: &str,
) -> CoaxPlan {
    CoaxPlan {
        id: id.into(),
        band_id: band_id.into(),
        name: name.into(),
        family: CoaxFamily::BandPass,
        lengths_ft_vf066: lengths,
        terminations,
        notches_mhz: notches,
        notes: notes.into(),
    }
}

/// The K2TR plans from the K1TTT technical reference.
pub fn plans() -> Vec<CoaxPlan> {
    use StubTermination::{Open, Short};
    vec![
        plan(
            "k2tr-160",
            "160m",
            "160 m: one 92 ft shorted stub",
            vec![92.0],
            vec![Short],
            vec![3.75, 7.1, 14.1, 21.2, 28.5],
            "K2TR: a 92 ft shorted stub is intended to notch 80, 40, 20, 15 and 10 m. The depth at each band centre depends on cable loss and the plan's compromise.",
        ),
        plan(
            "k2tr-80",
            "80m",
            "80 m: one 46 ft shorted stub",
            vec![46.0],
            vec![Short],
            vec![7.1, 14.1, 21.2, 28.5],
            "K2TR: a 46 ft shorted stub is intended to notch 40, 20, 15 and 10 m.",
        ),
        plan(
            "k2tr-40",
            "40m",
            "40 m: three stubs (23 ft, 15 ft 3 in, 7 ft 8 in)",
            vec![23.0, 15.25, 7.666_667],
            vec![Short, Short, Open],
            vec![14.1, 21.2, 28.5],
            "K2TR: 23 ft shorted is intended to notch 20 and 10 m; 15 ft 3 in shorted notches 15 m; the 7 ft 8 in open stub compensates the 15 ft 3 in stub.",
        ),
        plan(
            "k2tr-20",
            "20m",
            "20 m: two stubs (23 ft open, 11 ft 6 in shorted)",
            vec![23.0, 11.5],
            vec![Open, Short],
            vec![7.1, 21.2, 28.5],
            "K2TR: 23 ft open is intended to notch 40 and 15 m; 11 ft 6 in shorted notches 10 m.",
        ),
        plan(
            "k2tr-15",
            "15m",
            "15 m: one 23 ft shorted stub",
            vec![23.0],
            vec![Short],
            vec![14.1, 28.5],
            "K2TR: a 23 ft shorted stub is intended to notch 10 and 20 m.",
        ),
        plan(
            "k2tr-10",
            "10m",
            "10 m: two open stubs (11 ft 6 in, 23 ft)",
            vec![11.5, 23.0],
            vec![Open, Open],
            vec![14.1, 7.1, 21.2],
            "K2TR: 11 ft 6 in open is intended to notch 20 m; 23 ft open notches 40 and 15 m.",
        ),
    ]
}

/// What the user asks the coax designer to do.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoaxRequest {
    pub family: CoaxFamily,
    pub cable_id: String,
    /// A band preset id, or "custom".
    pub band_id: String,
    pub passband_low_hz: f64,
    pub passband_high_hz: f64,
    pub stopband_low_hz: f64,
    pub stopband_high_hz: f64,
    pub passband_loss_db: f64,
    pub stopband_attenuation_db: f64,
    /// 0 selects the K2TR plan for a band-pass design.
    pub stub_count: u8,
    pub stub_termination: StubTermination,
    pub stub_spacing_m: f64,
    pub through_length_m: f64,
    pub system_z0_ohm: f64,
    pub sweep: SweepConfig,
}

/// One notch in the simulated response.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoaxNotch {
    pub frequency_hz: f64,
    pub attenuation_db: f64,
    #[serde(default)]
    pub target_hz: f64,
    #[serde(default)]
    pub attenuation_at_target_db: f64,
    pub target: bool,
}

/// Response metrics for a stub filter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoaxMetrics {
    pub passband_insertion_loss_db: f64,
    pub passband_ripple_db: f64,
    pub passband_vswr_max: f64,
    pub stopband_min_attenuation_db: f64,
    /// -3 dB width of a band-stop notch. `None` for a band-pass design.
    #[serde(default)]
    pub notch_bandwidth_hz: Option<f64>,
    pub notches: Vec<CoaxNotch>,
    pub passband_low_hz: f64,
    pub passband_high_hz: f64,
    pub stopband_low_hz: f64,
    pub stopband_high_hz: f64,
}

/// A stub with the values the build sheet and the diagram need.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoaxStubReport {
    pub designator: String,
    pub termination: StubTermination,
    pub length_m: f64,
    pub length_ft: f64,
    pub electrical_deg: f64,
    pub quarter_wave_open: bool,
    pub note: String,
}

/// A complete coax design.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CoaxDesign {
    pub filter: CoaxFilter,
    pub sweep: Sweep,
    pub metrics: CoaxMetrics,
    pub stubs: Vec<CoaxStubReport>,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
    pub meets_spec: bool,
}

/// Options for measurement-guided length trimming.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoaxOptimizeOptions {
    pub max_change_pct: f64,
    pub step_pct: f64,
    pub passes: usize,
}

impl Default for CoaxOptimizeOptions {
    fn default() -> Self {
        Self {
            max_change_pct: 10.0,
            step_pct: 0.5,
            passes: 3,
        }
    }
}

/// One suggested length change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoaxLengthSuggestion {
    pub designator: String,
    pub current_length_m: f64,
    pub suggested_length_m: f64,
    pub change_pct: f64,
    pub rationale: String,
}

/// The result of fitting stub lengths to a measured sweep.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CoaxTuningReport {
    pub suggestions: Vec<CoaxLengthSuggestion>,
    pub confidence: String,
    pub residual: f64,
    pub before: CoaxMetrics,
    pub after: Option<CoaxMetrics>,
    pub after_warnings: Vec<String>,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
}

/// Quarter-wave length in metres for a cable with velocity factor `vf`.
pub fn quarter_wave_m(f_hz: f64, vf: f64) -> f64 {
    75.0 * vf / (f_hz / 1e6).max(1e-9)
}

/// Electrical length in degrees at `f_hz`.
pub fn electrical_degrees(length_m: f64, vf: f64, f_hz: f64) -> f64 {
    360.0 * f_hz * length_m / (C_M_PER_S * vf.max(1e-6))
}

fn cexp(z: Cx) -> Cx {
    let e = z.re.exp();
    Cx::new(e * z.im.cos(), e * z.im.sin())
}

fn ctanh(z: Cx) -> Cx {
    let e2 = cexp(z * 2.0);
    (e2 - Cx::ONE) / (e2 + Cx::ONE)
}

fn csinh(z: Cx) -> Cx {
    let ep = cexp(z);
    let em = cexp(-z);
    (ep - em) * 0.5
}

fn ccosh(z: Cx) -> Cx {
    let ep = cexp(z);
    let em = cexp(-z);
    (ep + em) * 0.5
}

fn alpha_np_per_m(loss_db_per_100m_at_10mhz: f64, f_hz: f64) -> f64 {
    let db_per_m = loss_db_per_100m_at_10mhz.max(0.0) / 100.0;
    db_per_m * (f_hz / 10e6).max(0.01).sqrt() / 8.686
}

/// Input impedance of a shunt stub at `f_hz`.
pub fn stub_impedance(stub: &CoaxStub, f_hz: f64) -> Cx {
    let z0 = stub.z0_ohm.max(1.0);
    let vf = stub.velocity_factor.clamp(0.3, 1.0);
    let beta = 2.0 * PI * f_hz / (C_M_PER_S * vf);
    let alpha = alpha_np_per_m(stub.loss_db_per_100m_at_10mhz, f_hz);
    let gl = Cx::new(
        alpha * stub.length_m.max(1e-6),
        beta * stub.length_m.max(1e-6),
    );
    let t = ctanh(gl);
    let z = match stub.termination {
        StubTermination::Open => Cx::new(z0, 0.0) / t,
        StubTermination::Short => Cx::new(z0, 0.0) * t,
    };
    clamp_impedance(z)
}

fn line_abcd(z0: f64, vf: f64, loss_db_per_100m_at_10mhz: f64, length_m: f64, f_hz: f64) -> Abcd {
    if length_m <= 0.0 {
        return Abcd::identity();
    }
    let beta = 2.0 * PI * f_hz / (C_M_PER_S * vf.clamp(0.3, 1.0));
    let alpha = alpha_np_per_m(loss_db_per_100m_at_10mhz, f_hz);
    let gl = Cx::new(alpha * length_m, beta * length_m);
    let ch = ccosh(gl);
    let sh = csinh(gl);
    Abcd {
        a: ch,
        b: sh * z0,
        c: sh * (1.0 / z0),
        d: ch,
    }
}

/// ABCD matrix of the whole stub filter at `f_hz`.
pub fn filter_abcd(filter: &CoaxFilter, f_hz: f64) -> Abcd {
    let half = filter.through_length_m.max(0.0) * 0.5;
    let vf = filter
        .stubs
        .first()
        .map(|s| s.velocity_factor)
        .unwrap_or(0.66);
    let loss = filter
        .stubs
        .first()
        .map(|s| s.loss_db_per_100m_at_10mhz)
        .unwrap_or(0.0);
    let mut m = line_abcd(filter.through_z0_ohm, vf, loss, half, f_hz);
    for (i, stub) in filter.stubs.iter().enumerate() {
        let y = stub_impedance(stub, f_hz).recip();
        m = m.cascade(&Abcd::shunt_admittance(y));
        if i + 1 < filter.stubs.len() {
            m = m.cascade(&line_abcd(
                filter.through_z0_ohm,
                vf,
                loss,
                filter.stub_spacing_m.max(0.0),
                f_hz,
            ));
        }
    }
    m.cascade(&line_abcd(filter.through_z0_ohm, vf, loss, half, f_hz))
}

/// Sweep the stub filter.
pub fn sweep(filter: &CoaxFilter, cfg: &SweepConfig) -> Result<Sweep> {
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
        let m = filter_abcd(filter, f);
        let s = SPars::from_abcd(&m, filter.system_z0_ohm, filter.system_z0_ohm);
        s11.push(s.s11);
        s21.push(s.s21);
        s12.push(s.s12);
        s22.push(s.s22);
        zin.push(m.input_impedance(Cx::new(filter.system_z0_ohm, 0.0)));
        zout.push(m.output_impedance(Cx::new(filter.system_z0_ohm, 0.0)));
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

fn in_band(f: f64, lo: f64, hi: f64) -> bool {
    f >= lo && f <= hi
}

fn passband_intervals(filter: &CoaxFilter, sweep: &Sweep) -> Vec<(f64, f64)> {
    match filter.family {
        CoaxFamily::BandPass => vec![(filter.passband_low_hz, filter.passband_high_hz)],
        CoaxFamily::BandStop => {
            let mut out = Vec::new();
            if filter.stopband_low_hz > sweep.start_hz {
                out.push((sweep.start_hz, filter.stopband_low_hz.min(sweep.stop_hz)));
            }
            if filter.stopband_high_hz < sweep.stop_hz {
                out.push((filter.stopband_high_hz.max(sweep.start_hz), sweep.stop_hz));
            }
            out
        }
    }
}

fn metrics(filter: &CoaxFilter, sweep: &Sweep) -> Result<CoaxMetrics> {
    let pass = passband_intervals(filter, sweep);
    let pass_idx: Vec<usize> = sweep
        .frequencies
        .iter()
        .enumerate()
        .filter(|(_, f)| pass.iter().any(|(a, b)| in_band(**f, *a, *b)))
        .map(|(i, _)| i)
        .collect();
    if pass_idx.is_empty() {
        return Err(Error::InvalidSpec(
            "The sweep does not contain the filter passband. Widen the sweep.".into(),
        ));
    }
    let s21_db = sweep.s21_db();
    let ref_db = pass_idx
        .iter()
        .map(|&i| s21_db[i])
        .fold(f64::NEG_INFINITY, f64::max);
    let min_db = pass_idx
        .iter()
        .map(|&i| s21_db[i])
        .fold(f64::INFINITY, f64::min);
    let vswr_max = pass_idx
        .iter()
        .map(|&i| crate::units::vswr_from_gamma(sweep.s11[i].mag()))
        .fold(0.0f64, f64::max);

    let mut notches = Vec::new();
    for &target in &filter.target_notches_hz {
        let lo = target * 0.9;
        let hi = target * 1.1;
        let mut best: Option<(f64, f64)> = None;
        for (i, &f) in sweep.frequencies.iter().enumerate() {
            if in_band(f, lo, hi) {
                let att = ref_db - s21_db[i];
                if best.map(|(_, a)| att > a).unwrap_or(true) {
                    best = Some((f, att));
                }
            }
        }
        if let Some((f, att)) = best {
            let at_target = ref_db - s21_db[sweep.nearest_index(target)];
            notches.push(CoaxNotch {
                frequency_hz: f,
                attenuation_db: att,
                target_hz: target,
                attenuation_at_target_db: at_target,
                target: true,
            });
        }
    }

    // A band-stop has a real stopband, so the worst point in it is the figure.
    // A stub band-pass has narrow notches: a single stub cannot hold the same
    // depth across a whole 5 % band, so the depth at each target is the figure.
    let stop_min = match filter.family {
        CoaxFamily::BandStop => {
            let mut min = f64::INFINITY;
            let mut any = false;
            for (i, &f) in sweep.frequencies.iter().enumerate() {
                if in_band(f, filter.stopband_low_hz, filter.stopband_high_hz) {
                    any = true;
                    min = min.min(ref_db - s21_db[i]);
                }
            }
            if any {
                min
            } else {
                0.0
            }
        }
        CoaxFamily::BandPass => {
            // Judge the notch at the band centre the plan targets, not at the
            // deepest point inside a 10 % window: a plan can be 28 dB deep at
            // 3.5 MHz and only 9 dB deep at the 3.75 MHz target.
            let mut min = f64::INFINITY;
            for n in &notches {
                min = min.min(n.attenuation_at_target_db);
            }
            if min.is_finite() {
                min
            } else {
                0.0
            }
        }
    };

    let notch_bandwidth_hz = match filter.family {
        CoaxFamily::BandStop => notch_width(
            sweep,
            &s21_db,
            ref_db,
            (filter.stopband_low_hz * filter.stopband_high_hz).sqrt(),
        ),
        CoaxFamily::BandPass => None,
    };

    Ok(CoaxMetrics {
        passband_insertion_loss_db: -ref_db,
        passband_ripple_db: ref_db - min_db,
        passband_vswr_max: vswr_max,
        stopband_min_attenuation_db: stop_min,
        notch_bandwidth_hz,
        notches,
        passband_low_hz: filter.passband_low_hz,
        passband_high_hz: filter.passband_high_hz,
        stopband_low_hz: filter.stopband_low_hz,
        stopband_high_hz: filter.stopband_high_hz,
    })
}

/// -3 dB width of the notch around `center`, interpolated at the crossings.
fn notch_width(sweep: &Sweep, s21_db: &[f64], ref_db: f64, center: f64) -> Option<f64> {
    if sweep.len() < 3 {
        return None;
    }
    let threshold = ref_db - 3.0;
    let i0 = sweep.nearest_index(center);
    if s21_db[i0] > threshold {
        return None;
    }
    let mut lo = i0;
    while lo > 0 && s21_db[lo] < threshold {
        lo -= 1;
    }
    let mut hi = i0;
    while hi + 1 < s21_db.len() && s21_db[hi] < threshold {
        hi += 1;
    }
    let cross = |a: usize, b: usize| -> f64 {
        let fa = sweep.frequencies[a];
        let fb = sweep.frequencies[b];
        let da = s21_db[a];
        let db = s21_db[b];
        if (db - da).abs() < 1e-12 {
            return fa;
        }
        fa + (threshold - da) * (fb - fa) / (db - da)
    };
    let left = if lo > 0 {
        cross(lo, lo + 1)
    } else {
        sweep.frequencies[0]
    };
    let right = if hi + 1 < s21_db.len() {
        cross(hi, hi + 1)
    } else {
        *sweep.frequencies.last()?
    };
    Some((right - left).max(0.0))
}

fn is_odd_quarter(deg: f64) -> bool {
    let m = (deg - 90.0).rem_euclid(180.0);
    m < 5.0 || m > 175.0
}

fn stub_report(stub: &CoaxStub, design_freq_hz: f64) -> CoaxStubReport {
    let deg = electrical_degrees(stub.length_m, stub.velocity_factor, design_freq_hz);
    let quarter = stub.termination == StubTermination::Open && is_odd_quarter(deg);
    let note = if quarter {
        "1/4-wave open end: insulate it; the RF voltage is high.".to_string()
    } else {
        match stub.termination {
            StubTermination::Open => "Open end.".to_string(),
            StubTermination::Short => "Shorted end.".to_string(),
        }
    };
    CoaxStubReport {
        designator: stub.designator.clone(),
        termination: stub.termination,
        length_m: stub.length_m,
        length_ft: stub.length_m * FT_PER_M,
        electrical_deg: deg,
        quarter_wave_open: quarter,
        note,
    }
}

/// Build the report for an existing filter and sweep.
pub fn report(filter: &CoaxFilter, cfg: &SweepConfig) -> Result<CoaxDesign> {
    let sweep = sweep(filter, cfg)?;
    let metrics = metrics(filter, &sweep)?;
    let stubs: Vec<CoaxStubReport> = filter
        .stubs
        .iter()
        .map(|s| stub_report(s, filter.design_freq_hz))
        .collect();
    let mut warnings = Vec::new();
    let mut notes = vec![
        "K2TR plans: an open stub notches at odd quarter-waves; a shorted stub notches at half-waves.".to_string(),
        "Lengths are physical, from the centre of the through line to the stub end.".to_string(),
        "Cable loss is estimated from the 10 MHz figure and scaled by sqrt(f). It sets the notch depth; connector loss and radiation are not modelled.".to_string(),
        "Calibrate the VNA at the filter reference plane before comparing or trimming.".to_string(),
    ];
    if !filter.plan_notes.is_empty() {
        notes.push(filter.plan_notes.clone());
    }
    for s in &stubs {
        if s.quarter_wave_open {
            warnings.push(format!(
                "{} is a 1/4-wave open stub. Insulate the open end carefully: the RF voltage there is high and can arc. Keep it clear of metal and seal the end.",
                s.designator
            ));
        }
    }
    if metrics.stopband_min_attenuation_db + 0.02 < filter.stopband_attenuation_db {
        warnings.push(format!(
            "The stopband gives {:.1} dB; the request is {:.1} dB. A lower-loss cable or a longer stub can deepen the notch.",
            metrics.stopband_min_attenuation_db, filter.stopband_attenuation_db
        ));
    }
    if metrics.passband_insertion_loss_db > filter.passband_loss_db + 0.02 {
        warnings.push(format!(
            "The passband loss is {:.2} dB; the allowance is {:.2} dB.",
            metrics.passband_insertion_loss_db, filter.passband_loss_db
        ));
    }
    if (filter.through_z0_ohm - filter.system_z0_ohm).abs() > 0.5 {
        warnings.push(format!(
            "The cable is {:.0} ohm and the system is {:.0} ohm. The ports will not match; use a cable of the system impedance or a transformer.",
            filter.through_z0_ohm, filter.system_z0_ohm
        ));
    }
    for notch in &metrics.notches {
        if let Some(&target) = filter
            .target_notches_hz
            .iter()
            .find(|t| (*t - notch.frequency_hz).abs() / t.max(1.0) < 0.1)
        {
            let err = (notch.frequency_hz - target).abs() / target.max(1.0);
            if err > 0.02 {
                warnings.push(format!(
                    "The notch is at {:.3} MHz, {:.1} % from the {:.3} MHz target. Trim the stub to move it.",
                    notch.frequency_hz / 1e6,
                    err * 100.0,
                    target / 1e6
                ));
            }
        }
    }
    if filter.stub_spacing_m > 0.01 {
        notes.push(
            "Stubs at one point give the deepest notch. Spacing them by a quarter-wave reduces the passband impedance change but can raise the notch impedance."
                .to_string(),
        );
    }
    if filter.source == "K2TR plan"
        && (filter
            .stubs
            .first()
            .map(|s| s.velocity_factor)
            .unwrap_or(0.66)
            - K2TR_VF)
            .abs()
            > 0.01
    {
        notes.push(
            "K2TR lengths are scaled from VF 0.66 to the selected cable. Check the notch frequencies after the build."
                .to_string(),
        );
    }
    let meets_spec = metrics.passband_insertion_loss_db <= filter.passband_loss_db + 0.02
        && metrics.stopband_min_attenuation_db + 0.02 >= filter.stopband_attenuation_db;
    Ok(CoaxDesign {
        filter: filter.clone(),
        sweep,
        metrics,
        stubs,
        warnings,
        notes,
        meets_spec,
    })
}

fn validate(req: &CoaxRequest, cable: &CoaxCable) -> Result<()> {
    if !(1.0..=1000.0).contains(&req.system_z0_ohm) {
        return Err(Error::InvalidSpec(
            "System impedance must be between 1 and 1000 ohm.".into(),
        ));
    }
    if !(0.0..=100.0).contains(&req.stub_spacing_m) {
        return Err(Error::InvalidSpec(
            "Stub spacing must be between 0 and 100 m.".into(),
        ));
    }
    if !(0.0..=10.0).contains(&req.through_length_m) {
        return Err(Error::InvalidSpec(
            "Through-line length must be between 0 and 10 m.".into(),
        ));
    }
    if !(0.1..=100.0).contains(&req.stopband_attenuation_db) {
        return Err(Error::InvalidSpec(
            "Stopband attenuation must be between 0.1 and 100 dB.".into(),
        ));
    }
    if !(0.0..=10.0).contains(&req.passband_loss_db) {
        return Err(Error::InvalidSpec(
            "Passband loss allowance must be between 0 and 10 dB.".into(),
        ));
    }
    if req.family == CoaxFamily::BandPass
        && !(req.passband_low_hz > 0.0 && req.passband_high_hz > req.passband_low_hz)
    {
        return Err(Error::InvalidSpec(
            "The band-pass needs a passband with the upper edge above the lower edge.".into(),
        ));
    }
    if req.family == CoaxFamily::BandStop
        && !(req.stopband_low_hz > 0.0 && req.stopband_high_hz > req.stopband_low_hz)
    {
        return Err(Error::InvalidSpec(
            "The band-stop needs a notch with the upper edge above the lower edge.".into(),
        ));
    }
    if cable.velocity_factor < 0.3 || cable.velocity_factor > 1.0 {
        return Err(Error::InvalidSpec(
            "The cable velocity factor is outside 0.3 to 1.0.".into(),
        ));
    }
    req.sweep.validate()?;
    Ok(())
}

fn adjacent_notches(req: &CoaxRequest, count: usize) -> Vec<f64> {
    let center = (req.passband_low_hz * req.passband_high_hz).sqrt();
    let mut others: Vec<bands::BandPreset> = bands::presets()
        .into_iter()
        .filter(|b| CLASSIC_BANDS.contains(&b.id.as_str()) && b.id != req.band_id)
        .collect();
    others.sort_by(|a, b| {
        a.low_hz
            .partial_cmp(&b.low_hz)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let lower: Vec<&bands::BandPreset> = others.iter().filter(|b| b.high_hz < center).collect();
    let upper: Vec<&bands::BandPreset> = others.iter().filter(|b| b.low_hz > center).collect();
    let mut out = Vec::new();
    let mut li = lower.len();
    let mut ui = 0;
    while out.len() < count {
        let l = if li > 0 { Some(lower[li - 1]) } else { None };
        let u = if ui < upper.len() {
            Some(upper[ui])
        } else {
            None
        };
        match (l, u) {
            (Some(l), Some(u)) => {
                let dl = center - l.high_hz;
                let du = u.low_hz - center;
                if dl <= du {
                    out.push((l.low_hz + l.high_hz) / 2.0);
                    li -= 1;
                } else {
                    out.push((u.low_hz + u.high_hz) / 2.0);
                    ui += 1;
                }
            }
            (Some(l), None) => {
                out.push((l.low_hz + l.high_hz) / 2.0);
                li -= 1;
            }
            (None, Some(u)) => {
                out.push((u.low_hz + u.high_hz) / 2.0);
                ui += 1;
            }
            (None, None) => break,
        }
    }
    out
}

/// Design a stub filter from the request.
pub fn design(req: &CoaxRequest) -> Result<CoaxDesign> {
    let cable = find_cable(&req.cable_id)
        .ok_or_else(|| Error::InvalidSpec(format!("Unknown coax cable '{}'.", req.cable_id)))?;
    validate(req, &cable)?;
    let plan = if req.family == CoaxFamily::BandPass && req.stub_count == 0 {
        plans().into_iter().find(|p| p.band_id == req.band_id)
    } else {
        None
    };
    let (stubs, design_freq_hz, targets, source, plan_id, plan_notes) = if let Some(plan) = plan {
        let scale = cable.velocity_factor / K2TR_VF;
        let stubs = plan
            .lengths_ft_vf066
            .iter()
            .zip(plan.terminations.iter())
            .enumerate()
            .map(|(i, (ft, term))| CoaxStub {
                designator: format!("S{}", i + 1),
                termination: *term,
                length_m: ft * 0.3048 * scale,
                z0_ohm: cable.z0_ohm,
                velocity_factor: cable.velocity_factor,
                loss_db_per_100m_at_10mhz: cable.loss_db_per_100m_at_10mhz,
                note: plan.notes.clone(),
            })
            .collect();
        let design_freq = (req.passband_low_hz * req.passband_high_hz).sqrt();
        (
            stubs,
            design_freq,
            plan.notches_mhz.iter().map(|f| f * 1e6).collect(),
            "K2TR plan".to_string(),
            plan.id.clone(),
            plan.notes.clone(),
        )
    } else if req.family == CoaxFamily::BandStop {
        let center = (req.stopband_low_hz * req.stopband_high_hz).sqrt();
        let length = match req.stub_termination {
            StubTermination::Open => quarter_wave_m(center, cable.velocity_factor),
            StubTermination::Short => 2.0 * quarter_wave_m(center, cable.velocity_factor),
        };
        let count = req.stub_count.max(1) as usize;
        let stubs: Vec<CoaxStub> = (0..count)
            .map(|i| CoaxStub {
                designator: format!("S{}", i + 1),
                termination: req.stub_termination,
                length_m: length,
                z0_ohm: cable.z0_ohm,
                velocity_factor: cable.velocity_factor,
                loss_db_per_100m_at_10mhz: cable.loss_db_per_100m_at_10mhz,
                note: String::new(),
            })
            .collect();
        (
            stubs,
            center,
            vec![center],
            "Computed notch".to_string(),
            String::new(),
            String::new(),
        )
    } else {
        let count = req.stub_count.max(1) as usize;
        let targets = adjacent_notches(req, count);
        if targets.is_empty() {
            return Err(Error::InvalidSpec(
                "No other HF band is available to notch. Choose a custom passband or a K2TR band."
                    .into(),
            ));
        }
        let stubs = targets
            .iter()
            .enumerate()
            .map(|(i, f)| CoaxStub {
                designator: format!("S{}", i + 1),
                termination: StubTermination::Open,
                length_m: quarter_wave_m(*f, cable.velocity_factor),
                z0_ohm: cable.z0_ohm,
                velocity_factor: cable.velocity_factor,
                loss_db_per_100m_at_10mhz: cable.loss_db_per_100m_at_10mhz,
                note: String::new(),
            })
            .collect();
        let design_freq = (req.passband_low_hz * req.passband_high_hz).sqrt();
        (
            stubs,
            design_freq,
            targets,
            "Computed band-pass".to_string(),
            String::new(),
            String::new(),
        )
    };
    let (pass_low, pass_high) = match req.family {
        CoaxFamily::BandPass => (req.passband_low_hz, req.passband_high_hz),
        CoaxFamily::BandStop => (req.sweep.start_hz, req.stopband_low_hz),
    };
    let filter = CoaxFilter {
        family: req.family,
        cable_id: cable.id.clone(),
        cable_label: format!("{} {}", cable.manufacturer, cable.model),
        through_z0_ohm: cable.z0_ohm,
        through_length_m: req.through_length_m,
        stub_spacing_m: req.stub_spacing_m,
        stubs,
        system_z0_ohm: req.system_z0_ohm,
        design_freq_hz,
        passband_low_hz: pass_low,
        passband_high_hz: pass_high,
        stopband_low_hz: req.stopband_low_hz,
        stopband_high_hz: req.stopband_high_hz,
        passband_loss_db: req.passband_loss_db,
        stopband_attenuation_db: req.stopband_attenuation_db,
        target_notches_hz: targets,
        source,
        plan_id,
        plan_notes,
        sweep: req.sweep,
    };
    report(&filter, &req.sweep)
}

fn in_passband(filter: &CoaxFilter, f: f64) -> bool {
    match filter.family {
        CoaxFamily::BandPass => in_band(f, filter.passband_low_hz, filter.passband_high_hz),
        CoaxFamily::BandStop => !in_band(f, filter.stopband_low_hz, filter.stopband_high_hz),
    }
}

/// Fit the stub lengths to a measured sweep. The fit uses S21 only, a
/// coordinate search over each length, and a bounded trim range. It never
/// changes the design; the caller applies the suggestions.
pub fn optimize(
    filter: &CoaxFilter,
    measured: &Sweep,
    options: &CoaxOptimizeOptions,
) -> Result<CoaxTuningReport> {
    if measured.len() < 8 {
        return Err(Error::Measurement(
            "At least eight measured points are needed to trim the stubs.".into(),
        ));
    }
    let start = measured.start_hz.max(1e6);
    let stop = measured.stop_hz;
    if stop <= start {
        return Err(Error::Measurement(
            "The measurement frequency range is empty.".into(),
        ));
    }
    let cfg = SweepConfig::new(start, stop, 240);
    let base = sweep(filter, &cfg)?;
    let measured_db = measured.s21_db();
    let mut targets: Vec<Option<f64>> = Vec::with_capacity(base.len());
    let mut weights: Vec<f64> = Vec::with_capacity(base.len());
    for &f in &base.frequencies {
        if let Some(m) = interpolate(&measured.frequencies, &measured_db, f) {
            targets.push(Some(m));
            weights.push(if in_passband(filter, f) { 1.0 } else { 1.5 });
        } else {
            targets.push(None);
            weights.push(0.0);
        }
    }
    let count = targets.iter().filter(|t| t.is_some()).count();
    if count < 8 {
        return Err(Error::Measurement(
            "Fewer than eight measured points fall inside the design sweep.".into(),
        ));
    }
    let error = |sw: &Sweep| -> f64 {
        let mut sum = 0.0;
        let mut n = 0usize;
        for (i, target) in targets.iter().enumerate() {
            if let Some(m) = target {
                let e = weights[i] * (m - sw.s21[i].db());
                sum += e * e;
                n += 1;
            }
        }
        (sum / n.max(1) as f64).sqrt()
    };
    let initial = error(&base);
    let mut best = filter.clone();
    let mut best_err = initial;
    let step_pct = options.step_pct.clamp(0.1, 5.0);
    let max_pct = options.max_change_pct.clamp(0.5, 25.0);
    let steps = (max_pct / step_pct).round() as i32;
    // Bound every trial against the design length, not the current best: a
    // multi-pass search would otherwise walk past the promised trim range.
    let bounds: Vec<(f64, f64)> = filter
        .stubs
        .iter()
        .map(|s| {
            let l = s.length_m.max(0.01);
            (l * (1.0 - max_pct / 100.0), l * (1.0 + max_pct / 100.0))
        })
        .collect();
    for _ in 0..options.passes.clamp(1, 6) {
        for (s, bound) in bounds.iter().enumerate().take(best.stubs.len()) {
            let current = best.stubs[s].length_m;
            let mut local_len = current;
            let mut local_err = best_err;
            for k in -steps..=steps {
                if k == 0 {
                    continue;
                }
                let factor = 1.0 + (k as f64) * step_pct / 100.0;
                let trial_len = (current * factor).clamp(bound.0, bound.1);
                if trial_len < 0.01 {
                    continue;
                }
                let mut trial = best.clone();
                trial.stubs[s].length_m = trial_len;
                let sw = sweep(&trial, &cfg)?;
                let e = error(&sw);
                if e < local_err {
                    local_err = e;
                    local_len = trial_len;
                }
            }
            best.stubs[s].length_m = local_len;
            best_err = local_err;
        }
    }
    let before = report(filter, &filter.sweep)?;
    let after = report(&best, &filter.sweep)?;
    let mut suggestions = Vec::new();
    for (i, stub) in best.stubs.iter().enumerate() {
        let current = filter.stubs[i].length_m;
        let change = 100.0 * (stub.length_m - current) / current.max(1e-9);
        if change.abs() >= 0.2 {
            suggestions.push(CoaxLengthSuggestion {
                designator: stub.designator.clone(),
                current_length_m: current,
                suggested_length_m: stub.length_m,
                change_pct: change,
                rationale: format!(
                    "The measurement fits a stub {:+.1} % {} than the design. A shorter stub moves its notch up in frequency; a longer stub moves it down.",
                    change,
                    if change < 0.0 { "shorter" } else { "longer" }
                ),
            });
        }
    }
    let residual = if initial > 0.05 {
        (best_err / initial).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let max_change = suggestions
        .iter()
        .map(|s| s.change_pct.abs())
        .fold(0.0f64, f64::max);
    let confidence = if suggestions.is_empty() {
        "low"
    } else if residual < 0.4 && max_change < 5.0 {
        "high"
    } else if residual < 0.7 && max_change < 10.0 {
        "medium"
    } else {
        "low"
    };
    let mut notes = vec![
        "The fit compares measured and simulated S21 only; it does not adjust the cable loss or the connectors.".to_string(),
        "Trim a little at a time, re-measure, and keep each version as a revision.".to_string(),
    ];
    let mut warnings = Vec::new();
    if residual > 0.7 {
        warnings.push(
            "More than 70 % of the difference is not explained by the stub lengths. Check the calibration plane, connectors and the cable before cutting."
                .to_string(),
        );
    }
    if max_change >= max_pct - 0.2 {
        warnings.push(format!(
            "One suggestion is at the {max_pct:.0} % trim limit. Check the measurement and the calibration plane before cutting that far."
        ));
    }
    if suggestions.is_empty() {
        notes.push(
            "No length change improves the fit by more than 0.2 %. The stubs are as close as the model allows."
                .to_string(),
        );
    }
    Ok(CoaxTuningReport {
        suggestions,
        confidence: confidence.to_string(),
        residual,
        before: before.metrics,
        after: Some(after.metrics),
        after_warnings: after.warnings,
        notes,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req_band_pass(band: &str, cable: &str) -> CoaxRequest {
        let b = bands::find(band).unwrap();
        CoaxRequest {
            family: CoaxFamily::BandPass,
            cable_id: cable.into(),
            band_id: band.into(),
            passband_low_hz: b.low_hz,
            passband_high_hz: b.high_hz,
            stopband_low_hz: b.low_hz * 0.95,
            stopband_high_hz: b.high_hz * 1.05,
            passband_loss_db: 1.0,
            stopband_attenuation_db: 15.0,
            stub_count: 0,
            stub_termination: StubTermination::Open,
            stub_spacing_m: 0.0,
            through_length_m: 0.05,
            system_z0_ohm: 50.0,
            sweep: SweepConfig::new(1e6, 30e6, 801),
        }
    }

    fn req_notch(f_hz: f64, termination: StubTermination) -> CoaxRequest {
        CoaxRequest {
            family: CoaxFamily::BandStop,
            cable_id: "belden-8267".into(),
            band_id: "custom".into(),
            passband_low_hz: 1e6,
            passband_high_hz: f_hz * 0.98,
            stopband_low_hz: f_hz * 0.98,
            stopband_high_hz: f_hz * 1.02,
            passband_loss_db: 1.0,
            stopband_attenuation_db: 15.0,
            stub_count: 1,
            stub_termination: termination,
            stub_spacing_m: 0.0,
            through_length_m: 0.05,
            system_z0_ohm: 50.0,
            sweep: SweepConfig::new(1e6, 30e6, 801),
        }
    }

    #[test]
    fn quarter_wave_matches_the_k2tr_formula() {
        // 246 * VF / f(MHz) feet = 75 * VF / f(MHz) metres.
        let m = quarter_wave_m(7.1e6, 0.66);
        assert!((m - 6.9718).abs() < 0.01, "{m}");
        assert!((m * FT_PER_M - 22.87).abs() < 0.05);
    }

    #[test]
    fn open_stub_is_a_short_at_a_quarter_wave() {
        let stub = CoaxStub {
            designator: "S1".into(),
            termination: StubTermination::Open,
            length_m: quarter_wave_m(14.1e6, 0.66),
            z0_ohm: 50.0,
            velocity_factor: 0.66,
            loss_db_per_100m_at_10mhz: 0.0,
            note: String::new(),
        };
        let z = stub_impedance(&stub, 14.1e6);
        assert!(z.mag() < 1.0, "|Z| = {}", z.mag());
    }

    #[test]
    fn shorted_stub_is_an_open_at_a_quarter_wave() {
        let stub = CoaxStub {
            designator: "S1".into(),
            termination: StubTermination::Short,
            length_m: quarter_wave_m(14.1e6, 0.66),
            z0_ohm: 50.0,
            velocity_factor: 0.66,
            loss_db_per_100m_at_10mhz: 0.0,
            note: String::new(),
        };
        let z = stub_impedance(&stub, 14.1e6);
        // A quarter-wave short is a high impedance, not an infinite one: the
        // band edge and the sample frequency are not exactly at resonance.
        assert!(z.mag() > 1e4, "|Z| = {}", z.mag());
    }

    #[test]
    fn shorted_stub_is_a_short_at_a_half_wave() {
        let stub = CoaxStub {
            designator: "S1".into(),
            termination: StubTermination::Short,
            length_m: 2.0 * quarter_wave_m(14.1e6, 0.66),
            z0_ohm: 50.0,
            velocity_factor: 0.66,
            loss_db_per_100m_at_10mhz: 0.0,
            note: String::new(),
        };
        let z = stub_impedance(&stub, 14.1e6);
        assert!(z.mag() < 1.0, "|Z| = {}", z.mag());
    }

    #[test]
    fn k2tr_20m_plan_passes_20m_and_notches_40_15_10() {
        let design = design(&req_band_pass("20m", "belden-8267")).unwrap();
        assert_eq!(design.filter.source, "K2TR plan");
        assert_eq!(design.filter.stubs.len(), 2);
        let s = |f: f64| {
            let i = design.sweep.nearest_index(f);
            design.sweep.s21[i].db()
        };
        assert!(s(14.1e6) > -1.0, "20m S21 = {} dB", s(14.1e6));
        assert!(s(7.1e6) < -15.0, "40m S21 = {} dB", s(7.1e6));
        assert!(s(21.2e6) < -15.0, "15m S21 = {} dB", s(21.2e6));
        assert!(s(28.5e6) < -15.0, "10m S21 = {} dB", s(28.5e6));
    }

    #[test]
    fn quarter_wave_open_notch_warns_about_arcing() {
        let design = design(&req_notch(14.1e6, StubTermination::Open)).unwrap();
        assert!(design.stubs[0].quarter_wave_open);
        assert!(
            design.metrics.notch_bandwidth_hz.unwrap_or(0.0) > 0.0,
            "{:?}",
            design.metrics.notch_bandwidth_hz
        );
        assert!(
            design
                .warnings
                .iter()
                .any(|w| w.contains("1/4-wave open") && w.contains("arc")),
            "{:?}",
            design.warnings
        );
    }

    #[test]
    fn multi_stub_notch_builds_every_stub() {
        let mut req = req_notch(14.1e6, StubTermination::Open);
        req.stub_count = 3;
        let design = design(&req).unwrap();
        assert_eq!(design.filter.stubs.len(), 3);
        assert!(design.stubs.iter().all(|s| s.designator.starts_with('S')));
        assert!(
            design.metrics.stopband_min_attenuation_db > 20.0,
            "{:?}",
            design.metrics.stopband_min_attenuation_db
        );
    }

    #[test]
    fn shorted_half_wave_notch_has_no_open_end_warning() {
        let design = design(&req_notch(14.1e6, StubTermination::Short)).unwrap();
        assert!(!design.stubs[0].quarter_wave_open);
        assert!(!design.warnings.iter().any(|w| w.contains("1/4-wave open")));
    }

    #[test]
    fn optimization_finds_a_detuned_stub() {
        let design = design(&req_band_pass("20m", "belden-8267")).unwrap();
        let mut detuned = design.filter.clone();
        detuned.stubs[0].length_m *= 1.03;
        let measured = sweep(&detuned, &SweepConfig::new(1e6, 30e6, 801)).unwrap();
        let report = optimize(&design.filter, &measured, &CoaxOptimizeOptions::default()).unwrap();
        assert!(!report.suggestions.is_empty(), "{:?}", report);
        let s = &report.suggestions[0];
        assert!(s.change_pct > 1.0, "{:?}", s);
        assert!(report.residual < 0.5, "residual = {}", report.residual);
    }

    #[test]
    fn optimization_respects_the_change_bound() {
        let design = design(&req_band_pass("20m", "belden-8267")).unwrap();
        let mut detuned = design.filter.clone();
        detuned.stubs[0].length_m *= 1.25;
        let measured = sweep(&detuned, &SweepConfig::new(1e6, 30e6, 801)).unwrap();
        let report = optimize(&design.filter, &measured, &CoaxOptimizeOptions::default()).unwrap();
        assert!(!report.suggestions.is_empty(), "{:?}", report);
        for s in &report.suggestions {
            assert!(s.change_pct.abs() <= 10.0 + 1e-9, "{:?}", s);
        }
    }

    #[test]
    fn a_matching_measurement_needs_no_trim() {
        let design = design(&req_band_pass("20m", "belden-8267")).unwrap();
        let measured = design.sweep.clone();
        let report = optimize(&design.filter, &measured, &CoaxOptimizeOptions::default()).unwrap();
        assert!(report.suggestions.is_empty(), "{:?}", report.suggestions);
    }

    #[test]
    fn library_has_50_and_75_ohm_cables_with_velocity_factors() {
        let lib = library();
        assert!(lib.cables.iter().any(|c| (c.z0_ohm - 50.0).abs() < 0.1));
        assert!(lib.cables.iter().any(|c| (c.z0_ohm - 75.0).abs() < 0.1));
        for c in &lib.cables {
            assert!(
                c.velocity_factor > 0.5 && c.velocity_factor < 1.0,
                "{}",
                c.model
            );
            assert!(!c.provenance.is_empty());
        }
    }

    #[test]
    fn plans_cover_the_six_hf_bands() {
        let p = plans();
        for band in CLASSIC_BANDS {
            assert!(p.iter().any(|x| x.band_id == band), "{band}");
        }
    }
}
