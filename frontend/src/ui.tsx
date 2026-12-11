import React from "react";
import { useStore } from "./store";

export type IconName =
  | "play"
  | "stop"
  | "build"
  | "save"
  | "folder"
  | "download"
  | "undo"
  | "redo"
  | "plus"
  | "trash"
  | "rotate"
  | "zoom-in"
  | "zoom-out"
  | "fit"
  | "x"
  | "search"
  | "cpu"
  | "terminal"
  | "wave"
  | "code"
  | "warning"
  | "check"
  | "info"
  | "panel"
  | "chevron"
  | "upload"
  | "pin"
  | "layers"
  | "gauge"
  | "image";

const PATHS: Record<IconName, React.ReactNode> = {
  play: <path d="M8 5.5v13l10-6.5z" fill="currentColor" stroke="none" />,
  stop: <rect x="6.5" y="6.5" width="11" height="11" rx="1" fill="currentColor" stroke="none" />,
  build: (
    <>
      <path d="M14.5 5.5l4 4-9 9H5.5v-4z" />
      <path d="M12.5 7.5l4 4" />
    </>
  ),
  save: (
    <>
      <path d="M5 4h11l3 3v13H5z" />
      <path d="M8 4v5h7V5M8 20v-6h8v6" />
    </>
  ),
  folder: <path d="M3.5 6.5h6l2 2h9v11h-17z" />,
  download: (
    <>
      <path d="M12 4v10m0 0l-4-4m4 4l4-4" />
      <path d="M5 18h14" />
    </>
  ),
  upload: (
    <>
      <path d="M12 16V6m0 0l-4 4m4-4l4 4" />
      <path d="M5 18h14" />
    </>
  ),
  undo: (
    <>
      <path d="M9 7L4.5 11.5 9 16" />
      <path d="M5 11.5h8a6 6 0 016 6v.5" />
    </>
  ),
  redo: (
    <>
      <path d="M15 7l4.5 4.5L15 16" />
      <path d="M19 11.5h-8a6 6 0 00-6 6v.5" />
    </>
  ),
  plus: <path d="M12 5v14M5 12h14" />,
  trash: (
    <>
      <path d="M4 7h16M9 7V4.5h6V7M6.5 7l1 13h9l1-13" />
      <path d="M10 11v6M14 11v6" />
    </>
  ),
  rotate: (
    <>
      <path d="M19 12a7 7 0 11-2.05-4.95" />
      <path d="M19 4v4h-4" />
    </>
  ),
  "zoom-in": (
    <>
      <circle cx="10.5" cy="10.5" r="6" />
      <path d="M15 15l5 5M8 10.5h5M10.5 8v5" />
    </>
  ),
  "zoom-out": (
    <>
      <circle cx="10.5" cy="10.5" r="6" />
      <path d="M15 15l5 5M8 10.5h5" />
    </>
  ),
  fit: (
    <>
      <path d="M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4" />
      <rect x="8" y="8" width="8" height="8" rx="1" />
    </>
  ),
  x: <path d="M6 6l12 12M18 6L6 18" />,
  search: (
    <>
      <circle cx="10.5" cy="10.5" r="6" />
      <path d="M15 15l5 5" />
    </>
  ),
  cpu: (
    <>
      <rect x="6" y="6" width="12" height="12" rx="1.5" />
      <rect x="9.5" y="9.5" width="5" height="5" />
      <path d="M9 3v3M15 3v3M9 18v3M15 18v3M3 9h3M3 15h3M18 9h3M18 15h3" />
    </>
  ),
  terminal: (
    <>
      <rect x="3" y="4.5" width="18" height="15" rx="2" />
      <path d="M7 9l3 3-3 3M12.5 15h4.5" />
    </>
  ),
  wave: <path d="M2.5 12h3l2.5-6 4 12 3-9 2 3h4.5" />,
  code: <path d="M8.5 7L4 12l4.5 5M15.5 7L20 12l-4.5 5M13.5 4l-3 16" />,
  warning: (
    <>
      <path d="M12 3.5L21 20H3z" />
      <path d="M12 9v5M12 17h.01" />
    </>
  ),
  check: <path d="M4.5 12.5l5 5 10-11" />,
  info: (
    <>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 11v5M12 8h.01" />
    </>
  ),
  panel: (
    <>
      <rect x="3" y="4" width="18" height="16" rx="1.5" />
      <path d="M9 4v16" />
    </>
  ),
  chevron: <path d="M9 6l6 6-6 6" />,
  pin: (
    <>
      <circle cx="12" cy="7" r="3" />
      <path d="M12 10v10" />
    </>
  ),
  layers: (
    <>
      <path d="M12 3l9 5-9 5-9-5z" />
      <path d="M3 12.5l9 5 9-5M3 16.5l9 5 9-5" />
    </>
  ),
  gauge: (
    <>
      <path d="M4 17a8 8 0 1116 0" />
      <path d="M12 17l4-5" />
      <path d="M6 17h12" />
    </>
  ),
  image: (
    <>
      <rect x="3.5" y="5" width="17" height="14" rx="1.5" />
      <circle cx="9" cy="10" r="1.6" />
      <path d="M4.5 17l5-5 4 4 2.5-2.5 3.5 3.5" />
    </>
  ),
};

export function Icon({
  name,
  size = 15,
  strokeWidth = 1.7,
}: {
  name: IconName;
  size?: number;
  strokeWidth?: number;
}) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      style={{ flex: "0 0 auto" }}
    >
      {PATHS[name]}
    </svg>
  );
}

export function Spinner({ size = 13 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" style={{ animation: "spin 0.9s linear infinite" }}>
      <style>{`@keyframes spin{to{transform:rotate(360deg)}}`}</style>
      <circle cx="12" cy="12" r="8.5" stroke="currentColor" strokeWidth="2.4" opacity="0.22" fill="none" />
      <path d="M20.5 12a8.5 8.5 0 00-8.5-8.5" stroke="currentColor" strokeWidth="2.4" fill="none" strokeLinecap="round" />
    </svg>
  );
}

export function Modal({
  title,
  children,
  onClose,
  footer,
  wide,
}: {
  title: string;
  children: React.ReactNode;
  onClose: () => void;
  footer?: React.ReactNode;
  wide?: boolean;
}) {
  return (
    <div className="modal-back" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className={`modal${wide ? " wide" : ""}`} role="dialog" aria-label={title}>
        <div className="modal-head">
          <span>{title}</span>
          <button className="btn ghost icon sm" onClick={onClose} aria-label="Close">
            <Icon name="x" size={14} />
          </button>
        </div>
        <div className="modal-body">{children}</div>
        {footer && <div className="modal-foot">{footer}</div>}
      </div>
    </div>
  );
}

export function Toasts() {
  const toast = useStore((s) => s.toast);
  if (!toast) return null;
  return (
    <div className="toasts">
      <div className={`toast ${toast.kind}`}>
        <Icon
          name={toast.kind === "error" ? "warning" : toast.kind === "success" ? "check" : "info"}
          size={15}
        />
        <div>{toast.message}</div>
      </div>
    </div>
  );
}

export function fmtV(v: number, digits = 2): string {
  if (!isFinite(v)) return "—";
  return `${v.toFixed(digits)} V`;
}

export function fmtPct(v: number): string {
  return `${Math.round(v * 100)}%`;
}
