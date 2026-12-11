import { useEffect, useMemo, useState } from "react";
import { api } from "./api";
import { useStore } from "./store";
import type { ProjectMeta } from "./types";
import { Modal } from "./ui";

const CATEGORIES: { name: string; ids: string[] }[] = [
  { name: "GPIO", ids: ["01-led-blink", "02-button-controlled-led", "16-button-read", "17-led-counter-buzzer"] },
  { name: "PWM & Motors", ids: ["03-pwm-led", "04-dual-motor", "18-pwm-breathing", "19-pwm-buzzer", "20-motor-speed", "21-motor-ramp"] },
  { name: "Analog Electronics", ids: ["06-rc-charge", "13-schematic-rc-filter"] },
  { name: "Digital Electronics", ids: ["08-full-adder"] },
  { name: "Sensors & 1-Wire", ids: ["09-ds18b20-temperature", "10-multiple-onewire", "22-ds18b20-w1"] },
  { name: "TP6 — 7-segment & ADC", ids: ["tp6-pt1-seven-segment", "tp6-pt2-adc-potentiometer", "tp6-pt3-photoresistor", "tp6-pt4-reactive-runner", "tp6-pt5-four-digit-runner"] },
  { name: "Displays & ADC", ids: ["11-ssd1306-graphics", "12-tm1638-buttons", "23-lcd1602", "24-lcd-thermometer", "25-lcd-distance"] },
  { name: "Robotics — Smart Robot", ids: ["smart-robot"] },
  { name: "Multithreading", ids: ["15-multithreaded-hold"] },
  { name: "Breadboard & Blocks", ids: ["05-breadboard-led", "14-hierarchical-blocks"] },
];

function categoryFor(id: string): string {
  return CATEGORIES.find((c) => c.ids.includes(id))?.name ?? "Other";
}

export function ExamplesDialog({ onClose }: { onClose: () => void }) {
  const [projects, setProjects] = useState<ProjectMeta[]>([]);
  const [loading, setLoading] = useState(true);
  const [filter, setFilter] = useState("");
  const openProject = useStore((s) => s.openProject);

  useEffect(() => {
    let alive = true;
    (async () => {
      try {
        const list = await api.listProjects();
        if (!alive) return;
        setProjects(list);
      } finally {
        if (alive) setLoading(false);
      }
    })();
    return () => {
      alive = false;
    };
  }, []);

  const grouped = useMemo(() => {
    const q = filter.trim().toLowerCase();
    const list = projects.filter(
      (p) => !q || p.name.toLowerCase().includes(q) || p.id.includes(q) || (p.description ?? "").toLowerCase().includes(q)
    );
    const out: Record<string, ProjectMeta[]> = {};
    for (const p of list) {
      const cat = categoryFor(p.id);
      (out[cat] ??= []).push(p);
    }
    return out;
  }, [projects, filter]);

  return (
    <Modal title="Built-in examples" onClose={onClose} footer={<button className="btn" onClick={onClose}>Close</button>}>
      <div className="examples-intro">
        Every project is a normal editable PiBench project. Open one, press Run, then change the circuit or
        source. Saving under a new name leaves the bundled reference untouched.
      </div>
      <input
        className="input examples-search"
        placeholder="Filter examples…"
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
        autoFocus
      />
      {loading && <div className="dim" style={{ padding: 12 }}>Reading the example library…</div>}
      {!loading && Object.keys(grouped).length === 0 && (
        <div className="insp-empty">No example matches “{filter}”.</div>
      )}
      {Object.entries(grouped).map(([cat, list]) => (
        <section key={cat} className="examples-section">
          <div className="section-title">{cat}</div>
          <div className="examples-grid">
            {list.map((p) => (
              <button
                key={p.id}
                className="example-card"
                onClick={async () => {
                  await openProject(p.id);
                  onClose();
                }}
              >
                <span className="example-name">{p.name}</span>
                <span className="example-id">{p.id}</span>
                <span className="example-desc">{p.description || `${p.components} components`}</span>
                <span className="example-meta">
                  {p.components} components · {(p.bytes / 1024).toFixed(1)} kB
                </span>
              </button>
            ))}
          </div>
        </section>
      ))}
    </Modal>
  );
}
