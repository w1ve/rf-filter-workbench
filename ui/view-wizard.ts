// Guided build wizard: power class, filter type, band, design, parts, build, test.
//
// The wizard only fills in the same state the other views use. Every result
// comes from the engine; the wizard adds no models of its own. You can leave
// it at any step with "Exit to designer".

import { designFilter, analyseStress } from "./design-action";
import { db, elementValue, esc, familyLabel, hz, mhz, num } from "./format";
import { addRevision, bandRequirements, errorText, refresh, setToast, store } from "./store";
import type { WizardPower } from "./store";
import type { BandPreset, PowerConditions, PowerReport, Requirements, Synthesis } from "./types";
import { banner, field, kv, metricCards, notesBlock, requirementSummary, statsRow, table } from "./ui";
import { openComponentTab } from "./view-design";

const STEPS = ["Power", "Filter", "Band", "Design", "Parts", "Build", "Test"];

interface PowerClass {
  id: WizardPower;
  label: string;
  range: string;
  watts: number;
  note: string;
}

const POWER_CLASSES: PowerClass[] = [
  {
    id: "receive",
    label: "QRP or receive",
    range: "milliwatts to 5 W",
    watts: 5,
    note: "Receiver front ends and QRP transmitters. Small toroids and 50 V capacitors are enough.",
  },
  {
    id: "100w",
    label: "100 W station",
    range: "about 100 W",
    watts: 100,
    note: "A typical HF transceiver. The filter must carry the full carrier or PEP.",
  },
  {
    id: "1500w",
    label: "High power",
    range: "up to 1500 W",
    watts: 1500,
    note: "A linear amplifier at the legal limit. Voltage, current and heat set the part choice.",
  },
];

interface FilterChoice {
  id: Requirements["family"];
  title: string;
  tag: string;
  text: string;
}

const FILTERS: FilterChoice[] = [
  {
    id: "LowPass",
    title: "Low-pass",
    tag: "Usual transmit choice",
    text: "Keeps the band and stops harmonics above it. This is the filter at the output of most transmitters.",
  },
  {
    id: "HighPass",
    title: "High-pass",
    tag: "Receive aid",
    text: "Keeps the band and stops signals below it. It rejects broadcast and other low-frequency signals.",
  },
  {
    id: "BandPass",
    title: "Band-pass",
    tag: "Usual receive choice",
    text: "Keeps one band and stops signals on both sides. It needs more parts than a low-pass.",
  },
  {
    id: "BandStop",
    title: "Band-stop / notch",
    tag: "Remove one signal",
    text: "Removes one narrow signal and passes everything else.",
  },
];

const ASSEMBLY = [
  "Measure every inductor before you solder it, and write the value on the build list.",
  "Fit the capacitors with the shortest leads you can.",
  "Solder the parts in the order of the schematic.",
  "Check every node to ground with an ohmmeter before you apply power.",
  "Fit the board in its enclosure and add the RF connectors.",
];

function el<T extends HTMLElement = HTMLElement>(selector: string): T | null {
  return document.querySelector<T>(selector);
}

function powerClass(): PowerClass | null {
  return POWER_CLASSES.find((p) => p.id === store.wizard.power) ?? null;
}

/// Peak voltage of a sine wave of `watts` into `ohm`.
function peakVolts(watts: number, ohm = 50): number {
  return Math.sqrt(2 * watts * ohm);
}

/// Capacitor voltage rating to look for: the peak voltage plus the design
/// margin, rounded up to a whole 50 V. The engine uses the same rule.
function ratingFor(vPeak: number, marginPct: number): number {
  const need = vPeak * (1 + Math.max(marginPct, 0) / 100);
  return Math.ceil(need / 50) * 50;
}

/// Whether the stress report can be used for part guidance. An ideal lossless
/// notch has no finite voltage bound, so its report is not usable.
function usableStress(report: PowerReport | null): boolean {
  if (!report) return false;
  if (report.total_dissipation_w > Math.max(report.conditions.forward_power_w, 1e-9) * 1.01) return false;
  return report.branches.every((b) => b.v_peak <= report.source_voltage_peak_v * 100);
}

