//! Generic two-dimensional physical scene for the robotics sandbox.
//!
//! A scene is just geometry and colour: paths drawn on the floor, coloured
//! objects placed on top of it, and a background surface.  PiBench assigns no
//! goal, score or role to any object; those meanings belong to the user's
//! project, not to the simulator.
//!
//! Coordinates are millimetres.  X grows east (right), Y grows south (down),
//! angles are clockwise from east.

use serde::{Deserialize, Serialize};

fn default_width() -> f64 {
    1200.0
}
fn default_height() -> f64 {
    800.0
}
fn default_background() -> [u8; 3] {
    [236, 236, 231]
}
fn default_line_width() -> f64 {
    18.0
}
fn default_line_color() -> [u8; 3] {
    [22, 22, 24]
}
fn default_true() -> bool {
    true
}
fn default_surface() -> String {
    "matte".into()
}

/// A polyline drawn on the floor.  Line sensors see its centre line; the
/// rendered stroke has `width_mm`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathObject {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
    #[serde(default = "default_line_width")]
    pub width_mm: f64,
    #[serde(default = "default_line_color")]
    pub color: [u8; 3],
    /// When false the path is only decorative and line sensors ignore it.
    #[serde(default = "default_true")]
    pub detectable: bool,
}

impl PathObject {
    pub fn new(points: Vec<[f64; 2]>) -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            points,
            width_mm: default_line_width(),
            color: default_line_color(),
            detectable: true,
        }
    }
}

/// Shape of a physical object in the scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ObjectShape {
    Circle {
        #[serde(default = "default_radius")]
        radius_mm: f64,
    },
    Rect {
        #[serde(default = "default_object_width")]
        width_mm: f64,
        #[serde(default = "default_object_height")]
        height_mm: f64,
        #[serde(default)]
        rotation_deg: f64,
    },
}

fn default_radius() -> f64 {
    55.0
}
fn default_object_width() -> f64 {
    180.0
}
fn default_object_height() -> f64 {
    120.0
}

impl Default for ObjectShape {
    fn default() -> Self {
        ObjectShape::Circle {
            radius_mm: default_radius(),
        }
    }
}

/// A coloured physical object.  It is only geometry with a colour and a
/// surface name; nothing attaches a semantic role to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneObject {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    pub x_mm: f64,
    pub y_mm: f64,
    #[serde(default)]
    pub shape: ObjectShape,
    #[serde(default = "default_line_color")]
    pub color: [u8; 3],
    /// Higher layers are drawn above lower ones and win when they overlap.
    #[serde(default)]
    pub layer: i32,
    #[serde(default = "default_surface")]
    pub surface: String,
}

impl SceneObject {
    pub fn marker(x_mm: f64, y_mm: f64, radius_mm: f64, color: [u8; 3]) -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            x_mm,
            y_mm,
            shape: ObjectShape::Circle { radius_mm },
            color,
            layer: 0,
            surface: default_surface(),
        }
    }

    pub fn rect(
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
        rotation_deg: f64,
        color: [u8; 3],
    ) -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            x_mm,
            y_mm,
            shape: ObjectShape::Rect {
                width_mm,
                height_mm,
                rotation_deg,
            },
            color,
            layer: 0,
            surface: default_surface(),
        }
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        match self.shape {
            ObjectShape::Circle { radius_mm } => {
                let dx = x - self.x_mm;
                let dy = y - self.y_mm;
                dx * dx + dy * dy <= radius_mm * radius_mm
            }
            ObjectShape::Rect {
                width_mm,
                height_mm,
                rotation_deg,
            } => {
                let (sin, cos) = rotation_deg.to_radians().sin_cos();
                let dx = x - self.x_mm;
                let dy = y - self.y_mm;
                let lx = dx * cos + dy * sin;
                let ly = -dx * sin + dy * cos;
                lx.abs() <= width_mm * 0.5 && ly.abs() <= height_mm * 0.5
            }
        }
    }
}

/// The complete physical environment.  An empty scene is a valid sandbox: the
/// user adds paths and objects as needed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    #[serde(default = "default_width")]
    pub width_mm: f64,
    #[serde(default = "default_height")]
    pub height_mm: f64,
    /// Floor colour; the colour sensor reads it where nothing else is drawn.
    #[serde(default = "default_background")]
    pub background: [u8; 3],
    #[serde(default)]
    pub paths: Vec<PathObject>,
    #[serde(default)]
    pub objects: Vec<SceneObject>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            width_mm: default_width(),
            height_mm: default_height(),
            background: default_background(),
            paths: Vec::new(),
            objects: Vec::new(),
        }
    }
}

