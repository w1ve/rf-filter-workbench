// Interactive D3 response chart: wheel zoom, drag pan, crosshair readout,
// click-to-place markers, trace visibility and CSV export.

import * as d3 from "d3";
import { hz } from "./format";

export interface Trace {
  id: string;
  label: string;
  color: string;
  values: number[];
  visible: boolean;
  dashed?: boolean;
  width?: number;
  /** Shown after the value in the readout and the marker row. */
  unit?: string;
}

interface MarkerLine {
  id: number;
  freq: number;
}

const MARGIN = { top: 16, right: 74, bottom: 38, left: 58 };

/** Two decimals, and no "-0.00" for a value that rounds to zero. */
function fixed(value: number | undefined): string {
  const n = value ?? Number.NaN;
  return (Math.abs(n) < 5e-5 ? 0 : n).toFixed(2);
}

function tickHz(value: number, span: number): string {
  if (span >= 3e9) return `${(value / 1e9).toFixed(2)}G`;
  if (span >= 3e7) return `${(value / 1e6).toFixed(0)}M`;
  if (span >= 3e6) return `${(value / 1e6).toFixed(1)}M`;
  if (span >= 3e5) return `${(value / 1e3).toFixed(0)}k`;
  return `${value.toFixed(0)}`;
}

export class ResponseChart {
  private host: HTMLElement;
  private root: HTMLDivElement;
  private svgHost: HTMLDivElement;
  private readout: HTMLDivElement;
  private markerRow: HTMLDivElement;
  private height: number;

  private svg: d3.Selection<SVGSVGElement, unknown, null, undefined> | null = null;
  private plot: d3.Selection<SVGGElement, unknown, null, undefined> | null = null;
  private xAxisG: d3.Selection<SVGGElement, unknown, null, undefined> | null = null;
  private tracesG: d3.Selection<SVGGElement, unknown, null, undefined> | null = null;
  private bandG: d3.Selection<SVGGElement, unknown, null, undefined> | null = null;
  private markersG: d3.Selection<SVGGElement, unknown, null, undefined> | null = null;
  private paths = new Map<string, SVGPathElement>();

  private xBase = d3.scaleLinear();
  private xScale = d3.scaleLinear();
  private yScale = d3.scaleLinear();
  private yDomain: [number, number] = [-100, 10];
  private freqs: number[] = [];
  private traces: Trace[] = [];
  private markers: MarkerLine[] = [];
  private nextMarker = 1;
  private passBands: Array<[number, number]> = [];
  private zoom: d3.ZoomBehavior<SVGSVGElement, unknown> | null = null;
  private transform: d3.ZoomTransform = d3.zoomIdentity;
  private yLabel = "dB";
  private iw = 0;
  private ih = 0;

  constructor(host: HTMLElement, height = 440) {
    this.host = host;
    // A phone screen cannot give a 440 px chart much room. Keep the same plot
    // and scale it down; the ResizeObserver rebuilds it on a width change.
    const phone = typeof window !== "undefined" && window.innerWidth <= 560;
    this.height = phone ? Math.min(height, 300) : height;
    this.root = document.createElement("div");
    this.root.className = "chart-wrap";
    this.svgHost = document.createElement("div");
    this.svgHost.className = "chart";
    this.svgHost.style.height = `${this.height}px`;
    this.readout = document.createElement("div");
    this.readout.className = "readout";
    this.markerRow = document.createElement("div");
    this.markerRow.className = "marker-row";
    this.root.append(this.svgHost, this.readout, this.markerRow);
    host.appendChild(this.root);
    new ResizeObserver(() => this.build()).observe(this.svgHost);
  }

  setYLabel(label: string): void {
    this.yLabel = label;
    this.build();
  }

  setBands(pass: Array<[number, number]>): void {
    this.passBands = pass;
    this.draw();
  }

  setData(frequencies: number[], traces: Trace[]): void {
    this.freqs = frequencies;
    this.traces = traces;
    const values = traces.filter((t) => t.visible).flatMap((t) => t.values);
    const finite = values.filter((v) => Number.isFinite(v));
    const lo = finite.length ? Math.min(...finite) : -100;
    const hi = finite.length ? Math.max(...finite) : 10;
    const step = hi - lo > 60 ? 20 : 10;
    this.yDomain = [Math.floor(lo / step) * step - step / 5, Math.ceil(hi / step) * step + step / 5];
    this.build();
  }

  setTraceVisible(id: string, visible: boolean): void {
    const t = this.traces.find((x) => x.id === id);
    if (t) t.visible = visible;
    this.build();
  }

  fit(): void {
    if (this.svg && this.zoom) {
      this.svg.transition().duration(180).call(this.zoom.transform, d3.zoomIdentity);
    }
  }

  markersList(): MarkerLine[] {
    return [...this.markers];
  }

  clearMarkers(): void {
    this.markers = [];
    this.draw();
  }

  private nearestIndex(freq: number): number {
    if (!this.freqs.length) return 0;
    let best = 0;
    let bestD = Infinity;
    for (let i = 0; i < this.freqs.length; i += 1) {
      const d = Math.abs(this.freqs[i] - freq);
      if (d < bestD) {
        bestD = d;
        best = i;
      }
    }
    return best;
  }