function chosenBand(): BandPreset | null {
  return (
    store.bands.find((b) => b.id === store.wizard.band_id) ??
    store.bands.find((b) => b.id === "20m") ??
    store.bands[0] ??
    null
  );
}

/// The requirement the wizard answers give. Same band rule as the Designer.
function wizardRequirement(): Requirements | null {
  const family = store.wizard.family;
  const band = chosenBand();
  if (!family || !band) return null;
  const req = bandRequirements(band, family);
  req.stopband_attenuation_db = store.wizard.rejection_db;
  return req;
}

function designMatches(req: Requirements): boolean {
  const synth = store.synthesis;
  if (!synth) return false;
  const r = synth.requirements;
  const near = (a: number, b: number) => Math.abs(a - b) < 1e3;
  return (
    r.family === req.family &&
    Math.abs(r.stopband_attenuation_db - req.stopband_attenuation_db) < 1e-6 &&
    near(r.passband_low_hz, req.passband_low_hz) &&
    near(r.passband_high_hz, req.passband_high_hz)
  );
}

function sweepFor(req: Requirements): { start_hz: number; stop_hz: number; points: number } {
  const highest = Math.max(
    req.passband_high_hz,
    req.stopband_high_hz ?? 0,
    req.stopband_low_hz ?? 0,
  );
  const lowest = Math.min(
    req.passband_low_hz || req.stopband_high_hz || req.passband_high_hz,
    req.stopband_low_hz || req.passband_low_hz || req.passband_high_hz,
  );
  return {
    start_hz: Math.max(1e5, lowest * 0.25),
    stop_hz: Math.max(highest * 1.8, lowest * 2),
    points: 401,
  };
}

// ---------------------------------------------------------------------------
// Steps
// ---------------------------------------------------------------------------

function powerStepHtml(): string {
  const choices = POWER_CLASSES.map((p) => {
    const sel = p.id === store.wizard.power;
    const vpk = peakVolts(p.watts);
    return `<button class="wiz-choice${sel ? " sel" : ""}" data-power="${p.id}" aria-pressed="${sel}">
      <span class="k">${esc(p.range)}</span>
      <span class="t">${esc(p.label)}</span>
      <span class="d">${esc(p.note)}</span>
      <span class="m">${num(vpk, 0)} V peak in 50 \u03a9 \u00b7 look for capacitors rated ${ratingFor(vpk, store.powerConditions.design_margin_pct)} V or more</span>
    </button>`;
  }).join("");

  return `<div class="card">
    <div class="card-head"><div class="card-title">How much power will the filter carry?</div><span class="card-note">Step 1 of ${STEPS.length}</span></div>
    <div class="wiz-choices">${choices}</div>
    <div class="section-sep"></div>
    <div class="tiny dim">Peak voltage is \u221a(2 \u00b7 P \u00b7 50 \u03a9) for a sine wave. Look for a rating of that peak plus the ${num(store.powerConditions.design_margin_pct, 0)} % design margin. The design step runs the same check on every element.</div>
  </div>`;
}

function filterStepHtml(): string {
  const pwr = powerClass();
  const choices = FILTERS.map((f) => {
    const sel = f.id === store.wizard.family;
    return `<button class="wiz-choice${sel ? " sel" : ""}" data-family="${f.id}" aria-pressed="${sel}">
      <span class="k">${esc(f.tag)}</span>
      <span class="t">${esc(f.title)}</span>
      <span class="d">${esc(f.text)}</span>
    </button>`;
  }).join("");

  return `<div class="card">
    <div class="card-head"><div class="card-title">What should the filter do?</div><span class="card-note">Step 2 of ${STEPS.length}</span></div>
    ${pwr ? `<div class="tiny dim" style="margin-bottom:10px">Power class: ${esc(pwr.label)} \u00b7 ${esc(pwr.range)}.</div>` : ""}
    <div class="wiz-choices">${choices}</div>
    <div class="section-sep"></div>
    <div class="tiny dim">A low-pass after a transmitter keeps the band and removes the harmonics. A band-pass at a receiver input keeps one band and removes strong signals on both sides.</div>
  </div>`;
}

