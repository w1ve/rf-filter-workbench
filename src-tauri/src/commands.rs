//! Typed command boundary between the web UI and the Rust engine.
//!
//! Rules for this file:
//! * every command returns either data or a message the user can act on;
//! * nothing here invents a value: unsupported operations return an error that
//!   says why;
//! * measurements are never labelled "calibrated" unless the instrument said so.

use std::sync::MutexGuard;

use rf_core::analysis::{self, SensitivityEntry, ToleranceResult, ToleranceSpec};
use rf_core::bands::BandPreset;
use rf_core::capacitor::CapacitorPart;
use rf_core::inductor::{self, Core, WindingPlan};
use rf_core::inventory::{CoreLibrary, Inventory, InventoryItem};
use rf_core::metrics::FilterMetrics;
use rf_core::network::{Network, Sweep, SweepConfig};
use rf_core::power::{self, InductorContext, PowerConditions, PowerReport};
use rf_core::project::{
    now_unix, CalibrationInfo, DeviceSummary, MeasurementRecord, MeasurementSource, Project,
};
use rf_core::realize::{self, RealizeOptions, RealizedDesign};
use rf_core::synthesis::{self, Requirements, Synthesis};
use rf_core::tuning::{self, TuningReport};
use rf_devices::transport::{LogLine, LoggingTransport, Transport};
use rf_devices::{
    discovery, Acquisition, CalStandard, CalibrationStatus, DeviceInfo, NanoVnaDevice,
    ProtocolChoice,
};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::state::{LogEntry, SharedAppState};
use crate::storage;

type CmdResult<T> = Result<T, String>;

fn lock<'a>(
    state: &'a State<'_, SharedAppState>,
) -> CmdResult<MutexGuard<'a, crate::state::AppState>> {
    state.0.lock().map_err(|_| {
        "Internal state is locked after a previous error. Restart the application.".into()
    })
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

// ---------------------------------------------------------------------------
// Application information and logs
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct AppInfo {
    pub version: String,
    pub platform: String,
    pub data_dir: String,
    pub engine: String,
    pub device_connected: bool,
}

#[tauri::command(rename_all = "snake_case")]
pub fn app_info(app: tauri::AppHandle, state: State<'_, SharedAppState>) -> CmdResult<AppInfo> {
    let st = lock(&state)?;
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION").into(),
        platform: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        data_dir: storage::data_dir(&app)?.display().to_string(),
        engine: rf_core::VERSION.into(),
        device_connected: st.device.is_some(),
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn app_log(state: State<'_, SharedAppState>) -> CmdResult<Vec<LogEntry>> {
    Ok(lock(&state)?.app_log.clone())
}

#[tauri::command(rename_all = "snake_case")]
pub fn device_log(state: State<'_, SharedAppState>) -> CmdResult<Vec<LogLine>> {
    let st = lock(&state)?;
    Ok(st.device_log.lock().map(|g| g.clone()).unwrap_or_default())
}

// ---------------------------------------------------------------------------
// Design and simulation
// ---------------------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub fn synthesize(state: State<'_, SharedAppState>, req: Requirements) -> CmdResult<Synthesis> {
    let result = synthesis::synthesize(&req).map_err(err)?;
    let mut st = lock(&state)?;
    st.log(
        "info",
        format!(
            "Synthesised {} {} (order {}).",
            result.response_label(),
            req.family.label(),
            result.order
        ),
    );
    Ok(result)
}

#[tauri::command(rename_all = "snake_case")]
pub fn estimated_order(req: Requirements) -> CmdResult<Option<usize>> {
    Ok(synthesis::estimated_order(&req))
}

