// Vector schematic renderer for the realisable ladder.
//
// Draws the actual selected network: series elements on the signal line, shunt
// elements to ground, reference designators, values and the input/output ports.
// Each component is clickable (`data-designator`).

import type { Branch, Network } from "./types";
import { cap, esc, extLink, ind } from "./format";

const SLOT = 148;
const MARGIN = 84;
const MAIN_Y = 132;
const GND_Y = 262;
const SYM = 80;

function wire(x1: number, y1: number, x2: number, y2: number): string {
  return `<line class="sch-wire" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" />`;
}

function arcs(x: number, y: number, length: number, vertical: boolean, count = 4): string {
  const step = length / count;
  let d = vertical ? `M ${x} ${y}` : `M ${x} ${y}`;
  for (let i = 0; i < count; i += 1) {
    d += vertical
      ? ` a ${step / 2} ${step / 2} 0 0 1 0 ${step}`
      : ` a ${step / 2} ${step / 2} 0 0 1 ${step} 0`;
  }
  return `<path class="sch-symbol" d="${d}" />`;
}

function plates(x: number, y: number, vertical: boolean): string {
  if (vertical) {
    return (
      `<line class="sch-wire" x1="${x}" y1="${y - 22}" x2="${x}" y2="${y - 4}" />` +
      `<line class="sch-symbol" x1="${x - 13}" y1="${y - 4}" x2="${x + 13}" y2="${y - 4}" />` +
      `<line class="sch-symbol" x1="${x - 13}" y1="${y + 4}" x2="${x + 13}" y2="${y + 4}" />` +
      `<line class="sch-wire" x1="${x}" y1="${y + 4}" x2="${x}" y2="${y + 22}" />`
    );
  }
  return (
    `<line class="sch-wire" x1="${x - 22}" y1="${y}" x2="${x - 5}" y2="${y}" />` +
    `<line class="sch-symbol" x1="${x - 5}" y1="${y - 14}" x2="${x - 5}" y2="${y + 14}" />` +
    `<line class="sch-symbol" x1="${x + 5}" y1="${y - 14}" x2="${x + 5}" y2="${y + 14}" />` +
    `<line class="sch-wire" x1="${x + 5}" y1="${y}" x2="${x + 22}" y2="${y}" />`
  );
}

function ground(x: number, y: number): string {
  return (
    `<line class="sch-symbol" x1="${x - 15}" y1="${y}" x2="${x + 15}" y2="${y}" />` +
    `<line class="sch-symbol" x1="${x - 9}" y1="${y + 6}" x2="${x + 9}" y2="${y + 6}" />` +
    `<line class="sch-symbol" x1="${x - 4}" y1="${y + 12}" x2="${x + 4}" y2="${y + 12}" />`
  );
}

function parallelLc(x: number, y: number, vertical: boolean): string {
  if (!vertical) {
    const top = y - 34;
    const bottom = y;
    return (
      `<path class="sch-wire" d="M ${x - 34} ${bottom} L ${x - 34} ${top} L ${x + 34} ${top} L ${x + 34} ${bottom}" />` +
      arcs(x - 34, top, SYM * 0.6, true, 3) +
      plates(x + 34, top + SYM * 0.3, true)
    );
  }
  const left = x - 34;
  const right = x + 34;
  const top = y - SYM / 2;
  const bottom = y + SYM / 2;
  return (
    `<path class="sch-wire" d="M ${left} ${top} L ${left} ${bottom} L ${right} ${bottom} L ${right} ${top}" />` +
    arcs(left, top, SYM * 0.62, true, 3) +
    plates(right, top + SYM * 0.31, true)
  );
}

function symbolFor(branch: Branch, x: number, y: number, vertical: boolean): string {
  switch (branch.kind) {
    case "Inductor":
      return arcs(x - SYM / 2, y, SYM, vertical);
    case "Capacitor":
      return plates(x, y, vertical);
    case "SeriesLc": {
      if (vertical) {
        return arcs(x, y - SYM / 2, SYM * 0.55, true, 3) + plates(x, y + SYM * 0.36, true);
      }
      return arcs(x - SYM / 2, y, SYM * 0.55, false, 3) + plates(x + SYM * 0.19, y, false);
    }
    case "ParallelLc":
      return parallelLc(x, y, vertical);
    default:
      return `<rect class="sch-symbol" x="${x - 20}" y="${y - 10}" width="40" height="20" />`;
  }
}

