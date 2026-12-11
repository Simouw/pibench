//! Official *Convoyeur de fonds robotisé* city instance format.
//!
//! Source of truth: `Project_PI_Smart_Robot_2026.pdf`, sections 1.2–1.4.
//!
//! ```text
//! 5              width (cells per side)
//! 6S             depot cell followed by the initial orientation
//! 8              truck capacity
//! 1-2            bidirectional passage between two adjacent cells
//! ...
//! 11 3 30        bank cell, volume, amount
//! ...
//! .              end of file
//! ```
//!
//! Cells are numbered row-major from 1 (top-left) to `width * width`.
//! This module contains only the map and the independent planning oracle.  It
//! has no access to the student's process: the reference amount can therefore
//! never leak into the robot's sensor API.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Initial / current heading.  `O` is *ouest* (west), as in the specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Orientation {
    N,
    E,
    S,
    O,
}

impl Orientation {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "N" => Some(Orientation::N),
            "E" => Some(Orientation::E),
            "S" => Some(Orientation::S),
            "O" | "W" => Some(Orientation::O),
            _ => None,
        }
    }

    pub fn as_char(self) -> char {
        match self {
            Orientation::N => 'N',
            Orientation::E => 'E',
            Orientation::S => 'S',
            Orientation::O => 'O',
        }
    }

    /// World vector in millimetres.  X grows east, Y grows south (screen
    /// convention), so north is negative Y.
    pub fn vector(self) -> (f64, f64) {
        match self {
            Orientation::N => (0.0, -1.0),
            Orientation::E => (1.0, 0.0),
            Orientation::S => (0.0, 1.0),
            Orientation::O => (-1.0, 0.0),
        }
    }

    /// Heading angle in radians, 0 = east, positive clockwise on screen.
    pub fn angle(self) -> f64 {
        match self {
            Orientation::E => 0.0,
            Orientation::S => std::f64::consts::FRAC_PI_2,
            Orientation::O => std::f64::consts::PI,
            Orientation::N => -std::f64::consts::FRAC_PI_2,
        }
    }

    pub fn from_angle(angle: f64) -> Self {
        let two_pi = std::f64::consts::TAU;
        let a = angle.rem_euclid(two_pi);
        let q = ((a / (std::f64::consts::FRAC_PI_2)).round() as i64).rem_euclid(4);
        match q {
            0 => Orientation::E,
            1 => Orientation::S,
            2 => Orientation::O,
            _ => Orientation::N,
        }
    }

    pub fn turn_left(self) -> Self {
        match self {
            Orientation::N => Orientation::O,
            Orientation::O => Orientation::S,
            Orientation::S => Orientation::E,
            Orientation::E => Orientation::N,
        }
    }

    pub fn turn_right(self) -> Self {
        match self {
            Orientation::N => Orientation::E,
            Orientation::E => Orientation::S,
            Orientation::S => Orientation::O,
            Orientation::O => Orientation::N,
        }
    }

    pub fn opposite(self) -> Self {
        self.turn_left().turn_left()
    }

    /// Direction from one adjacent cell to another, if they are adjacent.
    pub fn between(from: u32, to: u32, width: u32) -> Option<Self> {
        let (fc, fr) = cell_col_row(from, width)?;
        let (tc, tr) = cell_col_row(to, width)?;
        let dc = tc as i64 - fc as i64;
        let dr = tr as i64 - fr as i64;
        match (dc, dr) {
            (0, -1) => Some(Orientation::N),
            (1, 0) => Some(Orientation::E),
            (0, 1) => Some(Orientation::S),
            (-1, 0) => Some(Orientation::O),
            _ => None,
        }
    }
}

pub fn cell_col_row(cell: u32, width: u32) -> Option<(u32, u32)> {
    if cell == 0 || width == 0 || cell > width * width {
        return None;
    }
    let i = cell - 1;
    Some((i % width + 1, i / width + 1))
}

