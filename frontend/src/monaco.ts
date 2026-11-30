import * as monaco from "monaco-editor";
import EditorWorker from "monaco-editor/esm/vs/editor/editor.worker?worker";
import { loader } from "@monaco-editor/react";

// Only the core editor worker is needed: C/C++ highlighting is declarative.
(self as any).MonacoEnvironment = {
  getWorker: () => new EditorWorker(),
};

loader.config({ monaco });

monaco.editor.defineTheme("pibench", {
  base: "vs-dark",
  inherit: true,
  rules: [
    { token: "comment", foreground: "5f6b78", fontStyle: "italic" },
    { token: "keyword", foreground: "7cc7ff" },
    { token: "string", foreground: "9ce3a8" },
    { token: "number", foreground: "e8c07d" },
    { token: "type", foreground: "c6a8ff" },
    { token: "identifier", foreground: "d8e0ea" },
    { token: "delimiter", foreground: "8d97a5" },
  ],
  colors: {
    "editor.background": "#14171b",
    "editor.foreground": "#d8e0ea",
    "editorLineNumber.foreground": "#4d5661",
    "editorLineNumber.activeForeground": "#9fb0c2",
    "editor.selectionBackground": "#24455a",
    "editor.inactiveSelectionBackground": "#1e3646",
    "editor.lineHighlightBackground": "#191d22",
    "editorCursor.foreground": "#57c4ff",
    "editorIndentGuide.background1": "#232a32",
    "editorIndentGuide.activeBackground1": "#39424d",
    "editorGutter.background": "#14171b",
    "editorWidget.background": "#1a1e23",
    "editorWidget.border": "#2a3038",
    "editorSuggestWidget.background": "#1a1e23",
    "editorSuggestWidget.selectedBackground": "#24323d",
    "scrollbarSlider.background": "#2c333b66",
    "scrollbarSlider.hoverBackground": "#3a434d99",
  },
});

const KEY = "pibench.monaco.view";

export function installMonaco() {
  // nothing: importing this module installs the worker + theme
}

export function saveViewState(view: monaco.editor.ICodeEditorViewState | null) {
  try {
    if (view) localStorage.setItem(KEY, JSON.stringify(view));
  } catch {
    /* ignore */
  }
}

export function loadViewState(): monaco.editor.ICodeEditorViewState | null {
  try {
    const raw = localStorage.getItem(KEY);
    return raw ? (JSON.parse(raw) as monaco.editor.ICodeEditorViewState) : null;
  } catch {
    return null;
  }
}

export { monaco };
