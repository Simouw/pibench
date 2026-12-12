export type Severity = "error" | "warning" | "info";

export interface Diagnostic {
  severity: Severity;
  code: string;
  message: string;
  hint?: string;
  component?: string;
  terminal?: string;
}

export interface Meta {
  name: string;
  description: string;
  created: string;
  modified: string;
}

export interface Instance {
  id: string;
  part: string;
  x: number;
  y: number;
  rotation: number;
  label: string;
  props: Record<string, number | string | boolean>;
}

export interface Endpoint {
  component: string;
  terminal: string;
}

export interface Wire {
  id: string;
  a: Endpoint;
  b: Endpoint;
  color: string;
  points: [number, number][];
}

export interface BuildConfig {
  mode: "auto" | "commands" | string;
  build_command: string;
  run_command: string;
  args: string[];
  stdin: string;
  workdir: string;
}

export interface SourceFiles {
  files: Record<string, string>;
  active: string;
  build?: BuildConfig;
}

export interface SimConfig {
  vdd: number;
  tick_ms: number;
  settle_iterations: number;
}

export interface UiState {
  zoom: number;
  pan: [number, number];
  editor_height?: number;
  sidebar_collapsed: boolean;
}

export interface SchematicPlacement {
  x: number;
  y: number;
  rotation: number;
}

export interface SchematicLayout {
  components: Record<string, SchematicPlacement>;
  wires: Record<string, [number, number][]>;
  zoom: number;
  pan: [number, number];
  net_labels: Record<string, string>;
}

export interface BlockPort {
  id: string;
  label: string;
  internal_component: string;
  internal_terminal: string;
}

export interface BlockDef {
  id: string;
  name: string;
  description: string;
  width: number;
  height: number;
  terminals: BlockPort[];
  components: Instance[];
  wires: Wire[];
  schematic?: SchematicLayout;
  pin_directions?: Record<string, string>;
}

export interface Project {
  format: string;
  version: number;
  meta: Meta;
  board?: { model: string };
  components: Instance[];
  wires: Wire[];
  source: SourceFiles;
  sim: SimConfig;
  ui: UiState;
  blocks: BlockDef[];
  schematic?: SchematicLayout;
  robot?: RobotConfig;
}

/* ------------------------------------------------------------- robotics */

export interface PathObject {
  id: string;
  label: string;
  points: [number, number][];
  width_mm: number;
  color: [number, number, number];
  detectable: boolean;
}

export type ObjectShape =
  | { kind: "circle"; radius_mm: number }
  | { kind: "rect"; width_mm: number; height_mm: number; rotation_deg?: number };

export interface SceneObject {
  id: string;
  label: string;
  x_mm: number;
  y_mm: number;
  shape: ObjectShape;
  color: [number, number, number];
  layer: number;
  surface: string;
}

export interface Scene {
  width_mm: number;
  height_mm: number;
  background: [number, number, number];
  paths: PathObject[];
  objects: SceneObject[];
}

export interface ChassisConfig {
  wheel_diameter_mm: number;
  wheelbase_mm: number;
  max_speed_mps: number;
  acceleration_mps2: number;
  deceleration_mps2: number;
  motor_asymmetry: number;
  sensor_forward_mm: number;
  sensor_span_mm: number;
}

export interface LineSensorConfig {
  id: string;
  component: string;
  offset_mm: number;
  forward_mm: number;
  active_low: boolean;
  sensitivity_mm: number;
  rotation_deg?: number;
}

export interface StartPose {
  x_mm: number;
  y_mm: number;
  heading_deg: number;
}

export interface RobotConfig {
  enabled: boolean;
  scene: Scene;
  left_motor: string;
  right_motor: string;
  line_sensors: LineSensorConfig[];
  color_sensor: string;
  color_sensor_offset_mm: number;
  color_sensor_forward_mm: number;
  buzzer: string;
  lcd: string;
  actuator_switch: string;
  chassis: ChassisConfig;
  profile: "deterministic" | "realistic";
  start: StartPose;
}

