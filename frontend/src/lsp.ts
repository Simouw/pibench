import type * as monacoTypes from "monaco-editor";
import { monaco } from "./monaco";
import { api } from "./api";

type Pending = { resolve: (v: any) => void; reject: (e: any) => void };
export type LspStatus = { available: boolean; path?: string; version?: string; detail: string };

let activeClient: LspClient | null = null;
let providersInstalled = false;

function fileBase(uri: string): string {
  try {
    return decodeURIComponent(uri.split("/").pop() ?? "");
  } catch {
    return uri.split("/").pop() ?? "";
  }
}

function modelForUri(uri: string) {
  const base = fileBase(uri);
  return monaco.editor.getModels().find((m) => fileBase(m.uri.toString()) === base);
}

function toMonacoRange(r: { start: { line: number; character: number }; end: { line: number; character: number } }) {
  return {
    startLineNumber: r.start.line + 1,
    startColumn: r.start.character + 1,
    endLineNumber: r.end.line + 1,
    endColumn: r.end.character + 1,
  };
}

function lspSeverity(s: number) {
  return s === 1
    ? monaco.MarkerSeverity.Error
    : s === 2
      ? monaco.MarkerSeverity.Warning
      : s === 3
        ? monaco.MarkerSeverity.Info
        : monaco.MarkerSeverity.Hint;
}

function markdown(value: any): string {
  if (!value) return "";
  if (typeof value === "string") return value;
  if (Array.isArray(value)) return value.map(markdown).join("\n\n");
  if (value.kind === "markdown" || value.kind === "plaintext") return value.value ?? "";
  if (value.language && value.value) return "```" + value.language + "\n" + value.value + "\n```";
  return String(value.value ?? "");
}

function completionKind(kind?: number) {
  const K = monaco.languages.CompletionItemKind;
  switch (kind) {
    case 2: return K.Method;
    case 3: return K.Function;
    case 4: return K.Constructor;
    case 5: return K.Field;
    case 6: return K.Variable;
    case 7: return K.Class;
    case 8: return K.Interface;
    case 9: return K.Module;
    case 10: return K.Property;
    case 11: return K.Unit;
    case 12: return K.Value;
    case 13: return K.Enum;
    case 14: return K.Keyword;
    case 15: return K.Snippet;
    case 17: return K.File;
    case 18: return K.Reference;
    case 20: return K.EnumMember;
    case 21: return K.Constant;
    case 22: return K.Struct;
    case 24: return K.Operator;
    case 25: return K.TypeParameter;
    default: return K.Text;
  }
}

function symbolKind(kind?: number) {
  const K = monaco.languages.SymbolKind;
  const map: Record<number, monacoTypes.languages.SymbolKind> = {
    1: K.File, 2: K.Module, 3: K.Namespace, 4: K.Package, 5: K.Class, 6: K.Method,
    7: K.Property, 8: K.Field, 9: K.Constructor, 10: K.Enum, 11: K.Interface,
    12: K.Function, 13: K.Variable, 14: K.Constant, 15: K.String, 16: K.Number,
    17: K.Boolean, 18: K.Array, 19: K.Object, 20: K.Key, 21: K.Null, 22: K.EnumMember,
    23: K.Struct, 24: K.Event, 25: K.Operator, 26: K.TypeParameter,
  };
  return map[kind ?? 0] ?? K.Variable;
}

function applyEdits(uri: string, edits: any[]): boolean {
  const model = modelForUri(uri);
  if (!model) return false;
  const ops = edits.map((e) => ({
    range: toMonacoRange(e.range),
    text: e.newText ?? "",
    forceMoveMarkers: true,
  }));
  model.pushEditOperations([], ops, () => null);
  return true;
}

export class LspClient {
  private ws: WebSocket | null = null;
  private nextId = 1;
  private pending = new Map<number, Pending>();
  private ready = false;
  private closed = false;
  private workspace: { root: string; files: Record<string, string> } | null = null;
  private opened = new Set<string>();
  private versions = new Map<string, number>();
  private initPromise: Promise<void> | null = null;
  onDiagnostics: (uri: string, diagnostics: any[]) => void = () => {};
  onStatus: (s: "connecting" | "ready" | "unavailable" | "error", detail?: string) => void = () => {};
  onLog: (line: string) => void = () => {};

  constructor(private files: () => Record<string, string>) {}

