// Touchstone writer for the UI export path, so the same button works in the
// browser demo and in the packaged application.

import type { MeasurementRecord } from "./types";

export function writeS2p(record: MeasurementRecord): string {
  const s = record.sweep;
  const lines = [
    "! RF Filter Workbench measurement export",
    `! ${record.label}`,
    `! Source: ${record.source}`,
    `! Calibration: ${record.calibration.status}`,
    `! Note: ${record.calibration.note}`,
    `! Taken: ${new Date(record.taken_unix * 1000).toISOString()}`,
    `# Hz S RI R ${record.reference_ohm}`,
  ];
  for (let i = 0; i < s.frequencies.length; i += 1) {
    const pair = (c: { re: number; im: number } | undefined) =>
      c ? `${c.re.toPrecision(9)} ${c.im.toPrecision(9)}` : "0 0";
    lines.push(
      [
        s.frequencies[i].toPrecision(9),
        pair(s.s11[i]),
        pair(s.s21[i]),
        pair(s.s12[i]),
        pair(s.s22[i]),
      ].join(" "),
    );
  }
  return `${lines.join("\n")}\n`;
}
