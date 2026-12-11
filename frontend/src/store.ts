import { create } from "zustand";
import { api, ApiError } from "./api";
import type {
  BlockDef,
  BlockPort,
  BuildDiagnostic,
  ComponentManifest,
  DockTab,
  EditorView,
  LibraryIndex,
  LogLine,
  Project,
  ProjectMeta,
  RightTab,
  RunStatus,
  SchematicLayout,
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
  projectEpoch: number;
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
  view: EditorView;
  schZoom: number;
  schPan: { x: number; y: number };
  clipboard: { components: import("./types").Instance[]; wires: Wire[] } | null;
  blockEditorId: string | null;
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
  setView: (v: EditorView) => void;
  setSchZoom: (z: number) => void;
  setSchPan: (x: number, y: number) => void;
  moveSchematic: (ids: string[], dx: number, dy: number) => void;
  rotateSchematic: (ids: string[]) => void;
  setSchematicPlacement: (id: string, patch: { x?: number; y?: number; rotation?: number }) => void;
  setSchematicRoute: (wireId: string, points: [number, number][]) => void;
  previewSchematicRoute: (wireId: string, points: [number, number][]) => void;
  setNetLabel: (key: string, label: string) => void;
  ensureSchematicLayout: (p?: Project) => void;
  copySelection: () => void;
  pasteSelection: (x?: number, y?: number) => void;
  openBlockEditor: (id: string) => void;
  closeBlockEditor: () => void;
  saveBlockDef: (def: BlockDef) => void;
  duplicateBlockDef: (id: string) => void;
  deleteBlockDef: (id: string) => void;
  exportBlockDef: (id: string) => void;
  addBlockDef: (def: BlockDef) => void;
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
  loadSmartRobotPreset: () => Promise<void>;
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
  encapsulateSelection: (name: string) => void;
  detachBlock: (instanceId: string) => void;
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

export function blockManifest(def: BlockDef): ComponentManifest {
  const n = Math.max(1, def.terminals.length);
  return {
    id: `block:${def.id}`,
    name: def.name || def.id,
    category: "Blocks",
    keywords: ["block", "reusable", "hierarchical"],
    description: def.description || "Reusable circuit block",
    image: "",
    width: def.width,
    height: def.height,
    body: [def.width / 2, def.height / 2],
    terminals: def.terminals.map((p, i) => ({
      id: p.id,
      label: p.label || p.id,
      name: p.label || p.id,
      x: 4,
      y: 18 + (i * (def.height - 36)) / Math.max(1, n - 1),
      kind: "pin" as const,
    })),
    buses: [],
    sim: { model: "block", params: { block: def.id } },
    properties: { block: def.id },
    pin_types: Object.fromEntries(
      def.terminals.map((p) => [p.id, def.pin_directions?.[p.id] ?? "bidirectional"])
    ),
    schematic: { shape: "block", width: def.width / 2, height: def.height / 2, label: def.name },
  };
}

function slug(s: string): string {
  return (
    s
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "") || "block"
  );
}

/** A deterministic, readable first-pass schematic layout. */
export function autoLayoutProject(
  project: Project,
  manifests: Record<string, ComponentManifest>
): SchematicLayout {
  const layout: SchematicLayout = {
    components: {},
    wires: {},
    zoom: 1.2,
    pan: [40, 40],
    net_labels: {},
  };
  const board = project.components.find((c) => manifests[c.part]?.sim?.model === "board");
  const adj: Record<string, Set<string>> = {};
  for (const c of project.components) adj[c.id] = new Set();
  for (const w of project.wires) {
    if (adj[w.a.component] && adj[w.b.component] && w.a.component !== w.b.component) {
      adj[w.a.component].add(w.b.component);
      adj[w.b.component].add(w.a.component);
    }
  }
  const layer: Record<string, number> = {};
  const queue: string[] = [];
  if (board) {
    layer[board.id] = 0;
    queue.push(board.id);
  }
  while (queue.length) {
    const id = queue.shift()!;
    for (const n of adj[id] ?? []) {
      if (layer[n] === undefined) {
        layer[n] = (layer[id] ?? 0) + 1;
        queue.push(n);
      }
    }
  }
  for (const c of project.components) if (layer[c.id] === undefined) layer[c.id] = 1;
  const byLayer: Record<number, string[]> = {};
  for (const c of project.components) (byLayer[layer[c.id]] ??= []).push(c.id);
  for (const [ls, ids] of Object.entries(byLayer)) {
    const l = Number(ls);
    ids.sort();
    const step = 130;
    ids.forEach((id, i) => {
      const inst = project.components.find((c) => c.id === id)!;
      const model = manifests[inst.part]?.sim?.model ?? "";
      let x = 80 + l * 220;
      let y = (i - (ids.length - 1) / 2) * step;
      if (model === "ground") { x = 60 + l * 220; y = 210; }
      if (model === "vcc" || model === "dc_supply") { x = 60 + l * 220; y = -210; }
      layout.components[id] = { x, y, rotation: 0 };
    });
  }
  return layout;
}

