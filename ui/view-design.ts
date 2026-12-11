// Projects, designer, component selection and schematic views.

import { call, isTauri } from "./api";
import {
  cap,
  cutoffHz,
  si,
  dateOf,
  db,
  elementLabel,
  esc,
  familyLabel,
  hz,
  ind,
  mhz,
  num,
  pct,
  responseLabel,
} from "./format";
import { pickOpenFile, pickOpenPath, pickSaveFile } from "./files";
import { branchDetails, renderSchematic } from "./schematic";
import {
  addRevision,
  defaultRequirements,
  errorText,
  newProject,
  refresh,
  setToast,
  store,
  touchProject,
} from "./store";
import type {
  BandPreset,
  Branch,
  Core,
  CoreLibrary,
  Inventory,
  InventoryItem,
  Project,
  RealizeOptions,
  RealizedDesign,
  Requirements,
  Synthesis,
  Sweep,
  WindingPlan,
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
  requirementSummary,
  stat,
  statsRow,
  table,
  toHz,
} from "./ui";

function el<T extends HTMLElement = HTMLElement>(selector: string): T | null {
  return document.querySelector<T>(selector);
}

function elementValue(branch: Branch): string {
  switch (branch.kind) {
    case "Inductor":
      return ind(branch.l_series ?? branch.ideal);
    case "Capacitor":
      return cap(branch.c_series ?? branch.ideal);
    case "SeriesLc":
      return `L ${ind(branch.l_series)} + C ${cap(branch.c_series)}`;
    case "ParallelLc":
      return `L ${ind(branch.l_parallel)} || C ${cap(branch.c_parallel)}`;
    default:
      return "--";
  }
}

function loadBandsOnce(): void {
  if (store.bands.length) return;
  void call<BandPreset[]>("list_bands")
    .then((bands) => {
      store.bands = bands;
      refresh();
    })
    .catch(() => undefined);
}

// ---------------------------------------------------------------------------
// Projects
// ---------------------------------------------------------------------------

/** Adopt a project file exactly as load_project returns it. */
function applyProject(parsed: Project): void {
  store.project = parsed;
  store.synthesis = parsed.synthesis;
  store.realized = parsed.realized;
  store.simulation = null;
  store.analysis = null;
  store.power = parsed.power_report;
  store.comparison = null;
  store.tuning = null;
  store.measurement = parsed.measurements[0] ?? null;
  if (parsed.settings?.realize) store.realize = parsed.settings.realize;
  store.view = "design";
  refresh();
}

export function renderProjects(root: HTMLElement): void {
  const p = store.project;
  const measurements = p.measurements;
  root.innerHTML = `
    <div class="page-head">
      <div>
        <h1 class="page-title">Projects</h1>
        <div class="page-sub">A project holds the requirements, the selected parts, the instrument measurements and the revision history. Files are plain JSON; measurements are Touchstone.</div>
      </div>
      <div class="page-actions">
        <button class="btn" id="prj-new">New project</button>
        <button class="btn" id="prj-open">Open...</button>
        <button class="btn primary" id="prj-save">Save project</button>
      </div>
    </div>
    <div class="grid cols-2">
      <div class="stack">
        <div class="card">
          <div class="card-head"><div class="card-title">Project</div><span class="tag">${esc(p.id)}</span></div>
          <div class="form">
            ${field("Name", `<input id="prj-name" type="text" value="${esc(p.name)}" />`)}
            ${field("Notes", `<textarea id="prj-notes" rows="6" placeholder="Enclosure, connector type, build notes, test plan...">${esc(p.notes)}</textarea>`)}
          </div>
          <div class="section-sep"></div>
          ${kv([
            ["Created", dateOf(p.created_unix)],
            ["Modified", dateOf(p.modified_unix)],
            ["Measurements", String(measurements.length)],
            ["Revisions", String(p.revisions.length)],
          ])}
        </div>
        <div class="card">
          <div class="card-head"><div class="card-title">Current design</div></div>
          ${p.requirements ? requirementSummary(p.requirements) : `<div class="empty">No requirements yet.</div>`}
          <div class="section-sep"></div>
          ${
            store.synthesis
              ? `<div class="row"><span class="tag amber">order ${store.synthesis.order}</span>
                 <span class="tag">${esc(responseLabel(store.synthesis.requirements.response))}</span>
                 <span class="tag">${esc(familyLabel(store.synthesis.requirements.family))}</span>
                 <span class="spacer"></span>
                 <button class="btn small" id="prj-goto">Open designer</button></div>`
              : `<div class="empty">Design a filter to fill this project.</div>`
          }
        </div>
      </div>
      <div class="stack">
        <div class="card">
          <div class="card-head">
            <div class="card-title">Measurements</div>
            <button class="btn small" id="prj-import">Import Touchstone</button>
          </div>
          ${
            measurements.length
              ? table(
                  ["Label", "Taken", "Source", "Points", "Calibration"],
                  measurements.map((m) => [
                    `<b>${esc(m.label)}</b>`,
                    `<span class="dim">${dateOf(m.taken_unix)}</span>`,
                    `<span class="tag">${esc(m.source)}</span>`,
                    String(m.sweep.points),
                    `<span class="${m.calibration.status === "calibrated" ? "good" : "warn"}">${esc(
                      m.calibration.status,
                    )}</span>`,
                  ]),
                )
              : `<div class="empty">No measurements stored in this project.</div>`
          }
          <div class="section-sep"></div>
          <div class="row">
            <button class="btn small" id="prj-attach" ${
              store.measurement ? "" : "disabled"
            }>Attach current measurement</button>
            <span class="tiny dim">Measurements are also saved as .s2p files for other tools.</span>
          </div>
        </div>
        <div class="card">
          <div class="card-head"><div class="card-title">Revision history</div></div>
          ${
            p.revisions.length
              ? table(
                  ["Label", "When", "Order", "Note"],
                  p.revisions
                    .slice()
                    .reverse()
                    .map((r) => [
                      `<b>${esc(r.label)}</b>`,
                      `<span class="dim">${dateOf(r.created_unix)}</span>`,
                      r.order === null ? "--" : String(r.order),
                      esc(r.note),
                    ]),
                )
              : `<div class="empty">Revisions are added when you synthesise, re-select parts or tune the design.</div>`
          }
        </div>
      </div>
    </div>`;

  qs<HTMLInputElement>("#prj-name").addEventListener("input", (e) => {
    store.project.name = (e.target as HTMLInputElement).value;
    touchProject();
  });
  qs<HTMLTextAreaElement>("#prj-notes").addEventListener("input", (e) => {
    store.project.notes = (e.target as HTMLTextAreaElement).value;
    touchProject();
  });
  el("#prj-goto")?.addEventListener("click", () => {
    store.view = "design";
    refresh();
  });

  el("#prj-new")?.addEventListener("click", () => {
    const keepBands = store.bands;
    const keepCores = store.cores;
    const keepInventory = store.inventory;
    const keepInfo = store.appInfo;
    Object.assign(store, {
      project: newProject(),
      synthesis: null,
      realized: null,
      simulation: null,
      analysis: null,
      power: null,
      measurement: null,
      comparison: null,
      tuning: null,
      selectedBranch: null,
      winding: null,
    });
    store.bands = keepBands;
    store.cores = keepCores;
    store.inventory = keepInventory;
    store.appInfo = keepInfo;
    setToast("New project ready.", "good");
  });

  el("#prj-save")?.addEventListener("click", async () => {
    try {
      const name = store.project.name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/(^-|-$)/g, "");
      const file = `${name || "filter"}.rfw.json`;
      if (!isTauri) {
        // The browser demo has no file system; download the same JSON.
        await pickSaveFile(file, ["json"], JSON.stringify(store.project, null, 2), "RF Workbench project");
        setToast("Project downloaded. The desktop application writes it with save_project.", "info");
        return;
      }
      const path = await pickSaveFile(file, ["json"], null, "RF Workbench project");
      if (!path) return;
      const saved = await call<string>("save_project", { project: store.project, path });
      setToast(`Project saved: ${saved}`, "good");
    } catch (error) {
      setToast(errorText(error), "bad");
    }
  });

  el("#prj-open")?.addEventListener("click", async () => {
    try {
      if (isTauri) {
        // load_project owns the format: schema check and migration stay in the engine.
        const path = await pickOpenPath(["json"], "RF Workbench project");
        if (!path) return;
        const loaded = await call<Project>("load_project", { path });
        applyProject(loaded);
        setToast(`Opened ${path.split(/[\\/]/).pop() ?? path}.`, "good");
        return;
      }
      const file = await pickOpenFile(["json"], "RF Workbench project");
      if (!file) return;
      const parsed = JSON.parse(file.text) as Project;
      if (parsed.schema_version !== 1 || !parsed.requirements) {
        throw new Error("This is not an RF Workbench project file (schema version 1 expected).");
      }
      applyProject(parsed);
      setToast(`Opened ${file.name}.`, "good");
    } catch (error) {
      setToast(errorText(error), "bad");
    }
  });

  el("#prj-attach")?.addEventListener("click", () => {
    if (!store.measurement) return;
    const m = store.measurement;
    if (!store.project.measurements.some((x) => x.id === m.id)) {
      store.project.measurements.push(m);
      addRevision("Measurement", `Attached measurement ${m.label}`, []);
      setToast("Measurement attached to the project.", "good");
    } else {
      setToast("That measurement is already in the project.", "info");
    }
  });

  el("#prj-import")?.addEventListener("click", async () => {
    try {
      const file = await pickOpenFile(["s2p", "s1p", "ts"], "Touchstone");
      if (!file) return;
      const record = await call<import("./types").MeasurementRecord>("import_touchstone", {
        text: file.text,
        filename: file.name,
        reference_ohm: 50,
      });
      store.measurement = record;
      store.project.measurements.push(record);
      addRevision("Measurement", `Imported ${file.name}`);
      setToast(`Imported ${file.name}: ${record.sweep.points} points.`, "good");
      refresh();
    } catch (error) {
      setToast(errorText(error), "bad");
    }
  });
}

