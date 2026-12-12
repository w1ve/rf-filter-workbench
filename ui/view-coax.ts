// Coaxial stub filters: band-stop notches and K2TR band-pass plans.
//
// The engine owns the transmission-line model. This view only reads the form,
// draws the response and the length diagram, and shows the measurement fit.

import { call } from "./api";
import { ResponseChart } from "./chart";
import type { Trace } from "./chart";
import { db, esc, mag, mhz, num, onGrid, pct } from "./format";
import { pickSaveFile } from "./files";
import {
  coaxRequestFromDesign,
  errorText,
  refresh,
  setToast,
  store,
  touchProject,
} from "./store";
import type {
  CoaxCable,
  CoaxDesign,
  CoaxFamily,
  CoaxFilter,
  CoaxPlan,
  CoaxRequest,
  CoaxTuningReport,
  MeasurementRecord,
  StubTermination,
  Sweep,
} from "./types";
import {
  banner,
  field,
  fromHz,
  notesBlock,
  opts,
  qs,
  qsa,
  statsRow,
  table,
  toHz,
} from "./ui";

const CLASSIC_BANDS = ["160m", "80m", "40m", "20m", "15m", "10m"];

let coaxChart: ResponseChart | null = null;
let measId: string | null = null;

/** Release the chart when the shell changes view. */
export function disposeCoaxChart(): void {
  coaxChart?.destroy();
  coaxChart = null;
}

