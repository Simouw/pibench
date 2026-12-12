import { useRef, useState } from "react";
import { useStore } from "../store";
import { api } from "../api";
import type { RobotConfig } from "../types";

export function RobotCanvas({ onEditScene }: { onEditScene: () => void }) {
  const project = useStore((s) => s.project);
  const snap = useStore((s) => s.snapshot);
  const [placeMode, setPlaceMode] = useState(false);
  const svgRef = useRef<SVGSVGElement | null>(null);
  const cfg: RobotConfig | undefined = project?.robot;
  const robot = snap?.robot;

  if (!cfg) {
    return (
      <div className="canvas-host">
        <div className="empty-robot">
          <h3>No robotics environment</h3>
          <p>
            Start from an empty physical world, draw paths and coloured objects, then connect the
            robot hardware in the breadboard or schematic view.
          </p>
          <button className="btn primary" onClick={() => useStore.getState().enableRobot()}>
            Enable robotics sandbox
          </button>
        </div>
      </div>
    );
  }

  if (!robot) {
    return (
      <div className="canvas-host">
        <div className="empty-robot">
          <h3>Robotics environment ready</h3>
          <p>The physical world and chassis will appear when the simulation starts.</p>
          <button className="btn" onClick={onEditScene}>Open world editor</button>
        </div>
      </div>
    );
  }

  const scene = cfg.scene;
  const width = Math.max(1, scene.width_mm);
  const height = Math.max(1, scene.height_mm);
  const margin = 60;
  const vb = `${-margin} ${-margin} ${width + margin * 2} ${height + margin * 2}`;
  const trail = robot.trajectory.map(([x, y]) => `${x},${y}`).join(" ");

  const mapClick = (e: React.MouseEvent<SVGSVGElement>) => {
    if (!placeMode || !svgRef.current) return;
    const pt = svgRef.current.createSVGPoint();
    pt.x = e.clientX;
    pt.y = e.clientY;
    const loc = pt.matrixTransform(svgRef.current.getScreenCTM()!.inverse());
    void api.robotPose(loc.x, loc.y, (robot.pose.heading_rad * 180) / Math.PI);
  };

  return (
    <div className="robot-page">
      <div className="robot-main">
        <div className="robot-toolbar">
          <span className="section-title">Robotics sandbox</span>
          <span className={`robot-badge ${snap?.running ? "ok" : ""}`}>
            {snap?.running ? "running" : "idle"}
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
          <button className="btn sm" onClick={onEditScene}>
            World editor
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
            <rect x={0} y={0} width={width} height={height} fill={rgb(scene.background)} />
            {scene.paths.map((p, i) => (
              <polyline
                key={p.id || i}
                points={p.points.map(([x, y]) => `${x},${y}`).join(" ")}
                fill="none"
                stroke={rgb(p.color)}
                strokeWidth={p.width_mm}
                strokeLinecap="round"
                strokeLinejoin="round"
                opacity={p.detectable ? 1 : 0.35}
              />
            ))}
            {scene.objects.map((o, i) => (
              <g key={o.id || i}>
                {o.shape.kind === "circle" ? (
                  <circle cx={o.x_mm} cy={o.y_mm} r={o.shape.radius_mm} fill={rgb(o.color)} opacity={0.92} />
                ) : (
                  <rect
                    x={o.x_mm - o.shape.width_mm / 2}
                    y={o.y_mm - o.shape.height_mm / 2}
                    width={o.shape.width_mm}
                    height={o.shape.height_mm}
                    fill={rgb(o.color)}
                    opacity={0.92}
                    transform={`rotate(${o.shape.rotation_deg ?? 0} ${o.x_mm} ${o.y_mm})`}
                  />
                )}
              </g>
            ))}
            {trail && <polyline points={trail} fill="none" stroke="#f0b64a" strokeWidth={3} opacity={0.85} />}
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
            <g transform={`translate(${robot.pose.x_mm} ${robot.pose.y_mm}) rotate(${(robot.pose.heading_rad * 180) / Math.PI})`}>
              <rect x={-65} y={-48} width={130} height={96} rx={12} fill="#2a3138" stroke="#8b95a3" strokeWidth={3} />
              <rect x={-30} y={-54} width={26} height={12} rx={4} fill="#15181c" />
              <rect x={8} y={-54} width={26} height={12} rx={4} fill="#15181c" />
              <rect x={-30} y={42} width={26} height={12} rx={4} fill="#15181c" />
              <rect x={8} y={42} width={26} height={12} rx={4} fill="#15181c" />
              <polygon points="50,0 28,-12 28,12" fill="#57c4ff" />
              <circle cx={0} cy={0} r={12} fill="#57c4ff" opacity={0.25} />
            </g>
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
  const lcd = snap?.components?.[cfg?.lcd ?? ""]?.lcd;
  const buzzer = snap?.components?.[cfg?.buzzer ?? ""]?.buzzer;
  const motors = cfg ? [snap?.components?.[cfg.left_motor]?.motor, snap?.components?.[cfg.right_motor]?.motor] : [];
  return (
    <>
      <div className="robot-panel">
        <div className="robot-panel-title">Pose</div>
        <div className="robot-grid">
          <span>Position</span><b>{robot.pose.x_mm.toFixed(0)}, {robot.pose.y_mm.toFixed(0)} mm</b>
          <span>Heading</span><b>{((robot.pose.heading_rad * 180) / Math.PI).toFixed(1)}°</b>
          <span>Sim time</span><b>{(robot.sim_time_ms / 1000).toFixed(1)} s</b>
        </div>
      </div>

      <div className="robot-panel">
        <div className="robot-panel-title">Motors &amp; power</div>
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
            <span key={s.id} className={`line-chip${s.on_line ? " on" : ""}`} title={`${s.x_mm.toFixed(0)}, ${s.y_mm.toFixed(0)} · ${s.surface.kind}`}>
              {s.id}
            </span>
          ))}
          {robot.line_sensors.length === 0 && <span className="dim">No line sensors configured.</span>}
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
          {robot.beeps.slice(-5).map((b, i) => (
            <li key={`b${i}`} className={b.on ? "good" : ""}>{b.ts_ms} ms · buzzer {b.on ? "on" : "off"} · ({b.x_mm.toFixed(0)}, {b.y_mm.toFixed(0)})</li>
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
