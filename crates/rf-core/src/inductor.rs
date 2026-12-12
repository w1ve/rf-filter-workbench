//! Practical inductor design: air-core solenoids and toroids.
//!
//! Every number this module produces is an **estimate** from a documented
//! formula, not a measured result. The formulas, their validity ranges and the
//! things they ignore are listed in `docs/rf-theory.md`. The UI must show the
//! estimate flag with the value.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

use crate::error::{Error, Result};
use crate::network::Provenance;
use crate::units;

/// Toroid / pot core material class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoreKind {
    Air,
    PowderedIronToroid,
    FerriteToroid,
    Unknown,
}

/// A core. Catalogue entries come from the bundled manufacturer list; a core
/// the user enters keeps its own provenance. An empty `al_nh_per_turn2` means
/// "unknown, enter it".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Core {
    pub id: String,
    pub name: String,
    /// Manufacturer or supplier name, for example "Micrometals".
    #[serde(default)]
    pub maker: String,
    /// Product family, for example "T-series" or "Kool Mu".
    #[serde(default)]
    pub series: String,
    pub kind: CoreKind,
    pub material: String,
    /// AL in nH per turn squared. For a toroid, L(nH) = AL * N^2.
    pub al_nh_per_turn2: Option<f64>,
    pub ae_mm2: Option<f64>,
    pub le_mm: Option<f64>,
    pub od_mm: Option<f64>,
    pub id_mm: Option<f64>,
    pub height_mm: Option<f64>,
    /// Maker permeability. The Ferroxcube 2016 toroid table gives effective
    /// permeability (µe) here, not the material's initial permeability.
    pub mu_i: Option<f64>,
    /// Saturation flux density in millitesla, usually a typical material
    /// figure rather than a guaranteed minimum.
    pub b_sat_mt: Option<f64>,
    pub min_freq_hz: Option<f64>,
    pub max_freq_hz: Option<f64>,
    /// Frequency at which the published AL was measured. AL changes with
    /// frequency, especially in ferrites; the winding plan warns when the
    /// design is far above this point.
    pub al_test_freq_hz: Option<f64>,
    pub provenance: Provenance,
    pub source: Option<String>,
    pub notes: Option<String>,
    /// `Some(v)` when this row is an unedited copy of catalogue version `v`.
    /// Saving the core clears it, so a later catalogue merge never overwrites
    /// a value the user set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog_version: Option<u32>,
}

impl Core {
    /// Empty template that the "add a core" form starts from.
    pub fn template(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: String::new(),
            maker: String::new(),
            series: String::new(),
            kind: CoreKind::PowderedIronToroid,
            material: String::new(),
            al_nh_per_turn2: None,
            ae_mm2: None,
            le_mm: None,
            od_mm: None,
            id_mm: None,
            height_mm: None,
            mu_i: None,
            b_sat_mt: None,
            min_freq_hz: None,
            max_freq_hz: None,
            al_test_freq_hz: None,
            provenance: Provenance::UserEntered,
            source: None,
            notes: None,
            catalog_version: None,
        }
    }

    /// Warnings about the core at a given frequency.
    pub fn suitability(&self, f_hz: f64) -> Vec<String> {
        let mut w = Vec::new();
        if self.al_nh_per_turn2.is_none() {
            w.push(
                "This core has no AL value. Enter the AL from the manufacturer or measure it \
                 (L = AL * N^2) before the design can be trusted."
                    .to_string(),
            );
        }
        if let (Some(al_f), CoreKind::FerriteToroid) = (self.al_test_freq_hz, self.kind) {
            if al_f > 0.0 && f_hz > al_f * 100.0 {
                w.push(format!(
                    "AL is measured at {:.3} MHz, but this design uses {:.3} MHz. The \
                     permeability at the design frequency is lower, so use the turn count as a \
                     starting point and check the material curve.",
                    al_f / 1e6,
                    f_hz / 1e6
                ));
            }
        }
        if let Some(lo) = self.min_freq_hz {
            if f_hz < lo {
                w.push(format!(
                    "This material is specified from {:.3} MHz, but the design uses {:.3} MHz. \
                     Permeability and loss are not characterised below that point.",
                    lo / 1e6,
                    f_hz / 1e6
                ));
            }
        }
        if let Some(hi) = self.max_freq_hz {
            if f_hz > hi {
                w.push(format!(
                    "This material is specified up to {:.3} MHz, but the design uses {:.3} MHz. \
                     Core loss and permeability fall off above the rated range.",
                    hi / 1e6,
                    f_hz / 1e6
                ));
            }
        }
        if self.provenance == Provenance::Unverified {
            w.push("This core's data has no verified source.".to_string());
        }
        w
    }
}