function bandStepHtml(): string {
  if (!store.bands.length) {
    return `<div class="card">${banner("warn", "Band presets did not load. Open the Designer and set the edges by hand.")}</div>`;
  }
  const band = chosenBand();
  const req = wizardRequirement();
  const options = store.bands
    .map(
      (b) =>
        `<option value="${esc(b.id)}"${b.id === band?.id ? " selected" : ""}>${esc(b.name)} (${mhz(
          b.low_hz,
          2,
        )} \u2013 ${mhz(b.high_hz, 2)})</option>`,
    )
    .join("");

  return `<div class="grid cols-2">
    <div class="card">
      <div class="card-head"><div class="card-title">Which band?</div><span class="card-note">Step 3 of ${STEPS.length}</span></div>
      <div class="form">
        ${field("Amateur band", `<select id="w-band">${options}</select>`, "For a custom frequency, use the Designer. Your wizard choices stay.")}
        ${field(
          "Rejection, dB",
          `<input id="w-att" type="number" step="1" min="10" max="120" value="${num(store.wizard.rejection_db, 0)}" />`,
          "How much the filter must attenuate at the stopband edge.",
        )}
      </div>
      ${
        band
          ? `<div class="section-sep"></div>${kv([
              ["Band", esc(band.name)],
              ["Coverage", `${mhz(band.low_hz, 3)} \u2013 ${mhz(band.high_hz, 3)}`],
            ])}`
          : ""
      }
    </div>
    <div class="card">
      <div class="card-head"><div class="card-title">The requirement</div></div>
      ${req ? requirementSummary(req) : `<div class="empty">Choose a filter type first.</div>`}
      <div class="section-sep"></div>
      <div class="tiny dim">The order is the lowest that meets the rejection. A low-pass places its stopband at the lowest second harmonic, where a transmitter output filter must act. A band filter places it a tenth of the frequency away. The design is simulated as a real two-port with a 50 \u03a9 source and load.</div>
    </div>
  </div>`;
}

function designResultHtml(synth: Synthesis, req: Requirements, pwr: PowerClass | null): string {
  const realized = store.realized;
  const metrics = realized?.metrics ?? synth.metrics;
  const meets = synth.meets_spec && (realized?.meets_spec ?? true);
  const close =
    !meets && realized?.spec_miss_db != null && realized.spec_miss_db <= 0.5;
  const power = store.power;
  const stressOk = usableStress(power);

  return `<div class="hero">
      <div>
        <h2>${esc(familyLabel(req.family))} \u00b7 order ${synth.order}</h2>
        <p>${pwr ? `${num(pwr.watts, 0)} W class \u00b7 ` : ""}${
          req.family === "LowPass" || req.family === "HighPass"
            ? hz(req.family === "LowPass" ? req.passband_high_hz : req.passband_low_hz, 4)
            : `${mhz(req.passband_low_hz, 3)} \u2013 ${mhz(req.passband_high_hz, 3)}`
        } \u00b7 rejection ${db(req.stopband_attenuation_db)}</p>
      </div>
      <div><span class="tag ${meets ? "green" : close ? "amber" : "red"}">${
        meets
          ? "Meets the requirement"
          : close
            ? "Within 0.5 dB of the requirement"
            : "Short of the requirement"
      }</span></div>
    </div>
    ${metricCards(metrics, req)}
    ${realized ? notesBlock(realized.warnings, []) : ""}
    ${
      power
        ? `<div class="card">
             <div class="card-head"><div class="card-title">Stress at ${num(power.conditions.forward_power_w, 0)} W</div></div>
             ${
               stressOk
                 ? statsRow([
                     ["Peak voltage", `${num(power.source_voltage_peak_v, 1)} V`],
                     ["Total dissipation", `${num(power.total_dissipation_w, 2)} W`],
                     ["Elements checked", String(power.branches.length)],
                   ])
                 : `<div class="tiny muted">The lossless model gives no usable stress bound for this design, so the figures are left out. Read the notices.</div>`
             }
             ${notesBlock(power.warnings, power.notes)}
           </div>`
        : ""
    }`;
}

