import React, { useCallback, useEffect, useRef, useState } from "react";
import { useStore } from "../store";
import { api } from "../api";
import type { ComponentManifest, Instance, Project } from "../types";
import { Icon } from "../ui";
import { OledView, Tm1638Buttons, Tm1638View } from "./DisplayOverlays";

/* ------------------------------------------------------------------ */
/* geometry                                                            */
/* ------------------------------------------------------------------ */

export function pinWorld(inst: Instance, man: ComponentManifest, t: { x: number; y: number }) {
  const cx = man.width / 2;
  const cy = man.height / 2;
  const r = (inst.rotation * Math.PI) / 180;
  const dx = t.x - cx;
  const dy = t.y - cy;
  const rx = dx * Math.cos(r) - dy * Math.sin(r);
  const ry = dx * Math.sin(r) + dy * Math.cos(r);
  return { x: inst.x + cx + rx, y: inst.y + cy + ry };
}

function worldPin(
  project: Project,
  manifests: Record<string, ComponentManifest>,
  component: string,
  terminal: string
) {
  const inst = project.components.find((c) => c.id === component);
  if (!inst) return null;
  const man = manifests[inst.part];
  if (!man) return null;
  const t = man.terminals.find((x) => x.id === terminal);
  if (!t) return null;
  return pinWorld(inst, man, t);
}

function wireD(a: { x: number; y: number }, b: { x: number; y: number }): string {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const len = Math.hypot(dx, dy) || 1;
  const sag = Math.min(90, 14 + len * 0.14);
  const nx = -dy / len;
  const ny = dx / len;
  const c1 = { x: a.x + dx * 0.28 + nx * sag, y: a.y + dy * 0.28 + ny * sag };
  const c2 = { x: a.x + dx * 0.72 + nx * sag, y: a.y + dy * 0.72 + ny * sag };
  return `M ${a.x.toFixed(2)} ${a.y.toFixed(2)} C ${c1.x.toFixed(2)} ${c1.y.toFixed(2)}, ${c2.x.toFixed(
    2
  )} ${c2.y.toFixed(2)}, ${b.x.toFixed(2)} ${b.y.toFixed(2)}`;
}

/* ------------------------------------------------------------------ */
/* parts                                                               */
/* ------------------------------------------------------------------ */

const PartView = React.memo(function PartView({
  inst,
  man,
  selected,
}: {
  inst: Instance;
  man: ComponentManifest;
  selected: boolean;
}) {
  const cx = man.width / 2;
  const cy = man.height / 2;
  return (
    <g
      data-comp-id={inst.id}
      className={`part-group${selected ? " selected" : ""}`}
      transform={`translate(${inst.x} ${inst.y}) rotate(${inst.rotation} ${cx} ${cy})`}
    >
      {man.image ? (
        <image
          href={`/components/${man.image}`}
          x={0}
          y={0}
          width={man.width}
          height={man.height}
          style={{ pointerEvents: "all" }}
        />
      ) : (
        <g className="block-body">
          <rect
            x={0}
            y={0}
            width={man.width}
            height={man.height}
            rx={5}
            fill="#20262c"
            stroke="#7d8894"
            strokeWidth={1.4}
          />
          <text
            x={man.width / 2}
            y={man.height / 2 + 4}
            textAnchor="middle"
            fill="#d6dde4"
            fontSize={11}
            fontFamily="var(--mono)"
          >
            {man.name}
          </text>
        </g>
      )}
      <text className="part-label" x={man.width / 2} y={man.height + 10} textAnchor="middle" fontSize={7.5} fill="#d8e0ea">
        {inst.label}
      </text>
      <rect className="sel-box" x={-2} y={-2} width={man.width + 4} height={man.height + 4} rx={3} />
      {man.terminals.map((t) => {
        const r = t.kind === "hole" ? 2.05 : 3.1;
        return (
          <g key={t.id}>
            <circle
              className={`term ${t.kind}`}
              data-term={t.id}
              data-comp={inst.id}
              cx={t.x}
              cy={t.y}
              r={r}
            >
              <title>
                {`${t.label || t.id}${t.name && t.name !== t.label ? ` — ${t.name}` : ""}`}
              </title>
            </circle>
            {t.kind === "pin" && (
              <text className="pin-hint" x={t.x + 4} y={t.y - 4.5}>
                {t.label || t.id}
              </text>
            )}
          </g>
        );
      })}
    </g>
  );
});

