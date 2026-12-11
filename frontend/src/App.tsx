import { useEffect, useState } from "react";
import { useStore } from "./store";
import { api } from "./api";
import { TopBar } from "./TopBar";
import { LibraryPanel } from "./LibraryPanel";
import { Canvas } from "./canvas/Canvas";
import { SchematicCanvas } from "./canvas/SchematicCanvas";
import { BlockEditor } from "./BlockEditor";
import { ExportDialog } from "./ExportDialog";
import { ExamplesDialog } from "./ExamplesDialog";
import { RobotCanvas } from "./canvas/RobotCanvas";
import { CityEditor } from "./CityEditor";
import { Dock } from "./Dock";
import { Inspector } from "./Inspector";
import { Icon, Modal, Toasts } from "./ui";

function SaveDialog({ onClose }: { onClose: () => void }) {
  const project = useStore((s) => s.project);
  const [name, setName] = useState(project?.meta.name || "My circuit");
  const saving = useStore((s) => s.saving);
  return (
    <Modal
      title="Save project"
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            className="btn primary"
            disabled={saving || !name.trim()}
            onClick={async () => {
              await useStore.getState().saveAs(name.trim());
              onClose();
            }}
          >
            {saving ? "Saving…" : "Save"}
          </button>
        </>
      }
    >
      <div className="field">
        <label>Project name</label>
        <input
          className="input"
          autoFocus
          value={name}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && name.trim()) {
              void useStore.getState().saveAs(name.trim()).then(onClose);
            }
          }}
        />
      </div>
      <div className="dim" style={{ fontSize: 11, marginTop: 10 }}>
        Saved locally in the PiBench data directory. Projects are plain JSON and work offline.
      </div>
    </Modal>
  );
}

function OpenDialog({ onClose }: { onClose: () => void }) {
  const projects = useStore((s) => s.projects);
  const [repoUrl, setRepoUrl] = useState("");
  const [branch, setBranch] = useState("");
  const [cloning, setCloning] = useState(false);
  const [cloneError, setCloneError] = useState<string | null>(null);
  useEffect(() => {
    void useStore.getState().refreshProjects();
  }, []);
  return (
    <Modal title="Open project" onClose={onClose} footer={<button className="btn" onClick={onClose}>Close</button>}>
      <div className="insp-section" style={{ marginBottom: 10 }}>
        <div className="section-title" style={{ marginBottom: 6 }}>Clone the team repository</div>
        <div className="row">
          <input className="input" placeholder="https://gitlab.insa-rouen.fr/clebail/gr8pirobot.git"
            value={repoUrl} onChange={(e) => setRepoUrl(e.target.value)} style={{ flex: 1 }} />
          <input className="input" placeholder="branch (optional)" value={branch}
            onChange={(e) => setBranch(e.target.value)} style={{ width: 120 }} />
          <button className="btn sm" disabled={cloning || !repoUrl.trim()} onClick={async () => {
            setCloning(true); setCloneError(null);
            try {
              const res = await api.importRepo(repoUrl.trim(), branch.trim(), "");
              useStore.getState().setProject(res.project);
              useStore.getState().setToast({ kind: "success", message: `Imported ${res.meta.name}` });
              await useStore.getState().refreshProjects();
            } catch (e) {
              setCloneError(String(e));
            } finally { setCloning(false); }
          }}>{cloning ? "Cloning…" : "Clone"}</button>
        </div>
        <div className="dim" style={{ fontSize: 10.5, marginTop: 5 }}>
          Read-only local clone; no token is stored. Only GitLab HTTPS URLs are accepted.
        </div>
        {cloneError && <div className="robot-errors">{cloneError}</div>}
      </div>
      <div className="modal-list">
        {projects.length === 0 && <div className="insp-empty">No saved projects yet.</div>}
        {projects.map((p) => (
          <div
            key={p.id}
            className="modal-item"
            onClick={async () => {
              await useStore.getState().openProject(p.id);
              onClose();
            }}
          >
            <div>
              <div className="modal-item-name">{p.name}</div>
              <div className="modal-item-sub">
                {p.id} · {p.components} components · {(p.bytes / 1024).toFixed(1)} kB
              </div>
            </div>
            <button
              className="btn ghost icon sm"
              title="Delete project"
              onClick={(e) => {
                e.stopPropagation();
                if (confirm(`Delete “${p.name}”?`)) void useStore.getState().deleteProject(p.id);
              }}
            >
              <Icon name="trash" size={13} />
            </button>
          </div>
        ))}
      </div>
    </Modal>
  );
}