  private build(): void {
    const width = Math.max(this.svgHost.clientWidth, 240);
    if (width < 40) return;
    this.svgHost.innerHTML = "";
    this.paths.clear();

    const svg = d3
      .select(this.svgHost)
      .append("svg")
      .attr("viewBox", `0 0 ${width} ${this.height}`)
      .attr("width", width)
      .attr("height", this.height);
    this.svg = svg;

    this.iw = width - MARGIN.left - MARGIN.right;
    this.ih = this.height - MARGIN.top - MARGIN.bottom;
    const iw = this.iw;
    const ih = this.ih;

    const plot = svg
      .append("g")
      .attr("transform", `translate(${MARGIN.left},${MARGIN.top})`);
    this.plot = plot;

    const clipId = `clip-${Math.random().toString(36).slice(2, 9)}`;
    svg
      .append("defs")
      .append("clipPath")
      .attr("id", clipId)
      .append("rect")
      .attr("width", iw)
      .attr("height", ih);

    this.bandG = plot.append("g");

    // Y scale depends only on the fixed domain.
    this.yScale.domain(this.yDomain).range([ih, 0]);
    const yTicks = d3.range(
      Math.ceil(this.yDomain[0] / 10) * 10,
      this.yDomain[1],
      10,
    );
    plot
      .append("g")
      .attr("class", "grid")
      .selectAll("line")
      .data(yTicks)
      .join("line")
      .attr("x1", 0)
      .attr("x2", iw)
      .attr("y1", (d) => this.yScale(d))
      .attr("y2", (d) => this.yScale(d));

    const xDomain: [number, number] = this.freqs.length
      ? [this.freqs[0], this.freqs[this.freqs.length - 1]]
      : [0, 1];
    this.xBase = d3.scaleLinear().domain(xDomain).range([0, iw]);
    this.xScale = this.xBase.copy();

    this.xAxisG = plot
      .append("g")
      .attr("class", "axis")
      .attr("transform", `translate(0,${ih})`);
    plot.append("g").attr("class", "axis y").call(
      d3.axisLeft(this.yScale).tickFormat((d) => `${Number(d).toFixed(0)}`) as never,
    );

    this.tracesG = plot.append("g").attr("clip-path", `url(#${clipId})`);
    this.markersG = plot.append("g");
    for (const trace of this.traces) {
      const path = this.tracesG
        .append("path")
        .attr("fill", "none")
        .attr("stroke", trace.color)
        .attr("stroke-width", trace.width ?? 1.8)
        .attr("stroke-dasharray", trace.dashed ? "5 4" : null)
        .attr("opacity", trace.visible ? 0.96 : 0)
        .node() as SVGPathElement;
      this.paths.set(trace.id, path);
    }

    const cross = plot.append("g").attr("class", "crosshair").style("display", "none");
    cross.append("line").attr("class", "v").attr("y1", 0).attr("y2", ih);
    cross.append("line").attr("class", "h").attr("x1", 0).attr("x2", iw).attr("y1", ih).attr("y2", ih);

    // Axis titles.
    plot
      .append("text")
      .attr("x", iw / 2)
      .attr("y", ih + 32)
      .attr("text-anchor", "middle")
      .attr("fill", "#5f7486")
      .attr("font-size", 10.5)
      .text("Frequency");
    plot
      .append("text")
      .attr("transform", "rotate(-90)")
      .attr("x", -ih / 2)
      .attr("y", -42)
      .attr("text-anchor", "middle")
      .attr("fill", "#5f7486")
      .attr("font-size", 10.5)
      .text(this.yLabel);

    const capture = plot
      .append("rect")
      .attr("width", iw)
      .attr("height", ih)
      .attr("fill", "transparent")
      .style("cursor", "crosshair");
    const readout = this.readout;
    capture
      .on("mousemove", (event: MouseEvent) => {
        const [mx] = d3.pointer(event);
        const freq = this.xScale.invert(mx);
        const i = this.nearestIndex(freq);
        const f = this.freqs[i];
        if (f === undefined) return;
        const px = this.xScale(f);
        cross.style("display", null);
        cross.select<SVGLineElement>("line.v").attr("x1", px).attr("x2", px);
        const rows = this.traces
          .filter((t) => t.visible)
          .map((t) => `${t.label}: ${fixed(t.values[i])}${t.unit ?? ""}`);
        readout.style.display = "block";
        readout.textContent = `${hz(f, 4)}\n${rows.join("\n")}`;
        const rect = this.svgHost.getBoundingClientRect();
        readout.style.position = "fixed";
        readout.style.left = `${Math.min(rect.left + MARGIN.left + px + 14, window.innerWidth - 260)}px`;
        readout.style.top = `${rect.top + MARGIN.top + 8}px`;
      })
      .on("mouseleave", () => {
        cross.style("display", "none");
        readout.style.display = "none";
      })
      .on("click", (event: MouseEvent) => {
        const [mx] = d3.pointer(event);
        const snapped = this.freqs[this.nearestIndex(this.xScale.invert(mx))];
        if (snapped === undefined) return;
        if (this.markers.some((m) => Math.abs(m.freq - snapped) < 1)) return;
        this.markers.push({ id: this.nextMarker++, freq: snapped });
        this.markers.sort((a, b) => a.freq - b.freq);
        this.drawMarkers();
      });

    const zoom = d3
      .zoom<SVGSVGElement, unknown>()
      .scaleExtent([1, 400])
      .extent([
        [0, 0],
        [iw, ih],
      ])
      .translateExtent([
        [0, 0],
        [iw, ih],
      ])
      .on("zoom", (event: d3.D3ZoomEvent<SVGSVGElement, unknown>) => {
        this.transform = event.transform;
        this.xScale = event.transform.rescaleX(this.xBase);
        this.draw();
      });
    this.zoom = zoom;
    svg.call(zoom as never).on("dblclick.zoom", null);
    // A rebuild (new data, a plot-mode switch, a trace toggle) keeps the view.
    if (this.transform.k !== 1 || this.transform.x !== 0 || this.transform.y !== 0) {
      this.xScale = this.transform.rescaleX(this.xBase);
    }

    this.draw();
  }

