// Application shell: navigation, workflow state, status bar and routing.

import "./styles.css";
import { call, isTauri } from "./api";
import { esc, extLink } from "./format";
import appIconUrl from "../appicon.svg?url";
import {
  setRenderer,
  setToast,
  store,
  refresh,
  type ViewId,
} from "./store";
import type {
  AppInfo,
  BandPreset,
  CapCatalog,
  CoaxCable,
  CoaxLibrary,
  CoaxPlan,
  CoreCatalogInfo,
  CoreLibrary,
  Inventory,
  PortChoice,
} from "./types";
import { renderComponents, renderDesign, renderProjects, renderSchematicView } from "./view-design";
import { renderWizard } from "./view-wizard";
import { disposeCoaxChart, renderCoax } from "./view-coax";
import {
  disposeCharts,
  renderDiagnostics,
  renderNanovna,
  renderReports,
  renderSimulation,
  renderTuning,
} from "./view-analysis";

// Manufacturer and seller pages open in the system browser, not inside the app.
document.addEventListener("click", (event) => {
  const target = event.target as HTMLElement | null;
  const link = target?.closest?.("a[data-ext]") as HTMLAnchorElement | null;
  if (!link) return;
  event.preventDefault();
  const url = link.getAttribute("data-ext");
  if (!url) return;
  call<void>("open_external", { url }).catch((error) =>
    setToast(error instanceof Error ? error.message : String(error), "bad"),
  );
});

