import type {
  City,
  ComponentManifest,
  LibraryIndex,
  Project,
  ProjectMeta,
  RunStatus,
  Snapshot,
} from "./types";

const TOKEN_KEY = "pibench.token";

export function readToken(): string {
  const fromUrl = new URLSearchParams(window.location.search).get("token");
  if (fromUrl) {
    sessionStorage.setItem(TOKEN_KEY, fromUrl);
    // keep it out of the visible address bar and history
    const url = new URL(window.location.href);
    url.searchParams.delete("token");
    window.history.replaceState({}, "", url.toString());
    return fromUrl;
  }
  return sessionStorage.getItem(TOKEN_KEY) ?? "";
}

export const token = readToken();

export class ApiError extends Error {
  status: number;
  body: unknown;
  constructor(status: number, message: string, body?: unknown) {
    super(message);
    this.status = status;
    this.body = body;
  }
}

async function req<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  if (token) headers.set("Authorization", `Bearer ${token}`);
  if (init?.body && !(init.body instanceof Blob) && !headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }
  const res = await fetch(path, { ...init, headers });
  if (!res.ok) {
    let body: unknown = null;
    const text = await res.text();
    try {
      body = JSON.parse(text);
    } catch {
      body = text;
    }
    throw new ApiError(res.status, text || res.statusText, body);
  }
  const ct = res.headers.get("content-type") ?? "";
  if (ct.includes("application/json")) return (await res.json()) as T;
  return (await res.text()) as unknown as T;
}

export interface LibraryResponse {
  index: LibraryIndex;
  manifests: ComponentManifest[];
}

export const api = {
  health: () => req<{ ok: boolean; sandbox: boolean; library: number }>("/api/health"),
  library: () => req<LibraryResponse>("/api/library"),
  project: () => req<Project>("/api/project"),
  putProject: (p: Project) =>
    req<{ ok: boolean }>("/api/project", { method: "PUT", body: JSON.stringify(p) }),
  validate: (p: Project) =>
    req<{ diagnostics: import("./types").Diagnostic[] }>("/api/project/validate", {
      method: "POST",
      body: JSON.stringify(p),
    }),
  defaultProject: () => req<Project>("/api/project/default", { method: "POST", body: "{}" }),
  state: () => req<Snapshot>("/api/state"),
  status: () => req<RunStatus>("/api/status"),
  run: () => req<{ ok: boolean }>("/api/run", { method: "POST", body: "{}" }),
  stop: () => req<{ ok: boolean }>("/api/stop", { method: "POST", body: "{}" }),
  build: () =>
    req<{ ok: boolean; build: import("./types").BuildOutput }>("/api/run", {
      method: "POST",
      body: JSON.stringify({ build_only: true }),
    }),
  measure: (mode: string, a: { component: string; terminal: string }, b: { component: string; terminal: string }) =>
    req<import("./types").Measurement>("/api/measure", {
      method: "POST",
      body: JSON.stringify({ mode, a, b }),
    }),
  uart: (data: string) =>
    req<{ ok: boolean }>("/api/uart", { method: "POST", body: JSON.stringify({ data }) }),
  interact: (component: string, action: string, value?: number) =>
    req<{ ok: boolean }>("/api/interact", {
      method: "POST",
      body: JSON.stringify({ component, action, value }),
    }),
  listProjects: () => req<ProjectMeta[]>("/api/projects"),
  saveProject: (name: string, id: string | undefined, project: Project) =>
    req<{ ok: boolean; project: ProjectMeta }>("/api/projects/save", {
      method: "POST",
      body: JSON.stringify({ name, id, project }),
    }),
  openProject: (id: string) => req<Project>(`/api/projects/${encodeURIComponent(id)}`),
  deleteProject: (id: string) =>
    req<{ ok: boolean }>(`/api/projects/${encodeURIComponent(id)}`, { method: "DELETE" }),
  importPart: (filename: string, bytes: ArrayBuffer) =>
    req<{ ok: boolean; manifest: ComponentManifest; note: string }>(
      `/api/import?filename=${encodeURIComponent(filename)}`,
      { method: "POST", body: bytes },
    ),
  wsUrl: () => {
    const proto = window.location.protocol === "https:" ? "wss" : "ws";
    return `${proto}://${window.location.host}/ws?token=${encodeURIComponent(token)}`;
  },
  lspWsUrl: () => {
    const proto = window.location.protocol === "https:" ? "wss" : "ws";
    return `${proto}://${window.location.host}/ws/lsp?token=${encodeURIComponent(token)}`;
  },
  robotControl: (action: string, value?: number) =>
    req<{ ok: boolean }>("/api/robot/control", {
      method: "POST",
      body: JSON.stringify({ action, value }),
    }),
  robotPose: (x_mm: number, y_mm: number, heading_deg: number) =>
    req<{ ok: boolean }>("/api/robot/pose", {
      method: "POST",
      body: JSON.stringify({ x_mm, y_mm, heading_deg }),
    }),
  missionInstructions: (text: string) =>
    req<{ ok: boolean }>("/api/mission/instructions", {
      method: "POST",
      body: JSON.stringify({ text }),
    }),
  cityParse: (text: string) =>
    req<{
      ok: boolean;
      city?: City;
      errors: string[];
      oracle?: { max_amount: number; optimal_sets: number[][]; explores: number; truncated: boolean };
    }>("/api/city/parse", { method: "POST", body: JSON.stringify({ text }) }),
  smartRobotPreset: () =>
    req<Project>("/api/project/preset", {
      method: "POST",
      body: JSON.stringify({ preset: "smart-robot" }),
    }),
  importRepo: (url: string, branch: string, name: string) =>
    req<{ ok: boolean; project: Project; meta: ProjectMeta }>("/api/project/import-repo", {
      method: "POST",
      body: JSON.stringify({ url, branch, name }),
    }),
  logs: () =>
    req<{ stream: string; line: string; ts_us: number }[]>("/api/logs"),
  lspStatus: () =>
    req<{ available: boolean; path?: string; version?: string; detail: string }>("/api/lsp/status"),
};
