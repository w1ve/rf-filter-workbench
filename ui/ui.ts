// Small HTML builders shared by the views.

import type { FilterMetrics, Requirements } from "./types";
import { db, esc, familyLabel, hz, mhz, num, pct } from "./format";

export function qs<T extends Element>(selector: string, root: ParentNode = document): T {
  const el = root.querySelector<T>(selector);
  if (!el) throw new Error(`Missing element ${selector}`);
  return el;
}

export function qsa<T extends Element>(selector: string, root: ParentNode = document): T[] {
  return Array.from(root.querySelectorAll<T>(selector));
}

export function stat(key: string, value: string, cls = ""): string {
  return `<div class="stat ${cls}"><div class="k">${esc(key)}</div><div class="v">${value}</div></div>`;
}

export function statsRow(items: Array<[string, string, string?]>): string {
  return `<div class="stat-row">${items
    .map(([k, v, c]) => stat(k, v, c ?? ""))
    .join("")}</div>`;
}

export function banner(kind: "info" | "warn" | "bad" | "good", text: string, title = ""): string {
  const icon = kind === "bad" ? "!" : kind === "warn" ? "!" : kind === "good" ? "\u2713" : "i";
  return `<div class="banner ${kind}"><span class="b-ico">${icon}</span><div>${
    title ? `<b>${esc(title)}</b><br />` : ""
  }${text}</div></div>`;
}

export function notesBlock(warnings: string[] = [], notes: string[] = []): string {
  const parts: string[] = [];
  if (warnings.length) {
    parts.push(
      banner(
        "warn",
        `<ul class="list">${warnings.map((w) => `<li>${esc(w)}</li>`).join("")}</ul>`,
        warnings.length === 1 ? "Notice" : `${warnings.length} notices`,
      ),
    );
  }
  if (notes.length) {
    parts.push(
      `<details class="note" style="display:block"><summary style="cursor:pointer;color:var(--muted)">Method and data notes (${notes.length})</summary>
       <ul class="list" style="margin-top:8px">${notes.map((n) => `<li>${esc(n)}</li>`).join("")}</ul></details>`,
    );
  }
  return parts.length ? `<div class="stack">${parts.join("")}</div>` : "";
}

export interface Cell {
  text: string;
  cls?: string;
}

export function table(
  headers: Array<string | { text: string; cls?: string }>,
  rows: Array<Array<string | Cell>>,
  cls = "",
): string {
  const head = headers
    .map((h) =>
      typeof h === "string"
        ? `<th>${esc(h)}</th>`
        : `<th class="${h.cls ?? ""}">${esc(h.text)}</th>`,
    )
    .join("");
  const body = rows
    .map(
      (r) =>
        `<tr>${r
          .map((c) =>
            typeof c === "string"
              ? `<td>${c}</td>`
              : `<td class="${c.cls ?? ""}">${c.text}</td>`,
          )
          .join("")}</tr>`,
    )
    .join("");
  return `<div class="table-wrap ${cls}"><table><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table></div>`;
}

export function field(label: string, inner: string, hint = ""): string {
  return `<div class="field"><label>${esc(label)}</label>${inner}${
    hint ? `<div class="hint">${esc(hint)}</div>` : ""
  }</div>`;
}

export function opts<T extends string>(values: Array<[T, string]>, selected: T): string {
  return values
    .map(
      ([value, label]) =>
        `<option value="${esc(value)}"${value === selected ? " selected" : ""}>${esc(label)}</option>`,
    )
    .join("");
}

export function kv(rows: Array<[string, string]>): string {
  return `<dl class="kv">${rows
    .map(([k, v]) => `<dt>${esc(k)}</dt><dd>${v}</dd>`)
    .join("")}</dl>`;
}

/** Parse a frequency typed in MHz, with optional k/M/G suffix. */
export function toHz(text: string): number | null {
  const clean = text.trim().toLowerCase().replace(/\s+/g, "");
  if (!clean) return null;
  const match = /^(-?[0-9]*\.?[0-9]+(?:e[+-]?\d+)?)(k|m|g|hz|khz|mhz|ghz)?$/.exec(clean);
  if (!match) return null;
  const value = Number(match[1]);
  if (!Number.isFinite(value)) return null;
  const unit = match[2] ?? "m";
  switch (unit) {
    case "k":
    case "khz":
      return value * 1e3;
    case "m":
    case "mhz":
      return value * 1e6;
    case "g":
    case "ghz":
      return value * 1e9;
    case "hz":
      return value;
    default:
      return value * 1e6;
  }
}