pub fn cell_number(col: u32, row: u32, width: u32) -> Option<u32> {
    if col == 0 || row == 0 || col > width || row > width {
        return None;
    }
    Some((row - 1) * width + col)
}

/// A bank marker in the city.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bank {
    pub cell: u32,
    pub volume: u32,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct City {
    pub width: u32,
    pub depot: u32,
    pub orientation: Orientation,
    pub capacity: u32,
    /// Normalised `(low, high)` pairs.  Passages are bidirectional.
    #[serde(default)]
    pub passages: Vec<(u32, u32)>,
    #[serde(default)]
    pub banks: Vec<Bank>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CityError {
    /// 1-based line in the source text, 0 for whole-file errors.
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for CityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.line == 0 {
            write!(f, "{}", self.message)
        } else {
            write!(f, "line {}: {}", self.line, self.message)
        }
    }
}

impl City {
    pub fn cells(&self) -> u32 {
        self.width * self.width
    }

    pub fn bank(&self, cell: u32) -> Option<&Bank> {
        self.banks.iter().find(|b| b.cell == cell)
    }

    pub fn bank_mut(&mut self, cell: u32) -> Option<&mut Bank> {
        self.banks.iter_mut().find(|b| b.cell == cell)
    }

    pub fn has_passage(&self, a: u32, b: u32) -> bool {
        self.passages
            .iter()
            .any(|&(x, y)| (x == a && y == b) || (x == b && y == a))
    }

    pub fn add_passage(&mut self, a: u32, b: u32) -> bool {
        if a == b || self.has_passage(a, b) {
            return false;
        }
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        self.passages.push((lo, hi));
        self.passages.sort_unstable();
        true
    }

    pub fn remove_passage(&mut self, a: u32, b: u32) -> bool {
        let before = self.passages.len();
        self.passages
            .retain(|&(x, y)| !((x == a && y == b) || (x == b && y == a)));
        self.passages.len() != before
    }

    pub fn neighbours(&self, cell: u32) -> Vec<(Orientation, u32)> {
        let mut out = Vec::new();
        for &(a, b) in &self.passages {
            if a == cell {
                if let Some(d) = Orientation::between(a, b, self.width) {
                    out.push((d, b));
                }
            } else if b == cell {
                if let Some(d) = Orientation::between(b, a, self.width) {
                    out.push((d, a));
                }
            }
        }
        out.sort_by_key(|(d, _)| match d {
            Orientation::N => 0,
            Orientation::E => 1,
            Orientation::S => 2,
            Orientation::O => 3,
        });
        out
    }

    pub fn neighbour(&self, cell: u32, dir: Orientation) -> Option<u32> {
        self.neighbours(cell)
            .into_iter()
            .find(|(d, _)| *d == dir)
            .map(|(_, c)| c)
    }

    /// A cell forces an `AV` command to stop when it is an intersection, a
    /// bend, a dead end or a bank.
    pub fn is_stop_cell(&self, cell: u32) -> bool {
        if self.bank(cell).is_some() {
            return true;
        }
        let ns = self.neighbours(cell);
        match ns.len() {
            0 | 1 => true,
            2 => {
                // A straight-through degree-2 cell is not a decision.
                let (d0, _) = ns[0];
                let (d1, _) = ns[1];
                d0 != d1.opposite()
            }
            _ => true,
        }
    }

    /// Cells crossed by `AV` from `cell` in `heading`, including the cell the
    /// robot stands on when it starts (for path recording) and the final stop.
    pub fn av_path(&self, cell: u32, heading: Orientation) -> Result<Vec<u32>, String> {
        let mut path = vec![cell];
        let mut current = cell;
        for _ in 0..self.cells() + 1 {
            let Some(next) = self.neighbour(current, heading) else {
                return Err(format!(
                    "AV would leave the road at cell {current} heading {}",
                    heading.as_char()
                ));
            };
            path.push(next);
            current = next;
            if self.is_stop_cell(current) {
                return Ok(path);
            }
        }
        Err(format!("AV from cell {cell} never reaches a stop"))
    }