function designStepHtml(): string {
  const req = wizardRequirement();
  const pwr = powerClass();
  if (!req) {
    return `<div class="card"><div class="empty">Choose the power and the filter type first.
      <div class="row" style="justify-content:center;margin-top:10px">
        <button class="btn" id="w-goto-power">Go to the first step</button>
      </div></div></div>`;
  }
  const synth = store.synthesis;
  const match = designMatches(req);
  const busy = store.busy === "wizard";
  return `<div class="grid cols-2">
    <div class="card">
      <div class="card-head"><div class="card-title">Make the design</div><span class="card-note">Step 4 of ${STEPS.length}</span></div>
      ${requirementSummary(req)}
      <div class="section-sep"></div>
      <div class="row">
        <button class="btn primary" id="w-design" ${busy ? "disabled" : ""}>${
          busy ? `<span class="spin"></span> Designing` : "Design the filter"
        }</button>
        <button class="btn" id="w-open-sim" ${store.synthesis ? "" : "disabled"}>See the response</button>
      </div>
      <div class="tiny dim" style="margin-top:8px">Makes the ladder, matches commercial capacitor values, re-tunes the coils, simulates the response and checks the stress at ${
        pwr ? `${num(pwr.watts, 0)} W` : "your power"
      }.</div>
    </div>
    <div class="stack">${
      match && synth
        ? designResultHtml(synth, req, pwr)
        : `<div class="card"><div class="empty">${
            synth
              ? "The design on screen came from other settings. Press <b>Design the filter</b> to replace it."
              : "No design for these choices yet. Press <b>Design the filter</b>."
          }</div></div>`
    }</div>
  </div>`;
}

