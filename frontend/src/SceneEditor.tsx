import { useMemo, useState } from "react";
import { useStore } from "./store";
import { Modal } from "./ui";
import type { ObjectShape, PathObject, Scene, SceneObject } from "./types";

type Tool = "select" | "path" | "marker" | "rect" | "erase" | "start";

type Selection = { kind: "path"; index: number } | { kind: "object"; index: number } | null;

const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value));

function newId(prefix: string): string {
  return `${prefix}_${Math.random().toString(36).slice(2, 8)}`;
}

function rgb(c: [number, number, number]): string {
  return `rgb(${c[0]},${c[1]},${c[2]})`;
}

function hex(c: [number, number, number]): string {
  return `#${c.map((v) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, "0")).join("")}`;
}

function fromHex(value: string): [number, number, number] {
  const m = /^#?([0-9a-f]{6})$/i.exec(value.trim());
  if (!m) return [128, 128, 128];
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function defaultScene(): Scene {
  return {
    width_mm: 1200,
    height_mm: 800,
    background: [236, 236, 231],
    paths: [],
    objects: [],
  };
}

export function SceneEditor({ onClose }: { onClose: () => void }) {
  const project = useStore((s) => s.project);
  const initialScene = project?.robot?.scene;
  const initialStart = project?.robot?.start;
  const [scene, setScene] = useState<Scene>(() => clone(initialScene ?? defaultScene()));
  const [start, setStart] = useState(() =>
    clone(initialStart ?? { x_mm: 200, y_mm: 400, heading_deg: 0 })
  );
  const [tool, setTool] = useState<Tool>("select");
  const [selected, setSelected] = useState<Selection>(null);
  const [draft, setDraft] = useState<[number, number][]>([]);
  const [color, setColor] = useState("#2e9e5b");
  const [label, setLabel] = useState("marker");

  const selectedPath: PathObject | undefined =
    selected?.kind === "path" ? scene.paths[selected.index] : undefined;
  const selectedObject: SceneObject | undefined =
    selected?.kind === "object" ? scene.objects[selected.index] : undefined;

  const set = (fn: (s: Scene) => void) => {
    const next = clone(scene);
    fn(next);
    setScene(next);
  };

  const setPath = (fn: (p: PathObject) => void) => {
    set((s) => {
      if (selected?.kind === "path" && s.paths[selected.index]) fn(s.paths[selected.index]);
    });
  };

  const setObject = (fn: (o: SceneObject) => void) => {
    set((s) => {
      if (selected?.kind === "object" && s.objects[selected.index]) fn(s.objects[selected.index]);
    });
  };

  const point = (e: React.MouseEvent<SVGSVGElement>): [number, number] => {
    const rect = e.currentTarget.getBoundingClientRect();
    const scale = Math.min(rect.width / scene.width_mm, rect.height / scene.height_mm);
    const ox = (rect.width - scene.width_mm * scale) / 2;
    const oy = (rect.height - scene.height_mm * scale) / 2;
    return [
      Math.max(0, Math.round((e.clientX - rect.left - ox) / scale)),
      Math.max(0, Math.round((e.clientY - rect.top - oy) / scale)),
    ];
  };

  const click = (e: React.MouseEvent<SVGSVGElement>) => {
    const [x, y] = point(e);
    if (tool === "path") {
      setDraft((d) => [...d, [x, y]]);
      return;
    }
    if (tool === "marker") {
      const obj: SceneObject = {
        id: newId("obj"),
        label: label || "marker",
        x_mm: x,
        y_mm: y,
        shape: { kind: "circle", radius_mm: 50 },
        color: fromHex(color),
        layer: 0,
        surface: "matte",
      };
      set((s) => s.objects.push(obj));
      setSelected({ kind: "object", index: scene.objects.length });
      return;
    }
    if (tool === "rect") {
      const obj: SceneObject = {
        id: newId("obj"),
        label: label || "shape",
        x_mm: x,
        y_mm: y,
        shape: { kind: "rect", width_mm: 180, height_mm: 120, rotation_deg: 0 },
        color: fromHex(color),
        layer: 0,
        surface: "matte",
      };
      set((s) => s.objects.push(obj));
      setSelected({ kind: "object", index: scene.objects.length });
      return;
    }
    if (tool === "start") {
      setStart((s) => ({ ...s, x_mm: x, y_mm: y }));
      return;
    }
    if (tool === "erase") {
      const objIndex = scene.objects.findIndex((o) => objectContains(o, x, y));
      if (objIndex >= 0) {
        set((s) => s.objects.splice(objIndex, 1));
        setSelected(null);
        return;
      }
      const pathIndex = scene.paths.findIndex((p) => distanceToPath(x, y, p.points) <= Math.max(p.width_mm, 12) / 2);
      if (pathIndex >= 0) {
        set((s) => s.paths.splice(pathIndex, 1));
        setSelected(null);
      }
      return;
    }
    const objIndex = scene.objects.findIndex((o) => objectContains(o, x, y));
    if (objIndex >= 0) {
      setSelected({ kind: "object", index: objIndex });
      return;
    }
    const pathIndex = scene.paths.findIndex((p) => distanceToPath(x, y, p.points) <= Math.max(p.width_mm, 16) / 2);
    setSelected(pathIndex >= 0 ? { kind: "path", index: pathIndex } : null);
  };

  const finishPath = () => {
    if (draft.length < 2) return;
    const path: PathObject = {
      id: newId("path"),
      label: label || "path",
      points: draft,
      width_mm: 18,
      color: fromHex(color),
      detectable: true,
    };
    set((s) => s.paths.push(path));
    setSelected({ kind: "path", index: scene.paths.length });
    setDraft([]);
  };

  const save = () => {
    useStore.getState().mutate((p) => {
      if (!p.robot) return;
      p.robot.scene = scene;
      p.robot.start = start;
    }, { history: true });
    onClose();
  };

  const objectCount = scene.paths.length + scene.objects.length;
  const grid = useMemo(() => {
    const step = 100;
    const lines: React.ReactNode[] = [];
    for (let x = step; x < scene.width_mm; x += step) {
      lines.push(<line key={`v${x}`} x1={x} y1={0} x2={x} y2={scene.height_mm} stroke="#20262c" strokeWidth={1} />);
    }
    for (let y = step; y < scene.height_mm; y += step) {
      lines.push(<line key={`h${y}`} x1={0} y1={y} x2={scene.width_mm} y2={y} stroke="#20262c" strokeWidth={1} />);
    }
    return lines;
  }, [scene.width_mm, scene.height_mm]);

  return (
    <Modal
      title="World editor"
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>Cancel</button>
          <button className="btn primary" onClick={save}>Apply to project</button>
        </>
      }
      wide
    >
      <div className="scene-editor">
        <div className="scene-toolbar">
          {(["select", "path", "marker", "rect", "erase", "start"] as Tool[]).map((t) => (
            <button key={t} className={`btn sm${tool === t ? " primary" : ""}`} onClick={() => setTool(t)}>
              {t}
            </button>
          ))}
          {tool === "path" && (
            <>
              <button className="btn sm" onClick={finishPath} disabled={draft.length < 2}>Finish path</button>
              <button className="btn sm" onClick={() => setDraft([])} disabled={draft.length === 0}>Clear draft</button>
            </>
          )}
          <div className="topbar-spacer" />
          <label className="scene-color">Colour
            <input type="color" value={color} onChange={(e) => setColor(e.target.value)} />
          </label>
          <label className="scene-color">Label
            <input className="input" value={label} onChange={(e) => setLabel(e.target.value)} style={{ width: 110 }} />
          </label>
        </div>

        <div className="scene-stage">
          <svg
            className={`scene-map${tool === "erase" ? " erasing" : ""}`}
            viewBox={`0 0 ${scene.width_mm} ${scene.height_mm}`}
            onClick={click}
            role="img"
            aria-label="Physical world editor"
          >
            <rect x={0} y={0} width={scene.width_mm} height={scene.height_mm} fill={rgb(scene.background)} />
            <g opacity={0.35}>{grid}</g>
            {scene.paths.map((p, i) => (
              <polyline
                key={p.id || i}
                points={p.points.map(([x, y]) => `${x},${y}`).join(" ")}
                fill="none"
                stroke={rgb(p.color)}
                strokeWidth={p.width_mm}
                strokeLinecap="round"
                strokeLinejoin="round"
                opacity={p.detectable ? 1 : 0.35}
                style={{ cursor: "pointer" }}
              />
            ))}
            {scene.objects.map((o, i) => (
              <g key={o.id || i} style={{ cursor: "pointer" }}>
                {o.shape.kind === "circle" ? (
                  <circle cx={o.x_mm} cy={o.y_mm} r={o.shape.radius_mm} fill={rgb(o.color)} opacity={0.92} />
                ) : (
                  <rect
                    x={o.x_mm - o.shape.width_mm / 2}
                    y={o.y_mm - o.shape.height_mm / 2}
                    width={o.shape.width_mm}
                    height={o.shape.height_mm}
                    fill={rgb(o.color)}
                    opacity={0.92}
                    transform={`rotate(${o.shape.rotation_deg ?? 0} ${o.x_mm} ${o.y_mm})`}
                  />
                )}
                {o.label && <text x={o.x_mm} y={o.y_mm + 4} textAnchor="middle" className="map-marker-label">{o.label}</text>}
              </g>
            ))}
            {draft.length > 0 && (
              <polyline
                points={draft.map(([x, y]) => `${x},${y}`).join(" ")}
                fill="none"
                stroke={color}
                strokeWidth={18}
                strokeDasharray="22 14"
                strokeLinecap="round"
              />
            )}
            <g transform={`translate(${start.x_mm} ${start.y_mm}) rotate(${start.heading_deg})`}>
              <rect x={-65} y={-48} width={130} height={96} rx={12} fill="#2a3138" stroke="#8b95a3" strokeWidth={3} />
              <polygon points="50,0 28,-12 28,12" fill="#57c4ff" />
            </g>
          </svg>
        </div>

        <aside className="scene-side">
          <div className="robot-panel-title">World</div>
          <label>Width <input className="input" type="number" min={100} value={scene.width_mm} onChange={(e) => set((s) => { s.width_mm = Math.max(100, Number(e.target.value) || 100); })} /></label>
          <label>Height <input className="input" type="number" min={100} value={scene.height_mm} onChange={(e) => set((s) => { s.height_mm = Math.max(100, Number(e.target.value) || 100); })} /></label>
          <label>Background <input type="color" value={hex(scene.background)} onChange={(e) => set((s) => { s.background = fromHex(e.target.value); })} /></label>

          <div className="robot-panel-title" style={{ marginTop: 12 }}>Start pose</div>
          <label>X <input className="input" type="number" value={start.x_mm} onChange={(e) => setStart((s) => ({ ...s, x_mm: Number(e.target.value) }))} /></label>
          <label>Y <input className="input" type="number" value={start.y_mm} onChange={(e) => setStart((s) => ({ ...s, y_mm: Number(e.target.value) }))} /></label>
          <label>Heading° <input className="input" type="number" value={start.heading_deg} onChange={(e) => setStart((s) => ({ ...s, heading_deg: Number(e.target.value) }))} /></label>

          <div className="robot-panel-title" style={{ marginTop: 12 }}>Selection</div>
          {selectedPath && (
            <div className="scene-props">
              <label>Label <input className="input" value={selectedPath.label} onChange={(e) => setPath((p) => { p.label = e.target.value; })} /></label>
              <label>Width <input className="input" type="number" min={1} value={selectedPath.width_mm} onChange={(e) => setPath((p) => { p.width_mm = Number(e.target.value); })} /></label>
              <label>Colour <input type="color" value={hex(selectedPath.color)} onChange={(e) => setPath((p) => { p.color = fromHex(e.target.value); })} /></label>
              <label className="toggle"><input type="checkbox" checked={selectedPath.detectable} onChange={(e) => setPath((p) => { p.detectable = e.target.checked; })} /> Line sensor detects it</label>
              <div className="dim">{selectedPath.points.length} points</div>
              <button className="btn sm" onClick={() => { set((s) => s.paths.splice(selected!.index as number, 1)); setSelected(null); }}>Remove path</button>
            </div>
          )}
          {selectedObject && (
            <div className="scene-props">
              <label>Label <input className="input" value={selectedObject.label} onChange={(e) => setObject((o) => { o.label = e.target.value; })} /></label>
              <label>X <input className="input" type="number" value={selectedObject.x_mm} onChange={(e) => setObject((o) => { o.x_mm = Number(e.target.value); })} /></label>
              <label>Y <input className="input" type="number" value={selectedObject.y_mm} onChange={(e) => setObject((o) => { o.y_mm = Number(e.target.value); })} /></label>
              <label>Colour <input type="color" value={hex(selectedObject.color)} onChange={(e) => setObject((o) => { o.color = fromHex(e.target.value); })} /></label>
              <label>Layer <input className="input" type="number" value={selectedObject.layer} onChange={(e) => setObject((o) => { o.layer = Number(e.target.value); })} /></label>
              <label>Surface <input className="input" value={selectedObject.surface} onChange={(e) => setObject((o) => { o.surface = e.target.value; })} /></label>
              {selectedObject.shape.kind === "circle" ? (
                <label>Radius <input className="input" type="number" min={1} value={selectedObject.shape.radius_mm} onChange={(e) => setObject((o) => { o.shape = { kind: "circle", radius_mm: Number(e.target.value) }; })} /></label>
              ) : (
                <>
                  <label>Width <input className="input" type="number" min={1} value={selectedObject.shape.width_mm} onChange={(e) => setObject((o) => { const s = o.shape as Extract<ObjectShape, { kind: "rect" }>; o.shape = { ...s, width_mm: Number(e.target.value) }; })} /></label>
                  <label>Height <input className="input" type="number" min={1} value={selectedObject.shape.height_mm} onChange={(e) => setObject((o) => { const s = o.shape as Extract<ObjectShape, { kind: "rect" }>; o.shape = { ...s, height_mm: Number(e.target.value) }; })} /></label>
                  <label>Rotation° <input className="input" type="number" value={selectedObject.shape.rotation_deg ?? 0} onChange={(e) => setObject((o) => { const s = o.shape as Extract<ObjectShape, { kind: "rect" }>; o.shape = { ...s, rotation_deg: Number(e.target.value) }; })} /></label>
                </>
              )}
              <button className="btn sm" onClick={() => { set((s) => s.objects.splice(selected!.index as number, 1)); setSelected(null); }}>Remove object</button>
            </div>
          )}
          {!selected && <div className="dim">{objectCount === 0 ? "No geometry yet. Draw a path, place a marker or add a coloured shape." : "Click a path or object to edit it."}</div>}

          <div className="robot-panel-title" style={{ marginTop: 12 }}>Contents</div>
          <div className="dim">{scene.paths.length} paths · {scene.objects.length} objects</div>
        </aside>
      </div>
    </Modal>
  );
}