    /// Validated parse of the official text format.  All errors are returned
    /// together so an editor can point at every bad line.
    pub fn parse(text: &str) -> Result<Self, Vec<CityError>> {
        let mut errors = Vec::new();
        let mut meaningful: Vec<(usize, &str)> = Vec::new();
        for (i, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            meaningful.push((i + 1, line));
        }
        if meaningful.is_empty() {
            return Err(vec![CityError {
                line: 0,
                message: "the instance is empty".into(),
            }]);
        }
        let mut idx = 0usize;
        let take = |idx: &mut usize| -> Option<(usize, &str)> {
            let v = meaningful.get(*idx).copied();
            *idx += 1;
            v
        };

        let Some((l1, width_s)) = take(&mut idx) else {
            return Err(vec![CityError {
                line: 0,
                message: "missing grid width".into(),
            }]);
        };
        let width: u32 = match width_s.parse() {
            Ok(w) if (1..=50).contains(&w) => w,
            Ok(w) => {
                errors.push(CityError {
                    line: l1,
                    message: format!("grid width {w} is outside 1..50"),
                });
                0
            }
            Err(_) => {
                errors.push(CityError {
                    line: l1,
                    message: format!("grid width '{width_s}' is not an integer"),
                });
                0
            }
        };

        let Some((l2, depot_s)) = take(&mut idx) else {
            return Err(vec![CityError {
                line: 0,
                message: "missing depot cell and orientation (e.g. 6S)".into(),
            }]);
        };
        let digits: String = depot_s.chars().take_while(|c| c.is_ascii_digit()).collect();
        let orient_s = &depot_s[digits.len()..];
        let depot: u32 = digits.parse().unwrap_or(0);
        let orientation = Orientation::parse(orient_s).unwrap_or_else(|| {
            errors.push(CityError {
                line: l2,
                message: format!(
                    "depot '{depot_s}' must be a cell number followed by N, E, S or O (no space)"
                ),
            });
            Orientation::N
        });
        if width > 0 && (depot == 0 || depot > width * width) {
            errors.push(CityError {
                line: l2,
                message: format!("depot cell {depot} is outside 1..{}", width * width),
            });
        }

        let Some((l3, cap_s)) = take(&mut idx) else {
            return Err(vec![CityError {
                line: 0,
                message: "missing truck capacity".into(),
            }]);
        };
        let capacity: u32 = cap_s.parse().unwrap_or_else(|_| {
            errors.push(CityError {
                line: l3,
                message: format!("capacity '{cap_s}' is not an integer"),
            });
            0
        });

        let mut passages: Vec<(u32, u32)> = Vec::new();
        let mut banks: Vec<Bank> = Vec::new();
        let mut seen_end = false;
        while let Some((ln, line)) = take(&mut idx) {
            if line == "." {
                seen_end = true;
                break;
            }
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.len() == 1 && fields[0].contains('-') {
                let parts: Vec<&str> = fields[0].split('-').collect();
                if parts.len() != 2 {
                    errors.push(CityError {
                        line: ln,
                        message: format!("passage '{line}' must be written cell-cell"),
                    });
                    continue;
                }
                let a: u32 = match parts[0].parse() {
                    Ok(v) => v,
                    Err(_) => {
                        errors.push(CityError {
                            line: ln,
                            message: format!("passage '{line}' has a non-numeric cell"),
                        });
                        continue;
                    }
                };
                let b: u32 = match parts[1].parse() {
                    Ok(v) => v,
                    Err(_) => {
                        errors.push(CityError {
                            line: ln,
                            message: format!("passage '{line}' has a non-numeric cell"),
                        });
                        continue;
                    }
                };
                if width > 0 {
                    if a == 0 || b == 0 || a > width * width || b > width * width {
                        errors.push(CityError {
                            line: ln,
                            message: format!(
                                "passage '{line}' uses a cell outside 1..{}",
                                width * width
                            ),
                        });
                        continue;
                    }
                    if Orientation::between(a, b, width).is_none() {
                        errors.push(CityError {
                            line: ln,
                            message: format!("passage '{line}' does not connect adjacent cells"),
                        });
                        continue;
                    }
                }
                if passages
                    .iter()
                    .any(|&(x, y)| (x == a && y == b) || (x == b && y == a))
                {
                    errors.push(CityError {
                        line: ln,
                        message: format!("duplicate passage '{line}'"),
                    });
                } else {
                    passages.push(if a < b { (a, b) } else { (b, a) });
                }
            } else if fields.len() == 3 {
                let cell: u32 = match fields[0].parse() {
                    Ok(v) => v,
                    Err(_) => {
                        errors.push(CityError {
                            line: ln,
                            message: format!("bank cell '{}' is not an integer", fields[0]),
                        });
                        continue;
                    }
                };
                let volume: u32 = match fields[1].parse() {
                    Ok(v) => v,
                    Err(_) => {
                        errors.push(CityError {
                            line: ln,
                            message: format!("bank volume '{}' is not an integer", fields[1]),
                        });
                        continue;
                    }
                };
                let amount: u32 = match fields[2].parse() {
                    Ok(v) => v,
                    Err(_) => {
                        errors.push(CityError {
                            line: ln,
                            message: format!("bank amount '{}' is not an integer", fields[2]),
                        });
                        continue;
                    }
                };
                if width > 0 && (cell == 0 || cell > width * width) {
                    errors.push(CityError {
                        line: ln,
                        message: format!("bank cell {cell} is outside 1..{}", width * width),
                    });
                } else if banks.iter().any(|b| b.cell == cell) {
                    errors.push(CityError {
                        line: ln,
                        message: format!("bank cell {cell} is declared twice"),
                    });
                } else {
                    banks.push(Bank {
                        cell,
                        volume,
                        amount,
                    });
                }
            } else {
                errors.push(CityError {
                    line: ln,
                    message: format!(
                        "unrecognised line '{line}' (expected cell-cell, 'cell volume amount' or '.')"
                    ),
                });
            }
        }
        if !seen_end {
            errors.push(CityError {
                line: meaningful.last().map(|(l, _)| *l).unwrap_or(0),
                message: "missing the final '.' line".into(),
            });
        }
        if let Some(extra) = meaningful.get(idx) {
            errors.push(CityError {
                line: extra.0,
                message: "content after the final '.' line".into(),
            });
        }
        if errors.is_empty() {
            let city = City {
                width,
                depot,
                orientation,
                capacity,
                passages,
                banks,
            };
            city.validate().map_err(|e| vec![e])?;
            Ok(city)
        } else {
            Err(errors)
        }
    }