impl Scene {
    /// Distance from a point to the closest path centre line, if any.
    pub fn distance_to_line(&self, x: f64, y: f64) -> Option<f64> {
        self.paths
            .iter()
            .filter(|p| p.detectable && !p.points.is_empty())
            .map(|p| distance_to_path(x, y, &p.points))
            .reduce(f64::min)
    }

    /// Closest detectable path and its distance.
    pub fn nearest_path(&self, x: f64, y: f64) -> Option<(&PathObject, f64)> {
        self.paths
            .iter()
            .filter(|p| p.detectable && !p.points.is_empty())
            .map(|p| (p, distance_to_path(x, y, &p.points)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Alias used by older callers: distance to the nearest line, or infinity.
    pub fn line_distance(&self, x: f64, y: f64) -> f64 {
        self.distance_to_line(x, y).unwrap_or(f64::INFINITY)
    }

    /// True when the point is inside a physical object.
    pub fn object_at(&self, x: f64, y: f64) -> Option<&SceneObject> {
        self.objects
            .iter()
            .enumerate()
            .filter(|(_, o)| o.contains(x, y))
            .max_by_key(|(i, o)| (o.layer, *i))
            .map(|(_, o)| o)
    }
}

fn distance_to_path(px: f64, py: f64, points: &[[f64; 2]]) -> f64 {
    if points.len() == 1 {
        let dx = px - points[0][0];
        let dy = py - points[0][1];
        return (dx * dx + dy * dy).sqrt();
    }
    let mut best = f64::INFINITY;
    for pair in points.windows(2) {
        let d = point_segment_distance(px, py, pair[0][0], pair[0][1], pair[1][0], pair[1][1]);
        if d < best {
            best = d;
        }
    }
    best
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_scene_is_valid_and_has_no_lines() {
        let scene = Scene::default();
        assert!(scene.paths.is_empty());
        assert!(scene.objects.is_empty());
        assert_eq!(scene.distance_to_line(10.0, 10.0), None);
        assert!(scene.object_at(10.0, 10.0).is_none());
    }

    #[test]
    fn paths_support_straight_lines_and_curves() {
        let mut scene = Scene::default();
        scene.paths.push(PathObject::new(vec![
            [0.0, 0.0],
            [100.0, 0.0],
            [100.0, 100.0],
        ]));
        assert!((scene.line_distance(50.0, 10.0) - 10.0).abs() < 1e-9);
        assert!((scene.line_distance(90.0, 50.0) - 10.0).abs() < 1e-9);
        assert!(scene.line_distance(10.0, 90.0) > 50.0);
    }

    #[test]
    fn circles_and_rotated_rectangles_are_physical_objects() {
        let mut scene = Scene::default();
        scene
            .objects
            .push(SceneObject::marker(100.0, 100.0, 20.0, [255, 0, 0]));
        scene.objects.push(SceneObject::rect(
            300.0,
            200.0,
            200.0,
            40.0,
            90.0,
            [0, 0, 255],
        ));
        assert!(scene.object_at(110.0, 100.0).is_some());
        assert!(scene.object_at(130.0, 100.0).is_none());
        // 90 degree rotation turns the 200x40 rectangle into 40x200.
        assert!(scene.object_at(300.0, 280.0).is_some());
        assert!(scene.object_at(390.0, 200.0).is_none());
    }

    #[test]
    fn higher_layers_win_overlaps() {
        let mut scene = Scene::default();
        let mut low = SceneObject::marker(50.0, 50.0, 30.0, [1, 1, 1]);
        low.layer = 0;
        let mut high = SceneObject::marker(50.0, 50.0, 30.0, [2, 2, 2]);
        high.layer = 5;
        scene.objects.push(low);
        scene.objects.push(high);
        assert_eq!(scene.object_at(50.0, 50.0).unwrap().color, [2, 2, 2]);
    }

    #[test]
    fn decorative_paths_are_ignored_by_sensors() {
        let mut scene = Scene::default();
        let mut path = PathObject::new(vec![[0.0, 0.0], [100.0, 0.0]]);
        path.detectable = false;
        scene.paths.push(path);
        assert_eq!(scene.distance_to_line(50.0, 0.0), None);
    }
}