// ---------------------------------------------------------------------------
// Designer
// ---------------------------------------------------------------------------

function applyBand(band: BandPreset, family: Requirements["family"]): Requirements {
  const lo = band.low_hz;
  const hi = band.high_hz;
  const width = Math.max(hi - lo, lo * 0.02);
  switch (family) {
    case "LowPass":
      return {
        family,
        response: "ChebyshevI",
        order: null,
        passband_low_hz: 0,
        passband_high_hz: hi,
        stopband_low_hz: hi + width * 1.6,
        stopband_high_hz: null,
        stopband_attenuation_db: 40,
        ripple_db: 0.1,
        rs_ohm: 50,
        rl_ohm: 50,
      };
    case "HighPass":
      return {
        family,
        response: "ChebyshevI",
        order: null,
        passband_low_hz: lo,
        passband_high_hz: 0,
        stopband_low_hz: null,
        stopband_high_hz: lo - width * 1.6,
        stopband_attenuation_db: 40,
        ripple_db: 0.1,
        rs_ohm: 50,
        rl_ohm: 50,
      };
    case "BandPass":
      return {
        family,
        response: "ChebyshevI",
        order: null,
        passband_low_hz: lo,
        passband_high_hz: hi,
        stopband_low_hz: lo - width * 1.2,
        stopband_high_hz: hi + width * 1.2,
        stopband_attenuation_db: 40,
        ripple_db: 0.1,
        rs_ohm: 50,
        rl_ohm: 50,
      };
    default:
      return {
        family: "BandStop",
        response: "ChebyshevI",
        order: null,
        passband_low_hz: lo - width * 0.1,
        passband_high_hz: hi + width * 0.1,
        stopband_low_hz: lo,
        stopband_high_hz: hi,
        stopband_attenuation_db: 40,
        ripple_db: 0.1,
        rs_ohm: 50,
        rl_ohm: 50,
      };
  }
}

function designResultsHtml(): string {
  const synth = store.synthesis;
  if (!synth) {
    return `<div class="card"><div class="empty">
      Enter the requirements and press <b>Synthesise design</b>.<br />
      RF Workbench selects the lowest order that meets the specification, then snaps the
      elements to standard values and re-simulates the real network.
    </div></div>`;
  }
  const req = synth.requirements;
  const realized = store.realized;
  const idealRows = synth.network.branches.map((b) => [
    `<b>${esc(b.designator)}</b>`,
    `<span class="tag">${esc(b.placement === "Series" ? "series" : "shunt")}</span>`,
    esc(elementLabel(b.kind)),
    `<span class="mono">${esc(elementValue(b))}</span>`,
    b.note ? `<span class="dim tiny">${esc(b.note)}</span>` : "",
  ]);

  const realizedBlock = realized
    ? `
    <div class="card">
      <div class="card-head">
        <div class="card-title">Standard-value realisation</div>
        <div class="row">
          <span class="tag ${realized.meets_spec ? "green" : "amber"}">${
            realized.meets_spec ? "meets specification" : "short of specification"
          }</span>
          <button class="btn small" id="res-schematic">Schematic</button>
        </div>
      </div>
      ${statsRow([
        ["Realised rejection", db(realized.metrics.stopband_min_attenuation_db), realized.meets_spec ? "good" : "warn"],
        ["Insertion loss", db(realized.metrics.insertion_loss_db)],
        ["Return loss", db(realized.metrics.return_loss_min_db)],
        ["Selection cost", `${num(realized.cost, 1)}`],
      ])}
      <div class="section-sep"></div>
      ${table(
        ["Ref", "Ideal", "Chosen", "Error", "Built from"],
        realized.chosen.map((c) => [
          `<b>${esc(c.designator)}</b>`,
          `<span class="mono">${esc(si(c.ideal_value, c.unit, 4))}</span>`,
          `<span class="mono">${esc(si(c.chosen_value, c.unit, 4))}</span>`,
          `<span class="${Math.abs(c.error_pct) <= 2 ? "good" : Math.abs(c.error_pct) <= 6 ? "warn" : "bad"}">${pct(
            c.error_pct,
          )}</span>`,
          `<span class="tiny">${esc(c.description)}</span>`,
        ]),
      )}
      ${realized.deviations.length ? `<div class="section-sep"></div>${notesBlock(realized.deviations, realized.warnings)}` : notesBlock(realized.warnings)}
    </div>`
    : "";

  return `
    <div class="hero">
      <div>
        <h2>${esc(familyLabel(req.family))} \u00b7 ${esc(responseLabel(req.response))} \u00b7 order ${synth.order}</h2>
        <p>${esc(
          req.family === "LowPass" || req.family === "HighPass"
            ? `Cut-off ${hz(cutoffHz(req), 4)}, rejection ${db(req.stopband_attenuation_db)} from ${hz(
                req.family === "LowPass" ? req.stopband_low_hz : req.stopband_high_hz,
                4,
              )}`
            : `Passband ${mhz(req.passband_low_hz, 3)} to ${mhz(req.passband_high_hz, 3)}`,
        )}</p>
      </div>
      <div>
        <span class="tag ${synth.meets_spec ? "green" : "red"}">${
          synth.meets_spec ? "Meets the specification" : "Below the specification"
        }</span>
      </div>
    </div>
    ${metricCards(synth.metrics, req)}
    ${notesBlock(synth.warnings, synth.notes)}
    <div class="card">
      <div class="card-head">
        <div class="card-title">Ideal ladder (prototype)</div>
        <span class="card-note mono">${synth.g_values.map((g) => g.toFixed(4)).join("  ")}</span>
      </div>
      ${table(["Ref", "Placement", "Element", "Value", "Note"], idealRows)}
    </div>
    ${realizedBlock}`;
}

