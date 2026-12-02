import { useEffect, useMemo, useRef, useState } from "react";
import { useStore } from "./store";
import type { BlockDef, BlockPort, ComponentManifest, Instance, Project, SchematicLayout, Terminal, Wire } from "./types";
import { Icon, Modal } from "./ui";
import { SchematicSymbol, schematicPinWorld, symbolGeometry } from "./canvas/Symbols";

type Pt = { x: number; y: number };

function uid(prefix: string) {
  return `${prefix}_${Math.random().toString(36).slice(2, 8)}`;
}
function snap(v: number, s = 10) {
  return Math.round(v / s) * s;
}

function fallbackLayout(comps: Instance[], layout?: SchematicLayout): SchematicLayout {
  if (layout && Object.keys(layout.components ?? {}).length) {
    return {
      components: { ...layout.components },
      wires: { ...(layout.wires ?? {}) },
      zoom: layout.zoom || 1.1,
      pan: layout.pan ?? [40, 40],
      net_labels: layout.net_labels ?? {},
    };
  }
  const components: Record<string, { x: number; y: number; rotation: number }> = {};
  comps.forEach((c, i) => {
    components[c.id] = { x: 120 + (i % 4) * 180, y: 90 + Math.floor(i / 4) * 140, rotation: 0 };
  });
  return { components, wires: {}, zoom: 1.1, pan: [40, 40], net_labels: {} };
}

