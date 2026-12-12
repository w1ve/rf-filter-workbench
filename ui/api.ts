// Single entry point for backend calls.
//
// Inside Tauri the call goes to a Rust command. In a plain browser (design
// review, screenshots, CI) a read-only demo backend answers from
// `public/demo.json` and says so on screen.

import { invoke } from "@tauri-apps/api/core";

export const isTauri =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in (window as unknown as object);

type DemoData = Record<string, unknown>;
let demoData: DemoData | null = null;
let demoLoading: Promise<void> | null = null;

const DEMO_NOTE =
  "Browser demo: these are sample data from the built-in example design. " +
  "Start the desktop application for live synthesis and measurements.";

async function loadDemo(): Promise<DemoData> {
  if (demoData) return demoData;
  if (!demoLoading) {
    demoLoading = (async () => {
      try {
        const response = await fetch("/demo.json");
        demoData = response.ok ? ((await response.json()) as DemoData) : {};
      } catch {
        demoData = {};
      }
    })();
  }
  await demoLoading;
  return demoData ?? {};
}

function withDemoNote<T>(value: T): T {
  if (value && typeof value === "object") {
    const clone = structuredClone(value) as Record<string, unknown>;
    const notes = clone["notes"];
    if (Array.isArray(notes)) notes.push(DEMO_NOTE);
    else clone["notes"] = [DEMO_NOTE];
    return clone as T;
  }
  return value;
}

async function demoInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const data = await loadDemo();
  switch (cmd) {
    case "app_info":
      return {
        version: "0.1.0-demo",
        platform: "browser demo",
        data_dir: "(not available in the browser)",
        engine: "rf-core (sample data)",
        device_connected: false,
      } as T;
    case "list_bands":
      return (data["bands"] ?? []) as T;
    case "list_ports":
      return (data["ports"] ?? []) as T;
    case "list_cores":
      return (data["cores"] ?? { schema_version: 1, catalog_version: 0, cores: [] }) as T;
    case "list_inventory":
      return (data["inventory"] ?? { schema_version: 1, items: [] }) as T;
    case "list_capacitors":
      return [] as T;
    case "capacitor_catalog_info":
    case "list_capacitor_catalog":
      return null as T;
    case "open_external": {
      const url = String(args?.["url"] ?? "");
      window.open(url, "_blank", "noopener");
      return null as T;
    }
    case "synthesize":
      return withDemoNote(data["synthesis"]) as T;
    case "realize_design":
      return withDemoNote(data["realized"]) as T;
    case "simulate_response":
      return (data["simulation"] ?? null) as T;
    case "simulate":
      return (data["ideal_sweep"] ?? data["simulation"] ?? null) as T;
    case "metrics_for":
      return (data["analysis"] as { metrics?: unknown } | undefined)?.metrics as T;
    case "analyze_design":
      return (data["analysis"] ?? null) as T;
    case "power_analysis":
      return (data["power"] ?? null) as T;
    case "compare":
      return (data["comparison"] ?? null) as T;
    case "tune":
      return (data["tuning"] ?? null) as T;
    case "connect":
      return (data["connection"] ?? null) as T;
    case "calibration_status":
      return (data["calibration"] ?? null) as T;
    case "acquire":
      return (data["measurement"] ?? null) as T;
    case "import_touchstone":
      return (data["measurement"] ?? null) as T;
    case "save_project": {
      const project = args?.["project"];
      localStorage.setItem("rfw.project", JSON.stringify(project));
      return "browser storage" as T;
    }
    case "load_project": {
      const text = localStorage.getItem("rfw.project");
      if (!text) throw new Error("No project has been saved in this browser yet.");
      return JSON.parse(text) as T;
    }
    case "app_log":
    case "device_log":
      return [] as T;
    default:
      throw new Error(
        `The browser demo does not implement '${cmd}'. Start the desktop application for this action.`,
      );
  }
}

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauri) {
    try {
      return await invoke<T>(cmd, args);
    } catch (error) {
      // Tauri rejects with a plain string for command errors.
      throw new Error(typeof error === "string" ? error : String(error));
    }
  }
  return demoInvoke<T>(cmd, args);
}

export { DEMO_NOTE };
