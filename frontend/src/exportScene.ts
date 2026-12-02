import type { Project } from "./types";

export interface ExportOptions {
  format: "svg" | "png";
  view: "breadboard" | "schematic";
  background: "transparent" | "white";
  scale: number;
  selectionOnly: boolean;
  labels: boolean;
  grid: boolean;
}

const SVG_NS = "http://www.w3.org/2000/svg";

async function inlineImages(root: Element) {
  const images = Array.from(root.querySelectorAll("image"));
  await Promise.all(
    images.map(async (img) => {
      const href = img.getAttribute("href") || img.getAttribute("xlink:href") || "";
      if (!href || href.startsWith("data:")) return;
      try {
        const res = await fetch(href);
        const blob = await res.blob();
        const data = await new Promise<string>((resolve, reject) => {
          const reader = new FileReader();
          reader.onload = () => resolve(String(reader.result));
          reader.onerror = reject;
          reader.readAsDataURL(blob);
        });
        img.setAttribute("href", data);
        img.removeAttribute("xlink:href");
      } catch {
        /* keep the original reference */
      }
    })
  );
}

function stripInteractive(root: Element, opts: ExportOptions, selected: Set<string>) {
  root.querySelectorAll(".sel-box, .wire-hit, .draft, .tm-buttons, .part-label").forEach((el) => {
    if (el.classList.contains("part-label") && opts.labels) return;
    el.remove();
  });
  root.querySelectorAll(".pin-hint").forEach((el) => {
    if (!opts.labels) el.remove();
  });
  // Grid is drawn separately; the canvas background is not in the SVG.
  root.querySelectorAll("[data-overlay-for]").forEach((el) => {
    const id = el.getAttribute("data-overlay-for") ?? "";
    if (opts.selectionOnly && !selected.has(id)) el.remove();
  });
  if (opts.selectionOnly) {
    root.querySelectorAll("[data-comp-id]").forEach((el) => {
      const id = el.getAttribute("data-comp-id") ?? "";
      if (!selected.has(id)) el.remove();
    });
    root.querySelectorAll("[data-wire-id]").forEach((el) => {
      const id = el.getAttribute("data-wire-id") ?? "";
      if (!selected.has(id)) el.remove();
    });
  }
}

function contentBBox(root: Element): { x: number; y: number; w: number; h: number } | null {
  try {
    const box = (root as SVGGraphicsElement).getBBox();
    if (!box || !isFinite(box.width) || box.width <= 0) return null;
    return { x: box.x, y: box.y, w: box.width, h: box.height };
  } catch {
    return null;
  }
}

export async function buildSvg(
  project: Project,
  selection: { components: string[]; wires: string[] },
  opts: ExportOptions
): Promise<{ svg: string; width: number; height: number }> {
  const cls = opts.view === "schematic" ? ".schematic-svg" : ".canvas-svg";
  const live = document.querySelector(cls) as SVGSVGElement | null;
  if (!live) throw new Error("the canvas is not visible; switch to the requested view first");
  const content = live.querySelector(":scope > g");
  if (!content) throw new Error("nothing to export");
  const box = contentBBox(content);
  if (!box) throw new Error("nothing to export");

  const pad = 24;
  const width = box.w + pad * 2;
  const height = box.h + pad * 2;
  const selected = new Set([...selection.components, ...selection.wires]);

  const clone = content.cloneNode(true) as SVGGElement;
  clone.setAttribute("transform", "");
  stripInteractive(clone, opts, selected);
  await inlineImages(clone);

  const root = document.createElementNS(SVG_NS, "svg");
  root.setAttribute("xmlns", SVG_NS);
  root.setAttribute("xmlns:xlink", "http://www.w3.org/1999/xlink");
  root.setAttribute("viewBox", `${box.x - pad} ${box.y - pad} ${width} ${height}`);
  root.setAttribute("width", String(width));
  root.setAttribute("height", String(height));

  if (opts.background === "white") {
    const bg = document.createElementNS(SVG_NS, "rect");
    bg.setAttribute("x", String(box.x - pad));
    bg.setAttribute("y", String(box.y - pad));
    bg.setAttribute("width", String(width));
    bg.setAttribute("height", String(height));
    bg.setAttribute("fill", "#ffffff");
    root.appendChild(bg);
  }
  if (opts.grid) {
    const defs = document.createElementNS(SVG_NS, "defs");
    const pattern = document.createElementNS(SVG_NS, "pattern");
    const size = 20;
    pattern.setAttribute("id", "pibench-export-grid");
    pattern.setAttribute("width", String(size));
    pattern.setAttribute("height", String(size));
    pattern.setAttribute("patternUnits", "userSpaceOnUse");
    const path = document.createElementNS(SVG_NS, "path");
    path.setAttribute("d", `M ${size} 0 L 0 0 0 ${size}`);
    path.setAttribute("fill", "none");
    path.setAttribute("stroke", opts.background === "white" ? "#d7dde4" : "#2a3138");
    path.setAttribute("stroke-width", "0.5");
    pattern.appendChild(path);
    defs.appendChild(pattern);
    root.appendChild(defs);
    const grid = document.createElementNS(SVG_NS, "rect");
    grid.setAttribute("x", String(box.x - pad));
    grid.setAttribute("y", String(box.y - pad));
    grid.setAttribute("width", String(width));
    grid.setAttribute("height", String(height));
    grid.setAttribute("fill", "url(#pibench-export-grid)");
    root.appendChild(grid);
  }
  // A dark background is the editor's own reading surface; transparent means
  // no fill at all, which is what laboratory documents usually want.
  root.appendChild(clone);
  const svg = `<?xml version="1.0" encoding="UTF-8"?>\n${new XMLSerializer().serializeToString(root)}`;
  return { svg, width, height };
}

export function downloadBlob(blob: Blob, name: string) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1500);
}

export async function exportCircuit(
  project: Project,
  selection: { components: string[]; wires: string[] },
  opts: ExportOptions
): Promise<void> {
  const { svg, width, height } = await buildSvg(project, selection, opts);
  const base =
    (project.meta.name || "pibench-circuit").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") ||
    "pibench-circuit";
  const suffix = opts.view === "schematic" ? "schematic" : "breadboard";
  if (opts.format === "svg") {
    downloadBlob(new Blob([svg], { type: "image/svg+xml" }), `${base}-${suffix}.svg`);
    return;
  }
  const url = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const im = new Image();
      im.onload = () => resolve(im);
      im.onerror = () => reject(new Error("the browser could not rasterise the SVG"));
      im.src = url;
    });
    const pxW = Math.max(1, Math.round(width * opts.scale));
    const pxH = Math.max(1, Math.round(height * opts.scale));
    const canvas = document.createElement("canvas");
    canvas.width = pxW;
    canvas.height = pxH;
    const ctx = canvas.getContext("2d")!;
    if (opts.background === "white") {
      ctx.fillStyle = "#ffffff";
      ctx.fillRect(0, 0, pxW, pxH);
    }
    ctx.drawImage(img, 0, 0, pxW, pxH);
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
    if (!blob) throw new Error("PNG encoding failed");
    downloadBlob(blob, `${base}-${suffix}.png`);
  } finally {
    URL.revokeObjectURL(url);
  }
}