    /// Semantic validation after parsing or editing.
    pub fn validate(&self) -> Result<(), CityError> {
        if !(1..=50).contains(&self.width) {
            return Err(CityError {
                line: 0,
                message: format!("grid width {} is outside 1..50", self.width),
            });
        }
        if self.depot == 0 || self.depot > self.cells() {
            return Err(CityError {
                line: 0,
                message: format!("depot cell {} is outside 1..{}", self.depot, self.cells()),
            });
        }
        if self.capacity == 0 {
            return Err(CityError {
                line: 0,
                message: "capacity must be at least 1".into(),
            });
        }
        let mut seen = BTreeSet::new();
        for &(a, b) in &self.passages {
            if a == 0 || b == 0 || a > self.cells() || b > self.cells() {
                return Err(CityError {
                    line: 0,
                    message: format!("passage {a}-{b} uses a cell outside the grid"),
                });
            }
            if Orientation::between(a, b, self.width).is_none() {
                return Err(CityError {
                    line: 0,
                    message: format!("passage {a}-{b} does not connect adjacent cells"),
                });
            }
            let key = (a.min(b), a.max(b));
            if !seen.insert(key) {
                return Err(CityError {
                    line: 0,
                    message: format!("duplicate passage {a}-{b}"),
                });
            }
        }
        let mut cells = BTreeSet::new();
        for b in &self.banks {
            if b.cell == 0 || b.cell > self.cells() {
                return Err(CityError {
                    line: 0,
                    message: format!("bank cell {} is outside the grid", b.cell),
                });
            }
            if !cells.insert(b.cell) {
                return Err(CityError {
                    line: 0,
                    message: format!("bank cell {} is declared twice", b.cell),
                });
            }
            if b.cell == self.depot {
                return Err(CityError {
                    line: 0,
                    message: "a bank cannot share the depot cell".into(),
                });
            }
        }
        Ok(())
    }