function objectContains(o: SceneObject, x: number, y: number): boolean {
  if (o.shape.kind === "circle") {
    return Math.hypot(x - o.x_mm, y - o.y_mm) <= o.shape.radius_mm;
  }
  const a = ((o.shape.rotation_deg ?? 0) * Math.PI) / 180;
  const dx = x - o.x_mm;
  const dy = y - o.y_mm;
  const lx = dx * Math.cos(a) + dy * Math.sin(a);
  const ly = -dx * Math.sin(a) + dy * Math.cos(a);
  return Math.abs(lx) <= o.shape.width_mm / 2 && Math.abs(ly) <= o.shape.height_mm / 2;
}

function distanceToPath(px: number, py: number, points: [number, number][]): number {
  if (points.length === 0) return Number.POSITIVE_INFINITY;
  if (points.length === 1) return Math.hypot(px - points[0][0], py - points[0][1]);
  let best = Number.POSITIVE_INFINITY;
  for (let i = 0; i < points.length - 1; i++) {
    const [ax, ay] = points[i];
    const [bx, by] = points[i + 1];
    const dx = bx - ax;
    const dy = by - ay;
    const len2 = dx * dx + dy * dy;
    const t = len2 <= 1e-9 ? 0 : Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / len2));
    best = Math.min(best, Math.hypot(px - (ax + t * dx), py - (ay + t * dy)));
  }
  return best;
}