function partsStepHtml(): string {
  const realized = store.realized;
  if (!realized) {
    return `<div class="card"><div class="empty">Design the filter first: the build list comes from the chosen network.
      <div class="row" style="justify-content:center;margin-top:10px">
        <button class="btn" id="w-goto-design">Go to the design step</button>
      </div></div></div>`;
  }
  const pwr = powerClass();
  const stressed = store.power?.conditions.forward_power_w ?? null;
  const stressOk = usableStress(store.power);
  const marginPct = store.power?.conditions.design_margin_pct ?? 50;
  const stalePower =
    stressOk && pwr !== null && stressed !== null && Math.abs(stressed - pwr.watts) > 1e-9;
  const stress = (ref: string) => store.power?.branches.find((b) => b.designator === ref) ?? null;
  const short: string[] = [];
  const rows = realized.network.branches.map((b) => {
    const chosen = realized.chosen.find((c) => c.designator === b.designator);
    const st = stress(b.designator);
    const vpk = stressOk ? st?.v_peak ?? null : null;
    const need = vpk === null ? null : ratingFor(vpk, marginPct);
    const have = b.part?.voltage_v ?? null;
    const low = need !== null && have !== null && have < need;
    if (low) short.push(b.designator);
    const hasCap = b.kind !== "Inductor" && b.kind !== "Resistor";
    const rated = !hasCap
      ? `<span class="dim">--</span>`
      : have === null
        ? `<span class="dim">not stated</span>`
        : `<span class="${low ? "bad" : "good"}">rated ${num(have, 0)} V</span>`;
    return [
      `<b>${esc(b.designator)}</b>`,
      `<span class="mono">${esc(elementValue(b))}</span>`,
      b.part
        ? `<span class="tiny">${esc(b.part.label || b.part.combo)}${
            chosen?.calculated_only ? ` <span class="tag amber">calculated</span>` : ""
          }${
            b.inductor_part
              ? `<br /><span class="dim">coil: ${esc(b.inductor_part.label)}</span>`
              : ""
          }</span>`
        : `<span class="dim tiny">${b.kind === "Inductor" ? "wind it" : "calculated"}</span>`,
      vpk === null ? `<span class="dim">--</span>` : `<span class="mono">${num(vpk, 0)} V</span>`,
      need === null
        ? `<span class="dim">--</span>`
        : `<span class="mono">${num(need, 0)} V</span><br /><span class="tiny">${rated}</span>`,
    ];
  });

  return `<div class="stack">
    ${staleDesignBanner()}
    <div class="card">
      <div class="card-head"><div class="card-title">The parts</div><span class="card-note">${realized.network.branches.length} elements</span></div>
      ${table(["Ref", "Value", "Part", "V peak", "Rating needed / rated"], rows)}
      <div class="tiny dim" style="margin-top:8px">The rating needed is the peak voltage at that part plus the ${num(marginPct, 0)} % design margin. "Not stated" means the part has no voltage rating on record: check its datasheet.</div>
      ${
        store.power && !stressOk
          ? `<div class="section-sep"></div>${banner(
              "warn",
              "The stress model gives no usable bound for this design, so the voltage and rating columns are blank. Ideal lossless parts make the voltage at a notch unbounded. Check the capacitor voltage and current rating against your power level and the tank Q.",
            )}`
          : stalePower && pwr
            ? `<div class="section-sep"></div>${banner(
                "warn",
                `The peak voltages on screen come from the ${num(stressed ?? 0, 0)} W check. Press <b>Design the filter</b> on step 4 to check ${num(pwr.watts, 0)} W.`,
              )}`
            : ""
      }
      ${short.length ? `<div class="section-sep"></div>${banner("bad", `Check the voltage rating of ${short.join(", ")}. The part is rated below the needed value in the table.`)}` : ""}
      ${realized.warnings.length ? `<div class="section-sep"></div>${notesBlock(realized.warnings, [])}` : ""}
    </div>
    <div class="grid cols-2">
      <div class="card">
        <div class="card-head"><div class="card-title">What to buy</div></div>
        <ul class="list tiny muted">
          <li>Capacitors: C0G/NP0, silver mica or porcelain for RF. X7R loses capacitance with voltage and is a poor choice here.</li>
          <li>${
            pwr && pwr.watts >= 1000
              ? "At this power the RF current is high. Use capacitors with a published RF current rating and keep the leads very short."
              : "Pick a voltage rating of at least the value in the Rating needed column."
          }</li>
          <li>The capacitors use library values when one keeps the response; otherwise the calculated value is kept and marked <b>calculated</b>. Check the build list notes.</li>
          <li>A stocked inductor is used when the design found one; otherwise wind the coil to the target in the winding design.</li>
        </ul>
      </div>
      <div class="stack">
        ${storesBanner()}
        <div class="card">
          <div class="card-head"><div class="card-title">Next</div></div>
          <div class="tiny dim">Open the build list for the full table, the CSV export and the part selection rules. The next step gives you the winding targets.</div>
          <div class="section-sep"></div>
          <button class="btn" id="w-open-build">Open the build list</button>
        </div>
      </div>
    </div>
  </div>`;
}

function storesBanner(): string {
  if (store.inventory.items.length > 0) return "";
  return banner(
    "info",
    "Your inventory is empty. Add the capacitors you own on the Components page to see them in the part selector.",
  );
}

/// A frequency in the band of the design on screen. The winding target must
/// follow the design, not a band that the user picked after designing.
function designFrequency(): number {
  const req = store.synthesis?.requirements;
  if (!req) {
    const band = chosenBand();
    return band ? (band.low_hz + band.high_hz) / 2 : 14e6;
  }
  if (req.family === "LowPass") return req.passband_high_hz;
  if (req.family === "HighPass") return req.passband_low_hz;
  if (req.family === "BandStop") {
    // A notch is tuned at its own centre, not over the wide passband.
    const lo = Math.max(req.stopband_low_hz ?? req.passband_low_hz, 1e6);
    return Math.sqrt(lo * Math.max(req.stopband_high_hz ?? req.passband_high_hz, lo));
  }
  const lo = Math.max(req.passband_low_hz, 1e6);
  return Math.sqrt(lo * Math.max(req.passband_high_hz, lo));
}