function ledColor(man: ComponentManifest): string {
  const c = man.sim?.params?.color;
  return typeof c === "string" ? c : "#ff3b30";
}

function StateOverlay({ inst, man }: { inst: Instance; man: ComponentManifest }) {
  const state = useStore((s) => s.snapshot?.components?.[inst.id]);
  const model = man.sim?.model;
  if (!state || !model) return null;
  const cx = man.body?.[0] ?? man.width / 2;
  const cy = man.body?.[1] ?? man.height / 2;

  if (model === "ssd1306" && state.protocol) {
    return (
      <g transform={`translate(${inst.x} ${inst.y})`} pointerEvents="none">
        <rect x={26} y={34} width={68} height={36} rx={1} fill="#07090b" stroke="#3b434c" strokeWidth={1} />
        <OledView state={state} width={128} height={64} x={28} y={36} scale={0.5} />
      </g>
    );
  }

  if (model === "tm1638" && state.protocol) {
    const keys = state.protocol.values?.[0] ?? 0;
    return (
      <g transform={`translate(${inst.x} ${inst.y})`}>
        <Tm1638View state={state} x={13} y={27} />
        <Tm1638Buttons
          inst={inst}
          on={keys}
          x={22}
          y={86}
          scale={1}
          onKey={(i, down) => {
            const current = useStore.getState().snapshot?.components?.[inst.id]?.protocol?.values?.[0] ?? 0;
            const bit = 1 << i;
            const next = down ? current | bit : current & ~bit;
            void api.interact(inst.id, "keys", next).catch(() => undefined);
          }}
        />
      </g>
    );
  }

  if (model === "seven_seg" && state.digital?.segments?.length) {
    const segs = state.digital.segments;
    const lit = "#ff6f5e";
    const off = "#1e1215";
    const bars: [number, number, number, number, number][] = [
      [26, 16, 26, 5, 0],
      [55, 22, 5, 20, 1],
      [55, 46, 5, 20, 2],
      [26, 64, 26, 5, 3],
      [18, 46, 5, 20, 4],
      [18, 22, 5, 20, 5],
      [26, 42, 26, 5, 6],
    ];
    return (
      <g transform={`translate(${inst.x} ${inst.y})`} pointerEvents="none">
        {bars.map(([bx, by, bw, bh, i]) => (
          <rect key={i} x={bx} y={by} width={bw} height={bh} rx={2} fill={segs[i] ? lit : off} />
        ))}
        <circle cx={65} cy={72} r={2.6} fill={segs[7] ? lit : off} />
      </g>
    );
  }

  if (model === "ds18b20" && state.one_wire) {
    return (
      <g transform={`translate(${inst.x} ${inst.y})`} pointerEvents="none">
        <text x={cx} y={man.height + 8} textAnchor="middle" className="badge" style={{ fill: "#9fe0bd" }}>
          {state.one_wire.temperature_c.toFixed(2)} °C
        </text>
      </g>
    );
  }

  if (model === "capacitor" && state.capacitor) {
    return (
      <g transform={`translate(${inst.x} ${inst.y})`} pointerEvents="none">
        <text x={cx} y={man.height + 7} textAnchor="middle" className="badge" style={{ fill: "#8fd8ff" }}>
          {state.capacitor.voltage.toFixed(2)} V
        </text>
      </g>
    );
  }

  if (model === "potentiometer" && state.pot) {
    return (
      <g transform={`translate(${inst.x} ${inst.y})`} pointerEvents="none">
        <text x={cx} y={man.height + 7} textAnchor="middle" className="badge">
          {Math.round(state.pot.position * 100)}%
        </text>
      </g>
    );
  }

  if (model === "signal-generator") {
    const w = String(man.sim?.params?.waveform ?? "");
    return (
      <g transform={`translate(${inst.x} ${inst.y})`} pointerEvents="none">
        <text x={cx} y={man.height + 7} textAnchor="middle" className="badge" style={{ fill: "#f0c98a" }}>
          {w}
        </text>
      </g>
    );
  }

  if (model === "led" && state.led) {
    const b = state.led.brightness;
    const color = ledColor(man);
    const r = Math.max(man.width, man.height) * 0.62;
    return (
      <g className="led-glow" transform={`translate(${inst.x} ${inst.y}) rotate(${inst.rotation} ${man.width / 2} ${man.height / 2})`}>
        <defs>
          <radialGradient id={`glow-${inst.id}`}>
            <stop offset="0%" stopColor={color} stopOpacity={0.95} />
            <stop offset="38%" stopColor={color} stopOpacity={0.5} />
            <stop offset="100%" stopColor={color} stopOpacity={0} />
          </radialGradient>
        </defs>
        <circle cx={cx} cy={cy} r={r} fill={`url(#glow-${inst.id})`} opacity={Math.min(1, 0.12 + b)} />
        <circle cx={cx} cy={cy} r={Math.max(3, r * 0.16)} fill={color} opacity={Math.min(1, 0.35 + b * 0.65)} />
      </g>
    );
  }

  if (model === "motor" && state.motor) {
    return <MotorOverlay inst={inst} man={man} speed={state.motor.speed} direction={state.motor.direction} />;
  }

  if (model === "button" && state.pressed) {
    return (
      <g transform={`translate(${inst.x} ${inst.y})`} pointerEvents="none">
        <circle
          cx={cx}
          cy={cy}
          r={Math.max(man.width, man.height) * 0.32}
          fill="rgba(87,196,255,0.16)"
          stroke="#57c4ff"
          strokeWidth={0.7}
          opacity={0.9}
        />
      </g>
    );
  }

  if (model === "switch" && state.position !== undefined) {
    return (
      <g transform={`translate(${inst.x} ${inst.y})`} pointerEvents="none">
        <text x={cx} y={-4} textAnchor="middle" className="badge">
          {state.position ? "L2" : "L1"}
        </text>
      </g>
    );
  }

  if (model === "l293d" && state.driver) {
    const d = state.driver;
    return (
      <g transform={`translate(${inst.x} ${inst.y})`} pointerEvents="none">
        <text
          x={cx}
          y={man.height + 7}
          textAnchor="middle"
          className="badge"
          style={{ fill: d.supply_ok ? "#8be8b3" : "#ff9b9b" }}
        >
          {d.supply_ok ? `VM ${d.vm_v.toFixed(1)}V` : "NO VM"}
        </text>
        {d.driving.map((on, i) =>
          on ? (
            <circle
              key={i}
              cx={6 + i * 7}
              cy={man.height + 3}
              r={1.4}
              fill={i < 2 ? "#57c4ff" : "#b79cff"}
            />
          ) : null
        )}
      </g>
    );
  }
  return null;
}

