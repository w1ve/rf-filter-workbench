//! Power-handling estimates for a built filter.
//!
//! These are **estimates from the schematic model**. They are not a rating and
//! they cannot be verified with a NanoVNA, which is a low-power, small-signal
//! instrument. The module says so in every report it produces.

use serde::{Deserialize, Serialize};

use crate::cx::Cx;
use crate::error::{Error, Result};
use crate::network::{Network, Placement};

/// Operating mode, used to derive a thermal duty cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperatingMode {
    Cw,
    Ssb,
    Fm,
    Digital,
    Am,
    Custom,
}

impl OperatingMode {
    pub fn default_duty_cycle(self) -> f64 {
        match self {
            OperatingMode::Cw | OperatingMode::Fm => 1.0,
            OperatingMode::Ssb => 0.4,
            OperatingMode::Digital => 0.5,
            OperatingMode::Am => 0.5,
            OperatingMode::Custom => 1.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            OperatingMode::Cw => "CW",
            OperatingMode::Ssb => "SSB",
            OperatingMode::Fm => "FM",
            OperatingMode::Digital => "digital",
            OperatingMode::Am => "AM",
            OperatingMode::Custom => "custom",
        }
    }
}

/// What the transmitter does to the filter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PowerConditions {
    /// Forward power in watts at the filter input.
    pub forward_power_w: f64,
    pub mode: OperatingMode,
    /// Thermal duty cycle (0..1). Overrides the mode default when set.
    pub duty_cycle: f64,
    pub ambient_c: f64,
    /// Design margin on voltage and current, in percent.
    pub design_margin_pct: f64,
}

impl Default for PowerConditions {
    fn default() -> Self {
        Self {
            forward_power_w: 100.0,
            mode: OperatingMode::Ssb,
            duty_cycle: OperatingMode::Ssb.default_duty_cycle(),
            ambient_c: 25.0,
            design_margin_pct: 50.0,
        }
    }
}

/// Core data needed to estimate flux density for one inductor.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InductorContext {
    pub designator: String,
    pub turns: f64,
    pub ae_mm2: f64,
    pub b_sat_mt: Option<f64>,
}

/// Worst-case stress in one branch.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BranchStress {
    pub designator: String,
    pub kind: String,
    pub v_peak: f64,
    pub v_rms: f64,
    pub i_peak: f64,
    pub i_rms: f64,
    pub dissipation_w: f64,
    /// Estimated junction/part voltage margin in percent, when a rating exists.
    pub voltage_margin_pct: Option<f64>,
    pub current_margin_pct: Option<f64>,
    pub flux_mt: Option<f64>,
    pub saturation_margin_pct: Option<f64>,
    pub notes: Vec<String>,
}

/// The complete power estimate.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PowerReport {
    pub conditions: PowerConditions,
    pub branches: Vec<BranchStress>,
    pub total_dissipation_w: f64,
    pub source_voltage_peak_v: f64,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
}

fn peak_source_voltage(power_w: f64, rs: f64) -> f64 {
    // Available power: P = Vs_peak^2 / (8 Rs).
    (8.0 * power_w * rs).sqrt()
}

