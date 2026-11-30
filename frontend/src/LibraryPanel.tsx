import { useMemo, useState } from "react";
import { useStore } from "./store";
import { Icon } from "./ui";

const CATEGORY_ORDER = [
  "Boards",
  "Breadboards",
  "Input",
  "Output",
  "Passives",
  "Capacitors",
  "Diodes",
  "Transistors",
  "Potentiometers",
  "Motors",
  "Signal generators",
  "Motor drivers",
  "Power",
  "ICs",
  "Imported",
];

export function LibraryPanel() {
  const manifests = useStore((s) => s.manifests);
  const open = useStore((s) => s.sidebarOpen);
  const [query, setQuery] = useState("");

  const groups = useMemo(() => {
    const q = query.trim().toLowerCase();
    const words = (text: string) => text.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
    const list = Object.values(manifests).filter((m) => {
      if (!q) return true;
      // word-prefix search: "led" matches the LED parts, not "sampled"
      return (
        m.name.toLowerCase().includes(q) ||
        m.category.toLowerCase().includes(q) ||
        m.keywords.some((k) => words(k).some((w) => w.startsWith(q))) ||
        words(m.description).some((w) => w.startsWith(q))
      );
    });
    const map = new Map<string, typeof list>();
    for (const m of list) {
      const cat = m.category || "Other";
      if (!map.has(cat)) map.set(cat, []);
      map.get(cat)!.push(m);
    }
    const cats = [...map.keys()].sort((a, b) => {
      const ia = CATEGORY_ORDER.indexOf(a);
      const ib = CATEGORY_ORDER.indexOf(b);
      if (ia === -1 && ib === -1) return a.localeCompare(b);
      if (ia === -1) return 1;
      if (ib === -1) return -1;
      return ia - ib;
    });
    return cats.map((c) => ({
      cat: c,
      items: map.get(c)!.sort((a, b) => a.name.localeCompare(b.name)),
    }));
  }, [manifests, query]);

  const total = Object.keys(manifests).length;

  return (
    <aside className={`sidebar${open ? "" : " closed"}`}>
      <div className="sidebar-head">
        <span className="section-title">Components</span>
        <span className="count">{total}</span>
      </div>
      <div className="search">
        <span className="icon">
          <Icon name="search" size={14} />
        </span>
        <input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search parts, e.g. LED"
          spellCheck={false}
        />
      </div>
      <div className="library scroll-thin">
        {groups.map((g) => (
          <div className="cat" key={g.cat}>
            <div className="cat-title">
              <Icon name="layers" size={11} />
              {g.cat}
              <span className="count" style={{ marginLeft: "auto" }}>
                {g.items.length}
              </span>
            </div>
            {g.items.map((m) => (
              <div
                key={m.id}
                className={`part${m.sim ? "" : " no-sim"}`}
                draggable
                title={
                  m.sim
                    ? `${m.name}\n${m.description}\n\nDrag onto the canvas.`
                    : `${m.name}\n${m.description}\n\nVisual-only part: it can be wired but has no simulation model.`
                }
                onDragStart={(e) => {
                  e.dataTransfer.setData("application/x-pibench-part", m.id);
                  e.dataTransfer.setData("text/plain", m.id);
                  e.dataTransfer.effectAllowed = "copy";
                }}
                onDoubleClick={() => {
                  const p = useStore.getState().project;
                  if (!p) return;
                  useStore.getState().addComponent(m.id, 620, 380);
                }}
              >
                <div className="part-thumb">
                  <img src={`/components/${m.image}`} alt="" draggable={false} loading="lazy" />
                </div>
                <div className="part-meta">
                  <div className="part-name">{m.name}</div>
                  <div className="part-sub">
                    {m.sim ? `${m.terminals.length} pins · simulated` : "visual only"}
                  </div>
                </div>
              </div>
            ))}
          </div>
        ))}
        {!groups.length && <div className="insp-empty">No component matches “{query}”.</div>}
      </div>
    </aside>
  );
}
