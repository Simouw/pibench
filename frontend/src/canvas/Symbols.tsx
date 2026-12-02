import React from "react";
import type { ComponentManifest, Instance, SchematicPlacement } from "../types";

export interface PinLocal {
  x: number;
  y: number;
  side: "left" | "right" | "top" | "bottom";
}

export interface SymbolGeometry {
  shape: string;
  w: number;
  h: number;
  pins: Record<string, PinLocal>;
}

const COL = "#c9d3de";
const WIRE = "#8ea0b5";
const BODY = "#1b2026";

function sideOrder(man: ComponentManifest): string[] {
  return man.terminals.filter((t) => t.kind !== "hole").map((t) => t.id);
}

function pinType(man: ComponentManifest, id: string): string {
  return man.pin_types?.[id] ?? "";
}

function isPower(id: string) {
  return /^(vcc|vdd|vddio|vin|vm|vsys|3v3|5v)$/i.test(id);
}
function isGround(id: string) {
  return /^(gnd|vss|vee|agnd|dgnd|ground)$/i.test(id);
}

export function symbolGeometry(man: ComponentManifest): SymbolGeometry {
  const model = man.sim?.model ?? "";
  const spec = man.schematic ?? {};
  const ids = sideOrder(man);
  const baseW = Math.max(40, spec.width ?? 64);
  const baseH = Math.max(24, spec.height ?? 44);

  if (ids.length === 2 && !["board"].includes(model)) {
    const w = Math.max(44, baseW);
    const h = Math.max(18, baseH);
    return {
      shape: model === "ground" || model === "vcc" ? "power" : "two_pin",
      w,
      h,
      pins: {
        [ids[0]]: { x: -w / 2 - 14, y: 0, side: "left" },
        [ids[1]]: { x: w / 2 + 14, y: 0, side: "right" },
      },
    };
  }

  if (model === "ground" || model === "vcc") {
    return {
      shape: "power",
      w: 34,
      h: 34,
      pins: { [ids[0] ?? "gnd"]: { x: 0, y: -22, side: "top" } },
    };
  }

  if (model === "board") {
    const w = 230;
    const h = 250;
    const pins: Record<string, PinLocal> = {};
    const gpio = ids.filter((id) => /^phys\d+$/.test(id));
    gpio.forEach((id, i) => {
      const left = i % 2 === 0;
      const row = Math.floor(i / 2);
      pins[id] = {
        x: left ? -w / 2 : w / 2,
        y: -h / 2 + 14 + row * ((h - 28) / Math.max(1, Math.ceil(gpio.length / 2) - 1)),
        side: left ? "left" : "right",
      };
    });
    return { shape: "board", w, h, pins };
  }

  if (["npn", "pnp", "nmos", "pmos", "mosfet"].includes(model)) {
    const w = 54;
    const h = 54;
    const pins: Record<string, PinLocal> = {};
    const base = ids.find((id) => ["base", "gate"].includes(id)) ?? ids[0];
    const coll = ids.find((id) => ["collector", "drain"].includes(id)) ?? ids[1];
    const emit = ids.find((id) => ["emitter", "source"].includes(id)) ?? ids[2];
    if (base) pins[base] = { x: -w / 2 - 12, y: 0, side: "left" };
    if (coll) pins[coll] = { x: w / 2 + 12, y: -h / 2, side: "right" };
    if (emit) pins[emit] = { x: w / 2 + 12, y: h / 2, side: "right" };
    return { shape: model, w, h, pins };
  }

  if (["opamp", "comparator"].includes(model)) {
    const w = 60;
    const h = 60;
    const pins: Record<string, PinLocal> = {};
    for (const id of ids) {
      if (id === "inp" || id === "in+") pins[id] = { x: -w / 2 - 12, y: -12, side: "left" };
      else if (id === "inn" || id === "in-") pins[id] = { x: -w / 2 - 12, y: 12, side: "left" };
      else if (id === "out") pins[id] = { x: w / 2 + 12, y: 0, side: "right" };
      else if (isPower(id)) pins[id] = { x: 0, y: -h / 2 - 12, side: "top" };
      else if (isGround(id)) pins[id] = { x: 0, y: h / 2 + 12, side: "bottom" };
      else pins[id] = { x: -w / 2 - 12, y: 0, side: "left" };
    }
    return { shape: "opamp", w, h, pins };
  }

  const gate = /^gate-|^not-|^and-|^or-|^xor-|^nand-|^nor-|^xnor-|^buffer/.test(man.id) || model === "logic_gate";
  if (gate) {
    const inputs = ids.filter((id) => /^in/i.test(id));
    const outputs = ids.filter((id) => /^out/i.test(id) || id === "y");
    const w = 58;
    const h = Math.max(44, 22 + inputs.length * 16);
    const pins: Record<string, PinLocal> = {};
    inputs.forEach((id, i) => {
      pins[id] = {
        x: -w / 2 - 12,
        y: -h / 2 + 14 + i * ((h - 28) / Math.max(1, inputs.length - 1)),
        side: "left",
      };
    });
    outputs.forEach((id, i) => {
      pins[id] = {
        x: w / 2 + 12,
        y: (i - (outputs.length - 1) / 2) * 14,
        side: "right",
      };
    });
    for (const id of ids) {
      if (pins[id]) continue;
      if (isPower(id)) pins[id] = { x: 0, y: -h / 2 - 10, side: "top" };
      else if (isGround(id)) pins[id] = { x: 0, y: h / 2 + 10, side: "bottom" };
      else pins[id] = { x: w / 2 + 12, y: 0, side: "right" };
    }
    return { shape: "gate", w, h, pins };
  }

  // Generic IC / module / block: distribute pins on the two vertical sides.
  const left: string[] = [];
  const right: string[] = [];
  const top: string[] = [];
  const bottom: string[] = [];
  ids.forEach((id, i) => {
    const ty = pinType(man, id).toLowerCase();
    if (isPower(id) || ty === "power") top.push(id);
    else if (isGround(id) || ty === "ground") bottom.push(id);
    else if (ty === "input") left.push(id);
    else if (ty === "output") right.push(id);
    else if (i % 2 === 0) left.push(id);
    else right.push(id);
  });
  const rows = Math.max(left.length, right.length, top.length, bottom.length, 2);
  const w = Math.max(baseW, 70, Math.max(man.terminals.length, 4) * 4);
  const h = Math.max(baseH, 30, rows * 18);
  const pins: Record<string, PinLocal> = {};
  const stub = 10;
  left.forEach((id, i) => {
    pins[id] = { x: -w / 2 - stub, y: -h / 2 + 16 + i * ((h - 32) / Math.max(1, left.length - 1 || 1)), side: "left" };
  });
  right.forEach((id, i) => {
    pins[id] = { x: w / 2 + stub, y: -h / 2 + 16 + i * ((h - 32) / Math.max(1, right.length - 1 || 1)), side: "right" };
  });
  top.forEach((id, i) => {
    pins[id] = { x: -w / 2 + 16 + i * ((w - 32) / Math.max(1, top.length - 1 || 1)), y: -h / 2 - stub, side: "top" };
  });
  bottom.forEach((id, i) => {
    pins[id] = { x: -w / 2 + 16 + i * ((w - 32) / Math.max(1, bottom.length - 1 || 1)), y: h / 2 + stub, side: "bottom" };
  });
  return { shape: model === "block" ? "block" : "ic", w, h, pins };
}