    /// Exact official text format (canonical passage/bank order).
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("{}\n", self.width));
        out.push_str(&format!("{}{}\n", self.depot, self.orientation.as_char()));
        out.push_str(&format!("{}\n", self.capacity));
        let mut ps = self.passages.clone();
        ps.sort_unstable();
        for (a, b) in ps {
            out.push_str(&format!("{a}-{b}\n"));
        }
        let mut banks = self.banks.clone();
        banks.sort_by_key(|b| b.cell);
        for b in banks {
            out.push_str(&format!("{} {} {}\n", b.cell, b.volume, b.amount));
        }
        out.push_str(".\n");
        out
    }

    /// Grid position of a cell centre, in millimetres.
    pub fn cell_center(&self, cell: u32, cell_size_mm: f64) -> Option<(f64, f64)> {
        let (col, row) = cell_col_row(cell, self.width)?;
        Some((
            (col as f64 - 0.5) * cell_size_mm,
            (row as f64 - 0.5) * cell_size_mm,
        ))
    }

    pub fn world_size(&self, cell_size_mm: f64) -> (f64, f64) {
        (
            self.width as f64 * cell_size_mm,
            self.width as f64 * cell_size_mm,
        )
    }

    /// The official five-by-five example from the specification.
    pub fn official_example() -> Self {
        City {
            width: 5,
            depot: 6,
            orientation: Orientation::S,
            capacity: 8,
            passages: vec![
                (1, 2),
                (1, 6),
                (2, 3),
                (2, 7),
                (3, 4),
                (4, 5),
                (5, 10),
                (6, 7),
                (6, 11),
                (7, 8),
                (8, 13),
                (9, 10),
                (9, 14),
                (10, 15),
                (11, 16),
                (11, 12),
                (12, 17),
                (12, 13),
                (13, 14),
                (14, 19),
                (15, 20),
                (16, 21),
                (17, 22),
                (18, 19),
                (18, 23),
                (19, 20),
                (20, 25),
                (21, 22),
                (22, 23),
                (23, 24),
                (24, 25),
            ],
            banks: vec![
                Bank {
                    cell: 11,
                    volume: 3,
                    amount: 30,
                },
                Bank {
                    cell: 13,
                    volume: 4,
                    amount: 70,
                },
                Bank {
                    cell: 18,
                    volume: 1,
                    amount: 15,
                },
                Bank {
                    cell: 20,
                    volume: 2,
                    amount: 50,
                },
                Bank {
                    cell: 22,
                    volume: 3,
                    amount: 50,
                },
            ],
        }
    }

    /// The reference tour printed in the specification.  Used by tests and by
    /// the default scenario; it is never fed to the student program.
    pub fn official_instructions() -> &'static str {
        "AV\nTG\nAV\nAV\nCOL\nAV\nTD\nAV\nTD\nAV\nCOL\nTG\nAV\nTD\nAV\nCOL\nAV\nTD\nAV\nAV\n.\n"
    }
}

