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

export interface SourceFiles {
  files: Record<string, string>;
  active: string;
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