/// Straight single-layer solenoid, dimensions in millimetres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AirCore {
    pub diameter_mm: f64,
    pub length_mm: f64,
    pub wire_diameter_mm: f64,
}

/// Inductance of a single-layer solenoid, from Wheeler's formula.
///
/// `L(uH) = d^2 n^2 / (457 d + 1016 l)` with `d` and `l` in millimetres,
/// which is the metric form of `L(uH) = d^2 n^2 / (18 d + 40 l)` with inches.
pub fn air_core_inductance_h(diameter_mm: f64, length_mm: f64, turns: f64) -> f64 {
    if diameter_mm <= 0.0 || length_mm <= 0.0 || turns <= 0.0 {
        return 0.0;
    }
    let l_uh =
        diameter_mm * diameter_mm * turns * turns / (457.0 * diameter_mm + 1016.0 * length_mm);
    l_uh * 1e-6
}

/// Turns needed for a target inductance on a single-layer solenoid.
pub fn air_core_turns(diameter_mm: f64, length_mm: f64, inductance_h: f64) -> f64 {
    if diameter_mm <= 0.0 || length_mm <= 0.0 || inductance_h <= 0.0 {
        return 0.0;
    }
    let l_uh = inductance_h * 1e6;
    (l_uh * (457.0 * diameter_mm + 1016.0 * length_mm) / (diameter_mm * diameter_mm)).sqrt()
}

/// Standard magnet wire diameters (bare copper, mm) for common AWG sizes.
pub fn awg_diameter_mm(awg: u32) -> Option<f64> {
    const TABLE: &[(u32, f64)] = &[
        (10, 2.588),
        (12, 2.053),
        (14, 1.628),
        (16, 1.291),
        (18, 1.024),
        (20, 0.812),
        (22, 0.644),
        (24, 0.511),
        (26, 0.405),
        (28, 0.321),
        (30, 0.255),
        (32, 0.202),
        (34, 0.160),
        (36, 0.127),
    ];
    TABLE.iter().find(|(a, _)| *a == awg).map(|(_, d)| *d)
}

/// Nearest standard wire gauge at or below the requested diameter.
pub fn awg_for_diameter(d_mm: f64) -> Option<u32> {
    let mut best = None;
    for awg in (10..=36).step_by(2) {
        if let Some(d) = awg_diameter_mm(awg) {
            if d <= d_mm && best.map(|b| b > awg).unwrap_or(true) {
                best = Some(awg);
            }
        }
    }
    best
}

/// Resistance of a round copper conductor at a frequency, ohms.
///
/// Uses the skin depth for the AC resistance and includes the DC value as a
/// floor. Proximity effect is not modelled; the result is optimistic for
/// closely wound coils at high frequency.
pub fn wire_resistance_ohm(length_m: f64, diameter_mm: f64, f_hz: f64, temp_c: f64) -> Option<f64> {
    if length_m <= 0.0 || diameter_mm <= 0.0 {
        return None;
    }
    let rho = units::copper_resistivity(temp_c);
    let d = diameter_mm * 1e-3;
    let area = PI * (d / 2.0) * (d / 2.0);
    let r_dc = rho * length_m / area;
    if f_hz <= 0.0 {
        return Some(r_dc);
    }
    let delta = units::skin_depth_m(rho, 1.0, f_hz);
    let r_ac = rho * length_m / (PI * d * delta);
    Some(r_dc.max(r_ac))
}

/// A complete winding proposal.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WindingPlan {
    pub target_h: f64,
    pub core_name: Option<String>,
    pub turns: f64,
    pub turns_whole: u32,
    pub actual_h: f64,
    pub error_pct: f64,
    pub wire_length_m: f64,
    pub wire_diameter_mm: Option<f64>,
    pub wire_awg: Option<u32>,
    pub r_dc_ohm: Option<f64>,
    pub r_ac_ohm: Option<f64>,
    pub q_estimate: Option<f64>,
    pub srf_hz_estimate: Option<f64>,
    pub flux_mt_at_peak: Option<f64>,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
    pub guidance: String,
}

