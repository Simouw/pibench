import { useState } from "react";
import { useStore } from "./store";
import { exportCircuit } from "./exportScene";
import { Modal } from "./ui";

export function ExportDialog({ onClose }: { onClose: () => void }) {
  const project = useStore((s) => s.project);
  const view = useStore((s) => s.view);
  const selection = useStore((s) => s.selection);
  const [format, setFormat] = useState<"png" | "svg">("png");
  const [target, setTarget] = useState<"breadboard" | "schematic">(
    view === "schematic" ? "schematic" : "breadboard"
  );
  const [background, setBackground] = useState<"transparent" | "white">("white");
  const [scale, setScale] = useState(2);
  const [selectionOnly, setSelectionOnly] = useState(false);
  const [labels, setLabels] = useState(true);
  const [grid, setGrid] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const selectedCount = selection.components.length + selection.wires.length;

  const doExport = async () => {
    if (!project) return;
    setBusy(true);
    setError(null);
    const prev = useStore.getState().view;
    try {
      if (target !== prev) {
        useStore.getState().setView(target);
        await new Promise((r) => setTimeout(r, 140));
      }
      const current = useStore.getState().project ?? project;
      await exportCircuit(current, selection, {
        format,
        view: target,
        background,
        scale,
        selectionOnly,
        labels,
        grid,
      });
      onClose();
    } catch (e) {
      setError(String(e instanceof Error ? e.message : e));
    } finally {
      if (useStore.getState().view !== prev) useStore.getState().setView(prev);
      setBusy(false);
    }
  };

  return (
    <Modal
      title="Export circuit image"
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>Cancel</button>
          <button className="btn primary" onClick={doExport} disabled={busy || (selectionOnly && selectedCount === 0)}>
            {busy ? "Rendering…" : `Export ${format.toUpperCase()}`}
          </button>
        </>
      }
    >
      <div className="export-grid">
        <div className="field">
          <label>Representation</label>
          <div className="seg">
            {(["breadboard", "schematic"] as const).map((v) => (
              <button key={v} className={`seg-btn${target === v ? " active" : ""}`} onClick={() => setTarget(v)}>
                {v === "breadboard" ? "Breadboard" : "Schematic"}
              </button>
            ))}
          </div>
        </div>
        <div className="field">
          <label>Format</label>
          <div className="seg">
            {(["png", "svg"] as const).map((f) => (
              <button key={f} className={`seg-btn${format === f ? " active" : ""}`} onClick={() => setFormat(f)}>
                {f.toUpperCase()}
              </button>
            ))}
          </div>
        </div>
        <div className="field">
          <label>Background</label>
          <div className="seg">
            <button className={`seg-btn${background === "white" ? " active" : ""}`} onClick={() => setBackground("white")}>
              White
            </button>
            <button className={`seg-btn${background === "transparent" ? " active" : ""}`} onClick={() => setBackground("transparent")}>
              Transparent
            </button>
          </div>
        </div>
        <div className="field">
          <label>PNG resolution — <span className="mono">{scale}×</span></label>
          <input type="range" min={1} max={6} step={1} value={scale} onChange={(e) => setScale(Number(e.target.value))} style={{ width: "100%", accentColor: "var(--accent)" }} />
        </div>
      </div>
      <div className="export-checks">
        <label className="check">
          <input type="checkbox" checked={selectionOnly} onChange={(e) => setSelectionOnly(e.target.checked)} />
          Current selection only ({selectedCount})
        </label>
        <label className="check">
          <input type="checkbox" checked={labels} onChange={(e) => setLabels(e.target.checked)} />
          Component labels
        </label>
        <label className="check">
          <input type="checkbox" checked={grid} onChange={(e) => setGrid(e.target.checked)} />
          Grid
        </label>
      </div>
      <div className="dim" style={{ fontSize: 11, lineHeight: 1.55, marginTop: 10 }}>
        Only the circuit is exported. Sidebars, toolbars, selection handles and the application chrome are
        excluded. SVG keeps vector geometry; PNG is rasterised in the browser at the chosen resolution.
      </div>
      {error && <div className="export-error">{error}</div>}
    </Modal>
  );
}
