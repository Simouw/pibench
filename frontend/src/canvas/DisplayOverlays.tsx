import React, { useMemo } from "react";
import type { ComponentState, ComponentManifest, Instance } from "../types";

function decodeBase64(s: string): Uint8Array {
  try {
    const bin = atob(s);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  } catch {
    return new Uint8Array(0);
  }
}

/** Actual SSD1306 framebuffer, drawn as a rect per lit pixel. */
export function OledView({
  state,
  width,
  height,
  x,
  y,
  scale = 0.5,
}: {
  state: ComponentState;
  width: number;
  height: number;
  x: number;
  y: number;
  scale?: number;
}) {
  const rep = state.protocol;
  const pixels = useMemo(() => (rep?.pixels ? decodeBase64(rep.pixels) : new Uint8Array(0)), [rep?.pixels]);
  const w = rep?.width ?? 128;
  const h = rep?.height ?? 64;
  const normalLit = "#bff4ff";
  const normalBase = "#0a0d10";
  const inverted = Boolean(rep?.inverted);
  const lit = inverted ? normalBase : normalLit;
  const base = inverted ? normalLit : normalBase;
  if (!rep || pixels.length < (w * h) / 8) return null;
  const rects: React.ReactNode[] = [];
  // Build horizontal runs so 128x64 updates stay cheap (one rect per run).
  for (let page = 0; page < h / 8; page++) {
    for (let col = 0; col < w; col++) {
      const byte = pixels[page * w + col] ?? 0;
      if (!byte) continue;
      for (let bit = 0; bit < 8; bit++) {
        if (!(byte & (1 << bit))) continue;
        let run = 1;
        while (run < 8 - bit && (byte & (1 << (bit + run)))) run++;
        // With the usual Adafruit orientation (A1 segment remap + C8 COM
        // scan) the RAM coordinates are the user-visible coordinates.  Turning
        // either remap off mirrors the image on that axis.
        const px = rep.seg_remap === false ? w - 1 - col : col;
        const py = rep.com_scan_dec === false ? h - 1 - (page * 8 + bit) : page * 8 + bit;
        rects.push(
          <rect
            key={`${page}-${col}-${bit}`}
            x={px * scale}
            y={py * scale}
            width={run * scale}
            height={scale}
            fill={lit}
          />
        );
        bit += run - 1;
      }
    }
  }
  return (
    <g transform={`translate(${x} ${y})`} pointerEvents="none" className="oled-view">
      <rect x={-1} y={-1} width={w * scale + 2} height={h * scale + 2} fill={base} stroke="#2c333b" strokeWidth={1} />
      {rects}
    </g>
  );
}

const SEG: Record<string, string> = {
  "0": "abcdef",
  "1": "bc",
  "2": "abdeg",
  "3": "abcdg",
  "4": "bcfg",
  "5": "acdfg",
  "6": "acdefg",
  "7": "abc",
  "8": "abcdefg",
  "9": "abcdfg",
  "-": "g",
  " ": "",
  E: "adefg",
  r: "eg",
};

function SevenSeg({ char, x, y }: { char: string; x: number; y: number }) {
  const on = SEG[char] ?? "";
  const s = 2.1;
  const segs: [string, number, number, number, number][] = [
    ["a", -6, -10, 12, s],
    ["b", 7.2, -6, s, 7],
    ["c", 7.2, 2, s, 7],
    ["d", -6, 8, 12, s],
    ["e", -7.2, 2, s, 7],
    ["f", -7.2, -6, s, 7],
    ["g", -6, -1, 12, s],
  ];
  return (
    <g transform={`translate(${x} ${y})`}>
      {segs.map(([id, rx, ry, rw, rh]) => (
        <rect key={id} x={rx} y={ry} width={rw} height={rh} fill={on.includes(id) ? "#ff5a52" : "#331a1a"} rx={0.7} />
      ))}
    </g>
  );
}

export function Tm1638View({
  state,
  x,
  y,
  scale = 0.85,
}: {
  state: ComponentState;
  x: number;
  y: number;
  scale?: number;
}) {
  const text = state.protocol?.text ?? "        ";
  return (
    <g transform={`translate(${x} ${y}) scale(${scale})`} pointerEvents="none">
      {Array.from({ length: 8 }).map((_, i) => (
        <SevenSeg key={i} char={text[i] ?? " "} x={i * 15 + 8} y={0} />
      ))}
    </g>
  );
}

export function Tm1638Buttons({
  inst,
  on,
  onKey,
  x,
  y,
  scale = 1,
}: {
  inst: Instance;
  on: number;
  onKey: (index: number, down: boolean) => void;
  x: number;
  y: number;
  scale?: number;
}) {
  return (
    <g transform={`translate(${x} ${y}) scale(${scale})`} className="tm-buttons">
      {Array.from({ length: 8 }).map((_, i) => {
        const pressed = (on & (1 << i)) !== 0;
        return (
          <g key={i} transform={`translate(${i * 13} 0)`}>
            <circle
              r={5}
              fill={pressed ? "#3d8fd1" : "#262d35"}
              stroke={pressed ? "#8fd8ff" : "#5b6673"}
              strokeWidth={1}
              style={{ pointerEvents: "all", cursor: "pointer" }}
              onPointerDown={(e) => {
                e.stopPropagation();
                onKey(i, true);
              }}
              onPointerUp={(e) => {
                e.stopPropagation();
                onKey(i, false);
              }}
              onPointerLeave={() => onKey(i, false)}
            >
              <title>{`Key ${i + 1}`}</title>
            </circle>
          </g>
        );
      })}
    </g>
  );
}
