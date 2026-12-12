// Simulation, instrument, tuning, report and diagnostic views.

import { call } from "./api";
import { ResponseChart } from "./chart";
import { analyseStress, simulateDesign } from "./design-action";
import type { Trace } from "./chart";
import { cap, cxPhase, dateOf, db, esc, familyLabel, ind, mag, mhz, num, onGrid, pct, responseLabel } from "./format";
import { pickOpenFile, pickSaveFile } from "./files";
import { writeS2p } from "./touchstone";
import { errorText, refresh, setToast, store, addRevision } from "./store";
import type {
  AnalysisBundle,
  CalibrationStatus,
  Comparison,
  ConnectionInfo,
  MeasurementRecord,
  PortChoice,
  Requirements,
  Sweep,
  TuningReport,
} from "./types";
import {
  banner,
  field,
  fromHz,
  kv,
  metricCards,
  notesBlock,
  opts,
  qs,
  qsa,
  statsRow,
  table,
  toHz,
} from "./ui";

function el<T extends HTMLElement = HTMLElement>(selector: string): T | null {
  return document.querySelector<T>(selector);
}

let charts: ResponseChart[] = [];

export function disposeCharts(): void {
  for (const c of charts) c.destroy();
  charts = [];
}

function s21Db(sweep: Sweep): number[] {
  return sweep.s21.map((c) => {
    const m = mag(c);
    return m <= 0 ? -160 : 20 * Math.log10(m);
  });
}

function s11Db(sweep: Sweep): number[] {
  return sweep.s11.map((c) => {
    const m = mag(c);
    return m <= 0 ? -160 : 20 * Math.log10(m);
  });
}

/** Model |S21| in dB, interpolated onto another frequency grid (NaN outside). */
function resample(model: Sweep, targets: number[]): number[] {
  return onGrid(model.frequencies, s21Db(model), targets);
}

/** True when the measurement covers the whole stopband the requirement names. */
function stopbandCovered(req: Requirements, sweep: Sweep): boolean {
  switch (req.family) {
    case "LowPass":
      return req.stopband_low_hz === null || sweep.stop_hz >= req.stopband_low_hz;
    case "HighPass":
      return req.stopband_high_hz === null || sweep.start_hz <= req.stopband_high_hz;
    default: {
      const lo = req.stopband_low_hz;
      const hi = req.stopband_high_hz;
      return (lo === null || sweep.start_hz <= lo) && (hi === null || sweep.stop_hz >= hi);
    }
  }
}

function isMock(record: MeasurementRecord | null): boolean {
  return record?.source === "Mock" || record?.device?.profile === "mock";
}

// ---------------------------------------------------------------------------
// Simulation
// ---------------------------------------------------------------------------

// Which plot the simulation view shows; kept across re-renders of the view.
let simPlot: "mag" | "phase" = "mag";