export function defaultRobotConfig(): RobotConfig {
  return {
    enabled: true,
    scene: {
      width_mm: 1200,
      height_mm: 800,
      background: [236, 236, 231],
      paths: [],
      objects: [],
    },
    left_motor: "M_left",
    right_motor: "M_right",
    line_sensors: [],
    color_sensor: "",
    color_sensor_offset_mm: 0,
    color_sensor_forward_mm: 0,
    buzzer: "",
    lcd: "",
    actuator_switch: "",
    chassis: {
      wheel_diameter_mm: 65,
      wheelbase_mm: 120,
      max_speed_mps: 0.32,
      acceleration_mps2: 0.9,
      deceleration_mps2: 1.4,
      motor_asymmetry: 1,
      sensor_forward_mm: 32,
      sensor_span_mm: 60,
    },
    profile: "deterministic",
    start: { x_mm: 200, y_mm: 400, heading_deg: 0 },
  };
}

export interface Pose {
  x_mm: number;
  y_mm: number;
  heading_rad: number;
}

export interface WheelState {
  left_mps: number;
  right_mps: number;
  target_left_mps: number;
  target_right_mps: number;
  left_pwm: number;
  right_pwm: number;
}

export interface Surface {
  kind: string;
  label: string;
  rgb: [number, number, number];
  on_line: boolean;
  on_marker: boolean;
  finish: string;
}

export interface LineReading {
  id: string;
  component: string;
  x_mm: number;
  y_mm: number;
  on_line: boolean;
  level: boolean;
  rotation_deg?: number;
  surface: Surface;
}

export interface ColorReading {
  rgb: [number, number, number];
  clear: number;
  red: number;
  green: number;
  blue: number;
  name: string;
  surface: Surface;
}

export interface BeepEvent {
  ts_ms: number;
  on: boolean;
  x_mm: number;
  y_mm: number;
}

export interface FaultConfig {
  line_loss: boolean;
  line_bias_mm: number;
  motor_asymmetry: number;
  actuator_off: boolean;
  latency_ms: number;
  slip: number;
}

export interface RobotSnapshot {
  pose: Pose;
  wheels: WheelState;
  line_sensors: LineReading[];
  color: ColorReading;
  trajectory: [number, number][];
  paused: boolean;
  time_scale: number;
  actuator_power: boolean;
  battery_v: number;
  faults: FaultConfig;
  beeps: BeepEvent[];
  events: string[];
  sim_time_ms: number;
  profile: string;
}

export interface Terminal {
  id: string;
  label: string;
  name: string;
  x: number;
  y: number;
  kind: "pin" | "hole" | "hidden";
}

export interface SimSpec {
  model: string;
  params: Record<string, number | string | boolean>;
}

export interface SourceInfo {
  provider?: string;
  part_file?: string;
  author?: string;
  license?: string;
  url?: string;
}

export interface ComponentManifest {
  id: string;
  name: string;
  category: string;
  keywords: string[];
  description: string;
  image: string;
  width: number;
  height: number;
  body?: [number, number];
  terminals: Terminal[];
  buses: string[][];
  sim: SimSpec | null;
  properties: Record<string, string>;
  source?: SourceInfo;
  pin_types?: Record<string, string>;
  parameters?: {
    key: string;
    label: string;
    kind: string;
    default: number | string | boolean;
    unit?: string;
    min?: number;
    max?: number;
    choices?: string[];
  }[];
  schematic?: {
    shape?: string;
    width?: number;
    height?: number;
    label?: string;
  };
  capability?: string;
}

export interface LibraryIndex {
  format: string;
  version: number;
  generated_by: string;
  components: {
    id: string;
    name: string;
    category: string;
    keywords: string[];
    image: string;
    simulatable: boolean;
    path: string;
  }[];
}

export interface PinPwm {
  enabled: boolean;
  duty: number;
  frequency: number;
  range: number;
  clock: number;
  channel: number | null;
}

export interface PinSnapshot {
  phys: number;
  bcm: number;
  wpi: number;
  label: string;
  function: string;
  mode: number;
  mode_name: string;
  level: string;
  level_value: number;
  voltage: number;
  pull: string;
  connected: boolean;
  isr: string | null;
  pwm: PinPwm;
}

export interface CapState {
  voltage: number;
  charge_c: number;
}

export interface DiodeState {
  voltage: number;
  current_ma: number;
}

export interface PotState {
  position: number;
  resistance_ohm: number;
}

export interface AnalogTrace {
  net: number;
  points: [number, number][];
}

export interface LedState {
  on: boolean;
  brightness: number;
  current_ma: number;
  voltage: number;
  duty: number;
}

export interface MotorState {
  speed: number;
  direction: number;
  voltage: number;
  current_ma: number;
}

