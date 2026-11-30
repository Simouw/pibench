import { useEffect, useRef } from "react";
import { useStore } from "../store";
import { Icon } from "../ui";

export function ConsolePanel() {
  const logs = useStore((s) => s.logs);
  const status = useStore((s) => s.status);
  const ref = useRef<HTMLDivElement>(null);
  const stick = useRef(true);

  useEffect(() => {
    const el = ref.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [logs.length]);

  return (
    <div className="code-panel" style={{ height: "100%" }}>
      <div className="code-tools">
        <Icon name="terminal" size={12} />
        <span className="dim">build output · program stdout / stderr · simulator events</span>
        <div className="spacer" />
        <span className={`tag ${status.build_ok ? "green" : status.phase === "failed" ? "red" : ""}`}>
          {status.build_ok ? "build ok" : "—"}
        </span>
        <span className="dim mono">
          {status.phase}
          {status.exit_code !== null ? ` · exit ${status.exit_code}` : ""}
        </span>
        <button className="btn sm ghost" onClick={() => useStore.getState().clearLogs()}>
          <Icon name="trash" size={12} /> Clear
        </button>
      </div>
      <div
        className="console"
        ref={ref}
        onScroll={(e) => {
          const el = e.currentTarget;
          stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 28;
        }}
      >
        {logs.length === 0 && (
          <div className="console-empty">
            Press <b>Run</b> to compile the program and start the simulation. Output appears here.
          </div>
        )}
        {logs.map((l) => (
          <div className={`log-line ${l.stream}`} key={l.id}>
            <span className="log-ts">{l.ts_us ? (l.ts_us / 1000).toFixed(0) + "ms" : ""}</span>
            <span className="log-stream">{l.stream === "system" ? "sys" : l.stream}</span>
            <span className="log-text">{l.line}</span>
          </div>
        ))}
      </div>
    </div>
  );
}