export function renderSimulation(root: HTMLElement): void {
  disposeCharts();
  const synth = store.synthesis;
  const sweep = store.simulation;
  if (!synth) {
    root.innerHTML = `<div class="page-head"><div><h1 class="page-title">Simulation</h1></div></div>
      <div class="card"><div class="empty">Synthesise a design to see its response.</div></div>`;
    return;
  }
  const req = synth.requirements;
  const analysis = store.analysis;
  const network = store.realized?.network ?? synth.network;

  root.innerHTML = `
    <div class="page-head">
      <div>
        <h1 class="page-title">Simulation</h1>
        <div class="page-sub">${esc(familyLabel(req.family))} \u00b7 ${esc(responseLabel(req.response))} \u00b7 order ${synth.order} \u00b7 ${num(network.rs_ohm, 1)} \u03a9 source, ${num(network.rl_ohm, 1)} \u03a9 load</div>
      </div>
      <div class="page-actions">
        <button class="btn" id="sim-ideal">Re-simulate</button>
        <button class="btn" id="sim-csv">Export CSV</button>
      </div>
    </div>
    <div class="card">
      <div class="chart-toolbar">
        <div class="legend" id="sim-legend"></div>
        <span class="spacer"></span>
        <div class="seg" id="sim-mode" role="group" aria-label="Plot">
          <button class="btn small" data-mode="mag" aria-pressed="true">Magnitude, dB</button>
          <button class="btn small" data-mode="phase" aria-pressed="false">Phase, degrees</button>
        </div>
        <button class="btn small" id="sim-fit">Fit</button>
        <button class="btn small" id="sim-clear">Clear markers</button>
        <span class="tiny dim">Wheel zooms, drag pans, click places a marker.</span>
      </div>
      <div id="sim-chart"></div>
    </div>
    ${sweep ? metricCards(store.realized?.metrics ?? synth.metrics, req) : ""}
    <div class="grid split">
      <div class="card">
        <div class="card-head">
          <div class="card-title">Tolerance envelope</div>
          <button class="btn small" id="tol-run">${store.busy === "tolerance" ? `<span class="spin"></span>` : "Run 200 runs"}</button>
        </div>
        ${
          analysis
            ? `<div id="tol-chart" class="chart small"></div>
               ${statsRow([
                 ["Pass rate", `${num(analysis.tolerance.pass_rate * 100, 0)} %`, analysis.tolerance.pass_rate > 0.95 ? "good" : analysis.tolerance.pass_rate > 0.8 ? "warn" : "bad"],
                 ["Runs", String(analysis.tolerance.runs)],
                 ["Worst rejection", analysis.tolerance.worst_case ? db(analysis.tolerance.worst_case.stopband_min_attenuation_db) : "--"],
               ])}
               ${notesBlock(analysis.tolerance.notes, [])}
               <div class="section-sep"></div>
               <div class="card-title" style="margin-bottom:6px">Sensitivity (5 % step)</div>
               ${table(
                 ["Ref", "Worst change"],
                 analysis.sensitivity
                   .slice()
                   .sort((a, b) => b.influence - a.influence)
                   .slice(0, 6)
                   .map((s) => [
                     `<b>${esc(s.designator)}</b> <span class="dim tiny">${esc(s.kind)}</span>`,
                     `<span class="mono">${s.delta_stopband_db.toFixed(2)} dB rejection, ${s.delta_insertion_loss_db.toFixed(2)} dB loss</span>`,
                   ]),
               )}`
            : `<div class="empty">Monte Carlo over component tolerances. Shows the 5 - 95 % envelope and how often the specification is still met.</div>`
        }
      </div>
      <div class="card">
        <div class="card-head"><div class="card-title">Power and voltage stress</div></div>
        <div class="form">
          <div class="field-row">
            ${field("Forward power, W", `<input id="p-power" type="number" step="10" min="0.1" value="${num(store.powerConditions.forward_power_w, 0)}" />`)}
            ${field(
              "Mode",
              `<select id="p-mode">${opts(
                [
                  ["Cw", "CW"],
                  ["Ssb", "SSB (two-tone / speech)"],
                  ["Fm", "FM"],
                  ["Digital", "Digital"],
                  ["Am", "AM"],
                  ["Custom", "Custom duty cycle"],
                ],
                store.powerConditions.mode,
              )}</select>`,
            )}
          </div>
          <div class="field-row">
            ${field("Duty cycle, %", `<input id="p-duty" type="number" step="1" min="1" max="100" value="${num(store.powerConditions.duty_cycle * 100, 0)}" />`)}
            ${field("Ambient, \u00b0C", `<input id="p-amb" type="number" step="1" value="${num(store.powerConditions.ambient_c, 0)}" />`)}
          </div>
          <button class="btn" id="p-run">${store.busy === "power" ? `<span class="spin"></span>` : "Analyse stress"}</button>
        </div>
        ${
          store.power
            ? `<div class="section-sep"></div>
               ${statsRow([
                 ["Peak voltage", `${num(store.power.source_voltage_peak_v, 1)} V`],
                 ["Total dissipation", `${num(store.power.total_dissipation_w, 2)} W`],
               ])}
               ${table(
                 ["Ref", "V peak", "I peak", "P diss", "Flux"],
                 store.power.branches.map((b) => [
                   `<b>${esc(b.designator)}</b>`,
                   `<span class="mono">${num(b.v_peak, 1)} V</span>`,
                   `<span class="mono">${num(b.i_peak, 3)} A</span>`,
                   `<span class="mono">${num(b.dissipation_w, 3)} W</span>`,
                   b.flux_mt === null ? `<span class="dim">--</span>` : `<span class="mono">${num(b.flux_mt, 1)} mT</span>`,
                 ]),
               )}
               ${notesBlock(store.power.warnings, store.power.notes)}`
            : `<div class="empty">Estimates the voltage, current and dissipation in each element for your power level. Inductor flux needs a core and a turn count.</div>`
        }
      </div>
    </div>`;

  if (sweep) {
    const chart = new ResponseChart(qs<HTMLElement>("#sim-chart"), 420);
    const ideal = store.idealSweep ?? sweep;
    const phase = (s: Sweep): number[] => s.s21.map(cxPhase);
    const phase11 = (s: Sweep): number[] => s.s11.map(cxPhase);
    const keep: Record<string, boolean> = {};

    const build = (mode: "mag" | "phase"): Trace[] =>
      mode === "mag"
        ? [
            { id: "s21", label: "S21 realised", unit: " dB", color: "#f0aa30", values: s21Db(sweep), visible: keep["s21"] ?? true, width: 2 },
            { id: "s11", label: "S11 realised", unit: " dB", color: "#49c2d8", values: s11Db(sweep), visible: keep["s11"] ?? true },
            { id: "ideal", label: "S21 ideal", unit: " dB", color: "#57c68c", values: resample(ideal, sweep.frequencies), visible: keep["ideal"] ?? false, dashed: true },
          ]
        : [
            { id: "s21p", label: "S21 phase", unit: "\u00b0", color: "#f0aa30", values: phase(sweep), visible: keep["s21p"] ?? true, width: 2 },
            { id: "s11p", label: "S11 phase", unit: "\u00b0", color: "#49c2d8", values: phase11(sweep), visible: keep["s11p"] ?? true },
            { id: "idealp", label: "S21 ideal phase", unit: "\u00b0", color: "#57c68c", values: onGrid(ideal.frequencies, ideal.s21.map(cxPhase), sweep.frequencies), visible: keep["idealp"] ?? false, dashed: true },
          ];

    let traces = build(simPlot);
    const legend = qs<HTMLElement>("#sim-legend");
    const paint = (): void => {
      chart.setYLabel(simPlot === "mag" ? "Magnitude (dB)" : "Phase (degrees)");
      chart.setData(sweep.frequencies, traces);
      legend.innerHTML = traces
        .map(
          (t) =>
            `<span class="legend-item${t.visible ? "" : " off"}" data-trace="${t.id}"><span class="swatch" style="background:${t.color}"></span>${esc(t.label)}</span>`,
        )
        .join("");
      qsa<HTMLElement>("[data-trace]", legend).forEach((item) => {
        item.addEventListener("click", () => {
          const id = item.dataset["trace"]!;
          const trace = traces.find((t) => t.id === id);
          if (!trace) return;
          trace.visible = !trace.visible;
          keep[id] = trace.visible;
          item.classList.toggle("off", !trace.visible);
          chart.setTraceVisible(id, trace.visible);
        });
      });
      qsa<HTMLButtonElement>("#sim-mode [data-mode]").forEach((btn) => {
        const on = btn.dataset["mode"] === simPlot;
        btn.classList.toggle("active", on);
        btn.setAttribute("aria-pressed", String(on));
      });
    };

    chart.setBands(passBands(req));
    paint();
    charts.push(chart);

    qsa<HTMLButtonElement>("#sim-mode [data-mode]").forEach((btn) => {
      btn.addEventListener("click", () => {
        simPlot = btn.dataset["mode"] === "phase" ? "phase" : "mag";
        traces = build(simPlot);
        paint();
      });
    });

    el("#sim-fit")?.addEventListener("click", () => chart.fit());
    el("#sim-clear")?.addEventListener("click", () => chart.clearMarkers());
    el("#sim-csv")?.addEventListener("click", () => {
      void pickSaveFile("response.csv", ["csv"], chart.exportCsv(), "CSV").catch((e) => setToast(errorText(e), "bad"));
    });
  }

  el("#sim-ideal")?.addEventListener("click", () => void resimulate());

  el("#tol-run")?.addEventListener("click", async () => {
    store.busy = "tolerance";
    refresh();
    try {
      const bundle = await call<AnalysisBundle>("analyze_design", {
        network,
        req,
        sweep: synth.sweep,
        runs: 200,
      });
      store.analysis = bundle;
      setToast(`Tolerance analysis: ${bundle.tolerance.runs} runs, ${Math.round(bundle.tolerance.pass_rate * 100)} % meet the specification.`, "info");
    } catch (error) {
      setToast(errorText(error), "bad");
    } finally {
      store.busy = null;
      refresh();
    }
  });

  el("#p-run")?.addEventListener("click", async () => {
    const mode = qs<HTMLSelectElement>("#p-mode").value as typeof store.powerConditions.mode;
    const conditions = {
      forward_power_w: Number(qs<HTMLInputElement>("#p-power").value),
      mode,
      duty_cycle: Number(qs<HTMLInputElement>("#p-duty").value) / 100,
      ambient_c: Number(qs<HTMLInputElement>("#p-amb").value),
      design_margin_pct: store.powerConditions.design_margin_pct,
    };
    store.powerConditions = conditions;
    store.busy = "power";
    refresh();
    try {
      await analyseStress(network, conditions, req);
      setToast("Stress analysis complete.", "good");
    } catch (error) {
      setToast(errorText(error), "bad");
    } finally {
      store.busy = null;
      refresh();
    }
  });

  if (analysis) {
    const chartNode = el("#tol-chart");
    if (chartNode) {
      const chart = new ResponseChart(chartNode, 300);
      chart.setYLabel("S21 (dB)");
      chart.setBands(passBands(req));
      chart.setData(analysis.tolerance.frequencies, [
        { id: "p05", label: "5th percentile", color: "#4b6478", values: analysis.tolerance.p05_db, visible: true },
        { id: "mean", label: "Mean", color: "#57c68c", values: analysis.tolerance.mean_db, visible: true },
        { id: "p95", label: "95th percentile", color: "#4b6478", values: analysis.tolerance.p95_db, visible: true },
        { id: "min", label: "Worst case", color: "#e2665f", values: analysis.tolerance.min_db, visible: false, dashed: true },
      ]);
      charts.push(chart);
    }
  }
}