export interface DriverOutputs {
  out1: number;
  out2: number;
  out3: number;
  out4: number;
  driving: [boolean, boolean, boolean, boolean];
  supply_ok: boolean;
  vm_v: number;
}

export interface DigitalReport {
  value?: number;
  bits?: number[];
  segments?: boolean[];
  text?: string;
  clock_hz?: number;
  outputs: (boolean | null)[];
}

export interface ProtocolReport {
  kind: string;
  text?: string;
  value?: number;
  values?: number[];
  address?: number;
  detail?: string;
  pixels?: string;
  width?: number;
  height?: number;
  inverted?: boolean;
  seg_remap?: boolean;
  com_scan_dec?: boolean;
}

export interface OneWireReport {
  kind: string;
  rom: string;
  temperature_c: number;
  ambient_c: number;
  resolution: number;
  scratchpad: number[];
  crc_ok: boolean;
  powered: boolean;
  phase: string;
  command: string;
  conversion_ms: number;
  converting: boolean;
  devices: number;
}

export interface SensorState {
  kind: string;
  value: number;
  unit: string;
  resistance_ohm: number;
}

export interface ServoState {
  angle: number;
  pulse_ms: number;
  powered: boolean;
}

export interface BuzzerState {
  on: boolean;
  frequency: number;
  voltage: number;
}

export interface RotaryState {
  a: boolean;
  b: boolean;
  position: number;
}

export interface StepperState {
  energized: boolean[];
  position: number;
  angle: number;
}

export interface InductorState {
  current_ma: number;
}

export interface ComponentState {
  led?: LedState;
  motor?: MotorState;
  pressed?: boolean;
  position?: number;
  driver?: DriverOutputs;
  capacitor?: CapState;
  diode?: DiodeState;
  pot?: PotState;
  digital?: DigitalReport;
  protocol?: ProtocolReport;
  one_wire?: OneWireReport;
  sensor?: SensorState;
  servo?: ServoState;
  buzzer?: BuzzerState;
  rotary?: RotaryState;
  stepper?: StepperState;
  inductor?: InductorState;
  line_sensor?: { on_line: boolean; level: boolean; surface: string };
  lcd?: { text: string; cursor: number; display_on: boolean; entry_inc: boolean; four_bit: boolean };
}

export interface NetInfo {
  id: number;
  voltage: number;
  duty: number;
  members: number;
  drivers: string[];
}

export interface AnalyzerEdge {
  ts_us: number;
  pin: number;
  level: number;
}

export interface Snapshot {
  revision: number;
  sim_time_us: number;
  running: boolean;
  numbering: string | null;
  vdd: number;
  pins: PinSnapshot[];
  components: Record<string, ComponentState>;
  nets: NetInfo[];
  net_of: Record<string, number>;
  diagnostics: Diagnostic[];
  analyzer: AnalyzerEdge[];
  analyzer_window_us: number;
  scope: string[];
  analog: boolean;
  analog_available: boolean;
  analog_error?: string;
  analog_traces: AnalogTrace[];
  robot?: RobotSnapshot;
}

export interface BuildDiagnostic {
  file: string;
  line: number;
  column: number;
  severity: Severity;
  message: string;
  code?: string;
}

export interface BuildOutput {
  ok: boolean;
  stdout: string;
  stderr: string;
  diagnostics: BuildDiagnostic[];
  duration_ms: number;
  command: string;
}

export type RunPhase =
  | "idle"
  | "compiling"
  | "starting"
  | "running"
  | "exited"
  | "failed"
  | "stopped";

export interface RunStatus {
  phase: RunPhase;
  exit_code: number | null;
  signal: number | null;
  message: string;
  build_ok: boolean;
  duration_ms: number;
  build?: BuildOutput;
}

export interface LogLine {
  id: number;
  stream: string;
  line: string;
  ts_us: number;
}

export interface ProjectMeta {
  id: string;
  name: string;
  description: string;
  modified: string;
  components: number;
  bytes: number;
}

export interface Measurement {
  mode: string;
  value: number;
  unit: string;
  detail: string;
  valid: boolean;
}

export type DockTab =
  | "code"
  | "console"
  | "gpio"
  | "scope"
  | "analyzer"
  | "meter"
  | "uart"
  | "problems";
export type RightTab = "inspector" | "project";
export type EditorView = "breadboard" | "schematic" | "robot";