/// A design made with other answers is still on screen. Say so on the steps
/// that read it, so an old build list is never mistaken for the current one.
function staleDesignBanner(): string {
  const req = wizardRequirement();
  if (!req || !store.synthesis || designMatches(req)) return "";
  return `<div class="card">${banner(
    "warn",
    "The design on screen came from other answers. Press <b>Design the filter</b> on step 4 to use the new answers.",
  )}</div>`;
}

function buildStepHtml(): string {
  const realized = store.realized;
  const freq = designFrequency();
  const inductors = (realized?.network.branches ?? []).filter(
    (b) => (b.l_series ?? b.l_parallel ?? null) !== null,
  );
  const rows = inductors.map((b) => {
    const value = (b.l_series ?? b.l_parallel ?? 0) as number;
    const coil = b.inductor_part;
    return [
      `<b>${esc(b.designator)}</b>`,
      `<span class="mono">${num(value * 1e9, 1)} nH</span>`,
      coil?.part_id
        ? `<span class="tag good">stock coil</span><br /><span class="tiny">${esc(coil.label)}</span>`
        : `<button class="btn small" data-wind="${(value * 1e9).toFixed(3)}" data-freq="${freq}">Wind it</button>`,
    ];
  });

  return `<div class="stack">
    ${staleDesignBanner()}
    <div class="grid cols-2">
    <div class="card">
      <div class="card-head"><div class="card-title">Wind the inductors</div><span class="card-note">Design at ${mhz(freq, 2)}</span></div>
      ${
        rows.length
          ? table(["Ref", "Target", ""], rows)
          : `<div class="empty">Design the filter first. The inductors of the chosen network appear here.</div>`
      }
      <div class="tiny dim" style="margin-top:8px">Press <b>Wind it</b> to open the inductor design with the target and frequency filled in. Choose a core from your library, enter the wire diameter, then press Design winding. The plan gives whole turns, the actual inductance, wire length, DC resistance and a Q estimate.</div>
      <div class="section-sep"></div>
      <button class="btn" id="w-open-inductor">Open the inductor design</button>
    </div>
    <div class="card">
      <div class="card-head"><div class="card-title">Assembly check</div><span class="card-note">Do these in order</span></div>
      <div class="wiz-check">${ASSEMBLY.map(
        (text) => `<div class="wiz-check-item"><span class="box"></span><span>${esc(text)}</span></div>`,
      ).join("")}</div>
      <div class="section-sep"></div>
      <div class="tiny dim">A toroid needs its wire spread over the whole core. A crowded winding raises the capacitance and lowers the self-resonance. The winding plan warns when the AL value was measured far below the design frequency.</div>
    </div>
    </div>
  </div>`;
}