#[tauri::command(rename_all = "snake_case")]
pub fn realize_design(
    state: State<'_, SharedAppState>,
    synth: Synthesis,
    options: RealizeOptions,
) -> CmdResult<RealizedDesign> {
    let result = realize::realize(&synth, &options).map_err(err)?;
    let mut st = lock(&state)?;
    st.log(
        "info",
        format!(
            "Selected standard values: mirror error {:.1} dB, cutoff shift {}.",
            result.metrics.stopband_min_attenuation_db
                - result.ideal_metrics.stopband_min_attenuation_db,
            result
                .deviations
                .iter()
                .find(|d| d.contains("shift"))
                .cloned()
                .unwrap_or_else(|| "not available".into())
        ),
    );
    Ok(result)
}

#[tauri::command(rename_all = "snake_case")]
pub fn simulate(network: Network, sweep: SweepConfig) -> CmdResult<Sweep> {
    network.sweep(&sweep).map_err(err)
}

#[tauri::command(rename_all = "snake_case")]
pub fn simulate_response(
    state: State<'_, SharedAppState>,
    network: Network,
    req: Requirements,
) -> CmdResult<Sweep> {
    let sweep = req.display_sweep();
    let s = network.sweep(&sweep).map_err(err)?;
    lock(&state)?.log("info", format!("Simulated {} points.", s.points));
    Ok(s)
}

#[tauri::command(rename_all = "snake_case")]
pub fn metrics_for(sweep: Sweep, req: Requirements) -> CmdResult<Option<FilterMetrics>> {
    Ok(FilterMetrics::evaluate(&sweep, &req))
}

#[derive(Serialize)]
pub struct AnalysisBundle {
    pub metrics: FilterMetrics,
    pub tolerance: ToleranceResult,
    pub sensitivity: Vec<SensitivityEntry>,
}

