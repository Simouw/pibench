//! Generic differential-drive robotics simulation.
//!
//! The engine is deliberately independent of the Smart Robot assignment: a
//! project opts in with a [`RobotConfig`], and any two DC motors plus any line
//! and colour sensors can be mapped to the chassis.  The Smart Robot preset is
//! one configuration, not a branch in the physics.
//!
//! Every pose change is a consequence of the simulated motor voltages that the
//! compiled C program produced through WiringPi → L298N → motors.  There is no
//! hidden line-following controller here.
//!
//! Coordinates are millimetres.  X grows east (right), Y grows south (down),
//! angles are clockwise from east.

use crate::city::{City, Instruction, Orientation, PlannedRoute};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/* ------------------------------------------------------------------ */
/* configuration                                                       */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimProfile {
    /// No noise, no slip, no latency.  Repeatable CI runs.
    Deterministic,
    /// Small sensor noise, motor asymmetry, command latency and wheel slip.
    Realistic,
}

fn default_deterministic() -> SimProfile {
    SimProfile::Deterministic
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChassisConfig {
    pub wheel_diameter_mm: f64,
    pub wheelbase_mm: f64,
    pub max_speed_mps: f64,
    pub acceleration_mps2: f64,
    pub deceleration_mps2: f64,
    /// Right-wheel speed multiplier (1.0 = perfectly matched motors).
    #[serde(default = "one")]
    pub motor_asymmetry: f64,
    /// Distance from the axle centre to the line-sensor bar.
    #[serde(default = "default_sensor_forward")]
    pub sensor_forward_mm: f64,
    /// Half-distance between the outermost line sensors (for drawing).
    #[serde(default = "default_sensor_span")]
    pub sensor_span_mm: f64,
    #[serde(default = "default_line_width")]
    pub line_width_mm: f64,
    #[serde(default = "default_cell_size")]
    pub cell_size_mm: f64,
    #[serde(default = "default_marker_radius")]
    pub marker_radius_mm: f64,
}

fn one() -> f64 {
    1.0
}
fn default_sensor_forward() -> f64 {
    32.0
}
fn default_sensor_span() -> f64 {
    60.0
}
fn default_line_width() -> f64 {
    18.0
}
fn default_cell_size() -> f64 {
    300.0
}
fn default_marker_radius() -> f64 {
    55.0
}

impl Default for ChassisConfig {
    fn default() -> Self {
        Self {
            wheel_diameter_mm: 65.0,
            wheelbase_mm: 120.0,
            max_speed_mps: 0.32,
            acceleration_mps2: 0.9,
            deceleration_mps2: 1.4,
            motor_asymmetry: 1.0,
            sensor_forward_mm: default_sensor_forward(),
            sensor_span_mm: default_sensor_span(),
            line_width_mm: default_line_width(),
            cell_size_mm: default_cell_size(),
            marker_radius_mm: default_marker_radius(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LineSensorConfig {
    pub id: String,
    /// Component instance whose DOUT/OUT terminal carries the digital signal.
    #[serde(default)]
    pub component: String,
    /// Lateral offset from the centre line, positive to the robot's right.
    #[serde(default)]
    pub offset_mm: f64,
    /// Forward offset from the axle centre (overrides chassis value when 0).
    #[serde(default)]
    pub forward_mm: f64,
    /// True when the module outputs LOW over a black line (common TCRT5000
    /// comparator module).  Set false for an active-high module.
    #[serde(default = "default_true")]
    pub active_low: bool,
    /// Detection threshold in millimetres from the line centre.
    #[serde(default = "default_line_sensitivity")]
    pub sensitivity_mm: f64,
    /// Footprint orientation on the chassis (degrees, 0 = sensor bar normal).
    #[serde(default)]
    pub rotation_deg: f64,
}

fn default_true() -> bool {
    true
}
fn default_line_sensitivity() -> f64 {
    9.0
}

impl LineSensorConfig {
    pub fn position_offset(&self, chassis: &ChassisConfig) -> (f64, f64) {
        (
            self.offset_mm,
            if self.forward_mm > 0.0 {
                self.forward_mm
            } else {
                chassis.sensor_forward_mm
            },
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RobotConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub city: City,
    /// DC motor instance driving the left wheel.
    #[serde(default)]
    pub left_motor: String,
    /// DC motor instance driving the right wheel.
    #[serde(default)]
    pub right_motor: String,
    #[serde(default)]
    pub line_sensors: Vec<LineSensorConfig>,
    /// TCS3472 instance.
    #[serde(default)]
    pub color_sensor: String,
    #[serde(default)]
    pub buzzer: String,
    #[serde(default)]
    pub lcd: String,
    /// Toggle switch instance that cuts actuator power while the Pi keeps
    /// running.  Empty means actuator power is always on.
    #[serde(default)]
    pub actuator_switch: String,
    #[serde(default)]
    pub chassis: ChassisConfig,
    #[serde(default = "default_deterministic")]
    pub profile: SimProfile,
    /// Where the robot is placed at the start.  0 means the depot cell.
    #[serde(default)]
    pub start_cell: u32,
    #[serde(default)]
    pub start_orientation: Option<Orientation>,
    /// Marker colours used by the colour sensor / map.
    #[serde(default = "default_bank_color")]
    pub bank_color: [u8; 3],
    #[serde(default = "default_depot_color")]
    pub depot_color: [u8; 3],
    #[serde(default = "default_floor_color")]
    pub floor_color: [u8; 3],
    #[serde(default = "default_line_color")]
    pub line_color: [u8; 3],
    #[serde(default = "default_max_mission")]
    pub max_mission_s: f64,
}

fn default_bank_color() -> [u8; 3] {
    [42, 170, 85]
}
fn default_depot_color() -> [u8; 3] {
    [205, 45, 55]
}
fn default_floor_color() -> [u8; 3] {
    [236, 236, 231]
}
fn default_line_color() -> [u8; 3] {
    [22, 22, 24]
}
fn default_max_mission() -> f64 {
    180.0
}

impl Default for RobotConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            city: City::official_example(),
            left_motor: "M_left".into(),
            right_motor: "M_right".into(),
            line_sensors: Vec::new(),
            color_sensor: String::new(),
            buzzer: String::new(),
            lcd: String::new(),
            actuator_switch: String::new(),
            chassis: ChassisConfig::default(),
            profile: SimProfile::Deterministic,
            start_cell: 0,
            start_orientation: None,
            bank_color: default_bank_color(),
            depot_color: default_depot_color(),
            floor_color: default_floor_color(),
            line_color: default_line_color(),
            max_mission_s: default_max_mission(),
        }
    }
}

impl RobotConfig {
    pub fn start_cell(&self) -> u32 {
        if self.start_cell == 0 {
            self.city.depot
        } else {
            self.start_cell
        }
    }

    pub fn start_orientation(&self) -> Orientation {
        self.start_orientation.unwrap_or(self.city.orientation)
    }
}

/// Runtime faults injected from the debugger.  They never alter the student's
/// source; they alter the simulated world/sensors only.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaultConfig {
    /// Ignore every line sensor (simulates losing every line).
    pub line_loss: bool,
    /// Additional lateral position error in millimetres.
    pub line_bias_mm: f64,
    /// Extra speed multiplier error on the right wheel.
    pub motor_asymmetry: f64,
    /// Force actuator power off, as the physical switch would.
    pub actuator_off: bool,
    /// Delay every motor command by this many milliseconds.
    pub latency_ms: f64,
    /// Random wheel slip factor (0 = none).
    pub slip: f64,
}

impl Default for FaultConfig {
    fn default() -> Self {
        Self {
            line_loss: false,
            line_bias_mm: 0.0,
            motor_asymmetry: 1.0,
            actuator_off: false,
            latency_ms: 0.0,
            slip: 0.0,
        }
    }
}

/* ------------------------------------------------------------------ */
/* state                                                               */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pose {
    pub x_mm: f64,
    pub y_mm: f64,
    /// Clockwise from east, radians.
    pub heading_rad: f64,
    pub cell: u32,
    pub heading: Orientation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WheelState {
    pub left_mps: f64,
    pub right_mps: f64,
    pub target_left_mps: f64,
    pub target_right_mps: f64,
    pub left_pwm: f64,
    pub right_pwm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Surface {
    pub kind: String,
    pub rgb: [u8; 3],
    pub cell: u32,
    pub on_line: bool,
    pub on_marker: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LineReading {
    pub id: String,
    pub component: String,
    pub x_mm: f64,
    pub y_mm: f64,
    /// True when the sensing spot is over a black line.
    pub on_line: bool,
    /// Digital level the module drives on its output (before inversion).
    pub level: bool,
    /// Footprint orientation for visualisation (degrees).
    pub rotation_deg: f64,
    pub surface: Surface,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorReading {
    pub rgb: [u8; 3],
    pub clear: u32,
    pub red: u32,
    pub green: u32,
    pub blue: u32,
    pub name: String,
    pub surface: Surface,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeepEvent {
    pub ts_ms: u64,
    pub on: bool,
    pub cell: u32,
    pub x_mm: f64,
    pub y_mm: f64,
    pub on_bank: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Collection {
    pub cell: u32,
    pub volume: u32,
    pub amount: u32,
    pub ts_ms: u64,
    pub x_mm: f64,
    pub y_mm: f64,
    /// True when a COL instruction was expected at this bank.
    pub requested: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MissionReport {
    pub status: String,
    pub instructions: Vec<String>,
    pub current_index: usize,
    pub current_instruction: String,
    pub route_cells: Vec<u32>,
    pub actual_cells: Vec<u32>,
    pub planned_collections: Vec<u32>,
    pub collections: Vec<Collection>,
    pub expected_collections: Vec<u32>,
    pub missed_collections: Vec<u32>,
    pub visited_banks: Vec<u32>,
    pub amount: u32,
    pub volume: u32,
    pub capacity: u32,
    pub max_amount: u32,
    pub optimal_sets: Vec<Vec<u32>>,
    pub returned_to_depot: bool,
    pub start_ok: bool,
    pub beeps: Vec<BeepEvent>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub planning_ms: u64,
    pub execution_ms: u64,
    pub total_ms: u64,
    pub timing_source: String,
    pub finished_at_depot: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RobotSnapshot {
    pub pose: Pose,
    pub wheels: WheelState,
    pub line_sensors: Vec<LineReading>,
    pub color: ColorReading,
    pub trajectory: Vec<[f64; 2]>,
    pub paused: bool,
    pub time_scale: f64,
    pub actuator_power: bool,
    pub battery_v: f64,
    pub faults: FaultConfig,
    pub mission: MissionReport,
    pub events: Vec<String>,
    pub sim_time_ms: u64,
    pub profile: SimProfile,
}

/* ------------------------------------------------------------------ */
/* world                                                               */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone)]
struct MotorCommand {
    at_ms: u64,
    left: f64,
    right: f64,
}

pub struct World {
    pub config: RobotConfig,
    pub city: City,
    pub pose: Pose,
    pub wheels: WheelState,
    pub line_sensors: Vec<LineReading>,
    pub color: ColorReading,
    pub trajectory: Vec<[f64; 2]>,
    pub paused: bool,
    pub time_scale: f64,
    pub actuator_power: bool,
    pub battery_v: f64,
    pub faults: FaultConfig,
    pub events: Vec<String>,
    pub beeps: Vec<BeepEvent>,
    pub sim_time_ms: u64,
    last_beep: bool,
    last_trajectory_ms: u64,
    rng: u64,
    command_queue: VecDeque<MotorCommand>,
    last_left_cmd: f64,
    last_right_cmd: f64,
    mission: MissionMonitor,
}

impl World {
    pub fn new(config: RobotConfig) -> Self {
        let city = config.city.clone();
        let start = config.start_cell();
        let heading = config.start_orientation();
        let (x, y) = city
            .cell_center(start, config.chassis.cell_size_mm)
            .unwrap_or((0.0, 0.0));
        let mut world = Self {
            pose: Pose {
                x_mm: x,
                y_mm: y,
                heading_rad: heading.angle(),
                cell: start,
                heading,
            },
            wheels: WheelState {
                left_mps: 0.0,
                right_mps: 0.0,
                target_left_mps: 0.0,
                target_right_mps: 0.0,
                left_pwm: 0.0,
                right_pwm: 0.0,
            },
            line_sensors: Vec::new(),
            color: ColorReading {
                rgb: config.floor_color,
                clear: 0,
                red: 0,
                green: 0,
                blue: 0,
                name: "floor".into(),
                surface: Surface {
                    kind: "floor".into(),
                    rgb: config.floor_color,
                    cell: start,
                    on_line: false,
                    on_marker: false,
                },
            },
            trajectory: vec![[x, y]],
            paused: false,
            time_scale: 1.0,
            actuator_power: true,
            battery_v: 7.2,
            faults: FaultConfig::default(),
            events: Vec::new(),
            beeps: Vec::new(),
            sim_time_ms: 0,
            last_beep: false,
            last_trajectory_ms: 0,
            rng: 0x9E3779B97F4A7C15,
            command_queue: VecDeque::new(),
            last_left_cmd: 0.0,
            last_right_cmd: 0.0,
            city,
            mission: MissionMonitor::new(),
            config,
        };
        world.mission.start_ok = world.pose.cell == world.city.depot
            && Orientation::from_angle(world.pose.heading_rad) == world.city.orientation;
        world.update_sensors();
        world
    }

    pub fn reset(&mut self) {
        *self = World::new(self.config.clone());
    }

    pub fn set_pose(&mut self, x_mm: f64, y_mm: f64, heading_rad: f64) {
        self.pose.x_mm = x_mm;
        self.pose.y_mm = y_mm;
        self.pose.heading_rad = heading_rad;
        self.pose.heading = Orientation::from_angle(heading_rad);
        self.pose.cell = self.nearest_cell(x_mm, y_mm);
        self.trajectory.push([x_mm, y_mm]);
        self.update_sensors();
        self.events.push(format!(
            "manual reposition to ({:.0}, {:.0}) heading {:.0}°",
            x_mm,
            y_mm,
            heading_rad.to_degrees()
        ));
        if self.events.len() > 200 {
            self.events.remove(0);
        }
    }

    pub fn nearest_cell(&self, x: f64, y: f64) -> u32 {
        let size = self.config.chassis.cell_size_mm;
        let (w, _) = self.city.world_size(size);
        let mut col = ((x / size).floor() as i64 + 1).clamp(1, self.city.width as i64) as u32;
        let mut row = ((y / size).floor() as i64 + 1).clamp(1, self.city.width as i64) as u32;
        // Outside the map: clamp to the closest edge cell.
        if x < 0.0 || y < 0.0 || x > w || y > self.city.width as f64 * size {
            col = col.clamp(1, self.city.width);
            row = row.clamp(1, self.city.width);
        }
        (row - 1) * self.city.width + col
    }

    /// Advance real time by `dt_s` using the most recent simulated motor
    /// outputs.  `motor_left` and `motor_right` are the signed speeds reported
    /// by the electrical motor model (-1..1).
    pub fn tick(
        &mut self,
        dt_s: f64,
        motor_left: f64,
        motor_right: f64,
        actuator_switch_on: bool,
        elapsed_ms: u64,
    ) {
        if self.paused || dt_s <= 0.0 || !dt_s.is_finite() {
            return;
        }
        let dt = (dt_s * self.time_scale).clamp(0.0, 0.2);
        self.sim_time_ms = elapsed_ms;
        let power = self.actuator_power && actuator_switch_on && !self.faults.actuator_off;
        let (mut ml, mut mr) = (motor_left.clamp(-1.0, 1.0), motor_right.clamp(-1.0, 1.0));
        if !power {
            ml = 0.0;
            mr = 0.0;
            if self.actuator_power {
                self.events
                    .push(format!("{elapsed_ms} ms: actuator power removed"));
                self.actuator_power = false;
            }
        } else if !self.actuator_power {
            self.events
                .push(format!("{elapsed_ms} ms: actuator power restored"));
            self.actuator_power = true;
        }
        let latency = self.faults.latency_ms.max(0.0);
        if latency > 0.0 {
            self.command_queue.push_back(MotorCommand {
                at_ms: elapsed_ms + latency as u64,
                left: ml,
                right: mr,
            });
            while let Some(front) = self.command_queue.front() {
                if front.at_ms <= elapsed_ms {
                    self.last_left_cmd = front.left;
                    self.last_right_cmd = front.right;
                    self.command_queue.pop_front();
                } else {
                    break;
                }
            }
            ml = self.last_left_cmd;
            mr = self.last_right_cmd;
        }
        let max_speed = self.config.chassis.max_speed_mps;
        let asym = self.config.chassis.motor_asymmetry * self.faults.motor_asymmetry;
        let target_l = ml * max_speed;
        let target_r = mr * max_speed * asym;
        self.wheels.target_left_mps = target_l;
        self.wheels.target_right_mps = target_r;
        self.wheels.left_pwm = ml.abs();
        self.wheels.right_pwm = mr.abs();
        let accel = if target_l.abs() >= self.wheels.left_mps.abs() {
            self.config.chassis.acceleration_mps2
        } else {
            self.config.chassis.deceleration_mps2
        };
        let accel_r = if target_r.abs() >= self.wheels.right_mps.abs() {
            self.config.chassis.acceleration_mps2
        } else {
            self.config.chassis.deceleration_mps2
        };
        self.wheels.left_mps = approach(self.wheels.left_mps, target_l, accel * dt);
        self.wheels.right_mps = approach(self.wheels.right_mps, target_r, accel_r * dt);

        // Realistic imperfections: deterministic pseudo-random yaw and slip.
        if matches!(self.config.profile, SimProfile::Realistic) {
            let slip = self.faults.slip.max(0.0);
            if slip > 0.0 {
                let n = self.random_signed();
                self.wheels.left_mps *= 1.0 + n * slip * 0.5;
                self.wheels.right_mps *= 1.0 - n * slip * 0.5;
            }
        }

        let wheelbase_m = (self.config.chassis.wheelbase_mm / 1000.0).max(0.01);
        let v = (self.wheels.left_mps + self.wheels.right_mps) * 0.5;
        let omega = (self.wheels.right_mps - self.wheels.left_mps) / wheelbase_m;
        let mut heading = self.pose.heading_rad;
        if matches!(self.config.profile, SimProfile::Realistic) {
            let noise = self.random_signed() * 0.012;
            heading += noise * dt;
        }
        if omega.abs() > 1e-5 {
            let radius = v / omega;
            let new_heading = heading + omega * dt;
            let dx = radius * (new_heading.sin() - heading.sin()) * 1000.0;
            let dy = -radius * (new_heading.cos() - heading.cos()) * 1000.0;
            self.pose.x_mm += dx;
            self.pose.y_mm += dy;
            heading = new_heading;
        } else {
            self.pose.x_mm += v * heading.cos() * dt * 1000.0;
            self.pose.y_mm += v * heading.sin() * dt * 1000.0;
        }
        self.pose.heading_rad = normalize_angle(heading);
        self.pose.heading = Orientation::from_angle(self.pose.heading_rad);
        self.pose.cell = self.nearest_cell(self.pose.x_mm, self.pose.y_mm);
        self.update_sensors();
        if elapsed_ms.saturating_sub(self.last_trajectory_ms) >= 50 {
            self.last_trajectory_ms = elapsed_ms;
            if self.trajectory.len() < 6000 {
                self.trajectory.push([self.pose.x_mm, self.pose.y_mm]);
            }
        }
        self.mission.on_tick(
            &self.city,
            self.pose.cell,
            self.pose.heading_rad,
            &self.wheels,
            self.config.max_mission_s,
            elapsed_ms,
        );
    }

    fn random_signed(&mut self) -> f64 {
        // xorshift64*: deterministic across runs and platforms.
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let v = self.rng.wrapping_mul(0x2545F4914F6CDD1D);
        ((v >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
    }

    pub fn set_beep(&mut self, on: bool, elapsed_ms: u64) {
        if on == self.last_beep {
            return;
        }
        self.last_beep = on;
        let bank = self.city.bank(self.pose.cell);
        self.beeps.push(BeepEvent {
            ts_ms: elapsed_ms,
            on,
            cell: self.pose.cell,
            x_mm: self.pose.x_mm,
            y_mm: self.pose.y_mm,
            on_bank: bank.is_some(),
        });
        if self.beeps.len() > 500 {
            self.beeps.remove(0);
        }
        self.mission.on_beep(
            &self.city,
            self.pose.cell,
            self.pose.x_mm,
            self.pose.y_mm,
            on,
            elapsed_ms,
        );
        self.events.push(format!(
            "{elapsed_ms} ms: buzzer {} at cell {}",
            if on { "ON" } else { "off" },
            self.pose.cell
        ));
        if self.events.len() > 200 {
            self.events.remove(0);
        }
    }

    pub fn set_instructions(&mut self, text: &str, elapsed_ms: u64) {
        self.mission.set_instructions(&self.city, text, elapsed_ms);
    }

    pub fn update_sensors(&mut self) {
        let size = self.config.chassis.cell_size_mm;
        let mut readings = Vec::new();
        for (i, cfg) in self.config.line_sensors.iter().enumerate() {
            let (ox, oy) = cfg.position_offset(&self.config.chassis);
            let (sx, sy) = transform(
                self.pose.x_mm,
                self.pose.y_mm,
                self.pose.heading_rad,
                oy,
                ox + if self.config.profile == SimProfile::Realistic {
                    (i as f64 - 1.5) * 0.15
                } else {
                    0.0
                } + self.faults.line_bias_mm,
            );
            let surface = self.surface_at(sx, sy);
            let dist = self.distance_to_line(sx, sy);
            let mut on_line = dist <= cfg.sensitivity_mm;
            if self.faults.line_loss {
                on_line = false;
            }
            // Digital comparator polarity: active-low modules pull the output
            // low over the black line.
            let level = if cfg.active_low { !on_line } else { on_line };
            readings.push(LineReading {
                id: cfg.id.clone(),
                component: cfg.component.clone(),
                x_mm: sx,
                y_mm: sy,
                on_line,
                level,
                rotation_deg: cfg.rotation_deg,
                surface,
            });
        }
        self.line_sensors = readings;
        let (cx, cy) = {
            let ox = 0.0;
            let oy = self.config.chassis.sensor_forward_mm * 0.55;
            transform(
                self.pose.x_mm,
                self.pose.y_mm,
                self.pose.heading_rad,
                oy,
                ox,
            )
        };
        let surface = self.surface_at(cx, cy);
        let rgb = surface.rgb;
        let clear = (rgb[0] as u32 + rgb[1] as u32 + rgb[2] as u32) / 3;
        let name = surface.kind.clone();
        self.color = ColorReading {
            rgb,
            clear: clear * 97,
            red: rgb[0] as u32 * 101,
            green: rgb[1] as u32 * 101,
            blue: rgb[2] as u32 * 101,
            name,
            surface,
        };
        let _ = size;
    }

    pub fn surface_at(&self, x: f64, y: f64) -> Surface {
        let size = self.config.chassis.cell_size_mm;
        let cell = self.nearest_cell(x, y);
        let center = self.city.cell_center(cell, size);
        if let Some((cx, cy)) = center {
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            if d <= self.config.chassis.marker_radius_mm {
                if cell == self.city.depot {
                    return Surface {
                        kind: "depot".into(),
                        rgb: self.config.depot_color,
                        cell,
                        on_line: false,
                        on_marker: true,
                    };
                }
                if self.city.bank(cell).is_some() {
                    return Surface {
                        kind: "bank".into(),
                        rgb: self.config.bank_color,
                        cell,
                        on_line: false,
                        on_marker: true,
                    };
                }
            }
        }
        if self.distance_to_line(x, y) <= self.config.chassis.line_width_mm * 0.5 {
            Surface {
                kind: "line".into(),
                rgb: self.config.line_color,
                cell,
                on_line: true,
                on_marker: false,
            }
        } else {
            Surface {
                kind: "floor".into(),
                rgb: self.config.floor_color,
                cell,
                on_line: false,
                on_marker: false,
            }
        }
    }

    /// Distance from a point to the nearest road centreline segment.
    pub fn distance_to_line(&self, x: f64, y: f64) -> f64 {
        let size = self.config.chassis.cell_size_mm;
        let mut best = f64::INFINITY;
        for &(a, b) in &self.city.passages {
            let (Some((ax, ay)), Some((bx, by))) = (
                self.city.cell_center(a, size),
                self.city.cell_center(b, size),
            ) else {
                continue;
            };
            let d = point_segment_distance(x, y, ax, ay, bx, by);
            if d < best {
                best = d;
            }
        }
        best
    }

    pub fn snapshot(&self) -> RobotSnapshot {
        RobotSnapshot {
            pose: self.pose.clone(),
            wheels: self.wheels.clone(),
            line_sensors: self.line_sensors.clone(),
            color: self.color.clone(),
            trajectory: self.trajectory.clone(),
            paused: self.paused,
            time_scale: self.time_scale,
            actuator_power: self.actuator_power,
            battery_v: self.battery_v,
            faults: self.faults.clone(),
            mission: self.mission.report(&self.city),
            events: self.events.clone(),
            sim_time_ms: self.sim_time_ms,
            profile: self.config.profile,
        }
    }

    pub fn mission_mut(&mut self) -> &mut MissionMonitor {
        &mut self.mission
    }

    pub fn mission(&self) -> &MissionMonitor {
        &self.mission
    }
}

fn approach(value: f64, target: f64, step: f64) -> f64 {
    if (target - value).abs() <= step {
        target
    } else if target > value {
        value + step
    } else {
        value - step
    }
}

fn normalize_angle(a: f64) -> f64 {
    let mut a = a.rem_euclid(std::f64::consts::TAU);
    if a > std::f64::consts::PI {
        a -= std::f64::consts::TAU;
    }
    a
}

fn transform(x: f64, y: f64, heading: f64, forward: f64, right: f64) -> (f64, f64) {
    (
        x + forward * heading.cos() - right * heading.sin(),
        y + forward * heading.sin() + right * heading.cos(),
    )
}

fn point_segment_distance(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let dx = bx - ax;
    let dy = by - ay;
    let len2 = dx * dx + dy * dy;
    if len2 <= 1e-9 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0);
    let cx = ax + t * dx;
    let cy = ay + t * dy;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

/* ------------------------------------------------------------------ */
/* mission evaluator                                                   */
/* ------------------------------------------------------------------ */

pub struct MissionMonitor {
    pub instructions: Vec<Instruction>,
    pub parse_errors: Vec<String>,
    pub route: Option<PlannedRoute>,
    pub current_index: usize,
    pub started_ms: u64,
    pub first_instruction_ms: Option<u64>,
    pub route_cells: Vec<u32>,
    pub actual_cells: Vec<u32>,
    pub collections: Vec<Collection>,
    pub expected_collections: Vec<u32>,
    pub missed_collections: Vec<u32>,
    pub visited_banks: Vec<u32>,
    pub beeps: Vec<BeepEvent>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub returned_to_depot: bool,
    pub finished_at_depot: bool,
    pub start_ok: bool,
    pub return_ms: Option<u64>,
    pub last_cell: u32,
    pub last_beep: bool,
    pub total_beeps_on: u32,
    pub finished: bool,
    pub last_ms: u64,
    oracle_cache: Option<crate::city::OracleResult>,
}

impl MissionMonitor {
    pub fn new() -> Self {
        Self {
            instructions: Vec::new(),
            parse_errors: Vec::new(),
            route: None,
            current_index: 0,
            started_ms: 0,
            first_instruction_ms: None,
            route_cells: Vec::new(),
            actual_cells: Vec::new(),
            collections: Vec::new(),
            expected_collections: Vec::new(),
            missed_collections: Vec::new(),
            visited_banks: Vec::new(),
            beeps: Vec::new(),
            errors: Vec::new(),
            warnings: Vec::new(),
            returned_to_depot: false,
            finished_at_depot: false,
            start_ok: false,
            return_ms: None,
            last_cell: 0,
            last_beep: false,
            total_beeps_on: 0,
            finished: false,
            last_ms: 0,
            oracle_cache: None,
        }
    }

    pub fn begin(&mut self, city: &City, cell: u32, heading: Orientation, elapsed_ms: u64) {
        self.instructions.clear();
        self.parse_errors.clear();
        self.route = None;
        self.current_index = 0;
        self.started_ms = elapsed_ms;
        self.first_instruction_ms = None;
        self.route_cells.clear();
        self.actual_cells.clear();
        self.collections.clear();
        self.expected_collections.clear();
        self.missed_collections.clear();
        self.visited_banks.clear();
        self.beeps.clear();
        self.errors.clear();
        self.warnings.clear();
        self.returned_to_depot = false;
        self.finished_at_depot = false;
        self.return_ms = None;
        self.last_cell = cell;
        self.last_beep = false;
        self.total_beeps_on = 0;
        self.finished = false;
        self.last_ms = elapsed_ms;
        self.oracle_cache = Some(crate::city::oracle_city(city));
        self.start_ok = cell == city.depot && heading == city.orientation;
        if !self.start_ok {
            self.errors.push(format!(
                "robot starts at cell {} heading {}, expected depot {} heading {}",
                cell,
                heading.as_char(),
                city.depot,
                city.orientation.as_char()
            ));
        }
        self.actual_cells.push(cell);
    }

    pub fn set_instructions(&mut self, city: &City, text: &str, elapsed_ms: u64) {
        let parsed = crate::city::parse_instructions(text);
        if parsed.instructions.is_empty() && parsed.errors.is_empty() {
            return;
        }
        if self.first_instruction_ms.is_none() {
            self.first_instruction_ms = Some(elapsed_ms);
        }
        self.parse_errors = parsed.errors;
        self.instructions = parsed.instructions.clone();
        if self.instructions.last() != Some(&Instruction::End) {
            self.warnings
                .push("instruction stream has no '.' terminator".into());
        }
        let route = crate::city::trace_route(city, &self.instructions);
        for e in &route.errors {
            self.errors.push(format!("planner: {e}"));
        }
        for c in &route.collected {
            if !self.expected_collections.contains(c) {
                self.expected_collections.push(*c);
            }
        }
        self.route = Some(route);
        if self.oracle_cache.is_none() {
            self.oracle_cache = Some(crate::city::oracle_city(city));
        }
        self.events_route(city);
    }

    fn events_route(&mut self, city: &City) {
        self.route_cells.clear();
        if let Some(route) = &self.route {
            for step in &route.steps {
                for c in &step.passed {
                    if self.route_cells.last() != Some(c) {
                        self.route_cells.push(*c);
                    }
                }
            }
        }
        let _ = city;
    }

    pub fn on_tick(
        &mut self,
        city: &City,
        cell: u32,
        heading_rad: f64,
        wheels: &WheelState,
        max_mission_s: f64,
        elapsed_ms: u64,
    ) {
        self.last_ms = elapsed_ms;
        if cell != self.last_cell {
            if !city.has_passage(self.last_cell, cell)
                && self.last_cell != 0
                && !self.actual_cells.contains(&cell)
            {
                self.warnings.push(format!(
                    "robot moved from cell {} to {} without a simulated passage",
                    self.last_cell, cell
                ));
            }
            self.actual_cells.push(cell);
            self.last_cell = cell;
        }
        if city.bank(cell).is_some() && !self.visited_banks.contains(&cell) {
            self.visited_banks.push(cell);
        }
        if cell == city.depot
            && self.first_instruction_ms.is_some()
            && wheels.left_mps.abs() < 0.02
            && wheels.right_mps.abs() < 0.02
        {
            if !self.returned_to_depot {
                self.returned_to_depot = true;
                self.return_ms = Some(elapsed_ms);
            }
        }
        // Advance the instruction pointer only on evidence from the simulated
        // robot, never merely because the planner emitted a line.
        if let Some(route) = &self.route {
            if let Some(step) = route.steps.get(self.current_index) {
                let heading_ok = angle_delta(heading_rad, step.heading_after.angle()).abs() < 0.25;
                let advance = match step.instruction {
                    Instruction::Tg | Instruction::Td => heading_ok,
                    Instruction::Av => {
                        cell == step.to_cell
                            && wheels.left_mps.abs() < 0.04
                            && wheels.right_mps.abs() < 0.04
                    }
                    Instruction::Col => {
                        cell == step.to_cell && self.collections.iter().any(|c| c.cell == cell)
                    }
                    Instruction::End => false,
                };
                if advance {
                    self.current_index += 1;
                }
            }
        }
        if elapsed_ms.saturating_sub(self.started_ms) > (max_mission_s * 1000.0) as u64 {
            if !self.errors.iter().any(|e| e.starts_with("mission timeout")) {
                self.errors
                    .push(format!("mission timeout after {max_mission_s:.1} s"));
            }
        }
    }

    pub fn on_beep(
        &mut self,
        city: &City,
        cell: u32,
        x_mm: f64,
        y_mm: f64,
        on: bool,
        elapsed_ms: u64,
    ) {
        self.last_ms = elapsed_ms;
        self.beeps.push(BeepEvent {
            ts_ms: elapsed_ms,
            on,
            cell,
            x_mm,
            y_mm,
            on_bank: city.bank(cell).is_some(),
        });
        if on {
            self.last_beep = true;
            self.total_beeps_on += 1;
            let Some(bank) = city.bank(cell) else {
                self.errors.push(format!(
                    "beep at cell {cell} ({x_mm:.0}, {y_mm:.0}) which is not a bank"
                ));
                return;
            };
            if self.collections.iter().any(|c| c.cell == bank.cell) {
                self.errors
                    .push(format!("bank {} collected twice", bank.cell));
                return;
            }
            let requested = self.expected_collections.contains(&bank.cell)
                || self
                    .route
                    .as_ref()
                    .map(|r| r.collected.contains(&bank.cell))
                    .unwrap_or(false);
            if !requested {
                self.errors.push(format!(
                    "beep/collection at bank {} without a COL instruction",
                    bank.cell
                ));
            }
            let current_volume: u32 = self.collections.iter().map(|c| c.volume).sum();
            if current_volume + bank.volume > city.capacity {
                self.errors.push(format!(
                    "capacity exceeded collecting bank {}: {} + {} > {}",
                    bank.cell, current_volume, bank.volume, city.capacity
                ));
            }
            self.collections.push(Collection {
                cell: bank.cell,
                volume: bank.volume,
                amount: bank.amount,
                ts_ms: elapsed_ms,
                x_mm,
                y_mm,
                requested,
            });
            if requested {
                self.expected_collections.retain(|c| *c != bank.cell);
            }
        } else {
            self.last_beep = false;
        }
    }

    pub fn finish(&mut self, city: &City, cell: u32, wheels: &WheelState, elapsed_ms: u64) {
        if self.finished {
            return;
        }
        self.finished = true;
        self.last_ms = elapsed_ms;
        if self.instructions.is_empty() && self.parse_errors.is_empty() {
            // A component diagnostic (motor/line/colour/LCD test) is not a
            // mission.  Do not invent return-to-depot or missing-collection
            // failures when no planner stream was requested.
            return;
        }
        for expected in self.expected_collections.clone() {
            if !self.collections.iter().any(|c| c.cell == expected) {
                self.missed_collections.push(expected);
                self.errors
                    .push(format!("planned bank {expected} was never collected"));
            }
        }
        self.finished_at_depot = cell == city.depot;
        if !self.finished_at_depot {
            self.errors
                .push(format!("mission ends at cell {cell} instead of the depot"));
        }
        if !self.returned_to_depot {
            self.returned_to_depot = self.finished_at_depot
                && wheels.left_mps.abs() < 0.05
                && wheels.right_mps.abs() < 0.05;
        }
        if self.return_ms.is_none() && self.returned_to_depot {
            self.return_ms = Some(elapsed_ms);
        }
    }

    pub fn report(&self, city: &City) -> MissionReport {
        let volume: u32 = self.collections.iter().map(|c| c.volume).sum();
        let amount: u32 = self.collections.iter().map(|c| c.amount).sum();
        let oracle = self
            .oracle_cache
            .clone()
            .unwrap_or_else(|| crate::city::oracle_city(city));
        let total_ms = self
            .return_ms
            .unwrap_or(self.last_ms)
            .saturating_sub(self.started_ms);
        let planning_ms = self
            .first_instruction_ms
            .unwrap_or(self.started_ms)
            .saturating_sub(self.started_ms);
        let execution_ms = self
            .return_ms
            .unwrap_or(0)
            .saturating_sub(self.first_instruction_ms.unwrap_or(self.started_ms));
        let route = self.route.clone();
        let status = if self.instructions.is_empty() && self.parse_errors.is_empty() {
            if self.finished {
                "not_applicable"
            } else {
                "waiting_for_planner"
            }
        } else if self.parse_errors.is_empty() && self.errors.is_empty() {
            if self.returned_to_depot && self.finished_at_depot {
                if amount == oracle.max_amount {
                    "success"
                } else {
                    "suboptimal"
                }
            } else if !self.finished {
                "running"
            } else {
                "failed"
            }
        } else {
            "failed"
        }
        .to_string();
        MissionReport {
            status,
            instructions: self
                .instructions
                .iter()
                .map(|i| i.as_str().to_string())
                .collect(),
            current_index: self.current_index,
            current_instruction: self
                .instructions
                .get(self.current_index)
                .map(|i| i.as_str().to_string())
                .unwrap_or_else(|| ".".into()),
            route_cells: self.route_cells.clone(),
            actual_cells: self.actual_cells.clone(),
            planned_collections: route
                .as_ref()
                .map(|r| r.collected.clone())
                .unwrap_or_default(),
            collections: self.collections.clone(),
            expected_collections: self.expected_collections.clone(),
            missed_collections: self.missed_collections.clone(),
            visited_banks: self.visited_banks.clone(),
            amount,
            volume,
            capacity: city.capacity,
            max_amount: oracle.max_amount,
            optimal_sets: oracle.optimal_sets,
            returned_to_depot: self.returned_to_depot,
            start_ok: self.start_ok,
            beeps: self.beeps.clone(),
            errors: self
                .parse_errors
                .iter()
                .cloned()
                .chain(self.errors.iter().cloned())
                .collect(),
            warnings: self.warnings.clone(),
            planning_ms,
            execution_ms,
            total_ms,
            timing_source: "simulated real-time pacing (not a hardware measurement)".into(),
            finished_at_depot: self.finished_at_depot,
        }
    }
}

fn angle_delta(a: f64, b: f64) -> f64 {
    let mut d = (a - b) % std::f64::consts::TAU;
    if d > std::f64::consts::PI {
        d -= std::f64::consts::TAU;
    }
    if d < -std::f64::consts::PI {
        d += std::f64::consts::TAU;
    }
    d
}

/* ------------------------------------------------------------------ */
/* tests                                                               */
/* ------------------------------------------------------------------ */

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World {
        let mut cfg = RobotConfig::default();
        cfg.line_sensors = vec![
            LineSensorConfig {
                id: "L".into(),
                component: "S_L".into(),
                offset_mm: -20.0,
                forward_mm: 30.0,
                active_low: true,
                sensitivity_mm: 9.0,
                rotation_deg: 0.0,
            },
            LineSensorConfig {
                id: "C".into(),
                component: "S_C".into(),
                offset_mm: 0.0,
                forward_mm: 30.0,
                active_low: true,
                sensitivity_mm: 9.0,
                rotation_deg: 0.0,
            },
            LineSensorConfig {
                id: "R".into(),
                component: "S_R".into(),
                offset_mm: 20.0,
                forward_mm: 30.0,
                active_low: true,
                sensitivity_mm: 9.0,
                rotation_deg: 0.0,
            },
        ];
        World::new(cfg)
    }

    #[test]
    fn starts_at_depot_heading() {
        let w = world();
        assert_eq!(w.pose.cell, 6);
        assert_eq!(w.pose.heading, Orientation::S);
        assert!(w.mission.start_ok);
    }

    #[test]
    fn straight_motion_moves_south_from_depot() {
        let mut w = world();
        // 6V motor model at full speed, both wheels forward.
        for _ in 0..100 {
            w.tick(0.01, 1.0, 1.0, true, 10);
        }
        assert!(w.pose.y_mm > 150.0);
        assert!((w.pose.x_mm - 150.0).abs() < 2.0);
        assert_eq!(w.pose.heading, Orientation::S);
    }

    #[test]
    fn differential_command_turns() {
        let mut w = world();
        for _ in 0..80 {
            w.tick(0.01, -0.6, 0.6, true, 10);
        }
        assert!((w.pose.heading_rad - std::f64::consts::FRAC_PI_2).abs() > 0.5);
    }

    #[test]
    fn line_sensor_detects_the_road_under_it() {
        let w = world();
        // Place the robot exactly on the depot->11 street and check the centre
        // sensor.  6 is at (150, 450) in a 300 mm grid; 11 is (150, 750).
        let mid = &w.line_sensors[1];
        assert!(!mid.on_line || mid.surface.kind == "line" || mid.surface.kind == "depot");
        let off = w.surface_at(10.0, 10.0);
        assert_eq!(off.kind, "floor");
        let road = w.surface_at(150.0, 600.0);
        assert_eq!(road.kind, "line");
        // Geometry: from (150,600) heading south, the centre sensor is 35 mm
        // ahead and the outer sensors are 60 mm to each side.
        let mut w2 = world();
        w2.set_pose(150.0, 600.0, std::f64::consts::FRAC_PI_2);
        let c = w2.line_sensors.iter().find(|s| s.id == "C").unwrap();
        let l = w2.line_sensors.iter().find(|s| s.id == "L").unwrap();
        let r = w2.line_sensors.iter().find(|s| s.id == "R").unwrap();
        assert!((c.x_mm - 150.0).abs() < 0.01 && (c.y_mm - 630.0).abs() < 0.01);
        assert!((l.x_mm - 170.0).abs() < 0.01);
        assert!((r.x_mm - 130.0).abs() < 0.01);
        assert!(c.on_line);
    }

    #[test]
    fn color_sensor_reads_markers() {
        let w = world();
        let bank = w.surface_at(
            w.city.cell_center(11, 300.0).unwrap().0,
            w.city.cell_center(11, 300.0).unwrap().1,
        );
        assert_eq!(bank.kind, "bank");
        assert_eq!(bank.rgb, w.config.bank_color);
        let depot = w.surface_at(
            w.city.cell_center(6, 300.0).unwrap().0,
            w.city.cell_center(6, 300.0).unwrap().1,
        );
        assert_eq!(depot.kind, "depot");
    }

    #[test]
    fn actuator_power_cuts_motion_but_not_pose_updates() {
        let mut w = world();
        for _ in 0..100 {
            w.tick(0.01, 1.0, 1.0, false, 10);
        }
        assert!(w.pose.y_mm < 500.0);
        assert!(!w.actuator_power);
    }

    #[test]
    fn evaluator_rejects_beep_outside_bank() {
        let mut w = world();
        w.mission.begin(&w.city, w.pose.cell, w.pose.heading, 0);
        w.set_pose(40.0, 40.0, 0.0);
        w.set_beep(true, 100);
        let rep = w.mission.report(&w.city);
        assert!(rep.errors.iter().any(|e| e.contains("not a bank")));
    }

    #[test]
    fn evaluator_accepts_beep_on_bank_with_col() {
        let mut w = world();
        w.mission.begin(&w.city, w.pose.cell, w.pose.heading, 0);
        w.set_instructions("AV\nCOL\n.\n", 10);
        // Move by teleport for the test.
        w.set_pose(150.0, 750.0, std::f64::consts::FRAC_PI_2);
        w.set_beep(true, 100);
        let rep = w.mission.report(&w.city);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert_eq!(rep.collections.len(), 1);
        assert_eq!(rep.collections[0].cell, 11);
        assert_eq!(rep.collections[0].amount, 30);
    }

    #[test]
    fn deterministic_profile_is_repeatable() {
        let mut a = world();
        let mut b = world();
        for _ in 0..100 {
            a.tick(0.01, 0.7, 0.5, true, 10);
            b.tick(0.01, 0.7, 0.5, true, 10);
        }
        assert_eq!(a.pose.x_mm, b.pose.x_mm);
        assert_eq!(a.pose.y_mm, b.pose.y_mm);
    }

    #[test]
    fn duplicate_capacity_and_missing_return_are_reported() {
        let mut cfg = RobotConfig::default();
        cfg.city.capacity = 2; // bank 11 alone has volume 3
        let mut w = World::new(cfg);
        let city = w.city.clone();
        let (cell, heading) = (w.pose.cell, w.pose.heading);
        w.mission_mut().begin(&city, cell, heading, 0);
        w.set_instructions("AV\nCOL\n.\n", 10);
        w.set_pose(150.0, 750.0, std::f64::consts::FRAC_PI_2);
        w.set_beep(true, 100);
        w.set_beep(false, 150);
        w.set_beep(true, 200);
        let rep = w.mission().report(&city);
        assert!(rep.errors.iter().any(|e| e.contains("collected twice")));
        assert!(rep.errors.iter().any(|e| e.contains("capacity exceeded")));
        let city2 = w.city.clone();
        let cell = w.pose.cell;
        let wheels = w.wheels.clone();
        w.mission_mut().finish(&city2, cell, &wheels, 300);
        let rep = w.mission().report(&city2);
        assert!(rep
            .errors
            .iter()
            .any(|e| e.contains("instead of the depot")));
    }

    #[test]
    fn wrong_start_and_invalid_instructions_are_reported() {
        let mut w = World::new(RobotConfig::default());
        let city = w.city.clone();
        let cell = w.pose.cell;
        w.mission_mut().begin(&city, cell, Orientation::E, 0);
        w.set_instructions("AV\nXX\n.\n", 10);
        let rep = w.mission().report(&city);
        assert!(rep.errors.iter().any(|e| e.contains("expected depot")));
        assert!(rep.errors.iter().any(|e| e.contains("not AV")));
        assert_eq!(rep.status, "failed");
    }

    #[test]
    fn line_loss_fault_can_be_removed_to_reacquire_the_line() {
        let mut w = world();
        w.set_pose(150.0, 600.0, std::f64::consts::FRAC_PI_2);
        let on_line = |w: &World| w.line_sensors.iter().find(|s| s.id == "C").unwrap().on_line;
        assert!(on_line(&w));
        w.faults.line_loss = true;
        w.update_sensors();
        assert!(!on_line(&w));
        w.faults.line_loss = false;
        w.update_sensors();
        assert!(on_line(&w));
    }
}