function passBands(req: Requirements): Array<[number, number]> {
  switch (req.family) {
    case "LowPass":
      return [[1, req.passband_high_hz]];
    case "HighPass":
      return [[req.passband_low_hz, 1e11]];
    case "BandPass":
      return [[req.passband_low_hz, req.passband_high_hz]];
    default:
      return [
        [1, req.passband_low_hz],
        [req.passband_high_hz, 1e11],
      ];
  }
}

async function resimulate(): Promise<void> {
  const synth = store.synthesis;
  if (!synth) return;
  const network = store.realized?.network ?? synth.network;
  store.busy = "simulate";
  refresh();
  try {
    await simulateDesign(synth, network);
    setToast("Response re-simulated.", "good");
  } catch (error) {
    setToast(errorText(error), "bad");
  } finally {
    store.busy = null;
    refresh();
  }
}

// ---------------------------------------------------------------------------
// Instrument
// ---------------------------------------------------------------------------

export function renderNanovna(root: HTMLElement): void {
  disposeCharts();
  const device = store.device;
  const measurement = store.measurement;
  const ports = store.ports;
  const android = (store.appInfo?.platform ?? "").toLowerCase().startsWith("android");

  root.innerHTML = `
    <div class="page-head">
      <div>
        <h1 class="page-title">NanoVNA measurement</h1>
        <div class="page-sub">Two-port measurement of the built filter. The instrument is always treated as a one-port source of S11/S21 unless its firmware reports otherwise; S12 and S22 need the ports swapped.</div>
      </div>
      <div class="page-actions">
        <button class="btn" id="n-ports">Refresh ports</button>
        <button class="btn" id="n-import">Import .s2p</button>
      </div>
    </div>
    <div class="grid cols-2">
      <div class="stack">
        <div class="card">
          <div class="card-head"><div class="card-title">Connection</div>
            ${device ? `<span class="tag ${device.info.hardware_verified ? "green" : "violet"}">${device.info.hardware_verified ? "hardware" : "not hardware-verified"}</span>` : ""}
          </div>
          <div class="form">
            ${field(
              "Port",
              `<select id="n-port">${
                ports.length
                  ? ports
                      .map(
                        (p) =>
                          `<option value="${esc(p.path)}">${esc(p.label)}${
                            p.known_model ? ` - ${esc(p.known_model)}` : ""
                          }</option>`,
                      )
                      .join("")
                  : `<option value="mock">Mock instrument (no hardware)</option>`
              }</select>`,
              android
                ? "Android lists the USB devices attached by OTG. Grant the USB permission prompt when it appears."
                : ports.some((p) => p.path !== "mock")
                  ? "Detected ports are listed with the model the USB id suggests."
                  : "No serial port was detected. Use the mock instrument to try the workflow, or check the cable and drivers.",
            )}
            ${field(
              "Protocol",
              `<select id="n-protocol">${opts(
                [
                  ["Auto", "Auto-detect"],
                  ["Legacy", "NanoVNA-H / H4 / F (text)"],
                  ["V2", "NanoVNA V2 / SAA-2 (binary)"],
                  ["Mock", "Mock"],
                ],
                "Auto",
              )}</select>`,
            )}
            <div class="row">
              <button class="btn primary" id="n-connect">${device ? "Reconnect" : "Connect"}</button>
              <button class="btn" id="n-disconnect" ${device ? "" : "disabled"}>Disconnect</button>
            </div>
          </div>
          ${
            device
              ? `<div class="section-sep"></div>
                 ${kv([
                   ["Model", esc(device.info.model)],
                   ["Firmware", esc(device.info.firmware || "not reported")],
                   ["Profile", esc(device.info.profile)],
                   ["Transport", esc(device.transport)],
                   ["Serial", esc(device.info.serial ?? "not reported")],
                 ])}
                 <div class="section-sep"></div>
                 <div class="chips">
                   ${capabilityChip("S11", device.info.capabilities.s11)}
                   ${capabilityChip("S21", device.info.capabilities.s21)}
                   ${capabilityChip("S12", device.info.capabilities.s12)}
                   ${capabilityChip("S22", device.info.capabilities.s22)}
                   ${capabilityChip("Host calibration", device.info.capabilities.host_calibration)}
                   ${capabilityChip("Reads cal state", device.info.capabilities.readable_cal_status)}
                 </div>
                 ${device.info.notes.length ? `<div class="section-sep"></div>${notesBlock([], device.info.notes)}` : ""}`
              : `<div class="empty">Connect an instrument or use the mock to exercise the measurement path.</div>`
          }
        </div>
        <div class="card">
          <div class="card-head"><div class="card-title">Calibration</div></div>
          ${
            device
              ? `<div class="row" style="margin-bottom:10px">
                   <span class="tag ${device.calibration.applied ? "green" : "amber"}">${esc(device.calibration.status)}</span>
                   <span class="tiny dim">${esc(device.calibration.detail)}</span>
                 </div>
                 <div class="row">
                   ${["open", "short", "load", "thru", "isolation"]
                     .map((a) => `<button class="btn small" data-cal="${a}">${a}</button>`)
                     .join("")}
                 </div>
                 <div class="section-sep"></div>
                 <div class="row">
                   <button class="btn small" data-cal="done">Finish</button>
                   <button class="btn small" data-cal="save">Save</button>
                   <button class="btn small" data-cal="recall">Recall</button>
                   <button class="btn small danger" data-cal="reset">Reset</button>
                   ${field("Slot", `<input id="n-slot" type="number" min="0" max="9" value="0" style="width:70px" />`)}
                 </div>
                 <div class="section-sep"></div>
                 ${banner(
                   "warn",
                   "The calibration plane is only as good as the standards you used. RF Filter Workbench reports the instrument's own calibration state and never labels data 'calibrated' on its own.",
                 )}`
              : `<div class="empty">Calibration controls appear after the instrument connects.</div>`
          }
        </div>
        <div class="card">
          <div class="card-head"><div class="card-title">Sweep</div></div>
          <div class="form">
            <div class="field-row">
              ${field("Start, MHz", `<input id="n-start" type="number" step="0.01" value="${fromHz(store.sweep.start_hz)}" />`)}
              ${field("Stop, MHz", `<input id="n-stop" type="number" step="0.01" value="${fromHz(store.sweep.stop_hz)}" />`)}
            </div>
            <div class="field-row">
              ${field("Points", `<input id="n-points" type="number" step="1" min="11" max="1024" value="${store.sweep.points}" />`)}
              ${field("Label", `<input id="n-label" type="text" value="${esc(
                store.project.name === "Untitled filter" ? "Filter measurement" : store.project.name,
              )}" />`)}
            </div>
            <button class="btn primary" id="n-acquire" ${device ? "" : "disabled"}>${store.busy === "acquire" ? `<span class="spin"></span> Acquiring` : "Acquire sweep"}</button>
          </div>
        </div>
      </div>
      <div class="stack">
        ${
          measurement
            ? `<div class="card">
                 <div class="card-head">
                   <div class="card-title">${esc(measurement.label)}</div>
                   <span class="tag ${measurement.source === "Mock" ? "violet" : measurement.source === "Device" ? "green" : ""}">${esc(measurement.source)}</span>
                 </div>
                 <div class="chips" style="margin-bottom:10px">
                   <span class="tag">${measurement.sweep.points} points</span>
                   <span class="tag">${mhz(measurement.sweep.start_hz, 3)} - ${mhz(measurement.sweep.stop_hz, 3)}</span>
                   <span class="tag ${measurement.calibration.status === "calibrated" ? "green" : "amber"}">${esc(measurement.calibration.status)}</span>
                   <span class="tag">R = ${num(measurement.reference_ohm, 0)} \u03a9</span>
                 </div>
                 <div id="n-chart"></div>
                 ${notesBlock(isMock(measurement) ? ["Mock instrument: these values come from a circuit model inside the application, not from hardware."] : [], measurement.notes ? [measurement.notes] : [])}
                 <div class="section-sep"></div>
                 <div class="row">
                   <button class="btn small" id="n-s2p">Export .s2p</button>
                   <button class="btn small" id="n-compare">Compare with design</button>
                   <button class="btn small" id="n-attach">Add to project</button>
                 </div>
               </div>`
            : `<div class="card"><div class="empty">No measurement yet. Connect an instrument and acquire a sweep, or import a Touchstone file.</div></div>`
        }
        <div class="card">
          <div class="card-head"><div class="card-title">Instrument notes</div></div>
          <ul class="list tiny muted">
            <li>The NanoVNA-H family uses a text protocol; the V2 family uses a 32-byte binary FIFO. Both are implemented and unit tested against recorded frames, not against hardware.</li>
            <li>Serial ports are opened exclusively. Close other VNA software before connecting.</li>
            <li>Calibration data lives in the instrument. The application reads the reported state where the protocol allows it and says so when it cannot.</li>
            <li>The USB serial bridge on the H models is shared with other STM32 instruments; check that the port is your NanoVNA.</li>
          </ul>
        </div>
      </div>
    </div>`;

  qsa<HTMLButtonElement>("[data-cal]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const action = btn.dataset["cal"]!;
      try {
        const status = await call<CalibrationStatus>("calibrate", {
          action,
          slot: action === "save" || action === "recall" ? Number(qs<HTMLInputElement>("#n-slot").value) : null,
        });
        if (store.device) store.device = { ...store.device, calibration: status };
        setToast(`Calibration: ${status.status}`, status.applied ? "good" : "info");
        refresh();
      } catch (error) {
        setToast(errorText(error), "bad");
      }
    });
  });

  el("#n-ports")?.addEventListener("click", () => void loadPorts());
  el("#n-connect")?.addEventListener("click", () => void connectDevice());
  el("#n-disconnect")?.addEventListener("click", async () => {
    try {
      await call<void>("disconnect");
      store.device = null;
      setToast("Disconnected.", "info");
      refresh();
    } catch (error) {
      setToast(errorText(error), "bad");
    }
  });

  el("#n-acquire")?.addEventListener("click", async () => {
    const start = toHz(qs<HTMLInputElement>("#n-start").value);
    const stop = toHz(qs<HTMLInputElement>("#n-stop").value);
    const points = Number(qs<HTMLInputElement>("#n-points").value);
    if (!start || !stop || stop <= start) {
      setToast("Enter a start and stop frequency with stop above start.", "bad");
      return;
    }
    store.sweep = { start_hz: start, stop_hz: stop, points };
    store.busy = "acquire";
    refresh();
    try {
      const record = await call<MeasurementRecord>("acquire", {
        start_hz: start,
        stop_hz: stop,
        points,
        label: qs<HTMLInputElement>("#n-label").value,
      });
      record.id = record.id || `m-${Date.now()}`;
      store.measurement = record;
      store.comparison = null;
      store.tuning = null;
      setToast(
        `Acquired ${record.sweep.points} points (${record.calibration.status}).`,
        record.calibration.status === "calibrated" ? "good" : "info",
      );
    } catch (error) {
      setToast(errorText(error), "bad");
    } finally {
      store.busy = null;
      refresh();
    }
  });

  el("#n-import")?.addEventListener("click", () => void importTouchstone());

  if (measurement) {
    const chart = new ResponseChart(qs<HTMLElement>("#n-chart"), 380);
    chart.setYLabel("Magnitude (dB)");
    chart.setData(measurement.sweep.frequencies, [
      { id: "s21", label: "S21 (dB)", color: "#f0aa30", values: s21Db(measurement.sweep), visible: true, width: 2 },
      { id: "s11", label: "S11 (dB)", color: "#49c2d8", values: s11Db(measurement.sweep), visible: true },
    ]);
    charts.push(chart);

    el("#n-s2p")?.addEventListener("click", async () => {
      try {
        const base = measurement.label.replace(/[^A-Za-z0-9._-]+/g, "-").replace(/(^-|-$)/g, "") || "measurement";
        const path = await pickSaveFile(`${base}.s2p`, ["s2p"], writeS2p(measurement), "Touchstone");
        if (path) setToast(`Exported ${path}`, "good");
      } catch (error) {
        setToast(errorText(error), "bad");
      }
    });
    el("#n-attach")?.addEventListener("click", () => {
      if (!store.project.measurements.some((m) => m.id === measurement.id)) {
        store.project.measurements.push(measurement);
        addRevision("Measurement", `Attached ${measurement.label}`);
        setToast("Measurement added to the project.", "good");
      } else {
        setToast("Already in the project.", "info");
      }
    });
    el("#n-compare")?.addEventListener("click", () => {
      store.view = "tune";
      refresh();
    });
  }
}

function capabilityChip(label: string, on: boolean): string {
  return `<span class="tag ${on ? "green" : ""}">${on ? "\u2713" : "\u2715"} ${esc(label)}</span>`;
}

async function loadPorts(): Promise<void> {
  try {
    const ports = await call<PortChoice[]>("list_ports");
    store.ports = ports;
    setToast(`${ports.length} port${ports.length === 1 ? "" : "s"}.`, "info");
    refresh();
  } catch (error) {
    setToast(errorText(error), "bad");
  }
}

async function connectDevice(): Promise<void> {
  const port = qs<HTMLSelectElement>("#n-port").value;
  const protocol = qs<HTMLSelectElement>("#n-protocol").value as "Auto" | "Legacy" | "V2" | "Mock";
  store.busy = "connect";
  refresh();
  try {
    const info = await call<ConnectionInfo>("connect", { port, protocol });
    store.device = info;
    setToast(
      `Connected to ${info.info.model}${info.info.hardware_verified ? "" : " (not hardware-verified)"}.`,
      "good",
    );
  } catch (error) {
    setToast(errorText(error), "bad");
  } finally {
    store.busy = null;
    refresh();
  }
}

async function importTouchstone(): Promise<void> {
  try {
    const file = await pickOpenFile(["s2p", "s1p", "ts"], "Touchstone");
    if (!file) return;
    const record = await call<MeasurementRecord>("import_touchstone", {
      text: file.text,
      filename: file.name,
      reference_ohm: 50,
    });
    record.id = record.id || `m-${Date.now()}`;
    store.measurement = record;
    store.comparison = null;
    store.tuning = null;
    setToast(`Imported ${file.name}: ${record.sweep.points} points.`, "good");
    refresh();
  } catch (error) {
    setToast(errorText(error), "bad");
  }
}

// ---------------------------------------------------------------------------
// Tuning
// ---------------------------------------------------------------------------

export function renderTuning(root: HTMLElement): void {
  disposeCharts();
  const synth = store.synthesis;
  const measurement = store.measurement;
  const network = store.realized?.network ?? synth?.network ?? null;
  const comparison = store.comparison;
  const tuning = store.tuning;
  // Whether the measurement reaches the stopband edge the design was judged on.
  const sbCovered = synth && measurement ? stopbandCovered(synth.requirements, measurement.sweep) : true;

  root.innerHTML = `
    <div class="page-head">
      <div>
        <h1 class="page-title">Compare and tune</h1>
        <div class="page-sub">Measured against modelled response, then a least-squares hint for which component to change. A hint is a suggestion, not a guarantee: change one part, measure again.</div>
      </div>
      <div class="page-actions">
        <button class="btn" id="t-compare" ${network && measurement ? "" : "disabled"}>Compare</button>
        <button class="btn primary" id="t-tune" ${network && measurement ? "" : "disabled"}>Suggest tuning</button>
      </div>
    </div>
    ${
      !network || !measurement
        ? `<div class="card"><div class="empty">${
            !network ? "Design and build a filter first. " : ""
          }${!measurement ? "Acquire or import a measurement of the built filter." : ""}</div></div>`
        : `<div class="grid cols-2">
             <div class="stack">
               <div class="card">
                 <div class="card-head"><div class="card-title">Model and measurement</div></div>
                 <div id="t-chart"></div>
                 ${notesBlock(
                   isMock(measurement)
                     ? ["The measurement is from the mock instrument. Comparisons show the method, not a real filter."]
                     : [],
                   [],
                 )}
               </div>
               ${
                 comparison
                   ? `<div class="card">
                        <div class="card-head"><div class="card-title">Metric comparison</div></div>
                        ${(() => {
                          return table(
                          ["Metric", "Model", "Measured", "Delta"],
                          comparison.rows
                            .filter((r) => r.designed !== null || r.measured !== null)
                            .filter((r) => sbCovered || !r.label.startsWith("Stopband"))
                            .map((r) => [
                            esc(r.label),
                            `<span class="mono">${r.designed === null ? "--" : num(r.designed, 3)} ${esc(r.unit)}</span>`,
                            `<span class="mono">${r.measured === null ? "--" : num(r.measured, 3)} ${esc(r.unit)}</span>`,
                            `<span class="${r.delta_pct === null ? "" : Math.abs(r.delta_pct) < 5 ? "good" : Math.abs(r.delta_pct) < 15 ? "warn" : "bad"}">${pct(r.delta_pct)}</span>`,
                          ]),
                        );
                        })()}
                        ${notesBlock(
                          [
                            ...comparison.warnings,
                            ...(sbCovered
                              ? []
                              : ["The sweep does not cover the whole stopband, so rejection was not compared. Extend the sweep before judging it."]),
                          ],
                          [],
                        )}
                      </div>`
                   : ""
               }
             </div>
             <div class="stack">
               ${
                 tuning
                   ? `<div class="card">
                        <div class="card-head"><div class="card-title">Tuning suggestion</div>
                          <span class="tag ${tuning.confidence === "High" ? "green" : tuning.confidence === "Medium" ? "amber" : ""}">${esc(tuning.confidence)} confidence</span>
                        </div>
                        ${
                          tuning.suggestions.length
                            ? table(
                                ["Ref", "Now", "Suggested", "Change", "Why"],
                                tuning.suggestions.map((s) => [
                                  `<b>${esc(s.designator)}</b> <span class="dim tiny">${esc(s.unit)}</span>`,
                                  `<span class="mono">${s.unit === "H" ? ind(s.current_value) : cap(s.current_value)}</span>`,
                                  `<span class="mono">${s.unit === "H" ? ind(s.suggested_value) : cap(s.suggested_value)}</span>`,
                                  `<span class="mono ${Math.abs(s.change_pct) < 5 ? "good" : "warn"}">${pct(s.change_pct)}</span>`,
                                  `<span class="tiny">${esc(s.rationale)}</span>`,
                                ]),
                              )
                            : `<div class="empty">The model already fits the measurement within the fit residual.</div>`
                        }
                        <div class="section-sep"></div>
                        ${statsRow([
                          ["Residual", `${num(tuning.residual * 100, 2)} %`],
                          ["Model after", tuning.simulated_after ? db(tuning.simulated_after.insertion_loss_db) : "--"],
                          ["Measured loss", tuning.measured ? db(tuning.measured.insertion_loss_db) : "--"],
                        ])}
                        ${notesBlock(tuning.warnings, tuning.notes)}
                        ${
                          tuning.suggestions.length
                            ? `<div class="section-sep"></div><button class="btn" id="t-apply">Apply suggestions to the design</button>`
                            : ""
                        }
                      </div>`
                   : `<div class="card"><div class="empty">Run a comparison, then ask for a tuning suggestion. The fit uses all measured points and prefers a single-component change when it fits as well.</div></div>`
               }
               <div class="card">
                 <div class="card-head"><div class="card-title">How to tune a real filter</div></div>
                 <ul class="list tiny muted">
                   <li>Measure with the filter in its enclosure and with the same connectors you will use.</li>
                   <li>Check the calibration plane at the filter ports, not at the end of a long cable.</li>
                   <li>Change one component, measure again, and record it as a revision.</li>
                   <li>Capacitors move the cut-off predictably; inductor spacing and winding compression are less predictable.</li>
                   <li>If the measured insertion loss is far above the model, suspect the connectors and the calibration before the parts.</li>
                 </ul>
               </div>
             </div>
           </div>`
    }`;

  if (network && measurement) {
    const chart = new ResponseChart(qs<HTMLElement>("#t-chart"), 340);
    chart.setYLabel("S21 (dB)");
    if (synth) chart.setBands(passBands(synth.requirements));
    const traces: Trace[] = [];
    if (store.simulation) {
      // The model sweep and the measurement rarely share a frequency grid. Plot
      // the model on the measurement's grid, and leave gaps where it has no
      // data rather than shifting the curve.
      traces.push({
        id: "model",
        label: "Model (dB)",
        color: "#f0aa30",
        values: resample(store.simulation, measurement.sweep.frequencies),
        visible: true,
        width: 2,
      });
    }
    traces.push({ id: "measured", label: "Measured (dB)", color: "#49c2d8", values: s21Db(measurement.sweep), visible: true });
    chart.setData(measurement.sweep.frequencies, traces);
    charts.push(chart);
  }

  el("#t-compare")?.addEventListener("click", async () => {
    if (!network || !measurement || !synth) return;
    store.busy = "compare";
    refresh();
    try {
      const comparison = await call<Comparison>("compare", {
        network,
        measurement: measurement.sweep,
        req: synth.requirements,
      });
      store.comparison = comparison;
      setToast("Comparison complete.", "good");
    } catch (error) {
      setToast(errorText(error), "bad");
    } finally {
      store.busy = null;
      refresh();
    }
  });

  el("#t-tune")?.addEventListener("click", async () => {
    if (!network || !measurement || !synth) return;
    store.busy = "tune";
    refresh();
    try {
      const report = await call<TuningReport>("tune", {
        network,
        measurement: measurement.sweep,
        req: synth.requirements,
      });
      store.tuning = report;
      setToast(
        report.suggestions.length
          ? `${report.suggestions.length} suggested change${report.suggestions.length === 1 ? "" : "s"} (${report.confidence.toLowerCase()} confidence).`
          : "No component change is indicated by the fit.",
        "info",
      );
    } catch (error) {
      setToast(errorText(error), "bad");
    } finally {
      store.busy = null;
      refresh();
    }
  });

  el("#t-apply")?.addEventListener("click", () => void applyTuning());
}

async function applyTuning(): Promise<void> {
  const tuning = store.tuning;
  const realized = store.realized;
  const synth = store.synthesis;
  if (!tuning || !realized || !synth) return;
  const network = structuredClone(realized.network);
  const changes: string[] = [];
  for (const s of tuning.suggestions) {
    const branch = network.branches.find((b) => b.designator === s.designator);
    if (!branch) continue;
    const before = s.current_value;
    if (s.unit === "H") {
      if (branch.l_series !== null) branch.l_series = s.suggested_value;
      else branch.l_parallel = s.suggested_value;
    } else if (s.unit === "F") {
      if (branch.c_series !== null) branch.c_series = s.suggested_value;
      else branch.c_parallel = s.suggested_value;
    } else {
      continue;
    }
    branch.part = null;
    branch.note = "Tuned from measurement; no longer a standard part.";
    changes.push(`${s.designator}: ${before.toPrecision(5)} to ${s.suggested_value.toPrecision(5)} ${s.unit}`);
  }
  if (!changes.length) {
    setToast("Nothing to apply.", "info");
    return;
  }
  try {
    const sweep = await call<Sweep>("simulate_response", { network, req: synth.requirements });
    store.realized = { ...realized, network };
    store.simulation = sweep;
    store.project.realized = store.realized;
    addRevision("Tuned", `Applied ${changes.length} measured correction(s)`, changes);
    store.tuning = null;
    store.comparison = null;
    setToast("Suggestions applied and the design re-simulated.", "good");
  } catch (error) {
    setToast(errorText(error), "bad");
  }
  refresh();
}

// ---------------------------------------------------------------------------
// Reports
// ---------------------------------------------------------------------------

export function renderReports(root: HTMLElement): void {
  const synth = store.synthesis;
  const realized = store.realized;
  const measurement = store.measurement;
  const md = buildMarkdown();

  root.innerHTML = `
    <div class="page-head">
      <div>
        <h1 class="page-title">Report</h1>
        <div class="page-sub">A build record you can keep with the hardware: requirements, parts, predicted performance, measurement and the provenance of every number.</div>
      </div>
      <div class="page-actions">
        <button class="btn" id="rep-csv">Component CSV</button>
        <button class="btn" id="rep-md">Save report (Markdown)</button>
        <button class="btn" id="rep-print">Print / Save as PDF</button>
      </div>
    </div>
    <div class="grid cols-3">
      ${reportCard("Design", synth ? `${familyLabel(synth.requirements.family)}<br /><span class="dim">${esc(responseLabel(synth.requirements.response))}, order ${synth.order}</span>` : "--")}
      ${reportCard("Parts", realized ? `${realized.network.branches.length} elements<br /><span class="dim">${realized.meets_spec ? "meets specification" : "short of specification"}</span>` : "--")}
      ${reportCard("Measurement", measurement ? `${esc(measurement.calibration.status)}<br /><span class="dim">${mhz(measurement.sweep.start_hz, 3)} - ${mhz(measurement.sweep.stop_hz, 3)}</span>` : "not measured")}
    </div>
    <div class="card">
      <div class="card-head">
        <div class="card-title">Record preview</div>
        <span class="card-note">${esc(store.project.name)} \u00b7 ${dateOf(Math.floor(Date.now() / 1000))}</span>
      </div>
      <div class="pre" id="rep-text">${esc(md)}</div>
    </div>
    ${banner(
      "info",
      "Every quantity in this report is either computed by the engine, typed by you, or read from the instrument. Nothing is filled in from memory of a manufacturer's datasheet.",
    )}`;

  el("#rep-md")?.addEventListener("click", () => {
    const name = store.project.name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/(^-|-$)/g, "") || "filter";
    void pickSaveFile(`${name}-report.md`, ["md"], md, "Markdown").catch((e) => setToast(errorText(e), "bad"));
  });
  el("#rep-csv")?.addEventListener("click", () => {
    void pickSaveFile("build-list.csv", ["csv"], buildCsv(), "CSV").catch((e) => setToast(errorText(e), "bad"));
  });
  el("#rep-print")?.addEventListener("click", () => window.print());
}

function reportCard(title: string, body: string): string {
  return `<div class="card"><div class="card-title" style="margin-bottom:6px">${esc(title)}</div><div>${body}</div></div>`;
}

function buildCsv(): string {
  const realized = store.realized;
  if (!realized) return "reference,placement,element,value\n";
  const lines = ["reference,placement,element,value,chosen,error_pct,status"];
  for (const b of realized.network.branches) {
    const c = realized.chosen.find((x) => x.designator === b.designator);
    const value =
      b.l_series !== null
        ? `${(b.l_series * 1e9).toPrecision(6)} nH`
        : b.c_series !== null
          ? `${(b.c_series * 1e12).toPrecision(6)} pF`
          : "";
    const status = c?.calculated_only
      ? "calculated; no usable commercial part"
      : b.part?.part_id
        ? b.kind === "Inductor"
          ? "stocked coil"
          : "commercial part"
        : b.kind === "Inductor"
          ? "manual wound"
          : "ideal";
    lines.push(
      [
        b.designator,
        b.placement,
        b.kind,
        value,
        c ? `${c.chosen_value.toPrecision(6)} ${c.unit}` : "",
        c ? c.error_pct.toFixed(2) : "",
        status,
      ].join(","),
    );
  }
  return `${lines.join("\n")}\n`;
}

function buildMarkdown(): string {
  const p = store.project;
  const synth = store.synthesis;
  const realized = store.realized;
  const req = synth?.requirements ?? p.requirements;
  const lines: string[] = [];
  lines.push(`# ${p.name}`);
  lines.push("");
  lines.push(`Generated ${new Date().toISOString()} by RF Filter Workbench ${store.appInfo?.version ?? ""}`.trim());
  lines.push("");
  if (p.notes.trim()) {
    lines.push("## Notes");
    lines.push("");
    lines.push(p.notes.trim());
    lines.push("");
  }
  if (req) {
    lines.push("## Requirements");
    lines.push("");
    lines.push("| Item | Value |");
    lines.push("|---|---|");
    lines.push(`| Type | ${familyLabel(req.family)} |`);
    lines.push(`| Response | ${responseLabel(req.response)} |`);
    lines.push(
      `| Passband | ${req.family === "LowPass" ? "DC" : mhz(req.passband_low_hz, 4)} - ${
        req.family === "HighPass" ? "above cut-off" : mhz(req.passband_high_hz, 4)
      } |`,
    );
    lines.push(
      `| Stopband | ${req.stopband_low_hz ? mhz(req.stopband_low_hz, 4) : "-"} to ${
        req.stopband_high_hz ? mhz(req.stopband_high_hz, 4) : "-"
      } at ${db(req.stopband_attenuation_db)} |`,
    );
    lines.push(`| Impedance | ${num(req.rs_ohm, 1)} / ${num(req.rl_ohm, 1)} ohm |`);
    lines.push(`| Order | ${synth ? synth.order : req.order ?? "automatic"} |`);
    lines.push("");
  }
  if (synth) {
    lines.push("## Synthesis");
    lines.push("");
    lines.push(`Prototype g-values: ${synth.g_values.map((g) => g.toFixed(5)).join(", ")}`);
    lines.push("");
    lines.push("| Ref | Placement | Element | Ideal value |");
    lines.push("|---|---|---|---|");
    for (const b of synth.network.branches) {
      const value =
        b.l_series !== null ? ind(b.l_series) : b.c_series !== null ? cap(b.c_series) : b.l_parallel !== null ? `${ind(b.l_parallel)} || ${cap(b.c_parallel)}` : "--";
      lines.push(`| ${b.designator} | ${b.placement} | ${b.kind} | ${value} |`);
    }
    lines.push("");
    lines.push("### Predicted performance");
    lines.push("");
    lines.push("| Metric | Value |");
    lines.push("|---|---|");
    lines.push(`| Insertion loss | ${db(synth.metrics.insertion_loss_db)} |`);
    lines.push(`| Passband ripple | ${db(synth.metrics.passband_ripple_db)} |`);
    lines.push(`| Return loss (worst) | ${db(synth.metrics.return_loss_min_db)} |`);
    lines.push(`| VSWR (worst) | ${num(synth.metrics.vswr_max, 2)}:1 |`);
    lines.push(`| Stopband rejection | ${db(synth.metrics.stopband_min_attenuation_db)} |`);
    lines.push("");
    if (synth.warnings.length) {
      lines.push("### Warnings");
      lines.push("");
      for (const w of synth.warnings) lines.push(`- ${w}`);
      lines.push("");
    }
  }
  if (realized) {
    lines.push("## Build list");
    lines.push("");
    lines.push("| Ref | Ideal | Chosen | Error | Part | Status |");
    lines.push("|---|---|---|---|---|---|");
    for (const b of realized.network.branches) {
      const c = realized.chosen.find((x) => x.designator === b.designator);
      const part = b.part
        ? `${b.part.label || b.part.combo}${b.inductor_part ? `; coil ${b.inductor_part.label}` : ""}`
        : b.kind === "Inductor"
          ? "wind it"
          : "ideal";
      const status = c?.calculated_only
        ? "calculated; no usable commercial part"
        : b.part?.part_id
          ? b.kind === "Inductor"
            ? "stocked coil"
            : "commercial part"
          : b.kind === "Inductor"
            ? "manual wound"
            : "ideal";
      const fmt = (value: number) => (c?.unit === "F" ? cap(value) : ind(value));
      lines.push(
        `| ${b.designator} | ${c ? fmt(c.ideal_value) : "--"} | ${
          c ? fmt(c.chosen_value) : "--"
        } | ${c ? `${c.error_pct.toFixed(2)} %` : "--"} | ${part} | ${status} |`,
      );
    }
    lines.push("");
    if (realized.capacitor_count) {
      lines.push(
        `Commercial capacitors: ${realized.commercial_capacitors ?? 0} of ${realized.capacitor_count}.`,
      );
    }
    if (realized.passband_max_delta_db != null) {
      lines.push(`Worst passband error: ${db(realized.passband_max_delta_db)}.`);
    }
    if (!realized.meets_spec && realized.spec_miss_db != null) {
      lines.push(`The realised response is ${num(realized.spec_miss_db, 2)} dB short of the request.`);
    }
    lines.push("");
    if (realized.deviations.length) {
      lines.push("### Build notes");
      lines.push("");
      for (const d of realized.deviations) lines.push(`- ${d}`);
      lines.push("");
    }
    if (realized.warnings.length) {
      lines.push("### Build warnings");
      lines.push("");
      for (const w of realized.warnings) lines.push(`- ${w}`);
      lines.push("");
    }
  }
  if (store.analysis) {
    const t = store.analysis.tolerance;
    lines.push("## Tolerance");
    lines.push("");
    lines.push(`${t.runs} Monte Carlo runs, ${(t.pass_rate * 100).toFixed(1)} % met the specification.`);
    lines.push("");
  }
  if (store.power) {
    lines.push("## Power and stress");
    lines.push("");
    lines.push(`Forward power ${num(store.power.conditions.forward_power_w, 1)} W, ${store.power.conditions.mode} mode.`);
    lines.push("");
    lines.push("| Ref | V peak | I peak | Dissipation |");
    lines.push("|---|---|---|---|");
    for (const b of store.power.branches) {
      lines.push(`| ${b.designator} | ${num(b.v_peak, 1)} V | ${num(b.i_peak, 3)} A | ${num(b.dissipation_w, 3)} W |`);
    }
    lines.push("");
  }
  const m = store.measurement;
  if (m) {
    lines.push("## Measurement");
    lines.push("");
    lines.push(`Label: ${m.label}`);
    lines.push(`Taken: ${new Date(m.taken_unix * 1000).toISOString()}`);
    lines.push(`Source: ${m.source}${m.device ? ` (${m.device.model}, ${m.device.firmware})` : ""}`);
    lines.push(`Calibration: ${m.calibration.status} - ${m.calibration.note}`);
    lines.push(`Sweep: ${mhz(m.sweep.start_hz, 4)} to ${mhz(m.sweep.stop_hz, 4)}, ${m.sweep.points} points, R = ${m.reference_ohm} ohm`);
    lines.push("");
    if (isMock(m)) {
      lines.push("> The measurement came from the mock instrument. It is not a measurement of a real filter.");
      lines.push("");
    }
  }
  if (store.comparison) {
    lines.push("## Measured against model");
    lines.push("");
    lines.push("| Metric | Model | Measured | Delta |");
    lines.push("|---|---|---|---|");
    for (const r of store.comparison.rows) {
      lines.push(`| ${r.label} | ${r.designed ?? "--"} ${r.unit} | ${r.measured ?? "--"} ${r.unit} | ${r.delta_pct === null ? "--" : `${r.delta_pct.toFixed(1)} %`} |`);
    }
    lines.push("");
  }
  if (store.tuning?.suggestions.length) {
    lines.push("## Tuning suggestions");
    lines.push("");
    for (const s of store.tuning.suggestions) {
      lines.push(`- ${s.designator}: ${s.current_value.toPrecision(5)} to ${s.suggested_value.toPrecision(5)} ${s.unit} (${s.change_pct.toFixed(1)} %) - ${s.rationale}`);
    }
    lines.push("");
  }
  lines.push("## Provenance");
  lines.push("");
  lines.push(
    "- Element values: computed by the RF Filter Workbench synthesis and simulation engine from the requirements above.",
  );
  lines.push("- Component values: the engine selects commercial capacitor values and calculated fallback values, then re-tunes the hand-wound coils. Part names and datasheets come from the capacitor library; ideal values are shown for comparison.");
  lines.push("- Measurements: from the named instrument or imported file, with the calibration state the instrument reported.");
  lines.push("- Core data comes from the bundled manufacturer catalogue, a table of facts copied from the linked datasheets; no datasheet text is included. See docs/cores.md.");
  return lines.join("\n");
}