#[tauri::command(rename_all = "snake_case")]
pub fn analyze_design(
    network: Network,
    req: Requirements,
    sweep: SweepConfig,
    runs: usize,
) -> CmdResult<AnalysisBundle> {
    let response = network.sweep(&sweep).map_err(err)?;
    let metrics = FilterMetrics::evaluate(&response, &req)
        .ok_or_else(|| "The analysis sweep does not contain the passband.".to_string())?;
    let tolerance =
        analysis::monte_carlo(&network, &sweep, &req, &ToleranceSpec::default(), runs, 1)
            .map_err(err)?;
    let sensitivity = analysis::sensitivity(&network, &sweep, &req, 0.05).map_err(err)?;
    Ok(AnalysisBundle {
        metrics,
        tolerance,
        sensitivity,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn power_analysis(
    network: Network,
    conditions: PowerConditions,
    f_low_hz: f64,
    f_high_hz: f64,
    cores: Vec<InductorContext>,
) -> CmdResult<PowerReport> {
    power::analyze(&network, &conditions, f_low_hz, f_high_hz, &cores).map_err(err)
}

// ---------------------------------------------------------------------------
// Measurement comparison and tuning
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct CompareRow {
    pub label: String,
    pub designed: Option<f64>,
    pub measured: Option<f64>,
    pub unit: String,
    pub delta_pct: Option<f64>,
}

#[derive(Serialize)]
pub struct Comparison {
    pub simulated: FilterMetrics,
    pub measured: FilterMetrics,
    pub rows: Vec<CompareRow>,
    pub warnings: Vec<String>,
}

fn row(label: &str, designed: Option<f64>, measured: Option<f64>, unit: &str) -> CompareRow {
    // A percentage change is only meaningful away from zero: insertion loss is
    // usually a few tenths of a dB and a relative delta there is nonsense.
    let delta = match (designed, measured) {
        (Some(d), Some(m)) if d.abs() > 0.05 => Some(100.0 * (m - d) / d),
        _ => None,
    };
    CompareRow {
        label: label.to_string(),
        designed,
        measured,
        unit: unit.to_string(),
        delta_pct: delta,
    }
}

#[tauri::command(rename_all = "snake_case")]
pub fn compare(network: Network, measurement: Sweep, req: Requirements) -> CmdResult<Comparison> {
    let sim = network.sweep(&req.display_sweep()).map_err(err)?;
    let simulated = FilterMetrics::evaluate(&sim, &req)
        .ok_or_else(|| "The simulated sweep misses the passband.".to_string())?;
    let measured = FilterMetrics::evaluate(&measurement, &req)
        .ok_or_else(|| "The measurement does not cover the filter passband.".to_string())?;
    let hz = 1.0 / 1e6;
    let rows = vec![
        row(
            "Cut-off, lower",
            simulated.cutoff_low_hz.map(|f| f * hz),
            measured.cutoff_low_hz.map(|f| f * hz),
            "MHz",
        ),
        row(
            "Cut-off, upper",
            simulated.cutoff_high_hz.map(|f| f * hz),
            measured.cutoff_high_hz.map(|f| f * hz),
            "MHz",
        ),
        row(
            "Bandwidth",
            simulated.bandwidth_hz.map(|f| f * hz),
            measured.bandwidth_hz.map(|f| f * hz),
            "MHz",
        ),
        row(
            "Insertion loss",
            Some(simulated.insertion_loss_db),
            Some(measured.insertion_loss_db),
            "dB",
        ),
        row(
            "Passband ripple",
            Some(simulated.passband_ripple_db),
            Some(measured.passband_ripple_db),
            "dB",
        ),
        row(
            "Return loss (worst)",
            Some(simulated.return_loss_min_db),
            Some(measured.return_loss_min_db),
            "dB",
        ),
        row(
            "VSWR (worst)",
            Some(simulated.vswr_max),
            Some(measured.vswr_max),
            ":1",
        ),
        row(
            "Stopband rejection",
            Some(simulated.stopband_min_attenuation_db),
            Some(measured.stopband_min_attenuation_db),
            "dB",
        ),
        row(
            "Group delay",
            simulated.group_delay_s.map(|g| g * 1e9),
            measured.group_delay_s.map(|g| g * 1e9),
            "ns",
        ),
    ];
    let mut warnings = Vec::new();
    if (measured.stopband_min_attenuation_db - simulated.stopband_min_attenuation_db).abs() > 10.0 {
        warnings.push(
            "The measured stopband differs from the model by more than 10 dB. Check the \
             calibration plane and the enclosure before changing components."
                .to_string(),
        );
    }
    if let (Some(a), Some(b)) = (simulated.cutoff_high_hz, measured.cutoff_high_hz) {
        let shift = 100.0 * (b - a) / a;
        if shift.abs() > 5.0 {
            warnings.push(format!(
                "The measured cut-off is {shift:+.1} % from the model. Tolerances alone rarely move \
                 a cut-off this far; inspect the measurement setup first."
            ));
        }
    }
    Ok(Comparison {
        simulated,
        measured,
        rows,
        warnings,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn tune(network: Network, measurement: Sweep, req: Requirements) -> CmdResult<TuningReport> {
    tuning::suggest(&network, &measurement, &req).map_err(err)
}

// ---------------------------------------------------------------------------
// Instruments
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct PortChoice {
    pub path: String,
    pub label: String,
    pub known_model: Option<String>,
    pub protocol: ProtocolChoice,
    pub note: String,
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_ports() -> CmdResult<Vec<PortChoice>> {
    let mut out = vec![PortChoice {
        path: "mock".into(),
        label: "Mock instrument (no hardware)".into(),
        known_model: Some("NanoVNA-H4 (mock)".into()),
        protocol: ProtocolChoice::Mock,
        note: "Synthetic measurements from a circuit model. No hardware is used.".into(),
    }];
    for p in discovery::list_ports() {
        out.push(PortChoice {
            path: p.path,
            label: p.label,
            known_model: p.known_model,
            protocol: p.protocol,
            note: p.note,
        });
    }
    Ok(out)
}

#[derive(Serialize)]
pub struct ConnectionInfo {
    pub info: DeviceInfo,
    pub calibration: CalibrationStatus,
    pub transport: String,
}

#[cfg(feature = "desktop-serial")]
fn open_serial(path: &str) -> CmdResult<Box<dyn Transport>> {
    let t = rf_devices::transport::serial::SerialTransport::open(path, 115_200)
        .map_err(|e| e.to_string())?;
    Ok(Box::new(t))
}

#[cfg(not(feature = "desktop-serial"))]
fn open_serial(_path: &str) -> CmdResult<Box<dyn Transport>> {
    Err(
        "Serial ports are not available in this build. On Android, USB-C OTG support requires \
         the Android build; see docs/android.md."
            .to_string(),
    )
}

#[tauri::command(rename_all = "snake_case")]
pub fn connect(
    state: State<'_, SharedAppState>,
    port: String,
    protocol: ProtocolChoice,
) -> CmdResult<ConnectionInfo> {
    let mut st = lock(&state)?;
    st.disconnect();
    if let Ok(mut log) = st.device_log.lock() {
        log.clear();
    }

    let device: Box<dyn NanoVnaDevice> = if port == "mock" || protocol == ProtocolChoice::Mock {
        Box::new(rf_devices::mock::MockDevice::new(
            rf_devices::mock::MockSpec::default(),
        ))
    } else {
        let transport = open_serial(&port)?;
        let logging: Box<dyn Transport> =
            Box::new(LoggingTransport::new(transport, st.device_log.clone()));
        rf_devices::open(logging, protocol).map_err(err)?
    };

    let info = device.info().clone();
    st.log(
        if info.hardware_verified {
            "info"
        } else {
            "warn"
        },
        format!("Connected to {} via {}.", info.model, protocol.label()),
    );
    let mut device = device;
    let calibration = device
        .calibration_status()
        .unwrap_or_else(|e| CalibrationStatus::not_accessible(e.to_string()));
    let transport = device.describe();
    st.connected_label = Some(transport.clone());
    st.device_info = Some(info.clone());
    st.device = Some(device);
    Ok(ConnectionInfo {
        info,
        calibration,
        transport,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn disconnect(state: State<'_, SharedAppState>) -> CmdResult<()> {
    let mut st = lock(&state)?;
    st.disconnect();
    st.log("info", "Disconnected from the instrument.");
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn device_info(state: State<'_, SharedAppState>) -> CmdResult<Option<ConnectionInfo>> {
    let st = lock(&state)?;
    Ok(st.device_info.as_ref().map(|info| ConnectionInfo {
        info: info.clone(),
        calibration: CalibrationStatus::not_accessible(
            "Refresh the calibration status to read it from the instrument.",
        ),
        transport: st
            .connected_label
            .clone()
            .unwrap_or_else(|| "unknown".into()),
    }))
}

#[tauri::command(rename_all = "snake_case")]
pub fn calibration_status(state: State<'_, SharedAppState>) -> CmdResult<CalibrationStatus> {
    let mut st = lock(&state)?;
    let device = st
        .device
        .as_mut()
        .ok_or_else(|| "Connect an instrument first.".to_string())?;
    let status = device.calibration_status().map_err(err)?;
    st.log("info", format!("Calibration status: {}.", status.status));
    Ok(status)
}

#[tauri::command(rename_all = "snake_case")]
pub fn calibrate(
    state: State<'_, SharedAppState>,
    action: String,
    slot: Option<u32>,
) -> CmdResult<CalibrationStatus> {
    let mut st = lock(&state)?;
    let device = st
        .device
        .as_mut()
        .ok_or_else(|| "Connect an instrument first.".to_string())?;
    let standard = match action.as_str() {
        "open" => Some(CalStandard::Open),
        "short" => Some(CalStandard::Short),
        "load" => Some(CalStandard::Load),
        "thru" => Some(CalStandard::Thru),
        "isolation" => Some(CalStandard::Isolation),
        _ => None,
    };
    if let Some(s) = standard {
        device.collect_standard(s).map_err(err)?;
    } else {
        match action.as_str() {
            "done" => device.finish_calibration().map_err(err)?,
            "save" => device
                .save_calibration(slot.ok_or_else(|| "Choose a calibration slot.".to_string())?)
                .map_err(err)?,
            "recall" => device
                .recall_calibration(slot.ok_or_else(|| "Choose a calibration slot.".to_string())?)
                .map_err(err)?,
            "reset" => device.reset_calibration().map_err(err)?,
            other => {
                return Err(format!(
                    "Unknown calibration action '{other}'. Use open, short, load, thru, isolation, \
                     done, save, recall or reset."
                ))
            }
        }
    }
    let status = device.calibration_status().map_err(err)?;
    st.log(
        "info",
        format!("Calibration action '{action}': {}.", status.status),
    );
    Ok(status)
}

#[tauri::command(rename_all = "snake_case")]
pub fn acquire(
    state: State<'_, SharedAppState>,
    start_hz: f64,
    stop_hz: f64,
    points: usize,
    label: String,
) -> CmdResult<MeasurementRecord> {
    let mut st = lock(&state)?;
    let (device, info, is_mock) = {
        let device = st
            .device
            .as_mut()
            .ok_or_else(|| "Connect an instrument first.".to_string())?;
        let info = device.info().clone();
        let is_mock = info.profile == "mock";
        device
            .configure_sweep(start_hz, stop_hz, points)
            .map_err(err)?;
        (device, info, is_mock)
    };
    let calibration = device
        .calibration_status()
        .unwrap_or_else(|e| CalibrationStatus::not_accessible(e.to_string()));
    let acquisition: Acquisition = device.acquire().map_err(err)?;
    let reference_ohm = 50.0;
    let sweep = acquisition.to_sweep(reference_ohm);
    let mut notes = acquisition.notes.clone();
    notes.push(acquisition.calibration_note.clone());
    let record = MeasurementRecord {
        id: String::new(),
        label: if label.trim().is_empty() {
            "Measurement".into()
        } else {
            label
        },
        taken_unix: now_unix(),
        source: if is_mock {
            MeasurementSource::Mock
        } else {
            MeasurementSource::Device
        },
        device: Some(DeviceSummary {
            model: info.model.clone(),
            firmware: info.firmware.clone(),
            profile: info.profile.clone(),
            serial: info.serial.clone(),
        }),
        reference_ohm,
        calibration: CalibrationInfo {
            status: calibration.status.clone(),
            collected: calibration.standards.clone(),
            saved_slot: None,
            note: calibration.detail.clone(),
        },
        sweep,
        notes: notes.join(" "),
    };
    st.log(
        "info",
        format!(
            "Acquired {} points from {:.3} to {:.3} MHz ({}).",
            record.sweep.len(),
            start_hz / 1e6,
            stop_hz / 1e6,
            calibration.status
        ),
    );
    if !acquisition.calibrated {
        st.log(
            "warn",
            "The instrument does not report an applied calibration. Data is uncalibrated.",
        );
    }
    Ok(record)
}

// ---------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub fn import_touchstone(
    state: State<'_, SharedAppState>,
    text: String,
    filename: String,
    reference_ohm: f64,
) -> CmdResult<MeasurementRecord> {
    let ts = rf_core::touchstone::parse(&text).map_err(err)?;
    ts.validate(10e9).map_err(err)?;
    let mut sweep = rf_core::project::empty_sweep();
    sweep.points = ts.point_count();
    sweep.start_hz = ts.frequencies[0];
    sweep.stop_hz = ts.frequencies[ts.point_count() - 1];
    sweep.frequencies = ts.frequencies.clone();
    sweep.s11 = ts.s11.clone();
    sweep.s21 = ts.s21.clone();
    sweep.s12 = ts.s12.clone();
    sweep.s22 = ts.s22.clone();
    let z0 = reference_ohm.max(1.0);
    sweep.zin = ts
        .s11
        .iter()
        .map(|g| {
            rf_core::cx::Cx::new(z0, 0.0)
                * (rf_core::cx::Cx::ONE + *g)
                * (rf_core::cx::Cx::ONE - *g).recip()
        })
        .collect();
    sweep.zout = vec![rf_core::cx::Cx::ZERO; ts.point_count()];
    sweep.group_delay_s = rf_core::network::group_delay(&sweep.frequencies, &sweep.s21);
    let record = MeasurementRecord {
        id: String::new(),
        label: filename.clone(),
        taken_unix: now_unix(),
        source: MeasurementSource::Imported,
        device: None,
        reference_ohm: ts.reference_ohm,
        calibration: CalibrationInfo {
            status: "unknown".into(),
            collected: Vec::new(),
            saved_slot: None,
            note: "Imported data: RF Workbench cannot know the calibration of this file.".into(),
        },
        sweep,
        notes: format!(
            "Imported from {filename} ({} port{}, R = {} ohm).",
            ts.ports,
            if ts.ports == 1 { "" } else { "s" },
            ts.reference_ohm
        ),
    };
    let mut st = lock(&state)?;
    st.log(
        "info",
        format!("Imported {filename} ({} points).", record.sweep.len()),
    );
    Ok(record)
}

#[tauri::command(rename_all = "snake_case")]
pub fn export_touchstone(record: MeasurementRecord, path: String) -> CmdResult<String> {
    let s = &record.sweep;
    let text = rf_core::touchstone::write_s2p(
        &s.frequencies,
        &s.s11,
        &s.s21,
        &s.s12,
        &s.s22,
        record.reference_ohm,
        &format!(
            "RF Workbench measurement: {}\nCalibration: {}\nTaken: {}",
            record.label, record.calibration.status, record.taken_unix
        ),
    )
    .map_err(err)?;
    storage::write_text(&path, &text)
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_project(project: Project, path: String) -> CmdResult<String> {
    let text = project.to_json().map_err(err)?;
    storage::write_text(&path, &text)
}

#[tauri::command(rename_all = "snake_case")]
pub fn load_project(path: String) -> CmdResult<Project> {
    let text = storage::read_text(&path)?;
    Project::from_json(&text).map_err(err)
}

#[tauri::command(rename_all = "snake_case")]
pub fn write_export(path: String, content: String) -> CmdResult<String> {
    storage::write_text(&path, &content)
}

#[tauri::command(rename_all = "snake_case")]
pub fn read_import(path: String) -> CmdResult<String> {
    storage::read_text(&path)
}

// ---------------------------------------------------------------------------
// Libraries
// ---------------------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub fn list_cores(state: State<'_, SharedAppState>) -> CmdResult<CoreLibrary> {
    Ok(lock(&state)?.cores.clone())
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_core(
    app: tauri::AppHandle,
    state: State<'_, SharedAppState>,
    core: Core,
) -> CmdResult<CoreLibrary> {
    let mut st = lock(&state)?;
    if core.id.trim().is_empty() {
        return Err("A core needs an id (short name, e.g. T37-2).".into());
    }
    st.cores.upsert(core);
    storage::save_json(&storage::data_dir(&app)?.join("cores.json"), &st.cores)?;
    Ok(st.cores.clone())
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_core(
    app: tauri::AppHandle,
    state: State<'_, SharedAppState>,
    id: String,
) -> CmdResult<CoreLibrary> {
    let mut st = lock(&state)?;
    st.cores.cores.retain(|c| c.id != id);
    storage::save_json(&storage::data_dir(&app)?.join("cores.json"), &st.cores)?;
    Ok(st.cores.clone())
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_inventory(state: State<'_, SharedAppState>) -> CmdResult<Inventory> {
    Ok(lock(&state)?.inventory.clone())
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_inventory_item(
    app: tauri::AppHandle,
    state: State<'_, SharedAppState>,
    item: InventoryItem,
) -> CmdResult<Inventory> {
    let mut st = lock(&state)?;
    if item.id.trim().is_empty() {
        return Err("An inventory item needs an id.".into());
    }
    match st.inventory.items.iter_mut().find(|i| i.id == item.id) {
        Some(existing) => *existing = item,
        None => st.inventory.items.push(item),
    }
    storage::save_json(
        &storage::data_dir(&app)?.join("inventory.json"),
        &st.inventory,
    )?;
    Ok(st.inventory.clone())
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_inventory_item(
    app: tauri::AppHandle,
    state: State<'_, SharedAppState>,
    id: String,
) -> CmdResult<Inventory> {
    let mut st = lock(&state)?;
    st.inventory.items.retain(|i| i.id != id);
    storage::save_json(
        &storage::data_dir(&app)?.join("inventory.json"),
        &st.inventory,
    )?;
    Ok(st.inventory.clone())
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_capacitors(state: State<'_, SharedAppState>) -> CmdResult<Vec<CapacitorPart>> {
    let st = lock(&state)?;
    Ok(st
        .inventory
        .items
        .iter()
        .filter(|i| i.kind == rf_core::inventory::InventoryKind::Capacitor)
        .filter_map(|i| {
            i.value.map(|v| {
                let mut c = CapacitorPart::new(
                    i.id.clone(),
                    v,
                    i.technology
                        .unwrap_or(rf_core::capacitor::CapTechnology::Unknown),
                );
                c.label = i.label.clone();
                c.tolerance_pct = i.tolerance_pct.unwrap_or(5.0);
                c.voltage_v = i.voltage_v;
                c.provenance = i.provenance;
                c
            })
        })
        .collect())
}

#[tauri::command(rename_all = "snake_case")]
pub fn design_inductor(
    state: State<'_, SharedAppState>,
    core_id: String,
    target_h: f64,
    f_hz: f64,
    wire_mm: Option<f64>,
) -> CmdResult<WindingPlan> {
    let st = lock(&state)?;
    let core = st
        .cores
        .find(&core_id)
        .ok_or_else(|| format!("No core with id '{core_id}' is in the library."))?;
    inductor::design_toroid(core, target_h, f_hz, wire_mm).map_err(err)
}

#[tauri::command(rename_all = "snake_case")]
pub fn design_air_core(
    diameter_mm: f64,
    length_mm: f64,
    target_h: f64,
    f_hz: f64,
    wire_mm: f64,
) -> CmdResult<WindingPlan> {
    inductor::design_air_core(
        inductor::AirCore {
            diameter_mm,
            length_mm,
            wire_diameter_mm: wire_mm,
        },
        target_h,
        f_hz,
        None,
    )
    .map_err(err)
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_bands() -> Vec<BandPreset> {
    rf_core::bands::presets()
}

/// Load user libraries from disk into the running state.
#[tauri::command(rename_all = "snake_case")]
pub fn load_libraries(app: tauri::AppHandle, state: State<'_, SharedAppState>) -> CmdResult<()> {
    let dir = storage::data_dir(&app)?;
    let mut st = lock(&state)?;
    st.cores = storage::load_json(&dir.join("cores.json"));
    st.inventory = storage::load_json(&dir.join("inventory.json"));
    Ok(())
}

/// Round-trip a Touchstone file through the parser for the diagnostics view.
#[derive(Serialize, Deserialize)]
pub struct TouchstoneSummary {
    pub ports: usize,
    pub points: usize,
    pub reference_ohm: f64,
    pub start_hz: f64,
    pub stop_hz: f64,
}

#[tauri::command(rename_all = "snake_case")]
pub fn touchstone_summary(text: String) -> CmdResult<TouchstoneSummary> {
    let ts = rf_core::touchstone::parse(&text).map_err(err)?;
    if ts.frequencies.is_empty() {
        return Err("The file has no data.".into());
    }
    Ok(TouchstoneSummary {
        ports: ts.ports,
        points: ts.point_count(),
        reference_ohm: ts.reference_ohm,
        start_hz: ts.frequencies[0],
        stop_hz: ts.frequencies[ts.point_count() - 1],
    })
}
