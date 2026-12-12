// Display formatting. The engine works in SI units; only this file converts.

import type { Branch } from "./types";

const PREFIXES: Array<[number, string]> = [
  [1e9, "G"],
  [1e6, "M"],
  [1e3, "k"],
  [1, ""],
  [1e-3, "m"],
  [1e-6, "u"],
  [1e-9, "n"],
  [1e-12, "p"],
];

export function si(value: number | null | undefined, unit: string, digits = 3): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return "--";
  const a = Math.abs(value);
  if (a === 0) return `0 ${unit}`.trim();
  for (const [scale, prefix] of PREFIXES) {
    if (a >= scale) {
      const scaled = value / scale;
      return `${scaled.toFixed(digits)} ${prefix}${unit}`.trim();
    }
  }
  return `${(value / 1e-12).toFixed(digits)} p${unit}`.trim();
}

/// Value of a ladder element, with both reactances of a resonator when it has
/// them. The build list and the wizard both print this.
export function elementValue(branch: Branch): string {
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

export function hz(value: number | null | undefined, digits = 4): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return "--";
  if (Math.abs(value) >= 1e6) return `${(value / 1e6).toFixed(digits)} MHz`;
  if (Math.abs(value) >= 1e3) return `${(value / 1e3).toFixed(digits)} kHz`;
  return `${value.toFixed(0)} Hz`;
}

export function mhz(value: number | null | undefined, digits = 4): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return "--";
  return `${(value / 1e6).toFixed(digits)} MHz`;
}

export function db(value: number | null | undefined, digits = 2): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return "--";
  return `${value.toFixed(digits)} dB`;
}

export function num(value: number | null | undefined, digits = 2): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return "--";
  return value.toFixed(digits);
}

export function pct(value: number | null | undefined, digits = 1): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return "--";
  const sign = value > 0 ? "+" : "";
  return `${sign}${value.toFixed(digits)} %`;
}

export function ind(value: number | null | undefined): string {
  return si(value, "H", 3);
}

export function cap(value: number | null | undefined): string {
  return si(value, "F", 3);
}

/** Host name of a source URL, for a short link label. */
export function sourceHost(url: string | null | undefined): string {
  if (!url) return "";
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
}

/** A link that opens in the user's browser, or plain text when it is not a URL. */
export function extLink(url: string | null | undefined, label?: string): string {
  if (!url || !/^https?:\/\//i.test(url)) return esc(label ?? url ?? "--");
  return `<a class="ext" href="${esc(url)}" data-ext="${esc(url)}" title="${esc(url)}">${esc(
    label ?? sourceHost(url),
  )}</a>`;
}

export function esc(text: unknown): string {
  return String(text ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

export function dateOf(unix: number | null | undefined): string {
  if (!unix) return "--";
  const d = new Date(unix * 1000);
  return d.toLocaleString(undefined, {
    year: "numeric",
    month: "short",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function mag(c: { re: number; im: number }): number {
  return Math.hypot(c.re, c.im);
}

export function cxDb(c: { re: number; im: number }): number {
  const m = mag(c);
  return m <= 0 ? -300 : 20 * Math.log10(m);
}

/** Linear interpolation of one series onto another x grid; NaN outside. */
export function onGrid(xs: number[], ys: number[], targets: number[]): number[] {
  const out: number[] = [];
  let j = 0;
  for (const t of targets) {
    if (t < xs[0] || t > xs[xs.length - 1]) {
      out.push(Number.NaN);
      continue;
    }
    while (j < xs.length - 2 && xs[j + 1] < t) j += 1;
    const x0 = xs[j];
    const x1 = xs[j + 1] ?? x0;
    const y0 = ys[j];
    const y1 = ys[j + 1] ?? y0;
    const k = x1 === x0 ? 0 : (t - x0) / (x1 - x0);
    out.push(y0 + k * (y1 - y0));
  }
  return out;
}

export function cxPhase(c: { re: number; im: number }): number {
  return (Math.atan2(c.im, c.re) * 180) / Math.PI;
}

export function cutoffHz(req: {
  family: string;
  passband_low_hz: number;
  passband_high_hz: number;
}): number {
  if (req.family === "LowPass") return req.passband_high_hz;
  if (req.family === "HighPass") return req.passband_low_hz;
  return Math.sqrt(req.passband_low_hz * req.passband_high_hz);
}

export function familyLabel(f: string): string {
  switch (f) {
    case "LowPass": return "Low-pass";
    case "HighPass": return "High-pass";
    case "BandPass": return "Band-pass";
    case "BandStop": return "Band-stop";
    default: return f;
  }
}

export function responseLabel(r: string): string {
  switch (r) {
    case "Butterworth": return "Butterworth";
    case "ChebyshevI": return "Chebyshev I";
    case "Bessel": return "Bessel";
    default: return r;
  }
}

export function elementLabel(k: string): string {
  switch (k) {
    case "Inductor": return "L";
    case "Capacitor": return "C";
    case "SeriesLc": return "series LC";
    case "ParallelLc": return "parallel LC";
    case "Resistor": return "R";
    default: return k;
  }
}

export function download(name: string, text: string, mime = "text/plain"): void {
  const blob = new Blob([text], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