// ---------------------------------------------------------------------------
// Diagnostics
// ---------------------------------------------------------------------------

export function renderDiagnostics(root: HTMLElement): void {
  const info = store.appInfo;
  root.innerHTML = `
    <div class="page-head">
      <div>
        <h1 class="page-title">Diagnostics</h1>
        <div class="page-sub">Application information, the communication log and a Touchstone parser check. The log is sanitised: it records direction and length, never a hex dump of instrument traffic.</div>
      </div>
      <div class="page-actions">
        <button class="btn" id="d-refresh">Refresh</button>
      </div>
    </div>
    <div class="grid cols-2">
      <div class="stack">
        <div class="card">
          <div class="card-head"><div class="card-title">Application</div></div>
          ${kv([
            ["Version", esc(info?.version ?? "--")],
            ["Engine", esc(info?.engine ?? "--")],
            ["Platform", esc(info?.platform ?? "--")],
            ["Data directory", `<span class="tiny">${esc(info?.data_dir ?? "--")}</span>`],
            ["Instrument", info?.device_connected ? "connected" : "not connected"],
          ])}
        </div>
        <div class="card">
          <div class="card-head"><div class="card-title">Communication log</div></div>
          <div class="pre" id="d-log"><span class="dim">No entries. Connect an instrument to record traffic.</span></div>
        </div>
        <div class="card">
          <div class="card-head"><div class="card-title">Touchstone check</div></div>
          <div class="form">
            <textarea id="d-ts" rows="8" placeholder="# Hz S RI R 50&#10;1000000 0.1 0.2 0.9 -0.1 0.9 -0.1 0.05 0.01"></textarea>
            <button class="btn" id="d-parse">Parse</button>
          </div>
          <div id="d-ts-out"></div>
        </div>
      </div>
      <div class="stack">
        <div class="card">
          <div class="card-head"><div class="card-title">What this application does and does not claim</div></div>
          <ul class="list tiny muted">
            <li>It computes lumped-element ladder filters from your requirements, using published prototype tables and a full two-port analysis.</li>
            <li>It does not claim that a design is manufacturable at a given frequency: check the element values against parasitics, voltage and current.</li>
            <li>It does not include NanoVNA manufacturer calibration files or model specifications beyond what the instrument reports.</li>
            <li>It does not sign, notarise or deploy anything for you. See the build and signing documents in the repository.</li>
            <li>Serial adapters are unit tested against recorded frames. They have not been tested on hardware by the author of this build.</li>
          </ul>
        </div>
        <div class="card">
          <div class="card-head"><div class="card-title">Licence</div></div>
          <p class="tiny muted">RF Filter Workbench is released under the MIT licence. Copyright (c) 2026 Gerry Hull, W1VE, Downeast Skunkworks. Third-party components keep their own licences; see THIRD_PARTY_NOTICES.md in the repository.</p>
        </div>
        <div class="card">
          <div class="card-head"><div class="card-title">Application log</div></div>
          <div class="pre" id="d-applog"><span class="dim">Empty.</span></div>
        </div>
      </div>
    </div>`;

  el("#d-refresh")?.addEventListener("click", () => void loadLogs());
  el("#d-parse")?.addEventListener("click", async () => {
    const text = qs<HTMLTextAreaElement>("#d-ts").value;
    const out = el("#d-ts-out");
    if (!out) return;
    try {
      const summary = await call<{ ports: number; points: number; reference_ohm: number; start_hz: number; stop_hz: number }>(
        "touchstone_summary",
        { text },
      );
      out.innerHTML = `<div class="section-sep"></div>${banner(
        "good",
        `${summary.points} points, ${summary.ports} port${summary.ports === 1 ? "" : "s"}, ${num(
          summary.reference_ohm,
          1,
        )} ohm, ${mhz(summary.start_hz, 3)} to ${mhz(summary.stop_hz, 3)}.`,
      )}`;
    } catch (error) {
      out.innerHTML = `<div class="section-sep"></div>${banner("bad", esc(errorText(error)))}`;
    }
  });
}

async function loadLogs(): Promise<void> {
  try {
    const lines = await call<Array<{ direction: string; bytes: number; text: string }>>("device_log");
    const node = el("#d-log");
    if (node) {
      node.innerHTML = lines.length
        ? lines
            .slice(-200)
            .map((l) => `${esc(l.direction.padEnd(6))} ${String(l.bytes).padStart(4)} B  ${esc(l.text)}`)
            .join("\n")
        : `<span class="dim">No entries.</span>`;
    }
    const appLog = await call<Array<{ at: number; level: string; message: string }>>("app_log");
    const appNode = el("#d-applog");
    if (appNode) {
      appNode.innerHTML = appLog.length
        ? appLog
            .slice(-100)
            .map((l) => `${new Date(l.at * 1000).toLocaleTimeString()} ${l.level.padEnd(5)} ${esc(l.message)}`)
            .join("\n")
        : `<span class="dim">Empty.</span>`;
    }
  } catch (error) {
    setToast(errorText(error), "bad");
  }
}