function readDesignForm(): Requirements | null {
  try {
    const family = qs<HTMLSelectElement>("#f-family").value as Requirements["family"];
    const response = qs<HTMLSelectElement>("#f-response").value as Requirements["response"];
    const orderText = qs<HTMLSelectElement>("#f-order").value;
    const pbLow = family === "LowPass" ? 0 : toHz(qs<HTMLInputElement>("#f-pb-low").value) ?? 0;
    const pbHigh = family === "HighPass" ? 0 : toHz(qs<HTMLInputElement>("#f-pb-high").value) ?? 0;
    const sbLow = family === "LowPass" || family === "BandPass" ? toHz(qs<HTMLInputElement>("#f-sb-low").value) : null;
    const sbHigh =
      family === "HighPass" || family === "BandPass" || family === "BandStop"
        ? toHz(qs<HTMLInputElement>("#f-sb-high").value)
        : null;
    const req: Requirements = {
      family,
      response,
      order: orderText === "auto" ? null : Number(orderText),
      passband_low_hz: pbLow,
      passband_high_hz: pbHigh,
      stopband_low_hz: sbLow,
      stopband_high_hz: sbHigh,
      stopband_attenuation_db: Number(qs<HTMLInputElement>("#f-att").value),
      ripple_db: Number(qs<HTMLInputElement>("#f-ripple").value),
      rs_ohm: Number(qs<HTMLInputElement>("#f-rs").value),
      rl_ohm: Number(qs<HTMLInputElement>("#f-rl").value),
    };
    if (!Number.isFinite(req.stopband_attenuation_db) || req.stopband_attenuation_db <= 0) {
      throw new Error("Enter the stopband attenuation in dB.");
    }
    return req;
  } catch (error) {
    setToast(errorText(error), "bad");
    return null;
  }
}

function setFieldVisibility(family: Requirements["family"]): void {
  const show = (sel: string, on: boolean) => {
    const node = el(sel)?.closest<HTMLElement>(".field");
    if (node) node.style.display = on ? "" : "none";
  };
  show("#f-pb-low", family !== "LowPass");
  show("#f-pb-high", family !== "HighPass");
  show("#f-sb-low", family === "LowPass" || family === "BandPass" || family === "BandStop");
  show("#f-sb-high", family !== "LowPass");
  const setLabel = (sel: string, text: string) => {
    const label = el(sel)?.closest<HTMLElement>(".field")?.querySelector("label");
    if (label) label.textContent = text;
  };
  if (family === "LowPass") {
    setLabel("#f-pb-high", "Cut-off (-3 dB), MHz");
    setLabel("#f-sb-low", "Stopband starts at, MHz");
  } else if (family === "HighPass") {
    setLabel("#f-pb-low", "Cut-off (-3 dB), MHz");
    setLabel("#f-sb-high", "Stopband ends at, MHz");
  } else if (family === "BandPass") {
    setLabel("#f-pb-low", "Passband low edge, MHz");
    setLabel("#f-pb-high", "Passband high edge, MHz");
    setLabel("#f-sb-low", "Lower stopband edge, MHz");
    setLabel("#f-sb-high", "Upper stopband edge, MHz");
  } else {
    setLabel("#f-pb-low", "Lower passband top, MHz");
    setLabel("#f-pb-high", "Upper passband bottom, MHz");
    setLabel("#f-sb-low", "Notch low edge, MHz");
    setLabel("#f-sb-high", "Notch high edge, MHz");
  }
}

