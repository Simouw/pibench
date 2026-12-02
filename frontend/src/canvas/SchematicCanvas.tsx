import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useStore } from "../store";
import type { ComponentManifest, Instance, Project, Wire } from "../types";
import { Icon } from "../ui";
import { SchematicSymbol, schematicPinWorld, symbolGeometry } from "./Symbols";

type Pt = { x: number; y: number };

function snap(v: number, step = 10) {
  return Math.round(v / step) * step;
}

function orthogonal(a: Pt, b: Pt, points?: [number, number][]): Pt[] {
  if (points && points.length) {
    const out: Pt[] = [a];
    let last = a;
    for (const [x, y] of points) {
      out.push({ x, y: last.y });
      out.push({ x, y });
      last = { x, y };
    }
    out.push({ x: last.x, y: b.y });
    out.push(b);
    return out;
  }
  const midX = snap((a.x + b.x) / 2);
  if (Math.abs(a.x - b.x) < 2 || Math.abs(a.y - b.y) < 2) return [a, b];
  return [a, { x: midX, y: a.y }, { x: midX, y: b.y }, b];
}

function pathOf(pts: Pt[]) {
  return pts.map((p, i) => `${i === 0 ? "M" : "L"} ${p.x.toFixed(1)} ${p.y.toFixed(1)}`).join(" ");
}

function segmentIntersection(a: Pt, b: Pt, c: Pt, d: Pt): Pt | null {
  const ax1 = Math.min(a.x, b.x), ax2 = Math.max(a.x, b.x);
  const ay1 = Math.min(a.y, b.y), ay2 = Math.max(a.y, b.y);
  const cx1 = Math.min(c.x, d.x), cx2 = Math.max(c.x, d.x);
  const cy1 = Math.min(c.y, d.y), cy2 = Math.max(c.y, d.y);
  if (ax1 === ax2 && cy1 === cy2) {
    if (ax1 >= cx1 && ax1 <= cx2 && cy1 >= ay1 && cy1 <= ay2) return { x: ax1, y: cy1 };
  }
  if (ay1 === ay2 && cx1 === cx2) {
    if (ay1 >= cy1 && ay1 <= cy2 && cx1 >= ax1 && cx1 <= ax2) return { x: cx1, y: ay1 };
  }
  return null;
}