function ImportDialog({ onClose }: { onClose: () => void }) {
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [fileName, setFileName] = useState("");
  return (
    <Modal
      title="Import a Fritzing part"
      onClose={onClose}
      footer={<button className="btn" onClick={onClose}>Close</button>}
    >
      <div className="muted" style={{ fontSize: 11.5, lineHeight: 1.6 }}>
        Select a <b>.fzp</b>, <b>.fzpz</b> or <b>.svg</b> file. The importer extracts the artwork,
        connectors, positions and internal buses. Parts without a simulation model are imported as
        visual-only and clearly marked.
      </div>
      <div className="field" style={{ marginTop: 12 }}>
        <label>Part file</label>
        <input
          type="file"
          accept=".fzp,.fzpz,.svg"
          className="input"
          style={{ paddingTop: 4, height: 30 }}
          onChange={async (e) => {
            const f = e.target.files?.[0];
            if (!f) return;
            setBusy(true);
            setFileName(f.name);
            try {
              const bytes = await f.arrayBuffer();
              const res = await api.importPart(f.name, bytes);
              useStore.getState().addManifest(res.manifest);
              setNote(
                `Imported “${res.manifest.name}” with ${res.manifest.terminals.length} terminals. ${
                  res.note || (res.manifest.sim ? "It is simulatable." : "")
                }`
              );
            } catch (err) {
              setNote(`Import failed: ${err}`);
            } finally {
              setBusy(false);
            }
          }}
        />
      </div>
      {busy && <div className="dim">Importing {fileName}…</div>}
      {note && (
        <div className="insp-section" style={{ marginTop: 10, borderTop: "1px solid var(--border)" }}>
          {note}
        </div>
      )}
      <div className="dim" style={{ fontSize: 10.5, marginTop: 12, lineHeight: 1.5 }}>
        Bundled parts come from the Fritzing parts library (CC BY-SA 3.0). Imported artwork keeps its
        original licence; see THIRD_PARTY.md.
      </div>
    </Modal>
  );
}

export default function App() {
  const initialized = useStore((s) => s.initialized);
  const connected = useStore((s) => s.connected);
  const project = useStore((s) => s.project);
  const view = useStore((s) => s.view);
  const blockEditorId = useStore((s) => s.blockEditorId);
  const [modal, setModal] = useState<null | "save" | "open" | "import" | "export" | "examples" | "city">(null);

  useEffect(() => {
    void useStore.getState().boot();
  }, []);

  useEffect(() => {
    if (project) document.title = `${project.meta.name || "Untitled"} — PiBench`;
  }, [project?.meta.name]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement | null;
      const typing = !!el?.closest(
        'input, textarea, select, [contenteditable="true"], .monaco-editor'
      );
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === "s") {
        e.preventDefault();
        setModal("save");
        return;
      }
      if (mod && e.key === "Enter") {
        e.preventDefault();
        void useStore.getState().run();
        return;
      }
      if (mod && e.key.toLowerCase() === "c" && !typing) {
        e.preventDefault();
        useStore.getState().copySelection();
        return;
      }
      if (mod && e.key.toLowerCase() === "v" && !typing) {
        e.preventDefault();
        useStore.getState().pasteSelection();
        return;
      }
      if (mod && e.key.toLowerCase() === "z" && !typing) {
        e.preventDefault();
        if (e.shiftKey) useStore.getState().redo();
        else useStore.getState().undo();
        return;
      }
      if (mod && e.key.toLowerCase() === "y" && !typing) {
        e.preventDefault();
        useStore.getState().redo();
        return;
      }
      if (typing) return;
      if (e.key === "Delete" || e.key === "Backspace") {
        e.preventDefault();
        useStore.getState().deleteSelection();
      } else if (e.key.toLowerCase() === "r") {
        e.preventDefault();
        if (useStore.getState().view === "schematic") useStore.getState().rotateSchematic(useStore.getState().selection.components);
        else useStore.getState().rotateSelection();
      } else if (e.key === "Escape") {
        useStore.getState().clearSelection();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  if (!initialized) {
    return (
      <div style={{ display: "grid", placeItems: "center", height: "100%" }}>
        <div style={{ textAlign: "center", color: "var(--muted)" }}>
          <div style={{ fontSize: 15, letterSpacing: "0.16em", fontWeight: 700, color: "var(--text)" }}>
            PIBENCH
          </div>
          <div style={{ marginTop: 8 }}>Starting the local laboratory…</div>
        </div>
      </div>
    );
  }

  return (
    <div className="app">
      <TopBar
        onSave={() => setModal("save")}
        onOpen={() => setModal("open")}
        onNew={() => void useStore.getState().newProject()}
        onImport={() => setModal("import")}
        onExport={() => setModal("export")}
        onExamples={() => setModal("examples")}
      />
      {!connected && (
        <div
          style={{
            background: "#2a2113",
            color: "#f0c98a",
            borderBottom: "1px solid #5b3d1e",
            padding: "4px 12px",
            fontSize: 11,
          }}
        >
          The local simulation service is not connected. Retrying… check that the PiBench server is
          running.
        </div>
      )}
      <div className="main">
        <LibraryPanel />
        <div className="center">
          {view === "schematic" ? (
            <SchematicCanvas />
          ) : view === "robot" ? (
            <RobotCanvas onEditCity={() => setModal("city")} />
          ) : (
            <Canvas />
          )}
          <Dock />
        </div>
        <Inspector />
      </div>
      <Toasts />
      {modal === "save" && <SaveDialog onClose={() => setModal(null)} />}
      {modal === "open" && <OpenDialog onClose={() => setModal(null)} />}
      {modal === "import" && <ImportDialog onClose={() => setModal(null)} />}
      {modal === "export" && <ExportDialog onClose={() => setModal(null)} />}
      {modal === "examples" && <ExamplesDialog onClose={() => setModal(null)} />}
      {modal === "city" && <CityEditor onClose={() => setModal(null)} />}
      {blockEditorId && <BlockEditor blockId={blockEditorId} onClose={() => useStore.getState().closeBlockEditor()} />}
    </div>
  );
}