export function renderDesign(root: HTMLElement): void {
  loadBandsOnce();
  const req = store.project.requirements ?? defaultRequirements();
  const orderOptions = [`<option value="auto"${req.order === null ? " selected" : ""}>Automatic (lowest valid)</option>`];
  for (let n = 1; n <= 12; n += 1) {
    orderOptions.push(`<option value="${n}"${req.order === n ? " selected" : ""}>${n}${n > 10 ? " (not Bessel)" : ""}</option>`);
  }

  root.innerHTML = `
    <div class="page-head">
      <div>
        <h1 class="page-title">Filter designer</h1>
        <div class="page-sub">Lumped-element ladder synthesis for 1 - 432 MHz. The order is chosen numerically from your rejection requirement; every result is simulated as a real two-port with the stated terminations.</div>
      </div>
      <div class="page-actions">
        <button class="btn" id="f-defaults">Defaults</button>
        <button class="btn primary" id="f-synth">${store.busy ? `<span class="spin"></span>` : "Synthesise design"}</button>
      </div>
    </div>
    <div class="grid cols-2">
      <div class="stack">
        <div class="card">
          <div class="card-head"><div class="card-title">Requirement</div><span class="card-note">1 - 432 MHz</span></div>
          <div class="form">
            <div class="field-row">
              ${field(
                "Response",
                `<select id="f-family">${opts(
                  [
                    ["LowPass", "Low-pass"],
                    ["HighPass", "High-pass"],
                    ["BandPass", "Band-pass"],
                    ["BandStop", "Band-stop / notch"],
                  ],
                  req.family,
                )}</select>`,
              )}
              ${field(
                "Approximation",
                `<select id="f-response">${opts(
                  [
                    ["Butterworth", "Butterworth (maximally flat)"],
                    ["ChebyshevI", "Chebyshev I (ripple)"],
                    ["Bessel", "Bessel (flat delay)"],
                  ],
                  req.response,
                )}</select>`,
              )}
            </div>
            ${field(
              "Amateur band preset",
              `<select id="f-band"><option value="">Custom / none</option>${store.bands
                .map((b) => `<option value="${esc(b.id)}">${esc(b.name)} (${mhz(b.low_hz, 2)} - ${mhz(b.high_hz, 2)})</option>`)
                .join("")}</select>`,
              "Presets are coarse starting points: the stopband is placed 1.2 - 1.6 band widths away.",
            )}
            <div class="field-row">
              ${field("Lower edge, MHz", `<input id="f-pb-low" type="number" step="0.0001" value="${fromHz(req.passband_low_hz)}" />`)}
              ${field("Upper edge / cut-off, MHz", `<input id="f-pb-high" type="number" step="0.0001" value="${fromHz(req.passband_high_hz)}" />`)}
            </div>
            <div class="field-row">
              ${field("Stopband edge, MHz", `<input id="f-sb-low" type="number" step="0.0001" value="${fromHz(req.stopband_low_hz)}" />`)}
              ${field("Stopband edge (high), MHz", `<input id="f-sb-high" type="number" step="0.0001" value="${fromHz(req.stopband_high_hz)}" />`)}
            </div>
            <div class="field-row">
              ${field("Rejection, dB", `<input id="f-att" type="number" step="any" min="0.5" max="200" value="${num(req.stopband_attenuation_db, 0)}" />`)}
              ${field("Ripple, dB", `<input id="f-ripple" type="number" step="0.01" min="0.01" max="6" value="${num(req.ripple_db, 2)}" />`)}
            </div>
            <div class="field-row">
              ${field("Source R, ohm", `<input id="f-rs" type="number" step="1" min="1" value="${num(req.rs_ohm, 1)}" />`)}
              ${field("Load R, ohm", `<input id="f-rl" type="number" step="1" min="1" value="${num(req.rl_ohm, 1)}" />`)}
            </div>
            ${field(
              "Order",
              `<select id="f-order">${orderOptions.join("")}</select>`,
              "Automatic picks the lowest order that meets the rejection requirement.",
            )}
          </div>
        </div>
        ${banner(
          "info",
          "Lumped models are valid while the largest element is small compared with a wavelength. Above about 150 MHz, stray capacitance and layout dominate: treat the result as a starting point and measure it.",
        )}
      </div>
      <div class="stack" id="design-results">${designResultsHtml()}</div>
    </div>`;

  const familySelect = qs<HTMLSelectElement>("#f-family");
  familySelect.value = req.family;
  familySelect.addEventListener("change", () => {
    const family = familySelect.value as Requirements["family"];
    setFieldVisibility(family);
    if (family === "BandPass" || family === "BandStop") {
      const low = qs<HTMLInputElement>("#f-pb-low");
      const high = qs<HTMLInputElement>("#f-pb-high");
      const sbLow = qs<HTMLInputElement>("#f-sb-low");
      const sbHigh = qs<HTMLInputElement>("#f-sb-high");
      const lo = toHz(low.value) ?? 14e6;
      const hi = toHz(high.value) || lo * 1.05;
      if (family === "BandPass") {
        low.value = fromHz(lo);
        high.value = fromHz(hi);
        sbLow.value = fromHz(lo * 0.82);
        sbHigh.value = fromHz(hi * 1.22);
      } else {
        low.value = fromHz(lo * 0.98);
        high.value = fromHz(hi * 1.02);
        sbLow.value = fromHz(lo);
        sbHigh.value = fromHz(hi);
      }
    }
  });
  setFieldVisibility(req.family);

  qs<HTMLSelectElement>("#f-band").addEventListener("change", (event) => {
    const id = (event.target as HTMLSelectElement).value;
    const band = store.bands.find((b) => b.id === id);
    if (!band) return;
    const next = applyBand(band, qs<HTMLSelectElement>("#f-family").value as Requirements["family"]);
    qs<HTMLInputElement>("#f-pb-low").value = fromHz(next.passband_low_hz);
    qs<HTMLInputElement>("#f-pb-high").value = fromHz(next.passband_high_hz);
    qs<HTMLInputElement>("#f-sb-low").value = fromHz(next.stopband_low_hz);
    qs<HTMLInputElement>("#f-sb-high").value = fromHz(next.stopband_high_hz);
    qs<HTMLInputElement>("#f-att").value = String(next.stopband_attenuation_db);
    setToast(`Band preset: ${band.name}.`, "info");
  });

  qs<HTMLButtonElement>("#f-defaults").addEventListener("click", () => {
    const d = defaultRequirements();
    qs<HTMLSelectElement>("#f-family").value = d.family;
    qs<HTMLSelectElement>("#f-response").value = d.response;
    qs<HTMLInputElement>("#f-pb-low").value = fromHz(d.passband_low_hz);
    qs<HTMLInputElement>("#f-pb-high").value = fromHz(d.passband_high_hz);
    qs<HTMLInputElement>("#f-sb-low").value = fromHz(d.stopband_low_hz);
    qs<HTMLInputElement>("#f-sb-high").value = fromHz(d.stopband_high_hz);
    qs<HTMLInputElement>("#f-att").value = String(d.stopband_attenuation_db);
    qs<HTMLInputElement>("#f-ripple").value = String(d.ripple_db);
    qs<HTMLSelectElement>("#f-order").value = "auto";
    store.sweep = { start_hz: 1e6, stop_hz: 60e6, points: 401 };
    setFieldVisibility(d.family);
  });

  qs<HTMLButtonElement>("#f-synth").addEventListener("click", () => void runPipeline());

  el("#res-schematic")?.addEventListener("click", () => {
    store.view = "schematic";
    refresh();
  });
}

async function runPipeline(): Promise<void> {
  const req = readDesignForm();
  if (!req) return;
  store.project.requirements = req;
  store.busy = "synthesise";
  refresh();
  try {
    const synth = await call<Synthesis>("synthesize", { req });
    store.synthesis = synth;
    store.project.synthesis = synth;
    store.realized = null;
    store.simulation = null;
    store.analysis = null;
    store.power = null;
    store.comparison = null;
    store.tuning = null;
    store.selectedBranch = synth.network.branches[0] ?? null;
    addRevision(
      "Design",
      `${responseLabel(req.response)} ${familyLabel(req.family)}, order ${synth.order}${
        synth.meets_spec ? "" : " (below specification)"
      }`,
    );

    const realized = await call<RealizedDesign>("realize_design", {
      synth,
      options: store.realize,
    });
    store.realized = realized;
    store.project.realized = realized;
    store.selectedBranch = realized.network.branches[0] ?? store.selectedBranch;
    const sweep = await call<Sweep>("simulate_response", { network: realized.network, req });
    store.simulation = sweep;
    store.idealSweep = await call<Sweep>("simulate", { network: synth.network, sweep: synth.sweep });
    touchProject();
    setToast(
      synth.meets_spec
        ? `Order ${synth.order} design meets the specification.`
        : `Design produced, but it does not meet the specification. See the notices.`,
      synth.meets_spec ? "good" : "bad",
    );
  } catch (error) {
    setToast(errorText(error), "bad");
  } finally {
    store.busy = null;
    refresh();
  }
}

// ---------------------------------------------------------------------------
// Components
// ---------------------------------------------------------------------------

let componentTab: "build" | "inductor" | "cores" | "inventory" = "build";