export function fromHz(value: number | null | undefined): string {
  if (value === null || value === undefined) return "";
  return (value / 1e6).toPrecision(8).replace(/\.?0+$/, "");
}

export function metricCards(m: FilterMetrics, req: Requirements): string {
  const items: Array<[string, string, string?]> = [];
  const rlClass = m.return_loss_min_db >= 14 ? "good" : m.return_loss_min_db >= 10 ? "warn" : "bad";
  const ilClass = m.insertion_loss_db <= 0.5 ? "good" : m.insertion_loss_db <= 2 ? "warn" : "bad";
  items.push(["Insertion loss", db(m.insertion_loss_db), ilClass]);
  items.push(["Passband ripple", db(m.passband_ripple_db)]);
  items.push(["Return loss", db(m.return_loss_min_db), rlClass]);
  items.push(["Worst VSWR", `${num(m.vswr_max, 2)}:1`]);
  items.push([
    "Stopband rejection",
    db(m.stopband_min_attenuation_db),
    m.stopband_min_attenuation_db >= req.stopband_attenuation_db ? "good" : "warn",
  ]);
  if (m.cutoff_low_hz !== null && m.cutoff_high_hz !== null && req.family === "BandPass") {
    items.push(["Passband edges", `${mhz(m.cutoff_low_hz, 3)} - ${mhz(m.cutoff_high_hz, 3)}`]);
    items.push(["Bandwidth", `${mhz(m.bandwidth_hz, 3)}`]);
  } else if (req.family === "HighPass") {
    items.push(["-3 dB point", hz(m.cutoff_low_hz, 3)]);
  } else if (req.family === "BandStop") {
    items.push(["Stopband edges", `${mhz(m.cutoff_low_hz, 3)} - ${mhz(m.cutoff_high_hz, 3)}`]);
  } else {
    items.push(["-3 dB point", hz(m.cutoff_high_hz, 3)]);
  }
  items.push(["Group delay", m.group_delay_s === null ? "--" : `${(m.group_delay_s * 1e9).toFixed(1)} ns`]);
  return statsRow(items);
}

export function requirementSummary(req: Requirements): string {
  const rows: Array<[string, string]> = [
    ["Response", esc(req.response === "ChebyshevI" ? "Chebyshev I" : req.response)],
    ["Type", familyLabel(req.family)],
    ["Impedance", `${num(req.rs_ohm, 1)} \u03a9 in / ${num(req.rl_ohm, 1)} \u03a9 out`],
  ];
  if (req.family === "LowPass" || req.family === "HighPass") {
    rows.push(["Passband edge", hz(req.family === "LowPass" ? req.passband_high_hz : req.passband_low_hz, 4)]);
    rows.push([
      "Stopband edge",
      hz(req.family === "LowPass" ? req.stopband_low_hz : req.stopband_high_hz, 4),
    ]);
  } else {
    rows.push(["Passband", `${mhz(req.passband_low_hz, 3)} - ${mhz(req.passband_high_hz, 3)}`]);
    rows.push(["Stopband", `${mhz(req.stopband_low_hz ?? 0, 3)} - ${mhz(req.stopband_high_hz ?? 0, 3)}`]);
  }
  rows.push(["Rejection", db(req.stopband_attenuation_db)]);
  if (req.response === "ChebyshevI") rows.push(["Ripple", db(req.ripple_db)]);
  rows.push(["Order", req.order === null ? "automatic" : String(req.order)]);
  return kv(rows);
}

export function pctClass(value: number | null | undefined, limit = 5): string {
  if (value === null || value === undefined) return "";
  return Math.abs(value) <= limit ? "good" : Math.abs(value) <= 2 * limit ? "warn" : "bad";
}

export function deviationRows(deviations: string[]): string {
  if (!deviations.length) return "";
  return `<ul class="list tiny">${deviations.map((d) => `<li>${esc(d)}</li>`).join("")}</ul>`;
}

export function deltaText(value: number | null | undefined, unit = ""): string {
  if (value === null || value === undefined) return "--";
  return `${pct(value)}${unit}`;
}
