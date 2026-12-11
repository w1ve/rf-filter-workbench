//! Generate `public/demo.json`, the read-only fixture the browser build shows.
//!
//! Everything in the fixture is computed by the engine here: the design, the
//! realistic-inductor simulation, a mock instrument measurement and the
//! tolerance statistics. Nothing is typed in by hand, so the demo cannot drift
//! away from the engine's behaviour.
//!
//! Run from the workspace root: `cargo run -p rf-devices --example demo_fixture`

use std::error::Error;

use rf_core::analysis;
use rf_core::metrics::FilterMetrics;
use rf_core::network::{ElementKind, Sweep, SweepConfig};
use rf_core::power::{self, PowerConditions};
use rf_core::project::{
    now_unix, CalibrationInfo, DeviceSummary, MeasurementRecord, MeasurementSource,
};
use rf_core::realize::{self, RealizeOptions};
use rf_core::synthesis::{self, Family, Requirements, ResponseType};
use rf_core::tuning;
use rf_devices::mock::{MockDevice, MockSpec};
use rf_devices::NanoVnaDevice;
use serde_json::json;

fn main() -> Result<(), Box<dyn Error>> {
    // A 30 MHz low-pass with 40 dB at 60 MHz: the worked example in the docs.
    let req = Requirements {
        family: Family::LowPass,
        response: ResponseType::ChebyshevI,
        order: None,
        passband_low_hz: 0.0,
        passband_high_hz: 30e6,
        stopband_low_hz: Some(60e6),
        stopband_high_hz: None,
        stopband_attenuation_db: 40.0,
        ripple_db: 0.1,
        rs_ohm: 50.0,
        rl_ohm: 50.0,
    };
    let synth = synthesis::synthesize(&req)?;
    let realized = realize::realize(&synth, &RealizeOptions::default())?;

    let cfg: SweepConfig = synth.sweep;
    let simulation: Sweep = realized.network.sweep(&cfg)?;
    let ideal_sweep: Sweep = synth.network.sweep(&cfg)?;

    // A physically realistic build of the selected values: finite Q, capacitor
    // ESR and a 3 % low inductance, measured by the mock instrument.
    let mut built = realized.network.clone();
    let f_ref = req.cutoff_hz();
    for branch in built.branches.iter_mut() {
        match branch.kind {
            ElementKind::Inductor => {
                if let Some(l) = branch.l_series {
                    branch.r_series = Some(2.0 * std::f64::consts::PI * f_ref * l / 180.0);
                }
            }
            ElementKind::Capacitor => branch.r_series = Some(0.04),
            _ => {}
        }
    }
    let mut mock = MockDevice::from_network(MockSpec::default(), built);
    mock.configure_sweep(cfg.start_hz, cfg.stop_hz, 401)?;
    let acquisition = mock.acquire()?;
    let measured = acquisition.to_sweep(50.0);
    let calibration = mock.calibration_status()?;

    let record = MeasurementRecord {
        id: "demo-measurement".into(),
        label: "30 MHz low-pass, first build".into(),
        taken_unix: now_unix(),
        source: MeasurementSource::Mock,
        device: Some(DeviceSummary {
            model: mock.info().model.clone(),
            firmware: mock.info().firmware.clone(),
            profile: mock.info().profile.clone(),
            serial: mock.info().serial.clone(),
        }),
        reference_ohm: 50.0,
        calibration: CalibrationInfo {
            status: calibration.status.clone(),
            collected: calibration.standards.clone(),
            saved_slot: None,
            note: calibration.detail.clone(),
        },
        sweep: measured.clone(),
        notes: acquisition.notes.join(" "),
    };

    let simulated_metrics = FilterMetrics::evaluate(&simulation, &req)
        .ok_or("the simulation does not contain the passband")?;
    let measured_metrics = FilterMetrics::evaluate(&measured, &req)
        .ok_or("the measurement does not contain the passband")?;

    let tolerance = analysis::monte_carlo(
        &realized.network,
        &cfg,
        &req,
        &analysis::ToleranceSpec::default(),
        200,
        1,
    )?;
    let sensitivity = analysis::sensitivity(&realized.network, &cfg, &req, 0.05)?;
    let power = power::analyze(
        &realized.network,
        &PowerConditions::default(),
        req.passband_high_hz * 0.1,
        req.passband_high_hz,
        &[],
    )?;
    let tuning_report = tuning::suggest(&realized.network, &measured, &req)?;

    let comparison_rows = vec![
        row(
            "Cut-off, lower",
            simulated_metrics.cutoff_low_hz.map(|f| f / 1e6),
            measured_metrics.cutoff_low_hz.map(|f| f / 1e6),
            "MHz",
        ),
        row(
            "Cut-off, upper",
            simulated_metrics.cutoff_high_hz.map(|f| f / 1e6),
            measured_metrics.cutoff_high_hz.map(|f| f / 1e6),
            "MHz",
        ),
        row(
            "Bandwidth",
            simulated_metrics.bandwidth_hz.map(|f| f / 1e6),
            measured_metrics.bandwidth_hz.map(|f| f / 1e6),
            "MHz",
        ),
        row(
            "Insertion loss",
            Some(simulated_metrics.insertion_loss_db),
            Some(measured_metrics.insertion_loss_db),
            "dB",
        ),
        row(
            "Passband ripple",
            Some(simulated_metrics.passband_ripple_db),
            Some(measured_metrics.passband_ripple_db),
            "dB",
        ),
        row(
            "Return loss (worst)",
            Some(simulated_metrics.return_loss_min_db),
            Some(measured_metrics.return_loss_min_db),
            "dB",
        ),
        row(
            "VSWR (worst)",
            Some(simulated_metrics.vswr_max),
            Some(measured_metrics.vswr_max),
            ":1",
        ),
        row(
            "Stopband rejection",
            Some(simulated_metrics.stopband_min_attenuation_db),
            Some(measured_metrics.stopband_min_attenuation_db),
            "dB",
        ),
        row(
            "Group delay",
            simulated_metrics.group_delay_s.map(|g| g * 1e9),
            measured_metrics.group_delay_s.map(|g| g * 1e9),
            "ns",
        ),
    ];

    let mut comparison_warnings = Vec::new();
    if let (Some(model), Some(built)) = (
        simulated_metrics.cutoff_high_hz,
        measured_metrics.cutoff_high_hz,
    ) {
        let shift = 100.0 * (built - model) / model;
        if shift.abs() > 5.0 {
            comparison_warnings.push(format!(
                "The measured cut-off is {shift:+.1} % from the model. Tolerances alone rarely \
                 move a cut-off this far; inspect the measurement setup first."
            ));
        }
    }

    let ports = vec![json!({
        "path": "mock",
        "label": "Mock instrument (no hardware)",
        "known_model": "NanoVNA-H4 (mock)",
        "protocol": "Mock",
        "note": "Synthetic measurements from a circuit model. No hardware is used."
    })];

    let doc = json!({
        "synthesis": synth,
        "realized": realized,
        "ideal_sweep": ideal_sweep,
        "simulation": simulation,
        "measurement": record,
        "analysis": {
            "metrics": simulated_metrics,
            "tolerance": tolerance,
            "sensitivity": sensitivity
        },
        "comparison": {
            "simulated": simulated_metrics,
            "measured": measured_metrics,
            "rows": comparison_rows,
            "warnings": comparison_warnings
        },
        "tuning": tuning_report,
        "power": power,
        "bands": rf_core::bands::presets(),
        "cores": { "schema_version": 1, "cores": [] },
        "inventory": { "schema_version": 1, "items": [] },
        "ports": ports,
        "connection": {
            "info": mock.info(),
            "calibration": calibration,
            "transport": "mock instrument (synthetic)"
        },
        "calibration": calibration,
        "note": "Generated by crates/rf-devices/examples/demo_fixture.rs"
    });

    std::fs::create_dir_all("public")?;
    std::fs::write("public/demo.json", serde_json::to_string_pretty(&doc)?)?;
    println!(
        "wrote public/demo.json: order {}, {} elements, {} measurement points, {} tuning suggestions",
        synth.order,
        realized.network.branches.len(),
        measured.frequencies.len(),
        tuning_report.suggestions.len()
    );
    Ok(())
}

fn row(label: &str, designed: Option<f64>, measured: Option<f64>, unit: &str) -> serde_json::Value {
    let delta = match (designed, measured) {
        (Some(d), Some(m)) if d.abs() > 0.05 => Some(100.0 * (m - d) / d),
        _ => None,
    };
    json!({
        "label": label,
        "designed": designed,
        "measured": measured,
        "unit": unit,
        "delta_pct": delta
    })
}
