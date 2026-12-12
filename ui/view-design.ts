// Projects, designer, component selection and schematic views.

import { call, isTauri } from "./api";
import { designFilter, realiseDesign } from "./design-action";
import {
  cap,
  cutoffHz,
  si,
  dateOf,
  db,
  elementLabel,
  elementValue,
  esc,
  extLink,
  familyLabel,
  hz,
  ind,
  mhz,
  num,
  pct,
  responseLabel,
  sourceHost,
} from "./format";
import { pickOpenFile, pickOpenPath, pickSaveFile } from "./files";
import { branchDetails, renderSchematic } from "./schematic";
import {
  addRevision,
  bandRequirements,
  coaxRequestFromDesign,
  defaultCoaxRequest,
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
  ChosenPart,
  Core,
  CoreCatalogLoad,
  CoreLibrary,
  Inventory,
  InventoryItem,
  Part,
  PartChoice,
  Project,
  RealizeOptions,
  Requirements,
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
  statsRow,
  table,
  toHz,
} from "./ui";

function el<T extends HTMLElement = HTMLElement>(selector: string): T | null {
  return document.querySelector<T>(selector);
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

/** Folder of the last project file saved or opened in this session. */
let lastProjectDir: string | null = null;

/** Parent folder of a file path, or null for a bare name. */
function parentDir(path: string): string | null {
  const cut = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  if (cut <= 0) return null;
  const dir = path.slice(0, cut);
  return /^[a-zA-Z]:$/.test(dir) ? `${dir}\\` : dir;
}

/** Adopt a project file exactly as load_project returns it. */
function applyProject(parsed: Project): void {
  store.project = parsed;
  store.synthesis = parsed.synthesis;
  store.realized = parsed.realized;
  store.coax = parsed.coax ?? null;
  store.coaxTuning = null;
  store.coaxRequest = parsed.coax ? coaxRequestFromDesign(parsed.coax) : defaultCoaxRequest();
  store.simulation = null;
  store.analysis = null;
  store.power = parsed.power_report;
  store.comparison = null;
  store.tuning = null;
  store.measurement = parsed.measurements[0] ?? null;
  if (parsed.settings?.realize) store.realize = parsed.settings.realize;
  store.view = parsed.coax && !parsed.synthesis ? "coax" : "design";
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
          ${p.requirements ? requirementSummary(p.requirements) : p.coax ? `<div class="empty">Coax stub filter: ${p.coax.filter.stubs.length} stubs on ${esc(p.coax.filter.cable_label)}.</div>` : `<div class="empty">No requirements yet.</div>`}
          <div class="section-sep"></div>
          ${
            store.synthesis
              ? `<div class="row"><span class="tag amber">order ${store.synthesis.order}</span>
                 <span class="tag">${esc(responseLabel(store.synthesis.requirements.response))}</span>
                 <span class="tag">${esc(familyLabel(store.synthesis.requirements.family))}</span>
                 <span class="spacer"></span>
                 <button class="btn small" id="prj-goto">Open designer</button></div>`
              : p.coax
                ? `<div class="row"><span class="tag amber">coax</span>
                   <span class="tag">${p.coax.filter.stubs.length} stub${p.coax.filter.stubs.length === 1 ? "" : "s"}</span>
                   <span class="tag">${esc(p.coax.filter.source)}</span>
                   <span class="spacer"></span>
                   <button class="btn small" id="prj-goto-coax">Open coax stubs</button></div>`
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
  el("#prj-goto-coax")?.addEventListener("click", () => {
    store.view = "coax";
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
      coax: null,
      coaxTuning: null,
      coaxRequest: defaultCoaxRequest(),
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
        await pickSaveFile(file, ["json"], JSON.stringify(store.project, null, 2), "RF Filter Workbench project");
        setToast("Project downloaded. The desktop application writes it with save_project.", "info");
        return;
      }
      const path = await pickSaveFile(file, ["json"], null, "RF Filter Workbench project", lastProjectDir);
      if (!path) return;
      const saved = await call<string>("save_project", { project: store.project, path });
      lastProjectDir = parentDir(saved) ?? lastProjectDir;
      setToast(`Project saved: ${saved}`, "good");
    } catch (error) {
      setToast(errorText(error), "bad");
    }
  });

  el("#prj-open")?.addEventListener("click", async () => {
    try {
      if (isTauri) {
        // load_project owns the format: schema check and migration stay in the engine.
        const path = await pickOpenPath(["json"], "RF Filter Workbench project");
        if (!path) return;
        const loaded = await call<Project>("load_project", { path });
        lastProjectDir = parentDir(path) ?? lastProjectDir;
        applyProject(loaded);
        setToast(`Opened ${path.split(/[\\/]/).pop() ?? path}.`, "good");
        return;
      }
      const file = await pickOpenFile(["json"], "RF Filter Workbench project");
      if (!file) return;
      const parsed = JSON.parse(file.text) as Project;
      if (![1, 2].includes(parsed.schema_version) || (!parsed.requirements && !parsed.coax)) {
        throw new Error("This is not an RF Filter Workbench project file (schema version 1 or 2 expected).");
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

function designResultsHtml(): string {
  const synth = store.synthesis;
  if (!synth) {
    return `<div class="card"><div class="empty">
      Enter the requirements and press <b>Synthesise design</b>.<br />
      RF Filter Workbench selects the lowest order that meets the specification, then matches the
      capacitors to library parts, re-tunes the coils and re-simulates the real network.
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

  const close =
    !!realized && !realized.meets_spec && realized.spec_miss_db != null && realized.spec_miss_db <= 0.5;
  const realizedBlock = realized
    ? `
    <div class="card">
      <div class="card-head">
        <div class="card-title">Buildable realisation</div>
        <div class="row">
          <span class="tag ${realized.meets_spec ? "green" : close ? "amber" : "red"}"${
            realized.meets_spec
              ? ""
              : ` title="The realised response is ${num(realized.spec_miss_db ?? 0, 2)} dB from the request."`
          }>${
            realized.meets_spec
              ? "meets specification"
              : close
                ? "within 0.5 dB of specification"
                : "short of specification"
          }</span>
          <button class="btn small" id="res-schematic">Schematic</button>
        </div>
      </div>
      ${statsRow([
        ["Realised rejection", db(realized.metrics.stopband_min_attenuation_db), realized.meets_spec ? "good" : close ? "warn" : "bad"],
        ["Commercial caps",
          realized.capacitor_count
            ? `${realized.commercial_capacitors ?? 0} / ${realized.capacitor_count}`
            : "--",
          realized.capacitor_count && realized.commercial_capacitors === realized.capacitor_count ? "good" : "warn"],
        ["Worst passband error",
          realized.passband_max_delta_db == null ? "--" : `${num(realized.passband_max_delta_db, 2)} dB`,
          realized.passband_max_delta_db == null ? undefined : realized.passband_max_delta_db <= 0.5 ? "good" : "warn"],
        ["Insertion loss", db(realized.metrics.insertion_loss_db)],
        ["Return loss", db(realized.metrics.return_loss_min_db)],
        ["Selection cost", `${num(realized.cost, 1)}`],
      ])}
      <div class="section-sep"></div>
      ${table(
        ["Ref", "Ideal", "Chosen", "Error", "Built from"],
        realized.chosen.map((c) => {
          const branch = realized.network.branches.find((b) => b.designator === c.designator) ?? null;
          return [
            `<b>${esc(c.designator)}</b>`,
            `<span class="mono">${esc(si(c.ideal_value, c.unit, 4))}</span>`,
            `<span class="mono">${esc(si(c.chosen_value, c.unit, 4))}</span>`,
            `<span class="${Math.abs(c.error_pct) <= 2 ? "good" : Math.abs(c.error_pct) <= 6 ? "warn" : "bad"}">${pct(
              c.error_pct,
            )}</span>`,
            partCellHtml(branch, c),
          ];
        }),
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
              "Presets are starting points: a low-pass puts the stopband at the lowest second harmonic, a high-pass below the band, a band filter a tenth of the frequency away.",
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
    const next = bandRequirements(band, qs<HTMLSelectElement>("#f-family").value as Requirements["family"]);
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
  bindPartChoices();
}

async function runPipeline(): Promise<void> {
  const req = readDesignForm();
  if (!req) return;
  store.busy = "synthesise";
  refresh();
  try {
    const { synthesis } = await designFilter(req, store.realize);
    addRevision(
      "Design",
      `${responseLabel(req.response)} ${familyLabel(req.family)}, order ${synthesis.order}${
        synthesis.meets_spec ? "" : " (below specification)"
      }`,
    );
    setToast(
      synthesis.meets_spec
        ? `Order ${synthesis.order} design meets the specification.`
        : `Design produced, but it does not meet the specification. See the notices.`,
      synthesis.meets_spec ? "good" : "bad",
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

type ComponentTab = "build" | "inductor" | "cores" | "capacitors" | "inventory";

let componentTab: ComponentTab = "build";

/// Values the wizard passes to the inductor form on the next render: the
/// inductance of a build-list element and the design frequency.
let pendingPrefill: { targetH?: number; freqHz?: number } | null = null;

/// Open the Components view on one tab, optionally with a target inductance.
export function openComponentTab(tab: ComponentTab, prefill?: { targetH?: number; freqHz?: number }): void {
  componentTab = tab;
  if (prefill) pendingPrefill = prefill;
  store.view = "components";
  refresh();
}

/// The catalogue row loaded into the form, so hidden fields (Ae, Le, OD, ID,
/// height, mu, notes) survive an edit.
let editingCore: Core | null = null;
/// Last core used for a winding plan. The view re-renders after a design, so
/// the select needs this to keep the chosen core visible.
let selectedCoreId = "";

function coreSearchText(core: Core): string {
  return `${core.id} ${core.name} ${core.maker} ${core.series} ${core.material}`.toLowerCase();
}

function coreOptionHtml(cores: Core[], selected: string, filter: string): string {
  const q = filter.trim().toLowerCase();
  const groups = new Map<string, Core[]>();
  for (const core of cores) {
    if (q && !coreSearchText(core).includes(q)) continue;
    const maker = core.maker || "Your cores";
    const list = groups.get(maker) ?? [];
    list.push(core);
    groups.set(maker, list);
  }
  const parts = [`<option value="">Choose a core...</option>`];
  for (const maker of [...groups.keys()].sort()) {
    const list = (groups.get(maker) ?? []).sort((a, b) => a.id.localeCompare(b.id));
    parts.push(`<optgroup label="${esc(maker)}">`);
    for (const core of list) {
      const label =
        core.name && core.name !== core.id
          ? `${core.id} \u2014 ${core.name} (${core.series || maker})`
          : `${core.id} (${core.series || maker})`;
      parts.push(
        `<option value="${esc(core.id)}"${core.id === selected ? " selected" : ""}>${esc(label)}</option>`,
      );
    }
    parts.push("</optgroup>");
  }
  return parts.join("");
}

function componentTabsHtml(): string {
  return `<div class="tabs">
      ${tabButton("build", "Build list")}
      ${tabButton("inductor", "Inductor design")}
      ${tabButton("cores", "Core library")}
      ${tabButton("capacitors", "Capacitor library")}
      ${tabButton("inventory", "Inventory")}
    </div>`;
}

function buildTabHtml(): string {
  const realized = store.realized;
  const tabs = componentTabsHtml();

  if (!realized) {
    return `${tabs}<div class="card"><div class="empty">Synthesise a design first: the build list is generated from the chosen network.</div></div>`;
  }

  const rows = realized.network.branches.map((b) => {
    const chosen = realized.chosen.find((c) => c.designator === b.designator);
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
      partCellHtml(b, chosen),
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
              ${field("Search window (E-series and stocked coils), %", `<input id="r-window" type="number" min="1" max="80" step="1" value="${num(store.realize.tolerance_frac * 100, 0)}" />`)}
            </div>
            <div class="field-row">
              ${field("Capacitor tolerance, %", `<input id="r-ctol" type="number" min="0.1" max="20" step="0.1" value="${num(store.realize.capacitor_tolerance_pct, 1)}" />`)}
              ${field("Inductor tolerance, %", `<input id="r-ltol" type="number" min="0.1" max="20" step="0.1" value="${num(store.realize.inductor_tolerance_pct, 1)}" />`)}
            </div>
            <label class="check"><input id="r-stock" type="checkbox" ${store.realize.prefer_stock_parts ? "checked" : ""} /> Match commercial capacitor values and re-tune the coils</label>
            <label class="check"><input id="r-combos" type="checkbox" ${store.realize.allow_combinations ? "checked" : ""} /> Allow two-part combinations</label>
            <label class="check"><input id="r-optimize" type="checkbox" ${store.realize.optimize ? "checked" : ""} /> Optimise against the response, not only each value</label>
            <label class="check"><input id="r-roundl" type="checkbox" ${store.realize.round_inductors ? "checked" : ""} /> Snap inductors to E-series too</label>
            <div class="hint">Every capacitor gets a library value when one keeps the response. With the optimiser on, the coils are re-tuned to compensate. If no part keeps the response, the calculated value is shown and noted.</div>
            <div class="row">
              <button class="btn primary" id="r-apply">${store.busy ? `<span class="spin"></span>` : "Re-select parts"}</button>
              <span class="tiny dim">An inductor with no stocked match is manual wound to its tuned value.</span>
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

/** True when the part is in the user's inventory. */
function partInStock(id: string | null | undefined): boolean {
  return Boolean(id) && store.inventory.items.some((i) => i.id === id);
}

function partChoicesFor(branch: Branch): PartChoice[] {
  const chosen = store.realized?.chosen.find((c) => c.designator === branch.designator);
  const unit = branch.kind === "Inductor" ? "H" : "F";
  return (chosen?.alternatives ?? []).filter((a) => a.unit === unit);
}

function choiceLabel(a: PartChoice): string {
  return `${a.label}${partInStock(a.part_id) ? " (in stock)" : " (catalogue)"}`;
}

function partSelectHtml(
  branch: Branch,
  choices: PartChoice[],
  selected: string | null,
  choiceType: "part" | "coil" = "part",
): string {
  const attr = choiceType === "coil" ? "data-coil-choice" : "data-part-choice";
  const what = choiceType === "coil" ? "Coil" : "Part";
  const options = choices.map(
    (a) =>
      `<option value="${esc(a.part_id)}"${a.part_id === selected ? " selected" : ""}>${esc(
        choiceLabel(a),
      )}</option>`,
  );
  if (!selected || !choices.some((a) => a.part_id === selected)) {
    options.unshift(`<option value="">Choose a part...</option>`);
  }
  return `<select class="part-select" ${attr}="${esc(
    branch.designator,
  )}" aria-label="${what} for ${esc(branch.designator)}">${options.join("")}</select>`;
}

function samePartValue(a: number, b: number): boolean {
  return Math.abs(a - b) <= 1e-6 * Math.max(Math.abs(a), Math.abs(b));
}

function coilCellHtml(branch: Branch, chosen: ChosenPart | null | undefined): string {
  const coil = branch.inductor_part ?? null;
  if (coil?.details["winding"] === "manual") {
    return `<span class="tag amber">coil manual wound</span>`;
  }
  const choices = (chosen?.inductor_alternatives ?? []).filter((a) => a.unit === "H");
  if (choices.length > 1) return partSelectHtml(branch, choices, coil?.part_id ?? null, "coil");
  if (coil) return partTextHtml(coil);
  return `<span class="dim tiny">coil: ideal</span>`;
}

function partTextHtml(part: Part): string {
  const tag = part.part_id
    ? partInStock(part.part_id)
      ? ` <span class="tag good">in stock</span>`
      : ` <span class="tag amber">catalogue</span>`
    : "";
  return `<span class="tiny">${extLink(
    part.details["source"] ?? null,
    part.label || part.combo,
  )}${tag}<br /><span class="dim">${esc(part.provenance)}</span></span>`;
}

/** Part cell: a drop-down when the library offers more than one fit. */
function partCellHtml(branch: Branch | null, chosen: ChosenPart | null | undefined): string {
  if (!branch) return chosen ? `<span class="tiny">${esc(chosen.description)}</span>` : "";
  const part = branch.part;
  if (branch.kind === "Inductor") {
    if (part?.details["winding"] === "manual") {
      return `<span class="tag amber">manual wound</span><br /><span class="dim tiny">wind to ${esc(
        ind(branch.l_series),
      )}</span>`;
    }
    const choices = (chosen?.alternatives ?? []).filter((a) => a.unit === "H");
    if (choices.length > 1) return partSelectHtml(branch, choices, part?.part_id ?? null);
    return part ? partTextHtml(part) : `<span class="tag amber">manual wound</span>`;
  }
  const choices = (chosen?.alternatives ?? []).filter((a) => a.unit === "F");
  const capHtml = chosen?.calculated_only
    ? `<span class="tag amber">calculated</span><br /><span class="dim tiny">no usable commercial part; calculated value shown</span>`
    : choices.length > 1
      ? partSelectHtml(branch, choices, part?.part_id ?? null)
      : part
        ? partTextHtml(part)
        : `<span class="dim tiny">ideal</span>`;
  if (branch.kind === "SeriesLc" || branch.kind === "ParallelLc") {
    return `${capHtml}<div class="section-sep"></div>${coilCellHtml(branch, chosen)}`;
  }
  return capHtml;
}

function partPickerHtml(branch: Branch): string {
  const chosen = store.realized?.chosen.find((c) => c.designator === branch.designator);
  const choices = partChoicesFor(branch);
  const blocks: string[] = [];
  if (chosen?.calculated_only) {
    blocks.push(
      `<div class="row"><span class="tag amber">calculated value</span><span class="tiny dim">No commercial part works at this position. The calculated value is shown; see the notices for the reason.</span></div>`,
    );
  }
  if (choices.length > 1) {
    blocks.push(
      `<div class="field"><label>Choose the part</label>${partSelectHtml(
        branch,
        choices,
        branch.part?.part_id ?? null,
      )}<div class="hint">Every library part with this value, an adequate rating and a sensible voltage class. The value and the simulated response do not change.</div></div>`,
    );
  }
  const windButton = (text: string) =>
    `<button class="btn small" data-wind-designator="${esc(branch.designator)}">${text}</button>`;
  if (branch.kind === "Inductor" && branch.part?.details["winding"] === "manual") {
    blocks.push(
      `<div class="row"><span class="tag amber">manual wound</span>${windButton("Design winding")}</div>`,
    );
  }
  if (branch.kind === "SeriesLc" || branch.kind === "ParallelLc") {
    const coil = branch.inductor_part ?? null;
    const coilChoices = (chosen?.inductor_alternatives ?? []).filter((a) => a.unit === "H");
    if (coilChoices.length > 1) {
      blocks.push(
        `<div class="field"><label>Choose the coil</label>${partSelectHtml(
          branch,
          coilChoices,
          coil?.part_id ?? null,
          "coil",
        )}<div class="hint">A stocked coil with the same inductance. The value and the simulated response do not change.</div></div>`,
      );
    }
    if (coil?.details["winding"] === "manual") {
      blocks.push(
        `<div class="row"><span class="tag amber">coil manual wound</span>${windButton("Design coil")}</div>`,
      );
    }
  }
  return blocks.length ? `<div class="section-sep"></div>${blocks.join("")}` : "";
}

function applyPartChoice(designator: string, partId: string): void {
  const realized = store.realized;
  if (!realized) return;
  const branch = realized.network.branches.find((b) => b.designator === designator);
  const chosen = realized.chosen.find((c) => c.designator === designator);
  const choice = chosen?.alternatives?.find((a) => a.part_id === partId);
  if (!branch || !chosen || !choice) return;
  const expectedKind = branch.kind === "Inductor" ? "Inductor" : "Capacitor";
  const branchValue = branch.kind === "Inductor" ? branch.l_series : (branch.c_series ?? branch.c_parallel);
  if (
    choice.kind !== expectedKind ||
    branchValue === null ||
    !samePartValue(choice.value, branchValue)
  ) {
    setToast("That part does not match this position. Re-select parts and try again.", "bad");
    return;
  }
  const details: Record<string, string> = { ...choice.details };
  if (choice.source) details["source"] = choice.source;
  if (choice.notes) details["notes"] = choice.notes;
  branch.part = {
    part_id: choice.part_id,
    kind: choice.kind,
    label: choice.label,
    values: [choice.value],
    combo: "Single",
    tolerance_pct: choice.tolerance_pct,
    voltage_v: choice.voltage_v,
    current_a: choice.current_a,
    provenance: choice.provenance,
    details,
  };
  chosen.part_id = choice.part_id;
  chosen.description = choice.label;
  chosen.combo = "Single";
  chosen.values = [choice.value];
  // Warnings for this branch were about the old part.
  realized.warnings = realized.warnings.filter((w) => !w.startsWith(`${designator}:`));
  if (choice.details["technology"] === "RF ceramic") {
    realized.warnings.push(
      `${designator}: ${choice.label} is not NP0 or silver mica. Its capacitance changes with temperature; check the drift before you build.`,
    );
  }
  store.project.realized = realized;
  store.power = null;
  store.project.power_report = null;
  touchProject();
  addRevision("Part choice", `${designator}: ${choice.label}`, [
    `${designator}: ${choice.part_id}`,
  ]);
  setToast(`${designator}: ${choice.label}.`, "good");
  refresh();
}

function applyCoilChoice(designator: string, partId: string): void {
  const realized = store.realized;
  if (!realized) return;
  const branch = realized.network.branches.find((b) => b.designator === designator);
  const chosen = realized.chosen.find((c) => c.designator === designator);
  const choice = chosen?.inductor_alternatives?.find((a) => a.part_id === partId);
  const coilValue = branch?.l_series ?? branch?.l_parallel ?? null;
  if (!branch || !chosen || !choice) return;
  if (choice.kind !== "Inductor" || coilValue === null || !samePartValue(choice.value, coilValue)) {
    setToast("That coil does not match this position. Re-select parts and try again.", "bad");
    return;
  }
  const details: Record<string, string> = { ...choice.details };
  if (choice.source) details["source"] = choice.source;
  if (choice.notes) details["notes"] = choice.notes;
  branch.inductor_part = {
    part_id: choice.part_id,
    kind: "Inductor",
    label: choice.label,
    values: [choice.value],
    combo: "Single",
    tolerance_pct: choice.tolerance_pct,
    voltage_v: choice.voltage_v,
    current_a: choice.current_a,
    provenance: choice.provenance,
    details,
  };
  chosen.inductor_part_id = choice.part_id;
  store.project.realized = realized;
  store.power = null;
  store.project.power_report = null;
  touchProject();
  addRevision("Coil choice", `${designator}: ${choice.label}`, [
    `${designator}: ${choice.part_id}`,
  ]);
  setToast(`${designator}: coil ${choice.label}.`, "good");
  refresh();
}

function bindPartChoices(root: ParentNode = document): void {
  qsa<HTMLSelectElement>("select[data-part-choice]", root).forEach((select) => {
    select.addEventListener("click", (event) => event.stopPropagation());
    select.addEventListener("change", () => {
      const designator = select.dataset["partChoice"];
      if (designator && select.value) applyPartChoice(designator, select.value);
    });
  });
  qsa<HTMLSelectElement>("select[data-coil-choice]", root).forEach((select) => {
    select.addEventListener("click", (event) => event.stopPropagation());
    select.addEventListener("change", () => {
      const designator = select.dataset["coilChoice"];
      if (designator && select.value) applyCoilChoice(designator, select.value);
    });
  });
  qsa<HTMLButtonElement>("button[data-wind-designator]", root).forEach((btn) => {
    btn.addEventListener("click", (event) => {
      event.stopPropagation();
      const branch = store.realized?.network.branches.find(
        (b) => b.designator === btn.dataset["windDesignator"],
      );
      const target = branch?.l_series ?? branch?.l_parallel ?? null;
      const req = store.synthesis?.requirements;
      const freq = req ? req.passband_high_hz || req.passband_low_hz || 1e6 : 1e6;
      if (target) openComponentTab("inductor", { targetH: target, freqHz: freq });
    });
  });
}

function branchDetailHtml(branch: Branch | null): string {
  if (!branch) return `<div class="empty">Select a component in the schematic or the build list.</div>`;
  const rows = branchDetails(branch);
  return `<div class="row" style="margin-bottom:8px"><b class="mono">${esc(branch.designator)}</b>
      <span class="tag">${esc(elementLabel(branch.kind))}</span>
      <span class="tag">${esc(branch.placement)}</span></div>
    ${rows.length ? kv(rows) : `<div class="dim">Ideal element, no part selected.</div>`}
    ${partPickerHtml(branch)}
    ${branch.note ? `<div class="section-sep"></div><div class="tiny dim">${esc(branch.note)}</div>` : ""}`;
}

function inductorTabHtml(): string {
  const cores = store.cores.cores;
  const plan = store.winding;
  return `
    ${componentTabsHtml()}
    <div class="grid cols-2">
      <div class="stack">
        <div class="card">
          <div class="card-head"><div class="card-title">Toroid winding</div><span class="card-note">${cores.length} cores in library</span></div>
          <div class="form">
            ${field(
              "Filter cores",
              `<input id="i-filter" type="search" placeholder="Part, maker or material" />`,
              cores.length ? "Type to narrow the list below." : "Add a core in the Core library tab first.",
            )}
            ${field(
              "Core",
              `<select id="i-core">${coreOptionHtml(cores, selectedCoreId, "")}</select>`,
              cores.length ? `${cores.length} cores in the library. The source is in the Core library tab.` : "The core library is empty.",
            )}
            <div class="field-row">
              ${field("Target inductance, nH", `<input id="i-target" type="number" step="1" value="${num(((pendingPrefill?.targetH ?? 1000e-9) * 1e9), 1)}" />`)}
              ${field("Frequency, MHz", `<input id="i-freq" type="number" step="0.1" value="${num(((pendingPrefill?.freqHz ?? 14e6) / 1e6), 3)}" />`)}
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
                 <span class="dim">${plan.turns_whole === 1 ? "turn" : "turns"} on ${esc(plan.core_name ?? "the selected core")}${
                   (() => {
                     const core = store.cores.cores.find((c) => c.id === selectedCoreId);
                     return core ? ` ${extLink(core.source, sourceHost(core.source) || "datasheet")}` : "";
                   })()
                 }</span>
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
  const catalog = store.catalog;
  const makers = ["All", "Micrometals", "Amidon", "Magnetics", "Ferroxcube"];
  for (const core of lib.cores) {
    if (core.maker && !makers.includes(core.maker)) makers.push(core.maker);
  }

  const rows = lib.cores
    .map((c) => {
      const search = esc(coreSearchText(c));
      return `<tr data-core-id="${esc(c.id)}" data-maker="${esc(c.maker)}" data-search="${search}" style="cursor:pointer" title="Click to load this core into the form">
        <td><b>${esc(c.id)}</b><br /><span class="dim tiny">${esc(c.name)}</span></td>
        <td>${esc(c.maker || "--")}<br /><span class="dim tiny">${esc(c.series)}</span></td>
        <td title="${esc(c.material)}">${esc(c.material.length > 52 ? `${c.material.slice(0, 50)}\u2026` : c.material)}</td>
        <td class="mono">${c.al_nh_per_turn2 === null ? "--" : num(c.al_nh_per_turn2, 2)}</td>
        <td class="mono">${c.ae_mm2 === null ? "--" : num(c.ae_mm2, 2)}</td>
        <td class="mono">${c.b_sat_mt === null ? "--" : num(c.b_sat_mt, 0)}</td>
        <td>${extLink(c.source, sourceHost(c.source) || "--")}</td>
      </tr>`;
    })
    .join("");

  const libraryVersion = store.cores.catalog_version ?? 0;
  const catalogLoaded = libraryVersion >= (catalog?.version ?? 0) && (catalog?.version ?? 0) > 0;
  const catalogLabel = catalog
    ? `${catalogLoaded ? "Merge" : libraryVersion > 0 ? "Refresh" : "Add"} ${catalog.total} catalogue cores`
    : "Add manufacturer catalogue";
  const canLoad = isTauri && Boolean(catalog) && (catalog?.total ?? 0) > 0;
  const sourceNote = catalog
    ? `Catalogue version ${catalog.version}, collected ${catalog.retrieved}. ${catalog.makers
        .map((m) => `${m.maker}: ${m.count}`)
        .join(" \u00b7 ")}.`
    : "The catalogue is bundled with the desktop application.";

  return `
    ${componentTabsHtml()}
    <div class="stack">
      <div class="card">
        <div class="card-head"><div class="card-title">Cores</div><span class="card-note" id="c-shown">${lib.cores.length} of ${lib.cores.length}</span></div>
        <div class="field-row">
          ${field("Filter", `<input id="c-filter" type="search" placeholder="Part, maker, material..." />`)}
          ${field("Maker", `<select id="c-fmaker">${opts(makers.map((m) => [m, m]), "All")}</select>`)}
        </div>
        <div class="row" style="margin-bottom:10px">
          <button class="btn primary" id="c-catalog" ${canLoad ? "" : "disabled"} title="${canLoad ? "Add the bundled catalogue. Cores you saved are kept; unedited catalogue copies are refreshed." : "Start the desktop application to load the catalogue."}">${
            store.busy === "catalog" ? `<span class="spin"></span>` : catalogLabel
          }</button>
          <span class="tiny dim">${sourceNote}</span>
        </div>
        ${
          lib.cores.length
            ? `<div class="table-wrap" style="max-height:540px" id="c-table-wrap"><table id="c-table"><thead><tr><th>Part</th><th>Maker</th><th>Material</th><th>AL nH/N\u00b2</th><th>Ae mm\u00b2</th><th>Bsat mT</th><th>Source</th></tr></thead><tbody>${rows}</tbody></table></div>
               <div class="tiny dim" style="margin-top:8px">Click a row to load it into the form. The Ae, Le, OD, ID, height, mu and notes that the form does not show are kept.</div>`
            : `<div class="empty">No cores stored. Load the manufacturer catalogue, or enter your own core and its source.</div>`
        }
        <div class="section-sep"></div>
        <div class="tiny dim">Every catalogue entry names its maker and links the datasheet it came from. The values are facts copied from that document; no datasheet text is included. Power cores are marked in the material name; check the core loss curve at your design frequency.</div>
      </div>
      <div class="card">
        <div class="card-head"><div class="card-title">Add or update a core</div></div>
        <div class="form">
          <div class="field-row">
            ${field("Id", `<input id="c-id" type="text" placeholder="T37-2" />`)}
            ${field("Name", `<input id="c-name" type="text" placeholder="T37-2" />`)}
          </div>
          <div class="field-row">
            ${field("Maker", `<input id="c-maker" type="text" placeholder="Micrometals" />`)}
            ${field("Series", `<input id="c-series" type="text" placeholder="T-series" />`)}
          </div>
          <div class="field-row">
            ${field("Material", `<input id="c-material" type="text" placeholder="Mix -2 carbonyl iron" />`)}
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
            ${field("AL test frequency, MHz", `<input id="c-altest" type="number" step="0.001" placeholder="optional" />`)}
          </div>
          <div class="field-row">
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
            ${field("Source", `<input id="c-source" type="text" placeholder="Datasheet revision, measurement, URL..." />`)}
          </div>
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
    ${componentTabsHtml()}
    <div class="grid cols-2">
      <div class="card">
        <div class="card-head"><div class="card-title">Your parts</div><span class="card-note">${inv.items.length} items</span></div>
        ${
          inv.items.length
            ? table(
                ["Id", "Kind", "Value", "Qty", "Tolerance", "Provenance", "Part page"],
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
                  extLink(i.source, sourceHost(i.source) || "--"),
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

function capTechLabel(technology: string): string {
  switch (technology) {
    case "Porcelain":
      return "Porcelain";
    case "SilverMica":
      return "Silver mica";
    case "C0g":
      return "C0G/NP0";
    case "RfCeramic":
      return "RF ceramic";
    default:
      return technology;
  }
}

function capacitorTabHtml(): string {
  const cat = store.capCatalog;
  if (!cat) {
    return `${componentTabsHtml()}<div class="card"><div class="empty">Start the desktop application to open the manufacturer capacitor catalogue.</div></div>`;
  }
  const makers = ["All", ...Array.from(new Set(cat.parts.map((p) => p.maker)))];
  const makerOpts = makers.map((m) => [m, m] as [string, string]);
  const rows = cat.parts
    .map((p) => {
      const inStock = store.inventory.items.some((i) => i.id === p.id);
      const search = `${p.id} ${p.maker} ${p.series} ${p.package} ${p.technology}`.toLowerCase();
      return `<tr data-cap-id="${esc(p.id)}" data-maker="${esc(p.maker)}" data-tech="${esc(
        p.technology,
      )}" data-v="${p.voltage_v}" data-search="${esc(search)}">
        <td><b class="mono">${esc(p.id)}</b><br /><span class="dim tiny">${esc(p.maker)} ${esc(p.series)}</span></td>
        <td class="mono">${cap(p.value_pf * 1e-12)}</td>
        <td class="mono">${num(p.tolerance_pct, 1)} %</td>
        <td class="mono">${si(p.voltage_v, "V", 0)}</td>
        <td><span class="tag">${esc(capTechLabel(p.technology))}</span><br /><span class="dim tiny">${esc(p.package)}</span></td>
        <td class="mono">${p.esr_ohm === null ? "--" : `${num(p.esr_ohm, 3)} \u03a9`}</td>
        <td class="mono">${p.irms_a === null ? "--" : `${num(p.irms_a, 1)} A`}</td>
        <td>${extLink(p.source, sourceHost(p.source))}${
          p.vendor
            ? `<br /><span class="tiny dim">${esc(p.vendor)}: ${extLink(p.vendor_url, "part page")}</span>`
            : ""
        }</td>
        <td>${
          inStock
            ? `<span class="tag good">in inventory</span>`
            : `<button class="btn small" data-cap-id="${esc(p.id)}">Add</button>`
        }</td>
      </tr>`;
    })
    .join("");
  const sources = cat.sources
    .map((s) => `${esc(s.maker)}: ${extLink(s.url, s.document)}`)
    .join(" · ");
  return `${componentTabsHtml()}
    <div class="stack">
      <div class="card">
        <div class="card-head"><div class="card-title">Capacitor library</div><span class="card-note" id="cap-shown">${cat.parts.length} of ${cat.parts.length}</span></div>
        <div class="form">
          <div class="field-row">
            ${field("Search", `<input id="cap-filter" type="search" placeholder="Part, maker, package..." />`)}
            ${field("Maker", `<select id="cap-maker">${opts<string>(makerOpts, "All")}</select>`)}
          </div>
          <div class="field-row">
            ${field(
              "Technology",
              `<select id="cap-tech">${opts(
                [
                  ["All", "All types"],
                  ["Porcelain", "Porcelain"],
                  ["SilverMica", "Silver mica"],
                  ["C0g", "C0G/NP0"],
                  ["RfCeramic", "RF ceramic"],
                ],
                "All",
              )}</select>`,
            )}
            ${field(
              "Minimum voltage",
              `<select id="cap-volt">${opts(
                [
                  ["0", "Any"],
                  ["500", "500 V or more"],
                  ["1000", "1 kV or more"],
                  ["2500", "2.5 kV or more"],
                  ["10000", "10 kV or more"],
                ],
                "0",
              )}</select>`,
            )}
          </div>
        </div>
        <div class="table-wrap" style="max-height:560px"><table id="cap-table"><thead><tr><th>Part</th><th>Value</th><th>Tol.</th><th>Voltage</th><th>Type and package</th><th>ESR</th><th>I RMS</th><th>Datasheet and retail</th><th></th></tr></thead><tbody>${rows}</tbody></table></div>
        <div class="tiny dim" style="margin-top:8px">Values come from the linked manufacturer documents. Each part links its datasheet and, where known, a seller's part page. The design step picks the closest part that meets the voltage; <b>Add</b> records the parts you own in the inventory.</div>
      </div>
      <div class="card">
        <div class="card-head"><div class="card-title">Sources</div></div>
        <div class="tiny dim">Catalogue version ${cat.version}, collected ${esc(cat.retrieved)}. ${sources}</div>
      </div>
    </div>`;
}

function applyCapFilter(): void {
  const q = (el<HTMLInputElement>("#cap-filter")?.value ?? "").trim().toLowerCase();
  const maker = el<HTMLSelectElement>("#cap-maker")?.value ?? "All";
  const tech = el<HTMLSelectElement>("#cap-tech")?.value ?? "All";
  const volt = Number(el<HTMLSelectElement>("#cap-volt")?.value ?? "0");
  let shown = 0;
  qsa<HTMLTableRowElement>("#cap-table tbody tr[data-cap-id]").forEach((row) => {
    const ok =
      (maker === "All" || row.dataset["maker"] === maker) &&
      (tech === "All" || row.dataset["tech"] === tech) &&
      Number(row.dataset["v"] ?? 0) >= volt &&
      (q === "" || (row.dataset["search"] ?? "").includes(q));
    row.style.display = ok ? "" : "none";
    if (ok) shown += 1;
  });
  const count = el("#cap-shown");
  if (count) count.textContent = `${shown} of ${store.capCatalog?.parts.length ?? 0}`;
}

async function addCatalogCapacitor(id: string): Promise<void> {
  try {
    const inv = await call<Inventory>("add_catalog_capacitor", { id, quantity: 1 });
    store.inventory = inv;
    setToast(`${id} added to the inventory.`, "good");
    refresh();
  } catch (error) {
    setToast(errorText(error), "bad");
  }
}

export function renderComponents(root: HTMLElement): void {
  const body =
    componentTab === "build"
      ? buildTabHtml()
      : componentTab === "inductor"
        ? inductorTabHtml()
        : componentTab === "cores"
          ? coresTabHtml()
          : componentTab === "capacitors"
            ? capacitorTabHtml()
            : inventoryTabHtml();
  pendingPrefill = null;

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
        if (detail) {
          detail.innerHTML = branchDetailHtml(branch);
          bindPartChoices(detail);
        }
      });
    });
    bindPartChoices();
  }

  if (componentTab === "inductor") {
    el("#i-design")?.addEventListener("click", () => void designWinding());
    el("#a-design")?.addEventListener("click", () => void designAirCore());
    el("#i-core")?.addEventListener("change", (event) => {
      selectedCoreId = (event.target as HTMLSelectElement).value;
    });
    el("#i-filter")?.addEventListener("input", (event) => {
      const select = el<HTMLSelectElement>("#i-core");
      if (!select) return;
      const chosen = select.value || selectedCoreId;
      select.innerHTML = coreOptionHtml(
        store.cores.cores,
        chosen,
        (event.target as HTMLInputElement).value,
      );
      select.value = chosen;
    });
  }

  if (componentTab === "cores") {
    el("#c-save")?.addEventListener("click", () => void saveCore());
    el("#c-delete")?.addEventListener("click", () => void deleteCore());
    el("#c-catalog")?.addEventListener("click", () => void loadCoreCatalog());
    el("#c-filter")?.addEventListener("input", applyCoreFilter);
    el("#c-fmaker")?.addEventListener("change", applyCoreFilter);
    qsa<HTMLTableRowElement>("#c-table tbody tr[data-core-id]").forEach((row) => {
      row.addEventListener("click", () => {
        const core = store.cores.cores.find((c) => c.id === row.dataset["coreId"]);
        if (core) loadCoreIntoForm(core);
      });
    });
  }

  if (componentTab === "capacitors") {
    el("#cap-filter")?.addEventListener("input", applyCapFilter);
    el("#cap-maker")?.addEventListener("change", applyCapFilter);
    el("#cap-tech")?.addEventListener("change", applyCapFilter);
    el("#cap-volt")?.addEventListener("change", applyCapFilter);
    qsa<HTMLButtonElement>("button[data-cap-id]").forEach((btn) => {
      btn.addEventListener("click", (event) => {
        event.stopPropagation();
        const id = btn.dataset["capId"];
        if (id) void addCatalogCapacitor(id);
      });
    });
  }

  if (componentTab === "inventory") {
    el("#v-save")?.addEventListener("click", () => void saveInventory());
    el("#v-delete")?.addEventListener("click", () => void deleteInventory());
  }
}

function buildListCsv(): string {
  const realized = store.realized;
  if (!realized) return "reference,placement,element,ideal,chosen,error_pct,built_from,status\n";
  const lines = ["reference,placement,element,ideal,chosen,error_pct,built_from,status"];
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
        [b.part?.label ?? "", b.inductor_part ? `coil: ${b.inductor_part.label}` : ""]
          .filter(Boolean)
          .join(" + ")
          .replace(/,/g, ";"),
        c?.calculated_only
          ? "calculated; no usable commercial part"
          : c?.part_id
            ? "commercial part"
            : "",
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
    prefer_stock_parts: qs<HTMLInputElement>("#r-stock").checked,
  };
  store.realize = options;
  store.busy = "realise";
  refresh();
  try {
    const realized = await realiseDesign(synth, options);
    const close = !realized.meets_spec && realized.spec_miss_db != null && realized.spec_miss_db <= 0.5;
    addRevision(
      "Parts",
      `${options.series} values, ${realized.meets_spec ? "meets" : close ? "within 0.5 dB of" : "does not meet"} the specification`,
      realized.chosen.map((c) => `${c.designator}: ${c.chosen_value.toPrecision(5)} ${c.unit}`),
    );
    setToast(
      realized.meets_spec
        ? "Parts selected; the design still meets the specification."
        : close
          ? "Parts selected; the design is within 0.5 dB of the specification."
          : "Parts selected, but the design is short of specification.",
      realized.meets_spec ? "good" : close ? "info" : "bad",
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
    selectedCoreId = coreId;
    if (!store.project.settings.core_ids.includes(coreId)) store.project.settings.core_ids.push(coreId);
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
  const previous = editingCore && editingCore.id === id ? editingCore : null;
  const alTestMhz = numOrNull(qs<HTMLInputElement>("#c-altest").value);
  const core: Core = {
    id,
    name: qs<HTMLInputElement>("#c-name").value.trim(),
    maker: qs<HTMLInputElement>("#c-maker").value.trim(),
    series: qs<HTMLInputElement>("#c-series").value.trim(),
    kind: qs<HTMLSelectElement>("#c-kind").value as Core["kind"],
    material: qs<HTMLInputElement>("#c-material").value.trim(),
    al_nh_per_turn2: numOrNull(qs<HTMLInputElement>("#c-al").value),
    ae_mm2: numOrNull(qs<HTMLInputElement>("#c-ae").value),
    le_mm: previous?.le_mm ?? null,
    od_mm: previous?.od_mm ?? null,
    id_mm: previous?.id_mm ?? null,
    height_mm: previous?.height_mm ?? null,
    mu_i: previous?.mu_i ?? null,
    b_sat_mt: numOrNull(qs<HTMLInputElement>("#c-bsat").value),
    min_freq_hz: previous?.min_freq_hz ?? null,
    max_freq_hz: previous?.max_freq_hz ?? null,
    al_test_freq_hz: alTestMhz === null ? null : alTestMhz * 1e6,
    provenance: qs<HTMLSelectElement>("#c-prov").value as Core["provenance"],
    source: qs<HTMLInputElement>("#c-source").value.trim() || null,
    notes: previous?.notes ?? null,
  };
  try {
    const lib = await call<CoreLibrary>("save_core", { core });
    store.cores = lib;
    editingCore = core;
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

async function loadCoreCatalog(): Promise<void> {
  if (!isTauri) {
    setToast("Start the desktop application to load the manufacturer catalogue.", "bad");
    return;
  }
  store.busy = "catalog";
  refresh();
  try {
    const result = await call<CoreCatalogLoad>("load_core_catalog");
    store.cores = result.library;
    const parts: string[] = [];
    if (result.added > 0) parts.push(`${result.added} added`);
    if (result.updated > 0) parts.push(`${result.updated} refreshed`);
    parts.push(`${result.skipped} unchanged or edited`);
    setToast(`Catalogue: ${parts.join(", ")}.`, result.added + result.updated > 0 ? "good" : "info");
  } catch (error) {
    setToast(errorText(error), "bad");
  } finally {
    store.busy = null;
    refresh();
  }
}

function loadCoreIntoForm(core: Core): void {
  editingCore = core;
  qs<HTMLInputElement>("#c-id").value = core.id;
  qs<HTMLInputElement>("#c-name").value = core.name;
  qs<HTMLInputElement>("#c-maker").value = core.maker;
  qs<HTMLInputElement>("#c-series").value = core.series;
  qs<HTMLInputElement>("#c-material").value = core.material;
  qs<HTMLSelectElement>("#c-kind").value = core.kind;
  qs<HTMLInputElement>("#c-al").value = core.al_nh_per_turn2 === null ? "" : String(core.al_nh_per_turn2);
  qs<HTMLInputElement>("#c-ae").value = core.ae_mm2 === null ? "" : String(core.ae_mm2);
  qs<HTMLInputElement>("#c-bsat").value = core.b_sat_mt === null ? "" : String(core.b_sat_mt);
  qs<HTMLInputElement>("#c-altest").value = core.al_test_freq_hz === null ? "" : String(core.al_test_freq_hz / 1e6);
  qs<HTMLSelectElement>("#c-prov").value = core.provenance;
  qs<HTMLInputElement>("#c-source").value = core.source ?? "";
}

function applyCoreFilter(): void {
  const q = (el<HTMLInputElement>("#c-filter")?.value ?? "").trim().toLowerCase();
  const maker = el<HTMLSelectElement>("#c-fmaker")?.value ?? "All";
  let shown = 0;
  qsa<HTMLTableRowElement>("#c-table tbody tr[data-core-id]").forEach((row) => {
    const ok =
      (maker === "All" || row.dataset["maker"] === maker) &&
      (q === "" || (row.dataset["search"] ?? "").includes(q));
    row.style.display = ok ? "" : "none";
    if (ok) shown += 1;
  });
  const count = el("#c-shown");
  if (count) count.textContent = `${shown} of ${store.cores.cores.length}`;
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
    if (detail) {
      detail.innerHTML = branchDetailHtml(branch);
      bindPartChoices(detail);
    }
    if (select) select.value = designator;
  };
  qsa<SVGGElement>(".sch-part").forEach((g) => {
    g.addEventListener("click", () => {
      const designator = g.dataset["designator"];
      if (designator) show(designator);
    });
  });
  select?.addEventListener("change", () => show(select.value));
  bindPartChoices();

  el("#s-svg")?.addEventListener("click", () => {
    void pickSaveFile("schematic.svg", ["svg"], svg, "SVG").catch((e) => setToast(errorText(e), "bad"));
  });
  el("#s-csv")?.addEventListener("click", () => {
    const text = buildListCsv();
    void pickSaveFile("values.csv", ["csv"], text, "CSV").catch((e) => setToast(errorText(e), "bad"));
  });
}
