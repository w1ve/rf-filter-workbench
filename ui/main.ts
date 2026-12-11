// Application shell: navigation, workflow state, status bar and routing.

import "./styles.css";
import { call, isTauri } from "./api";
import { esc } from "./format";
import {
  setRenderer,
  setToast,
  store,
  refresh,
  type ViewId,
} from "./store";
import type { AppInfo, BandPreset, CoreLibrary, Inventory, PortChoice } from "./types";
import { renderComponents, renderDesign, renderProjects, renderSchematicView } from "./view-design";
import {
  disposeCharts,
  renderDiagnostics,
  renderNanovna,
  renderReports,
  renderSimulation,
  renderTuning,
} from "./view-analysis";

const ICONS: Record<string, string> = {
  projects: "M2 4h5l2 2h5v7.5H2z",
  design: "M2 12.5C5 12.5 5 3.5 8 3.5s3 9 6 9",
  components: "M2 8h2l1.4-4 2.2 8 2.2-8 1.4 4H14",
  schematic: "M2 8h3V3.5h3v9h2.5V8H14",
  simulation: "M2 13.5V2.5M2 13.5h12M4 10.5l3-4.5 3 2.5 3.5-5.5",
  nanovna: "M5.5 2v5M10.5 2v5M4.5 7h7v3.2a3.5 3.5 0 0 1-7 0zM8 13.5v1",
  tune: "M2 4h12M2 8h12M2 12h12M5 2.7v2.6M11 6.7v2.6M7 10.7v2.6",
  reports: "M4 2h5l3 3v9H4zM9 2v3.2h3",
  diagnostics: "M2 8h2.5L6 4l2.2 8L10 8h4",
};

interface NavItem {
  id: ViewId;
  label: string;
  icon: string;
  count?: string;
}

function navGroups(): Array<{ label: string; items: NavItem[] }> {
  return [
    { label: "Project", items: [{ id: "projects", label: "Projects", icon: "projects" }] },
    {
      label: "Design",
      items: [
        { id: "design", label: "Designer", icon: "design" },
        { id: "components", label: "Components", icon: "components", count: store.realized ? String(store.realized.network.branches.length) : undefined },
        { id: "schematic", label: "Schematic", icon: "schematic" },
      ],
    },
    {
      label: "Analyse",
      items: [
        { id: "simulation", label: "Simulation", icon: "simulation" },
        {
          id: "nanovna",
          label: "NanoVNA",
          icon: "nanovna",
          count: store.project.measurements.length ? String(store.project.measurements.length) : undefined,
        },
        { id: "tune", label: "Compare and tune", icon: "tune" },
      ],
    },
    {
      label: "Output",
      items: [
        { id: "reports", label: "Report", icon: "reports" },
        { id: "diagnostics", label: "Diagnostics", icon: "diagnostics" },
      ],
    },
  ];
}

function icon(name: string): string {
  return `<svg class="nav-ico" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="${ICONS[name] ?? ICONS.design}" /></svg>`;
}

function mount(): void {
  const app = document.getElementById("app");
  if (!app) throw new Error("Missing #app");
  app.innerHTML = `
    <div class="shell">
      <header class="topbar">
        <div class="brand">
          <div class="brand-mark">
            <svg viewBox="0 0 24 24" fill="none" stroke="#f0aa30" stroke-width="1.8" stroke-linecap="round">
              <path d="M2 16c4 0 4-8 8-8s4 8 8 8" />
              <circle cx="20" cy="16" r="1.6" fill="#f0aa30" stroke="none" />
            </svg>
          </div>
          <div>
            <div class="brand-name">RF Workbench</div>
            <div class="brand-sub">Downeast Skunkworks</div>
          </div>
        </div>
        <div class="workflow" id="workflow"></div>
        <div class="top-right" id="top-right"></div>
      </header>
      <aside class="rail" id="rail"></aside>
      <main class="main" id="view"></main>
      <footer class="statusbar" id="statusbar"></footer>
    </div>
    <div id="toast-root"></div>`;

  document.getElementById("rail")?.addEventListener("click", (event) => {
    const button = (event.target as HTMLElement).closest<HTMLElement>("[data-view]");
    if (!button) return;
    const view = button.dataset["view"] as ViewId;
    if (view !== store.view) {
      store.view = view;
      lastView = "";
    }
    refresh();
  });

  document.getElementById("workflow")?.addEventListener("click", (event) => {
    const step = (event.target as HTMLElement).closest<HTMLElement>("[data-step-view]");
    if (!step) return;
    const view = step.dataset["stepView"] as ViewId;
    if (view !== store.view) {
      store.view = view;
      lastView = "";
    }
    refresh();
  });
}

let lastView = "";

