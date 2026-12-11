import { useMemo, useRef, useState } from "react";
import { useStore } from "../store";
import { api } from "../api";
import type { City, RobotConfig } from "../types";

export function cityToText(c: City): string {
  const passages = [...c.passages]
    .map(([a, b]) => [Math.min(a, b), Math.max(a, b)] as [number, number])
    .sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const banks = [...c.banks].sort((a, b) => a.cell - b.cell);
  return [
    String(c.width),
    `${c.depot}${c.orientation}`,
    String(c.capacity),
    ...passages.map(([a, b]) => `${a}-${b}`),
    ...banks.map((b) => `${b.cell} ${b.volume} ${b.amount}`),
    ".",
    "",
  ].join("\n");
}

function cellCenter(city: City, cell: number, size: number): [number, number] {
  const col = ((cell - 1) % city.width) + 1;
  const row = Math.floor((cell - 1) / city.width) + 1;
  return [(col - 0.5) * size, (row - 0.5) * size];
}

export function RobotCanvas({ onEditCity }: { onEditCity: () => void }) {
  const project = useStore((s) => s.project);
  const snap = useStore((s) => s.snapshot);
  const [placeMode, setPlaceMode] = useState(false);
  const svgRef = useRef<SVGSVGElement | null>(null);
  const robot = snap?.robot;
  const cfg: RobotConfig | undefined = project?.robot;
  if (!cfg || !robot) {
    return (
      <div className="canvas-host">
        <div className="empty-robot">
          <h3>No robotics environment</h3>
          <p>Load the Smart Robot preset to get the official city, differential drive and sensors.</p>
          <button className="btn primary" onClick={() => void useStore.getState().loadSmartRobotPreset()}>
            Load Smart Robot preset
          </button>
        </div>
      </div>
    );
  }
  const city = cfg.city;
  const size = cfg.chassis.cell_size_mm;
  const world = city.width * size;
  const margin = 60;
  const vb = `${-margin} ${-margin} ${world + margin * 2} ${world + margin * 2}`;
  const routePoints = robot.mission.route_cells.map((c) => cellCenter(city, c, size));
  const trajectory = robot.trajectory.map(([x, y]) => [x, y] as [number, number]);
  const trail = trajectory.length > 1 ? trajectory.map(([x, y]) => `${x},${y}`).join(" ") : "";

  const mapClick = (e: React.MouseEvent<SVGSVGElement>) => {
    if (!placeMode || !svgRef.current) return;
    const pt = svgRef.current.createSVGPoint();
    pt.x = e.clientX;
    pt.y = e.clientY;
    const loc = pt.matrixTransform(svgRef.current.getScreenCTM()!.inverse());
    void api.robotPose(loc.x, loc.y, (robot.pose.heading_rad * 180) / Math.PI);
  };

  const statusClass =
    robot.mission.status === "success"
      ? "ok"
      : robot.mission.status === "failed"
        ? "err"
        : robot.mission.status === "suboptimal"
          ? "warn"
          : "";

  return (
    <div className="robot-page">
      <div className="robot-main">
        <div className="robot-toolbar">
          <span className="section-title">Smart Robot</span>
          <span className={`robot-badge ${statusClass}`}>
            {!snap?.running && (robot.mission.status === "running" || robot.mission.status === "waiting_for_planner")
              ? "idle"
              : robot.mission.status.replace(/_/g, " ")}
          </span>
          <div className="topbar-spacer" />
          <button className="btn sm" onClick={() => void api.robotControl(robot.paused ? "resume" : "pause")}>
            {robot.paused ? "Resume" : "Pause"}
          </button>
          <button className="btn sm" onClick={() => void api.robotControl("step")} disabled={!robot.paused}>
            Step
          </button>
          <button className="btn sm" onClick={() => void api.robotControl("reset")}>
            Reset
          </button>
          <label className="robot-speed" title="World time scale (I/O still runs in real time)">
            Speed
            <input
              type="range"
              min={0.1}
              max={3}
              step={0.1}
              value={robot.time_scale}
              onChange={(e) => void api.robotControl("speed", Number(e.target.value))}
            />
            <span className="mono">{robot.time_scale.toFixed(1)}×</span>
          </label>
          <button className={`btn sm${placeMode ? " primary" : ""}`} onClick={() => setPlaceMode(!placeMode)}>
            {placeMode ? "Click map…" : "Reposition"}
          </button>
          <button className="btn sm" onClick={onEditCity}>
            City editor
          </button>
        </div>

        <div className="robot-map-wrap">
          <svg
            ref={svgRef}
            className={`robot-map${placeMode ? " placing" : ""}`}
            viewBox={vb}
            onClick={mapClick}
            role="img"
            aria-label="Top-down robot simulation"
          >
            <defs>
              <pattern id="grid" width={size / 2} height={size / 2} patternUnits="userSpaceOnUse">
                <path d={`M ${size / 2} 0 L 0 0 0 ${size / 2}`} fill="none" stroke="#20262c" strokeWidth="1" />
              </pattern>
            </defs>
            <rect x={0} y={0} width={world} height={world} fill={rgb(cfg.floor_color)} />
            <rect x={0} y={0} width={world} height={world} fill="url(#grid)" />
            {/* roads */}
            {city.passages.map(([a, b], i) => {
              const [ax, ay] = cellCenter(city, a, size);
              const [bx, by] = cellCenter(city, b, size);
              return (
                <line
                  key={i}
                  x1={ax}
                  y1={ay}
                  x2={bx}
                  y2={by}
                  stroke={rgb(cfg.line_color)}
                  strokeWidth={cfg.chassis.line_width_mm}
                  strokeLinecap="round"
                />
              );
            })}
            {/* planned route */}
            {routePoints.length > 1 && (
              <polyline
                points={routePoints.map(([x, y]) => `${x},${y}`).join(" ")}
                fill="none"
                stroke="#57c4ff"
                strokeWidth={4}
                strokeDasharray="12 12"
                opacity={0.45}
              />
            )}
            {/* cells / banks / depot */}
            {Array.from({ length: city.width * city.width }, (_, i) => i + 1).map((cell) => {
              const [x, y] = cellCenter(city, cell, size);
              const bank = city.banks.find((b) => b.cell === cell);
              const isDepot = cell === city.depot;
              return (
                <g key={cell}>
                  {bank && (
                    <>
                      <circle cx={x} cy={y} r={cfg.chassis.marker_radius_mm} fill={rgb(cfg.bank_color)} opacity={0.9} />
                      <text x={x} y={y - 2} className="map-marker-label">
                        {bank.amount}
                      </text>
                      <text x={x} y={y + 10} className="map-marker-sub">
                        v{bank.volume}
                      </text>
                    </>
                  )}
                  {isDepot && (
                    <>
                      <circle cx={x} cy={y} r={cfg.chassis.marker_radius_mm} fill={rgb(cfg.depot_color)} opacity={0.92} />
                      <text x={x} y={y + 4} className="map-marker-label">
                        D
                      </text>
                    </>
                  )}
                  <text x={x - size / 2 + 8} y={y - size / 2 + 14} className="map-cell-label">
                    {cell}
                  </text>
                </g>
              );
            })}
            {/* trajectory */}
            {trail && <polyline points={trail} fill="none" stroke="#f0b64a" strokeWidth={3} opacity={0.85} />}
            {/* sensor footprints */}
            {robot.line_sensors.map((s, i) => (
              <g key={i}>
                <circle
                  cx={s.x_mm}
                  cy={s.y_mm}
                  r={10}
                  fill={s.on_line ? "#45d483" : "#656f7d"}
                  stroke="#0f1114"
                  strokeWidth={2}
                />
                <line
                  x1={robot.pose.x_mm}
                  y1={robot.pose.y_mm}
                  x2={s.x_mm}
                  y2={s.y_mm}
                  stroke="#45d483"
                  strokeWidth={1}
                  opacity={0.35}
                />
              </g>
            ))}
            <circle
              cx={robot.pose.x_mm + Math.cos(robot.pose.heading_rad) * cfg.chassis.sensor_forward_mm * 0.55}
              cy={robot.pose.y_mm + Math.sin(robot.pose.heading_rad) * cfg.chassis.sensor_forward_mm * 0.55}
              r={8}
              fill={rgb(robot.color.rgb)}
              stroke="#b79cff"
              strokeWidth={2}
            />
            {/* robot chassis */}
            <g transform={`translate(${robot.pose.x_mm} ${robot.pose.y_mm}) rotate(${(robot.pose.heading_rad * 180) / Math.PI})`}>
              <rect x={-65} y={-48} width={130} height={96} rx={12} fill="#2a3138" stroke="#8b95a3" strokeWidth={3} />
              <rect x={-30} y={-54} width={26} height={12} rx={4} fill="#15181c" />
              <rect x={8} y={-54} width={26} height={12} rx={4} fill="#15181c" />
              <rect x={-30} y={42} width={26} height={12} rx={4} fill="#15181c" />
              <rect x={8} y={42} width={26} height={12} rx={4} fill="#15181c" />
              <polygon points="50,0 28,-12 28,12" fill="#57c4ff" />
              <circle cx={0} cy={0} r={12} fill="#57c4ff" opacity={0.25} />
              <text x={0} y={4} textAnchor="middle" className="map-robot-label">
                {robot.pose.cell}
              </text>
            </g>
            {/* depot overlay for start marker */}
          </svg>
        </div>

        <div className="robot-faults">
          <label className="toggle">
            <input
              type="checkbox"
              checked={robot.faults.actuator_off}
              onChange={(e) => void api.robotControl("power", e.target.checked ? 1 : 0)}
            />
            Actuator power cut
          </label>
          <label className="toggle">
            <input
              type="checkbox"
              checked={robot.faults.line_loss}
              onChange={(e) => void api.robotControl("line_loss", e.target.checked ? 1 : 0)}
            />
            Lose all lines
          </label>
          <label className="robot-slider">
            Bias <input type="range" min={-25} max={25} step={1} value={robot.faults.line_bias_mm}
              onChange={(e) => void api.robotControl("line_bias", Number(e.target.value))} />
            <span className="mono">{robot.faults.line_bias_mm.toFixed(0)} mm</span>
          </label>
          <label className="robot-slider">
            Asym <input type="range" min={0.85} max={1.15} step={0.01} value={robot.faults.motor_asymmetry}
              onChange={(e) => void api.robotControl("motor_asymmetry", Number(e.target.value))} />
            <span className="mono">{robot.faults.motor_asymmetry.toFixed(2)}×</span>
          </label>
          <label className="robot-slider">
            Latency <input type="range" min={0} max={200} step={5} value={robot.faults.latency_ms}
              onChange={(e) => void api.robotControl("latency", Number(e.target.value))} />
            <span className="mono">{robot.faults.latency_ms.toFixed(0)} ms</span>
          </label>
          <label className="robot-slider">
            Slip <input type="range" min={0} max={0.5} step={0.01} value={robot.faults.slip}
              onChange={(e) => void api.robotControl("slip", Number(e.target.value))} />
            <span className="mono">{robot.faults.slip.toFixed(2)}</span>
          </label>
          <label className="toggle">
            <input
              type="checkbox"
              checked={robot.profile === "realistic"}
              onChange={(e) => void api.robotControl("profile", e.target.checked ? 1 : 0)}
            />
            Realistic noise
          </label>
        </div>
      </div>

      <aside className="robot-side">
        <RobotTelemetry />
      </aside>
    </div>
  );
}