function el<T extends HTMLElement = HTMLElement>(selector: string): T | null {
  return document.querySelector<T>(selector);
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

/** Feet and inches, rounded to half an inch. */
function ftIn(ft: number): string {
  if (!Number.isFinite(ft)) return "--";
  const whole = Math.floor(ft + 1e-9);
  const inches = Math.round((ft - whole) * 24) / 2;
  if (inches >= 12) return `${whole + 1} ft 0 in`;
  return `${whole} ft ${inches % 1 === 0 ? inches.toFixed(0) : inches.toFixed(1)} in`;
}

function selectedMeasurement(): MeasurementRecord | null {
  const list = store.project.measurements;
  if (!list.length) return null;
  return (
    list.find((m) => m.id === measId) ??
    (store.measurement && list.find((m) => m.id === store.measurement?.id)) ??
    list[0]
  );
}

function cableOptions(selected: string): string {
  const groups = new Map<string, CoaxCable[]>();
  for (const cable of store.coaxCables) {
    const list = groups.get(cable.manufacturer) ?? [];
    list.push(cable);
    groups.set(cable.manufacturer, list);
  }
  return [...groups.entries()]
    .map(
      ([maker, cables]) =>
        `<optgroup label="${esc(maker)}">${cables
          .map(
            (c) =>
              `<option value="${esc(c.id)}"${c.id === selected ? " selected" : ""}>${esc(
                c.model,
              )} \u2014 ${num(c.z0_ohm, 0)} \u03a9, VF ${num(c.velocity_factor, 2)}</option>`,
          )
          .join("")}</optgroup>`,
    )
    .join("");
}

function bandOptions(selected: string): string {
  const bands = store.bands.filter((b) => CLASSIC_BANDS.includes(b.id));
  return (
    bands
      .map(
        (b) =>
          `<option value="${esc(b.id)}"${b.id === selected ? " selected" : ""}>${esc(
            b.name,
          )} (${mhz(b.low_hz, 2)} - ${mhz(b.high_hz, 2)})</option>`,
      )
      .join("") +
    `<option value="custom"${selected === "custom" ? " selected" : ""}>Custom / other</option>`
  );
}

/** To-scale drawing of the through line and the stubs. */
function lengthDiagram(design: CoaxDesign): string {
  const stubs = design.stubs;
  const width = 760;
  const height = 300;
  const lineY = 226;
  const top = 74;
  const left = 70;
  const right = width - 70;
  const maxLen = Math.max(0.5, ...stubs.map((s) => s.length_m));
  const scale = (lineY - top) / maxLen;
  const n = Math.max(1, stubs.length);
  const xs = stubs.map((_, i) => left + ((right - left) * (i + 0.5)) / n);
  const vf = design.filter.stubs[0]?.velocity_factor ?? 0.66;
  const parts: string[] = [];
  parts.push(
    `<svg viewBox="0 0 ${width} ${height}" width="100%" role="img" aria-label="Stub length diagram" style="display:block;max-height:320px">`,
  );
  parts.push(
    `<text x="${left}" y="22" fill="#e8eef4" font-size="12" font-weight="600">${esc(
      design.filter.cable_label,
    )} \u00b7 ${num(design.filter.through_z0_ohm, 0)} \u03a9 \u00b7 VF ${num(vf, 2)}</text>`,
  );
  parts.push(
    `<text x="${left}" y="40" fill="#5f7486" font-size="10.5">Stub lengths are to scale; the through line and horizontal spacing are illustrative.</text>`,
  );
  parts.push(
    `<rect x="${left}" y="${lineY - 5}" width="${right - left}" height="10" rx="5" fill="#22303c" stroke="#5f7486" stroke-width="1"/>`,
  );
  parts.push(
    `<line x1="${left}" y1="${lineY}" x2="${right}" y2="${lineY}" stroke="#f0aa30" stroke-width="1.4" opacity="0.85"/>`,
  );
  parts.push(
    `<rect x="${left - 16}" y="${lineY - 9}" width="16" height="18" rx="2" fill="#2a3a48" stroke="#5f7486"/>`,
  );
  parts.push(
    `<rect x="${right}" y="${lineY - 9}" width="16" height="18" rx="2" fill="#2a3a48" stroke="#5f7486"/>`,
  );
  parts.push(
    `<text x="${left - 20}" y="${lineY + 24}" fill="#5f7486" font-size="10" text-anchor="start">${num(
      design.filter.system_z0_ohm,
      0,
    )} \u03a9 in</text>`,
  );
  parts.push(
    `<text x="${right + 20}" y="${lineY + 24}" fill="#5f7486" font-size="10" text-anchor="end">${num(
      design.filter.system_z0_ohm,
      0,
    )} \u03a9 out</text>`,
  );
  parts.push(
    `<text x="${(left + right) / 2}" y="${lineY + 24}" fill="#5f7486" font-size="10" text-anchor="middle">through line ${num(
      design.filter.through_length_m,
      2,
    )} m</text>`,
  );

  for (let i = 0; i < stubs.length; i += 1) {
    const s = stubs[i];
    const x = xs[i];
    const yTop = lineY - s.length_m * scale;
    parts.push(
      `<line x1="${x}" y1="${lineY}" x2="${x}" y2="${yTop}" stroke="#49c2d8" stroke-width="3" stroke-linecap="round"/>`,
    );
    if (s.termination === "Open") {
      parts.push(
        `<circle cx="${x}" cy="${yTop - 6}" r="5" fill="none" stroke="#49c2d8" stroke-width="2"/>`,
      );
    } else {
      parts.push(
        `<line x1="${x - 9}" y1="${yTop}" x2="${x + 9}" y2="${yTop}" stroke="#49c2d8" stroke-width="3"/>`,
      );
      parts.push(
        `<line x1="${x - 6}" y1="${yTop + 5}" x2="${x + 6}" y2="${yTop + 5}" stroke="#49c2d8" stroke-width="1.6"/>`,
      );
      parts.push(
        `<line x1="${x - 3}" y1="${yTop + 10}" x2="${x + 3}" y2="${yTop + 10}" stroke="#49c2d8" stroke-width="1.6"/>`,
      );
    }
    if (s.quarter_wave_open) {
      parts.push(
        `<text x="${x}" y="${Math.max(56, yTop - 20)}" fill="#e06c6c" font-size="10" font-weight="600" text-anchor="middle">1/4 \u03bb open</text>`,
      );
    }
    const labelY = lineY + 44;
    parts.push(
      `<text x="${x}" y="${labelY}" fill="#e8eef4" font-size="12" font-weight="600" text-anchor="middle">${esc(
        s.designator,
      )} \u00b7 ${s.termination === "Open" ? "open" : "shorted"}</text>`,
    );
    parts.push(
      `<text x="${x}" y="${labelY + 16}" fill="#9fb0bf" font-size="11" text-anchor="middle">${ftIn(
        s.length_ft,
      )} (${num(s.length_m, 2)} m)</text>`,
    );
    parts.push(
      `<text x="${x}" y="${labelY + 31}" fill="#5f7486" font-size="10.5" text-anchor="middle">${num(
        s.electrical_deg,
        0,
      )}\u00b0 at ${mhz(design.filter.design_freq_hz, 3)}</text>`,
    );
  }
  parts.push(`</svg>`);
  return parts.join("");
}

function tuningHtml(t: CoaxTuningReport): string {
  const cls = t.confidence === "high" ? "good" : t.confidence === "medium" ? "warn" : "bad";
  return `
    <div class="section-sep"></div>
    <div class="row">
      <span class="tag ${cls}">confidence ${esc(t.confidence)}</span>
      <span class="tag">residual ${num(t.residual * 100, 0)} %</span>
      <span class="spacer"></span>
      ${t.suggestions.length && t.residual <= 0.7 ? `<button class="btn small" id="c-apply">Adopt fitted lengths</button>` : ""}
    </div>
    ${
      t.suggestions.length
        ? `<p class="tiny dim" style="margin:8px 0">To hit the design target, trim by the build error: a positive error means the built stub is long, so cut it. Adopt only if the built filter is the new reference.</p>
          ${table(
            ["Stub", "Design", "Fitted", "Build error", "Reading"],
            t.suggestions.map((s) => [
              `<b>${esc(s.designator)}</b>`,
              `<span class="mono">${num(s.current_length_m, 3)} m</span>`,
              `<span class="mono">${num(s.suggested_length_m, 3)} m</span>`,
              `<span class="mono ${Math.abs(s.change_pct) > 2 ? "warn" : "good"}">${pct(s.change_pct)}</span>`,
              `<span class="tiny dim">${esc(s.rationale)}</span>`,
            ]),
          )}`
        : `<div class="empty">No length change improves the fit by more than 0.2 %.</div>`
    }
    ${notesBlock([...t.warnings, ...t.after_warnings.map((w) => `If adopted: ${w}`)], t.notes)}`;
}

function characterisationRows(design: CoaxDesign, meas: MeasurementRecord | null): string[][] {
  if (!meas) return [];
  const freqs = meas.sweep.frequencies;
  const values = s21Db(meas.sweep);
  return design.filter.target_notches_hz.map((target) => {
    const model = design.metrics.notches.find(
      (n) => Math.abs(n.frequency_hz - target) / target < 0.1,
    );
    let bestF = Number.NaN;
    let bestDb = Number.POSITIVE_INFINITY;
    for (let i = 0; i < freqs.length; i += 1) {
      if (freqs[i] >= target * 0.9 && freqs[i] <= target * 1.1 && values[i] < bestDb) {
        bestDb = values[i];
        bestF = freqs[i];
      }
    }
    const hasNotch = Number.isFinite(bestF) && bestDb <= -3.0;
    const delta =
      model && hasNotch ? (bestF - model.frequency_hz) / 1e6 : Number.NaN;
    return [
      `<span class="mono">${mhz(target, 3)}</span>`,
      model ? `<span class="mono">${mhz(model.frequency_hz, 3)}</span>` : `<span class="dim">--</span>`,
      model ? `<span class="mono">${db(model.attenuation_db, 1)}</span>` : `<span class="dim">--</span>`,
      hasNotch
        ? `<span class="mono">${mhz(bestF, 3)}</span>`
        : `<span class="dim">${Number.isFinite(bestF) ? "no notch" : "not in sweep"}</span>`,
      hasNotch ? `<span class="mono">${db(bestDb, 1)}</span>` : `<span class="dim">--</span>`,
      Number.isFinite(delta)
        ? `<span class="mono ${Math.abs(delta) > 0.1 ? "warn" : "good"}">${delta >= 0 ? "+" : ""}${num(
            delta,
            3,
          )} MHz</span>`
        : `<span class="dim">--</span>`,
    ];
  });
}

function resultsHtml(design: CoaxDesign | null): string {
  if (!design) {
    return `
      <div class="card">
        <div class="card-head"><div class="card-title">No coax design yet</div></div>
        <div class="empty">Choose a cable and a band, then press Design. For a band-pass filter, Auto uses the K2TR plan for that band when one exists.</div>
        <div class="section-sep"></div>
        <div class="card-title" style="margin-bottom:8px">K2TR plans</div>
        ${
          store.coaxPlans.length
            ? table(
                ["Band", "Plan", "Notches"],
                store.coaxPlans.map((p) => [
                  `<b>${esc(p.band_id)}</b>`,
                  `<span class="tiny">${esc(p.name)}</span>`,
                  `<span class="tiny dim">${p.notches_mhz.map((f) => `${num(f, 2)} MHz`).join(", ")}</span>`,
                ]),
              )
            : `<div class="empty">The plan list is not loaded. Restart the application.</div>`
        }
      </div>`;
  }
  const f = design.filter;
  const notchRows = design.metrics.notches.map((n) => [
    `<span class="mono">${mhz(n.target_hz, 3)}</span>`,
    `<span class="mono">${mhz(n.frequency_hz, 3)}</span>`,
    `<span class="mono">${db(n.attenuation_db, 1)}</span>`,
    `<span class="mono ${n.attenuation_at_target_db >= f.stopband_attenuation_db ? "good" : "warn"}">${db(n.attenuation_at_target_db, 1)}</span>`,
  ]);
  const arc = design.warnings.filter((w) => w.includes("1/4-wave open"));
  const other = design.warnings.filter((w) => !arc.includes(w));
  const meas = selectedMeasurement();
  const rows = characterisationRows(design, meas);
  const tuning = store.coaxTuning;
  const firstNotch = design.metrics.notches[0];
  const stats =
    f.family === "BandStop"
      ? statsRow([
          ["Notch depth", db(design.metrics.stopband_min_attenuation_db), design.metrics.stopband_min_attenuation_db >= f.stopband_attenuation_db ? "good" : "warn"],
          ["Notch at", firstNotch ? mhz(firstNotch.frequency_hz, 3) : "--"],
          ["-3 dB width", design.metrics.notch_bandwidth_hz ? mhz(design.metrics.notch_bandwidth_hz, 3) : "--"],
          ["Best-case loss", db(design.metrics.passband_insertion_loss_db), "good"],
          ["Stubs", String(f.stubs.length)],
        ])
      : statsRow([
          ["Insertion loss", db(design.metrics.passband_insertion_loss_db), design.metrics.passband_insertion_loss_db <= f.passband_loss_db ? "good" : "warn"],
          ["Ripple", db(design.metrics.passband_ripple_db)],
          ["Worst VSWR", `${num(design.metrics.passband_vswr_max, 2)}:1`],
          ["Stopband", db(design.metrics.stopband_min_attenuation_db), design.metrics.stopband_min_attenuation_db >= f.stopband_attenuation_db ? "good" : "warn"],
          ["Stubs", String(f.stubs.length)],
        ]);

  return `
    <div class="card">
      <div class="card-head">
        <div class="card-title">${esc(f.family === "BandPass" ? "Band-pass" : "Band-stop / notch")} \u00b7 ${esc(f.cable_label)}</div>
        <div class="row" style="gap:6px">
          <span class="tag">${esc(f.source)}</span>
          <span class="tag ${design.meets_spec ? "good" : "warn"}">${design.meets_spec ? "meets the request" : "below the request"}</span>
        </div>
      </div>
      ${stats}
      ${arc.length ? banner("bad", `<ul class="list">${arc.map((w) => `<li>${esc(w)}</li>`).join("")}</ul>`, "High RF voltage at an open stub end") : ""}
      ${notesBlock(other, design.notes)}
    </div>

    ${
      notchRows.length
        ? `<div class="card">
            <div class="card-head"><div class="card-title">Notch targets</div><span class="card-note">judged at the target</span></div>
            ${table(["Target", "Deepest", "Peak depth", "At target"], notchRows)}
            <p class="tiny dim" style="margin:8px 0 0">The pass/fail figure is the depth at the target frequency. A plan can be deeper a little away from it, especially at 80 m on the 160 m plan.</p>
          </div>`
        : ""
    }

    <div class="card">
      <div class="card-head"><div class="card-title">Stub lengths</div><span class="card-note">build sheet</span></div>
      ${table(
        ["Ref", "End", "Length", "Feet", "Electrical", "Note"],
        design.stubs.map((s) => [
          `<b>${esc(s.designator)}</b>`,
          s.termination === "Open" ? "Open" : "Shorted",
          `<span class="mono">${num(s.length_m, 3)} m</span>`,
          `<span class="mono">${ftIn(s.length_ft)}</span>`,
          `<span class="mono">${num(s.electrical_deg, 0)}\u00b0</span>`,
          s.quarter_wave_open
            ? `<span class="bad">1/4-wave open: insulate the end</span>`
            : `<span class="dim">${esc(s.note)}</span>`,
        ]),
      )}
    </div>

    <div class="card">
      <div class="card-head"><div class="card-title">Length diagram</div><span class="card-note">lengths to scale</span></div>
      ${lengthDiagram(design)}
    </div>

    <div class="card">
      <div class="card-head">
        <div class="card-title">Response</div>
        <div class="row" style="gap:6px">
          <button class="btn small" id="c-fit-view">Fit view</button>
          <button class="btn small" id="c-clear">Clear markers</button>
        </div>
      </div>
      <div class="legend" id="c-legend"></div>
      <div id="c-chart"></div>
    </div>

    <div class="card">
      <div class="card-head"><div class="card-title">VNA characterisation</div><span class="card-note">S21 fit</span></div>
      ${
        store.project.measurements.length
          ? `
        <div class="form">
          ${field(
            "Measurement",
            `<select id="c-meas">${store.project.measurements
              .map(
                (m) =>
                  `<option value="${esc(m.id)}"${m.id === meas?.id ? " selected" : ""}>${esc(
                    m.label,
                  )} \u00b7 ${esc(m.source)} \u00b7 ${m.sweep.points} points</option>`,
              )
              .join("")}</select>`,
            "The fit compares measured S21 with the model. Calibrate at the filter reference plane.",
          )}
        </div>
        ${
          rows.length
            ? table(["Target", "Model notch", "Model depth", "Measured notch", "Measured S21", "Shift"], rows)
            : `<div class="empty">This design has no target notches to compare.</div>`
        }
        <div class="section-sep"></div>
        <div class="row">
          <button class="btn primary" id="c-fit" ${store.busy ? "disabled" : ""}>Fit stub lengths</button>
          <span class="tiny dim">Coordinate search on S21, bounded to \u00b110 % per stub. The fit estimates the lengths actually built; nothing is cut.</span>
        </div>
        ${tuning ? tuningHtml(tuning) : `<div class="empty">Fit the model to the measurement to get length suggestions.</div>`}
      `
          : `<div class="empty">No measurements in this project. Acquire a sweep in the NanoVNA view, then return here.</div>`
      }
    </div>`;
}

export function renderCoax(root: HTMLElement): void {
  disposeCoaxChart();

  if (!store.coaxCables.length) {
    void call<{ schema_version: number; cables: CoaxCable[] }>("list_coax_cables")
      .then((lib) => {
        store.coaxCables = lib.cables;
        refresh();
      })
      .catch(() => undefined);
  }
  if (!store.coaxPlans.length) {
    void call<CoaxPlan[]>("list_coax_plans")
      .then((plans) => {
        store.coaxPlans = plans;
        refresh();
      })
      .catch(() => undefined);
  }

  const req = store.coaxRequest;
  const design = store.coax;

  root.innerHTML = `
    <div class="page-head">
      <div>
        <h1 class="page-title">Coax stub filters</h1>
        <div class="page-sub">Shunt coaxial stubs on a through line. An open stub notches at odd quarter-waves; a shorted stub notches at half-waves. K2TR plans cover 160 - 10 m.</div>
      </div>
      <div class="page-actions">
        <button class="btn" id="c-csv" ${design ? "" : "disabled"}>Export CSV</button>
        <button class="btn primary" id="c-design">${store.busy === "coax" ? `<span class="spin"></span>` : "Design"}</button>
      </div>
    </div>
    <div class="grid cols-2">
      <div class="stack">
        <div class="card">
          <div class="card-head"><div class="card-title">Requirement</div><span class="card-note">HF, 1 - 30 MHz</span></div>
          <div class="form">
            <div class="field-row">
              ${field(
                "Type",
                `<select id="c-family">${opts(
                  [
                    ["BandPass", "Band-pass (pass one band)"],
                    ["BandStop", "Band-stop / notch"],
                  ],
                  req.family,
                )}</select>`,
              )}
              ${field("Band", `<select id="c-band">${bandOptions(req.band_id)}</select>`)}
            </div>
            ${field(
              "Cable",
              `<select id="c-cable">${cableOptions(req.cable_id)}</select>`,
              "Velocity factor sets every length. Loss sets the notch depth.",
            )}
            <div class="hint" id="c-cable-info"></div>
            <div class="field-row" id="c-pass-row">
              ${field("Passband low, MHz", `<input id="c-pb-low" type="number" step="0.0001" value="${fromHz(req.passband_low_hz)}" />`)}
              ${field("Passband high, MHz", `<input id="c-pb-high" type="number" step="0.0001" value="${fromHz(req.passband_high_hz)}" />`)}
            </div>
            <div class="field-row" id="c-stop-row">
              ${field("Notch low, MHz", `<input id="c-sb-low" type="number" step="0.0001" value="${fromHz(req.stopband_low_hz)}" />`)}
              ${field("Notch high, MHz", `<input id="c-sb-high" type="number" step="0.0001" value="${fromHz(req.stopband_high_hz)}" />`)}
            </div>
            <div class="field-row">
              <div id="c-term-row" class="field">
                <label>Stub end</label>
                <select id="c-term">${opts(
                  [
                    ["Open", "Open (quarter-wave notch)"],
                    ["Short", "Shorted (half-wave notch)"],
                  ],
                  req.stub_termination,
                )}</select>
                <div class="hint">An open quarter-wave stub has a high RF voltage at the end.</div>
              </div>
              <div id="c-count-row" class="field">
                <label>Stubs</label>
                <select id="c-count">${opts(
                  [
                    ["0", "Auto (K2TR plan)"],
                    ["1", "1 open stub"],
                    ["2", "2 open stubs"],
                    ["3", "3 open stubs"],
                    ["4", "4 open stubs"],
                  ],
                  String(req.stub_count),
                )}</select>
                <div class="hint">Auto uses the K2TR plan for a band-pass. A notch uses 1-4 parallel stubs; spacing 0 gives the deepest notch.</div>
              </div>
            </div>
            <div class="field-row">
              ${field("Stub spacing, m", `<input id="c-spacing" type="number" step="0.01" min="0" value="${num(req.stub_spacing_m, 2)}" />`, "0 puts every stub at one point: the deepest notch.")}
              ${field("Through line, m", `<input id="c-through" type="number" step="0.01" min="0" value="${num(req.through_length_m, 2)}" />`)}
            </div>
            <div class="field-row">
              ${field("System impedance, ohm", `<input id="c-z0" type="number" step="1" min="1" value="${num(req.system_z0_ohm, 0)}" />`)}
              ${field("Passband loss allowance, dB", `<input id="c-loss" type="number" step="0.1" min="0" value="${num(req.passband_loss_db, 1)}" />`)}
            </div>
            <div class="field-row">
              ${field("Stopband target, dB", `<input id="c-att" type="number" step="1" min="0.1" value="${num(req.stopband_attenuation_db, 0)}" />`)}
              ${field("Sweep points", `<input id="c-points" type="number" step="1" min="11" max="4001" value="${req.sweep.points}" />`)}
            </div>
            <div class="field-row">
              ${field("Sweep start, MHz", `<input id="c-start" type="number" step="0.1" value="${fromHz(req.sweep.start_hz)}" />`)}
              ${field("Sweep stop, MHz", `<input id="c-stop" type="number" step="0.1" value="${fromHz(req.sweep.stop_hz)}" />`)}
            </div>
          </div>
        </div>
        ${banner(
          "info",
          "The model is a cascade of ideal transmission-line sections and shunt stubs. Cable loss is estimated from a 10 MHz figure and scaled by sqrt(f). Connector parasitics, the enclosure and radiation are not modelled. Measure the built filter.",
        )}
      </div>
      <div class="stack">${resultsHtml(design)}</div>
    </div>`;

  const familySelect = qs<HTMLSelectElement>("#c-family");
  const updateVisibility = (): void => {
    const family = familySelect.value as CoaxFamily;
    // `hidden` alone loses to the `.field-row`/`.field` display rule.
    const show = (selector: string, on: boolean): void => {
      const node = qs<HTMLElement>(selector);
      node.hidden = !on;
      node.style.display = on ? "" : "none";
    };
    show("#c-pass-row", family === "BandPass");
    show("#c-stop-row", family === "BandStop");
    show("#c-term-row", family === "BandStop");
    show("#c-count-row", true);
  };
  const fillBandEdges = (): void => {
    const family = familySelect.value as CoaxFamily;
    const band = store.bands.find((b) => b.id === qs<HTMLSelectElement>("#c-band").value);
    if (!band) return;
    if (family === "BandPass") {
      qs<HTMLInputElement>("#c-pb-low").value = fromHz(band.low_hz);
      qs<HTMLInputElement>("#c-pb-high").value = fromHz(band.high_hz);
      qs<HTMLInputElement>("#c-sb-low").value = fromHz(band.low_hz * 0.95);
      qs<HTMLInputElement>("#c-sb-high").value = fromHz(band.high_hz * 1.05);
    } else {
      qs<HTMLInputElement>("#c-sb-low").value = fromHz(band.low_hz);
      qs<HTMLInputElement>("#c-sb-high").value = fromHz(band.high_hz);
    }
  };
  const updateCableInfo = (): void => {
    const cable = store.coaxCables.find((c) => c.id === qs<HTMLSelectElement>("#c-cable").value);
    qs<HTMLElement>("#c-cable-info").textContent = cable
      ? `${num(cable.loss_db_per_100m_at_10mhz, 1)} dB per 100 m at 10 MHz (typical, scaled by sqrt(f)). ${cable.provenance}. ${cable.notes}`
      : "";
  };
  updateVisibility();
  updateCableInfo();
  familySelect.addEventListener("change", () => {
    const family = familySelect.value as CoaxFamily;
    if (family === "BandStop" && qs<HTMLSelectElement>("#c-count").value === "0") {
      qs<HTMLSelectElement>("#c-count").value = "1";
    }
    updateVisibility();
    fillBandEdges();
  });
  qs<HTMLSelectElement>("#c-cable").addEventListener("change", updateCableInfo);

  qs<HTMLSelectElement>("#c-band").addEventListener("change", fillBandEdges);

  qs<HTMLButtonElement>("#c-design").addEventListener("click", () => void runDesign());
  qs<HTMLButtonElement>("#c-csv").addEventListener("click", () => {
    if (!coaxChart) return;
    void pickSaveFile("coax-response.csv", ["csv"], coaxChart.exportCsv(), "CSV").catch((e) =>
      setToast(errorText(e), "bad"),
    );
  });

  if (!design) return;

  // Response chart.
  const chart = new ResponseChart(qs<HTMLElement>("#c-chart"), 380);
  coaxChart = chart;
  const traces: Trace[] = [
    {
      id: "s21",
      label: "S21 model",
      unit: " dB",
      color: "#f0aa30",
      values: s21Db(design.sweep),
      visible: true,
      width: 2,
    },
    {
      id: "s11",
      label: "S11 model",
      unit: " dB",
      color: "#49c2d8",
      values: s11Db(design.sweep),
      visible: true,
    },
  ];
  const meas = selectedMeasurement();
  if (meas) {
    traces.push({
      id: "meas",
      label: "S21 measured",
      unit: " dB",
      color: "#e8eef4",
      values: onGrid(meas.sweep.frequencies, s21Db(meas.sweep), design.sweep.frequencies),
      visible: true,
      dashed: true,
    });
  }
  chart.setBands(
    design.filter.family === "BandPass"
      ? [[design.filter.passband_low_hz, design.filter.passband_high_hz]]
      : [[design.filter.stopband_low_hz, design.filter.stopband_high_hz]],
  );
  chart.setData(design.sweep.frequencies, traces);

  const legend = qs<HTMLElement>("#c-legend");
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
      item.classList.toggle("off", !trace.visible);
      chart.setTraceVisible(id, trace.visible);
    });
  });

  qs<HTMLButtonElement>("#c-fit-view").addEventListener("click", () => chart.fit());
  qs<HTMLButtonElement>("#c-clear").addEventListener("click", () => chart.clearMarkers());

  el<HTMLSelectElement>("#c-meas")?.addEventListener("change", () => {
    measId = el<HTMLSelectElement>("#c-meas")?.value ?? null;
    refresh();
  });
  el<HTMLButtonElement>("#c-fit")?.addEventListener("click", () => void fitLengths());
  el<HTMLButtonElement>("#c-apply")?.addEventListener("click", () => void applyTuning());
}

