import { useMemo, useState } from "react";
import { useStore } from "./store";
import { api } from "./api";
import { Modal } from "./ui";
import type { City, Orientation } from "./types";
import { cityToText } from "./canvas/RobotCanvas";

type Tool = "road" | "bank" | "depot" | "erase";

function cloneCity(c: City): City {
  return JSON.parse(JSON.stringify(c));
}

function cellCenter(city: City, cell: number, size: number): [number, number] {
  const col = ((cell - 1) % city.width) + 1;
  const row = Math.floor((cell - 1) / city.width) + 1;
  return [(col - 0.5) * size, (row - 0.5) * size];
}

export function CityEditor({ onClose }: { onClose: () => void }) {
  const project = useStore((s) => s.project);
  const initial = project?.robot?.city;
  const [city, setCity] = useState<City>(() => cloneCity(initial ?? { width: 5, depot: 6, orientation: "S", capacity: 8, passages: [], banks: [] }));
  const [tool, setTool] = useState<Tool>("road");
  const [selected, setSelected] = useState<number | null>(null);
  const [mode, setMode] = useState<"visual" | "text">("visual");
  const [text, setText] = useState(() => cityToText(initial ?? city));
  const [errors, setErrors] = useState<string[]>([]);
  const [oracle, setOracle] = useState<number | null>(null);
  const [size, setSize] = useState(46);

  const maxCells = city.width * city.width;
  const bank = selected ? city.banks.find((b) => b.cell === selected) : undefined;

  const validate = (c: City): string[] => {
    const out: string[] = [];
    if (!Number.isInteger(c.width) || c.width < 1 || c.width > 12) out.push("Width must be 1–12 for the visual editor.");
    if (c.depot < 1 || c.depot > c.width * c.width) out.push("Depot cell is outside the grid.");
    if (c.capacity < 1) out.push("Capacity must be at least 1.");
    for (const [a, b] of c.passages) {
      const da = Math.abs(a - b);
      const sameRow = Math.floor((a - 1) / c.width) === Math.floor((b - 1) / c.width);
      if (!((da === 1 && sameRow) || da === c.width)) out.push(`Passage ${a}-${b} is not between adjacent cells.`);
    }
    if (c.banks.some((b) => b.cell === c.depot)) out.push("A bank cannot share the depot cell.");
    for (const b of c.banks) {
      if (b.volume < 0 || b.amount < 0) out.push(`Bank ${b.cell} has a negative volume or amount.`);
    }
    return out;
  };

  const set = (fn: (c: City) => void) => {
    const next = cloneCity(city);
    fn(next);
    setCity(next);
    setErrors(validate(next));
  };

  const clickCell = (cell: number) => {
    if (tool === "depot") {
      setSelected(cell);
      set((c) => { c.depot = cell; c.banks = c.banks.filter((b) => b.cell !== cell); });
      return;
    }
    if (tool === "bank") {
      setSelected(cell);
      set((c) => {
        if (cell === c.depot || c.banks.some((b) => b.cell === cell)) return;
        c.banks.push({ cell, volume: 1, amount: 10 });
      });
      return;
    }
    if (tool === "erase") {
      setSelected(cell);
      set((c) => {
        c.banks = c.banks.filter((b) => b.cell !== cell);
        c.passages = c.passages.filter(([a, b]) => a !== cell && b !== cell);
      });
      return;
    }
    // Road: first click selects, second click on an adjacent cell toggles the
    // bidirectional passage.
    if (selected === null) {
      setSelected(cell);
      return;
    }
    if (selected === cell) {
      setSelected(null);
      return;
    }
    const da = Math.abs(selected - cell);
    const sameRow = Math.floor((selected - 1) / city.width) === Math.floor((cell - 1) / city.width);
    if (!((da === 1 && sameRow) || da === city.width)) {
      setErrors([`Cells ${selected} and ${cell} are not adjacent.`]);
      setSelected(cell);
      return;
    }
    set((c) => {
      const i = c.passages.findIndex(([a, b]) => (a === selected && b === cell) || (a === cell && b === selected));
      if (i >= 0) c.passages.splice(i, 1);
      else c.passages.push([Math.min(selected, cell), Math.max(selected, cell)]);
    });
    setSelected(cell);
  };

  const changeWidth = (w: number) => {
    const width = Math.max(1, Math.min(12, Math.round(w) || 1));
    set((c) => {
      c.width = width;
      c.depot = Math.min(c.depot, width * width);
      c.passages = c.passages.filter(([a, b]) => a <= width * width && b <= width * width);
      c.banks = c.banks.filter((b) => b.cell <= width * width && b.cell !== c.depot);
    });
    setSelected(null);
  };

  const parseText = async () => {
    const res = await api.cityParse(text);
    if (!res.ok || !res.city) {
      setErrors(res.errors);
      setOracle(null);
      return;
    }
    setCity(res.city);
    setErrors([]);
    setOracle(res.oracle?.max_amount ?? null);
  };

  const loadOfficial = () => {
    // Parse via the server to keep the Rust parser as the single source of
    // truth for the official instance.
    void api
      .cityParse(
        "5\n6S\n8\n" +
          [
            [1, 2], [1, 6], [2, 3], [2, 7], [3, 4], [4, 5], [5, 10], [6, 7], [6, 11], [7, 8],
            [8, 13], [9, 10], [9, 14], [10, 15], [11, 16], [11, 12], [12, 17], [12, 13],
            [13, 14], [14, 19], [15, 20], [16, 21], [17, 22], [18, 19], [18, 23], [19, 20],
            [20, 25], [21, 22], [22, 23], [23, 24], [24, 25],
          ]
            .map(([a, b]) => `${a}-${b}`)
            .join("\n") +
          "\n11 3 30\n13 4 70\n18 1 15\n20 2 50\n22 3 50\n.\n"
      )
      .then((res) => {
        if (res.city) {
          setCity(res.city);
          setText(cityToText(res.city));
          setErrors([]);
          setOracle(res.oracle?.max_amount ?? null);
        }
      });
  };

  const save = () => {
    const errs = validate(city);
    if (errs.length) {
      setErrors(errs);
      return;
    }
    useStore.getState().mutate(
      (p) => {
        if (!p.robot) return;
        p.robot.city = city;
      },
      { history: true }
    );
    onClose();
  };

  const passageLines = useMemo(
    () =>
      city.passages.map(([a, b], i) => {
        const [ax, ay] = cellCenter(city, a, size);
        const [bx, by] = cellCenter(city, b, size);
        return <line key={i} x1={ax} y1={ay} x2={bx} y2={by} stroke="#16181c" strokeWidth={10} strokeLinecap="round" />;
      }),
    [city, size]
  );

  return (
    <Modal
      title="City editor"
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>Cancel</button>
          <button className="btn" onClick={loadOfficial}>Official example</button>
          <button className="btn primary" onClick={save} disabled={errors.length > 0}>Apply to project</button>
        </>
      }
      wide
    >
      <div className="city-editor">
        <div className="segmented">
          <button className={`view-tab${mode === "visual" ? " active" : ""}`} onClick={() => { setMode("visual"); setText(cityToText(city)); }}>Visual</button>
          <button className={`view-tab${mode === "text" ? " active" : ""}`} onClick={() => { setMode("text"); setText(cityToText(city)); }}>Official text</button>
        </div>

        {mode === "visual" ? (
          <div className="city-visual">
            <div className="city-form">
              <label>Width <input className="input" type="number" min={1} max={12} value={city.width} onChange={(e) => changeWidth(Number(e.target.value))} /></label>
              <label>Depot cell <input className="input" type="number" min={1} max={maxCells} value={city.depot} onChange={(e) => set((c) => { c.depot = Math.max(1, Math.min(maxCells, Number(e.target.value) || 1)); c.banks = c.banks.filter((b) => b.cell !== c.depot); })} /></label>
              <label>Initial heading
                <select className="input" value={city.orientation} onChange={(e) => set((c) => { c.orientation = e.target.value as Orientation; })}>
                  <option value="N">North</option><option value="E">East</option><option value="S">South</option><option value="O">West</option>
                </select>
              </label>
              <label>Capacity <input className="input" type="number" min={1} value={city.capacity} onChange={(e) => set((c) => { c.capacity = Math.max(1, Number(e.target.value) || 1); })} /></label>
            </div>
            <div className="city-tools">
              {(["road", "bank", "depot", "erase"] as Tool[]).map((t) => (
                <button key={t} className={`btn sm${tool === t ? " primary" : ""}`} onClick={() => setTool(t)}>{t}</button>
              ))}
              <span className="dim">{tool === "road" ? "Click a cell, then an adjacent cell to add/remove a road." : tool === "bank" ? "Click a cell to place a bank." : tool === "depot" ? "Click a cell to move the depot." : "Click a cell to erase its bank and roads."}</span>
            </div>
            <div className="city-canvas" style={{ width: city.width * size + 8, height: city.width * size + 8 }}>
              <svg width={city.width * size} height={city.width * size} style={{ position: "absolute", left: 4, top: 4 }}>
                {passageLines}
              </svg>
              {Array.from({ length: maxCells }, (_, i) => i + 1).map((cell) => {
                const col = ((cell - 1) % city.width) + 1;
                const row = Math.floor((cell - 1) / city.width) + 1;
                const b = city.banks.find((x) => x.cell === cell);
                return (
                  <button
                    key={cell}
                    className={`city-cell${selected === cell ? " selected" : ""}${cell === city.depot ? " depot" : ""}${b ? " bank" : ""}`}
                    style={{ left: (col - 1) * size + 4, top: (row - 1) * size + 4, width: size, height: size }}
                    onClick={() => clickCell(cell)}
                  >
                    <span className="city-cell-no">{cell}</span>
                    {b && <span className="city-bank">{b.amount}€<br />v{b.volume}</span>}
                    {cell === city.depot && <span className="city-depot">D</span>}
                  </button>
                );
              })}
            </div>
            <div className="city-side">
              <div className="robot-panel-title">Banks</div>
              {selected && bank ? (
                <div className="city-bank-form">
                  <div>Cell {bank.cell}</div>
                  <label>Volume <input className="input" type="number" min={0} value={bank.volume} onChange={(e) => set((c) => { const b = c.banks.find((x) => x.cell === selected); if (b) b.volume = Math.max(0, Number(e.target.value) || 0); })} /></label>
                  <label>Amount <input className="input" type="number" min={0} value={bank.amount} onChange={(e) => set((c) => { const b = c.banks.find((x) => x.cell === selected); if (b) b.amount = Math.max(0, Number(e.target.value) || 0); })} /></label>
                  <button className="btn sm" onClick={() => set((c) => { c.banks = c.banks.filter((b) => b.cell !== selected); })}>Remove bank</button>
                </div>
              ) : (
                <div className="dim">Select a bank cell to edit volume and amount.</div>
              )}
              <div className="robot-panel-title" style={{ marginTop: 12 }}>Roads ({city.passages.length})</div>
              <div className="city-road-list">
                {city.passages.map(([a, b], i) => (
                  <span key={i} className="city-road-chip">{a}–{b}<button onClick={() => set((c) => { c.passages.splice(i, 1); })}>×</button></span>
                ))}
              </div>
              <label className="robot-slider">Cell size <input type="range" min={30} max={64} value={size} onChange={(e) => setSize(Number(e.target.value))} /></label>
            </div>
          </div>
        ) : (
          <div className="city-text">
            <textarea className="input code-area" spellCheck={false} value={text} onChange={(e) => setText(e.target.value)} />
            <div className="row-actions">
              <button className="btn" onClick={() => void parseText()}>Validate & load</button>
              {oracle !== null && <span className="good">Oracle max amount: {oracle}</span>}
            </div>
          </div>
        )}

        {errors.length > 0 && (
          <ul className="robot-errors">
            {errors.map((e, i) => <li key={i}>{e}</li>)}
          </ul>
        )}
      </div>
    </Modal>
  );
}
