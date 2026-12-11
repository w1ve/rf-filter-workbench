// Types mirror the Rust structs that cross the Tauri command boundary.
// Field names are snake_case because that is how serde serialises them.

export type Family = "LowPass" | "HighPass" | "BandPass" | "BandStop";
export type ResponseType = "Butterworth" | "ChebyshevI" | "Bessel";
export type Placement = "Series" | "Shunt";
export type ElementKind = "Inductor" | "Capacitor" | "SeriesLc" | "ParallelLc" | "Resistor";

export interface Requirements {
  family: Family;
  response: ResponseType;
  order: number | null;
  passband_low_hz: number;
  passband_high_hz: number;
  stopband_low_hz: number | null;
  stopband_high_hz: number | null;
  stopband_attenuation_db: number;
  ripple_db: number;
  rs_ohm: number;
  rl_ohm: number;
}

export interface Cx {
  re: number;
  im: number;
}

export interface Part {
  part_id: string | null;
  kind: "Capacitor" | "Inductor" | "Resistor";
  label: string;
  values: number[];
  combo: "Single" | "Series" | "Parallel";
  tolerance_pct: number;
  voltage_v: number | null;
  current_a: number | null;
  provenance: string;
  details: Record<string, string>;
}

export interface Branch {
  designator: string;
  placement: Placement;
  kind: ElementKind;
  l_series: number | null;
  c_series: number | null;
  l_parallel: number | null;
  c_parallel: number | null;
  r_series: number | null;
  ideal: number | null;
  part: Part | null;
  note: string | null;
}

export interface Network {
  rs_ohm: number;
  rl_ohm: number;
  transformer_ratio: number | null;
  branches: Branch[];
}

export interface Sweep {
  start_hz: number;
  stop_hz: number;
  points: number;
  frequencies: number[];
  s11: Cx[];
  s21: Cx[];
  s12: Cx[];
  s22: Cx[];
  zin: Cx[];
  zout: Cx[];
  group_delay_s: number[];
}

export interface SweepConfig {
  start_hz: number;
  stop_hz: number;
  points: number;
}

export interface FilterMetrics {
  passband_max_gain_db: number;
  passband_min_gain_db: number;
  insertion_loss_db: number;
  passband_ripple_db: number;
  return_loss_min_db: number;
  vswr_max: number;
  stopband_min_attenuation_db: number;
  cutoff_low_hz: number | null;
  cutoff_high_hz: number | null;
  bandwidth_hz: number | null;
  center_freq_hz: number | null;
  group_delay_s: number | null;
  passband_low_hz: number;
  passband_high_hz: number;
  stopband_low_hz: number | null;
  stopband_high_hz: number | null;
}

export interface Synthesis {
  requirements: Requirements;
  order: number;
  g_values: number[];
  network: Network;
  metrics: FilterMetrics;
  meets_spec: boolean;
  warnings: string[];
  notes: string[];
  sweep: SweepConfig;
}

export interface ChosenPart {
  designator: string;
  ideal_value: number;
  chosen_value: number;
  error_pct: number;
  unit: string;
  description: string;
  combo: string;
  values: number[];
}

export interface RealizeOptions {
  series: "E6" | "E12" | "E24" | "E48" | "E96";
  capacitor_tolerance_pct: number;
  inductor_tolerance_pct: number;
  tolerance_frac: number;
  allow_combinations: boolean;
  optimize: boolean;
  max_passes: number;
  round_inductors: boolean;
}

export interface RealizedDesign {
  network: Network;
  metrics: FilterMetrics;
  ideal_metrics: FilterMetrics;
  meets_spec: boolean;
  chosen: ChosenPart[];
  deviations: string[];
  warnings: string[];
  sweep: SweepConfig;
  cost: number;
}

export interface ToleranceResult {
  runs: number;
  frequencies: number[];
  min_db: number[];
  max_db: number[];
  mean_db: number[];
  p05_db: number[];
  p95_db: number[];
  pass_rate: number;
  worst_case: FilterMetrics | null;
  notes: string[];
}

export interface SensitivityEntry {
  designator: string;
  kind: string;
  step: number;
  delta_cutoff_pct: number | null;
  delta_stopband_db: number;
  delta_insertion_loss_db: number;
  influence: number;
}

export interface AnalysisBundle {
  metrics: FilterMetrics;
  tolerance: ToleranceResult;
  sensitivity: SensitivityEntry[];
}

export interface BranchStress {
  designator: string;
  kind: string;
  v_peak: number;
  v_rms: number;
  i_peak: number;
  i_rms: number;
  dissipation_w: number;
  voltage_margin_pct: number | null;
  current_margin_pct: number | null;
  flux_mt: number | null;
  saturation_margin_pct: number | null;
  notes: string[];
}

export interface PowerConditions {
  forward_power_w: number;
  mode: "Cw" | "Ssb" | "Fm" | "Digital" | "Am" | "Custom";
  duty_cycle: number;
  ambient_c: number;
  design_margin_pct: number;
}

