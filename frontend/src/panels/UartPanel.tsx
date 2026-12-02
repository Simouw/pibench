import { useMemo, useState } from "react";
import { api } from "../api";
import { useStore } from "../store";

export function UartPanel() {
  const project = useStore((s) => s.project);
  const snap = useStore((s) => s.snapshot);
  const logs = useStore((s) => s.logs);
  const [text, setText] = useState("hello from the terminal");
  const [component, setComponent] = useState<string>("");

  const terminals = useMemo(() => {
    if (!project) return [] as string[];
    const ids: string[] = [];
    for (const inst of project.components) {
      const st = snap?.components?.[inst.id];
      if (st?.protocol?.kind === "UartTerminal") ids.push(inst.id);
    }
    return ids;
  }, [project, snap]);

  const active = component || terminals[0] || "";
  const state = active ? snap?.components?.[active]?.protocol : undefined;
  const uartLogs = logs.filter((l) => l.stream === "uart").slice(-30);

  const send = async () => {
    if (!text) return;
    await api.uart(text.endsWith("\n") ? text : text + "\n");
  };

  return (
    <div style={{ padding: 14, overflow: "auto", height: "100%" }}>
      <div className="row wrap" style={{ gap: 8, alignItems: "center", marginBottom: 10 }}>
        <span className="section-title">Virtual UART</span>
        <select className="select" value={active} onChange={(e) => setComponent(e.target.value)}>
          {terminals.length === 0 && <option value="">no UART terminal in the circuit</option>}
          {terminals.map((t) => (
            <option key={t} value={t}>
              {t}
            </option>
          ))}
        </select>
        <span className="dim">written by serialPuts / serialPrintf · replies go to serialGetchar</span>
      </div>
      <div className="row" style={{ gap: 8, marginBottom: 12 }}>
        <input
          className="input"
          style={{ flex: 1 }}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void send();
          }}
          placeholder="bytes to deliver to the program"
        />
        <button className="btn primary" onClick={() => void send()} disabled={!terminals.length}>
          Send
        </button>
      </div>
      <div className="section-title" style={{ marginBottom: 6 }}>
        Terminal output
      </div>
      <pre
        style={{
          margin: 0,
          padding: 10,
          minHeight: 90,
          background: "var(--panel-2, #15191e)",
          border: "1px solid var(--line, #2a313a)",
          borderRadius: 4,
          fontFamily: "var(--mono)",
          fontSize: 11,
          whiteSpace: "pre-wrap",
          maxHeight: 220,
          overflow: "auto",
        }}
      >
        {state?.text?.length ? state.text : "(nothing written yet)"}
      </pre>
      <div className="section-title" style={{ margin: "12px 0 6px" }}>
        Bus log
      </div>
      <pre
        style={{
          margin: 0,
          fontFamily: "var(--mono)",
          fontSize: 11,
          whiteSpace: "pre-wrap",
          color: "var(--muted)",
          maxHeight: 180,
          overflow: "auto",
        }}
      >
        {uartLogs.length ? uartLogs.map((l) => l.line).join("\n") : "(no UART traffic)"}
      </pre>
    </div>
  );
}
