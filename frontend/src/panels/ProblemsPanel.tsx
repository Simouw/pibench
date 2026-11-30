import { useStore } from "../store";
import type { Diagnostic } from "../types";
import { Icon } from "../ui";

export function ProblemsPanel() {
  const snap = useStore((s) => s.snapshot);
  const build = useStore((s) => s.buildDiagnostics);
  const status = useStore((s) => s.status);

  const list: (Diagnostic & { file?: string; line?: number })[] = [
    ...build.map((d) => ({
      severity: d.severity,
      code: "compiler",
      message: d.message,
      file: d.file,
      line: d.line,
    })),
    ...(snap?.diagnostics ?? []),
  ];

  return (
    <div className="problems">
      {list.length === 0 && (
        <div className="console-empty">
          No problems. Electrical checks, floating inputs, output conflicts and compiler diagnostics
          appear here.
        </div>
      )}
      {list.map((d, i) => (
        <div className="problem" key={i}>
          <span
            className="problem-sev"
            style={{
              color:
                d.severity === "error"
                  ? "var(--red)"
                  : d.severity === "warning"
                    ? "var(--amber)"
                    : "var(--accent)",
            }}
          >
            <Icon
              name={d.severity === "error" ? "warning" : d.severity === "warning" ? "warning" : "info"}
              size={14}
            />
          </span>
          <div style={{ minWidth: 0 }}>
            <div className="problem-msg">{d.message}</div>
            <div className="problem-meta">
              {d.file ? `${d.file}${d.line ? `:${d.line}` : ""} · ` : ""}
              {d.code}
              {d.component ? ` · ${d.component}` : ""}
              {d.terminal ? `/${d.terminal}` : ""}
            </div>
            {d.hint && <div className="problem-hint">{d.hint}</div>}
          </div>
        </div>
      ))}
      {status.phase === "failed" && status.build?.stderr && (
        <div className="problem">
          <span className="problem-sev" style={{ color: "var(--muted)" }}>
            <Icon name="terminal" size={14} />
          </span>
          <pre
            style={{
              margin: 0,
              whiteSpace: "pre-wrap",
              fontFamily: "var(--mono)",
              fontSize: 10.5,
              color: "var(--muted)",
            }}
          >
            {status.build.stderr.slice(0, 4000)}
          </pre>
        </div>
      )}
    </div>
  );
}