function renderWorkflow(): void {
  const done = {
    design: Boolean(store.synthesis),
    parts: Boolean(store.realized),
    simulate: Boolean(store.simulation),
    measure: Boolean(store.measurement),
    tune: Boolean(store.tuning),
  };
  const steps: Array<[string, string, ViewId, boolean]> = [
    ["Design", "design", "design", done.design],
    ["Parts", "parts", "components", done.parts],
    ["Simulate", "simulate", "simulation", done.simulate],
    ["Measure", "measure", "nanovna", done.measure],
    ["Tune", "tune", "tune", done.tune],
  ];
  const firstOpen = steps.findIndex(([, , , d]) => !d);
  const node = document.getElementById("workflow");
  if (!node) return;
  node.innerHTML = steps
    .map(([label, , view, isDone], index) => {
      const cls = isDone ? "done" : index === firstOpen ? "active" : "";
      return `${index ? `<span class="wf-arrow">&rsaquo;</span>` : ""}<button class="wf-step ${cls}" data-step-view="${view}">${esc(label)}</button>`;
    })
    .join("");
}

function renderRail(): void {
  const rail = document.getElementById("rail");
  if (!rail) return;
  rail.innerHTML =
    navGroups()
      .map(
        (group) => `
        <div class="rail-label">${esc(group.label)}</div>
        ${group.items
          .map(
            (item) => `<button class="nav-item ${store.view === item.id ? "active" : ""}" data-view="${item.id}">
              ${icon(item.icon)}<span>${esc(item.label)}</span>
              ${item.count ? `<span class="count">${esc(item.count)}</span>` : ""}
            </button>`,
          )
          .join("")}`,
      )
      .join("") +
    `<div class="rail-foot">
      <b>${esc(store.appInfo?.version ?? "0.1.0")}</b> \u00b7 ${esc(store.appInfo?.engine ?? "rf-core")}<br />
      Lumped models are valid below self-resonance. Measure the built filter.
    </div>`;
}

function renderTopRight(): void {
  const node = document.getElementById("top-right");
  if (!node) return;
  const demo = !isTauri;
  const device = store.device;
  node.innerHTML = `
    ${demo ? `<span class="pill mock"><span class="dot"></span>Browser demo</span>` : ""}
    <span class="pill ${device ? (device.info.hardware_verified ? "ok" : "warn") : ""}">
      <span class="dot"></span>${device ? esc(device.info.model) : "No instrument"}
    </span>
    <span class="pill ${store.measurement ? "ok" : ""}"><span class="dot"></span>${
      store.measurement ? "Measurements" : "Design only"
    }</span>`;
}

function renderStatus(): void {
  const node = document.getElementById("statusbar");
  if (!node) return;
  const project = store.project;
  const engine = store.appInfo?.engine ?? "rf-core";
  node.innerHTML = `
    <span><b>${esc(project.name)}</b></span>
    <span class="sep">|</span>
    <span>${esc(engine)}</span>
    <span class="sep">|</span>
    <span>${esc(store.appInfo?.platform ?? (isTauri ? "desktop" : "browser"))}</span>
    <span class="sep">|</span>
    <span>${store.synthesis ? `${store.synthesis.order} element design` : "no design"}</span>
    <span class="spacer"></span>
    <span>${store.measurement ? `last measurement: ${esc(store.measurement.calibration.status)}` : "not measured"}</span>
    <span class="sep">|</span>
    <span>${esc(new Date().getFullYear())} \u00b7 MIT</span>`;
}

function renderToast(): void {
  const root = document.getElementById("toast-root");
  if (!root) return;
  root.innerHTML = store.toast
    ? `<div class="toast ${store.toast.kind}">${esc(store.toast.text)}</div>`
    : "";
}

function render(): void {
  disposeCharts();
  renderWorkflow();
  renderRail();
  renderTopRight();
  renderStatus();
  renderToast();

  const view = document.getElementById("view");
  if (!view) return;
  if (lastView !== store.view) {
    view.scrollTop = 0;
    lastView = store.view;
  }
  switch (store.view) {
    case "projects":
      renderProjects(view);
      break;
    case "design":
      renderDesign(view);
      break;
    case "components":
      renderComponents(view);
      break;
    case "schematic":
      renderSchematicView(view);
      break;
    case "simulation":
      renderSimulation(view);
      break;
    case "nanovna":
      renderNanovna(view);
      break;
    case "tune":
      renderTuning(view);
      break;
    case "reports":
      renderReports(view);
      break;
    case "diagnostics":
      renderDiagnostics(view);
      break;
    default:
      renderDesign(view);
  }
}

async function boot(): Promise<void> {
  store.demo = !isTauri;
  setRenderer(render);
  mount();
  render();
  try {
    const [info, bands, ports, cores, inventory] = await Promise.all([
      call<AppInfo>("app_info").catch(() => null),
      call<BandPreset[]>("list_bands").catch(() => []),
      call<PortChoice[]>("list_ports").catch(() => []),
      call<CoreLibrary>("list_cores").catch(() => ({ schema_version: 1, cores: [] })),
      call<Inventory>("list_inventory").catch(() => ({ schema_version: 1, items: [] })),
    ]);
    if (info) store.appInfo = info;
    if (bands.length) store.bands = bands;
    if (ports.length) store.ports = ports;
    store.cores = cores;
    store.inventory = inventory;
    refresh();
  } catch (error) {
    setToast(`Startup: ${String(error)}`, "bad");
  }
}

void boot();