function testStepHtml(): string {
  const device = store.device;
  const measurement = store.measurement;
  const compared = Boolean(store.comparison) || Boolean(store.tuning);
  const items: Array<[boolean, string]> = [
    [Boolean(device), "Connect the NanoVNA on its USB port."],
    [Boolean(device?.calibration.applied), "Calibrate at the end of the test leads: open, short, load and through."],
    [Boolean(measurement), "Set the sweep to cover the band, then acquire."],
    [compared, "Compare the measurement with the model, then tune."],
  ];

  return `<div class="stack">
    ${staleDesignBanner()}
    <div class="grid cols-2">
    <div class="card">
      <div class="card-head"><div class="card-title">Test the built filter</div><span class="card-note">Step 7 of ${STEPS.length}</span></div>
      <div class="wiz-check">${items
        .map(
          ([done, text]) =>
            `<div class="wiz-check-item${done ? " done" : ""}"><span class="box">${done ? "\u2713" : ""}</span><span>${esc(text)}</span></div>`,
        )
        .join("")}</div>
      <div class="section-sep"></div>
      <div class="row">
        <button class="btn primary" id="w-vna">Open the NanoVNA view</button>
        <button class="btn" id="w-tune" ${measurement ? "" : "disabled"}>Compare and tune</button>
      </div>
      <div class="tiny dim" style="margin-top:8px">Suggested sweep: ${mhz(store.sweep.start_hz, 2)} \u2013 ${mhz(
        store.sweep.stop_hz,
        2,
      )}, ${store.sweep.points} points. The design step sets this range.</div>
    </div>
    <div class="card">
      <div class="card-head"><div class="card-title">Instrument state</div></div>
      ${
        device
          ? kv([
              ["Model", esc(device.info.model)],
              ["Calibration", esc(device.calibration.status)],
              ["Transport", esc(device.transport)],
            ])
          : `<div class="empty">No instrument connected. The app also has a mock instrument for a dry run.</div>`
      }
      ${
        measurement
          ? `<div class="section-sep"></div><div class="card-title" style="margin-bottom:6px">Measurement</div>${kv([
              ["Label", esc(measurement.label)],
              ["Points", String(measurement.sweep.points)],
              ["Range", `${mhz(measurement.sweep.start_hz, 2)} \u2013 ${mhz(measurement.sweep.stop_hz, 2)}`],
              ["Calibration", esc(measurement.calibration.status)],
            ])}`
          : ""
      }
      <div class="section-sep"></div>
      <div class="tiny dim">The app labels the data with the instrument's own calibration state. It never calls a sweep calibrated on its own.</div>
    </div>
    </div>
  </div>`;
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

async function runDesign(): Promise<void> {
  const req = wizardRequirement();
  const pwr = powerClass();
  if (!req || !pwr) {
    setToast("Choose the power and the filter type first.", "bad");
    return;
  }
  const conditions: PowerConditions = {
    forward_power_w: pwr.watts,
    mode: "Cw",
    duty_cycle: 1,
    ambient_c: 25,
    design_margin_pct: 50,
  };
  store.powerConditions = conditions;
  store.busy = "wizard";
  refresh();
  try {
    const { synthesis, realized } = await designFilter(req, store.realize);
    // The stress check is a second stage: a design that is ready must not be
    // thrown away because that stage failed.
    let stressed = true;
    try {
      await analyseStress(realized.network, conditions, req);
    } catch {
      stressed = false;
    }
    store.sweep = sweepFor(req);

    addRevision(
      "Build wizard",
      `${pwr.label}: ${familyLabel(req.family)}, order ${synthesis.order}, ${
        synthesis.meets_spec ? "meets" : "below"
      } the requirement`,
    );
    store.wizard.step = 4;
    if (!stressed) {
      setToast(
        "The design is ready, but the stress check failed. Open Simulation to try it again.",
        "bad",
      );
    } else {
      setToast(
        synthesis.meets_spec
          ? `Order ${synthesis.order} design ready. The parts are on the next step.`
          : "The design does not meet the requirement. Read the notices, then try more rejection or another band edge.",
        synthesis.meets_spec ? "good" : "bad",
      );
    }
  } catch (error) {
    setToast(errorText(error), "bad");
  } finally {
    store.busy = null;
    refresh();
  }
}

function bind(): void {
  el("#w-exit")?.addEventListener("click", () => {
    store.view = "design";
    refresh();
  });
  el("#w-back")?.addEventListener("click", () => {
    store.wizard.step = Math.max(0, store.wizard.step - 1);
    refresh();
  });
  el("#w-next")?.addEventListener("click", () => {
    if (store.wizard.step >= STEPS.length - 1) {
      store.view = "design";
    } else {
      store.wizard.step += 1;
    }
    refresh();
  });
  document.querySelectorAll<HTMLElement>("[data-wstep]").forEach((btn) => {
    btn.addEventListener("click", () => {
      store.wizard.step = Number(btn.dataset["wstep"] ?? 0);
      refresh();
    });
  });
  document.querySelectorAll<HTMLElement>("[data-power]").forEach((btn) => {
    btn.addEventListener("click", () => {
      store.wizard.power = (btn.dataset["power"] as WizardPower) ?? null;
      store.wizard.step = 1;
      refresh();
    });
  });
  document.querySelectorAll<HTMLElement>("[data-family]").forEach((btn) => {
    btn.addEventListener("click", () => {
      store.wizard.family = (btn.dataset["family"] as Requirements["family"]) ?? null;
      store.wizard.step = 2;
      refresh();
    });
  });
  el("#w-band")?.addEventListener("change", () => {
    store.wizard.band_id = (el<HTMLSelectElement>("#w-band")?.value ?? "").trim();
    refresh();
  });
  el("#w-att")?.addEventListener("change", () => {
    const value = Number(el<HTMLInputElement>("#w-att")?.value ?? 40);
    store.wizard.rejection_db = Number.isFinite(value) ? Math.min(120, Math.max(10, value)) : 40;
    refresh();
  });
  el("#w-design")?.addEventListener("click", () => void runDesign());
  el("#w-open-sim")?.addEventListener("click", () => {
    store.view = "simulation";
    refresh();
  });
  el("#w-goto-power")?.addEventListener("click", () => {
    store.wizard.step = 0;
    refresh();
  });
  el("#w-goto-design")?.addEventListener("click", () => {
    store.wizard.step = 3;
    refresh();
  });
  el("#w-open-build")?.addEventListener("click", () => openComponentTab("build"));
  el("#w-open-inductor")?.addEventListener("click", () => {
    openComponentTab("inductor", { freqHz: designFrequency() });
  });
  document.querySelectorAll<HTMLElement>("[data-wind]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const targetH = Number(btn.dataset["wind"]) * 1e-9;
      const freqHz = Number(btn.dataset["freq"] ?? 14e6);
      openComponentTab("inductor", { targetH, freqHz });
    });
  });
  el("#w-vna")?.addEventListener("click", () => {
    store.view = "nanovna";
    refresh();
  });
  el("#w-tune")?.addEventListener("click", () => {
    store.view = "tune";
    refresh();
  });
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