  connect() {
    if (this.initPromise) return this.initPromise;
    this.onStatus("connecting");
    this.initPromise = new Promise<void>((resolve, reject) => {
      let settled = false;
      const ws = new WebSocket(api.lspWsUrl());
      this.ws = ws;
      const timer = window.setTimeout(() => {
        if (!settled) {
          settled = true;
          this.onStatus("error", "clangd did not initialise in time");
          reject(new Error("clangd timeout"));
          ws.close();
        }
      }, 15000);
      ws.onopen = () => {
        activeClient = this;
        void this.initialize()
          .then(() => {
            settled = true;
            window.clearTimeout(timer);
            this.ready = true;
            this.onStatus("ready");
            resolve();
          })
          .catch((e) => {
            settled = true;
            window.clearTimeout(timer);
            this.onStatus("error", String(e));
            reject(e);
          });
      };
      ws.onerror = () => {
        if (!settled) {
          settled = true;
          window.clearTimeout(timer);
          this.onStatus("error", "language server connection failed");
          reject(new Error("lsp socket error"));
        }
      };
      ws.onclose = () => {
        this.ready = false;
        if (this.closed) return;
        if (!settled) {
          settled = true;
          window.clearTimeout(timer);
          this.onStatus("error", "language server disconnected");
          reject(new Error("lsp closed"));
        }
        for (const p of this.pending.values()) p.reject(new Error("language server closed"));
        this.pending.clear();
      };
      ws.onmessage = (ev) => {
        let msg: any;
        try {
          msg = JSON.parse(String(ev.data));
        } catch {
          return;
        }
        if (msg.method === "pibench/workspace") {
          this.workspace = msg.params;
          return;
        }
        if (msg.method === "pibench/unavailable") {
          this.onStatus("unavailable", msg.params?.detail);
          settled = true;
          window.clearTimeout(timer);
          resolve();
          return;
        }
        if (msg.id !== undefined && (msg.result !== undefined || msg.error !== undefined)) {
          const p = this.pending.get(msg.id);
          if (p) {
            this.pending.delete(msg.id);
            if (msg.error) p.reject(new Error(msg.error.message ?? "LSP error"));
            else p.resolve(msg.result);
          }
          return;
        }
        if (msg.method === "textDocument/publishDiagnostics") {
          this.onDiagnostics(msg.params.uri, msg.params.diagnostics ?? []);
          return;
        }
        if (msg.method === "window/logMessage") {
          this.onLog(msg.params?.message ?? "");
          return;
        }
      };
    });
    return this.initPromise;
  }

  private send(msg: any) {
    if (this.ws && this.ws.readyState === WebSocket.OPEN) this.ws.send(JSON.stringify(msg));
  }

  request<T = any>(method: string, params: any): Promise<T> {
    if (!this.ready && method !== "initialize") {
      return Promise.reject(new Error("language server is not ready"));
    }
    const id = this.nextId++;
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.send({ jsonrpc: "2.0", id, method, params });
      window.setTimeout(() => {
        if (this.pending.delete(id)) reject(new Error(`${method} timed out`));
      }, 8000);
    });
  }

  notify(method: string, params: any) {
    this.send({ jsonrpc: "2.0", method, params });
  }

  private async initialize() {
    // The workspace notification may arrive just before or after the
    // initialize response; wait briefly for it before opening documents.
    for (let i = 0; i < 50 && !this.workspace; i++) await new Promise((r) => setTimeout(r, 20));
    const rootUri = this.workspace ? `file://${this.workspace.root}` : "file:///pibench";
    await new Promise<void>((resolve, reject) => {
      const id = this.nextId++;
      this.pending.set(id, { resolve: () => resolve(), reject });
      this.send({
        jsonrpc: "2.0",
        id,
        method: "initialize",
        params: {
          processId: null,
          clientInfo: { name: "PiBench", version: "0.1.0" },
          rootUri,
          workspaceFolders: [{ uri: rootUri, name: "PiBench" }],
          capabilities: {
            textDocument: {
              synchronization: { dynamicRegistration: false, didSave: true },
              completion: {
                dynamicRegistration: false,
                completionItem: {
                  snippetSupport: true,
                  documentationFormat: ["markdown", "plaintext"],
                  insertReplaceSupport: false,
                },
                contextSupport: true,
              },
              hover: { contentFormat: ["markdown", "plaintext"] },
              signatureHelp: { signatureInformation: { documentationFormat: ["markdown", "plaintext"] } },
              definition: { linkSupport: false },
              references: {},
              rename: { prepareSupport: false },
              documentSymbol: { hierarchicalDocumentSymbolSupport: true },
              formatting: {},
              publishDiagnostics: { relatedInformation: true },
            },
            workspace: { workspaceFolders: true, configuration: false },
            window: { workDoneProgress: false },
          },
          initializationOptions: {},
        },
      });
    });
    this.notify("initialized", {});
    const files = this.workspace?.files ?? {};
    const contents = this.files();
    for (const [name, uri] of Object.entries(files)) {
      const text = contents[name];
      if (text === undefined) continue;
      this.open(uri, text, name);
    }
  }

  private open(uri: string, text: string, name: string) {
    if (this.opened.has(uri)) return;
    this.opened.add(uri);
    this.versions.set(uri, 1);
    this.notify("textDocument/didOpen", {
      textDocument: {
        uri,
        languageId: name.toLowerCase().endsWith(".c") ? "c" : "cpp",
        version: 1,
        text,
      },
    });
  }

  uriFor(file: string): string | null {
    const uri = this.workspace?.files?.[file];
    if (!uri) return null;
    if (!this.opened.has(uri)) this.open(uri, this.files()[file] ?? "", file);
    return uri;
  }

  didChange(file: string, text: string) {
    const uri = this.uriFor(file);
    if (!uri) return;
    const v = (this.versions.get(uri) ?? 1) + 1;
    this.versions.set(uri, v);
    this.notify("textDocument/didChange", {
      textDocument: { uri, version: v },
      contentChanges: [{ text }],
    });
  }

  didSave(file: string) {
    const uri = this.uriFor(file);
    if (uri) this.notify("textDocument/didSave", { textDocument: { uri } });
  }

  close() {
    this.closed = true;
    this.ready = false;
    try {
      this.notify("shutdown", null);
      this.notify("exit", null);
    } catch {
      /* ignore */
    }
    this.ws?.close();
    if (activeClient === this) activeClient = null;
  }
}

