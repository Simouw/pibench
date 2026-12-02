import { useRef } from "react";
import { useStore } from "./store";
import type { DockTab } from "./types";
import { Icon, type IconName } from "./ui";
import { CodePanel } from "./panels/CodePanel";
import { ConsolePanel } from "./panels/ConsolePanel";
import { GpioPanel } from "./panels/GpioPanel";
import { AnalyzerPanel } from "./panels/AnalyzerPanel";
import { ScopePanel } from "./panels/ScopePanel";
import { ProblemsPanel } from "./panels/ProblemsPanel";
import { MeterPanel } from "./panels/MeterPanel";
import { UartPanel } from "./panels/UartPanel";

const TABS: { id: DockTab; label: string; icon: IconName }[] = [
  { id: "code", label: "Code", icon: "code" },
  { id: "console", label: "Console", icon: "terminal" },
  { id: "gpio", label: "GPIO", icon: "cpu" },
  { id: "scope", label: "Scope", icon: "gauge" },
  { id: "analyzer", label: "Analyzer", icon: "wave" },
  { id: "meter", label: "Meter", icon: "gauge" },
  { id: "uart", label: "UART", icon: "terminal" },
  { id: "problems", label: "Problems", icon: "warning" },
];

export function Dock() {
  const tab = useStore((s) => s.dockTab);
  const setTab = useStore((s) => s.setDockTab);
  const height = useStore((s) => s.dockHeight);
  const setHeight = useStore((s) => s.setDockHeight);
  const snap = useStore((s) => s.snapshot);
  const build = useStore((s) => s.buildDiagnostics);
  const drag = useRef<{ y: number; h: number } | null>(null);

  const problems =
    (snap?.diagnostics.filter((d) => d.severity !== "info").length ?? 0) +
    build.filter((d) => d.severity !== "info").length;
  const errors =
    (snap?.diagnostics.filter((d) => d.severity === "error").length ?? 0) +
    build.filter((d) => d.severity === "error").length;

  return (
    <section className="dock" style={{ height }}>
      <div
        className="dock-resize"
        onPointerDown={(e) => {
          drag.current = { y: e.clientY, h: height };
          (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          if (!drag.current) return;
          setHeight(drag.current.h - (e.clientY - drag.current.y));
        }}
        onPointerUp={() => (drag.current = null)}
      />
      <div className="dock-tabs">
        {TABS.map((t) => (
          <button
            key={t.id}
            className={`tab${tab === t.id ? " active" : ""}`}
            onClick={() => setTab(t.id)}
          >
            <Icon name={t.icon} size={13} />
            {t.label}
            {t.id === "problems" && problems > 0 && (
              <span className={`tab-badge${errors ? " err" : ""}`}>{problems}</span>
            )}
            {t.id === "console" && snap?.running && (
              <span className="tab-badge" style={{ color: "var(--green)" }}>
                •
              </span>
            )}
          </button>
        ))}
        <div className="spacer" />
        <div style={{ display: "flex", alignItems: "center", paddingRight: 6, gap: 6 }}>
          <button
            className="btn ghost icon sm"
            title="Clear console"
            onClick={() => useStore.getState().clearLogs()}
          >
            <Icon name="trash" size={12} />
          </button>
          <button
            className="btn ghost icon sm"
            title={height > 170 ? "Collapse panel" : "Expand panel"}
            onClick={() => setHeight(height > 170 ? 150 : 340)}
          >
            <Icon name="chevron" size={12} />
          </button>
        </div>
      </div>
      <div className="dock-body">
        {/* Keep the editor (and clangd) mounted while another dock tab is
            visible: switching tabs must not kill the language server. */}
        <div style={{ display: tab === "code" ? "block" : "none", height: "100%" }}>
          <CodePanel />
        </div>
        {tab === "console" && <ConsolePanel />}
        {tab === "gpio" && <GpioPanel />}
        {tab === "scope" && <ScopePanel />}
        {tab === "analyzer" && <AnalyzerPanel />}
        {tab === "meter" && <MeterPanel />}
        {tab === "uart" && <UartPanel />}
        {tab === "problems" && <ProblemsPanel />}
      </div>
    </section>
  );
}