const ICONS: Record<string, string> = {
  wizard: "M2.5 13.5 10 6l2 2-7.5 7.5zM10.5 4.5l2 2M3 4.5h2.5M4.2 3.2v2.6M12.5 1.6v2M11.5 2.6h2",
  projects: "M2 4h5l2 2h5v7.5H2z",
  design: "M2 12.5C5 12.5 5 3.5 8 3.5s3 9 6 9",
  coax: "M2 12h12M5 12V5M11 12V7",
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
    { label: "Start", items: [{ id: "wizard", label: "Build wizard", icon: "wizard" }] },
    { label: "Project", items: [{ id: "projects", label: "Projects", icon: "projects" }] },
    {
      label: "Design",
      items: [
        { id: "design", label: "Designer", icon: "design" },
        { id: "coax", label: "Coax stubs", icon: "coax" },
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
      <div class="menubar-row">
        <div class="menubar">
          <button class="menu-btn" id="file-menu" aria-expanded="false" aria-controls="file-menu-pop">File</button>
          <div class="menu-pop" id="file-menu-pop" hidden>
            <button data-menu="about">About</button>
            <div class="menu-sep"></div>
            <button data-menu="exit">Exit</button>
          </div>
        </div>
      </div>
      <header class="topbar">
        <button class="nav-toggle" id="nav-toggle" aria-label="Open navigation" aria-controls="rail" aria-expanded="false">
          <svg viewBox="0 0 16 16" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M2 4h12M2 8h12M2 12h12" /></svg>
        </button>
        <div class="brand">
          <img class="brand-icon" src="${appIconUrl}" alt="" width="38" height="38" />
          <div>
            <div class="brand-name"><span class="rf">RF Filter</span> <span class="wb">Workbench</span></div>
            <div class="brand-sub">Downeast Skunkworks</div>
          </div>
        </div>
        <div class="workflow" id="workflow"></div>
        <div class="top-right" id="top-right"></div>
      </header>
      <aside class="rail" id="rail"></aside>
      <div class="rail-scrim" id="rail-scrim" hidden></div>
      <main class="main" id="view"></main>
      <footer class="statusbar" id="statusbar"></footer>
    </div>
    <div id="toast-root"></div>
    <dialog class="about-dialog" id="about-dialog" aria-labelledby="about-title">
      <button class="about-close" id="about-close" aria-label="Close">\u00d7</button>
      <div class="about-body">
        <img class="about-icon" src="${appIconUrl}" alt="" width="128" height="128" />
        <h2 class="about-title" id="about-title">RF Filter Workbench</h2>
        <p class="about-version" id="about-version">Version 0.1.0 (BETA)</p>
        <p class="about-line">Copyright \u00a9 2026 by Downeast Skunkworks</p>
        <p class="about-line">Gerry Hull, W1VE</p>
        <p class="about-line">MIT Licensed</p>
        <p class="about-line">GitHub projects at ${extLink("https://github.com/w1ve", "https://github.com/w1ve")}</p>
        <p class="about-thanks">Special thanks to Fred Lass, K2TR for inspiration on coaxial stub work.</p>
        <div class="about-gap"></div>
        <p class="about-label">Component Data from</p>
        <ul class="about-data">
          <li><b>Capacitors</b> KYOCERA AVX (ATC), Cornell Dubilier, High Energy Corp.</li>
          <li><b>Cores</b> Micrometals, Amidon, Magnetics, Ferroxcube</li>
          <li><b>Coax cable</b> Belden, Times Microwave, CommScope/Andrew</li>
        </ul>
        <p class="about-retail">Retail part links: RF Parts and Digi-Key.</p>
        <div class="about-gap"></div>
        <p class="about-feedback">Feedback to <b>gerry@w1ve.com</b> welcome!</p>
      </div>
    </dialog>`;

  const rail = document.getElementById("rail");
  const navToggle = document.getElementById("nav-toggle");
  const scrim = document.getElementById("rail-scrim");
  const narrow = (): boolean => window.matchMedia("(max-width: 900px)").matches;
  const setNav = (open: boolean): void => {
    const show = open && narrow();
    rail?.classList.toggle("open", show);
    navToggle?.setAttribute("aria-expanded", String(show));
    navToggle?.setAttribute("aria-label", show ? "Close navigation" : "Open navigation");
    rail?.setAttribute("aria-hidden", String(narrow() && !show));
    if (scrim) scrim.hidden = !show;
  };
  navToggle?.addEventListener("click", () => setNav(!rail?.classList.contains("open")));
  scrim?.addEventListener("click", () => setNav(false));
  window.addEventListener("resize", () => setNav(false));
  setNav(false);

  document.getElementById("rail")?.addEventListener("click", (event) => {
    const button = (event.target as HTMLElement).closest<HTMLElement>("[data-view]");
    if (!button) return;
    const view = button.dataset["view"] as ViewId;
    if (view !== store.view) {
      store.view = view;
      lastView = "";
    }
    setNav(false);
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

  const about = document.getElementById("about-dialog") as HTMLDialogElement | null;
  const fileButton = document.getElementById("file-menu");
  const filePop = document.getElementById("file-menu-pop");
  const closeMenu = () => {
    if (!filePop) return;
    filePop.hidden = true;
    fileButton?.setAttribute("aria-expanded", "false");
  };
  const openAbout = () => {
    if (!about) return;
    const version = store.appInfo?.version ?? "0.1.0";
    const label = document.getElementById("about-version");
    if (label) label.textContent = `Version ${version} (BETA)`;
    if (!about.open) about.showModal();
  };
  fileButton?.addEventListener("click", () => {
    if (!filePop) return;
    const open = filePop.hidden;
    filePop.hidden = !open;
    fileButton?.setAttribute("aria-expanded", String(open));
  });
  filePop?.addEventListener("click", (event) => {
    const item = (event.target as HTMLElement).closest<HTMLElement>("[data-menu]");
    if (!item) return;
    closeMenu();
    if (item.dataset["menu"] === "about") openAbout();
    if (item.dataset["menu"] === "exit") void quitApp();
  });
  document.addEventListener("click", (event) => {
    const target = event.target as HTMLElement | null;
    if (filePop && !filePop.hidden && !target?.closest(".menubar")) {
      closeMenu();
    }
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      closeMenu();
      setNav(false);
    }
  });
  document.getElementById("about-close")?.addEventListener("click", () => about?.close());
  about?.addEventListener("close", () => fileButton?.focus());
  about?.addEventListener("click", (event) => {
    if (event.target === about) about.close();
  });
}

async function quitApp(): Promise<void> {
  if (!isTauri) {
    setToast("Exit is available in the desktop application.", "info");
    return;
  }
  try {
    await call<void>("quit_app");
  } catch (error) {
    setToast(error instanceof Error ? error.message : String(error), "bad");
  }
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
    <span class="pill measurement-pill ${store.measurement ? "ok" : ""}"><span class="dot"></span>${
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
    <span>${
      store.synthesis
        ? `${store.synthesis.order} element design`
        : store.coax
          ? `coax: ${store.coax.filter.stubs.length} stub${store.coax.filter.stubs.length === 1 ? "" : "s"}`
          : "no design"
    }</span>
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
  disposeCoaxChart();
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
    case "wizard":
      renderWizard(view);
      break;
    case "projects":
      renderProjects(view);
      break;
    case "design":
      renderDesign(view);
      break;
    case "coax":
      renderCoax(view);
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
    const [info, bands, ports, cores, inventory, coaxLib, coaxPlans, catalog, capCatalog] = await Promise.all([
      call<AppInfo>("app_info").catch(() => null),
      call<BandPreset[]>("list_bands").catch(() => []),
      call<PortChoice[]>("list_ports").catch(() => []),
      call<CoreLibrary>("list_cores").catch(() => ({ schema_version: 1, catalog_version: 0, cores: [] })),
      call<Inventory>("list_inventory").catch(() => ({ schema_version: 1, items: [] })),
      call<CoaxLibrary>("list_coax_cables").catch(() => ({ schema_version: 1, cables: [] })),
      call<CoaxPlan[]>("list_coax_plans").catch(() => []),
      call<CoreCatalogInfo>("core_catalog_info").catch(() => null),
      call<CapCatalog | null>("list_capacitor_catalog").catch(() => null),
    ]);
    if (info) store.appInfo = info;
    if (bands.length) store.bands = bands;
    if (ports.length) store.ports = ports;
    store.cores = cores;
    if (catalog) store.catalog = catalog;
    if (capCatalog) store.capCatalog = capCatalog;
    store.inventory = inventory;
    store.coaxCables = coaxLib.cables as CoaxCable[];
    store.coaxPlans = coaxPlans;
    refresh();
  } catch (error) {
    setToast(`Startup: ${String(error)}`, "bad");
  }
}

void boot();