function withBlockManifests(
  project: Project,
  manifests: Record<string, ComponentManifest>
): Record<string, ComponentManifest> {
  const out = { ...manifests };
  for (const b of project.blocks ?? []) out[`block:${b.id}`] = blockManifest(b);
  return out;
}

export const useStore = create<Store>((set, get) => ({
  initialized: false,
  connected: false,
  projectEpoch: 0,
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
  view: "breadboard",
  schZoom: 1.2,
  schPan: { x: 40, y: 40 },
  clipboard: null,
  blockEditorId: null,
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
      Object.assign(manifests, withBlockManifests(project, manifests));
      set({
        libraryIndex: lib.index,
        manifests,
        project,
        snapshot: state,
        status,
        zoom: project.ui?.zoom ?? 1.6,
        pan: { x: project.ui?.pan?.[0] ?? 24, y: project.ui?.pan?.[1] ?? 20 },
        schZoom: project.schematic?.zoom ?? 1.2,
        schPan: { x: project.schematic?.pan?.[0] ?? 40, y: project.schematic?.pan?.[1] ?? 40 },
        dockHeight: project.ui?.editor_height ?? 310,
        sidebarOpen: !(project.ui?.sidebar_collapsed ?? false),
        initialized: true,
        view: project.robot ? "robot" : get().view,
        projectEpoch: get().projectEpoch + 1,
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
    const manifests = withBlockManifests(p, get().manifests);
    set({ project: p, manifests });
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
      manifests: withBlockManifests(prev, get().manifests),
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
      manifests: withBlockManifests(next, get().manifests),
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
        if (get().view === "schematic") {
          p.schematic ??= { components: {}, wires: {}, zoom: 1.2, pan: [40, 40], net_labels: {} };
          p.schematic.components ??= {};
          p.schematic.components[inst.id] = { x, y, rotation: 0 };
        }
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
        if (p.schematic?.components) {
          for (const id of comps) delete p.schematic.components[id];
        }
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
  setView: (v) => {
    if (v === "schematic") get().ensureSchematicLayout();
    set({ view: v, selection: { components: [], wires: [] } });
  },
  setSchZoom: (z) => set({ schZoom: Math.min(8, Math.max(0.2, z)) }),
  setSchPan: (x, y) => set({ schPan: { x, y } }),

  ensureSchematicLayout: (p) => {
    const project = p ?? get().project;
    if (!project) return;
    const manifests = get().manifests;
    const layout: SchematicLayout = project.schematic ?? {
      components: {},
      wires: {},
      zoom: 1.2,
      pan: [40, 40],
      net_labels: {},
    };
    layout.components ??= {};
    layout.wires ??= {};
    layout.net_labels ??= {};
    const missing = project.components.filter((c) => !layout.components[c.id]);
    if (!missing.length) {
      if (!project.schematic) get().mutate((pp) => { pp.schematic = layout; }, { history: false });
      return;
    }
    const board = project.components.find((c) => manifests[c.part]?.sim?.model === "board");
    // Breadth-first layering from the board gives a readable left-to-right
    // signal flow instead of a random pile of symbols.
    const adj: Record<string, Set<string>> = {};
    for (const c of project.components) adj[c.id] = new Set();
    for (const w of project.wires) {
      if (adj[w.a.component] && adj[w.b.component] && w.a.component !== w.b.component) {
        adj[w.a.component].add(w.b.component);
        adj[w.b.component].add(w.a.component);
      }
    }
    const layer: Record<string, number> = {};
    const queue: string[] = [];
    if (board) {
      layer[board.id] = 0;
      queue.push(board.id);
    }
    while (queue.length) {
      const id = queue.shift()!;
      for (const n of adj[id] ?? []) {
        if (layer[n] === undefined) {
          layer[n] = (layer[id] ?? 0) + 1;
          queue.push(n);
        }
      }
    }
    for (const c of project.components) {
      if (layer[c.id] === undefined) layer[c.id] = 1;
    }
    const byLayer: Record<number, string[]> = {};
    for (const c of project.components) (byLayer[layer[c.id]] ??= []).push(c.id);
    for (const [ls, ids] of Object.entries(byLayer)) {
      const l = Number(ls);
      ids.sort();
      const step = 130;
      ids.forEach((id, i) => {
        if (layout.components[id]) return;
        const inst = project.components.find((c) => c.id === id)!;
        const model = manifests[inst.part]?.sim?.model ?? "";
        let x = 80 + l * 220;
        let y = (i - (ids.length - 1) / 2) * step;
        if (model === "ground") { x = 60 + l * 220; y = 210; }
        if (model === "vcc" || model === "dc_supply") { x = 60 + l * 220; y = -210; }
        layout.components[id] = { x, y, rotation: 0 };
      });
    }
    layout.zoom = layout.zoom || 1.2;
    layout.pan = layout.pan ?? [40, 40];
    project.schematic = layout;
    get().mutate(
      (pp) => {
        pp.schematic = layout;
      },
      { history: false }
    );
    set({ schZoom: layout.zoom, schPan: { x: layout.pan[0], y: layout.pan[1] } });
  },

  moveSchematic: (ids, dx, dy) => {
    get().mutate(
      (p) => {
        p.schematic ??= { components: {}, wires: {}, zoom: 1.2, pan: [40, 40], net_labels: {} };
        p.schematic.components ??= {};
        for (const id of ids) {
          const placement = p.schematic.components[id];
          if (placement) {
            placement.x += dx;
            placement.y += dy;
          }
        }
      },
      { history: false }
    );
  },

  setSchematicPlacement: (id, patch) => {
    get().mutate(
      (p) => {
        p.schematic ??= { components: {}, wires: {}, zoom: 1.2, pan: [40, 40], net_labels: {} };
        p.schematic.components ??= {};
        const pl = p.schematic.components[id];
        if (pl) Object.assign(pl, patch);
      },
      { history: true }
    );
  },

  rotateSchematic: (ids) => {
    get().mutate(
      (p) => {
        p.schematic ??= { components: {}, wires: {}, zoom: 1.2, pan: [40, 40], net_labels: {} };
        p.schematic.components ??= {};
        for (const id of ids) {
          const placement = p.schematic.components[id];
          if (placement) placement.rotation = (placement.rotation + 90) % 360;
        }
      },
      { history: true }
    );
  },

  setSchematicRoute: (wireId, points) => {
    get().mutate(
      (p) => {
        p.schematic ??= { components: {}, wires: {}, zoom: 1.2, pan: [40, 40], net_labels: {} };
        p.schematic.wires ??= {};
        p.schematic.wires[wireId] = points;
      },
      { history: true }
    );
  },

  previewSchematicRoute: (wireId, points) => {
    get().mutate(
      (p) => {
        p.schematic ??= { components: {}, wires: {}, zoom: 1.2, pan: [40, 40], net_labels: {} };
        p.schematic.wires ??= {};
        p.schematic.wires[wireId] = points;
      },
      { history: false }
    );
  },

  setNetLabel: (key, label) => {
    get().mutate(
      (p) => {
        p.schematic ??= { components: {}, wires: {}, zoom: 1.2, pan: [40, 40], net_labels: {} };
        p.schematic.net_labels ??= {};
        if (label.trim()) p.schematic.net_labels[key] = label.trim();
        else delete p.schematic.net_labels[key];
      },
      { history: true }
    );
  },

  copySelection: () => {
    const { project, selection } = get();
    if (!project) return;
    const ids = new Set(selection.components);
    const components = project.components.filter((c) => ids.has(c.id));
    const wires = project.wires.filter((w) => ids.has(w.a.component) && ids.has(w.b.component));
    set({ clipboard: { components, wires } });
    get().setToast({
      kind: "info",
      message: `Copied ${components.length} component${components.length === 1 ? "" : "s"}`,
    });
  },

  pasteSelection: (x, y) => {
    const { clipboard, project } = get();
    if (!clipboard || !clipboard.components.length || !project) return;
    const map = new Map<string, string>();
    const comps = clipboard.components.map((c) => {
      const nid = uid(c.part.replace(/[^a-z0-9]/gi, "").slice(0, 6) || "c");
      map.set(c.id, nid);
      return { ...c, id: nid, props: { ...c.props } };
    });
    const wires = clipboard.wires.map((w) => ({
      ...w,
      id: uid("w"),
      a: { ...w.a, component: map.get(w.a.component) ?? w.a.component },
      b: { ...w.b, component: map.get(w.b.component) ?? w.b.component },
    }));
    let dx = 30;
    let dy = 30;
    if (x !== undefined && y !== undefined) {
      const xs = comps.map((c) => c.x);
      const ys = comps.map((c) => c.y);
      dx = x - Math.min(...xs);
      dy = y - Math.min(...ys);
    }
    get().mutate(
      (p) => {
        p.components.push(...comps.map((c) => ({ ...c, x: c.x + dx, y: c.y + dy })));
        p.wires.push(...wires);
        p.schematic ??= { components: {}, wires: {}, zoom: 1.2, pan: [40, 40], net_labels: {} };
        p.schematic.components ??= {};
        for (const c of comps) {
          const old = clipboard.components.find((o) => map.get(o.id) === c.id);
          const placement = old ? p.schematic.components[old.id] : undefined;
          p.schematic.components[c.id] = placement
            ? { ...placement, x: placement.x + dx, y: placement.y + dy }
            : { x: c.x + dx, y: c.y + dy, rotation: 0 };
        }
      },
      { history: true }
    );
    set({ selection: { components: comps.map((c) => c.id), wires: [] } });
  },

  openBlockEditor: (id) => {
    const project = get().project;
    if (!project) return;
    const def = project.blocks.find((b) => b.id === id);
    if (!def) return;
    set({ blockEditorId: id });
    // Give the block a readable starting layout if it has never been opened.
    if (!def.schematic || !Object.keys(def.schematic.components ?? {}).length) {
      const pseudo = {
        ...project,
        components: def.components,
        wires: def.wires,
      } as Project;
      const before = get().project;
      const layout = autoLayoutProject(pseudo, get().manifests);
      if (before) {
        get().mutate(
          (p) => {
            const target = p.blocks.find((b) => b.id === id);
            if (target) target.schematic = layout;
          },
          { history: false }
        );
      }
    }
  },

  closeBlockEditor: () => set({ blockEditorId: null }),

  saveBlockDef: (def) => {
    get().mutate(
      (p) => {
        const i = p.blocks.findIndex((b) => b.id === def.id);
        if (i >= 0) p.blocks[i] = def;
        else p.blocks.push(def);
      },
      { history: true }
    );
    const project = get().project;
    if (project) set({ manifests: withBlockManifests(project, get().manifests) });
    get().setToast({ kind: "success", message: `Saved block “${def.name}”` });
  },

  duplicateBlockDef: (id) => {
    const project = get().project;
    const def = project?.blocks.find((b) => b.id === id);
    if (!project || !def) return;
    const nid = uid("block");
    const copy: BlockDef = {
      ...structuredClone(def),
      id: nid,
      name: `${def.name} copy`,
      terminals: def.terminals.map((t) => ({ ...t })),
    };
    get().mutate(
      (p) => {
        p.blocks.push(copy);
      },
      { history: true }
    );
    set({ blockEditorId: nid });
    get().setToast({ kind: "success", message: `Duplicated block as “${copy.name}”` });
  },

  deleteBlockDef: (id) => {
    const project = get().project;
    const def = project?.blocks.find((b) => b.id === id);
    if (!project || !def) return;
    const part = `block:${id}`;
    const usedInMain = project.components.some((c) => c.part === part);
    const usedInBlock = project.blocks.some(
      (b) => b.id !== id && b.components.some((c) => c.part === part)
    );
    if (usedInMain || usedInBlock) {
      get().setToast({
        kind: "error",
        message: `“${def.name}” is still instantiated. Delete those instances first.`,
      });
      return;
    }
    get().mutate(
      (p) => {
        p.blocks = p.blocks.filter((b) => b.id !== id);
      },
      { history: true }
    );
    set({ blockEditorId: null });
    get().setToast({ kind: "info", message: `Deleted block “${def.name}”` });
  },

  exportBlockDef: (id) => {
    const project = get().project;
    const def = project?.blocks.find((b) => b.id === id);
    if (!project || !def) return;
    const deps: BlockDef[] = [];
    const visit = (d: BlockDef) => {
      for (const c of d.components) {
        const bid = c.part.startsWith("block:") ? c.part.slice(6) : "";
        if (!bid) continue;
        const dep = project.blocks.find((b) => b.id === bid);
        if (dep && !deps.some((x) => x.id === dep.id)) {
          deps.push(structuredClone(dep));
          visit(dep);
        }
      }
    };
    visit(def);
    const payload = {
      format: "pibench-block",
      version: 1,
      block: def,
      dependencies: deps,
    };
    const blob = new Blob([JSON.stringify(payload, null, 2)], { type: "application/json" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `${slug(def.name)}.pibench-block.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  },

  addBlockDef: (def) => {
    get().mutate(
      (p) => {
        p.blocks.push(def);
      },
      { history: true }
    );
    const project = get().project;
    if (project) set({ manifests: withBlockManifests(project, get().manifests) });
  },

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
      if (p.schematic) {
        p.schematic.zoom = get().schZoom;
        p.schematic.pan = [get().schPan.x, get().schPan.y];
      }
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
        manifests: withBlockManifests(p, get().manifests),
        history: [],
        future: [],
        selection: { components: [], wires: [] },
        view: p.robot ? "robot" : "breadboard",
        zoom: p.ui?.zoom ?? get().zoom,
        pan: { x: p.ui?.pan?.[0] ?? 24, y: p.ui?.pan?.[1] ?? 20 },
        schZoom: p.schematic?.zoom ?? 1.2,
        schPan: { x: p.schematic?.pan?.[0] ?? 40, y: p.schematic?.pan?.[1] ?? 40 },
        dockHeight: p.ui?.editor_height ?? get().dockHeight,
        sidebarOpen: !(p.ui?.sidebar_collapsed ?? false),
        dockTab: "code",
        projectEpoch: get().projectEpoch + 1,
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
        manifests: withBlockManifests(created, get().manifests),
        history: [],
        future: [],
        selection: { components: [], wires: [] },
        zoom: created.ui?.zoom ?? 1.6,
        pan: { x: created.ui?.pan?.[0] ?? 24, y: created.ui?.pan?.[1] ?? 20 },
        schZoom: created.schematic?.zoom ?? 1.2,
        schPan: { x: created.schematic?.pan?.[0] ?? 40, y: created.schematic?.pan?.[1] ?? 40 },
        dockHeight: created.ui?.editor_height ?? 310,
        dockTab: "code",
        projectEpoch: get().projectEpoch + 1,
      });
    } catch (e) {
      get().setToast({ kind: "error", message: `New project failed: ${e}` });
    }
  },

  loadSmartRobotPreset: async () => {
    try {
      const p = await api.smartRobotPreset();
      const manifests = withBlockManifests(p, get().manifests);
      set({
        project: p,
        manifests,
        projectEpoch: get().projectEpoch + 1,
        view: "robot",
        selection: { components: [], wires: [] },
      });
      set({ toast: { kind: "success", message: "Smart Robot preset loaded" } });
    } catch (e) {
      set({ toast: { kind: "error", message: `Cannot load preset: ${e}` } });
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

  encapsulateSelection: (name) => {
    const { project, selection } = get();
    if (!project) return;
    const inside = new Set(selection.components);
    if (!inside.size) {
      get().setToast({ kind: "error", message: "Select at least one component to encapsulate" });
      return;
    }
    const id = uid("block");
    const parts = project.components.filter((c) => inside.has(c.id));
    const internalWires = project.wires.filter(
      (w) => inside.has(w.a.component) && inside.has(w.b.component)
    );
    const ports: BlockPort[] = [];
    const portFor = new Map<string, string>(); // "comp/term" -> port id
    const rewritten = project.wires.map((w) => {
      const aIn = inside.has(w.a.component);
      const bIn = inside.has(w.b.component);
      if (aIn && bIn) return w;
      if (!aIn && !bIn) return w;
      const inner = aIn ? w.a : w.b;
      const key = `${inner.component}/${inner.terminal}`;
      let pid = portFor.get(key);
      if (!pid) {
        pid = `p${ports.length}`;
        portFor.set(key, pid);
        ports.push({
          id: pid,
          label: `P${ports.length}`,
          internal_component: inner.component,
          internal_terminal: inner.terminal,
        });
      }
      return aIn
        ? { ...w, a: { component: id, terminal: pid } }
        : { ...w, b: { component: id, terminal: pid } };
    });
    const xs = parts.map((c) => c.x);
    const ys = parts.map((c) => c.y);
    const bx = Math.min(...xs);
    const by = Math.min(...ys);
    const def: BlockDef = {
      id,
      name: name || "Circuit block",
      description: `Reusable block of ${parts.length} components`,
      width: 120,
      height: Math.max(70, 30 + ports.length * 18),
      terminals: ports,
      components: parts.map((c) => ({ ...c, props: { ...c.props } })),
      wires: internalWires.map((w) => ({ ...w })),
    };
    const instance = {
      id: uid("blk"),
      part: `block:${id}`,
      x: bx,
      y: by,
      rotation: 0,
      label: def.name,
      props: {},
    };
    get().mutate(
      (p) => {
        p.blocks = [...(p.blocks ?? []), def];
        p.components = p.components.filter((c) => !inside.has(c.id)).concat(instance);
        p.wires = rewritten;
      },
      { history: true }
    );
    const manifests = { ...get().manifests, [instance.part]: blockManifest(def) };
    set({
      manifests,
      selection: { components: [instance.id], wires: [] },
      rightTab: "inspector",
    });
    get().setToast({ kind: "success", message: `Created block “${def.name}”` });
  },

  detachBlock: (instanceId) => {
    const project = get().project;
    if (!project) return;
    const inst = project.components.find((c) => c.id === instanceId);
    if (!inst || !inst.part.startsWith("block:")) return;
    const blockId = inst.part.slice(6);
    const def = (project.blocks ?? []).find((b) => b.id === blockId);
    if (!def) return;
    const idMap = new Map<string, string>();
    const comps = def.components.map((c) => {
      const nid = uid(c.part.replace(/[^a-z0-9]/gi, "").slice(0, 6) || "c");
      idMap.set(c.id, nid);
      return { ...c, id: nid, props: { ...c.props } };
    });
    const wires = def.wires.map((w) => ({
      ...w,
      id: uid("w"),
      a: { ...w.a, component: idMap.get(w.a.component) ?? w.a.component },
      b: { ...w.b, component: idMap.get(w.b.component) ?? w.b.component },
    }));
    const portMap = new Map(def.terminals.map((p) => [p.id, p]));
    const external = project.wires.map((w) => {
      const fix = (ep: typeof w.a) => {
        if (ep.component !== instanceId) return ep;
        const port = portMap.get(ep.terminal);
        if (!port) return ep;
        return {
          component: idMap.get(port.internal_component) ?? port.internal_component,
          terminal: port.internal_terminal,
        };
      };
      return { ...w, a: fix(w.a), b: fix(w.b) };
    });
    get().mutate(
      (p) => {
        p.components = p.components
          .filter((c) => c.id !== instanceId)
          .concat(comps.map((c) => ({ ...c, x: c.x + inst.x, y: c.y + inst.y })));
        p.wires = external.concat(wires);
      },
      { history: true }
    );
    set({ selection: { components: comps.map((c) => c.id), wires: [] } });
    get().setToast({ kind: "info", message: `Detached “${def.name}” — edit and encapsulate again` });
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
