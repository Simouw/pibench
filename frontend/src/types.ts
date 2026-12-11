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

export type Orientation = "N" | "E" | "S" | "O";

export interface CityBank {
  cell: number;
  volume: number;
  amount: number;
}

export interface City {
  width: number;
  depot: number;
  orientation: Orientation;
  capacity: number;
  passages: [number, number][];
  banks: CityBank[];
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
  line_width_mm: number;
  cell_size_mm: number;
  marker_radius_mm: number;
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

export interface RobotConfig {
  enabled: boolean;
  city: City;
  left_motor: string;
  right_motor: string;
  line_sensors: LineSensorConfig[];
  color_sensor: string;
  buzzer: string;
  lcd: string;
  actuator_switch: string;
  chassis: ChassisConfig;
  profile: "deterministic" | "realistic";
  start_cell: number;
  start_orientation: Orientation | null;
  bank_color: [number, number, number];
  depot_color: [number, number, number];
  floor_color: [number, number, number];
  line_color: [number, number, number];
  max_mission_s: number;
}

export interface Pose {
  x_mm: number;
  y_mm: number;
  heading_rad: number;
  cell: number;
  heading: Orientation;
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
  rgb: [number, number, number];
  cell: number;
  on_line: boolean;
  on_marker: boolean;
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
  cell: number;
  x_mm: number;
  y_mm: number;
  on_bank: boolean;
}

export interface Collection {
  cell: number;
  volume: number;
  amount: number;
  ts_ms: number;
  x_mm: number;
  y_mm: number;
  requested: boolean;
}

export interface MissionReport {
  status: string;
  instructions: string[];
  current_index: number;
  current_instruction: string;
  route_cells: number[];
  actual_cells: number[];
  planned_collections: number[];
  collections: Collection[];
  expected_collections: number[];
  missed_collections: number[];
  visited_banks: number[];
  amount: number;
  volume: number;
  capacity: number;
  max_amount: number;
  optimal_sets: number[][];
  returned_to_depot: boolean;
  start_ok: boolean;
  beeps: BeepEvent[];
  errors: string[];
  warnings: string[];
  planning_ms: number;
  execution_ms: number;
  total_ms: number;
  timing_source: string;
  finished_at_depot: boolean;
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
  mission: MissionReport;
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