function buildTabHtml(): string {
  const realized = store.realized;
  const tabs = `
    <div class="tabs">
      ${tabButton("build", "Build list")}
      ${tabButton("inductor", "Inductor design")}
      ${tabButton("cores", `Core library`)}
      ${tabButton("inventory", "Inventory")}
    </div>`;

  if (!realized) {
    return `${tabs}<div class="card"><div class="empty">Synthesise a design first: the build list is generated from the chosen network.</div></div>`;
  }

  const rows = realized.network.branches.map((b) => {
    const chosen = realized.chosen.find((c) => c.designator === b.designator);
    const part = b.part;
    return [
      `<b>${esc(b.designator)}</b>`,
      `<span class="tag">${esc(b.placement === "Series" ? "series" : "shunt")}</span>`,
      esc(elementLabel(b.kind)),
      `<span class="mono">${esc(elementValue(b))}</span>`,
      chosen
        ? `<span class="mono ${Math.abs(chosen.error_pct) <= 2 ? "good" : Math.abs(chosen.error_pct) <= 6 ? "warn" : "bad"}">${pct(
            chosen.error_pct,
          )}</span>`
        : "--",
      part
        ? `<span class="tiny">${esc(part.label || part.combo)}<br /><span class="dim">${esc(part.provenance)}</span></span>`
        : `<span class="dim tiny">ideal</span>`,
    ];
  });

  return `${tabs}
    <div class="grid cols-2">
      <div class="stack">
        <div class="card">
          <div class="card-head"><div class="card-title">Selection rules</div></div>
          <div class="form">
            <div class="field-row">
              ${field(
                "Capacitor series",
                `<select id="r-series">${opts(
                  [
                    ["E6", "E6"],
                    ["E12", "E12"],
                    ["E24", "E24 (5 %)"],
                    ["E48", "E48"],
                    ["E96", "E96 (1 %)"],
                  ],
                  store.realize.series,
                )}</select>`,
              )}
              ${field("Search window, %", `<input id="r-window" type="number" min="1" max="80" step="1" value="${num(store.realize.tolerance_frac * 100, 0)}" />`)}
            </div>
            <div class="field-row">
              ${field("Capacitor tolerance, %", `<input id="r-ctol" type="number" min="0.1" max="20" step="0.1" value="${num(store.realize.capacitor_tolerance_pct, 1)}" />`)}
              ${field("Inductor tolerance, %", `<input id="r-ltol" type="number" min="0.1" max="20" step="0.1" value="${num(store.realize.inductor_tolerance_pct, 1)}" />`)}
            </div>
            <label class="check"><input id="r-combos" type="checkbox" ${store.realize.allow_combinations ? "checked" : ""} /> Allow two-part combinations</label>
            <label class="check"><input id="r-optimize" type="checkbox" ${store.realize.optimize ? "checked" : ""} /> Optimise against the response, not only each value</label>
            <label class="check"><input id="r-roundl" type="checkbox" ${store.realize.round_inductors ? "checked" : ""} /> Snap inductors to E-series too</label>
            <div class="row">
              <button class="btn primary" id="r-apply">${store.busy ? `<span class="spin"></span>` : "Re-select parts"}</button>
              <span class="tiny dim">Windable inductors keep their exact value by default.</span>
            </div>
          </div>
        </div>
        ${notesBlock(realized.warnings, [])}
      </div>
      <div class="stack">
        <div class="card">
          <div class="card-head">
            <div class="card-title">Build list</div>
            <div class="row">
              <button class="btn small" id="b-csv">CSV</button>
              <button class="btn small" id="b-sch">Schematic</button>
            </div>
          </div>
          ${table(["Ref", "Placement", "Element", "Value", "Error", "Part"], rows)}
          ${realized.deviations.length ? `<div class="section-sep"></div><ul class="list tiny">${realized.deviations
            .map((d) => `<li>${esc(d)}</li>`)
            .join("")}</ul>` : ""}
        </div>
        <div class="card">
          <div class="card-head"><div class="card-title">Selected part details</div></div>
          <div id="b-detail">${branchDetailHtml(store.selectedBranch)}</div>
        </div>
      </div>
    </div>`;
}

function tabButton(id: string, label: string): string {
  return `<button class="tab ${componentTab === id ? "active" : ""}" data-tab="${id}">${esc(label)}</button>`;
}

function branchDetailHtml(branch: Branch | null): string {
  if (!branch) return `<div class="empty">Select a component in the schematic or the build list.</div>`;
  const rows = branchDetails(branch);
  return `<div class="row" style="margin-bottom:8px"><b class="mono">${esc(branch.designator)}</b>
      <span class="tag">${esc(elementLabel(branch.kind))}</span>
      <span class="tag">${esc(branch.placement)}</span></div>
    ${rows.length ? kv(rows) : `<div class="dim">Ideal element, no part selected.</div>`}
    ${branch.note ? `<div class="section-sep"></div><div class="tiny dim">${esc(branch.note)}</div>` : ""}`;
}

function inductorTabHtml(): string {
  const cores = store.cores.cores;
  const plan = store.winding;
  return `
    <div class="tabs">${tabButton("build", "Build list")}${tabButton("inductor", "Inductor design")}${tabButton("cores", "Core library")}${tabButton("inventory", "Inventory")}</div>
    <div class="grid cols-2">
      <div class="stack">
        <div class="card">
          <div class="card-head"><div class="card-title">Toroid winding</div><span class="card-note">${cores.length} cores in library</span></div>
          <div class="form">
            ${field(
              "Core",
              `<select id="i-core"><option value="">Choose a core...</option>${cores
                .map((c) => `<option value="${esc(c.id)}">${esc(c.id)} - ${esc(c.name || c.material)}</option>`)
                .join("")}</select>`,
              cores.length ? "Only cores you have entered are listed." : "Add a core in the Core library tab first.",
            )}
            <div class="field-row">
              ${field("Target inductance, nH", `<input id="i-target" type="number" step="1" value="1000" />`)}
              ${field("Frequency, MHz", `<input id="i-freq" type="number" step="0.1" value="14" />`)}
            </div>
            ${field("Wire diameter, mm", `<input id="i-wire" type="number" step="0.01" value="0.5" />`)}
            <button class="btn primary" id="i-design">Design winding</button>
          </div>
        </div>
        <div class="card">
          <div class="card-head"><div class="card-title">Air-core solenoid</div></div>
          <div class="form">
            <div class="field-row">
              ${field("Diameter, mm", `<input id="a-dia" type="number" step="0.5" value="12" />`)}
              ${field("Winding length, mm", `<input id="a-len" type="number" step="0.5" value="20" />`)}
            </div>
            <div class="field-row">
              ${field("Target, nH", `<input id="a-target" type="number" step="1" value="500" />`)}
              ${field("Frequency, MHz", `<input id="a-freq" type="number" step="0.1" value="14" />`)}
            </div>
            ${field("Wire diameter, mm", `<input id="a-wire" type="number" step="0.01" value="0.8" />`)}
            <button class="btn" id="a-design">Design air-core coil</button>
          </div>
        </div>
      </div>
      <div class="card">
        <div class="card-head"><div class="card-title">Winding plan</div></div>
        ${
          plan
            ? `<div class="row" style="margin-bottom:10px">
                 <span class="big-num">${num(plan.turns_whole, 0)}</span>
                 <span class="dim">turns on ${esc(plan.core_name ?? "the selected core")}</span>
               </div>
               ${kv([
                 ["Target", ind(plan.target_h)],
                 ["Actual", ind(plan.actual_h)],
                 ["Error", pct(plan.error_pct, 2)],
                 ["Wire length", `${num(plan.wire_length_m * 100, 1)} cm`],
                 ...(plan.wire_awg ? ([["Wire gauge", `AWG ${num(plan.wire_awg, 0)}`]] as Array<[string, string]>) : []),
                 ...(plan.r_dc_ohm ? ([["DC resistance", `${num(plan.r_dc_ohm, 3)} \u03a9`]] as Array<[string, string]>) : []),
                 ...(plan.q_estimate ? ([["Q (estimate)", num(plan.q_estimate, 1)]] as Array<[string, string]>) : []),
                 ...(plan.srf_hz_estimate ? ([["Self-resonance (estimate)", hz(plan.srf_hz_estimate, 3)]] as Array<[string, string]>) : []),
               ])}
               ${plan.warnings.length ? `<div class="section-sep"></div>${notesBlock(plan.warnings, [])}` : ""}
               ${plan.notes.length ? `<div class="section-sep"></div>${notesBlock([], plan.notes)}` : ""}
               <div class="section-sep"></div>
               <div class="pre">${esc(plan.guidance)}</div>`
            : `<div class="empty">Design a winding to see turns, wire length, resistance and a Q estimate.</div>`
        }
      </div>
    </div>`;
}

