import { useEffect, useMemo, useRef, useState } from "react";
import { useStore } from "../store";
import type { Snapshot } from "../types";
import { Icon } from "../ui";

const COLORS = ["#57c4ff", "#45d483", "#f0b64a", "#ff8a7a", "#b79cff", "#7ee0d0", "#e8e8e8", "#ff9edb"];

function netLabel(snap: Snapshot, net: number): string {
  let fallback: string | null = null;
  for (const [key, n] of Object.entries(snap.net_of)) {
    if (n !== net) continue;
    const [comp, term] = key.split("/");
    if (!term.startsWith("phys")) return `${comp}.${term}`;
    fallback ??= `${comp}.${term}`;
  }
  return fallback ?? `net ${net}`;
}

function lastValue(points: [number, number][]): number {
  return points.length ? points[points.length - 1][1] : 0;
}

function stats(points: [number, number][]) {
  if (points.length < 2) return { min: 0, max: 0, pp: 0, rms: 0, freq: 0, duty: 0 };
  const vals = points.map((p) => p[1]);
  const min = Math.min(...vals);
  const max = Math.max(...vals);
  const mean = vals.reduce((a, b) => a + b, 0) / vals.length;
  const rms = Math.sqrt(vals.reduce((a, b) => a + (b - mean) ** 2, 0) / vals.length);
  const mid = (min + max) / 2;
  let crossings: number[] = [];
  for (let i = 1; i < points.length; i++) {
    if (points[i - 1][1] <= mid && points[i][1] > mid) crossings.push(points[i][0]);
  }
  let freq = 0;
  if (crossings.length >= 2) {
    const periods = [];
    for (let i = 1; i < crossings.length; i++) periods.push(crossings[i] - crossings[i - 1]);
    const avg = periods.reduce((a, b) => a + b, 0) / periods.length;
    if (avg > 0) freq = 1 / avg;
  }
  const above = vals.filter((v) => v > mid).length;
  return { min, max, pp: max - min, rms, freq, duty: vals.length ? above / vals.length : 0 };
}

function nearest(points: [number, number][], t: number): number | null {
  if (!points.length) return null;
  let lo = 0;
  let hi = points.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (points[mid][0] < t) lo = mid + 1;
    else hi = mid;
  }
  let best = points[lo][1];
  if (lo > 0 && Math.abs(points[lo - 1][0] - t) < Math.abs(points[lo][0] - t)) {
    best = points[lo - 1][1];
  }
  return best;
}