/// One instruction of the planner protocol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Instruction {
    Av,
    Tg,
    Td,
    Col,
    End,
}

impl Instruction {
    pub fn parse(line: &str) -> Option<Self> {
        match line.trim() {
            "AV" => Some(Instruction::Av),
            "TG" => Some(Instruction::Tg),
            "TD" => Some(Instruction::Td),
            "COL" => Some(Instruction::Col),
            "." => Some(Instruction::End),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Instruction::Av => "AV",
            Instruction::Tg => "TG",
            Instruction::Td => "TD",
            Instruction::Col => "COL",
            Instruction::End => ".",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstructionParse {
    pub instructions: Vec<Instruction>,
    pub errors: Vec<String>,
    /// True when the final `.` was seen.
    pub terminated: bool,
}

pub fn parse_instructions(text: &str) -> InstructionParse {
    let mut instructions = Vec::new();
    let mut errors = Vec::new();
    let mut terminated = false;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if terminated {
            errors.push(format!("line {}: content after the final '.'", i + 1));
            continue;
        }
        match Instruction::parse(line) {
            Some(Instruction::End) => {
                instructions.push(Instruction::End);
                terminated = true;
            }
            Some(ins) => instructions.push(ins),
            None => errors.push(format!(
                "line {}: '{}' is not AV, TG, TD, COL or .",
                i + 1,
                line
            )),
        }
    }
    if !terminated {
        errors.push("the instruction stream does not end with '.'".into());
    }
    InstructionParse {
        instructions,
        errors,
        terminated,
    }
}

/// One step of the abstract instruction execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedStep {
    pub index: usize,
    pub instruction: Instruction,
    pub from_cell: u32,
    pub to_cell: u32,
    pub heading_before: Orientation,
    pub heading_after: Orientation,
    /// Cells traversed by AV (including both endpoints).
    pub passed: Vec<u32>,
    pub collect_cell: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedRoute {
    pub steps: Vec<PlannedStep>,
    pub final_cell: u32,
    pub final_heading: Orientation,
    pub collected: Vec<u32>,
    pub volume: u32,
    pub amount: u32,
    pub errors: Vec<String>,
}

/// Execute the instruction stream against the graph.  This is *not* a
/// line-follower: it only says what the stream means geometrically, so the
/// mission evaluator can compare intention with the robot's actual path.
pub fn trace_route(city: &City, instructions: &[Instruction]) -> PlannedRoute {
    let mut cell = city.depot;
    let mut heading = city.orientation;
    let mut steps = Vec::new();
    let mut collected: Vec<u32> = Vec::new();
    let mut volume = 0u32;
    let mut amount = 0u32;
    let mut errors = Vec::new();
    for (index, ins) in instructions.iter().enumerate() {
        let from_cell = cell;
        let heading_before = heading;
        let mut passed = vec![cell];
        let mut collect_cell = None;
        match ins {
            Instruction::Av => match city.av_path(cell, heading) {
                Ok(path) => {
                    passed = path;
                    cell = *passed.last().unwrap_or(&cell);
                }
                Err(e) => errors.push(format!("instruction {}: {e}", index + 1)),
            },
            Instruction::Tg => heading = heading.turn_left(),
            Instruction::Td => heading = heading.turn_right(),
            Instruction::Col => match city.bank(cell) {
                Some(b) => {
                    if collected.contains(&cell) {
                        errors.push(format!(
                            "instruction {}: bank {cell} is collected twice",
                            index + 1
                        ));
                    } else if volume + b.volume > city.capacity {
                        errors.push(format!(
                            "instruction {}: collecting bank {cell} exceeds capacity ({} + {} > {})",
                            index + 1,
                            volume,
                            b.volume,
                            city.capacity
                        ));
                    } else {
                        collected.push(cell);
                        volume += b.volume;
                        amount += b.amount;
                        collect_cell = Some(cell);
                    }
                }
                None => errors.push(format!(
                    "instruction {}: COL at cell {cell}, which has no bank",
                    index + 1
                )),
            },
            Instruction::End => {}
        }
        steps.push(PlannedStep {
            index,
            instruction: ins.clone(),
            from_cell,
            to_cell: cell,
            heading_before,
            heading_after: heading,
            passed,
            collect_cell,
        });
    }
    PlannedRoute {
        steps,
        final_cell: cell,
        final_heading: heading,
        collected,
        volume,
        amount,
        errors,
    }
}

/* ------------------------------------------------------------------ */
/* reference oracle                                                    */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OracleResult {
    pub max_amount: u32,
    /// All subsets that reach `max_amount` within capacity when the city has
    /// at most 24 banks (the official instances are far smaller).
    pub optimal_sets: Vec<Vec<u32>>,
    pub explores: u64,
    pub truncated: bool,
}

/// Independent 0/1 knapsack oracle.  Kept out of the engine and never exposed
/// to the running program; tests and the mission report use it only after the
/// fact.
pub fn oracle_city(city: &City) -> OracleResult {
    #[derive(Clone, Copy)]
    struct State {
        amount: u32,
        set_bits: u64,
    }
    let n = city.banks.len();
    let mut dp: Vec<HashMap<u32, State>> = vec![HashMap::new(); n + 1];
    dp[0].insert(
        0,
        State {
            amount: 0,
            set_bits: 0,
        },
    );
    let mut explores = 0u64;
    for (i, bank) in city.banks.iter().enumerate() {
        let prev = dp[i].clone();
        for (vol, st) in prev {
            explores += 1;
            let e = dp[i + 1].entry(vol).or_insert(st);
            if st.amount > e.amount {
                *e = st;
            }
            let nv = vol + bank.volume;
            if nv <= city.capacity {
                let cand = State {
                    amount: st.amount + bank.amount,
                    set_bits: st.set_bits | (1u64 << (i.min(63) as u64)),
                };
                let slot = dp[i + 1].entry(nv).or_insert(cand);
                if cand.amount > slot.amount {
                    *slot = cand;
                }
            }
        }
    }
    let max_amount = dp[n].values().map(|s| s.amount).max().unwrap_or(0);
    let mut optimal_sets = Vec::new();
    let truncated = n > 24;
    if !truncated {
        // Enumerate exact optimal subsets so both official selections are
        // reported, not just one arbitrary DP witness.
        let limit = 1u64 << n as u64;
        for mask in 0..limit {
            let mut vol = 0u32;
            let mut amt = 0u32;
            let mut cells = Vec::new();
            for (i, b) in city.banks.iter().enumerate() {
                if mask & (1u64 << i) != 0 {
                    vol = vol.saturating_add(b.volume);
                    amt = amt.saturating_add(b.amount);
                    cells.push(b.cell);
                }
            }
            if vol <= city.capacity && amt == max_amount {
                optimal_sets.push(cells);
            }
        }
        optimal_sets.sort();
        optimal_sets.dedup();
    } else {
        // Large instances: one DP witness is enough for a sanity check.
        if let Some((_, st)) = dp[n].iter().max_by_key(|(_, s)| s.amount) {
            let mut cells = Vec::new();
            for (i, b) in city.banks.iter().enumerate().take(64) {
                if st.set_bits & (1u64 << i) != 0 {
                    cells.push(b.cell);
                }
            }
            optimal_sets.push(cells);
        }
    }
    OracleResult {
        max_amount,
        optimal_sets,
        explores,
        truncated,
    }
}

/// Shortest path through the road graph (used by diagnostics, never by the
/// student's driver).
pub fn shortest_path(city: &City, from: u32, to: u32) -> Option<Vec<u32>> {
    if from == to {
        return Some(vec![from]);
    }
    let mut prev: BTreeMap<u32, u32> = BTreeMap::new();
    let mut queue = std::collections::VecDeque::new();
    queue.push_back(from);
    let mut seen = BTreeSet::new();
    seen.insert(from);
    while let Some(c) = queue.pop_front() {
        for (_, n) in city.neighbours(c) {
            if seen.insert(n) {
                prev.insert(n, c);
                if n == to {
                    let mut path = vec![to];
                    let mut cur = to;
                    while let Some(&p) = prev.get(&cur) {
                        path.push(p);
                        cur = p;
                    }
                    path.reverse();
                    return Some(path);
                }
                queue.push_back(n);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_example_parses_and_round_trips() {
        let city = City::official_example();
        let text = city.to_text();
        let parsed = City::parse(&text).expect("official example");
        assert_eq!(parsed.to_text(), text);
        assert_eq!(parsed.banks, city.banks);
        assert_eq!(parsed.orientation, city.orientation);
    }

    #[test]
    fn official_example_oracle_has_both_optimal_sets() {
        let city = City::official_example();
        let r = oracle_city(&city);
        assert_eq!(r.max_amount, 135);
        assert!(r.optimal_sets.contains(&vec![13, 18, 22]));
        assert!(r.optimal_sets.contains(&vec![13, 18, 20]));
        assert!(!r.optimal_sets.is_empty());
    }

    #[test]
    fn official_route_is_valid_and_collects_135() {
        let city = City::official_example();
        let parsed = parse_instructions(City::official_instructions());
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        let route = trace_route(&city, &parsed.instructions);
        assert!(route.errors.is_empty(), "{:?}", route.errors);
        assert_eq!(route.collected, vec![13, 18, 22]);
        assert_eq!(route.volume, 8);
        assert_eq!(route.amount, 135);
        assert_eq!(route.final_cell, 6);
    }

    #[test]
    fn official_route_matches_spec_cells() {
        // Cell 11 is passed twice without a beep: the stream above only has
        // COL commands at 11, 13 and 18/22.  Validate the AV stop semantics.
        let city = City::official_example();
        let route = trace_route(
            &city,
            &[
                Instruction::Av,
                Instruction::Tg,
                Instruction::Av,
                Instruction::Av,
                Instruction::Col,
            ],
        );
        let stops: Vec<u32> = route.steps.iter().map(|s| s.to_cell).collect();
        assert_eq!(stops, vec![11, 11, 12, 13, 13]);
        assert_eq!(route.collected, vec![13]);
    }

    #[test]
    fn malformed_instances_report_lines() {
        let errs = City::parse("5\n6S\n8\n1-3\n.\n").unwrap_err();
        assert!(errs.iter().any(|e| e.line == 4));
        let errs = City::parse("5\n6S\n8\n1-2\n").unwrap_err();
        assert!(errs.iter().any(|e| e.message.contains("final '.'")));
        let errs = City::parse("5\n6X\n8\n.\n").unwrap_err();
        assert!(errs.iter().any(|e| e.line == 2));
    }

    #[test]
    fn av_stops_at_bank_and_decision() {
        let city = City::official_example();
        // From depot 6 heading S, AV stops at 11 because it is a bank.
        assert_eq!(city.av_path(6, Orientation::S).unwrap(), vec![6, 11]);
        // From 1 heading E, 2 is a decision (degree 3), so AV stops at 2.
        assert_eq!(city.av_path(1, Orientation::E).unwrap(), vec![1, 2]);
        // 3 -> 4 is straight; 5 bends towards 10, so the stop is 5.
        assert_eq!(city.av_path(3, Orientation::E).unwrap(), vec![3, 4, 5]);
    }

    #[test]
    fn shortest_path_uses_passages() {
        let city = City::official_example();
        let p = shortest_path(&city, 6, 22).unwrap();
        assert_eq!(p.first(), Some(&6));
        assert_eq!(p.last(), Some(&22));
    }
}
