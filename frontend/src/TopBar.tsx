import type { RunStatus } from "./types";
import { useStore } from "./store";
import { Icon, Spinner } from "./ui";

function phaseView(st: RunStatus): { text: string; cls: string; busy?: boolean } {
  switch (st.phase) {
    case "compiling":
      return { text: "Compiling", cls: "busy", busy: true };
    case "starting":
      return { text: "Starting", cls: "busy", busy: true };
    case "running":
      return { text: "Running", cls: "live" };
    case "exited":
      return {
        text: st.exit_code === 0 ? "Exited · code 0" : `Exited · code ${st.exit_code ?? "?"}`,
        cls: st.exit_code === 0 ? "stopped" : "err",
      };
    case "failed":
      return { text: "Build failed", cls: "err" };
    case "stopped":
      return { text: "Stopped", cls: "stopped" };
    default:
      return { text: "Ready", cls: "stopped" };
  }
}

export function TopBar({
  onSave,
  onOpen,
  onNew,
  onImport,
  onExport,
  onExamples,
}: {
  onSave: () => void;
  onOpen: () => void;
  onNew: () => void;
  onImport: () => void;
  onExport: () => void;
  onExamples: () => void;
}) {
  const project = useStore((s) => s.project);
  const status = useStore((s) => s.status);
  const connected = useStore((s) => s.connected);
  const history = useStore((s) => s.history);
  const future = useStore((s) => s.future);
  const sidebarOpen = useStore((s) => s.sidebarOpen);
  const running = status.phase === "running" || status.phase === "compiling" || status.phase === "starting";
  const selection = useStore((s) => s.selection);
  const view = useStore((s) => s.view);
  const setView = useStore((s) => s.setView);
  const pv = phaseView(status);

  return (
    <header className="topbar">
      <div className="brand">
        <span className="brand-name">PIBENCH</span>
        <span className="brand-sub">virtual electronics lab</span>
      </div>
      <div className="topbar-sep" />
      <div className="view-switch" role="tablist" aria-label="Circuit representation">
        <button className={`view-tab${view === "breadboard" ? " active" : ""}`} onClick={() => setView("breadboard")} role="tab" aria-selected={view === "breadboard"}>
          Breadboard
        </button>
        <button className={`view-tab${view === "schematic" ? " active" : ""}`} onClick={() => setView("schematic")} role="tab" aria-selected={view === "schematic"}>
          Schematic
        </button>
        {project?.robot && (
          <button className={`view-tab${view === "robot" ? " active" : ""}`} onClick={() => setView("robot")} role="tab" aria-selected={view === "robot"}>
            Robot
          </button>
        )}
      </div>
      <button
        className="btn ghost icon"
        title={sidebarOpen ? "Hide component library" : "Show component library"}
        onClick={() => useStore.getState().toggleSidebar()}
      >
        <Icon name="panel" size={15} />
      </button>
      <input
        className="project-name"
        value={project?.meta.name ?? ""}
        spellCheck={false}
        onChange={(e) =>
          useStore.getState().mutate((p) => {
            p.meta.name = e.target.value;
          }, { history: false })
        }
        aria-label="Project name"
      />
      <div className="topbar-sep" />
      <button className="btn ghost icon" title="Undo (Ctrl+Z)" disabled={!history.length} onClick={() => useStore.getState().undo()}>
        <Icon name="undo" />
      </button>
      <button className="btn ghost icon" title="Redo (Ctrl+Y)" disabled={!future.length} onClick={() => useStore.getState().redo()}>
        <Icon name="redo" />
      </button>
      {selection.components.length > 0 && (
        <button
          className="btn ghost"
          title="Encapsulate the selected components into a reusable block"
          onClick={() => {
            const name = window.prompt("Block name", "Circuit block");
            if (name) useStore.getState().encapsulateSelection(name);
          }}
        >
          <Icon name="layers" size={14} /> Block
        </button>
      )}
      <div className="topbar-spacer" />
      <span className="status-pill" title={status.message}>
        {pv.busy ? <Spinner /> : <span className={`dot ${pv.cls}`} />}
        {pv.text}
        {!connected && <span style={{ color: "var(--amber)" }}>· offline</span>}
      </span>
      <div className="topbar-sep" />
      <button className="btn" title="Build only (compiler diagnostics)" onClick={() => useStore.getState().build()} disabled={running}>
        <Icon name="build" size={14} /> Build
      </button>
      {running ? (
        <>
        <button className="btn" onClick={() => useStore.getState().restart()} title="Stop, rebuild and run again">
          <Icon name="redo" size={13} /> Restart
        </button>
        <button className="btn danger" onClick={() => useStore.getState().stop()} title="Stop the program (kills its process group)">
          <Icon name="stop" size={13} /> Stop
        </button>
        </>
      ) : (
        <button className="btn primary" onClick={() => useStore.getState().run()} title="Compile and run (Ctrl+Enter)">
          <Icon name="play" size={13} /> Run
        </button>
      )}
      <div className="topbar-sep" />
      <button className="btn ghost icon" title="New project" onClick={onNew}>
        <Icon name="plus" size={15} />
      </button>
      <button className="btn ghost icon" title="Open a built-in example" aria-label="Examples" onClick={onExamples}>
        <Icon name="layers" size={15} />
      </button>
      <button className="btn ghost icon" title="Open project" onClick={onOpen}>
        <Icon name="folder" size={15} />
      </button>
      <button className="btn ghost icon" title="Save project (Ctrl+S)" onClick={onSave}>
        <Icon name="save" size={15} />
      </button>
      <button className="btn ghost icon" title="Export circuit as PNG or SVG" onClick={onExport}>
        <Icon name="image" size={15} />
      </button>
      <button className="btn ghost icon" title="Export C sources for a physical Raspberry Pi" onClick={() => useStore.getState().exportSource()}>
        <Icon name="download" size={15} />
      </button>
      <button className="btn ghost icon" title="Import Fritzing part (.fzp, .fzpz or .svg)" onClick={onImport}>
        <Icon name="upload" size={15} />
      </button>
    </header>
  );
}
