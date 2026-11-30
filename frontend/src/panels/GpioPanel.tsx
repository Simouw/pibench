import { useEffect, useRef, useState } from "react";
import { useStore } from "../store";
import { fmtPct, fmtV } from "../ui";

export function GpioPanel() {
  const snap = useStore((s) => s.snapshot);
  const [gpioOnly, setGpioOnly] = useState(true);
  const [events, setEvents] = useState<{ ts: number; pin: number; level: number }[]>([]);
  const seen = useRef(new Set<string>());
  useEffect(() => {
    if (!snap) return;
    // the engine keeps the authoritative transition log; this view keeps a
    // longer human-readable history of the edges as they stream in
    const fresh = snap.analyzer
      .filter((e) => {
        const key = `${e.ts_us}:${e.pin}:${e.level}`;
        if (seen.current.has(key)) return false;
        seen.current.add(key);
        return true;
      })
      .map((e) => ({ ts: e.ts_us, pin: e.pin, level: e.level }));
    if (fresh.length) {
      setEvents((prev) => prev.concat(fresh).slice(-400));
      if (seen.current.size > 4000) seen.current.clear();
    }
  }, [snap]);
  if (!snap) return <div className="console-empty">Waiting for the simulator…</div>;
  const pins = snap.pins.filter((p) => (gpioOnly ? p.bcm >= 0 : true));
  return (
    <div className="table-wrap">
      <div className="gpio-toolbar">
        <label className="check">
          <input type="checkbox" checked={gpioOnly} onChange={(e) => setGpioOnly(e.target.checked)} />
          GPIO pins only
        </label>
        <span className="dim">
          numbering: <b className="mono">{snap.numbering ?? "not selected"}</b>
        </span>
        <span className="dim">VDD {snap.vdd.toFixed(1)} V</span>
        <span className="dim">
          sim time <b className="mono">{(snap.sim_time_us / 1e6).toFixed(2)} s</b>
        </span>
        <div className="spacer" />
        <span className={`tag ${snap.running ? "green" : ""}`}>{snap.running ? "running" : "idle"}</span>
      </div>
      <div style={{ display: "flex", minHeight: 0, height: "calc(100% - 31px)" }}>
      <div style={{ flex: 1, minWidth: 0, overflow: "auto" }}>
      <table className="grid">
        <thead>
          <tr>
            <th>phys</th>
            <th>BCM</th>
            <th>wPi</th>
            <th>pin</th>
            <th>mode</th>
            <th>level</th>
            <th>voltage</th>
            <th>pull</th>
            <th>PWM</th>
            <th>ISR</th>
          </tr>
        </thead>
        <tbody>
          {pins.map((p) => {
            const power = p.bcm < 0;
            const lvlCls =
              p.level === "HIGH" ? "level-high" : p.level === "floating" ? "level-float" : "level-low";
            return (
              <tr key={p.phys} className={power ? "dim" : ""}>
                <td>{p.phys}</td>
                <td>{power ? "—" : p.bcm}</td>
                <td>{power ? "—" : p.wpi >= 0 ? p.wpi : "—"}</td>
                <td>{p.label}</td>
                <td className={p.mode === 1 ? "mode-out" : ""}>{power ? "power" : p.mode_name || "—"}</td>
                <td className={lvlCls}>
                  <span className={`dotpin ${p.level === "HIGH" ? "high" : p.level === "floating" ? "float" : "low"}`} />
                  {p.level}
                </td>
                <td>{fmtV(p.voltage)}</td>
                <td>{p.pull ? p.pull.replace("PUD_", "") : "—"}</td>
                <td>
                  {p.pwm.enabled ? (
                    <span className="tag blue">
                      {fmtPct(p.pwm.duty)} · {p.pwm.frequency >= 1000 ? (p.pwm.frequency / 1000).toFixed(1) + " kHz" : Math.round(p.pwm.frequency) + " Hz"}
                    </span>
                  ) : (
                    <span className="dim">—</span>
                  )}
                </td>
                <td>{p.isr ? <span className="tag amber">{p.isr}</span> : <span className="dim">—</span>}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
      </div>
      <div style={{ width: 260, flex: "0 0 260px", borderLeft: "1px solid var(--border)", display: "flex", flexDirection: "column", minHeight: 0 }}>
        <div style={{ padding: "5px 9px", borderBottom: "1px solid var(--border)", fontSize: 10, letterSpacing: "0.08em", textTransform: "uppercase", color: "var(--dim)", background: "var(--panel-2)" }}>
          Event history
        </div>
        <div style={{ overflow: "auto", flex: 1, fontFamily: "var(--mono)", fontSize: 10, padding: "4px 0" }}>
          {events.length === 0 && <div className="dim" style={{ padding: "8px 10px" }}>No GPIO transitions yet. Run a program or press a button.</div>}
          {events.slice().reverse().map((e, i) => (
            <div key={`${e.ts}-${e.pin}-${i}`} style={{ display: "flex", gap: 8, padding: "1px 9px", color: "var(--muted)" }}>
              <span style={{ color: "var(--dim)", width: 58, textAlign: "right" }}>{(e.ts / 1000).toFixed(1)}ms</span>
              <span style={{ color: "var(--text-soft)", width: 46 }}>GPIO{e.pin}</span>
              <span style={{ color: e.level ? "var(--green)" : "var(--muted)" }}>{e.level ? "HIGH" : "LOW"}</span>
            </div>
          ))}
        </div>
      </div>
      </div>
    </div>
  );
}