function MotorOverlay({
  inst,
  man,
  speed,
  direction,
}: {
  inst: Instance;
  man: ComponentManifest;
  speed: number;
  direction: number;
}) {
  const ref = useRef<SVGGElement>(null);
  const cx = man.body?.[0] ?? man.width / 2;
  const cy = man.body?.[1] ?? man.height / 2;
  useEffect(() => {
    let raf = 0;
    let angle = 0;
    let last = performance.now();
    const tick = (t: number) => {
      const dt = Math.min(64, t - last);
      last = t;
      angle += speed * direction * dt * 0.42;
      if (ref.current) ref.current.setAttribute("transform", `rotate(${angle.toFixed(1)} ${cx} ${cy})`);
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [speed, direction, cx, cy]);

  return (
    <g transform={`translate(${inst.x} ${inst.y})`} className="rotor">
      <g ref={ref}>
        <rect x={cx - 2.4} y={cy - 9} width={4.8} height={18} rx={2.4} fill="#cfd8e3" opacity={0.9} />
        <rect x={cx - 9} y={cy - 2.4} width={18} height={4.8} rx={2.4} fill="#cfd8e3" opacity={0.55} />
      </g>
      <text x={cx} y={man.height + 7} textAnchor="middle" className="badge">
        {speed > 0.005
          ? `${Math.round(speed * 100)}% ${direction > 0 ? "→" : "←"}`
          : "stopped"}
      </text>
    </g>
  );
}

/* ------------------------------------------------------------------ */
/* wires                                                               */
/* ------------------------------------------------------------------ */

function WireView({
  wire,
  project,
  manifests,
  selected,
}: {
  wire: import("../types").Wire;
  project: Project;
  manifests: Record<string, ComponentManifest>;
  selected: boolean;
}) {
  const a = worldPin(project, manifests, wire.a.component, wire.a.terminal);
  const b = worldPin(project, manifests, wire.b.component, wire.b.terminal);
  if (!a || !b) return null;
  const d = wireD(a, b);
  return (
    <g>
      <path className="wire-hit" data-wire-id={wire.id} d={d} />
      <path
        className={`wire${selected ? " selected" : ""}`}
        d={d}
        stroke={wire.color || "#3fb950"}
        strokeWidth={selected ? 2.4 : 1.7}
      />
      <circle cx={a.x} cy={a.y} r={1.5} fill={wire.color || "#3fb950"} opacity={0.9} />
      <circle cx={b.x} cy={b.y} r={1.5} fill={wire.color || "#3fb950"} opacity={0.9} />
    </g>
  );
}

/* ------------------------------------------------------------------ */
/* canvas                                                              */
/* ------------------------------------------------------------------ */

type Drag =
  | { mode: "pan"; sx: number; sy: number; px: number; py: number }
  | {
      mode: "move";
      start: { x: number; y: number };
      last: { x: number; y: number };
      ids: string[];
      moved: boolean;
      project: Project;
      target: string;
    }
  | {
      mode: "wire";
      from: { component: string; terminal: string };
      moved: boolean;
      snap?: { component: string; terminal: string };
    };

export function Canvas() {
  const project = useStore((s) => s.project);
  const manifests = useStore((s) => s.manifests);
  const snapshot = useStore((s) => s.snapshot);
  const selection = useStore((s) => s.selection);
  const zoom = useStore((s) => s.zoom);
  const pan = useStore((s) => s.pan);
  const running = useStore((s) => s.snapshot?.running ?? false);

  const wrapRef = useRef<HTMLDivElement>(null);
  const svgRef = useRef<SVGSVGElement>(null);
  const drag = useRef<Drag | null>(null);
  const space = useRef(false);
  const [draft, setDraft] = useState<{ x: number; y: number } | null>(null);
  const [panning, setPanning] = useState(false);
  const [wireColor, setWireColor] = useState("#3fb950");

  const addComponent = useStore((s) => s.addComponent);
  const select = useStore((s) => s.select);
  const clearSelection = useStore((s) => s.clearSelection);
  const addWire = useStore((s) => s.addWire);
  const moveComponents = useStore((s) => s.moveComponents);
  const pushHistory = useStore((s) => s.pushHistory);
  const setZoom = useStore((s) => s.setZoom);
  const setPan = useStore((s) => s.setPan);
  const press = useStore((s) => s.press);
  const toggleSwitch = useStore((s) => s.toggleSwitch);
  const setToast = useStore((s) => s.setToast);

  const toWorld = useCallback(
    (clientX: number, clientY: number) => {
      const r = svgRef.current!.getBoundingClientRect();
      return { x: (clientX - r.left - pan.x) / zoom, y: (clientY - r.top - pan.y) / zoom };
    },
    [pan.x, pan.y, zoom]
  );

  /* wheel zoom, non-passive */
  useEffect(() => {
    const el = wrapRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;
      const factor = Math.exp(-e.deltaY * 0.0016);
      const nz = Math.min(8, Math.max(0.35, useStore.getState().zoom * factor));
      const z = useStore.getState().zoom;
      const p = useStore.getState().pan;
      const wx = (mx - p.x) / z;
      const wy = (my - p.y) / z;
      setZoom(nz);
      setPan(mx - wx * nz, my - wy * nz);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [setPan, setZoom]);

  /* space to pan */
  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      if (e.code === "Space" && !(e.target as HTMLElement)?.closest("input,textarea,.monaco-editor")) {
        space.current = true;
      }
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

  if (!project) {
    return <div className="canvas-wrap" />;
  }

  const selectedComp = new Set(selection.components);
  const selectedWire = new Set(selection.wires);

  const onPointerDown = (e: React.PointerEvent<SVGSVGElement>) => {
    if (e.button === 2) return;
    const t = e.target as Element;
    const termEl = t.closest("[data-term]") as HTMLElement | null;
    const compEl = t.closest("[data-comp-id]") as HTMLElement | null;
    const wireEl = t.closest("[data-wire-id]") as HTMLElement | null;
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
      const inst = project.components.find((c) => c.id === component);
      const man = inst ? manifests[inst.part] : undefined;
      const t = man?.terminals.find((x) => x.id === terminal);
      setDraftFromPt(inst && man && t ? pinWorld(inst, man, t) : toWorld(e.clientX, e.clientY));
      setDraft(toWorld(e.clientX, e.clientY));
      return;
    }
    if (compEl) {
      const id = compEl.getAttribute("data-comp-id")!;
      let ids = selection.components;
      if (e.shiftKey) {
        ids = ids.includes(id) ? ids.filter((x) => x !== id) : ids.concat(id);
      } else if (!ids.includes(id)) {
        ids = [id];
      }
      select(ids, []);
      const p = toWorld(e.clientX, e.clientY);
      const inst = project.components.find((c) => c.id === id);
      drag.current = {
        mode: "move",
        start: p,
        last: p,
        ids,
        moved: false,
        project: structuredClone(project),
        target: id,
      };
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
      setPan(d.px + (e.clientX - d.sx), d.py + (e.clientY - d.sy));
      return;
    }
    const p = toWorld(e.clientX, e.clientY);
    if (d.mode === "wire") {
      d.moved = true;
      // snap the loose end to a terminal under the pointer
      const el = document.elementFromPoint(e.clientX, e.clientY);
      const termEl = el?.closest("[data-term]") as HTMLElement | null;
      if (termEl) {
        const component = termEl.getAttribute("data-comp")!;
        const terminal = termEl.getAttribute("data-term")!;
        d.snap = { component, terminal };
        const inst = project!.components.find((c) => c.id === component);
        const man = inst ? manifests[inst.part] : undefined;
        const t = man?.terminals.find((x) => x.id === terminal);
        if (inst && man && t) {
          setDraft(pinWorld(inst, man, t));
          return;
        }
      }
      d.snap = undefined;
      setDraft(p);
      return;
    }
    if (d.mode === "move") {
      const dx = p.x - d.last.x;
      const dy = p.y - d.last.y;
      if (!d.moved && Math.hypot(p.x - d.start.x, p.y - d.start.y) > 1.5) {
        d.moved = true;
        pushHistory(d.project);
      }
      if (d.moved) {
        moveComponents(d.ids, dx, dy);
        d.last = p;
      }
    }
  };

  const onPointerUp = (e: React.PointerEvent<SVGSVGElement>) => {
    const d = drag.current;
    drag.current = null;
    setPanning(false);
    setDraft(null);
    setDraftFromPt(null);
    if (!d) return;
    if (d.mode === "wire") {
      let target = d.snap;
      if (!target) {
        const el = document.elementFromPoint(e.clientX, e.clientY);
        const termEl = el?.closest("[data-term]") as HTMLElement | null;
        if (termEl) {
          target = {
            component: termEl.getAttribute("data-comp")!,
            terminal: termEl.getAttribute("data-term")!,
          };
        }
      }
      if (target) addWire(d.from, target, wireColor);
      return;
    }
    if (d.mode === "move" && !d.moved) {
      // a click without movement interacts with buttons and switches
      const inst = project!.components.find((c) => c.id === d.target);
      if (!inst) return;
      const man = manifests[inst.part];
      const model = man?.sim?.model;
      if (model === "button") {
        press(inst.id, true);
        window.setTimeout(() => press(inst.id, false), 170);
      } else if (model === "switch") {
        toggleSwitch(inst.id);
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
    addComponent(part, p.x, p.y);
  };

  const fit = () => {
    if (!wrapRef.current) return;
    const rect = wrapRef.current.getBoundingClientRect();
    let minX = Infinity,
      minY = Infinity,
      maxX = -Infinity,
      maxY = -Infinity;
    for (const c of project.components) {
      const m = manifests[c.part];
      if (!m) continue;
      const w = c.rotation % 180 === 0 ? m.width : m.height;
      const h = c.rotation % 180 === 0 ? m.height : m.width;
      const cx = c.x + m.width / 2;
      const cy = c.y + m.height / 2;
      minX = Math.min(minX, cx - w / 2);
      minY = Math.min(minY, cy - h / 2);
      maxX = Math.max(maxX, cx + w / 2);
      maxY = Math.max(maxY, cy + h / 2);
    }
    if (!isFinite(minX)) return;
    const pad = 36;
    const z = Math.min(4, Math.max(0.35, Math.min((rect.width - pad * 2) / (maxX - minX), (rect.height - pad * 2) / (maxY - minY))));
    setZoom(z);
    setPan(
      (rect.width - (maxX - minX) * z) / 2 - minX * z,
      (rect.height - (maxY - minY) * z) / 2 - minY * z
    );
  };

  const [draftFromPt, setDraftFromPt] = useState<{ x: number; y: number } | null>(null);

  return (
    <div
      className={`canvas-wrap${panning ? " panning" : ""}`}
      ref={wrapRef}
      onDragOver={(e) => e.preventDefault()}
      onDrop={onDrop}
      style={{
        backgroundSize: `${24 * zoom}px ${24 * zoom}px`,
        backgroundPosition: `${pan.x}px ${pan.y}px`,
      }}
    >
      <svg
        ref={svgRef}
        className="canvas-svg"
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onContextMenu={(e) => e.preventDefault()}
      >
        <g transform={`translate(${pan.x} ${pan.y}) scale(${zoom})`}>
          {project.components.map((c) => {
            const man = manifests[c.part];
            if (!man) {
              return (
                <g key={c.id} transform={`translate(${c.x} ${c.y})`}>
                  <rect width={80} height={40} fill="#2a2f36" stroke="#5a6472" strokeDasharray="3 2" />
                  <text x={4} y={14} fontSize={7} fill="#ff9b9b">
                    missing part: {c.part}
                  </text>
                </g>
              );
            }
            return (
              <React.Fragment key={c.id}>
                <PartView inst={c} man={man} selected={selectedComp.has(c.id)} />
              </React.Fragment>
            );
          })}
          {project.wires.map((w) => (
            <WireView
              key={w.id}
              wire={w}
              project={project}
              manifests={manifests}
              selected={selectedWire.has(w.id)}
            />
          ))}
          {/* State overlays (displays, glow, meters) sit above the wiring so a
              cable never hides what a component is showing. */}
          {project.components.map((c) => {
            const man = manifests[c.part];
            if (!man) return null;
            return (
              <g key={`overlay-${c.id}`} data-overlay-for={c.id}>
                <StateOverlay inst={c} man={man} />
              </g>
            );
          })}
          {draft && draftFromPt && (
            <path
              className="wire draft"
              d={wireD(draftFromPt, draft)}
              stroke={wireColor}
              strokeWidth={1.7}
            />
          )}
        </g>
      </svg>

      {project.components.length === 0 && (
        <div className="empty-hint">Drag a component from the library to start a circuit</div>
      )}

      <div className="canvas-hud">
        <span className="hud-chip">{Math.round(zoom * 100)}%</span>
        {selection.components.length + selection.wires.length > 0 && (
          <span className="hud-chip">
            {selection.components.length} component{selection.components.length === 1 ? "" : "s"}
            {selection.wires.length > 0 ? ` · ${selection.wires.length} wire(s)` : ""}
          </span>
        )}
        {snapshot?.running && <span className="hud-chip">live</span>}
        {snapshot?.analog && (
          <span className="hud-chip" title="The analog network is solved by ngspice">
            ngspice{snapshot.analog_available ? "" : " · unavailable"}
          </span>
        )}
        <div className="hud-chip" style={{ gap: 3, padding: "0 4px" }} title="Wire colour">
          {["#3fb950", "#e5534b", "#4c8dff", "#f2b544", "#b79cff", "#9aa4b1"].map((c) => (
            <button
              key={c}
              onClick={() => setWireColor(c)}
              style={{
                width: 13,
                height: 13,
                borderRadius: 7,
                border: wireColor === c ? "1.5px solid #e4e9f0" : "1.5px solid transparent",
                background: c,
                padding: 0,
              }}
              title={`Wire colour ${c}`}
            />
          ))}
        </div>
      </div>

      <div className="canvas-tools">
        <button className="btn ghost icon sm" onClick={() => setZoom(zoom * 1.2)} title="Zoom in">
          <Icon name="zoom-in" size={14} />
        </button>
        <button className="btn ghost icon sm" onClick={() => setZoom(zoom / 1.2)} title="Zoom out">
          <Icon name="zoom-out" size={14} />
        </button>
        <button className="btn ghost icon sm" onClick={fit} title="Fit circuit">
          <Icon name="fit" size={14} />
        </button>
      </div>
    </div>
  );
}