function readCoaxForm(): CoaxRequest | null {
  const family = qs<HTMLSelectElement>("#c-family").value as CoaxFamily;
  const bandId = qs<HTMLSelectElement>("#c-band").value;
  const cableId = qs<HTMLSelectElement>("#c-cable").value;
  const start = toHz(qs<HTMLInputElement>("#c-start").value);
  const stop = toHz(qs<HTMLInputElement>("#c-stop").value);
  const points = Number(qs<HTMLInputElement>("#c-points").value);
  const pbLow = toHz(qs<HTMLInputElement>("#c-pb-low").value);
  const pbHigh = toHz(qs<HTMLInputElement>("#c-pb-high").value);
  const sbLow = toHz(qs<HTMLInputElement>("#c-sb-low").value);
  const sbHigh = toHz(qs<HTMLInputElement>("#c-sb-high").value);
  const spacing = Number(qs<HTMLInputElement>("#c-spacing").value);
  const through = Number(qs<HTMLInputElement>("#c-through").value);
  const z0 = Number(qs<HTMLInputElement>("#c-z0").value);
  const loss = Number(qs<HTMLInputElement>("#c-loss").value);
  const att = Number(qs<HTMLInputElement>("#c-att").value);
  const count = Number(qs<HTMLSelectElement>("#c-count").value);
  const termination = qs<HTMLSelectElement>("#c-term").value as StubTermination;

  if (start === null || stop === null || !(stop > start)) {
    setToast("The sweep stop must be above the sweep start.", "bad");
    return null;
  }
  if (!Number.isFinite(points) || points < 11 || points > 4001) {
    setToast("Sweep points must be between 11 and 4001.", "bad");
    return null;
  }
  if (family === "BandPass" && (pbLow === null || pbHigh === null || !(pbHigh > pbLow))) {
    setToast("The band-pass needs a passband with the upper edge above the lower edge.", "bad");
    return null;
  }
  if (family === "BandStop" && (sbLow === null || sbHigh === null || !(sbHigh > sbLow))) {
    setToast("The notch needs an upper edge above the lower edge.", "bad");
    return null;
  }
  if (![spacing, through, z0, loss, att].every((v) => Number.isFinite(v))) {
    setToast("Every numeric field needs a value.", "bad");
    return null;
  }

  const passLow = family === "BandPass" ? pbLow! : start;
  const passHigh = family === "BandPass" ? pbHigh! : sbLow!;
  return {
    family,
    cable_id: cableId,
    band_id: bandId,
    passband_low_hz: passLow,
    passband_high_hz: passHigh,
    stopband_low_hz: sbLow ?? passLow * 0.95,
    stopband_high_hz: sbHigh ?? passHigh * 1.05,
    passband_loss_db: loss,
    stopband_attenuation_db: att,
    stub_count: family === "BandStop" ? Math.max(1, count) : count,
    stub_termination: termination,
    stub_spacing_m: spacing,
    through_length_m: through,
    system_z0_ohm: z0,
    sweep: { start_hz: start, stop_hz: stop, points },
  };
}