export function ScopePanel() {
  const snap = useStore((s) => s.snapshot);
  const [selected, setSelected] = useState<number[] | null>(null);
  const [windowS, setWindowS] = useState(1.5);
  const [cursor, setCursor] = useState<{ t: number; x: number } | null>(null);
  const plotRef = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 900, h: 220 });
  const [trig, setTrig] = useState<"off" | "rise" | "fall">("off");
  const [single, setSingle] = useState<Snapshot | null>(null);

  useEffect(() => {
    const el = plotRef.current;
    if (!el) return;
    const ro = new ResizeObserver((entries) => {
      const r = entries[0].contentRect;
      setSize({ w: Math.max(200, r.width), h: Math.max(120, r.height) });
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const view = single ?? snap;
  const traces = view?.analog_traces ?? [];
  const active = useMemo(() => {
    if (!traces.length) return [];
    if (!selected) return traces.map((t) => t.net);
    const present = new Set(traces.map((t) => t.net));
    const kept = selected.filter((n) => present.has(n));
    return kept.length ? kept : traces.map((t) => t.net);
  }, [selected, traces]);

  if (!snap) return <div className="console-empty">Waiting for the simulator…</div>;

  if (!snap.analog) {
    return (
      <div className="console-empty">
        This circuit is solved by the fast digital solver.
        <br />
        Add a capacitor, diode, transistor, potentiometer or signal generator to switch the
        electrical network to the ngspice hybrid solver.
      </div>
    );
  }

  if (snap.analog_error) {
    return (
      <div className="console-empty">
        <div style={{ color: "var(--red)", marginBottom: 6 }}>Analog backend unavailable</div>
        {snap.analog_error}
        <div className="dim" style={{ marginTop: 8 }}>
          Install <b>ngspice</b> (libngspice) or set <code>PIBENCH_NGSPICE_LIB</code>. Digital parts keep
          running in fallback mode.
        </div>
      </div>
    );
  }

  const selectedTraces = traces.filter((t) => active.includes(t.net));
  let latest = Math.max(0, ...selectedTraces.flatMap((t) => t.points.map((p) => p[0])));
  if (trig !== "off" && selectedTraces.length) {
    const pts = selectedTraces[0].points;
    const vals = pts.map((p) => p[1]);
    const mid = (Math.min(...vals) + Math.max(...vals)) / 2;
    for (let i = pts.length - 1; i > 0; i--) {
      const rise = pts[i - 1][1] <= mid && pts[i][1] > mid;
      const fall = pts[i - 1][1] >= mid && pts[i][1] < mid;
      if ((trig === "rise" && rise) || (trig === "fall" && fall)) {
        latest = pts[i][0];
        break;
      }
    }
  }
  const t1 = Math.max(latest, 0.001);
  const t0 = Math.max(0, t1 - windowS);
  const visible = selectedTraces.map((t) => ({
    ...t,
    pts: t.points.filter((p) => p[0] >= t0 && p[0] <= t1),
  }));
  let vmin = Infinity;
  let vmax = -Infinity;
  for (const t of visible) {
    for (const [, v] of t.pts) {
      vmin = Math.min(vmin, v);
      vmax = Math.max(vmax, v);
    }
  }
  if (!isFinite(vmin)) {
    vmin = -1;
    vmax = 1;
  }
  let pad = Math.max(0.05, (vmax - vmin) * 0.12);
  if (vmax - vmin < 0.2) pad = 0.5;
  const lo = vmin - pad;
  const hi = vmax + pad;
  const m = { l: 46, r: 12, t: 10, b: 26 };
  const pw = Math.max(10, size.w - m.l - m.r);
  const ph = Math.max(10, size.h - m.t - m.b);
  const X = (t: number) => m.l + ((t - t0) / (t1 - t0 || 1)) * pw;
  const Y = (v: number) => m.t + (1 - (v - lo) / (hi - lo || 1)) * ph;

  const exportCsv = () => {
    const rows = ["trace,time_s,voltage_v"];
    for (const t of selectedTraces) {
      const label = netLabel(snap, t.net);
      for (const [tm, v] of t.points) rows.push(`${label},${tm.toFixed(6)},${v.toFixed(6)}`);
    }
    const blob = new Blob([rows.join("\n") + "\n"], { type: "text/csv" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = "pibench-scope.csv";
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  };

  const onMove = (e: React.MouseEvent<SVGSVGElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const mx = e.clientX - rect.left;
    if (mx < m.l || mx > m.l + pw) {
      setCursor(null);
      return;
    }
    const t = t0 + ((mx - m.l) / pw) * (t1 - t0);
    setCursor({ t, x: mx });
  };

  return (
    <div className="scope-panel">
      <div className="scope-bar">
        <span className="section-title">Oscilloscope</span>
        <span className="tag blue">ngspice</span>
        <span className="dim" style={{ fontFamily: "var(--mono)", fontSize: 10 }}>
          {active.length} ch · {(t1 - t0).toFixed(1)} s
        </span>
        <div className="spacer" />
        {[0.5, 1, 1.5].map((w) => (
          <button
            key={w}
            className={`btn sm${windowS === w ? " primary" : ""}`}
            onClick={() => setWindowS(w)}
          >
            {w}s
          </button>
        ))}
        <button
          className={`btn sm${trig !== "off" ? " primary" : ""}`}
          onClick={() => setTrig(trig === "off" ? "rise" : trig === "rise" ? "fall" : "off")}
          title="Trigger the time base on a rising or falling edge"
        >
          Trig {trig === "off" ? "off" : trig === "rise" ? "↑" : "↓"}
        </button>
        <button
          className={`btn sm${single ? " primary" : ""}`}
          onClick={() => setSingle(single ? null : snap)}
          title="Freeze the current acquisition"
        >
          {single ? "Live" : "Single"}
        </button>
        <button className="btn sm" onClick={exportCsv} title="Export the selected traces as CSV">
          <Icon name="download" size={12} /> CSV
        </button>
      </div>
      <div className="scope-chips">
        {traces.map((t, i) => {
          const on = active.includes(t.net);
          return (
            <button
              key={t.net}
              className={`trace-chip${on ? " on" : ""}`}
              onClick={() => {
                const next = on ? active.filter((n) => n !== t.net) : active.concat(t.net);
                setSelected(next.length ? next : []);
              }}
              title={`Toggle trace ${netLabel(snap, t.net)}`}
            >
              <span className="trace-dot" style={{ background: COLORS[i % COLORS.length], opacity: on ? 1 : 0.25 }} />
              {netLabel(snap, t.net)}
              <span className="trace-val">{lastValue(t.points).toFixed(2)} V</span>
            </button>
          );
        })}
        {traces.length === 0 && <span className="dim">No analog traces yet — run the program.</span>}
      </div>
      <div className="scope-plot" ref={plotRef}>
        <svg width={size.w} height={size.h} onMouseMove={onMove} onMouseLeave={() => setCursor(null)}>
          {[0, 0.25, 0.5, 0.75, 1].map((f) => {
            const y = m.t + f * ph;
            const v = hi - f * (hi - lo);
            return (
              <g key={`h${f}`}>
                <line x1={m.l} x2={m.l + pw} y1={y} y2={y} stroke="#232a32" strokeWidth={1} />
                <text x={m.l - 6} y={y + 3} textAnchor="end" fontSize={9} fill="#656f7d" fontFamily="var(--mono)">
                  {v.toFixed(vmax - vmin > 5 ? 0 : 1)}
                </text>
              </g>
            );
          })}
          {[0, 0.25, 0.5, 0.75, 1].map((f) => {
            const x = m.l + f * pw;
            const t = t0 + f * (t1 - t0);
            return (
              <g key={`v${f}`}>
                <line x1={x} x2={x} y1={m.t} y2={m.t + ph} stroke="#232a32" strokeWidth={1} />
                <text
                  x={x}
                  y={m.t + ph + 15}
                  textAnchor={f === 0 ? "start" : f === 1 ? "end" : "middle"}
                  fontSize={9}
                  fill="#656f7d"
                  fontFamily="var(--mono)"
                >
                  {t.toFixed(2)}s
                </text>
              </g>
            );
          })}
          {visible.map((t, i) => {
            const color = COLORS[traces.findIndex((x) => x.net === t.net) % COLORS.length];
            if (!t.pts.length) return null;
            const d = t.pts.map(([tm, v], k) => `${k === 0 ? "M" : "L"} ${X(tm).toFixed(1)} ${Y(v).toFixed(1)}`).join(" ");
            return (
              <g key={t.net}>
                <path d={d} fill="none" stroke={color} strokeWidth={1.5} strokeLinejoin="round" />
                <circle
                  cx={X(t.pts[t.pts.length - 1][0])}
                  cy={Y(t.pts[t.pts.length - 1][1])}
                  r={2.2}
                  fill={color}
                />
              </g>
            );
          })}
          {cursor && (
            <line
              x1={cursor.x}
              x2={cursor.x}
              y1={m.t}
              y2={m.t + ph}
              stroke="#aeb9c6"
              strokeDasharray="3 3"
              strokeWidth={1}
            />
          )}
        </svg>
        {cursor && (
          <div
            className="scope-cursor"
            style={{ left: Math.min(size.w - 160, cursor.x + 10), top: m.t + 4 }}
          >
            <div className="dim">t = {cursor.t.toFixed(3)} s</div>
            {selectedTraces.map((t, i) => {
              const v = nearest(t.points, cursor.t);
              const color = COLORS[traces.findIndex((x) => x.net === t.net) % COLORS.length];
              return (
                <div key={t.net} style={{ color }}>
                  {netLabel(snap, t.net)}: {v === null ? "—" : v.toFixed(3)} V
                </div>
              );
            })}
          </div>
        )}
      </div>
      <div className="scope-foot">
        {selectedTraces.map((t) => {
          const st = stats(t.points.filter((p) => p[0] >= t0));
          return (
            <div key={t.net} className="meter">
              <span className="meter-label">{netLabel(snap, t.net)}</span>
              <span className="meter-value">{lastValue(t.points).toFixed(3)} V</span>
              <span className="meter-sub">
                min {st.min.toFixed(2)} · max {st.max.toFixed(2)} · pp {st.pp.toFixed(2)} · rms{" "}
                {st.rms.toFixed(2)} · {st.freq > 0 ? `${st.freq.toFixed(1)} Hz` : "no period"} · duty{" "}
                {(st.duty * 100).toFixed(0)}%
              </span>
            </div>
          );
        })}
        {selectedTraces.length === 0 && (
          <span className="dim">Select one or more traces above.</span>
        )}
      </div>
    </div>
  );
}