function valueText(branch: Branch): string {
  switch (branch.kind) {
    case "Inductor":
      return ind(branch.l_series ?? branch.ideal ?? null);
    case "Capacitor":
      return cap(branch.c_series ?? branch.ideal ?? null);
    case "SeriesLc":
    case "ParallelLc":
      return `${ind(branch.l_series ?? branch.l_parallel ?? null)} / ${cap(
        branch.c_series ?? branch.c_parallel ?? null,
      )}`;
    default:
      return "";
  }
}

export function renderSchematic(network: Network): string {
  const branches = network.branches;
  const width = Math.max(780, MARGIN * 2 + branches.length * SLOT);
  const height = 364;
  const parts: string[] = [];
  const half = SYM / 2;

  // Ports.
  const leftX = 30;
  const rightX = width - 30;
  const hasTransformer = network.transformer_ratio !== null;
  const tailX = hasTransformer ? rightX - 64 : rightX - 8;

  const centres = branches.map((_, i) => MARGIN + i * SLOT + SLOT / 2);
  const edges = branches.map((b, i) =>
    b.placement === "Series" ? [centres[i] - half, centres[i] + half] : [centres[i], centres[i]],
  );

  // The signal line: straight segments between element edges, so no wire is
  // hidden under a symbol.
  let cursor = leftX + 8;
  for (let i = 0; i < branches.length; i += 1) {
    parts.push(wire(cursor, MAIN_Y, edges[i][0], MAIN_Y));
    cursor = edges[i][1];
  }
  parts.push(wire(cursor, MAIN_Y, tailX, MAIN_Y));

  parts.push(
    `<line class="sch-wire" x1="${leftX}" y1="${MAIN_Y}" x2="${leftX + 8}" y2="${MAIN_Y}" />`,
    `<circle class="sch-port" cx="${leftX}" cy="${MAIN_Y}" r="6" />`,
    `<text class="sch-ref" x="${leftX}" y="${MAIN_Y - 18}" text-anchor="middle">IN</text>`,
    `<text class="sch-value" x="${leftX}" y="${MAIN_Y + 26}" text-anchor="middle">${network.rs_ohm} &#8486;</text>`,
    `<circle class="sch-port" cx="${rightX}" cy="${MAIN_Y}" r="6" />`,
    `<text class="sch-ref" x="${rightX}" y="${MAIN_Y - 18}" text-anchor="middle">OUT</text>`,
    `<text class="sch-value" x="${rightX}" y="${MAIN_Y + 26}" text-anchor="middle">${network.rl_ohm} &#8486;</text>`,
  );

  if (network.transformer_ratio !== null) {
    const tx = (tailX + rightX - 8) / 2;
    parts.push(
      `<path class="sch-symbol" d="M ${tx - 9} ${MAIN_Y - 16} a 6 6 0 0 1 0 12 a 6 6 0 0 1 0 12" />`,
      `<path class="sch-symbol" d="M ${tx + 9} ${MAIN_Y - 16} a 6 6 0 0 0 0 12 a 6 6 0 0 0 0 12" />`,
      `<text class="sch-value" x="${tx}" y="${MAIN_Y + 40}" text-anchor="middle">${network.transformer_ratio.toFixed(3)}:1</text>`,
    );
  }

  branches.forEach((branch, i) => {
    const cx = centres[i];
    if (branch.placement === "Shunt") {
      const top = MAIN_Y + 22;
      parts.push(
        `<circle class="sch-node" cx="${cx}" cy="${MAIN_Y}" r="3.5" />`,
        wire(cx, MAIN_Y, cx, top),
        `<g class="sch-part" data-designator="${esc(branch.designator)}">`,
        `<rect class="sch-hit" x="${cx - 40}" y="${top - 4}" width="80" height="${GND_Y - top + 16}" fill="transparent" />`,
        symbolFor(branch, cx, top + half, true),
        wire(cx, top + SYM, cx, GND_Y),
        ground(cx, GND_Y),
        `<text class="sch-ref" x="${cx}" y="${GND_Y + 30}" text-anchor="middle">${esc(branch.designator)}</text>`,
        `<text class="sch-value" x="${cx}" y="${GND_Y + 46}" text-anchor="middle">${esc(valueText(branch))}</text>`,
        `</g>`,
      );
    } else {
      parts.push(
        `<g class="sch-part" data-designator="${esc(branch.designator)}">`,
        `<rect class="sch-hit" x="${cx - half - 8}" y="${MAIN_Y - 56}" width="${SYM + 16}" height="112" fill="transparent" />`,
        symbolFor(branch, cx, MAIN_Y, false),
        `<text class="sch-ref" x="${cx}" y="${MAIN_Y - 46}" text-anchor="middle">${esc(branch.designator)}</text>`,
        `<text class="sch-value" x="${cx}" y="${MAIN_Y + 44}" text-anchor="middle">${esc(valueText(branch))}</text>`,
        `</g>`,
      );
    }
  });

  // Legend.
  parts.push(
    `<text class="sch-ref" x="${MARGIN - 54}" y="${height - 14}">Signal path left to right. Shunt elements return to the common ground.</text>`,
    `<text class="sch-ref" x="${width - MARGIN + 54}" y="${height - 14}" text-anchor="end">${branches.length} elements</text>`,
  );

  // Inline styles so an exported SVG looks the same outside the application.
  const style = `<style>
    .sch-wire { stroke: #7c93a6; stroke-width: 2; fill: none; }
    .sch-symbol { stroke: #d8e3ec; stroke-width: 2; fill: none; }
    .sch-node { fill: #7c93a6; }
    .sch-port { fill: none; stroke: #49c2d8; stroke-width: 2; }
    .sch-ref { fill: #8399ab; font-family: sans-serif; font-size: 11px; }
    .sch-value { fill: #f0aa30; font-family: monospace; font-size: 11px; }
    .sch-hit { fill: transparent; }
  </style>`;

  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}" role="img" aria-label="Filter schematic">
    ${style}
    <rect x="0" y="0" width="${width}" height="${height}" fill="none" />
    ${parts.join("\n")}
  </svg>`;
}

export function branchDetails(branch: Branch): Array<[string, string]> {
  const rows: Array<[string, string]> = [];
  if (branch.l_series !== null) rows.push(["Series inductance", ind(branch.l_series)]);
  if (branch.c_series !== null) rows.push(["Series capacitance", cap(branch.c_series)]);
  if (branch.l_parallel !== null) rows.push(["Parallel inductance", ind(branch.l_parallel)]);
  if (branch.c_parallel !== null) rows.push(["Parallel capacitance", cap(branch.c_parallel)]);
  if (branch.r_series !== null) rows.push(["Series resistance", `${branch.r_series.toFixed(4)} \u03a9`]);
  if (branch.part) {
    rows.push(["Part", branch.part.label || "--"]);
    if (branch.part.part_id) {
      rows.push(["Order code", `<span class="mono">${esc(branch.part.part_id)}</span>`]);
    }
    rows.push(["Combination", branch.part.combo]);
    rows.push(["Tolerance", `${branch.part.tolerance_pct} %`]);
    if (branch.part.voltage_v !== null) rows.push(["Voltage rating", `${branch.part.voltage_v} V`]);
    rows.push(["Data source", branch.part.provenance]);
    const url = branch.part.details["source"];
    if (url) rows.push(["Datasheet", extLink(url, "open the part page")]);
    const note = branch.part.details["notes"];
    if (note) rows.push(["Data note", esc(note)]);
  }
  if (branch.inductor_part) {
    const coil = branch.inductor_part;
    rows.push(["Coil part", coil.label || "--"]);
    if (coil.part_id) {
      rows.push(["Coil order code", `<span class="mono">${esc(coil.part_id)}</span>`]);
    }
    rows.push(["Coil tolerance", `${coil.tolerance_pct} %`]);
    if (coil.voltage_v !== null) rows.push(["Coil voltage rating", `${coil.voltage_v} V`]);
    const coilUrl = coil.details["source"];
    if (coilUrl) rows.push(["Coil datasheet", extLink(coilUrl, "open the coil page")]);
    const coilNote = coil.details["notes"];
    if (coilNote) rows.push(["Coil data note", esc(coilNote)]);
  }
  return rows;
}