export function SchematicCanvas({ scope }: { scope?: { components: Instance[]; wires: Wire[]; schematic?: import("../types").SchematicLayout } }) {
  const project = useStore((s) => s.project);
  const manifests = useStore((s) => s.manifests);
  const snapshot = useStore((s) => s.snapshot);
  const selection = useStore((s) => s.selection);
  const zoom = useStore((s) => s.schZoom);
  const pan = useStore((s) => s.schPan);
  const [draft, setDraft] = useState<Pt | null>(null);
  const [draftFrom, setDraftFrom] = useState<Pt | null>(null);
  const [panning, setPanning] = useState(false);

  const addComponent = useStore((s) => s.addComponent);
  const select = useStore((s) => s.select);
  const clearSelection = useStore((s) => s.clearSelection);
  const addWire = useStore((s) => s.addWire);
  const moveSchematic = useStore((s) => s.moveSchematic);
  const pushHistory = useStore((s) => s.pushHistory);
  const setSchZoom = useStore((s) => s.setSchZoom);
  const setSchPan = useStore((s) => s.setSchPan);
  const openBlockEditor = useStore((s) => s.openBlockEditor);
  const setToast = useStore((s) => s.setToast);
  const previewSchematicRoute = useStore((s) => s.previewSchematicRoute);

  const wrapRef = useRef<HTMLDivElement>(null);
  const svgRef = useRef<SVGSVGElement>(null);
  const space = useRef(false);
  const drag = useRef<any>(null);

  const components = scope?.components ?? project?.components ?? [];
  const wires = scope?.wires ?? project?.wires ?? [];
  const layout = scope?.schematic ?? project?.schematic;
  const placements = layout?.components ?? {};

  const fallback = useMemo(() => {
    const out: Record<string, { x: number; y: number; rotation: number }> = {};
    components.forEach((c, i) => {
      out[c.id] = placements[c.id] ?? { x: 120 + (i % 4) * 190, y: 100 + Math.floor(i / 4) * 150, rotation: 0 };
    });
    return out;
  }, [components, placements]);

  const toWorld = useCallback(
    (clientX: number, clientY: number) => {
      const r = svgRef.current!.getBoundingClientRect();
      return { x: (clientX - r.left - pan.x) / zoom, y: (clientY - r.top - pan.y) / zoom };
    },
    [pan.x, pan.y, zoom]
  );

  useEffect(() => {
    const el = wrapRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;
      const factor = Math.exp(-e.deltaY * 0.0016);
      const nz = Math.min(8, Math.max(0.2, useStore.getState().schZoom * factor));
      const z = useStore.getState().schZoom;
      const p = useStore.getState().schPan;
      const wx = (mx - p.x) / z;
      const wy = (my - p.y) / z;
      setSchZoom(nz);
      setSchPan(mx - wx * nz, my - wy * nz);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [setSchPan, setSchZoom]);

  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      if (e.code === "Space" && !(e.target as HTMLElement)?.closest("input,textarea,.monaco-editor")) space.current = true;
    };
    const up = (e: KeyboardEvent) => {
      if (e.code === "Space") space.current = false;
    };
    window.addEventListener("keydown", down);
    window.addEventListener("keyup", up);
    return () => {
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", up);
    };
  }, []);

  if (!project) return <div className="canvas-wrap" />;
  const selectedComp = new Set(selection.components);
  const selectedWire = new Set(selection.wires);

  const pinPoint = (component: string, terminal: string) => {
    const inst = components.find((c) => c.id === component);
    const man = inst ? manifests[inst.part] : undefined;
    const placement = inst ? fallback[inst.id] : undefined;
    if (!inst || !man || !placement) return null;
    return schematicPinWorld(inst, man, placement, terminal);
  };

  const wireRoute = (w: Wire) => {
    const a = pinPoint(w.a.component, w.a.terminal);
    const b = pinPoint(w.b.component, w.b.terminal);
    if (!a || !b) return null;
    return orthogonal(a, b, layout?.wires?.[w.id] as [number, number][] | undefined);
  };

  const onPointerDown = (e: React.PointerEvent<SVGSVGElement>) => {
    if (e.button === 2) return;
    const t = e.target as Element;
    const termEl = t.closest("[data-term]") as HTMLElement | null;
    const compEl = t.closest("[data-comp-id]") as HTMLElement | null;
    const wireEl = t.closest("[data-wire-id]") as HTMLElement | null;
    const handleEl = t.closest("[data-route-id]") as HTMLElement | null;
    (e.currentTarget as SVGSVGElement).setPointerCapture(e.pointerId);
    if (space.current || e.button === 1) {
      drag.current = { mode: "pan", sx: e.clientX, sy: e.clientY, px: pan.x, py: pan.y };
      setPanning(true);
      return;
    }
    if (termEl) {
      const component = termEl.getAttribute("data-comp")!;
      const terminal = termEl.getAttribute("data-term")!;
      drag.current = { mode: "wire", from: { component, terminal }, moved: false };
      setDraftFrom(pinPoint(component, terminal));
      setDraft(toWorld(e.clientX, e.clientY));
      return;
    }
    if (compEl) {
      const id = compEl.getAttribute("data-comp-id")!;
      let ids = selection.components;
      if (e.shiftKey) ids = ids.includes(id) ? ids.filter((x) => x !== id) : ids.concat(id);
      else if (!ids.includes(id)) ids = [id];
      select(ids, []);
      drag.current = {
        mode: "move",
        start: toWorld(e.clientX, e.clientY),
        last: toWorld(e.clientX, e.clientY),
        ids,
        moved: false,
      };
      return;
    }
    if (handleEl) {
      const id = handleEl.getAttribute("data-route-id")!;
      drag.current = { mode: "route", id, moved: false };
      return;
    }
    if (wireEl) {
      const id = wireEl.getAttribute("data-wire-id")!;
      select(e.shiftKey ? selection.components : [], e.shiftKey ? selection.wires.concat(id) : [id]);
      return;
    }
    clearSelection();
    drag.current = { mode: "pan", sx: e.clientX, sy: e.clientY, px: pan.x, py: pan.y };
    setPanning(true);
  };

  const onPointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    const d = drag.current;
    if (!d) return;
    if (d.mode === "pan") {
      setSchPan(d.px + (e.clientX - d.sx), d.py + (e.clientY - d.sy));
      return;
    }
    const p = toWorld(e.clientX, e.clientY);
    if (d.mode === "route") {
      if (!d.moved) {
        d.moved = true;
        pushHistory(project);
      }
      const p = toWorld(e.clientX, e.clientY);
      previewSchematicRoute(d.id, [[snap(p.x), snap(p.y)]]);
      return;
    }
    if (d.mode === "wire") {
      d.moved = true;
      const el = document.elementFromPoint(e.clientX, e.clientY);
      const termEl = el?.closest("[data-term]") as HTMLElement | null;
      if (termEl) {
        const comp = termEl.getAttribute("data-comp")!;
        const term = termEl.getAttribute("data-term")!;
        d.snap = { component: comp, terminal: term };
        setDraft(pinPoint(comp, term));
        return;
      }
      d.snap = undefined;
      setDraft({ x: snap(p.x), y: snap(p.y) });
      return;
    }
    if (d.mode === "move") {
      const dx = p.x - d.last.x;
      const dy = p.y - d.last.y;
      if (!d.moved && Math.hypot(p.x - d.start.x, p.y - d.start.y) > 2) {
        d.moved = true;
        pushHistory(project);
      }
      if (d.moved) {
        moveSchematic(d.ids, dx, dy);
        d.last = p;
      }
    }
  };

  const onPointerUp = (e: React.PointerEvent<SVGSVGElement>) => {
    const d = drag.current;
    drag.current = null;
    setPanning(false);
    setDraft(null);
    setDraftFrom(null);
    if (!d) return;
    if (d.mode === "wire") {
      let target = d.snap;
      if (!target) {
        const el = document.elementFromPoint(e.clientX, e.clientY);
        const termEl = el?.closest("[data-term]") as HTMLElement | null;
        if (termEl) target = { component: termEl.getAttribute("data-comp")!, terminal: termEl.getAttribute("data-term")! };
      }
      if (target) {
        // Avoid connecting a pin to itself.
        if (target.component !== d.from.component || target.terminal !== d.from.terminal)
          addWire(d.from, target, "#8ea0b5");
      }
      return;
    }
    if (d.mode === "move" && !d.moved) {
      const compEl = (e.target as Element).closest("[data-comp-id]") as HTMLElement | null;
      if (compEl && e.detail >= 2) {
        const inst = components.find((c) => c.id === compEl.getAttribute("data-comp-id"));
        if (inst?.part.startsWith("block:")) openBlockEditor(inst.part.slice(6));
      }
    }
  };

  const onDrop = (e: React.DragEvent) => {
    e.preventDefault();
    const part = e.dataTransfer.getData("application/x-pibench-part") || e.dataTransfer.getData("text/plain");
    if (!part) return;
    if (!manifests[part]) {
      setToast({ kind: "error", message: `Unknown part “${part}”` });
      return;
    }
    const p = toWorld(e.clientX, e.clientY);
    addComponent(part, snap(p.x), snap(p.y));
  };

  const fit = () => {
    if (!wrapRef.current) return;
    const rect = wrapRef.current.getBoundingClientRect();
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    for (const c of components) {
      const man = manifests[c.part];
      const pl = fallback[c.id];
      if (!man || !pl) continue;
      const g = symbolGeometry(man);
      minX = Math.min(minX, pl.x - g.w / 2 - 20);
      maxX = Math.max(maxX, pl.x + g.w / 2 + 20);
      minY = Math.min(minY, pl.y - g.h / 2 - 20);
      maxY = Math.max(maxY, pl.y + g.h / 2 + 30);
    }
    if (!isFinite(minX)) return;
    const pad = 40;
    const z = Math.min(4, Math.max(0.2, Math.min((rect.width - pad * 2) / (maxX - minX), (rect.height - pad * 2) / (maxY - minY))));
    setSchZoom(z);
    setSchPan(
      (rect.width - (maxX - minX) * z) / 2 - minX * z,
      (rect.height - (maxY - minY) * z) / 2 - minY * z
    );
  };

  const netOf = snapshot?.net_of ?? {};
  const nets = new Map<number, { voltage: number }>();
  for (const n of snapshot?.nets ?? []) nets.set(n.id, n);

  // Junction dots and net labels.
  const junctions: Pt[] = [];
  const termWires = new Map<string, number>();
  for (const w of wires) {
    termWires.set(`${w.a.component}/${w.a.terminal}`, (termWires.get(`${w.a.component}/${w.a.terminal}`) ?? 0) + 1);
    termWires.set(`${w.b.component}/${w.b.terminal}`, (termWires.get(`${w.b.component}/${w.b.terminal}`) ?? 0) + 1);
  }
  for (const [key, count] of termWires) {
    if (count < 2) continue;
    const [comp, term] = key.split("/");
    const p = pinPoint(comp, term);
    if (p) junctions.push(p);
  }
  const routes = wires.map((w) => ({ w, pts: wireRoute(w) })).filter((x) => x.pts);
  for (let i = 0; i < routes.length; i++) {
    for (let j = i + 1; j < routes.length; j++) {
      const A = routes[i], B = routes[j];
      const netA = netOf[`${A.w.a.component}/${A.w.a.terminal}`];
      const netB = netOf[`${B.w.a.component}/${B.w.a.terminal}`];
      if (netA === undefined || netA !== netB) continue;
      for (let k = 0; k < A.pts!.length - 1; k++) {
        for (let l = 0; l < B.pts!.length - 1; l++) {
          const p = segmentIntersection(A.pts![k], A.pts![k + 1], B.pts![l], B.pts![l + 1]);
          if (p) junctions.push(p);
        }
      }
    }
  }

  const netName = (w: Wire): string | null => {
    const key = `${w.a.component}/${w.a.terminal}`;
    if (layout?.net_labels?.[key]) return layout.net_labels[key];
    const net = netOf[key];
    if (net === undefined) return null;
    // Power / GPIO names from the components connected to the net.
    for (const c of components) {
      const man = manifests[c.part];
      if (!man) continue;
      if (man.sim?.model === "ground" && netOf[`${c.id}/gnd`] === net) return "GND";
      if (man.sim?.model === "vcc" && netOf[`${c.id}/vcc`] === net) return "VCC";
      if (man.sim?.model === "board") {
        for (const t of man.terminals) {
          if (netOf[`${c.id}/${t.id}`] === net && /phys/.test(t.id)) return t.label || t.id;
        }
      }
    }
    return null;
  };

  return (
    <div
      className={`canvas-wrap schematic-wrap${panning ? " panning" : ""}`}
      ref={wrapRef}
      onDragOver={(e) => e.preventDefault()}
      onDrop={onDrop}
      style={{ backgroundSize: `${20 * zoom}px ${20 * zoom}px`, backgroundPosition: `${pan.x}px ${pan.y}px` }}
    >
      <svg
        ref={svgRef}
        className="canvas-svg schematic-svg"
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onDoubleClick={(e) => {
          const compEl = (e.target as Element).closest("[data-comp-id]") as HTMLElement | null;
          if (!compEl) return;
          const inst = components.find((c) => c.id === compEl.getAttribute("data-comp-id"));
          if (inst?.part.startsWith("block:")) openBlockEditor(inst.part.slice(6));
        }}
        onContextMenu={(e) => e.preventDefault()}
      >
        <g transform={`translate(${pan.x} ${pan.y}) scale(${zoom})`}>
          {wires.map((w) => {
            const pts = wireRoute(w);
            if (!pts) return null;
            const key = `${w.a.component}/${w.a.terminal}`;
            const net = netOf[key];
            const info = net === undefined ? undefined : nets.get(net);
            const high = info ? info.voltage > (project.sim.vdd ?? 3.3) * 0.6 : false;
            const low = info ? info.voltage < (project.sim.vdd ?? 3.3) * 0.3 : false;
            const live = snapshot?.running;
            return (
              <g key={w.id}>
                <path className="wire-hit" data-wire-id={w.id} d={pathOf(pts)} />
                <path
                  className={`wire${selectedWire.has(w.id) ? " selected" : ""}`}
                  data-wire-id={w.id}
                  d={pathOf(pts)}
                  stroke={live ? (high ? "#3fb950" : low ? "#5b6570" : "#c9a227") : w.color || "#8ea0b5"}
                  strokeWidth={selectedWire.has(w.id) ? 2.3 : 1.5}
                />
                {info && live && (
                  <text x={(pts[0].x + pts[pts.length - 1].x) / 2} y={(pts[0].y + pts[pts.length - 1].y) / 2 - 6} textAnchor="middle" fontSize={7} fill="#8fd8ff" className="net-voltage">
                    {info.voltage.toFixed(2)} V
                  </text>
                )}
                {selectedWire.has(w.id) && (
                  <circle
                    data-route-id={w.id}
                    cx={pts[Math.floor(pts.length / 2)].x}
                    cy={pts[Math.floor(pts.length / 2)].y}
                    r={4.5}
                    fill="#57c4ff"
                    stroke="#0b0f13"
                    strokeWidth={1}
                    style={{ cursor: "grab" }}
                  >
                    <title>Drag to adjust the orthogonal route</title>
                  </circle>
                )}
                {netName(w) && (
                  <text
                    x={(pts[0].x + pts[pts.length - 1].x) / 2}
                    y={(pts[0].y + pts[pts.length - 1].y) / 2 - 13}
                    textAnchor="middle"
                    fontSize={8}
                    fill="#b8c5d3"
                    className="net-label"
                  >
                    {netName(w)}
                  </text>
                )}
              </g>
            );
          })}
          {junctions.map((p, i) => (
            <circle key={i} cx={p.x} cy={p.y} r={3} fill="#8ea0b5" />
          ))}
          {components.map((c) => {
            const man = manifests[c.part];
            if (!man) {
              return (
                <g key={c.id} transform={`translate(${fallback[c.id]?.x ?? 0} ${fallback[c.id]?.y ?? 0})`}>
                  <rect x={-40} y={-20} width={80} height={40} fill="#2a2f36" stroke="#ff9b9b" strokeDasharray="3 2" />
                  <text x={0} y={4} fontSize={7} fill="#ff9b9b" textAnchor="middle">
                    missing: {c.part}
                  </text>
                </g>
              );
            }
            const pl = fallback[c.id];
            if (!pl) return null;
            return (
              <SchematicSymbol key={c.id} inst={c} man={man} placement={pl} selected={selectedComp.has(c.id)} />
            );
          })}
          {draft && draftFrom && (
            <path className="wire draft" d={pathOf(orthogonal(draftFrom, draft))} stroke="#8fd8ff" strokeWidth={1.5} />
          )}
        </g>
      </svg>
      {components.length === 0 && <div className="empty-hint">Drag a component from the library to draw a schematic</div>}
      <div className="canvas-hud">
        <span className="hud-chip">{Math.round(zoom * 100)}%</span>
        {selection.components.length + selection.wires.length > 0 && (
          <span className="hud-chip">
            {selection.components.length} component{selection.components.length === 1 ? "" : "s"}
            {selection.wires.length > 0 ? ` · ${selection.wires.length} wire(s)` : ""}
          </span>
        )}
        {snapshot?.running && <span className="hud-chip">live</span>}
        <span className="hud-chip" title="The schematic and breadboard share one netlist">
          shared netlist
        </span>
      </div>
      <div className="canvas-tools">
        <button className="btn ghost icon sm" onClick={() => setSchZoom(zoom * 1.2)} title="Zoom in">
          <Icon name="zoom-in" size={14} />
        </button>
        <button className="btn ghost icon sm" onClick={() => setSchZoom(zoom / 1.2)} title="Zoom out">
          <Icon name="zoom-out" size={14} />
        </button>
        <button className="btn ghost icon sm" onClick={fit} title="Fit schematic">
          <Icon name="fit" size={14} />
        </button>
      </div>
    </div>
  );
}