export function renderWizard(root: HTMLElement): void {
  const step = Math.max(0, Math.min(store.wizard.step, STEPS.length - 1));
  const body =
    step === 0
      ? powerStepHtml()
      : step === 1
        ? filterStepHtml()
        : step === 2
          ? bandStepHtml()
          : step === 3
            ? designStepHtml()
            : step === 4
              ? partsStepHtml()
              : step === 5
                ? buildStepHtml()
                : testStepHtml();

  root.innerHTML = `
    <div class="page-head">
      <div>
        <h1 class="page-title">Build wizard</h1>
        <div class="page-sub">A short path from the power level to a measured filter. Every result uses the same engine as the full interface. Leave at any step and continue there.</div>
      </div>
      <div class="page-actions">
        <button class="btn" id="w-exit">Exit to designer</button>
      </div>
    </div>
    <div class="wiz-steps">${STEPS.map((label, index) => {
      const cls = index === step ? "active" : index < step ? "done" : "";
      return `<button class="wiz-step ${cls}" data-wstep="${index}"><span class="n">${
        index < step ? "\u2713" : index + 1
      }</span>${esc(label)}</button>`;
    }).join("")}</div>
    ${body}
    <div class="wiz-nav">
      <button class="btn" id="w-back" ${step === 0 ? "disabled" : ""}>Back</button>
      <span class="pos">Step ${step + 1} of ${STEPS.length} \u00b7 ${esc(STEPS[step] ?? "")}</span>
      <span class="spacer"></span>
      <button class="btn primary" id="w-next">${step === STEPS.length - 1 ? "Finish" : "Next"}</button>
    </div>`;

  bind();
}
