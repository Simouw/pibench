import { useEffect, useRef, useState } from "react";
import { useStore } from "../store";
import type { PinSnapshot } from "../types";
import { decodeI2c, decodeSpi, decodeUart, type DecoderKind } from "../decoders";

function levelY(v: number) {
  return v ? 5 : 21;
}

function fmtFreq(f: number) {
  if (!isFinite(f) || f <= 0) return "—";
  if (f >= 1e6) return `${(f / 1e6).toFixed(2)} MHz`;
  if (f >= 1000) return `${(f / 1000).toFixed(2)} kHz`;
  return `${f.toFixed(0)} Hz`;
}

export function AnalyzerPanel() {
  const snap = useStore((s) => s.snapshot);
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(800);
  const [selected, setSelected] = useState<number[]>([17, 27]);
  const [decoder, setDecoder] = useState<DecoderKind>("off");
  const [baud, setBaud] = useState(9600);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver((entries) => setWidth(entries[0].contentRect.width));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  if (!snap) return <div className="console-empty">Waiting for the simulator…</div>;

  const gpio = snap.pins.filter((p) => p.bcm >= 0);
  const chips = gpio.filter((p) => p.connected || selected.includes(p.bcm));
  const pins: PinSnapshot[] = gpio.filter((p) => selected.includes(p.bcm));
  const t1 = snap.sim_time_us;
  const t0 = Math.max(0, t1 - snap.analyzer_window_us);
  const span = Math.max(1, t1 - t0);
  const gutter = 108;
  const W = Math.max(120, width - gutter - 14);
  const H = 27;

  const x = (ts: number) => Math.max(0, Math.min(W, ((ts - t0) / span) * W));

  const path = (p: PinSnapshot) => {
    const edges = snap.analyzer.filter((e) => e.pin === p.bcm);
    const first = edges[0];
    let lvl = first ? 1 - first.level : p.level_value;
    let d = `M 0 ${levelY(lvl)}`;
    for (const e of edges) {
      const ex = x(e.ts_us);
      d += ` H ${ex.toFixed(1)} V ${levelY(e.level)}`;
      lvl = e.level;
    }
    d += ` H ${W}`;
    return d;
  };

  let decoded: string[] = [];
  if (snap && decoder !== "off" && selected.length >= 2) {
    if (decoder === "spi" && selected.length >= 4) {
      decoded = decodeSpi(snap.analyzer, selected[0], selected[1], selected[2], selected[3]);
    } else if (decoder === "i2c") {
      decoded = decodeI2c(snap.analyzer, selected[0], selected[1]);
    } else if (decoder === "uart") {
      decoded = decodeUart(snap.analyzer, selected[0], baud);
    }
  }

  const toggle = (bcm: number) => {
    setSelected((s) => (s.includes(bcm) ? s.filter((x) => x !== bcm) : s.concat(bcm)));
  };

  return (
    <div className="analyzer">
      <div className="analyzer-bar">
        <span className="section-title">Logic analyzer</span>
        <span className="dim">
          window {(span / 1e6).toFixed(2)} s · sampled transition log · PWM shown from its configuration
        </span>
        <div className="spacer" />
        <select
          className="select"
          style={{ height: 24, fontSize: 11 }}
          value={decoder}
          onChange={(e) => setDecoder(e.target.value as DecoderKind)}
          title="Decode the selected channels"
        >
          <option value="off">No decode</option>
          <option value="spi">SPI · CLK,MOSI,MISO,CS</option>
          <option value="i2c">I2C · SDA,SCL</option>
          <option value="uart">UART · RX</option>
        </select>
        {decoder === "uart" && (
          <input
            className="input"
            style={{ width: 72, height: 24, fontSize: 11 }}
            type="number"
            value={baud}
            onChange={(e) => setBaud(Number(e.target.value) || 9600)}
            title="Baud rate"
          />
        )}
        <div className="row wrap" style={{ gap: 4 }}>
          {chips.slice(0, 14).map((p) => (
            <button
              key={p.bcm}
              className={`pin-chip${selected.includes(p.bcm) ? " on" : ""}`}
              onClick={() => toggle(p.bcm)}
              title={`${p.label} · physical ${p.phys} · wiringPi ${p.wpi}`}
            >
              <span className={`dotpin ${p.level === "HIGH" ? "high" : p.level === "floating" ? "float" : "low"}`} />
              {p.bcm}
            </button>
          ))}
        </div>
      </div>
      <div className="scope" ref={ref}>
        <div style={{ display: "flex", padding: "4px 14px 0 0" }}>
          <div style={{ width: gutter, flex: "0 0 auto" }} />
          <svg width={W} height={18} style={{ overflow: "visible" }}>
            {[0, 0.25, 0.5, 0.75, 1].map((f) => {
              const px = f * W;
              return (
                <g key={f}>
                  <line x1={px} x2={px} y1={14} y2={18} stroke="#39414b" strokeWidth={1} />
                  <text
                    x={px}
                    y={10}
                    fill="#656f7d"
                    fontSize={9}
                    fontFamily="var(--mono)"
                    textAnchor={f === 0 ? "start" : f === 1 ? "end" : "middle"}
                  >
                    {f === 1 ? "now" : `-${((1 - f) * (span / 1e6)).toFixed(1)}s`}
                  </text>
                </g>
              );
            })}
          </svg>
        </div>
        <div style={{ overflowY: "auto", maxHeight: "calc(100% - 22px)" }}>
          {pins.length === 0 && (
            <div className="console-empty">Select a GPIO above to trace it.</div>
          )}
          {pins.map((p) => (
            <div key={p.bcm} style={{ display: "flex", alignItems: "center", height: H, paddingRight: 14 }}>
              <div
                style={{
                  width: gutter,
                  flex: "0 0 auto",
                  paddingLeft: 12,
                  fontFamily: "var(--mono)",
                  fontSize: 10,
                  color: "var(--muted)",
                  whiteSpace: "nowrap",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                }}
                title={`${p.mode_name} · ${p.level} · ${p.voltage.toFixed(2)} V`}
              >
                <span className={`dotpin ${p.level === "HIGH" ? "high" : p.level === "floating" ? "float" : "low"}`} />
                GPIO {p.bcm}
              </div>
              <svg width={W} height={H} style={{ display: "block", overflow: "visible" }}>
                {[0, 0.25, 0.5, 0.75, 1].map((f) => (
                  <line
                    key={f}
                    x1={f * W}
                    x2={f * W}
                    y1={0}
                    y2={H - 2}
                    stroke="#232a32"
                    strokeWidth={1}
                  />
                ))}
                {p.pwm.enabled && (
                  <>
                    <rect
                      x={0}
                      y={7}
                      width={W}
                      height={12}
                      fill="#57c4ff"
                      opacity={0.1 + 0.22 * p.pwm.duty}
                    />
                    <line x1={0} x2={W} y1={13} y2={13} stroke="#57c4ff" strokeDasharray="2 3" opacity={0.5} />
                    <text
                      x={W - 4}
                      y={10}
                      textAnchor="end"
                      fontSize={8}
                      fontFamily="var(--mono)"
                      fill="#8fd8ff"
                    >
                      {fmtFreq(p.pwm.frequency)} · {Math.round(p.pwm.duty * 100)}%
                    </text>
                  </>
                )}
                <path d={path(p)} fill="none" stroke={p.pwm.enabled ? "#57c4ff" : "#45d483"} strokeWidth={1.4} />
                <circle
                  cx={W}
                  cy={levelY(p.level_value)}
                  r={2.2}
                  fill={p.level === "HIGH" ? "#45d483" : "#5d6774"}
                />
              </svg>
            </div>
          ))}
        </div>
      </div>
      {decoder !== "off" && (
        <div style={{ padding: "6px 12px", borderTop: "1px solid var(--line, #2a313a)", maxHeight: 150, overflow: "auto" }}>
          <div className="section-title" style={{ marginBottom: 4 }}>
            Decoded {decoder.toUpperCase()}
          </div>
          <pre style={{ margin: 0, fontFamily: "var(--mono)", fontSize: 11, whiteSpace: "pre-wrap" }}>
            {decoded.length
              ? decoded.join("\n")
              : selected.length < (decoder === "spi" ? 4 : 2)
                ? "Select the required channels above (order matters)."
                : "No decodable transactions in the current window."}
          </pre>
        </div>
      )}
    </div>
  );
}
