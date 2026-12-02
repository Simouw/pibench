import { useEffect, useMemo, useState } from "react";
import { api, ApiError } from "../api";
import { useStore } from "../store";
import type { Measurement } from "../types";

const MODES: { id: string; label: string; hint: string }[] = [
  { id: "voltage", label: "DC V", hint: "potential difference between the probes" },
  { id: "ac_voltage", label: "AC V", hint: "RMS of the recent analog trace" },
  { id: "current", label: "DC A", hint: "branch current through one component" },
  { id: "resistance", label: "Ω", hint: "unpowered equivalent resistance" },
  { id: "continuity", label: "Continuity", hint: "closed below 50 Ω" },
  { id: "diode", label: "Diode", hint: "forward drop between the probes" },
  { id: "power", label: "Power", hint: "instantaneous branch power" },
];

function fmt(v: number, unit: string) {
  if (!isFinite(v)) return "—";
  const a = Math.abs(v);
  if (unit === "ohm") {
    if (a >= 1e6) return `${(v / 1e6).toFixed(3)} MΩ`;
    if (a >= 1e3) return `${(v / 1e3).toFixed(3)} kΩ`;
    return `${v.toFixed(1)} Ω`;
  }
  if (unit === "A") {
    if (a < 1e-3) return `${(v * 1e6).toFixed(1)} µA`;
    if (a < 1) return `${(v * 1e3).toFixed(2)} mA`;
    return `${v.toFixed(3)} A`;
  }
  if (unit === "W") {
    if (a < 1e-3) return `${(v * 1e6).toFixed(1)} µW`;
    if (a < 1) return `${(v * 1e3).toFixed(2)} mW`;
    return `${v.toFixed(3)} W`;
  }
  return `${v.toFixed(4)} ${unit}`;
}

export function MeterPanel() {
  const project = useStore((s) => s.project);
  const manifests = useStore((s) => s.manifests);
  const running = useStore((s) => s.snapshot?.running ?? false);
  const [mode, setMode] = useState("voltage");
  const [a, setA] = useState("");
  const [b, setB] = useState("");
  const [reading, setReading] = useState<Measurement | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [auto, setAuto] = useState(true);

  const terminals = useMemo(() => {
    if (!project) return [] as { key: string; label: string }[];
    const out: { key: string; label: string }[] = [];
    for (const inst of project.components) {
      const man = manifests[inst.part];
      if (!man) continue;
      for (const t of man.terminals) {
        if (t.kind === "hidden") continue;
        out.push({ key: `${inst.id}/${t.id}`, label: `${inst.label || inst.id}.${t.label || t.id}` });
      }
    }
    return out;
  }, [project, manifests]);

  const probe = (key: string) => {
    if (!key) return null;
    const [component, terminal] = [key.slice(0, key.lastIndexOf("/")), key.slice(key.lastIndexOf("/") + 1)];
    return { component, terminal };
  };

  const measure = async () => {
    const pa = probe(a);
    const pb = probe(b);
    if (!pa || !pb) {
      setError("choose both probes");
      return;
    }
    try {
      const r = await api.measure(mode, pa, pb);
      setReading(r);
      setError(null);
    } catch (e) {
      setReading(null);
      setError(e instanceof ApiError ? (e.body as { error?: string })?.error ?? e.message : String(e));
    }
  };

  useEffect(() => {
    if (!auto || !running || !a || !b) return;
    const id = window.setInterval(() => void measure(), 450);
    return () => window.clearInterval(id);
  }, [auto, running, a, b, mode]);

  useEffect(() => {
    if (!a && terminals.length) setA(terminals[0].key);
    if (!b && terminals.length > 1) setB(terminals[1].key);
  }, [terminals]);

  const m = MODES.find((x) => x.id === mode);
  return (
    <div className="meter-panel" style={{ padding: 14, overflow: "auto" }}>
      <div className="row wrap" style={{ gap: 8, alignItems: "center", marginBottom: 12 }}>
        <span className="section-title">Digital multimeter</span>
        <span className="dim">{m?.hint}</span>
        <div className="spacer" />
        <button className={`btn sm${auto ? " primary" : ""}`} onClick={() => setAuto(!auto)}>
          Auto {auto ? "on" : "off"}
        </button>
        <button className="btn sm" onClick={() => void measure()}>
          Measure
        </button>
      </div>
      <div className="row wrap" style={{ gap: 8, marginBottom: 12 }}>
        <select value={mode} onChange={(e) => setMode(e.target.value)} className="select">
          {MODES.map((x) => (
            <option key={x.id} value={x.id}>
              {x.label}
            </option>
          ))}
        </select>
        <select value={a} onChange={(e) => setA(e.target.value)} className="select" title="positive probe">
          {terminals.map((t) => (
            <option key={t.key} value={t.key}>
              + {t.label}
            </option>
          ))}
        </select>
        <select value={b} onChange={(e) => setB(e.target.value)} className="select" title="negative probe">
          {terminals.map((t) => (
            <option key={t.key} value={t.key}>
              − {t.label}
            </option>
          ))}
        </select>
      </div>
      <div className="scope-foot" style={{ padding: 0 }}>
        <div className="meter">
          <span className="meter-label">{reading ? reading.mode.replace("_", " ") : "reading"}</span>
          <span className="meter-value" style={{ fontSize: 34 }}>
            {reading ? fmt(reading.value, reading.unit) : "—"}
          </span>
          <span className="meter-sub">{reading?.detail ?? "connect the probes and press Measure"}</span>
        </div>
        {error && <div className="meter" style={{ color: "var(--red)" }}>{error}</div>}
      </div>
      <div className="dim" style={{ marginTop: 14, maxWidth: 760 }}>
        Voltage, current and power come from the solved circuit. Resistance and continuity use a
        dedicated unpowered measurement solve, exactly like a real ohmmeter. Diode test reports the
        modelled forward drop and is approximate for composite networks.
      </div>
    </div>
  );
}
