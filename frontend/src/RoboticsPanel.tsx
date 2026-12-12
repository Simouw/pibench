import { useStore } from "./store";
import type { LineSensorConfig, RobotConfig } from "./types";

function update(fn: (r: RobotConfig) => void) {
  useStore.getState().mutate((p) => {
    if (p.robot) fn(p.robot);
  }, { history: true });
}

function num(value: string): number {
  const n = Number(value);
  return Number.isFinite(n) ? n : 0;
}

function sensorRow(sensor: LineSensorConfig, index: number) {
  return (
    <div className="robot-config-row" key={index}>
      <div className="row">
        <input className="input" value={sensor.id} placeholder="id"
          onChange={(e) => update((r) => { r.line_sensors[index].id = e.target.value; })} style={{ width: 54 }} />
        <input className="input" value={sensor.component} placeholder="component"
          onChange={(e) => update((r) => { r.line_sensors[index].component = e.target.value; })} style={{ flex: 1 }} />
        <button className="btn ghost icon sm" title="Remove sensor"
          onClick={() => update((r) => { r.line_sensors.splice(index, 1); })}>×</button>
      </div>
      <div className="row">
        <label className="mini">off<input className="input" type="number" value={sensor.offset_mm}
          onChange={(e) => update((r) => { r.line_sensors[index].offset_mm = num(e.target.value); })} /></label>
        <label className="mini">fwd<input className="input" type="number" value={sensor.forward_mm}
          onChange={(e) => update((r) => { r.line_sensors[index].forward_mm = num(e.target.value); })} /></label>
        <label className="mini">sens<input className="input" type="number" value={sensor.sensitivity_mm}
          onChange={(e) => update((r) => { r.line_sensors[index].sensitivity_mm = num(e.target.value); })} /></label>
      </div>
      <label className="toggle">
        <input type="checkbox" checked={sensor.active_low}
          onChange={(e) => update((r) => { r.line_sensors[index].active_low = e.target.checked; })} />
        Active low
      </label>
    </div>
  );
}

export function RoboticsPanel() {
  const project = useStore((s) => s.project);
  const robot = project?.robot;
  if (!robot) {
    return (
      <div className="insp-section">
        <div className="section-title" style={{ marginBottom: 8 }}>Robotics sandbox</div>
        <div className="dim" style={{ fontSize: 11, lineHeight: 1.5 }}>
          Add an empty physical world and a differential-drive chassis. Nothing is assumed about the
          robot's task, sensors or environment.
        </div>
        <button className="btn sm" style={{ marginTop: 8 }} onClick={() => useStore.getState().enableRobot()}>
          Enable robotics sandbox
        </button>
      </div>
    );
  }

  return (
    <div className="insp-section">
      <div className="section-title" style={{ marginBottom: 8 }}>Robotics sandbox</div>
      <div className="row wrap" style={{ marginBottom: 8 }}>
        <button className="btn sm" onClick={() => useStore.getState().setView("robot")}>Robot view</button>
        <button className="btn sm danger" onClick={() => useStore.getState().disableRobot()}>Remove environment</button>
      </div>

      <div className="field">
        <label>Left motor instance</label>
        <input className="input" value={robot.left_motor}
          onChange={(e) => update((r) => { r.left_motor = e.target.value; })} />
      </div>
      <div className="field">
        <label>Right motor instance</label>
        <input className="input" value={robot.right_motor}
          onChange={(e) => update((r) => { r.right_motor = e.target.value; })} />
      </div>
      <div className="field">
        <label>Colour sensor (TCS3472)</label>
        <input className="input" value={robot.color_sensor} placeholder="e.g. TCS1"
          onChange={(e) => update((r) => { r.color_sensor = e.target.value; })} />
      </div>
      <div className="field">
        <label>Buzzer</label>
        <input className="input" value={robot.buzzer} placeholder="e.g. BZ1"
          onChange={(e) => update((r) => { r.buzzer = e.target.value; })} />
      </div>
      <div className="field">
        <label>LCD</label>
        <input className="input" value={robot.lcd} placeholder="e.g. LCD1"
          onChange={(e) => update((r) => { r.lcd = e.target.value; })} />
      </div>
      <div className="field">
        <label>Actuator power switch</label>
        <input className="input" value={robot.actuator_switch} placeholder="empty = always powered"
          onChange={(e) => update((r) => { r.actuator_switch = e.target.value; })} />
      </div>

      <div className="robot-panel-title" style={{ marginTop: 10 }}>Chassis</div>
      <div className="robot-form-grid">
        {([
          ["wheel_diameter_mm", "Wheel Ø mm"],
          ["wheelbase_mm", "Wheelbase mm"],
          ["max_speed_mps", "Max m/s"],
          ["acceleration_mps2", "Accel"],
          ["deceleration_mps2", "Decel"],
          ["motor_asymmetry", "Asymmetry"],
          ["sensor_forward_mm", "Sensor bar fwd"],
          ["sensor_span_mm", "Sensor span"],
        ] as const).map(([key, label]) => (
          <label key={key} className="mini">{label}
            <input className="input" type="number" step="any" value={robot.chassis[key]}
              onChange={(e) => update((r) => { r.chassis[key] = num(e.target.value); })} />
          </label>
        ))}
      </div>

      <div className="robot-panel-title" style={{ marginTop: 10 }}>Start pose</div>
      <div className="robot-form-grid">
        <label className="mini">X mm
          <input className="input" type="number" value={robot.start.x_mm}
            onChange={(e) => update((r) => { r.start.x_mm = num(e.target.value); })} />
        </label>
        <label className="mini">Y mm
          <input className="input" type="number" value={robot.start.y_mm}
            onChange={(e) => update((r) => { r.start.y_mm = num(e.target.value); })} />
        </label>
        <label className="mini">Heading°
          <input className="input" type="number" value={robot.start.heading_deg}
            onChange={(e) => update((r) => { r.start.heading_deg = num(e.target.value); })} />
        </label>
      </div>

      <div className="robot-panel-title" style={{ marginTop: 10 }}>Line sensors</div>
      {robot.line_sensors.map(sensorRow)}
      <button className="btn sm" onClick={() => update((r) => {
        const n = r.line_sensors.length;
        r.line_sensors.push({
          id: `S${n + 1}`,
          component: "",
          offset_mm: n === 0 ? 0 : n % 2 ? -60 : 60,
          forward_mm: 0,
          active_low: true,
          sensitivity_mm: 9,
          rotation_deg: 0,
        });
      })}>Add line sensor</button>

      <div className="robot-panel-title" style={{ marginTop: 10 }}>Simulation</div>
      <div className="field">
        <label>Profile</label>
        <select className="input" value={robot.profile}
          onChange={(e) => update((r) => { r.profile = e.target.value === "realistic" ? "realistic" : "deterministic"; })}>
          <option value="deterministic">Deterministic</option>
          <option value="realistic">Realistic noise</option>
        </select>
      </div>
      <div className="dim" style={{ fontSize: 10.5, lineHeight: 1.5 }}>
        World: {robot.scene.width_mm}×{robot.scene.height_mm} mm · {robot.scene.paths.length} paths ·{" "}
        {robot.scene.objects.length} objects. Edit the geometry in <b>Robot view → World editor</b>.
      </div>
    </div>
  );
}
