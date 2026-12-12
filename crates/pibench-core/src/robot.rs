//! Generic differential-drive robotics simulation.
//!
//! The engine is deliberately independent of any application logic: a
//! project opts in with a [`RobotConfig`], and any two DC motors plus any line
//! and colour sensors can be mapped to the chassis.  The physical environment
//! is an ordinary [`Scene`] of paths and coloured objects.
//!
//! Every pose change is a consequence of the simulated motor voltages that the
//! compiled C program produced through WiringPi → L298N → motors.  There is no
//! hidden line-following controller, planner or evaluator here.
//!
//! Coordinates are millimetres.  X grows east (right), Y grows south (down),
//! angles are clockwise from east.

use crate::scene::Scene;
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

fn default_true() -> bool {
    true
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
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LineSensorConfig {
    pub id: String,
    /// Component instance whose OUT terminal carries the digital signal.
    #[serde(default)]
    pub component: String,
    /// Lateral offset from the centre line, positive to the robot's right.
    #[serde(default)]
    pub offset_mm: f64,
    /// Forward offset from the axle centre (overrides chassis value when 0).
    #[serde(default)]
    pub forward_mm: f64,
    /// True when the module outputs LOW over a dark line (common TCRT5000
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

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StartPose {
    #[serde(default)]
    pub x_mm: f64,
    #[serde(default = "default_start_y")]
    pub y_mm: f64,
    /// Clockwise from east.
    #[serde(default)]
    pub heading_deg: f64,
}

fn default_start_y() -> f64 {
    400.0
}

impl Default for StartPose {
    fn default() -> Self {
        Self {
            x_mm: 200.0,
            y_mm: default_start_y(),
            heading_deg: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RobotConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Physical environment: paths, coloured objects and background.
    #[serde(default)]
    pub scene: Scene,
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
    /// Colour-sensor position relative to the axle centre.  A forward offset
    /// of 0 falls back to 55 % of the chassis sensor bar distance.
    #[serde(default)]
    pub color_sensor_offset_mm: f64,
    #[serde(default)]
    pub color_sensor_forward_mm: f64,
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
    #[serde(default)]
    pub start: StartPose,
}

impl Default for RobotConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            scene: Scene::default(),
            left_motor: "M_left".into(),
            right_motor: "M_right".into(),
            line_sensors: Vec::new(),
            color_sensor: String::new(),
            color_sensor_offset_mm: 0.0,
            color_sensor_forward_mm: 0.0,
            buzzer: String::new(),
            lcd: String::new(),
            actuator_switch: String::new(),
            chassis: ChassisConfig::default(),
            profile: SimProfile::Deterministic,
            start: StartPose::default(),
        }
    }
}

impl RobotConfig {
    pub fn start_pose(&self) -> (f64, f64, f64) {
        (
            self.start.x_mm,
            self.start.y_mm,
            self.start.heading_deg.to_radians(),
        )
    }

    pub fn color_sensor_position(&self) -> (f64, f64) {
        (
            self.color_sensor_offset_mm,
            if self.color_sensor_forward_mm != 0.0 {
                self.color_sensor_forward_mm
            } else {
                self.chassis.sensor_forward_mm * 0.55
            },
        )
    }
}

/// Runtime faults injected from the debugger.  They never alter the user's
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
    /// Generic surface class: `floor`, `line` or `object`.
    pub kind: String,
    /// Object label when the surface is a coloured object (empty otherwise).
    pub label: String,
    pub rgb: [u8; 3],
    pub on_line: bool,
    pub on_marker: bool,
    pub finish: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LineReading {
    pub id: String,
    pub component: String,
    pub x_mm: f64,
    pub y_mm: f64,
    /// True when the sensing spot is over a dark line.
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
    /// Human-readable surface name (object label, `line` or `floor`).
    pub name: String,
    pub surface: Surface,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeepEvent {
    pub ts_ms: u64,
    pub on: bool,
    pub x_mm: f64,
    pub y_mm: f64,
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
    pub beeps: Vec<BeepEvent>,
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
}

impl World {
    pub fn new(config: RobotConfig) -> Self {
        let (x, y, heading) = config.start_pose();
        let background = config.scene.background;
        let mut world = Self {
            pose: Pose {
                x_mm: x,
                y_mm: y,
                heading_rad: heading,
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
                rgb: background,
                clear: 0,
                red: 0,
                green: 0,
                blue: 0,
                name: "floor".into(),
                surface: Surface {
                    kind: "floor".into(),
                    label: String::new(),
                    rgb: background,
                    on_line: false,
                    on_marker: false,
                    finish: "matte".into(),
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
            config,
        };
        world.update_sensors();
        world
    }

    pub fn reset(&mut self) {
        *self = World::new(self.config.clone());
    }

    pub fn set_pose(&mut self, x_mm: f64, y_mm: f64, heading_rad: f64) {
        self.pose.x_mm = x_mm;
        self.pose.y_mm = y_mm;
        self.pose.heading_rad = normalize_angle(heading_rad);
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
        self.update_sensors();
        if elapsed_ms.saturating_sub(self.last_trajectory_ms) >= 50 {
            self.last_trajectory_ms = elapsed_ms;
            if self.trajectory.len() < 6000 {
                self.trajectory.push([self.pose.x_mm, self.pose.y_mm]);
            }
        }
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
        self.beeps.push(BeepEvent {
            ts_ms: elapsed_ms,
            on,
            x_mm: self.pose.x_mm,
            y_mm: self.pose.y_mm,
        });
        if self.beeps.len() > 500 {
            self.beeps.remove(0);
        }
        self.events.push(format!(
            "{elapsed_ms} ms: buzzer {} at ({:.0}, {:.0})",
            if on { "ON" } else { "off" },
            self.pose.x_mm,
            self.pose.y_mm
        ));
        if self.events.len() > 200 {
            self.events.remove(0);
        }
    }

    pub fn update_sensors(&mut self) {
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
            let threshold = self
                .config
                .scene
                .nearest_path(sx, sy)
                .map(|(path, dist)| dist <= cfg.sensitivity_mm.max(path.width_mm * 0.5))
                .unwrap_or(false);
            let mut on_line = threshold;
            if self.faults.line_loss {
                on_line = false;
            }
            // Digital comparator polarity: active-low modules pull the output
            // low over the dark line.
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
        let (ox, oy) = self.config.color_sensor_position();
        let (cx, cy) = transform(
            self.pose.x_mm,
            self.pose.y_mm,
            self.pose.heading_rad,
            oy,
            ox,
        );
        let surface = self.surface_at(cx, cy);
        let rgb = surface.rgb;
        let clear = (rgb[0] as u32 + rgb[1] as u32 + rgb[2] as u32) / 3;
        let name = if !surface.label.is_empty() {
            surface.label.clone()
        } else {
            surface.kind.clone()
        };
        self.color = ColorReading {
            rgb,
            clear: clear * 97,
            red: rgb[0] as u32 * 101,
            green: rgb[1] as u32 * 101,
            blue: rgb[2] as u32 * 101,
            name,
            surface,
        };
    }

    /// Surface under a point, in physical priority order: coloured object,
    /// detectable path, background floor.
    pub fn surface_at(&self, x: f64, y: f64) -> Surface {
        if let Some(obj) = self.config.scene.object_at(x, y) {
            return Surface {
                kind: "object".into(),
                label: obj.label.clone(),
                rgb: obj.color,
                on_line: false,
                on_marker: true,
                finish: obj.surface.clone(),
            };
        }
        if let Some((path, dist)) = self.config.scene.nearest_path(x, y) {
            if dist <= path.width_mm * 0.5 {
                return Surface {
                    kind: "line".into(),
                    label: path.label.clone(),
                    rgb: path.color,
                    on_line: true,
                    on_marker: false,
                    finish: "matte".into(),
                };
            }
        }
        Surface {
            kind: "floor".into(),
            label: String::new(),
            rgb: self.config.scene.background,
            on_line: false,
            on_marker: false,
            finish: "matte".into(),
        }
    }

    /// Distance from a point to the nearest path centre line, or infinity.
    pub fn distance_to_line(&self, x: f64, y: f64) -> f64 {
        self.config.scene.line_distance(x, y)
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
            beeps: self.beeps.clone(),
            events: self.events.clone(),
            sim_time_ms: self.sim_time_ms,
            profile: self.config.profile,
        }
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

/* ------------------------------------------------------------------ */
/* tests                                                               */
/* ------------------------------------------------------------------ */

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{PathObject, SceneObject};

    fn world() -> World {
        let mut cfg = RobotConfig::default();
        cfg.start = StartPose {
            x_mm: 150.0,
            y_mm: 450.0,
            heading_deg: 90.0,
        };
        cfg.scene.paths = vec![
            PathObject::new(vec![[150.0, 0.0], [150.0, 900.0]]),
            PathObject::new(vec![[0.0, 600.0], [150.0, 600.0]]),
        ];
        cfg.scene
            .objects
            .push(SceneObject::marker(600.0, 300.0, 50.0, [200, 40, 40]));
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
    fn starts_at_the_configured_pose() {
        let w = world();
        assert_eq!(w.pose.x_mm, 150.0);
        assert_eq!(w.pose.y_mm, 450.0);
        assert!((w.pose.heading_rad - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    }

    #[test]
    fn straight_motion_moves_south_from_the_start() {
        let mut w = world();
        for _ in 0..100 {
            w.tick(0.01, 1.0, 1.0, true, 10);
        }
        assert!(w.pose.y_mm > 550.0);
        assert!((w.pose.x_mm - 150.0).abs() < 2.0);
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
    fn line_sensor_detects_the_path_under_it() {
        let mut w = world();
        w.set_pose(150.0, 600.0, std::f64::consts::FRAC_PI_2);
        let c = w.line_sensors.iter().find(|s| s.id == "C").unwrap();
        let l = w.line_sensors.iter().find(|s| s.id == "L").unwrap();
        let r = w.line_sensors.iter().find(|s| s.id == "R").unwrap();
        assert!((c.x_mm - 150.0).abs() < 0.01 && (c.y_mm - 630.0).abs() < 0.01);
        assert!((l.x_mm - 170.0).abs() < 0.01);
        assert!((r.x_mm - 130.0).abs() < 0.01);
        assert!(c.on_line);
        assert_eq!(&c.surface.kind, "line");
    }

    #[test]
    fn line_sensor_ignores_decorative_paths() {
        let mut cfg = RobotConfig::default();
        let mut path = PathObject::new(vec![[0.0, 200.0], [1000.0, 200.0]]);
        path.detectable = false;
        cfg.scene.paths.push(path);
        cfg.start = StartPose {
            x_mm: 100.0,
            y_mm: 180.0,
            heading_deg: 90.0,
        };
        cfg.line_sensors = vec![LineSensorConfig {
            id: "C".into(),
            component: "S_C".into(),
            offset_mm: 0.0,
            forward_mm: 20.0,
            active_low: true,
            sensitivity_mm: 9.0,
            rotation_deg: 0.0,
        }];
        let w = World::new(cfg);
        assert!(!w.line_sensors[0].on_line);
    }

    #[test]
    fn color_sensor_reads_objects_and_floor() {
        let w = world();
        let marker = w.surface_at(600.0, 300.0);
        assert_eq!(marker.kind, "object");
        assert_eq!(marker.rgb, [200, 40, 40]);
        let floor = w.surface_at(900.0, 100.0);
        assert_eq!(floor.kind, "floor");
        assert_eq!(floor.rgb, w.config.scene.background);
    }

    #[test]
    fn color_sensor_position_is_configurable() {
        let mut cfg = RobotConfig::default();
        cfg.start = StartPose {
            x_mm: 100.0,
            y_mm: 100.0,
            heading_deg: 0.0,
        };
        cfg.color_sensor_forward_mm = 50.0;
        cfg.color_sensor_offset_mm = -10.0;
        cfg.scene
            .objects
            .push(SceneObject::marker(150.0, 90.0, 30.0, [0, 200, 0]));
        let w = World::new(cfg);
        assert_eq!(w.color.surface.kind, "object");
        assert_eq!(w.color.rgb, [0, 200, 0]);
    }

    #[test]
    fn actuator_power_cuts_motion_but_not_pose_updates() {
        let mut w = world();
        for _ in 0..100 {
            w.tick(0.01, 1.0, 1.0, false, 10);
        }
        assert!(w.pose.y_mm < 550.0);
        assert!(!w.actuator_power);
    }

    #[test]
    fn beeps_are_generic_telemetry() {
        let mut w = world();
        w.set_beep(true, 120);
        w.set_beep(false, 220);
        assert_eq!(w.beeps.len(), 2);
        assert!(w.beeps[0].on);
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