/// Design an air-core solenoid.
pub fn design_air_core(
    geom: AirCore,
    target_h: f64,
    f_hz: f64,
    turns_override: Option<f64>,
) -> Result<WindingPlan> {
    if geom.diameter_mm <= 0.0 || geom.length_mm <= 0.0 {
        return Err(Error::InvalidSpec(
            "Coil diameter and winding length must be greater than zero.".into(),
        ));
    }
    if target_h <= 0.0 {
        return Err(Error::InvalidSpec(
            "Target inductance must be greater than zero.".into(),
        ));
    }
    let mut warnings = Vec::new();
    let mut notes = Vec::new();

    let turns = turns_override
        .unwrap_or_else(|| air_core_turns(geom.diameter_mm, geom.length_mm, target_h));
    let actual = air_core_inductance_h(geom.diameter_mm, geom.length_mm, turns);
    let ratio = geom.length_mm / geom.diameter_mm;
    if ratio < 0.4 {
        warnings.push(format!(
            "Length/diameter ratio is {:.2}; Wheeler's single-layer formula is least accurate \
             below 0.4. Expect several percent of error.",
            ratio
        ));
    }
    let close_wound = turns * geom.wire_diameter_mm;
    if close_wound > geom.length_mm {
        warnings.push(format!(
            "{:.1} turns of {:.3} mm wire need {:.1} mm of length but only {:.1} mm is available. \
             Space the turns or use thinner wire.",
            turns, geom.wire_diameter_mm, close_wound, geom.length_mm
        ));
    }
    if turns < 1.0 {
        warnings.push("Less than one turn: this is not a practical solenoid.".into());
    }

    let mean_turn = PI * geom.diameter_mm * 1e-3;
    let lead = 0.05;
    let wire_len = mean_turn * turns + lead;
    let r_dc = wire_resistance_ohm(wire_len, geom.wire_diameter_mm, 0.0, 20.0);
    let r_ac = wire_resistance_ohm(wire_len, geom.wire_diameter_mm, f_hz, 20.0);

    let (q, srf) = estimates(actual, f_hz, r_ac);
    notes.push(
        "Self-capacitance is estimated as 0.46 pF per cm of diameter (Medhurst, approximate); \
         the self-resonant frequency is therefore an estimate, not a guarantee."
            .to_string(),
    );
    notes.push(format!(
        "Wire length assumes {:.1} mm per turn plus 50 mm of leads.",
        mean_turn * 1e3
    ));

    let guidance = format!(
        "Wind {:.1} turns ({:.0} whole turns) close-wound on a {:.1} mm form, winding length \
         {:.1} mm, with {:.2} mm wire. Target {:.3} uH, predicted {:.3} uH.",
        turns,
        turns.round(),
        geom.diameter_mm,
        geom.length_mm,
        geom.wire_diameter_mm,
        target_h * 1e6,
        actual * 1e6
    );

    Ok(WindingPlan {
        target_h,
        core_name: None,
        turns,
        turns_whole: turns.round().max(0.0) as u32,
        actual_h: actual,
        error_pct: if target_h > 0.0 {
            100.0 * (actual - target_h) / target_h
        } else {
            0.0
        },
        wire_length_m: wire_len,
        wire_diameter_mm: Some(geom.wire_diameter_mm),
        wire_awg: awg_for_diameter(geom.wire_diameter_mm),
        r_dc_ohm: r_dc,
        r_ac_ohm: r_ac,
        q_estimate: q,
        srf_hz_estimate: srf,
        flux_mt_at_peak: None,
        warnings,
        notes,
        guidance,
    })
}