function RobotTelemetry() {
  const snap = useStore((s) => s.snapshot);
  const project = useStore((s) => s.project);
  const robot = snap?.robot;
  if (!robot) return null;
  const cfg = project?.robot;
  const m = robot.mission;
  const lcd = snap?.components?.[cfg?.lcd ?? ""]?.lcd;
  const buzzer = snap?.components?.[cfg?.buzzer ?? ""]?.buzzer;
  const motors = cfg ? [snap?.components?.[cfg.left_motor]?.motor, snap?.components?.[cfg.right_motor]?.motor] : [];
  return (
    <>
      <div className="robot-panel">
        <div className="robot-panel-title">Mission</div>
        <div className="robot-grid">
          <span>Cell</span><b>{robot.pose.cell}</b>
          <span>Heading</span><b>{robot.pose.heading}</b>
          <span>Position</span><b>{robot.pose.x_mm.toFixed(0)}, {robot.pose.y_mm.toFixed(0)} mm</b>
          <span>Instruction</span><b>{m.current_instruction} <i>({m.current_index + 1}/{m.instructions.length})</i></b>
          <span>Collected</span><b>{m.amount} € · {m.volume}/{m.capacity} vol</b>
          <span>Oracle max</span><b>{m.max_amount} €</b>
          <span>Returned</span><b>{m.returned_to_depot ? "yes" : "no"}</b>
          <span>Plan / exec / total</span><b>{m.planning_ms} / {m.execution_ms} / {m.total_ms} ms</b>
        </div>
        <div className="dim" style={{ fontSize: 10, marginTop: 5 }}>{m.timing_source}</div>
        {m.errors.length > 0 && (
          <ul className="robot-errors">
            {m.errors.slice(-6).map((e, i) => <li key={i}>{e}</li>)}
          </ul>
        )}
        {m.optimal_sets.length > 0 && (
          <div className="dim" style={{ fontSize: 10, marginTop: 6 }}>
            Optimal sets: {m.optimal_sets.map((s) => `[${s.join(", ")}]`).join("  ")}
          </div>
        )}
      </div>

      <div className="robot-panel">
        <div className="robot-panel-title">Motors & power</div>
        <div className="motor-bars">
          {motors.map((mo, i) => (
            <div key={i} className="motor-bar">
              <span>{i ? "R" : "L"}</span>
              <div className="motor-track"><i style={{ width: `${Math.round((mo?.speed ?? 0) * 100)}%` }} /></div>
              <b className="mono">{mo?.direction === -1 ? "−" : mo?.direction === 1 ? "+" : "0"}{((mo?.voltage ?? 0)).toFixed(2)}V</b>
            </div>
          ))}
        </div>
        <div className="robot-grid">
          <span>Wheel L / R</span><b>{robot.wheels.left_mps.toFixed(3)} / {robot.wheels.right_mps.toFixed(3)} m/s</b>
          <span>Actuator</span><b className={robot.actuator_power ? "good" : "bad"}>{robot.actuator_power ? "powered" : "cut"}</b>
          <span>Battery</span><b>{robot.battery_v.toFixed(1)} V</b>
        </div>
      </div>

      <div className="robot-panel">
        <div className="robot-panel-title">Sensors</div>
        <div className="line-readings">
          {robot.line_sensors.map((s) => (
            <span key={s.id} className={`line-chip${s.on_line ? " on" : ""}`} title={`${s.x_mm.toFixed(0)}, ${s.y_mm.toFixed(0)}`}>
              {s.id}
            </span>
          ))}
        </div>
        <div className="color-read">
          <span className="color-swatch" style={{ background: rgb(robot.color.rgb) }} />
          <b>{robot.color.name}</b>
          <span className="mono">R{robot.color.red} G{robot.color.green} B{robot.color.blue}</span>
        </div>
        <div className="lcd-preview">{lcd?.text ?? "—"}</div>
        <div className="robot-grid">
          <span>Buzzer</span><b className={buzzer?.on ? "good" : ""}>{buzzer?.on ? "ON" : "off"}</b>
        </div>
      </div>

      <div className="robot-panel">
        <div className="robot-panel-title">Event timeline</div>
        <ol className="event-list">
          {m.beeps.slice(-5).map((b, i) => (
            <li key={`b${i}`} className={b.on_bank ? "good" : ""}>{b.ts_ms} ms · beep {b.on ? "on" : "off"} · {b.cell}</li>
          ))}
          {robot.events.slice(-4).map((e, i) => <li key={`e${i}`}>{e}</li>)}
        </ol>
      </div>
    </>
  );
}

function rgb(c: [number, number, number]): string {
  return `rgb(${c[0]},${c[1]},${c[2]})`;
}