  private draw(): void {
    if (!this.plot || !this.xAxisG) return;
    const iw = this.iw;
    const ih = this.ih;
    const [x0, x1] = this.xScale.domain();
    const span = x1 - x0;

    this.xAxisG.call(
      d3
        .axisBottom(this.xScale)
        .ticks(8)
        .tickFormat(((d: d3.NumberValue) => tickHz(Number(d), span)) as never),
    );

    if (this.bandG) {
      this.bandG.selectAll("*").remove();
      for (const [a, b] of this.passBands) {
        const xa = this.xScale(a);
        const xb = this.xScale(b);
        const left = Math.max(0, xa);
        const right = Math.min(iw, xb);
        if (right > left) {
          this.bandG
            .append("rect")
            .attr("x", left)
            .attr("y", 0)
            .attr("width", right - left)
            .attr("height", ih)
            .attr("fill", "rgba(240,170,48,0.04)");
        }
      }
    }

    const line = d3
      .line<number>()
      .defined((v) => Number.isFinite(v))
      .x((_, i) => this.xScale(this.freqs[i]))
      .y((v) => this.yScale(Math.max(this.yDomain[0] - 40, Math.min(this.yDomain[1] + 40, v))));
    for (const trace of this.traces) {
      const el = this.paths.get(trace.id);
      if (!el) continue;
      if (!trace.visible || trace.values.length !== this.freqs.length) {
        d3.select(el).attr("opacity", 0);
        continue;
      }
      d3.select(el).attr("opacity", 0.96).attr("d", line(trace.values) ?? "");
    }
    this.drawMarkers();
  }

  private drawMarkers(): void {
    if (!this.markersG) return;
    const g = this.markersG;
    g.selectAll("*").remove();
    const [x0, x1] = this.xScale.domain();
    for (const m of this.markers) {
      if (m.freq < x0 || m.freq > x1) continue;
      const x = this.xScale(m.freq);
      g.append("line")
        .attr("x1", x)
        .attr("x2", x)
        .attr("y1", 0)
        .attr("y2", this.ih)
        .attr("stroke", "#49c2d8")
        .attr("stroke-width", 1)
        .attr("stroke-dasharray", "4 3");
      g.append("text")
        .attr("x", x + 4)
        .attr("y", 12)
        .attr("fill", "#49c2d8")
        .attr("font-size", 10)
        .attr("font-family", "ui-monospace, monospace")
        .text(hz(m.freq, 3));
    }
    this.markerRow.innerHTML = this.markers
      .map((m) => {
        const i = this.nearestIndex(m.freq);
        const values = this.traces
          .filter((t) => t.visible)
          .map((t) => `<span class="dim">${t.label.split(" ")[0]}</span> ${fixed(t.values[i])}${t.unit ?? ""}`)
          .join(" · ");
        return `<span class="marker">${hz(m.freq, 4)} ${values}
          <button data-remove-marker="${m.id}" title="Remove marker">&times;</button></span>`;
      })
      .join("");
    this.markerRow.querySelectorAll<HTMLButtonElement>("[data-remove-marker]").forEach((btn) => {
      btn.onclick = () => {
        const id = Number(btn.dataset["removeMarker"]);
        this.markers = this.markers.filter((m) => m.id !== id);
        this.drawMarkers();
      };
    });
  }

  exportCsv(): string {
    const header = ["frequency_hz", ...this.traces.map((t) => t.id)].join(",");
    const lines = [header];
    for (let i = 0; i < this.freqs.length; i += 1) {
      lines.push(
        [this.freqs[i].toFixed(3), ...this.traces.map((t) => (t.values[i] ?? Number.NaN).toFixed(6))].join(","),
      );
    }
    return lines.join("\n");
  }

  destroy(): void {
    this.host.innerHTML = "";
  }
}
