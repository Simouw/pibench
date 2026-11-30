import { create } from "zustand";
import { api, ApiError } from "./api";
import type {
  BuildDiagnostic,
  ComponentManifest,
  DockTab,
  LibraryIndex,
  LogLine,
  Project,
  ProjectMeta,
  RightTab,
  RunStatus,
  Snapshot,
  Wire,
} from "./types";

const clone = <T,>(v: T): T => structuredClone(v);

function uid(prefix: string) {
  return `${prefix}_${Math.random().toString(36).slice(2, 8)}`;
}

function labelFor(man: ComponentManifest, project: Project): string {
  const counters: Record<string, string> = {
    resistor: "R",
    "led-5mm-red": "LED",
    "led-3mm-red": "LED",
    pushbutton: "SW",
    "toggle-switch": "SW",
    "dc-motor": "M",
    l293d: "U",
    "battery-4xaaa": "BT",
    "breadboard-full": "BB",
    rpi4b: "Pi",
  };
  const prefix = counters[man.id] ?? man.name.slice(0, 3).toUpperCase();
  let n = 1;
  const used = new Set(project.components.map((c) => c.label));
  while (used.has(`${prefix}${n}`)) n++;
  return `${prefix}${n}`;
}

interface Selection {
  components: string[];
  wires: string[];
}

export interface Toast {
  kind: "error" | "info" | "success";
  message: string;
}

interface Store {
  initialized: boolean;
  connected: boolean;
  libraryIndex: LibraryIndex | null;
  manifests: Record<string, ComponentManifest>;
  project: Project | null;
  snapshot: Snapshot | null;
  status: RunStatus;
  logs: LogLine[];
  logSeq: number;
  projects: ProjectMeta[];
  selection: Selection;
  zoom: number;
  pan: { x: number; y: number };
  dockTab: DockTab;
  rightTab: RightTab;
  dockHeight: number;
  sidebarOpen: boolean;
  history: Project[];
  future: Project[];
  buildDiagnostics: BuildDiagnostic[];
  toast: Toast | null;
  saving: boolean;
  lastBuild: number;

  boot: () => Promise<void>;
  connect: () => void;
  setProject: (p: Project, opts?: { history?: boolean; sync?: boolean }) => void;
  mutate: (fn: (p: Project) => void, opts?: { history?: boolean; sync?: boolean }) => void;
  pushHistory: (p: Project) => void;
  undo: () => void;
  redo: () => void;
  addComponent: (part: string, x: number, y: number) => void;
  deleteSelection: () => void;
  rotateSelection: () => void;
  moveComponents: (ids: string[], dx: number, dy: number) => void;
  setInstance: (id: string, patch: Partial<import("./types").Instance>) => void;
  addWire: (
    a: { component: string; terminal: string },
    b: { component: string; terminal: string },
    color?: string
  ) => void;
  setWireColor: (id: string, color: string) => void;
  select: (components?: string[], wires?: string[]) => void;
  clearSelection: () => void;
  setZoom: (z: number) => void;
  setPan: (x: number, y: number) => void;
  setDockTab: (t: DockTab) => void;
  setRightTab: (t: RightTab) => void;
  setDockHeight: (h: number) => void;
  toggleSidebar: () => void;
  setToast: (t: Toast | null) => void;
  clearLogs: () => void;
  run: () => Promise<void>;
  stop: () => Promise<void>;
  restart: () => Promise<void>;
  build: () => Promise<void>;
  saveAs: (name: string) => Promise<void>;
  refreshProjects: () => Promise<void>;
  openProject: (id: string) => Promise<void>;
  deleteProject: (id: string) => Promise<void>;
  newProject: () => Promise<void>;
  exportSource: () => void;
  exportReport: () => void;
  press: (component: string, down: boolean) => void;
  toggleSwitch: (component: string, position?: number) => void;
  setPot: (component: string, position: number) => void;
  setCode: (file: string, code: string) => void;
  addFile: (name: string) => void;
  removeFile: (name: string) => void;
  setActiveFile: (name: string) => void;
  addManifest: (m: ComponentManifest) => void;
}