/** World position of a schematic pin, taking the independent placement into account. */
export function schematicPinWorld(
  inst: Instance,
  man: ComponentManifest,
  placement: SchematicPlacement,
  terminal: string
): { x: number; y: number } {
  const geo = symbolGeometry(man);
  const p = geo.pins[terminal] ?? { x: 0, y: 0, side: "left" };
  const r = (placement.rotation * Math.PI) / 180;
  const rx = p.x * Math.cos(r) - p.y * Math.sin(r);
  const ry = p.x * Math.sin(r) + p.y * Math.cos(r);
  return { x: placement.x + rx, y: placement.y + ry };
}

const zigzag = (w: number) => {
  const x0 = -w / 2;
  const x1 = w / 2;
  const amp = 6;
  const seg = (x1 - x0) / 6;
  let d = `M ${x0} 0 L ${x0 + seg} 0`;
  for (let i = 1; i <= 5; i++) {
    const x = x0 + seg * (i + 0.5);
    d += ` L ${x} ${i % 2 ? -amp : amp}`;
  }
  d += ` L ${x1} 0`;
  return d;
};

function shapeBody(shape: string, w: number, h: number, man: ComponentManifest) {
  switch (shape) {
    case "two_pin": {
      const model = man.sim?.model;
      if (model === "resistor" || model === "potentiometer" || model === "thermistor" || model === "photoresistor") {
        return (
          <>
            <path d={zigzag(w)} fill="none" stroke={COL} strokeWidth={1.6} />
            <line x1={-w / 2 - 14} y1={0} x2={-w / 2} y2={0} stroke={WIRE} strokeWidth={1.2} />
            <line x1={w / 2} y1={0} x2={w / 2 + 14} y2={0} stroke={WIRE} strokeWidth={1.2} />
          </>
        );
      }
      if (model === "capacitor") {
        return (
          <>
            <line x1={-7} y1={-h / 2} x2={-7} y2={h / 2} stroke={COL} strokeWidth={1.8} />
            <line x1={7} y1={-h / 2} x2={7} y2={h / 2} stroke={COL} strokeWidth={1.8} />
            <line x1={-w / 2} y1={0} x2={-7} y2={0} stroke={WIRE} strokeWidth={1.2} />
            <line x1={7} y1={0} x2={w / 2} y2={0} stroke={WIRE} strokeWidth={1.2} />
          </>
        );
      }
      if (model === "inductor") {
        const r = w / 6;
        return (
          <>
            {[0, 1, 2].map((i) => (
              <path
                key={i}
                d={`M ${-w / 2 + i * r * 2} 0 A ${r} ${r} 0 0 1 ${-w / 2 + i * r * 2 + r * 2} 0`}
                fill="none"
                stroke={COL}
                strokeWidth={1.5}
              />
            ))}
            <line x1={-w / 2 - 14} y1={0} x2={-w / 2} y2={0} stroke={WIRE} strokeWidth={1.2} />
            <line x1={w / 2} y1={0} x2={w / 2 + 14} y2={0} stroke={WIRE} strokeWidth={1.2} />
          </>
        );
      }
      if (model === "diode" || model === "led" || model === "zener") {
        return (
          <>
            <path d={`M ${-9} ${-h / 2} L ${-9} ${h / 2} L 10 0 Z`} fill="none" stroke={COL} strokeWidth={1.5} />
            <line x1={10} y1={-h / 2} x2={10} y2={h / 2} stroke={COL} strokeWidth={1.8} />
            <line x1={-w / 2 - 14} y1={0} x2={-9} y2={0} stroke={WIRE} strokeWidth={1.2} />
            <line x1={10} y1={0} x2={w / 2 + 14} y2={0} stroke={WIRE} strokeWidth={1.2} />
            {model === "led" && (
              <>
                <line x1={-2} y1={-h / 2 - 4} x2={5} y2={-h / 2 - 11} stroke={COL} strokeWidth={1} />
                <line x1={4} y1={-h / 2 - 2} x2={11} y2={-h / 2 - 9} stroke={COL} strokeWidth={1} />
              </>
            )}
          </>
        );
      }
      return (
        <>
          <rect x={-w / 2} y={-h / 2} width={w} height={h} rx={3} fill={BODY} stroke={COL} strokeWidth={1.2} />
          <line x1={-w / 2 - 14} y1={0} x2={-w / 2} y2={0} stroke={WIRE} strokeWidth={1.2} />
          <line x1={w / 2} y1={0} x2={w / 2 + 14} y2={0} stroke={WIRE} strokeWidth={1.2} />
        </>
      );
    }
    case "power": {
      const g = man.sim?.model === "ground";
      if (g) {
        return (
          <>
            <line x1={0} y1={-22} x2={0} y2={-6} stroke={WIRE} strokeWidth={1.3} />
            <line x1={-14} y1={-6} x2={14} y2={-6} stroke={COL} strokeWidth={1.8} />
            <line x1={-9} y1={2} x2={9} y2={2} stroke={COL} strokeWidth={1.6} />
            <line x1={-4} y1={10} x2={4} y2={10} stroke={COL} strokeWidth={1.4} />
          </>
        );
      }
      return (
        <>
          <line x1={0} y1={-22} x2={0} y2={-8} stroke={WIRE} strokeWidth={1.3} />
          <path d="M -8 -8 L 8 -8 L 0 4 Z" fill="none" stroke={COL} strokeWidth={1.4} />
          <text x={0} y={18} textAnchor="middle" fontSize={9} fill={COL}>
            {String((man.sim?.params?.volts as number) ?? "VCC")}
          </text>
        </>
      );
    }
    case "npn":
    case "pnp":
    case "nmos":
    case "pmos":
    case "mosfet": {
      const p = shape === "pnp" || shape === "pmos";
      return (
        <>
          <circle r={22} fill="none" stroke={COL} strokeWidth={1.1} opacity={0.65} />
          <line x1={-27} y1={0} x2={-8} y2={0} stroke={COL} strokeWidth={1.6} />
          <line x1={-8} y1={-12} x2={-8} y2={12} stroke={COL} strokeWidth={1.8} />
          <line x1={-8} y1={-7} x2={18} y2={-20} stroke={COL} strokeWidth={1.4} />
          <line x1={-8} y1={7} x2={18} y2={20} stroke={COL} strokeWidth={1.4} />
          <line x1={18} y1={-20} x2={18} y2={-27} stroke={WIRE} strokeWidth={1.2} />
          <line x1={18} y1={20} x2={18} y2={27} stroke={WIRE} strokeWidth={1.2} />
          <path
            d={p ? "M 2 -13 L 12 -7 L 2 -1 Z" : "M 12 -13 L 2 -7 L 12 -1 Z"}
            fill={COL}
            opacity={0.85}
          />
          <text x={24} y={-30} fontSize={8} fill={COL}>
            {shape.toUpperCase()}
          </text>
        </>
      );
    }
    case "opamp": {
      return (
        <>
          <path d={`M ${-w / 2} ${-h / 2} L ${-w / 2} ${h / 2} L ${w / 2} 0 Z`} fill={BODY} stroke={COL} strokeWidth={1.4} />
          <text x={-w / 2 + 8} y={-6} fontSize={9} fill={COL}>+</text>
          <text x={-w / 2 + 8} y={16} fontSize={9} fill={COL}>−</text>
          <line x1={0} y1={-h / 2 - 12} x2={0} y2={-h / 2} stroke={WIRE} strokeWidth={1.2} />
          <line x1={0} y1={h / 2} x2={0} y2={h / 2 + 12} stroke={WIRE} strokeWidth={1.2} />
        </>
      );
    }
    case "gate": {
      const id = man.id;
      const isNot = id.includes("not") || man.sim?.params?.op === "not";
      const isOr = id.includes("or") || man.sim?.params?.op === "or";
      const isXor = id.includes("xor");
      const isAnd = id.includes("and") || man.sim?.params?.op === "and";
      const body = isAnd ? (
        <path d={`M ${-w / 2} ${-h / 2} L 0 ${-h / 2} A ${h / 2} ${h / 2} 0 0 1 0 ${h / 2} L ${-w / 2} ${h / 2} Z`} fill={BODY} stroke={COL} strokeWidth={1.4} />
      ) : isOr || isXor ? (
        <path d={`M ${-w / 2} ${-h / 2} Q ${-w / 2 + 24} 0 ${-w / 2} ${h / 2} Q 8 ${h / 2} ${w / 2} 0 Q 8 ${-h / 2} ${-w / 2} ${-h / 2} Z`} fill={BODY} stroke={COL} strokeWidth={1.4} />
      ) : (
        <path d={`M ${-w / 2} ${-h / 2} L ${w / 2 - 10} 0 L ${-w / 2} ${h / 2} Z`} fill={BODY} stroke={COL} strokeWidth={1.4} />
      );
      return (
        <>
          {isXor && (
            <path d={`M ${-w / 2 - 7} ${-h / 2} Q ${-w / 2 + 17} 0 ${-w / 2 - 7} ${h / 2}`} fill="none" stroke={COL} strokeWidth={1.1} />
          )}
          {body}
          {isNot && <circle cx={w / 2 - 5} cy={0} r={5} fill={BODY} stroke={COL} strokeWidth={1.3} />}
        </>
      );
    }
    case "board":
      return (
        <>
          <rect x={-w / 2} y={-h / 2} width={w} height={h} rx={5} fill="#15251e" stroke="#3f7a5b" strokeWidth={1.6} />
          <rect x={-w / 2 + 18} y={-h / 2 + 40} width={w - 36} height={h - 80} rx={4} fill="#0f1c16" stroke="#2f5a43" strokeWidth={1} />
          <text x={0} y={-h / 2 + 24} textAnchor="middle" fontSize={12} fill="#9fe0bd" fontWeight={700}>
            Raspberry Pi
          </text>
          <text x={0} y={0} textAnchor="middle" fontSize={10} fill="#5f9c7c">
            40-pin header
          </text>
        </>
      );
    case "block":
      return (
        <>
          <rect x={-w / 2} y={-h / 2} width={w} height={h} rx={4} fill="#20242a" stroke="#7d8894" strokeDasharray="5 3" strokeWidth={1.3} />
          <text x={0} y={4} textAnchor="middle" fontSize={11} fill={COL} fontWeight={600}>
            {man.name}
          </text>
        </>
      );
    default:
      return (
        <>
          <rect x={-w / 2} y={-h / 2} width={w} height={h} rx={3} fill={BODY} stroke={COL} strokeWidth={1.2} />
          <text x={0} y={-h / 2 + 12} textAnchor="middle" fontSize={9} fill={COL} fontWeight={600}>
            {man.name.length > 22 ? man.name.slice(0, 21) + "…" : man.name}
          </text>
        </>
      );
  }
}

