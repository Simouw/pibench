import { useEffect, useRef, useState } from "react";
import Editor, { type OnMount } from "@monaco-editor/react";
import { useStore } from "../store";
import { Icon } from "../ui";
import { monaco } from "../monaco";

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

  const files = project ? Object.keys(project.source.files).sort() : [];
  const active = project?.source.active ?? "main.c";
  const code = project?.source.files[active] ?? "";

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
    editor.focus();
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
        <div className="spacer" />
        {status.build && (
          <span className="dim mono">
            last build {status.build.ok ? "ok" : "failed"} in {status.build.duration_ms} ms
          </span>
        )}
        <button className="btn sm" onClick={() => useStore.getState().build()} title="Build only">
          <Icon name="build" size={12} /> Build
        </button>
        <button className="btn sm primary" onClick={() => useStore.getState().run()} title="Compile and run">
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
          onChange={(v) => setCode(active, v ?? "")}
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