function coresTabHtml(): string {
  const lib = store.cores;
  return `
    <div class="tabs">${tabButton("build", "Build list")}${tabButton("inductor", "Inductor design")}${tabButton("cores", "Core library")}${tabButton("inventory", "Inventory")}</div>
    <div class="grid cols-2">
      <div class="card">
        <div class="card-head"><div class="card-title">Cores</div><span class="card-note">${lib.cores.length} stored</span></div>
        ${
          lib.cores.length
            ? table(
                ["Id", "Material", "AL nH/N\u00b2", "Ae mm\u00b2", "Bsat mT", "Source"],
                lib.cores.map((c) => [
                  `<b>${esc(c.id)}</b><br /><span class="dim tiny">${esc(c.name)}</span>`,
                  esc(c.material),
                  c.al_nh_per_turn2 === null ? "--" : num(c.al_nh_per_turn2, 2),
                  c.ae_mm2 === null ? "--" : num(c.ae_mm2, 2),
                  c.b_sat_mt === null ? "--" : num(c.b_sat_mt, 0),
                  `<span class="tag">${esc(c.provenance)}</span>`,
                ]),
              )
            : `<div class="empty">No cores stored. No manufacturer data is bundled: enter your own core and its source.</div>`
        }
        <div class="section-sep"></div>
        <div class="tiny dim">The application ships without manufacturer core data on purpose. Every core you enter is marked with its provenance, so a design never presents an unverified value as catalogue data.</div>
      </div>
      <div class="card">
        <div class="card-head"><div class="card-title">Add or update a core</div></div>
        <div class="form">
          <div class="field-row">
            ${field("Id", `<input id="c-id" type="text" placeholder="T37-2" />`)}
            ${field("Material", `<input id="c-material" type="text" placeholder="carbonyl iron" />`)}
          </div>
          <div class="field-row">
            ${field("Name", `<input id="c-name" type="text" placeholder="FT37-43" />`)}
            ${field(
              "Kind",
              `<select id="c-kind">${opts(
                [
                  ["PowderedIronToroid", "Powdered iron toroid"],
                  ["FerriteToroid", "Ferrite toroid"],
                  ["Air", "Air"],
                  ["Unknown", "Unknown"],
                ],
                "PowderedIronToroid",
              )}</select>`,
            )}
          </div>
          <div class="field-row">
            ${field("AL, nH/N\u00b2", `<input id="c-al" type="number" step="0.1" />`)}
            ${field("Ae, mm\u00b2", `<input id="c-ae" type="number" step="0.1" />`)}
          </div>
          <div class="field-row">
            ${field("Bsat, mT", `<input id="c-bsat" type="number" step="1" />`)}
            ${field(
              "Provenance",
              `<select id="c-prov">${opts(
                [
                  ["UserEntered", "User entered"],
                  ["ManufacturerDatasheet", "Manufacturer datasheet"],
                  ["Measured", "Measured"],
                  ["Example", "Example value"],
                  ["Unverified", "Unverified"],
                ],
                "UserEntered",
              )}</select>`,
            )}
          </div>
          ${field("Source", `<input id="c-source" type="text" placeholder="Datasheet revision, measurement, URL..." />`)}
          <div class="row">
            <button class="btn primary" id="c-save">Save core</button>
            <button class="btn danger" id="c-delete">Delete selected id</button>
          </div>
        </div>
      </div>
    </div>`;
}

function inventoryTabHtml(): string {
  const inv = store.inventory;
  return `
    <div class="tabs">${tabButton("build", "Build list")}${tabButton("inductor", "Inductor design")}${tabButton("cores", "Core library")}${tabButton("inventory", "Inventory")}</div>
    <div class="grid cols-2">
      <div class="card">
        <div class="card-head"><div class="card-title">Your parts</div><span class="card-note">${inv.items.length} items</span></div>
        ${
          inv.items.length
            ? table(
                ["Id", "Kind", "Value", "Qty", "Tolerance", "Provenance"],
                inv.items.map((i) => [
                  `<b>${esc(i.id)}</b><br /><span class="dim tiny">${esc(i.label)}</span>`,
                  `<span class="tag">${esc(i.kind)}</span>`,
                  i.value === null
                    ? "--"
                    : i.kind === "Capacitor"
                      ? cap(i.value)
                      : i.kind === "Inductor"
                        ? ind(i.value)
                        : `${num(i.value, 1)} \u03a9`,
                  String(i.quantity),
                  i.tolerance_pct === null ? "--" : `${num(i.tolerance_pct, 1)} %`,
                  `<span class="tag">${esc(i.provenance)}</span>`,
                ]),
              )
            : `<div class="empty">The inventory is empty. Add the parts you actually own; the selector uses them for capacitors.</div>`
        }
      </div>
      <div class="card">
        <div class="card-head"><div class="card-title">Add or update an item</div></div>
        <div class="form">
          <div class="field-row">
            ${field("Id", `<input id="v-id" type="text" placeholder="C-100p-500V" />`)}
            ${field(
              "Kind",
              `<select id="v-kind">${opts(
                [
                  ["Capacitor", "Capacitor"],
                  ["Inductor", "Inductor"],
                  ["Resistor", "Resistor"],
                  ["Core", "Core"],
                  ["Connector", "Connector"],
                  ["Other", "Other"],
                ],
                "Capacitor",
              )}</select>`,
            )}
          </div>
          ${field("Label", `<input id="v-label" type="text" placeholder="100 pF 500 V C0G 1206" />`)}
          <div class="field-row">
            ${field("Value", `<input id="v-value" type="number" step="any" />`)}
            ${field(
              "Unit",
              `<select id="v-unit">${opts(
                [
                  ["pF", "pF"],
                  ["nF", "nF"],
                  ["uF", "uF"],
                  ["nH", "nH"],
                  ["uH", "uH"],
                  ["ohm", "ohm"],
                ],
                "pF",
              )}</select>`,
            )}
          </div>
          <div class="field-row">
            ${field("Quantity", `<input id="v-qty" type="number" step="1" min="0" value="1" />`)}
            ${field("Tolerance, %", `<input id="v-tol" type="number" step="0.1" value="5" />`)}
          </div>
          <div class="field-row">
            ${field("Voltage, V", `<input id="v-volt" type="number" step="1" placeholder="optional" />`)}
            ${field(
              "Technology",
              `<select id="v-tech">${opts(
                [
                  ["C0g", "C0G/NP0"],
                  ["SilverMica", "Silver mica"],
                  ["Porcelain", "Porcelain"],
                  ["RfCeramic", "RF ceramic"],
                  ["Film", "Film"],
                  ["X7r", "X7R"],
                  ["Unknown", "Unknown"],
                ],
                "C0g",
              )}</select>`,
            )}
          </div>
          ${field("Source", `<input id="v-source" type="text" placeholder="Where it came from" />`)}
          <div class="row">
            <button class="btn primary" id="v-save">Save item</button>
            <button class="btn danger" id="v-delete">Delete selected id</button>
          </div>
        </div>
      </div>
    </div>`;
}