function BlockCanvas({
  draft,
  manifests,
  selected,
  onSelect,
  onChange,
  onOpenBlock,
}: {
  draft: BlockDef;
  manifests: Record<string, ComponentManifest>;
  selected: string[];
  onSelect: (ids: string[]) => void;
  onChange: (d: BlockDef, record?: boolean) => void;
  onOpenBlock: (id: string) => void;
}) {
  const layout = useMemo(() => fallbackLayout(draft.components, draft.schematic), [draft.components, draft.schematic]);
  const [zoom, setZoom] = useState(layout.zoom || 1.1);
  const [pan, setPan] = useState({ x: layout.pan?.[0] ?? 40, y: layout.pan?.[1] ?? 40 });
  const [draftPt, setDraftPt] = useState<Pt | null>(null);
  const [from, setFrom] = useState<Pt | null>(null);
  const [wireFrom, setWireFrom] = useState<{ component: string; terminal: string } | null>(null);
  const svgRef = useRef<SVGSVGElement>(null);
  const drag = useRef<any>(null);

  const commit = (p: BlockDef, record = true) => onChange(p, record);
  const toWorld = (e: { clientX: number; clientY: number }) => {
    const r = svgRef.current!.getBoundingClientRect();
    return { x: (e.clientX - r.left - pan.x) / zoom, y: (e.clientY - r.top - pan.y) / zoom };
  };
  const pointOf = (component: string, terminal: string) => {
    const inst = draft.components.find((c) => c.id === component);
    const man = inst ? manifests[inst.part] : undefined;
    const pl = inst ? layout.components[inst.id] : undefined;
    if (!inst || !man || !pl) return null;
    return schematicPinWorld(inst, man, pl, terminal);
  };

  const onDown = (e: React.PointerEvent<SVGSVGElement>) => {
    const t = e.target as Element;
    const term = t.closest("[data-term]") as HTMLElement | null;
    const comp = t.closest("[data-comp-id]") as HTMLElement | null;
    (e.currentTarget as SVGSVGElement).setPointerCapture(e.pointerId);
    if (term) {
      const component = term.getAttribute("data-comp")!;
      const terminal = term.getAttribute("data-term")!;
      setWireFrom({ component, terminal });
      setFrom(pointOf(component, terminal));
      setDraftPt(toWorld(e));
      drag.current = { mode: "wire" };
      return;
    }
    if (comp) {
      const id = comp.getAttribute("data-comp-id")!;
      onSelect(e.shiftKey ? (selected.includes(id) ? selected.filter((x) => x !== id) : selected.concat(id)) : [id]);
      drag.current = { mode: "move", last: toWorld(e), ids: selected.includes(id) ? selected : [id], moved: false };
      return;
    }
    drag.current = { mode: "pan", sx: e.clientX, sy: e.clientY, px: pan.x, py: pan.y };
  };

  const onMove = (e: React.PointerEvent<SVGSVGElement>) => {
    const d = drag.current;
    if (!d) return;
    if (d.mode === "pan") {
      setPan({ x: d.px + (e.clientX - d.sx), y: d.py + (e.clientY - d.sy) });
      return;
    }
    const p = toWorld(e);
    if (d.mode === "move") {
      const dx = p.x - d.last.x;
      const dy = p.y - d.last.y;
      d.moved = true;
      const next = structuredClone(draft);
      next.schematic = fallbackLayout(draft.components, draft.schematic);
      next.schematic.pan = [pan.x, pan.y];
      for (const id of d.ids) {
        const pl = next.schematic.components[id];
        if (pl) { pl.x += dx; pl.y += dy; }
      }
      d.last = p;
      commit(next, false);
    } else if (wireFrom && from && d.mode === "wire") {
      const el = document.elementFromPoint(e.clientX, e.clientY);
      const term = el?.closest("[data-term]") as HTMLElement | null;
      if (term) {
        const cp = pointOf(term.getAttribute("data-comp")!, term.getAttribute("data-term")!);
        setDraftPt(cp ?? { x: snap(p.x), y: snap(p.y) });
      } else setDraftPt({ x: snap(p.x), y: snap(p.y) });
    }
  };

  const onUp = (e: React.PointerEvent<SVGSVGElement>) => {
    const d = drag.current;
    drag.current = null;
    setDraftPt(null);
    setFrom(null);
    if (d?.mode === "wire" || wireFrom) {
      const el = document.elementFromPoint(e.clientX, e.clientY);
      const term = el?.closest("[data-term]") as HTMLElement | null;
      if (term && wireFrom) {
        const target = { component: term.getAttribute("data-comp")!, terminal: term.getAttribute("data-term")! };
        if (target.component !== wireFrom.component || target.terminal !== wireFrom.terminal) {
          const next = structuredClone(draft);
          const exists = next.wires.some(
            (w) =>
              (w.a.component === wireFrom.component && w.a.terminal === wireFrom.terminal && w.b.component === target.component && w.b.terminal === target.terminal) ||
              (w.b.component === wireFrom.component && w.b.terminal === wireFrom.terminal && w.a.component === target.component && w.a.terminal === target.terminal)
          );
          if (!exists) {
            next.wires.push({
              id: uid("w"),
              a: wireFrom,
              b: target,
              color: "#8ea0b5",
              points: [],
            });
            commit(next);
          }
        }
      }
      setWireFrom(null);
    }
    if (d?.mode === "move") {
      const next = structuredClone(draft);
      next.schematic = fallbackLayout(draft.components, draft.schematic);
      next.schematic.pan = [pan.x, pan.y];
      next.schematic.zoom = zoom;
      commit(next, false);
    }
  };

  const fit = () => {
    const el = svgRef.current?.parentElement;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    for (const c of draft.components) {
      const man = manifests[c.part];
      const pl = layout.components[c.id];
      if (!man || !pl) continue;
      const g = symbolGeometry(man);
      minX = Math.min(minX, pl.x - g.w / 2 - 20);
      maxX = Math.max(maxX, pl.x + g.w / 2 + 20);
      minY = Math.min(minY, pl.y - g.h / 2 - 20);
      maxY = Math.max(maxY, pl.y + g.h / 2 + 30);
    }
    if (!isFinite(minX)) return;
    const z = Math.min(3, Math.max(0.2, Math.min((rect.width - 60) / (maxX - minX), (rect.height - 60) / (maxY - minY))));
    setZoom(z);
    setPan({ x: (rect.width - (maxX - minX) * z) / 2 - minX * z, y: (rect.height - (maxY - minY) * z) / 2 - minY * z });
  };

  const pathOf = (a: Pt, b: Pt) => {
    const mx = snap((a.x + b.x) / 2);
    if (Math.abs(a.x - b.x) < 2 || Math.abs(a.y - b.y) < 2) return `M ${a.x} ${a.y} L ${b.x} ${b.y}`;
    return `M ${a.x} ${a.y} L ${mx} ${a.y} L ${mx} ${b.y} L ${b.x} ${b.y}`;
  };

  return (
    <div
      className="block-canvas"
      onWheel={(e) => {
        e.preventDefault();
        setZoom((z) => Math.min(5, Math.max(0.2, z * Math.exp(-e.deltaY * 0.0015))));
      }}
    >
      <svg ref={svgRef} className="canvas-svg block-svg" onPointerDown={onDown} onPointerMove={onMove} onPointerUp={onUp} onPointerCancel={onUp}
        onDoubleClick={(e) => {
          const comp = (e.target as Element).closest("[data-comp-id]") as HTMLElement | null;
          const inst = comp ? draft.components.find((c) => c.id === comp.getAttribute("data-comp-id")) : null;
          if (inst?.part.startsWith("block:")) onOpenBlock(inst.part.slice(6));
        }}
      >
        <g transform={`translate(${pan.x} ${pan.y}) scale(${zoom})`}>
          {draft.wires.map((w) => {
            const a = pointOf(w.a.component, w.a.terminal);
            const b = pointOf(w.b.component, w.b.terminal);
            if (!a || !b) return null;
            return <path key={w.id} d={pathOf(a, b)} stroke="#8ea0b5" strokeWidth={1.5} fill="none" />;
          })}
          {draft.components.map((c) => {
            const man = manifests[c.part];
            const pl = layout.components[c.id];
            if (!man || !pl) {
              return (
                <g key={c.id} transform={`translate(${pl?.x ?? 0} ${pl?.y ?? 0})`}>
                  <rect x={-40} y={-20} width={80} height={40} fill="#2a2f36" stroke="#ff9b9b" strokeDasharray="3 2" />
                  <text x={0} y={3} textAnchor="middle" fontSize={7} fill="#ff9b9b">{c.part}</text>
                </g>
              );
            }
            return <SchematicSymbol key={c.id} inst={c} man={man} placement={pl} selected={selected.includes(c.id)} />;
          })}
          {from && draftPt && <path d={pathOf(from, draftPt)} stroke="#8fd8ff" strokeWidth={1.4} fill="none" strokeDasharray="4 3" />}
        </g>
      </svg>
      <div className="canvas-tools">
        <button className="btn ghost icon sm" onClick={() => setZoom((z) => z * 1.2)} title="Zoom in"><Icon name="zoom-in" size={13} /></button>
        <button className="btn ghost icon sm" onClick={() => setZoom((z) => z / 1.2)} title="Zoom out"><Icon name="zoom-out" size={13} /></button>
        <button className="btn ghost icon sm" onClick={fit} title="Fit"><Icon name="fit" size={13} /></button>
      </div>
    </div>
  );
}