/* ------------------------------------------------------------------ */
/* Monaco provider bridge                                              */
/* ------------------------------------------------------------------ */

export function installLspProviders(getEditor: () => monacoTypes.editor.IStandaloneCodeEditor | null) {
  if (providersInstalled) return;
  providersInstalled = true;
  const selector: monacoTypes.languages.LanguageSelector = ["cpp", "c"];

  const doc = (model: monacoTypes.editor.ITextModel) => {
    const name = fileBase(model.uri.toString());
    return { name, uri: activeClient?.uriFor(name) ?? null };
  };

  monaco.languages.registerCompletionItemProvider(selector, {
    triggerCharacters: [".", ">", ":", "#", '"', "/", " "],
    provideCompletionItems: async (model, position) => {
      const d = doc(model);
      if (!activeClient || !d.uri) return { suggestions: [] };
      try {
        const result = await activeClient.request<any>("textDocument/completion", {
          textDocument: { uri: d.uri },
          position: { line: position.lineNumber - 1, character: position.column - 1 },
          context: { triggerKind: 1 },
        });
        const items: any[] = result?.items ?? result ?? [];
        const word = model.getWordUntilPosition(position);
        return {
          suggestions: items.slice(0, 500).map((it) => {
            const text = it.textEdit?.newText ?? it.insertText ?? it.label.replace(/\s*\(.*$/, "");
            return {
              label: it.label,
              kind: completionKind(it.kind),
              detail: it.detail,
              documentation: markdown(it.documentation),
              insertText: text,
              insertTextRules:
                it.insertTextFormat === 2
                  ? monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet
                  : undefined,
              sortText: it.sortText,
              filterText: it.filterText,
              range: {
                startLineNumber: position.lineNumber,
                endLineNumber: position.lineNumber,
                startColumn: word.startColumn,
                endColumn: word.endColumn,
              },
            } as monacoTypes.languages.CompletionItem;
          }),
        };
      } catch {
        return { suggestions: [] };
      }
    },
  });

  monaco.languages.registerHoverProvider(selector, {
    provideHover: async (model, position) => {
      const d = doc(model);
      if (!activeClient || !d.uri) return null;
      try {
        const h = await activeClient.request<any>("textDocument/hover", {
          textDocument: { uri: d.uri },
          position: { line: position.lineNumber - 1, character: position.column - 1 },
        });
        if (!h || !h.contents) return null;
        return {
          contents: [{ value: markdown(h.contents) }],
          range: h.range ? toMonacoRange(h.range) : undefined,
        };
      } catch {
        return null;
      }
    },
  });

  monaco.languages.registerSignatureHelpProvider(selector, {
    signatureHelpTriggerCharacters: ["(", ","],
    signatureHelpRetriggerCharacters: [","],
    provideSignatureHelp: async (model, position) => {
      const d = doc(model);
      if (!activeClient || !d.uri) return null;
      try {
        const h = await activeClient.request<any>("textDocument/signatureHelp", {
          textDocument: { uri: d.uri },
          position: { line: position.lineNumber - 1, character: position.column - 1 },
        });
        if (!h) return null;
        return {
          value: {
            signatures: (h.signatures ?? []).map((s: any) => ({
              label: s.label,
              documentation: markdown(s.documentation),
              parameters: (s.parameters ?? []).map((p: any) => ({
                label: p.label,
                documentation: markdown(p.documentation),
              })),
            })),
            activeSignature: h.activeSignature ?? 0,
            activeParameter: h.activeParameter ?? 0,
          },
          dispose: () => {},
        };
      } catch {
        return null;
      }
    },
  });

  monaco.languages.registerDefinitionProvider(selector, {
    provideDefinition: async (model, position) => {
      const d = doc(model);
      if (!activeClient || !d.uri) return null;
      try {
        const r = await activeClient.request<any>("textDocument/definition", {
          textDocument: { uri: d.uri },
          position: { line: position.lineNumber - 1, character: position.column - 1 },
        });
        const list = Array.isArray(r) ? r : r ? [r] : [];
        return list
          .filter((l: any) => l.uri)
          .map((l: any) => ({ uri: monaco.Uri.parse(l.uri), range: toMonacoRange(l.range) }));
      } catch {
        return null;
      }
    },
  });

  monaco.languages.registerReferenceProvider(selector, {
    provideReferences: async (model, position) => {
      const d = doc(model);
      if (!activeClient || !d.uri) return [];
      try {
        const r = await activeClient.request<any[]>("textDocument/references", {
          textDocument: { uri: d.uri },
          position: { line: position.lineNumber - 1, character: position.column - 1 },
          context: { includeDeclaration: true },
        });
        return (r ?? []).map((l) => ({ uri: monaco.Uri.parse(l.uri), range: toMonacoRange(l.range) }));
      } catch {
        return [];
      }
    },
  });

  monaco.languages.registerRenameProvider(selector, {
    provideRenameEdits: async (model, position, newName) => {
      const d = doc(model);
      if (!activeClient || !d.uri) return { edits: [] };
      const edit = await activeClient.request<any>("textDocument/rename", {
        textDocument: { uri: d.uri },
        position: { line: position.lineNumber - 1, character: position.column - 1 },
        newName,
      });
      const edits: any[] = [];
      const changes = edit?.changes ?? {};
      for (const [uri, list] of Object.entries(changes as Record<string, any[]>)) {
        const target = modelForUri(uri);
        if (!target) continue;
        for (const e of list) edits.push({ resource: target.uri, textEdit: { range: toMonacoRange(e.range), text: e.newText } } as any);
      }
      if (edit?.documentChanges) {
        for (const dc of edit.documentChanges) {
          if (!dc.edits) continue;
          for (const e of dc.edits) {
            const target = modelForUri(dc.textDocument.uri);
            if (target) edits.push({ resource: target.uri, textEdit: { range: toMonacoRange(e.range), text: e.newText } } as any);
          }
        }
      }
      return { edits };
    },
  });

  monaco.languages.registerDocumentSymbolProvider(selector, {
    provideDocumentSymbols: async (model) => {
      const d = doc(model);
      if (!activeClient || !d.uri) return [];
      try {
        const list = await activeClient.request<any[]>("textDocument/documentSymbol", { textDocument: { uri: d.uri } });
        const map = (s: any): monacoTypes.languages.DocumentSymbol => ({
          name: s.name,
          detail: s.detail ?? "",
          kind: symbolKind(s.kind),
          range: toMonacoRange(s.range),
          selectionRange: toMonacoRange(s.selectionRange ?? s.range),
          tags: [],
          children: (s.children ?? []).map(map),
        });
        return (list ?? []).map(map);
      } catch {
        return [];
      }
    },
  });

  monaco.languages.registerDocumentFormattingEditProvider(selector, {
    provideDocumentFormattingEdits: async (model) => {
      const d = doc(model);
      if (!activeClient || !d.uri) return [];
      try {
        const edits = await activeClient.request<any[]>("textDocument/formatting", {
          textDocument: { uri: d.uri },
          options: { tabSize: 2, insertSpaces: true },
        });
        return (edits ?? []).map((e) => ({ range: toMonacoRange(e.range), text: e.newText }));
      } catch {
        return [];
      }
    },
  });
}

export function publishDiagnostics(uri: string, diagnostics: any[]) {
  const model = modelForUri(uri);
  if (!model) return;
  const markers = diagnostics.map((d) => ({
    severity: lspSeverity(d.severity),
    message: d.message,
    source: d.source ?? "clangd",
    code: d.code ? String(d.code) : undefined,
    startLineNumber: Math.max(1, d.range.start.line + 1),
    startColumn: Math.max(1, d.range.start.character + 1),
    endLineNumber: Math.max(1, d.range.end.line + 1),
    endColumn: Math.max(2, d.range.end.character + 1),
  }));
  monaco.editor.setModelMarkers(model, "clangd", markers);
}
