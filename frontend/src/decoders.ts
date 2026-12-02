export interface Edge {
  ts_us: number;
  pin: number;
  level: number;
}

export type DecoderKind = "off" | "spi" | "i2c" | "uart";

type Edges = Edge[];

function sorted(edges: Edges, pin: number): Edges {
  return edges.filter((e) => e.pin === pin).sort((a, b) => a.ts_us - b.ts_us);
}

function levelAt(edges: Edges, t: number, initial = 0): number {
  let v = initial;
  for (const e of edges) {
    if (e.ts_us > t) break;
    v = e.level;
  }
  return v;
}

/** SPI mode 0 decoder: sample MOSI/MISO on CLK rising while CS is low. */
export function decodeSpi(all: Edges, clk: number, mosi: number, miso: number, cs: number): string[] {
  const c = sorted(all, clk);
  const m = sorted(all, mosi);
  const s = sorted(all, miso);
  const csE = sorted(all, cs);
  const events = [...all].sort((a, b) => a.ts_us - b.ts_us);
  let csLevel = cs >= 0 ? levelAt(csE, 0, 1) : 0;
  let prevClk = levelAt(c, events[0]?.ts_us ?? 0, 0);
  let bits: number[] = [];
  let misoBits: number[] = [];
  const out: string[] = [];
  const flush = (ts: number) => {
    if (!bits.length) return;
    const bytes: string[] = [];
    for (let i = 0; i + 8 <= bits.length; i += 8) {
      let v = 0;
      for (let j = 0; j < 8; j++) v = (v << 1) | bits[i + j];
      bytes.push(`0x${v.toString(16).padStart(2, "0")}`);
    }
    let reply = "";
    for (let i = 0; i + 8 <= misoBits.length; i += 8) {
      let v = 0;
      for (let j = 0; j < 8; j++) v = (v << 1) | misoBits[i + j];
      reply += `0x${v.toString(16).padStart(2, "0")} `;
    }
    out.push(
      `${(ts / 1000).toFixed(2)} ms  ${cs >= 0 ? "CS↓ " : ""}MOSI ${bytes.join(" ")}` +
        (reply ? `  MISO ${reply}` : "")
    );
    bits = [];
    misoBits = [];
  };
  for (const e of events) {
    if (cs >= 0 && e.pin === cs) {
      if (csLevel === 0 && e.level === 1) flush(e.ts_us);
      csLevel = e.level;
      continue;
    }
    if (e.pin !== clk) continue;
    const now = e.level;
    if (csLevel === 0 && prevClk === 0 && now === 1) {
      bits.push(levelAt(m, e.ts_us));
      misoBits.push(levelAt(s, e.ts_us));
    }
    prevClk = now;
  }
  if (cs < 0) flush(events[events.length - 1]?.ts_us ?? 0);
  return out;
}

/** I2C decoder: START/STOP, 7-bit address, R/W and ACK bits. */
export function decodeI2c(all: Edges, sda: number, scl: number): string[] {
  const sdaE = sorted(all, sda);
  const sclE = sorted(all, scl);
  const events = [...all].sort((a, b) => a.ts_us - b.ts_us);
  let sdaL = levelAt(sdaE, events[0]?.ts_us ?? 0, 1);
  let sclL = levelAt(sclE, events[0]?.ts_us ?? 0, 1);
  let bit = 0;
  let shift = 0;
  let started = false;
  let first = true;
  const out: string[] = [];
  for (const e of events) {
    const prevSda = sdaL;
    const prevScl = sclL;
    if (e.pin === sda) sdaL = e.level;
    else if (e.pin === scl) sclL = e.level;
    else continue;
    if (prevSda === 1 && sdaL === 0 && sclL === 1) {
      started = true;
      bit = 0;
      shift = 0;
      first = true;
      continue;
    }
    if (prevSda === 0 && sdaL === 1 && sclL === 1) {
      out.push(`${(e.ts_us / 1000).toFixed(2)} ms  STOP`);
      started = false;
      continue;
    }
    if (!started) continue;
    if (prevScl === 0 && sclL === 1) {
      if (bit < 8) {
        shift = (shift << 1) | sdaL;
        bit++;
      } else {
        if (first) {
          const addr = shift >> 1;
          out.push(
            `${(e.ts_us / 1000).toFixed(2)} ms  START 0x${addr.toString(16).toUpperCase()} ${
              shift & 1 ? "R" : "W"
            } ${sdaL === 0 ? "ACK" : "NACK"}`
          );
          first = false;
        } else {
          out.push(
            `${(e.ts_us / 1000).toFixed(2)} ms  DATA 0x${shift.toString(16).padStart(2, "0")} ${
              sdaL === 0 ? "ACK" : "NACK"
            }`
          );
        }
        bit = 0;
        shift = 0;
      }
    }
    if (prevScl === 1 && sclL === 0 && bit === 0 && shift === 0 && started) {
      // clock stretching handled implicitly; nothing to do
    }
  }
  return out;
}

/** UART 8N1 decoder. */
export function decodeUart(all: Edges, rx: number, baud: number): string[] {
  const edges = sorted(all, rx);
  if (edges.length < 2) return [];
  const bitUs = 1e6 / Math.max(1, baud);
  const out: string[] = [];
  let text = "";
  let i = 0;
  while (i < edges.length) {
    const e = edges[i];
    if (e.level !== 0) {
      i++;
      continue;
    }
    const start = e.ts_us;
    let value = 0;
    let ok = true;
    for (let b = 0; b < 8; b++) {
      const t = start + bitUs * (1.5 + b);
      const bit = levelAt(edges, t, 1);
      value |= bit << b;
    }
    const stopLevel = levelAt(edges, start + bitUs * 9.5, 1);
    ok = stopLevel === 1;
    if (ok && value >= 32 && value < 127) {
      text += String.fromCharCode(value);
    } else {
      if (text) out.push(`${text}`);
      text = "";
      if (ok) out.push(`0x${value.toString(16)}`);
    }
    // advance past this frame
    const next = start + bitUs * 9;
    while (i < edges.length && edges[i].ts_us < next) i++;
  }
  if (text) out.push(text);
  return out;
}