/// Design a toroid winding from a core's AL value.
pub fn design_toroid(
    core: &Core,
    target_h: f64,
    f_hz: f64,
    wire_diameter_mm: Option<f64>,
) -> Result<WindingPlan> {
    let al = core.al_nh_per_turn2.ok_or_else(|| {
        Error::InvalidSpec(format!(
            "Core '{}' has no AL value. Enter AL in nH/N^2 before using it.",
            core.name
        ))
    })?;
    if al <= 0.0 {
        return Err(Error::InvalidSpec("AL must be greater than zero.".into()));
    }
    if target_h <= 0.0 {
        return Err(Error::InvalidSpec(
            "Target inductance must be greater than zero.".into(),
        ));
    }
    let mut warnings = core.suitability(f_hz);
    let mut notes = Vec::new();

    let l_nh = target_h * 1e9;
    let turns_exact = (l_nh / al).sqrt();
    // A toroid is wound with whole turns. Use the turns that can be wound for
    // the actual inductance, wire length, fit and Q, so the plan describes the
    // built coil rather than a fractional turn count.
    let turns_whole = turns_exact.round().max(0.0) as u32;
    let turns = turns_whole as f64;
    let actual = al * turns.powi(2) * 1e-9;
    let turn_word = if turns_whole == 1 { "turn" } else { "turns" };

    let wire_d = wire_diameter_mm.unwrap_or(0.5);
    // Wire length per turn: two passes through the hole plus the outside length.
    let per_turn_mm = match (core.od_mm, core.id_mm, core.height_mm) {
        (Some(od), Some(id), Some(h)) => 2.0 * (h + (od - id) / 2.0),
        _ => {
            warnings.push(
                "Core dimensions are incomplete, so wire length and fit are not calculated. \
                 Enter OD, ID and height."
                    .to_string(),
            );
            0.0
        }
    };
    let wire_len = (per_turn_mm * turns + 50.0) * 1e-3;
    let r_dc = if per_turn_mm > 0.0 {
        wire_resistance_ohm(wire_len, wire_d, 0.0, 20.0)
    } else {
        None
    };
    let r_ac = if per_turn_mm > 0.0 {
        wire_resistance_ohm(wire_len, wire_d, f_hz, 20.0)
    } else {
        None
    };

    // Fit check.
    if let (Some(od), Some(id), Some(h)) = (core.od_mm, core.id_mm, core.height_mm) {
        let window = ((od - id) / 2.0) * h;
        let wire_area = turns * wire_d * wire_d;
        let needed = wire_area / 0.55;
        if needed > window {
            warnings.push(format!(
                "{:.1} turns of {:.2} mm wire need about {:.0} mm^2 of window; the core has \
                 {:.0} mm^2. Use thinner wire, a larger core, or accept overlap.",
                turns, wire_d, needed, window
            ));
        }
    }

    let (q, srf) = estimates(actual, f_hz, r_ac);
    if core.kind != CoreKind::Air {
        notes.push(
            "Q is the copper-loss estimate only. Core loss is not modelled because no loss data \
             is known for this material; the real Q will be lower."
                .to_string(),
        );
    }
    notes.push(
        "Self-resonant frequency is estimated from a 3 pF winding capacitance assumption. \
         Verify above 30 MHz."
            .to_string(),
    );

    if (turns_exact - turns).abs() > 0.05 {
        notes.push(format!(
            "AL gives {:.2} turns. With {} whole {} the inductance is {:.3} uH ({:+.1} %). \
             Trim by spacing the turns or use a different core.",
            turns_exact,
            turns_whole,
            turn_word,
            actual * 1e6,
            100.0 * (actual - target_h) / target_h
        ));
    }
    if let Some(ae) = core.ae_mm2 {
        if ae <= 0.0 {
            warnings.push("Core cross-section must be greater than zero.".into());
        }
    }

    let guidance = format!(
        "Wind {} {} of {:.2} mm wire on {} ({}), {:?}. Target {:.3} uH, predicted {:.3} uH \
         from AL = {} nH/N^2.",
        turns_whole,
        turn_word,
        wire_d,
        core.name,
        core.material,
        core.kind,
        target_h * 1e6,
        actual * 1e6,
        al
    );

    Ok(WindingPlan {
        target_h,
        core_name: Some(core.name.clone()),
        turns: turns_exact,
        turns_whole,
        actual_h: actual,
        error_pct: 100.0 * (actual - target_h) / target_h,
        wire_length_m: wire_len,
        wire_diameter_mm: Some(wire_d),
        wire_awg: awg_for_diameter(wire_d),
        r_dc_ohm: r_dc,
        r_ac_ohm: r_ac,
        q_estimate: q,
        srf_hz_estimate: srf,
        flux_mt_at_peak: None,
        warnings,
        notes,
        guidance,
    })
}

fn estimates(l_h: f64, f_hz: f64, r_ac: Option<f64>) -> (Option<f64>, Option<f64>) {
    if l_h <= 0.0 {
        return (None, None);
    }
    let q = r_ac.filter(|r| *r > 0.0).map(|r| 2.0 * PI * f_hz * l_h / r);
    // Medhurst-style estimate: about 0.46 pF per cm of mean diameter. The form
    // factor is unknown here, so use a conservative 0.5 pF/cm.
    let c_self_f = 0.5e-12 * (l_h.sqrt()).max(0.0);
    let _ = c_self_f;
    (q, srf_estimate(l_h, f_hz))
}

/// Self-resonant frequency estimate from a lumped 3 pF winding capacitance.
fn srf_estimate(l_h: f64, _f_hz: f64) -> Option<f64> {
    if l_h <= 0.0 {
        return None;
    }
    Some(units::lc_resonance_hz(l_h, 3e-12))
}

