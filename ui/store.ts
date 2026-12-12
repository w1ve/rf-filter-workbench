// Shared application state and the small helpers every view uses.

import type {
  AnalysisBundle,
  Requirements,
  AppInfo,
  BandPreset,
  CapCatalog,
  CoaxCable,
  CoaxDesign,
  CoaxPlan,
  CoaxRequest,
  CoaxTuningReport,
  Comparison,
  ConnectionInfo,
  CoreCatalogInfo,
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
  | "wizard"
  | "projects"
  | "design"
  | "coax"
  | "components"
  | "schematic"
  | "simulation"
  | "nanovna"
  | "tune"
  | "reports"
  | "diagnostics";

/// Power class the wizard user picked. The watt value feeds the stress check.
export type WizardPower = "receive" | "100w" | "1500w";

/// Wizard answers. They live in memory only; the design they produce is saved
/// with the project like any other design.
export interface WizardState {
  step: number;
  power: WizardPower | null;
  family: Requirements["family"] | null;
  band_id: string;
  rejection_db: number;
}

export function defaultWizard(): WizardState {
  return { step: 0, power: null, family: null, band_id: "", rejection_db: 40 };
}

export interface Store {
  view: ViewId;
  wizard: WizardState;
  project: Project;
  synthesis: Synthesis | null;
  realized: RealizedDesign | null;
  coax: CoaxDesign | null;
  coaxCables: CoaxCable[];
  coaxPlans: CoaxPlan[];
  coaxTuning: CoaxTuningReport | null;
  coaxRequest: CoaxRequest;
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
  catalog: CoreCatalogInfo | null;
  capCatalog: CapCatalog | null;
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
    schema_version: 2,
    id: `prj-${now}`,
    name: "Untitled filter",
    notes: "",
    created_unix: now,
    modified_unix: now,
    requirements: defaultRequirements(),
    synthesis: null,
    realized: null,
    coax: null,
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

export function defaultCoaxRequest(): CoaxRequest {
  return {
    family: "BandPass",
    cable_id: "belden-8267",
    band_id: "20m",
    passband_low_hz: 14.0e6,
    passband_high_hz: 14.35e6,
    stopband_low_hz: 13.3e6,
    stopband_high_hz: 15.07e6,
    passband_loss_db: 1.0,
    stopband_attenuation_db: 15.0,
    stub_count: 0,
    stub_termination: "Open",
    stub_spacing_m: 0,
    through_length_m: 0.05,
    system_z0_ohm: 50,
    sweep: { start_hz: 1e6, stop_hz: 30e6, points: 801 },
  };
}

export function coaxRequestFromDesign(design: CoaxDesign): CoaxRequest {
  const f = design.filter;
  return {
    family: f.family,
    cable_id: f.cable_id,
    band_id: f.plan_id.startsWith("k2tr-") ? `${f.plan_id.slice(5)}m` : "custom",
    passband_low_hz: f.passband_low_hz,
    passband_high_hz: f.passband_high_hz,
    stopband_low_hz: f.stopband_low_hz,
    stopband_high_hz: f.stopband_high_hz,
    passband_loss_db: f.passband_loss_db,
    stopband_attenuation_db: f.stopband_attenuation_db,
    stub_count: f.source === "K2TR plan" ? 0 : f.stubs.length,
    stub_termination: f.stubs[0]?.termination ?? "Open",
    stub_spacing_m: f.stub_spacing_m,
    through_length_m: f.through_length_m,
    system_z0_ohm: f.system_z0_ohm,
    sweep: f.sweep,
  };
}

/// Requirement that an amateur band preset gives for a filter family.
///
/// A transmitter output filter acts on the second harmonic, so a low-pass puts
/// its stopband at the lowest second harmonic (twice the band bottom edge). A
/// tighter stopband would demand an order that cannot be built.
/// Band filters put the stopband a tenth of the frequency away, which is a
/// buildable skirt. These are starting points, not rules.
export function bandRequirements(band: BandPreset, family: Requirements["family"]): Requirements {
  const lo = band.low_hz;
  const hi = band.high_hz;
  const width = Math.max(hi - lo, lo * 0.02);
  const spread = Math.max(width * 2, lo * 0.1);
  switch (family) {
    case "LowPass":
      return {
        family,
        response: "ChebyshevI",
        order: null,
        passband_low_hz: 0,
        passband_high_hz: hi,
        stopband_low_hz: lo * 2,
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
        stopband_high_hz: lo * 0.75,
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
        stopband_low_hz: lo - spread,
        stopband_high_hz: hi + spread,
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
        passband_low_hz: lo - spread,
        passband_high_hz: hi + spread,
        stopband_low_hz: lo,
        stopband_high_hz: hi,
        stopband_attenuation_db: 40,
        ripple_db: 0.1,
        rs_ohm: 50,
        rl_ohm: 50,
      };
  }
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
    prefer_stock_parts: true,
  };
}

export const store: Store = {
  view: "design",
  wizard: defaultWizard(),
  project: newProject(),
  synthesis: null,
  realized: null,
  coax: null,
  coaxCables: [],
  coaxPlans: [],
  coaxTuning: null,
  coaxRequest: defaultCoaxRequest(),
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
  cores: { schema_version: 1, catalog_version: 0, cores: [] },
  catalog: null,
  capCatalog: null,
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