export function BlockEditor({ blockId, onClose }: { blockId: string; onClose: () => void }) {
  const project = useStore((s) => s.project);
  const manifests = useStore((s) => s.manifests);
  const saveBlockDef = useStore((s) => s.saveBlockDef);
  const duplicateBlockDef = useStore((s) => s.duplicateBlockDef);
  const deleteBlockDef = useStore((s) => s.deleteBlockDef);
  const exportBlockDef = useStore((s) => s.exportBlockDef);
  const addBlockDef = useStore((s) => s.addBlockDef);
  const setToast = useStore((s) => s.setToast);
  const [currentId, setCurrentId] = useState(blockId);
  const [path, setPath] = useState<string[]>([blockId]);
  const [draft, setDraft] = useState<BlockDef | null>(null);
  const [history, setHistory] = useState<BlockDef[]>([]);
  const [future, setFuture] = useState<BlockDef[]>([]);
  const [selected, setSelected] = useState<string[]>([]);
  const [addPart, setAddPart] = useState("resistor");
  const [pinLabel, setPinLabel] = useState("");
  const [pinTerminal, setPinTerminal] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [dirty, setDirty] = useState(false);

  useEffect(() => {
    const def = project?.blocks.find((b) => b.id === currentId);
    setDraft(def ? structuredClone(def) : null);
    setHistory([]);
    setFuture([]);
    setSelected([]);
    setDirty(false);
    setError(null);
  }, [currentId, project?.blocks.length]);

  const defs = project?.blocks ?? [];
  const selectedInst = draft?.components.find((c) => c.id === selected[0]);
  const selectedMan = selectedInst ? manifests[selectedInst.part] : undefined;

  const update = (next: BlockDef, record = true) => {
    if (record && draft) {
      setHistory((h) => h.concat(structuredClone(draft)).slice(-60));
      setFuture([]);
    }
    setDraft(next);
    setDirty(true);
  };

  const undo = () => {
    if (!history.length || !draft) return;
    const prev = history[history.length - 1];
    setHistory(history.slice(0, -1));
    setFuture(future.concat(structuredClone(draft)));
    setDraft(prev);
    setDirty(true);
  };
  const redo = () => {
    if (!future.length || !draft) return;
    const next = future[future.length - 1];
    setFuture(future.slice(0, -1));
    setHistory(history.concat(structuredClone(draft)));
    setDraft(next);
    setDirty(true);
  };

  const usedPorts = useMemo(() => {
    if (!project || !draft) return new Set<string>();
    const used = new Set<string>();
    const part = `block:${draft.id}`;
    for (const c of project.components) {
      if (c.part !== part) continue;
      for (const w of project.wires) {
        if (w.a.component === c.id) used.add(w.a.terminal);
        if (w.b.component === c.id) used.add(w.b.terminal);
      }
    }
    for (const b of project.blocks) {
      if (b.id === draft.id) continue;
      for (const c of b.components) {
        if (c.part !== part) continue;
        for (const w of b.wires) {
          if (w.a.component === c.id) used.add(w.a.terminal);
          if (w.b.component === c.id) used.add(w.b.terminal);
        }
      }
    }
    return used;
  }, [project, draft]);

  if (!project) return null;
  if (!draft) {
    return (
      <Modal title="Block editor" onClose={onClose} footer={<button className="btn" onClick={onClose}>Close</button>}>
        <div className="insp-empty">This block no longer exists.</div>
      </Modal>
    );
  }

  const addComponent = () => {
    const man = manifests[addPart];
    if (!man) return;
    if (addPart.startsWith("block:")) {
      const target = addPart.slice(6);
      if (target === draft.id || dependsOn(defs, target, draft.id, new Set())) {
        setToast({ kind: "error", message: "That block would create a recursive definition." });
        return;
      }
    }
    const id = uid(addPart.replace(/[^a-z0-9]/gi, "").slice(0, 6) || "c");
    const inst: Instance = {
      id,
      part: addPart,
      x: 60 + (draft.components.length % 4) * 180,
      y: 60 + Math.floor(draft.components.length / 4) * 130,
      rotation: 0,
      label: `${addPart.slice(0, 3).toUpperCase()}${draft.components.length + 1}`,
      props: addPart === "resistor" ? { ohms: 220 } : {},
    };
    const next = structuredClone(draft);
    next.components.push(inst);
    next.schematic = fallbackLayout(next.components, next.schematic);
    next.schematic.components[id] = { x: 140 + (next.components.length % 4) * 180, y: 100 + Math.floor(next.components.length / 4) * 130, rotation: 0 };
    update(next);
    setSelected([id]);
  };

  const addPin = () => {
    if (!selectedInst) {
      setToast({ kind: "error", message: "Select an internal component first." });
      return;
    }
    if (!pinTerminal) {
      setToast({ kind: "error", message: "Choose a terminal to expose." });
      return;
    }
    const id = uid("p");
    const label = pinLabel.trim() || pinTerminal.toUpperCase();
    const next = structuredClone(draft);
    next.terminals.push({
      id,
      label,
      internal_component: selectedInst.id,
      internal_terminal: pinTerminal,
    });
    next.pin_directions = { ...(next.pin_directions ?? {}), [id]: "bidirectional" };
    next.height = Math.max(next.height, 30 + next.terminals.length * 18);
    update(next);
    setPinLabel("");
    setPinTerminal("");
  };

  const removePin = (id: string) => {
    if (usedPorts.has(id)) {
      setToast({ kind: "error", message: `Pin ${id} is connected in a parent circuit. Disconnect it first.` });
      return;
    }
    const next = structuredClone(draft);
    next.terminals = next.terminals.filter((p) => p.id !== id);
    if (next.pin_directions) delete next.pin_directions[id];
    update(next);
  };

  const movePin = (id: string, delta: number) => {
    const next = structuredClone(draft);
    const i = next.terminals.findIndex((p) => p.id === id);
    const j = i + delta;
    if (i < 0 || j < 0 || j >= next.terminals.length) return;
    [next.terminals[i], next.terminals[j]] = [next.terminals[j], next.terminals[i]];
    update(next);
  };

  const save = () => {
    const problems: string[] = [];
    if (!draft.name.trim()) problems.push("The block needs a name.");
    for (const p of draft.terminals) {
      const c = draft.components.find((x) => x.id === p.internal_component);
      const man = c ? manifests[c.part] : undefined;
      if (!c) problems.push(`Pin ${p.label || p.id} points to missing component ${p.internal_component}.`);
      else if (man && !man.terminals.some((t) => t.id === p.internal_terminal))
        problems.push(`Pin ${p.label || p.id} points to missing terminal ${p.internal_terminal}.`);
    }
    for (const c of draft.components) {
      if (c.part.startsWith("block:")) {
        const dep = c.part.slice(6);
        if (dep === draft.id || dependsOn(defs, dep, draft.id, new Set()))
          problems.push(`The block contains itself through “${dep}”.`);
      }
    }
    const ids = new Set<string>();
    for (const c of draft.components) {
      if (ids.has(c.id)) problems.push(`Duplicate internal component id ${c.id}.`);
      ids.add(c.id);
    }
    if (problems.length) {
      setError(problems.join("\n"));
      return;
    }
    setError(null);
    saveBlockDef(draft);
    setDirty(false);
    setHistory([]);
    setFuture([]);
  };

  const navigate = (id: string) => {
    if (dirty) save();
    setCurrentId(id);
    setPath((p) => (p.includes(id) ? p.slice(0, p.indexOf(id) + 1) : p.concat(id)));
  };

  const importFile = async (file: File) => {
    try {
      const raw = JSON.parse(await file.text());
      const incoming: BlockDef[] = [];
      if (raw.format === "pibench-block" && raw.block) {
        incoming.push(raw.block, ...(raw.dependencies ?? []));
      } else if (raw.id && Array.isArray(raw.components)) {
        incoming.push(raw);
      } else throw new Error("not a PiBench block file");
      const idMap = new Map<string, string>();
      for (const b of incoming) {
        const exists = defs.some((d) => d.id === b.id);
        idMap.set(b.id, b.id.startsWith("block_") && !exists ? b.id : uid("block"));
      }
      for (const b of incoming) {
        const copy: BlockDef = structuredClone(b);
        copy.id = idMap.get(b.id)!;
        copy.name = b === raw.block || incoming.length === 1 ? `${b.name}` : b.name;
        copy.components = copy.components.map((c) => {
          if (!c.part.startsWith("block:")) return c;
          const old = c.part.slice(6);
          return { ...c, part: `block:${idMap.get(old) ?? old}` };
        });
        addBlockDef(copy);
      }
      const main = incoming[0];
      setToast({ kind: "success", message: `Imported block “${main?.name ?? "block"}”` });
      setCurrentId(idMap.get(main.id)!);
      setPath([idMap.get(main.id)!]);
    } catch (e) {
      setToast({ kind: "error", message: `Block import failed: ${e}` });
    }
  };

  const blockOptions = Object.values(manifests)
    .filter((m) => m.id !== `block:${draft.id}` && !(m.id.startsWith("block:") && dependsOn(defs, m.id.slice(6), draft.id, new Set())))
    .sort((a, b) => a.name.localeCompare(b.name));

  return (
    <div className="block-editor-backdrop">
      <div className="block-editor">
        <header className="block-editor-head">
          <div className="crumbs">
            <button className="crumb" onClick={onClose}>Main circuit</button>
            {path.map((id, i) => (
              <span key={id} className="crumb-wrap">
                <span className="crumb-sep">/</span>
                <button
                  className={`crumb${i === path.length - 1 ? " current" : ""}`}
                  onClick={() => {
                    if (i === path.length - 1) return;
                    if (dirty) save();
                    setCurrentId(id);
                    setPath(path.slice(0, i + 1));
                  }}
                >
                  {devsName(defs, id)}
                </button>
              </span>
            ))}
          </div>
          <div className="block-editor-actions">
            <button className="btn sm" onClick={undo} disabled={!history.length}><Icon name="undo" size={12} /></button>
            <button className="btn sm" onClick={redo} disabled={!future.length}><Icon name="redo" size={12} /></button>
            <button className="btn sm" onClick={() => duplicateBlockDef(draft.id)}>Duplicate</button>
            <button className="btn sm" onClick={() => exportBlockDef(draft.id)}>Export</button>
            <label className="btn sm" style={{ cursor: "pointer" }}>
              Import
              <input type="file" accept=".json" hidden onChange={(e) => { const f = e.target.files?.[0]; if (f) void importFile(f); }} />
            </label>
            <button className="btn sm danger" onClick={() => { deleteBlockDef(draft.id); onClose(); }}>Delete</button>
            <button className="btn sm primary" onClick={save} disabled={!dirty}>Save block</button>
            <button className="btn sm" onClick={onClose}>Close</button>
          </div>
        </header>
        <div className="block-editor-body">
          <aside className="block-palette">
            <div className="section-title">Add component</div>
            <select className="input" value={addPart} onChange={(e) => setAddPart(e.target.value)}>
              {blockOptions.map((m) => (
                <option key={m.id} value={m.id}>{m.name}</option>
              ))}
            </select>
            <button className="btn sm" style={{ marginTop: 6 }} onClick={addComponent}>Add to block</button>
            <div className="sep" />
            <div className="section-title">Instance</div>
            {selectedInst && selectedMan ? (
              <>
                <div className="dim" style={{ fontSize: 11 }}>{selectedMan.name}</div>
                <div className="field">
                  <label>Reference</label>
                  <input className="input" value={selectedInst.label} onChange={(e) => {
                    const next = structuredClone(draft);
                    const c = next.components.find((x) => x.id === selectedInst.id);
                    if (c) c.label = e.target.value;
                    update(next, false);
                  }} />
                </div>
                <div className="row">
                  <button className="btn sm" onClick={() => {
                    const next = structuredClone(draft);
                    const c = next.components.find((x) => x.id === selectedInst.id);
                    if (c) c.rotation = (c.rotation + 90) % 360;
                    update(next);
                  }}>Rotate 90°</button>
                  <button className="btn sm danger" onClick={() => {
                    const next = structuredClone(draft);
                    next.components = next.components.filter((c) => c.id !== selectedInst.id);
                    next.wires = next.wires.filter((w) => w.a.component !== selectedInst.id && w.b.component !== selectedInst.id);
                    next.terminals = next.terminals.filter((p) => p.internal_component !== selectedInst.id);
                    update(next);
                    setSelected([]);
                  }}>Remove</button>
                </div>
                <div className="sep" />
                <div className="section-title">Expose a pin</div>
                <select className="input" value={pinTerminal} onChange={(e) => setPinTerminal(e.target.value)}>
                  <option value="">— terminal —</option>
                  {selectedMan.terminals.filter((t) => t.kind === "pin").map((t) => (
                    <option key={t.id} value={t.id}>{t.label || t.id}</option>
                  ))}
                </select>
                <input className="input" style={{ marginTop: 6 }} placeholder="Pin label" value={pinLabel} onChange={(e) => setPinLabel(e.target.value)} />
                <button className="btn sm" style={{ marginTop: 6 }} onClick={addPin}>Add external pin</button>
              </>
            ) : (
              <div className="dim" style={{ fontSize: 11, lineHeight: 1.5 }}>
                Select a component to expose one of its terminals as an external pin.
              </div>
            )}
            <div className="sep" />
            <div className="section-title">Block</div>
            <div className="field">
              <label>Name</label>
              <input className="input" value={draft.name} onChange={(e) => update({ ...draft, name: e.target.value }, false)} />
            </div>
            <div className="field">
              <label>Description</label>
              <textarea className="input" style={{ height: 60, padding: 6 }} value={draft.description} onChange={(e) => update({ ...draft, description: e.target.value }, false)} />
            </div>
            <div className="row">
              <div className="field" style={{ flex: 1 }}>
                <label>Width</label>
                <input className="input" type="number" value={draft.width} onChange={(e) => update({ ...draft, width: Math.max(60, Number(e.target.value)) }, false)} />
              </div>
              <div className="field" style={{ flex: 1 }}>
                <label>Height</label>
                <input className="input" type="number" value={draft.height} onChange={(e) => update({ ...draft, height: Math.max(40, Number(e.target.value)) }, false)} />
              </div>
            </div>
          </aside>
          <div className="block-stage">
            <BlockCanvas
              draft={draft}
              manifests={manifests}
              selected={selected}
              onSelect={setSelected}
              onChange={(d, record) => update(d, record !== false)}
              onOpenBlock={navigate}
            />
            {draft.components.length === 0 && (
              <div className="empty-hint">Add components from the left, then wire pins together</div>
            )}
          </div>
          <aside className="block-pins">
            <div className="insp-head">
              <span className="section-title">External pins</span>
              <span className="count">{draft.terminals.length}</span>
            </div>
            {draft.terminals.length === 0 && (
              <div className="dim" style={{ fontSize: 11 }}>No external pins yet. Select a component and expose a terminal.</div>
            )}
            {draft.terminals.map((p, i) => (
              <div className="block-pin" key={p.id} data-pin={p.id}>
                <input
                  className="input"
                  value={p.label}
                  onChange={(e) => {
                    const next = structuredClone(draft);
                    const t = next.terminals.find((x) => x.id === p.id);
                    if (t) t.label = e.target.value;
                    update(next, false);
                  }}
                />
                <select
                  className="input"
                  value={draft.pin_directions?.[p.id] ?? "bidirectional"}
                  onChange={(e) => {
                    const next = structuredClone(draft);
                    next.pin_directions = { ...(next.pin_directions ?? {}), [p.id]: e.target.value };
                    update(next);
                  }}
                >
                  {["input", "output", "bidirectional", "power", "ground"].map((d) => (
                    <option key={d} value={d}>{d}</option>
                  ))}
                </select>
                <div className="row" style={{ gap: 2 }}>
                  <button className="btn ghost icon sm" disabled={i === 0} onClick={() => movePin(p.id, -1)} title="Move up">↑</button>
                  <button className="btn ghost icon sm" disabled={i === draft.terminals.length - 1} onClick={() => movePin(p.id, 1)} title="Move down">↓</button>
                  <button className="btn ghost icon sm" onClick={() => removePin(p.id)} title="Remove pin"><Icon name="trash" size={11} /></button>
                </div>
                <div className="dim" style={{ fontSize: 9.5, gridColumn: "1 / -1" }}>
                  {p.internal_component}.{p.internal_terminal}
                  {usedPorts.has(p.id) ? " · connected in parent" : ""}
                </div>
              </div>
            ))}
          </aside>
        </div>
        {error && <div className="block-error">{error}</div>}
      </div>
    </div>
  );
}

function devsName(defs: BlockDef[], id: string): string {
  return defs.find((d) => d.id === id)?.name ?? id;
}

/** True if following `from`'s internal block instances reaches `target`. */
function dependsOn(defs: BlockDef[], from: string, target: string, seen: Set<string>): boolean {
  if (from === target) return true;
  if (seen.has(from)) return false;
  seen.add(from);
  const def = defs.find((d) => d.id === from);
  if (!def) return false;
  for (const c of def.components) {
    if (!c.part.startsWith("block:")) continue;
    if (dependsOn(defs, c.part.slice(6), target, seen)) return true;
  }
  return false;
}