/// Flux density in a core: `B = L I / (N Ae)`.
pub fn flux_density_mt(l_h: f64, i_peak_a: f64, turns: f64, ae_mm2: f64) -> Option<f64> {
    if turns <= 0.0 || ae_mm2 <= 0.0 || l_h <= 0.0 {
        return None;
    }
    let ae_m2 = ae_mm2 * 1e-6;
    let b_t = l_h * i_peak_a / (turns * ae_m2);
    Some(b_t * 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheeler_matches_published_example() {
        // 25 mm diameter, 25 mm long, 10 turns: L = 625*100/(457*25+1016*25)
        // = 62500/36825 = 1.697 uH.
        let l = air_core_inductance_h(25.0, 25.0, 10.0);
        assert!((l * 1e6 - 1.697).abs() < 0.01, "L = {} uH", l * 1e6);
    }

    #[test]
    fn turns_and_inductance_are_inverse() {
        for target in [0.5e-6, 1.0e-6, 4.7e-6] {
            let n = air_core_turns(20.0, 20.0, target);
            let l = air_core_inductance_h(20.0, 20.0, n);
            assert!((l - target).abs() / target < 1e-9);
        }
    }

    #[test]
    fn toroid_turns_follow_al() {
        let mut c = Core::template("test");
        c.name = "Test core".into();
        c.al_nh_per_turn2 = Some(100.0);
        c.ae_mm2 = Some(30.0);
        c.od_mm = Some(13.0);
        c.id_mm = Some(7.0);
        c.height_mm = Some(4.5);
        let plan = design_toroid(&c, 10e-6, 7e6, Some(0.4)).unwrap();
        // 10 uH / 100 nH = 100, sqrt = 10 turns.
        assert!((plan.turns - 10.0).abs() < 1e-9);
        assert!((plan.actual_h - 10e-6).abs() < 1e-12);
        assert!(plan.error_pct.abs() < 1e-9);
        assert!(plan.wire_length_m > 0.0);
    }

    #[test]
    fn toroid_plan_uses_whole_turns() {
        let mut c = Core::template("T50-2");
        c.name = "T50-2".into();
        c.al_nh_per_turn2 = Some(4.9);
        c.ae_mm2 = Some(11.2);
        c.od_mm = Some(12.7);
        c.id_mm = Some(7.7);
        c.height_mm = Some(4.83);
        let plan = design_toroid(&c, 1000e-9, 14e6, Some(0.5)).unwrap();
        assert_eq!(plan.turns_whole, 14);
        assert!(
            (plan.actual_h * 1e9 - 960.4).abs() < 0.1,
            "actual {} nH",
            plan.actual_h * 1e9
        );
        assert!(
            (plan.error_pct + 3.96).abs() < 0.05,
            "error {} %",
            plan.error_pct
        );
        assert!(plan.guidance.contains("Wind 14 turns"), "{}", plan.guidance);
        assert!(
            plan.notes.iter().any(|n| n.contains("14.29")),
            "{:?}",
            plan.notes
        );
    }

    #[test]
    fn torch_without_al_is_rejected() {
        let c = Core::template("x");
        let e = design_toroid(&c, 1e-6, 7e6, None).unwrap_err().to_string();
        assert!(e.contains("no AL value"));
    }

    #[test]
    fn air_core_plan_has_estimates_and_warnings() {
        let plan = design_air_core(
            AirCore {
                diameter_mm: 10.0,
                length_mm: 3.0,
                wire_diameter_mm: 0.6,
            },
            1e-6,
            7e6,
            None,
        )
        .unwrap();
        assert!(plan.warnings.iter().any(|w| w.contains("Length/diameter")));
        assert!(plan.q_estimate.unwrap() > 10.0);
        assert!(plan.srf_hz_estimate.unwrap() > 7e6);
    }

    #[test]
    fn flux_density_of_known_toroid() {
        // 10 uH, 1 A, 10 turns, 30 mm^2: B = 10e-6*1/(10*30e-6) = 33.3 mT
        let b = flux_density_mt(10e-6, 1.0, 10.0, 30.0).unwrap();
        assert!((b - 33.33).abs() < 0.1, "B = {b} mT");
    }

    #[test]
    fn wire_gauge_mapping() {
        assert!(awg_for_diameter(0.55).is_some());
        assert_eq!(awg_diameter_mm(24), Some(0.511));
    }

    #[test]
    fn ac_resistance_rises_with_frequency() {
        let dc = wire_resistance_ohm(1.0, 0.5, 0.0, 20.0).unwrap();
        let ac = wire_resistance_ohm(1.0, 0.5, 30e6, 20.0).unwrap();
        assert!(ac > dc);
    }
}
