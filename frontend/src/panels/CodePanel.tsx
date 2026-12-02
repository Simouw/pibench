import { useEffect, useRef, useState } from "react";
import Editor, { type OnMount } from "@monaco-editor/react";
import { useStore } from "../store";
import { Icon } from "../ui";
import { monaco } from "../monaco";
import { LspClient, installLspProviders, publishDiagnostics } from "../lsp";
import { api } from "../api";

export function CodePanel() {
  const project = useStore((s) => s.project);
  const status = useStore((s) => s.status);
  const diags = useStore((s) => s.buildDiagnostics);
  const setCode = useStore((s) => s.setCode);
  const addFile = useStore((s) => s.addFile);
  const removeFile = useStore((s) => s.removeFile);
  const setActive = useStore((s) => s.setActiveFile);
  const editorRef = useRef<monaco.editor.IStandaloneCodeEditor | null>(null);
  const [adding, setAdding] = useState(false);
  const [newName, setNewName] = useState("");
  const [lspState, setLspState] = useState<"off" | "connecting" | "ready" | "unavailable" | "error">("off");
  const [lspDetail, setLspDetail] = useState("");
  const projectEpoch = useStore((s) => s.projectEpoch);
  const clientRef = useRef<LspClient | null>(null);
  const changeTimer = useRef<number | undefined>(undefined);
  const fileSignature = project ? Object.keys(project.source.files).sort().join(",") : "";

  const files = project ? Object.keys(project.source.files).sort() : [];
  const active = project?.source.active ?? "main.c";
  const code = project?.source.files[active] ?? "";

  useEffect(() => {
    let alive = true;
    void api
      .lspStatus()
      .then((s) => {
        if (!alive) return;
        if (!s.available) {
          setLspState("unavailable");
          setLspDetail(s.detail);
        } else {
          setLspDetail(`${s.version ?? "clangd"} — starting`);
        }
      })
      .catch(() => {
        if (alive) setLspState("unavailable");
      });
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    installLspProviders(() => editorRef.current);
    const client = new LspClient(() => useStore.getState().project?.source.files ?? {});
    clientRef.current = client;
    client.onStatus = (st, detail) => {
      setLspState(st === "connecting" ? "connecting" : st === "ready" ? "ready" : st === "unavailable" ? "unavailable" : "error");
      if (detail) setLspDetail(detail);
      else if (st === "ready") setLspDetail("clangd ready");
    };
    client.onDiagnostics = (uri, diags) => publishDiagnostics(uri, diags);
    client.onLog = (line) => {
      if (/error|fatal/i.test(line)) setLspDetail(line);
    };
    void client.connect().catch(() => undefined);
    return () => {
      window.clearTimeout(changeTimer.current);
      client.close();
      if (clientRef.current === client) clientRef.current = null;
    };
  }, [projectEpoch, fileSignature]);

  useEffect(() => {
    for (const model of monaco.editor.getModels()) {
      const file = decodeURIComponent(model.uri.path.split("/").pop() ?? "");
      const markers = diags
        .filter((d) => (d.file.split("/").pop() ?? d.file) === file)
        .map((d) => ({
          severity:
            d.severity === "error"
              ? monaco.MarkerSeverity.Error
              : d.severity === "warning"
                ? monaco.MarkerSeverity.Warning
                : monaco.MarkerSeverity.Info,
          message: d.message,
          startLineNumber: Math.max(1, d.line || 1),
          startColumn: Math.max(1, d.column || 1),
          endLineNumber: Math.max(1, d.line || 1),
          endColumn: Math.max(2, (d.column || 1) + 1),
        }));
      monaco.editor.setModelMarkers(model, "pibench", markers);
    }
  }, [diags, active]);

  const onMount: OnMount = (editor) => {
    editorRef.current = editor;
    installLspProviders(() => editorRef.current);
    editor.focus();
  };

  const sync = (file: string, value: string) => {
    window.clearTimeout(changeTimer.current);
    changeTimer.current = window.setTimeout(() => {
      clientRef.current?.didChange(file, value);
    }, 160);
  };

  if (!project) return <div className="editor" />;

  return (
    <div className="code-panel">
      <div className="file-tabs">
        {files.map((f) => (
          <button
            key={f}
            className={`file-tab${f === active ? " active" : ""}`}
            onClick={() => setActive(f)}
          >
            <Icon name="code" size={12} />
            {f}
            {files.length > 1 && (
              <span
                className="x"
                role="button"
                title="Remove file"
                onClick={(e) => {
                  e.stopPropagation();
                  if (confirm(`Remove ${f}?`)) removeFile(f);
                }}
              >
                ×
              </span>
            )}
          </button>
        ))}
        {adding ? (
          <input
            autoFocus
            className="input"
            style={{ width: 140, height: 22, margin: "3px 4px" }}
            placeholder="name.c"
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && newName.trim()) {
                addFile(newName.trim());
                setAdding(false);
                setNewName("");
              }
              if (e.key === "Escape") setAdding(false);
            }}
            onBlur={() => setAdding(false)}
          />
        ) : (
          <button className="file-tab" onClick={() => setAdding(true)} title="Add source file">
            <Icon name="plus" size={12} />
          </button>
        )}
      </div>
      <div className="code-tools">
        <span className="mono">{active}</span>
        <span className="dim">· C / C++ · wiringPi</span>
        <span
          className={`lsp-pill ${lspState}`}
          title={lspDetail || "clangd language server"}
        >
          {lspState === "ready"
            ? "clangd"
            : lspState === "connecting"
              ? "clangd…"
              : lspState === "unavailable"
                ? "clangd unavailable"
                : lspState === "error"
                  ? "clangd error"
                  : "clangd off"}
        </span>
        <div className="spacer" />
        {status.build && (
          <span className="dim mono">
            last build {status.build.ok ? "ok" : "failed"} in {status.build.duration_ms} ms
          </span>
        )}
        <button className="btn sm" onClick={() => { clientRef.current?.didSave(active); void useStore.getState().build(); }} title="Build only">
          <Icon name="build" size={12} /> Build
        </button>
        <button className="btn sm primary" onClick={() => { clientRef.current?.didSave(active); void useStore.getState().run(); }} title="Compile and run">
          <Icon name="play" size={11} /> Run
        </button>
      </div>
      <div className="editor">
        <Editor
          height="100%"
          path={active}
          language="cpp"
          theme="pibench"
          value={code}
          onMount={onMount}
          onChange={(v) => {
            const value = v ?? "";
            setCode(active, value);
            sync(active, value);
          }}
          loading={<div className="console-empty">Loading editor…</div>}
          options={{
            fontFamily:
              '"JetBrains Mono", "SF Mono", "Cascadia Mono", Menlo, Consolas, monospace',
            fontSize: 12,
            lineHeight: 19,
            minimap: { enabled: false },
            scrollBeyondLastLine: false,
            smoothScrolling: true,
            cursorBlinking: "smooth",
            renderLineHighlight: "line",
            padding: { top: 8, bottom: 12 },
            tabSize: 2,
            automaticLayout: true,
            wordWrap: "off",
            glyphMargin: true,
            fixedOverflowWidgets: true,
          }}
        />
      </div>
    </div>
  );
}