/// Analyse the network at several passband frequencies and keep the worst case.
pub fn analyze(
    net: &Network,
    cond: &PowerConditions,
    f_low_hz: f64,
    f_high_hz: f64,
    cores: &[InductorContext],
) -> Result<PowerReport> {
    if cond.forward_power_w < 0.0 {
        return Err(Error::InvalidSpec(
            "Forward power cannot be negative.".into(),
        ));
    }
    if f_high_hz <= f_low_hz || f_low_hz <= 0.0 {
        return Err(Error::InvalidSpec(
            "Power analysis needs a positive, increasing frequency band.".into(),
        ));
    }
    let vs = peak_source_voltage(cond.forward_power_w, net.rs_ohm);
    let n_freq = 25;
    let mut worst: Vec<Option<BranchStress>> = vec![None; net.branches.len()];
    let duty = cond.duty_cycle.clamp(0.01, 1.0);

    for k in 0..n_freq {
        let t = k as f64 / (n_freq - 1).max(1) as f64;
        let f = f_low_hz * (f_high_hz / f_low_hz).powf(t);
        let zin = net.input_impedance_at(f);
        let denom = Cx::new(net.rs_ohm, 0.0) + zin;
        if denom.mag() < 1e-9 {
            return Err(Error::InvalidSpec(
                "The input impedance is a dead short at this frequency; the power estimate \
                 would be infinite."
                    .into(),
            ));
        }
        let i1 = Cx::new(vs, 0.0) / denom;
        let mut v = i1 * zin;
        let mut i = i1;

        for (idx, b) in net.branches.iter().enumerate() {
            let z = b.impedance_at(f);
            let y = z.recip();
            let (v_br, i_br) = match b.placement {
                Placement::Series => {
                    let v_br = i * z;
                    let i_br = i;
                    v -= v_br;
                    (v_br, i_br)
                }
                Placement::Shunt => {
                    let v_br = v;
                    let i_br = v * y;
                    i -= i_br;
                    (v_br, i_br)
                }
            };
            let p_peak = match b.placement {
                Placement::Series => 0.5 * i_br.mag2() * z.re,
                Placement::Shunt => 0.5 * v_br.mag2() * y.re,
            };
            let stress = BranchStress {
                designator: b.designator.clone(),
                kind: b.kind.label().to_string(),
                v_peak: v_br.mag(),
                v_rms: v_br.mag() / 2f64.sqrt(),
                i_peak: i_br.mag(),
                i_rms: i_br.mag() / 2f64.sqrt(),
                dissipation_w: p_peak * duty,
                voltage_margin_pct: None,
                current_margin_pct: None,
                flux_mt: None,
                saturation_margin_pct: None,
                notes: Vec::new(),
            };
            worst[idx] = Some(match worst[idx].take() {
                None => stress,
                Some(prev) => BranchStress {
                    v_peak: prev.v_peak.max(stress.v_peak),
                    v_rms: prev.v_rms.max(stress.v_rms),
                    i_peak: prev.i_peak.max(stress.i_peak),
                    i_rms: prev.i_rms.max(stress.i_rms),
                    dissipation_w: prev.dissipation_w.max(stress.dissipation_w),
                    ..stress
                },
            });
        }
    }

    let mut branches = Vec::new();
    let mut warnings = Vec::new();
    let mut total = 0.0;
    for (idx, s) in worst.into_iter().enumerate() {
        let Some(mut s) = s else { continue };
        total += s.dissipation_w;
        if let Some(part) = &net.branches[idx].part {
            if let Some(vr) = part.voltage_v {
                let allowed = vr / (1.0 + cond.design_margin_pct / 100.0);
                s.voltage_margin_pct = Some(100.0 * (allowed - s.v_peak) / allowed);
                if s.v_peak > allowed {
                    warnings.push(format!(
                        "{} sees {:.1} V peak; the part is rated {:.0} V and the margin requires \
                         {:.1} V or less. Use a higher-voltage part.",
                        s.designator, s.v_peak, vr, allowed
                    ));
                }
            }
            if let Some(ir) = part.current_a {
                let allowed = ir / (1.0 + cond.design_margin_pct / 100.0);
                s.current_margin_pct = Some(100.0 * (allowed - s.i_rms) / allowed);
                if s.i_rms > allowed {
                    warnings.push(format!(
                        "{} carries {:.2} A RMS; the part is rated {:.2} A with margin {:.2} A.",
                        s.designator, s.i_rms, ir, allowed
                    ));
                }
            }
        }
        // A resonator carries a separate coil part. Check its ratings too;
        // the margin fields above belong to the capacitor.
        if let Some(coil) = &net.branches[idx].inductor_part {
            if let Some(vr) = coil.voltage_v {
                let allowed = vr / (1.0 + cond.design_margin_pct / 100.0);
                if s.v_peak > allowed {
                    warnings.push(format!(
                        "{}: the coil {} is rated {:.0} V but sees {:.1} V peak with the \
                         design margin. Use a higher-voltage part or wind it for the voltage.",
                        s.designator,
                        coil.part_id.as_deref().unwrap_or("coil"),
                        vr,
                        s.v_peak
                    ));
                }
            }
            if let Some(ir) = coil.current_a {
                let allowed = ir / (1.0 + cond.design_margin_pct / 100.0);
                if s.i_rms > allowed {
                    warnings.push(format!(
                        "{}: the coil {} is rated {:.2} A but carries {:.2} A RMS.",
                        s.designator,
                        coil.part_id.as_deref().unwrap_or("coil"),
                        ir,
                        s.i_rms
                    ));
                }
            }
        }
        if let Some(ctx) = cores.iter().find(|c| c.designator == s.designator) {
            if let Some(b_mt) = crate::inductor::flux_density_mt(
                net.branches[idx]
                    .l_series
                    .unwrap_or(0.0)
                    .max(net.branches[idx].l_parallel.unwrap_or(0.0)),
                s.i_peak,
                ctx.turns,
                ctx.ae_mm2,
            ) {
                s.flux_mt = Some(b_mt);
                if let Some(bs) = ctx.b_sat_mt {
                    let allowed = bs * 0.7;
                    s.saturation_margin_pct = Some(100.0 * (allowed - b_mt) / allowed);
                    if b_mt > allowed {
                        warnings.push(format!(
                            "{} reaches {:.0} mT peak; 70 % of the {:.0} mT saturation figure is \
                             {:.0} mT. Use a larger core or fewer turns.",
                            s.designator, b_mt, bs, allowed
                        ));
                    }
                }
            }
        }
        if s.dissipation_w > 0.5 {
            s.notes.push(format!(
                "Dissipates about {:.2} W average. Check the part's thermal rating; no thermal \
                 model is included.",
                s.dissipation_w
            ));
        }
        branches.push(s);
    }

    // Sanity: power delivered to the load must not exceed the input.
    let mut notes = vec![
        "Estimates use the schematic model only: ideal source, no enclosure, no coupling and \
         no thermal model."
            .to_string(),
        format!(
            "Thermal duty cycle {:.0} % for {}; dissipation figures are average, voltages and \
             currents are peak.",
            duty * 100.0,
            cond.mode.label()
        ),
        format!(
            "Ambient {:.0} C is recorded but not used by a thermal model.",
            cond.ambient_c
        ),
    ];
    if cond.forward_power_w > 10.0 {
        warnings.push(
            "Never connect a transmitter to a NanoVNA. Measure small-signal response first, then \
             test at power with a rated dummy load, attenuator or directional coupler."
                .to_string(),
        );
    }
    // A lossless notch has no finite voltage bound, so a wildly large estimate
    // must never be offered as part guidance.
    if total > cond.forward_power_w.max(0.0) * 1.01 {
        warnings.push(format!(
            "The estimate gives {} of dissipation at {:.0} W input, which is more than the \
             input. A lossless notch has no finite voltage bound, so these figures cannot be used \
             to choose parts.",
            crate::units::format_si(total, "W", 3),
            cond.forward_power_w
        ));
    }
    if !warnings.iter().any(|w| w.contains("Not a rating")) {
        notes.push(
            "These figures are engineering estimates, not a certified power rating. Verify with a \
             rated load and instrument before transmitting."
                .to_string(),
        );
    }

    Ok(PowerReport {
        conditions: cond.clone(),
        branches,
        total_dissipation_w: total,
        source_voltage_peak_v: vs,
        warnings,
        notes,
    })
}