export const SchematicSymbol = React.memo(function SchematicSymbol({
  inst,
  man,
  placement,
  selected,
}: {
  inst: Instance;
  man: ComponentManifest;
  placement: SchematicPlacement;
  selected: boolean;
}) {
  const geo = symbolGeometry(man);
  const model = man.sim?.model ?? "";
  const value =
    model === "resistor"
      ? `${Number(inst.props.ohms ?? man.sim?.params?.ohms ?? 220)}Ω`
      : model === "capacitor"
        ? `${(Number(inst.props.farads ?? man.sim?.params?.farads ?? 1e-7) * 1e6).toFixed(2)}µF`
        : model === "inductor"
          ? `${(Number(inst.props.henries ?? man.sim?.params?.henries ?? 1e-3) * 1e3).toFixed(1)}mH`
          : "";
  return (
    <g
      data-comp-id={inst.id}
      data-schematic="1"
      transform={`translate(${placement.x} ${placement.y}) rotate(${placement.rotation})`}
      className={`schematic-part${selected ? " selected" : ""}`}
    >
      {shapeBody(geo.shape, geo.w, geo.h, man)}
      {Object.entries(geo.pins).map(([id, p]) => {
        const t = man.terminals.find((x) => x.id === id);
        const dir = t?.kind === "pin" ? (p.side === "left" ? "end" : p.side === "right" ? "start" : "middle") : "middle";
        return (
          <g key={id}>
            <line x1={p.x} y1={p.y} x2={p.x + (p.side === "left" ? 10 : p.side === "right" ? -10 : 0)} y2={p.y + (p.side === "top" ? 10 : p.side === "bottom" ? -10 : 0)} stroke={WIRE} strokeWidth={1} />
            <circle
              className="schematic-pin"
              data-term={id}
              data-comp={inst.id}
              cx={p.x}
              cy={p.y}
              r={2.4}
            >
              <title>{t?.label || id}</title>
            </circle>
            {t?.kind === "pin" && (
              <text x={p.x + (p.side === "left" ? -12 : p.side === "right" ? 12 : 0)} y={p.y + (p.side === "top" ? -4 : p.side === "bottom" ? 9 : 3)} textAnchor={dir} fontSize={7} fill="#9fb0c2">
                {t.label || id}
              </text>
            )}
          </g>
        );
      })}
      <text className="part-label" x={-geo.w / 2} y={geo.h / 2 + 13} fontSize={8} fill="#d8e0ea" fontWeight={600}>
        {inst.label}
      </text>
      {value && (
        <text className="part-label" x={-geo.w / 2} y={geo.h / 2 + 22} fontSize={7} fill="#8fa0b3">
          {value}
        </text>
      )}
      <rect className="sel-box" x={-geo.w / 2 - 8} y={-geo.h / 2 - 8} width={geo.w + 16} height={geo.h + 16} rx={3} />
    </g>
  );
});