export interface PowerReport {
  conditions: PowerConditions;
  branches: BranchStress[];
  total_dissipation_w: number;
  source_voltage_peak_v: number;
  warnings: string[];
  notes: string[];
}

export interface CalibrationInfo {
  status: string;
  collected: string[];
  saved_slot: number | null;
  note: string;
}

export interface DeviceSummary {
  model: string;
  firmware: string;
  profile: string;
  serial: string | null;
}

export interface MeasurementRecord {
  id: string;
  label: string;
  taken_unix: number;
  source: "Device" | "Imported" | "Mock";
  device: DeviceSummary | null;
  reference_ohm: number;
  calibration: CalibrationInfo;
  sweep: Sweep;
  notes: string;
}

export interface CompareRow {
  label: string;
  designed: number | null;
  measured: number | null;
  unit: string;
  delta_pct: number | null;
}

export interface Comparison {
  simulated: FilterMetrics;
  measured: FilterMetrics;
  rows: CompareRow[];
  warnings: string[];
}

export interface TuningSuggestion {
  designator: string;
  unit: string;
  current_value: number;
  suggested_value: number;
  change_pct: number;
  rationale: string;
}

export interface TuningReport {
  suggestions: TuningSuggestion[];
  confidence: "High" | "Medium" | "Low";
  residual: number;
  simulated_before: FilterMetrics;
  simulated_after: FilterMetrics | null;
  measured: FilterMetrics | null;
  notes: string[];
  warnings: string[];
}

export interface Capabilities {
  s11: boolean;
  s21: boolean;
  s12: boolean;
  s22: boolean;
  reverse_requires_swap: boolean;
  host_calibration: boolean;
  readable_cal_status: boolean;
  min_points: number;
  max_points: number;
  max_freq_hz: number;
  raw_samples: boolean;
}

export interface DeviceInfo {
  model: string;
  firmware: string;
  profile: string;
  serial: string | null;
  capabilities: Capabilities;
  hardware_verified: boolean;
  notes: string[];
}

export interface CalibrationStatus {
  status: string;
  standards: string[];
  applied: boolean;
  detail: string;
}

export interface ConnectionInfo {
  info: DeviceInfo;
  calibration: CalibrationStatus;
  transport: string;
}

export interface PortChoice {
  path: string;
  label: string;
  known_model: string | null;
  protocol: "Auto" | "Legacy" | "V2" | "Mock";
  note: string;
}

export interface BandPreset {
  id: string;
  name: string;
  low_hz: number;
  high_hz: number;
  note: string;
}

export interface Core {
  id: string;
  name: string;
  kind: "Air" | "PowderedIronToroid" | "FerriteToroid" | "Unknown";
  material: string;
  al_nh_per_turn2: number | null;
  ae_mm2: number | null;
  le_mm: number | null;
  od_mm: number | null;
  id_mm: number | null;
  height_mm: number | null;
  mu_i: number | null;
  b_sat_mt: number | null;
  min_freq_hz: number | null;
  max_freq_hz: number | null;
  provenance: string;
  source: string | null;
  notes: string | null;
}

export interface CoreLibrary {
  schema_version: number;
  cores: Core[];
}

export interface InventoryItem {
  id: string;
  kind: "Capacitor" | "Inductor" | "Resistor" | "Core" | "Connector" | "Other";
  label: string;
  value: number | null;
  quantity: number;
  tolerance_pct: number | null;
  voltage_v: number | null;
  technology: string | null;
  provenance: string;
  source: string | null;
  notes: string | null;
  attributes: Record<string, string>;
}

export interface Inventory {
  schema_version: number;
  items: InventoryItem[];
}

export interface WindingPlan {
  target_h: number;
  core_name: string | null;
  turns: number;
  turns_whole: number;
  actual_h: number;
  error_pct: number;
  wire_length_m: number;
  wire_diameter_mm: number | null;
  wire_awg: number | null;
  r_dc_ohm: number | null;
  r_ac_ohm: number | null;
  q_estimate: number | null;
  srf_hz_estimate: number | null;
  flux_mt_at_peak: number | null;
  warnings: string[];
  notes: string[];
  guidance: string;
}

export interface Project {
  schema_version: number;
  id: string;
  name: string;
  notes: string;
  created_unix: number;
  modified_unix: number;
  requirements: Requirements | null;
  synthesis: Synthesis | null;
  realized: RealizedDesign | null;
  power_conditions: PowerConditions | null;
  power_report: PowerReport | null;
  measurements: MeasurementRecord[];
  revisions: Revision[];
  settings: {
    realize: RealizeOptions;
    air_core_coil_mm: [number, number, number] | null;
    core_ids: string[];
  };
}

export interface Revision {
  id: string;
  label: string;
  created_unix: number;
  note: string;
  requirements: Requirements | null;
  order: number | null;
  component_changes: string[];
  measurement_id: string | null;
}

export interface AppInfo {
  version: string;
  platform: string;
  data_dir: string;
  engine: string;
  device_connected: boolean;
}

export interface LogEntry {
  at: number;
  level: string;
  message: string;
}

export interface LogLine {
  direction: string;
  bytes: number;
  text: string;
}