/// Resonant voltage rise across a shunt tank, used in warnings.
pub fn tank_voltage_rise(q: f64) -> f64 {
    q.max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::Branch;

    fn lp() -> Network {
        Network::new(
            50.0,
            50.0,
            vec![
                Branch::series_inductor("L1", 0.53e-6),
                Branch::shunt_capacitor("C1", 106e-12),
                Branch::series_inductor("L2", 0.53e-6),
            ],
        )
    }

    #[test]
    fn hundred_watts_into_50_ohm_is_about_200v_peak() {
        let v = peak_source_voltage(100.0, 50.0);
        // sqrt(8*100*50) = 200 V
        assert!((v - 200.0).abs() < 1e-9);
    }

    #[test]
    fn stress_is_reported_for_every_branch() {
        let net = lp();
        let cond = PowerConditions::default();
        let r = analyze(&net, &cond, 1e6, 25e6, &[]).unwrap();
        assert_eq!(r.branches.len(), 3);
        assert!(r.branches.iter().all(|b| b.v_peak >= 0.0));
        assert!(r.branches.iter().any(|b| b.i_peak > 0.0));
        assert!(r.total_dissipation_w >= 0.0);
    }

    #[test]
    fn capacitor_voltage_is_checked_against_rating() {
        let mut net = lp();
        net.branches[1].part = Some({
            let mut p = crate::network::Part::new(
                crate::network::PartKind::Capacitor,
                "100 pF 50 V",
                106e-12,
            );
            p.voltage_v = Some(50.0);
            p
        });
        let cond = PowerConditions {
            forward_power_w: 200.0,
            ..Default::default()
        };
        let r = analyze(&net, &cond, 5e6, 25e6, &[]).unwrap();
        assert!(r.warnings.iter().any(|w| w.contains("rated 50 V")));
    }

    #[test]
    fn flux_density_uses_core_data() {
        let net = lp();
        let cores = vec![InductorContext {
            designator: "L1".into(),
            turns: 12.0,
            ae_mm2: 20.0,
            b_sat_mt: Some(300.0),
        }];
        let r = analyze(&net, &PowerConditions::default(), 1e6, 25e6, &cores).unwrap();
        let l1 = r.branches.iter().find(|b| b.designator == "L1").unwrap();
        assert!(l1.flux_mt.is_some());
    }

    #[test]
    fn high_power_adds_the_instrument_warning() {
        let net = lp();
        let cond = PowerConditions {
            forward_power_w: 100.0,
            ..Default::default()
        };
        let r = analyze(&net, &cond, 1e6, 25e6, &[]).unwrap();
        assert!(r.warnings.iter().any(|w| w.contains("Never connect")));
    }
}
