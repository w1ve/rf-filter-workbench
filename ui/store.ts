// Shared application state and the small helpers every view uses.

import type {
  AnalysisBundle,
  Requirements,
  AppInfo,
  BandPreset,
  Comparison,
  ConnectionInfo,
  CoreLibrary,
  Inventory,
  MeasurementRecord,
  PortChoice,
  PowerConditions,
  PowerReport,
  Project,
  RealizeOptions,
  RealizedDesign,
  Revision,
  Sweep,
  SweepConfig,
  Synthesis,
  TuningReport,
  WindingPlan,
} from "./types";
import type { Branch } from "./types";

export type ViewId =
  | "projects"
  | "design"
  | "components"
  | "schematic"
  | "simulation"
  | "nanovna"
  | "tune"
  | "reports"
  | "diagnostics";

export interface Store {
  view: ViewId;
  project: Project;
  synthesis: Synthesis | null;
  realized: RealizedDesign | null;
  simulation: Sweep | null;
  idealSweep: Sweep | null;
  analysis: AnalysisBundle | null;
  power: PowerReport | null;
  measurement: MeasurementRecord | null;
  comparison: Comparison | null;
  tuning: TuningReport | null;
  device: ConnectionInfo | null;
  ports: PortChoice[];
  bands: BandPreset[];
  cores: CoreLibrary;
  inventory: Inventory;
  appInfo: AppInfo | null;
  busy: string | null;
  toast: { text: string; kind: "good" | "bad" | "info" } | null;
  demo: boolean;
  selectedBranch: Branch | null;
  winding: WindingPlan | null;
  realize: RealizeOptions;
  powerConditions: PowerConditions;
  sweep: SweepConfig;
  selectedMeasurement: string | null;
  schematicSvg: string;
}

export function defaultRequirements(): Requirements {
  return {
    family: "LowPass",
    response: "ChebyshevI",
    order: null,
    passband_low_hz: 0,
    passband_high_hz: 30e6,
    stopband_low_hz: 60e6,
    stopband_high_hz: null,
    stopband_attenuation_db: 40,
    ripple_db: 0.1,
    rs_ohm: 50,
    rl_ohm: 50,
  };
}

export function newProject(): Project {
  const now = Math.floor(Date.now() / 1000);
  return {
    schema_version: 1,
    id: `prj-${now}`,
    name: "Untitled filter",
    notes: "",
    created_unix: now,
    modified_unix: now,
    requirements: defaultRequirements(),
    synthesis: null,
    realized: null,
    power_conditions: null,
    power_report: null,
    measurements: [],
    revisions: [],
    settings: {
      realize: defaultRealize(),
      air_core_coil_mm: null,
      core_ids: [],
    },
  };
}

export function defaultRealize(): RealizeOptions {
  return {
    series: "E24",
    capacitor_tolerance_pct: 5,
    inductor_tolerance_pct: 5,
    tolerance_frac: 0.2,
    allow_combinations: true,
    optimize: true,
    max_passes: 3,
    round_inductors: false,
  };
}

export const store: Store = {
  view: "design",
  project: newProject(),
  synthesis: null,
  realized: null,
  simulation: null,
  idealSweep: null,
  analysis: null,
  power: null,
  measurement: null,
  comparison: null,
  tuning: null,
  device: null,
  ports: [],
  bands: [],
  cores: { schema_version: 1, cores: [] },
  inventory: { schema_version: 1, items: [] },
  appInfo: null,
  busy: null,
  toast: null,
  demo: false,
  selectedBranch: null,
  winding: null,
  realize: defaultRealize(),
  powerConditions: {
    forward_power_w: 100,
    mode: "Ssb",
    duty_cycle: 0.4,
    ambient_c: 25,
    design_margin_pct: 50,
  },
  sweep: { start_hz: 1e6, stop_hz: 60e6, points: 401 },
  selectedMeasurement: null,
  schematicSvg: "",
};

let renderer: (() => void) | null = null;
let toastTimer: number | null = null;

export function setRenderer(fn: () => void): void {
  renderer = fn;
}

export function refresh(): void {
  renderer?.();
}

export function setToast(text: string, kind: "good" | "bad" | "info" = "info"): void {
  store.toast = { text, kind };
  if (toastTimer !== null) window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    store.toast = null;
    refresh();
  }, kind === "bad" ? 9000 : 5000);
  refresh();
}

export function touchProject(): void {
  store.project.modified_unix = Math.floor(Date.now() / 1000);
}

export function addRevision(label: string, note: string, changes: string[] = []): void {
  const rev: Revision = {
    id: `rev-${Date.now()}`,
    label,
    created_unix: Math.floor(Date.now() / 1000),
    note,
    requirements: store.project.requirements,
    order: store.synthesis?.order ?? null,
    component_changes: changes,
    measurement_id: store.measurement?.id ?? null,
  };
  store.project.revisions.push(rev);
  touchProject();
}

/** Error text from any thrown value. */
export function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}