export function renderComponents(root: HTMLElement): void {
  const body =
    componentTab === "build"
      ? buildTabHtml()
      : componentTab === "inductor"
        ? inductorTabHtml()
        : componentTab === "cores"
          ? coresTabHtml()
          : inventoryTabHtml();

  root.innerHTML = `
    <div class="page-head">
      <div>
        <h1 class="page-title">Components</h1>
        <div class="page-sub">Standard values, build list, winding design and the parts you own. A design is only useful if it can be built from real components.</div>
      </div>
      <div class="page-actions">
        <button class="btn" id="c-schematic">Open schematic</button>
      </div>
    </div>
    ${body}`;

  qsa<HTMLElement>("[data-tab]").forEach((btn) => {
    btn.addEventListener("click", () => {
      componentTab = btn.dataset["tab"] as typeof componentTab;
      refresh();
    });
  });
  el("#c-schematic")?.addEventListener("click", () => {
    store.view = "schematic";
    refresh();
  });

  if (componentTab === "build") {
    el("#r-apply")?.addEventListener("click", () => void applyRealize());
    el("#b-sch")?.addEventListener("click", () => {
      store.view = "schematic";
      refresh();
    });
    el("#b-csv")?.addEventListener("click", () => {
      const text = buildListCsv();
      void pickSaveFile("build-list.csv", ["csv"], text, "CSV").catch((e) => setToast(errorText(e), "bad"));
    });
    qsa<HTMLTableRowElement>("tbody tr").forEach((row) => {
      const ref = row.querySelector("b")?.textContent?.trim();
      if (!ref) return;
      row.style.cursor = "pointer";
      row.addEventListener("click", () => {
        const branch = store.realized?.network.branches.find((b) => b.designator === ref);
        if (!branch) return;
        store.selectedBranch = branch;
        const detail = el("#b-detail");
        if (detail) detail.innerHTML = branchDetailHtml(branch);
      });
    });
  }

  if (componentTab === "inductor") {
    el("#i-design")?.addEventListener("click", () => void designWinding());
    el("#a-design")?.addEventListener("click", () => void designAirCore());
  }

  if (componentTab === "cores") {
    el("#c-save")?.addEventListener("click", () => void saveCore());
    el("#c-delete")?.addEventListener("click", () => void deleteCore());
  }

  if (componentTab === "inventory") {
    el("#v-save")?.addEventListener("click", () => void saveInventory());
    el("#v-delete")?.addEventListener("click", () => void deleteInventory());
  }
}

function buildListCsv(): string {
  const realized = store.realized;
  if (!realized) return "reference,placement,element,ideal,chosen,error_pct,built_from\n";
  const lines = ["reference,placement,element,ideal,chosen,error_pct,built_from"];
  for (const b of realized.network.branches) {
    const c = realized.chosen.find((x) => x.designator === b.designator);
    lines.push(
      [
        b.designator,
        b.placement,
        b.kind,
        elementValue(b).replace(/,/g, ";"),
        c ? `${c.chosen_value.toPrecision(6)} ${c.unit}` : "",
        c ? c.error_pct.toFixed(2) : "",
        (b.part?.label ?? "").replace(/,/g, ";"),
      ].join(","),
    );
  }
  return `${lines.join("\n")}\n`;
}

async function applyRealize(): Promise<void> {
  const synth = store.synthesis;
  if (!synth) {
    setToast("Synthesise a design first.", "bad");
    return;
  }
  const options: RealizeOptions = {
    series: qs<HTMLSelectElement>("#r-series").value as RealizeOptions["series"],
    capacitor_tolerance_pct: Number(qs<HTMLInputElement>("#r-ctol").value),
    inductor_tolerance_pct: Number(qs<HTMLInputElement>("#r-ltol").value),
    tolerance_frac: Number(qs<HTMLInputElement>("#r-window").value) / 100,
    allow_combinations: qs<HTMLInputElement>("#r-combos").checked,
    optimize: qs<HTMLInputElement>("#r-optimize").checked,
    max_passes: 3,
    round_inductors: qs<HTMLInputElement>("#r-roundl").checked,
  };
  store.realize = options;
  store.busy = "realise";
  refresh();
  try {
    const realized = await call<RealizedDesign>("realize_design", { synth, options });
    store.realized = realized;
    store.project.realized = realized;
    store.project.settings.realize = options;
    const req = synth.requirements;
    const sweep = await call<Sweep>("simulate_response", { network: realized.network, req });
    store.simulation = sweep;
    store.idealSweep = await call<Sweep>("simulate", { network: synth.network, sweep: synth.sweep });
    store.analysis = null;
    addRevision(
      "Parts",
      `${options.series} values, ${realized.meets_spec ? "meets" : "does not meet"} the specification`,
      realized.chosen.map((c) => `${c.designator}: ${c.chosen_value.toPrecision(5)} ${c.unit}`),
    );
    setToast(
      realized.meets_spec ? "Parts selected; the design still meets the specification." : "Parts selected, but the design is short of specification.",
      realized.meets_spec ? "good" : "bad",
    );
  } catch (error) {
    setToast(errorText(error), "bad");
  } finally {
    store.busy = null;
    refresh();
  }
}

async function designWinding(): Promise<void> {
  const coreId = qs<HTMLSelectElement>("#i-core").value;
  if (!coreId) {
    setToast("Choose a core first.", "bad");
    return;
  }
  const target = Number(qs<HTMLInputElement>("#i-target").value) * 1e-9;
  const freq = (toHz(qs<HTMLInputElement>("#i-freq").value) ?? 0) || 1e6;
  const wireText = qs<HTMLInputElement>("#i-wire").value;
  // The field is in millimetres, which is what the command expects.
  const wire = wireText ? Number(wireText) : null;
  try {
    const plan = await call<WindingPlan>("design_inductor", {
      core_id: coreId,
      target_h: target,
      f_hz: freq,
      wire_mm: wire,
    });
    store.winding = plan;
    const id = qs<HTMLSelectElement>("#i-core").value;
    if (!store.project.settings.core_ids.includes(id)) store.project.settings.core_ids.push(id);
    refresh();
  } catch (error) {
    setToast(errorText(error), "bad");
  }
}

async function designAirCore(): Promise<void> {
  const dia = Number(qs<HTMLInputElement>("#a-dia").value);
  const len = Number(qs<HTMLInputElement>("#a-len").value);
  const target = Number(qs<HTMLInputElement>("#a-target").value) * 1e-9;
  const freq = (toHz(qs<HTMLInputElement>("#a-freq").value) ?? 0) || 1e6;
  const wire = Number(qs<HTMLInputElement>("#a-wire").value);
  try {
    const plan = await call<WindingPlan>("design_air_core", {
      diameter_mm: dia,
      length_mm: len,
      target_h: target,
      f_hz: freq,
      wire_mm: wire,
    });
    store.winding = plan;
    store.project.settings.air_core_coil_mm = [dia, len, wire];
    refresh();
  } catch (error) {
    setToast(errorText(error), "bad");
  }
}