let syncTimer: number | undefined;
let syncing = false;
let syncQueued: Project | null = null;

async function pushProject(p: Project) {
  if (syncing) {
    syncQueued = p;
    return;
  }
  syncing = true;
  try {
    await api.putProject(p);
  } catch (e) {
    useStore.getState().setToast({
      kind: "error",
      message: e instanceof ApiError ? `Save failed: ${e.message}` : String(e),
    });
  } finally {
    syncing = false;
    if (syncQueued) {
      const q = syncQueued;
      syncQueued = null;
      void pushProject(q);
    }
  }
}

function scheduleSync(p: Project) {
  if (syncTimer) window.clearTimeout(syncTimer);
  syncTimer = window.setTimeout(() => void pushProject(p), 140);
}

export const useStore = create<Store>((set, get) => ({
  initialized: false,
  connected: false,
  libraryIndex: null,
  manifests: {},
  project: null,
  snapshot: null,
  status: {
    phase: "idle",
    exit_code: null,
    signal: null,
    message: "Ready",
    build_ok: false,
    duration_ms: 0,
  },
  logs: [],
  logSeq: 1,
  projects: [],
  selection: { components: [], wires: [] },
  zoom: 2.4,
  pan: { x: 40, y: 40 },
  dockTab: "code",
  rightTab: "inspector",
  dockHeight: 310,
  sidebarOpen: true,
  history: [],
  future: [],
  buildDiagnostics: [],
  toast: null,
  saving: false,
  lastBuild: 0,

  boot: async () => {
    try {
      const [lib, project, state, status] = await Promise.all([
        api.library(),
        api.project(),
        api.state(),
        api.status(),
      ]);
      const manifests: Record<string, ComponentManifest> = {};
      for (const m of lib.manifests) manifests[m.id] = m;
      set({
        libraryIndex: lib.index,
        manifests,
        project,
        snapshot: state,
        status,
        zoom: project.ui?.zoom ?? 1.6,
        pan: { x: project.ui?.pan?.[0] ?? 24, y: project.ui?.pan?.[1] ?? 20 },
        dockHeight: project.ui?.editor_height ?? 310,
        sidebarOpen: !(project.ui?.sidebar_collapsed ?? false),
        initialized: true,
      });
      get().connect();
      void get().refreshProjects();
    } catch (e) {
      set({
        initialized: true,
        toast: { kind: "error", message: `Cannot reach the PiBench server: ${e}` },
      });
    }
  },

  connect: () => {
    let ws: WebSocket;
    let retry = 0;
    const open = () => {
      try {
        ws = new WebSocket(api.wsUrl());
      } catch {
        return;
      }
      ws.onopen = () => {
        retry = 0;
        set({ connected: true });
      };
      ws.onclose = () => {
        set({ connected: false });
        retry++;
        window.setTimeout(open, Math.min(5000, 300 * Math.pow(1.6, retry)));
      };
      ws.onerror = () => ws.close();
      ws.onmessage = (ev) => {
        let msg: any;
        try {
          msg = JSON.parse(ev.data);
        } catch {
          return;
        }
        if (msg.kind === "hello") {
          set({
            snapshot: msg.snapshot,
            status: msg.status,
            buildDiagnostics: msg.status?.build?.diagnostics ?? get().buildDiagnostics,
          });
          if (!get().initialized) {
            set({ project: msg.project, initialized: true });
          }
          return;
        }
        if (msg.kind === "snapshot") {
          set({ snapshot: msg });
          return;
        }
        if (msg.kind === "log") {
          const line: LogLine = {
            id: get().logSeq,
            stream: msg.stream,
            line: msg.line,
            ts_us: msg.ts_us,
          };
          const logs = get().logs.concat(line);
          set({ logs: logs.length > 4000 ? logs.slice(-3000) : logs, logSeq: get().logSeq + 1 });
          return;
        }
        if (msg.kind === "run_status") {
          set({ status: msg });
          if (msg.build?.diagnostics) set({ buildDiagnostics: msg.build.diagnostics });
          if (msg.phase === "failed" || msg.phase === "exited" || msg.phase === "stopped") {
            const text =
              msg.phase === "failed"
                ? `Build failed — ${msg.message}`
                : msg.phase === "stopped"
                  ? "Simulation stopped"
                  : msg.message;
            const stream = msg.phase === "failed" ? "error" : "system";
            const logs = get().logs.concat({
              id: get().logSeq,
              stream,
              line: text,
              ts_us: 0,
            });
            set({ logs, logSeq: get().logSeq + 1 });
          }
        }
      };
    };
    open();
  },

  setProject: (p, opts) => {
    const prev = get().project;
    if (opts?.history && prev) {
      const history = get().history.concat(clone(prev)).slice(-80);
      set({ history, future: [] });
    }
    set({ project: p });
    if (opts?.sync !== false) scheduleSync(p);
  },

  mutate: (fn, opts) => {
    const current = get().project;
    if (!current) return;
    const p = clone(current);
    fn(p);
    get().setProject(p, opts);
  },

  pushHistory: (p) => {
    const history = get().history.concat(clone(p)).slice(-80);
    set({ history, future: [] });
  },

  undo: () => {
    const { history, project, future } = get();
    if (!history.length || !project) return;
    const prev = history[history.length - 1];
    set({
      history: history.slice(0, -1),
      future: future.concat(clone(project)),
      project: prev,
    });
    scheduleSync(prev);
    set({ selection: { components: [], wires: [] } });
  },

  redo: () => {
    const { future, project, history } = get();
    if (!future.length || !project) return;
    const next = future[future.length - 1];
    set({
      future: future.slice(0, -1),
      history: history.concat(clone(project)),
      project: next,
    });
    scheduleSync(next);
    set({ selection: { components: [], wires: [] } });
  },

  addComponent: (part, x, y) => {
    const man = get().manifests[part];
    const project = get().project;
    if (!man || !project) return;
    const inst = {
      id: uid(part.replace(/[^a-z0-9]/gi, "").slice(0, 6) || "c"),
      part,
      x: x - man.width / 2,
      y: y - man.height / 2,
      rotation: 0,
      label: labelFor(man, project),
      props: {} as Record<string, number | string | boolean>,
    };
    if (part === "resistor") inst.props.ohms = 220;
    get().mutate(
      (p) => {
        p.components.push(inst);
        if (man.sim?.model === "board") {
          const model = man.sim.params?.model;
          if (typeof model === "string") p.board = { model };
        }
      },
      { history: true }
    );
    set({ selection: { components: [inst.id], wires: [] }, rightTab: "inspector" });
  },

  deleteSelection: () => {
    const { selection } = get();
    if (!selection.components.length && !selection.wires.length) return;
    get().mutate(
      (p) => {
        const comps = new Set(selection.components);
        p.components = p.components.filter((c) => !comps.has(c.id));
        p.wires = p.wires.filter(
          (w) =>
            !selection.wires.includes(w.id) &&
            !comps.has(w.a.component) &&
            !comps.has(w.b.component)
        );
      },
      { history: true }
    );
    set({ selection: { components: [], wires: [] } });
  },

  rotateSelection: () => {
    const { selection } = get();
    if (!selection.components.length) return;
    get().mutate(
      (p) => {
        for (const c of p.components) {
          if (selection.components.includes(c.id)) c.rotation = (c.rotation + 90) % 360;
        }
      },
      { history: true }
    );
  },

  moveComponents: (ids, dx, dy) => {
    get().mutate(
      (p) => {
        for (const c of p.components) {
          if (ids.includes(c.id)) {
            c.x += dx;
            c.y += dy;
          }
        }
      },
      { history: false }
    );
  },

  setInstance: (id, patch) => {
    get().mutate(
      (p) => {
        const c = p.components.find((x) => x.id === id);
        if (c) Object.assign(c, patch);
      },
      { history: true }
    );
  },

  addWire: (a, b, color) => {
    if (a.component === b.component && a.terminal === b.terminal) return;
    const project = get().project;
    if (!project) return;
    const exists = project.wires.some(
      (w) =>
        (w.a.component === a.component &&
          w.a.terminal === a.terminal &&
          w.b.component === b.component &&
          w.b.terminal === b.terminal) ||
        (w.b.component === a.component &&
          w.b.terminal === a.terminal &&
          w.a.component === b.component &&
          w.a.terminal === b.terminal)
    );
    if (exists) return;
    const wire: Wire = {
      id: uid("w"),
      a: { ...a },
      b: { ...b },
      color: color ?? "#3fb950",
      points: [],
    };
    get().mutate(
      (p) => {
        p.wires.push(wire);
      },
      { history: true }
    );
  },

  setWireColor: (id, color) => {
    get().mutate(
      (p) => {
        const w = p.wires.find((x) => x.id === id);
        if (w) w.color = color;
      },
      { history: true }
    );
  },

  select: (components = [], wires = []) => set({ selection: { components, wires } }),
  clearSelection: () => set({ selection: { components: [], wires: [] } }),
  setZoom: (z) => set({ zoom: Math.min(8, Math.max(0.35, z)) }),
  setPan: (x, y) => set({ pan: { x, y } }),
  setDockTab: (t) => set({ dockTab: t }),
  setRightTab: (t) => set({ rightTab: t }),
  setDockHeight: (h) => set({ dockHeight: Math.max(140, Math.min(window.innerHeight - 220, h)) }),
  toggleSidebar: () => set({ sidebarOpen: !get().sidebarOpen }),
  setToast: (t) => {
    set({ toast: t });
    if (t) window.setTimeout(() => set({ toast: null }), 4200);
  },
  clearLogs: () => set({ logs: [] }),

  run: async () => {
    try {
      await api.run();
      set({ dockTab: "console" });
    } catch (e) {
      get().setToast({ kind: "error", message: `Cannot start: ${e}` });
    }
  },

  stop: async () => {
    try {
      await api.stop();
    } catch (e) {
      get().setToast({ kind: "error", message: `Cannot stop: ${e}` });
    }
  },

  restart: async () => {
    try {
      await api.stop();
      await new Promise((r) => setTimeout(r, 320));
      await api.run();
      set({ dockTab: "console" });
    } catch (e) {
      get().setToast({ kind: "error", message: `Cannot restart: ${e}` });
    }
  },

  build: async () => {
    set({ dockTab: "console" });
    try {
      const r = await api.build();
      set({
        buildDiagnostics: r.build.diagnostics,
        lastBuild: Date.now(),
        status: {
          ...get().status,
          phase: r.ok ? get().status.phase : "failed",
          build_ok: r.ok,
          message: r.ok ? "Build succeeded" : "Build failed",
        },
      });
      if (!r.ok) set({ dockTab: "problems" });
      get().setToast({
        kind: r.ok ? "success" : "error",
        message: r.ok ? "Build succeeded" : "Build failed — see Problems",
      });
    } catch (e) {
      get().setToast({ kind: "error", message: `Build error: ${e}` });
    }
  },

  saveAs: async (name) => {
    const project = get().project;
    if (!project) return;
    set({ saving: true });
    try {
      const p = clone(project);
      p.meta.name = name;
      p.ui.zoom = get().zoom;
      p.ui.pan = [get().pan.x, get().pan.y];
      p.ui.editor_height = get().dockHeight;
      p.ui.sidebar_collapsed = !get().sidebarOpen;
      const r = await api.saveProject(name, undefined, p);
      set({ project: p, saving: false });
      void get().refreshProjects();
      get().setToast({ kind: "success", message: `Saved “${r.project.name}”` });
    } catch (e) {
      set({ saving: false });
      get().setToast({ kind: "error", message: `Save failed: ${e}` });
    }
  },

  refreshProjects: async () => {
    try {
      set({ projects: await api.listProjects() });
    } catch {
      /* offline */
    }
  },

  openProject: async (id) => {
    try {
      const p = await api.openProject(id);
      set({
        project: p,
        history: [],
        future: [],
        selection: { components: [], wires: [] },
        zoom: p.ui?.zoom ?? get().zoom,
        pan: { x: p.ui?.pan?.[0] ?? 24, y: p.ui?.pan?.[1] ?? 20 },
        dockHeight: p.ui?.editor_height ?? get().dockHeight,
        sidebarOpen: !(p.ui?.sidebar_collapsed ?? false),
        dockTab: "code",
      });
      get().setToast({ kind: "success", message: `Opened “${p.meta.name}”` });
    } catch (e) {
      get().setToast({ kind: "error", message: `Open failed: ${e}` });
    }
  },

  deleteProject: async (id) => {
    try {
      await api.deleteProject(id);
      void get().refreshProjects();
    } catch (e) {
      get().setToast({ kind: "error", message: `Delete failed: ${e}` });
    }
  },

  newProject: async () => {
    try {
      const created = await api.defaultProject();
      set({
        project: created,
        history: [],
        future: [],
        selection: { components: [], wires: [] },
        zoom: created.ui?.zoom ?? 1.6,
        pan: { x: created.ui?.pan?.[0] ?? 24, y: created.ui?.pan?.[1] ?? 20 },
        dockHeight: created.ui?.editor_height ?? 310,
        dockTab: "code",
      });
    } catch (e) {
      get().setToast({ kind: "error", message: `New project failed: ${e}` });
    }
  },

  exportSource: () => {
    const t = sessionStorage.getItem("pibench.token") ?? "";
    const a = document.createElement("a");
    a.href = `/api/export/source?token=${encodeURIComponent(t)}`;
    a.download = "pibench-source.zip";
    document.body.appendChild(a);
    a.click();
    a.remove();
  },

  exportReport: () => {
    const t = sessionStorage.getItem("pibench.token") ?? "";
    const a = document.createElement("a");
    a.href = `/api/export/report?token=${encodeURIComponent(t)}`;
    a.download = "pibench-report.zip";
    document.body.appendChild(a);
    a.click();
    a.remove();
  },

  press: (component, down) => {
    void api.interact(component, "press", down ? 1 : 0).catch(() => undefined);
  },

  toggleSwitch: (component, position) => {
    const current = get().snapshot?.components?.[component]?.position ?? 0;
    const next = position ?? (current === 0 ? 1 : 0);
    void api.interact(component, "switch", next).catch(() => undefined);
  },

  setPot: (component, position) => {
    void api.interact(component, "pot", position).catch(() => undefined);
  },

  setCode: (file, code) => {
    get().mutate(
      (p) => {
        p.source.files[file] = code;
      },
      { history: false }
    );
  },

  addFile: (name) => {
    if (!name.trim()) return;
    get().mutate(
      (p) => {
        if (!(name in p.source.files)) {
          p.source.files[name] = "";
          p.source.active = name;
        }
      },
      { history: true }
    );
  },

  removeFile: (name) => {
    get().mutate(
      (p) => {
        delete p.source.files[name];
        if (p.source.active === name) {
          p.source.active = Object.keys(p.source.files)[0] ?? "main.c";
        }
      },
      { history: true }
    );
  },

  setActiveFile: (name) => {
    get().mutate((p) => {
      p.source.active = name;
    });
  },

  addManifest: (m) => {
    set({ manifests: { ...get().manifests, [m.id]: m } });
    const idx = get().libraryIndex;
    if (idx) {
      set({
        libraryIndex: {
          ...idx,
          components: idx.components.concat({
            id: m.id,
            name: m.name,
            category: m.category,
            keywords: m.keywords,
            image: m.image,
            simulatable: !!m.sim,
            path: `${m.id}/component.json`,
          }),
        },
      });
    }
  },
}));