async function runDesign(): Promise<void> {
  const req = readCoaxForm();
  if (!req) return;
  store.coaxRequest = req;
  store.busy = "coax";
  refresh();
  try {
    const design = await call<CoaxDesign>("design_coax", { req });
    store.coax = design;
    store.project.coax = design;
    store.coaxTuning = null;
    touchProject();
    setToast(
      `${design.filter.stubs.length} stub${design.filter.stubs.length === 1 ? "" : "s"} on ${design.filter.cable_label}.`,
      design.meets_spec ? "good" : "bad",
    );
  } catch (error) {
    setToast(errorText(error), "bad");
  } finally {
    store.busy = null;
    refresh();
  }
}

async function fitLengths(): Promise<void> {
  const design = store.coax;
  const meas = selectedMeasurement();
  if (!design || !meas) return;
  store.busy = "coax-fit";
  refresh();
  try {
    const report = await call<CoaxTuningReport>("optimize_coax", {
      filter: design.filter,
      measurement: meas.sweep,
      options: { max_change_pct: 10, step_pct: 0.5, passes: 3 },
    });
    store.coaxTuning = report;
    setToast(
      report.suggestions.length
        ? `${report.suggestions.length} length suggestion(s), confidence ${report.confidence}.`
        : "No length change improves the fit.",
      "info",
    );
  } catch (error) {
    setToast(errorText(error), "bad");
  } finally {
    store.busy = null;
    refresh();
  }
}

async function applyTuning(): Promise<void> {
  const design = store.coax;
  const report = store.coaxTuning;
  if (!design || !report) return;
  const filter: CoaxFilter = {
    ...design.filter,
    stubs: design.filter.stubs.map((s) => ({ ...s })),
  };
  for (const suggestion of report.suggestions) {
    const stub = filter.stubs.find((s) => s.designator === suggestion.designator);
    if (stub) stub.length_m = suggestion.suggested_length_m;
  }
  store.busy = "coax-apply";
  refresh();
  try {
    const next = await call<CoaxDesign>("coax_report", { filter, sweep: filter.sweep });
    store.coax = next;
    store.project.coax = next;
    store.coaxTuning = null;
    store.coaxRequest = coaxRequestFromDesign(next);
    touchProject();
    setToast("Stub lengths updated. Trim a little at a time and re-measure.", "good");
  } catch (error) {
    setToast(errorText(error), "bad");
  } finally {
    store.busy = null;
    refresh();
  }
}
