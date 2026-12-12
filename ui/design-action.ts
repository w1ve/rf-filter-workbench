// One design action, shared by the Designer and the Build wizard.
//
// Both views must leave the application in the same state: a synthesis, the
// chosen parts, the simulated response and a cleared analysis. They differ only
// in how they describe the result.

import { call } from "./api";
import { store, touchProject } from "./store";
import type {
  Network,
  PowerConditions,
  PowerReport,
  RealizeOptions,
  RealizedDesign,
  Requirements,
  Synthesis,
  Sweep,
} from "./types";

export interface DesignOutcome {
  synthesis: Synthesis;
  realized: RealizedDesign;
}

/// Simulate a network against its synthesis: realised response and ideal trace.
export async function simulateDesign(
  synthesis: Synthesis,
  network: Network,
): Promise<Sweep> {
  store.simulation = await call<Sweep>("simulate_response", {
    network,
    req: synthesis.requirements,
  });
  store.idealSweep = await call<Sweep>("simulate", {
    network: synthesis.network,
    sweep: synthesis.sweep,
  });
  store.analysis = null;
  return store.simulation;
}

/// Select parts for an existing synthesis and simulate the result.
export async function realiseDesign(
  synthesis: Synthesis,
  options: RealizeOptions,
): Promise<RealizedDesign> {
  const realized = await call<RealizedDesign>("realize_design", {
    synth: synthesis,
    options,
    conditions: store.powerConditions,
  });
  store.realized = realized;
  store.project.realized = realized;
  store.project.settings.realize = options;
  await simulateDesign(synthesis, realized.network);
  return realized;
}

/// Synthesise a requirement, select parts and simulate both responses.
export async function designFilter(
  req: Requirements,
  options: RealizeOptions,
): Promise<DesignOutcome> {
  store.project.requirements = req;
  const synthesis = await call<Synthesis>("synthesize", { req });

  store.synthesis = synthesis;
  store.project.synthesis = synthesis;
  store.realized = null;
  store.simulation = null;
  store.analysis = null;
  store.power = null;
  store.comparison = null;
  store.tuning = null;
  store.selectedBranch = synthesis.network.branches[0] ?? null;

  const realized = await realiseDesign(synthesis, options);
  touchProject();
  return { synthesis, realized };
}

/// Run the power and stress check over the design passband.
export async function analyseStress(
  network: Network,
  conditions: PowerConditions,
  req: Requirements,
): Promise<PowerReport> {
  const cutoff = req.passband_high_hz || req.passband_low_hz;
  const report = await call<PowerReport>("power_analysis", {
    network,
    conditions,
    f_low_hz: req.passband_low_hz > 0 ? req.passband_low_hz : cutoff * 0.8,
    f_high_hz: req.passband_high_hz > 0 ? req.passband_high_hz : cutoff * 1.2,
    cores: [],
  });
  store.power = report;
  store.project.power_conditions = conditions;
  store.project.power_report = report;
  touchProject();
  return report;
}