async function saveCore(): Promise<void> {
  const id = qs<HTMLInputElement>("#c-id").value.trim();
  if (!id) {
    setToast("A core needs an id.", "bad");
    return;
  }
  const numOrNull = (v: string) => (v.trim() === "" ? null : Number(v));
  const core: Core = {
    id,
    name: qs<HTMLInputElement>("#c-name").value.trim(),
    kind: qs<HTMLSelectElement>("#c-kind").value as Core["kind"],
    material: qs<HTMLInputElement>("#c-material").value.trim(),
    al_nh_per_turn2: numOrNull(qs<HTMLInputElement>("#c-al").value),
    ae_mm2: numOrNull(qs<HTMLInputElement>("#c-ae").value),
    le_mm: null,
    od_mm: null,
    id_mm: null,
    height_mm: null,
    mu_i: null,
    b_sat_mt: numOrNull(qs<HTMLInputElement>("#c-bsat").value),
    min_freq_hz: null,
    max_freq_hz: null,
    provenance: qs<HTMLSelectElement>("#c-prov").value as Core["provenance"],
    source: qs<HTMLInputElement>("#c-source").value.trim() || null,
    notes: null,
  };
  try {
    const lib = await call<CoreLibrary>("save_core", { core });
    store.cores = lib;
    setToast(`Core ${id} saved.`, "good");
    refresh();
  } catch (error) {
    setToast(errorText(error), "bad");
  }
}

async function deleteCore(): Promise<void> {
  const id = qs<HTMLInputElement>("#c-id").value.trim();
  if (!id) {
    setToast("Type the id of the core to delete.", "bad");
    return;
  }
  try {
    const lib = await call<CoreLibrary>("delete_core", { id });
    store.cores = lib;
    setToast(`Core ${id} deleted.`, "good");
    refresh();
  } catch (error) {
    setToast(errorText(error), "bad");
  }
}

async function saveInventory(): Promise<void> {
  const id = qs<HTMLInputElement>("#v-id").value.trim();
  if (!id) {
    setToast("An inventory item needs an id.", "bad");
    return;
  }
  const valueText = qs<HTMLInputElement>("#v-value").value.trim();
  const unit = qs<HTMLSelectElement>("#v-unit").value;
  const scale = unit === "pF" ? 1e-12 : unit === "nF" ? 1e-9 : unit === "uF" ? 1e-6 : unit === "nH" ? 1e-9 : unit === "uH" ? 1e-6 : 1;
  const kind = qs<HTMLSelectElement>("#v-kind").value as InventoryItem["kind"];
  const item: InventoryItem = {
    id,
    kind,
    label: qs<HTMLInputElement>("#v-label").value.trim() || id,
    value: valueText === "" ? null : Number(valueText) * scale,
    quantity: Number(qs<HTMLInputElement>("#v-qty").value) || 0,
    tolerance_pct: Number(qs<HTMLInputElement>("#v-tol").value) || null,
    voltage_v: qs<HTMLInputElement>("#v-volt").value ? Number(qs<HTMLInputElement>("#v-volt").value) : null,
    technology: qs<HTMLSelectElement>("#v-tech").value as InventoryItem["technology"],
    provenance: "UserEntered",
    source: qs<HTMLInputElement>("#v-source").value.trim() || null,
    notes: null,
    attributes: {},
  };
  try {
    const inv = await call<Inventory>("save_inventory_item", { item });
    store.inventory = inv;
    setToast(`Item ${id} saved.`, "good");
    refresh();
  } catch (error) {
    setToast(errorText(error), "bad");
  }
}

async function deleteInventory(): Promise<void> {
  const id = qs<HTMLInputElement>("#v-id").value.trim();
  if (!id) {
    setToast("Type the id of the item to delete.", "bad");
    return;
  }
  try {
    const inv = await call<Inventory>("delete_inventory_item", { id });
    store.inventory = inv;
    setToast(`Item ${id} deleted.`, "good");
    refresh();
  } catch (error) {
    setToast(errorText(error), "bad");
  }
}

// ---------------------------------------------------------------------------
// Schematic
// ---------------------------------------------------------------------------

export function renderSchematicView(root: HTMLElement): void {
  const network = store.realized?.network ?? store.synthesis?.network ?? null;
  if (!network) {
    root.innerHTML = `<div class="page-head"><div><h1 class="page-title">Schematic</h1></div></div>
      <div class="card"><div class="empty">Synthesise a design to draw its ladder.</div></div>`;
    return;
  }
  const svg = renderSchematic(network);
  const selected =
    store.selectedBranch ?? network.branches.find((b) => b.designator === store.selectedBranch?.designator) ?? network.branches[0] ?? null;

  root.innerHTML = `
    <div class="page-head">
      <div>
        <h1 class="page-title">Schematic</h1>
        <div class="page-sub">The realisable ladder, series elements on the signal line and shunt elements to ground. Click a component for its values.</div>
      </div>
      <div class="page-actions">
        <button class="btn" id="s-svg">Export SVG</button>
        <button class="btn" id="s-csv">Export values</button>
      </div>
    </div>
    <div class="grid cols-2">
      <div class="stack">
        <div class="schematic-wrap" id="s-wrap">${svg}</div>
        <div class="card tight">
          ${statsRow([
            ["Elements", String(network.branches.length)],
            ["Source", `${num(network.rs_ohm, 1)} \u03a9`],
            ["Load", `${num(network.rl_ohm, 1)} \u03a9`],
            ["Transformer", network.transformer_ratio === null ? "none" : `${num(network.transformer_ratio, 3)}:1`],
          ])}
        </div>
      </div>
      <div class="stack">
        <div class="card">
          <div class="card-head">
            <div class="card-title">Component</div>
            <select id="s-select" style="max-width:150px">${network.branches
              .map((b) => `<option value="${esc(b.designator)}"${b.designator === selected?.designator ? " selected" : ""}>${esc(b.designator)}</option>`)
              .join("")}</select>
          </div>
          <div id="s-detail">${branchDetailHtml(selected)}</div>
        </div>
        ${banner(
          "info",
          "Ground is the common reference for every shunt element. At VHF keep each shunt return short and separate; the model does not include layout inductance.",
        )}
      </div>
    </div>`;

  const select = el<HTMLSelectElement>("#s-select");
  const detail = el("#s-detail");
  const show = (designator: string) => {
    const branch = network.branches.find((b) => b.designator === designator) ?? null;
    store.selectedBranch = branch;
    if (detail) detail.innerHTML = branchDetailHtml(branch);
    if (select) select.value = designator;
  };
  qsa<SVGGElement>(".sch-part").forEach((g) => {
    g.addEventListener("click", () => {
      const designator = g.dataset["designator"];
      if (designator) show(designator);
    });
  });
  select?.addEventListener("change", () => show(select.value));

  el("#s-svg")?.addEventListener("click", () => {
    void pickSaveFile("schematic.svg", ["svg"], svg, "SVG").catch((e) => setToast(errorText(e), "bad"));
  });
  el("#s-csv")?.addEventListener("click", () => {
    const text = buildListCsv();
    void pickSaveFile("values.csv", ["csv"], text, "CSV").catch((e) => setToast(errorText(e), "bad"));
  });
}
