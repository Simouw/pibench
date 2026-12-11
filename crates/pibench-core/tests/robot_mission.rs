//! Independent physical replay of the official example.
//!
//! This test deliberately uses its own tiny controller.  It is not shipped to
//! students and it does not use line sensors; it demonstrates that the
//! evaluator accepts a correct tour and that the simulated chassis can execute
//! it with differential drive.

use pibench_core::city::{cell_col_row, City, Orientation};
use pibench_core::robot::{LineSensorConfig, RobotConfig, World};

fn config() -> RobotConfig {
    let mut cfg = RobotConfig::default();
    cfg.city = City::official_example();
    cfg.line_sensors = vec![
        LineSensorConfig {
            id: "L".into(),
            component: "S_L".into(),
            offset_mm: -60.0,
            forward_mm: 35.0,
            active_low: true,
            sensitivity_mm: 9.0,
            rotation_deg: 0.0,
        },
        LineSensorConfig {
            id: "C".into(),
            component: "S_C".into(),
            offset_mm: 0.0,
            forward_mm: 35.0,
            active_low: true,
            sensitivity_mm: 9.0,
            rotation_deg: 0.0,
        },
        LineSensorConfig {
            id: "R".into(),
            component: "S_R".into(),
            offset_mm: 60.0,
            forward_mm: 35.0,
            active_low: true,
            sensitivity_mm: 9.0,
            rotation_deg: 0.0,
        },
    ];
    // No sensor noise in the acceptance replay.
    cfg.profile = pibench_core::robot::SimProfile::Deterministic;
    cfg
}

fn angle_err(a: f64, b: f64) -> f64 {
    let mut d = (a - b) % std::f64::consts::TAU;
    if d > std::f64::consts::PI {
        d -= std::f64::consts::TAU;
    }
    if d < -std::f64::consts::PI {
        d += std::f64::consts::TAU;
    }
    d
}

fn replay(instructions: &str) -> (World, pibench_core::robot::MissionReport) {
    let mut world = World::new(config());
    let city = world.city.clone();
    let elapsed0 = 0u64;
    let (start_cell, start_heading) = (world.pose.cell, world.pose.heading);
    world
        .mission_mut()
        .begin(&city, start_cell, start_heading, elapsed0);
    world.set_instructions(instructions, 1);
    let mut elapsed_ms = 2u64;
    let mut beep_until = 0u64;
    let mut last_index = 0usize;
    let mut finished = false;
    for _ in 0..40000 {
        if finished {
            break;
        }
        elapsed_ms += 10;
        let step = world
            .mission()
            .route
            .as_ref()
            .and_then(|r| r.steps.get(world.mission().current_index))
            .cloned();
        let mut ml = 0.0;
        let mut mr = 0.0;
        if let Some(step) = &step {
            match step.instruction {
                pibench_core::city::Instruction::Av => {
                    let target = city
                        .cell_center(step.to_cell, world.config.chassis.cell_size_mm)
                        .unwrap();
                    let dx = target.0 - world.pose.x_mm;
                    let dy = target.1 - world.pose.y_mm;
                    let dist = (dx * dx + dy * dy).sqrt();
                    let want = dy.atan2(dx);
                    let err = angle_err(want, world.pose.heading_rad);
                    if dist > 40.0 {
                        let fwd = (0.30 + dist * 0.0008).clamp(0.0, 0.75);
                        let diff = (err * 2.0).clamp(-0.45, 0.45);
                        ml = fwd - diff;
                        mr = fwd + diff;
                    } else {
                        ml = 0.0;
                        mr = 0.0;
                    }
                }
                pibench_core::city::Instruction::Tg | pibench_core::city::Instruction::Td => {
                    let want = step.heading_after.angle();
                    let err = angle_err(want, world.pose.heading_rad);
                    if err.abs() > 0.02 {
                        let s = (err.abs() * 2.0).clamp(0.05, 0.55);
                        ml = -s * err.signum();
                        mr = s * err.signum();
                    }
                }
                pibench_core::city::Instruction::Col => {
                    if beep_until == 0 {
                        beep_until = elapsed_ms + 250;
                    }
                }
                pibench_core::city::Instruction::End => finished = true,
            }
        }
        world.set_beep(beep_until > elapsed_ms, elapsed_ms);
        if beep_until > 0 && elapsed_ms > beep_until + 50 {
            beep_until = 0;
        }
        world.tick(
            0.01,
            ml.clamp(-1.0, 1.0),
            mr.clamp(-1.0, 1.0),
            true,
            elapsed_ms,
        );
        if world.mission().current_index != last_index {
            last_index = world.mission().current_index;
        }
        if world.mission().current_index >= world.mission().instructions.len() {
            finished = true;
        }
    }
    let city = world.city.clone();
    let cell = world.pose.cell;
    let wheels = world.wheels.clone();
    world.mission_mut().finish(&city, cell, &wheels, elapsed_ms);
    let report = world.mission().report(&city);
    (world, report)
}

#[test]
fn official_example_set_13_18_22_is_physically_executed_and_accepted() {
    let (world, report) = replay(City::official_instructions());
    assert!(
        report.errors.is_empty(),
        "errors: {:?}\ncollections {:?}\npose {:?}",
        report.errors,
        report.collections,
        world.pose
    );
    assert_eq!(report.amount, 135);
    assert_eq!(report.volume, 8);
    assert_eq!(
        report
            .collections
            .iter()
            .map(|c| c.cell)
            .collect::<Vec<_>>(),
        vec![13, 18, 22]
    );
    assert!(report.returned_to_depot);
    assert_eq!(report.status, "success");
}

#[test]
fn official_example_set_13_18_20_is_physically_executed_and_accepted() {
    // A second valid selection, generated from the road graph.  The evaluator
    // must not require the specification's illustrative route.
    let instructions = "TG\nAV\nAV\nTD\nAV\nCOL\nTG\nAV\nTD\nAV\nTD\nAV\nCOL\nTG\nTG\nAV\nAV\nCOL\nTG\nTG\nAV\nTD\nAV\nTG\nAV\nTD\nAV\nTG\nAV\nAV\n.\n";
    let (world, report) = replay(instructions);
    assert!(
        report.errors.is_empty(),
        "errors: {:?}\ncollections {:?}\npose {:?}",
        report.errors,
        report.collections,
        world.pose
    );
    assert_eq!(report.amount, 135);
    assert_eq!(report.volume, 7);
    assert_eq!(
        report
            .collections
            .iter()
            .map(|c| c.cell)
            .collect::<Vec<_>>(),
        vec![13, 18, 20]
    );
    assert!(report.returned_to_depot);
}

#[test]
fn passing_a_bank_without_col_does_not_collect_or_beep() {
    let mut world = World::new(config());
    let city = world.city.clone();
    let (start_cell, start_heading) = (world.pose.cell, world.pose.heading);
    world
        .mission_mut()
        .begin(&city, start_cell, start_heading, 0);
    world.set_instructions("AV\nAV\n.\n", 1);
    // First AV stops at bank 11; physically pass through it without a beep.
    for i in 0..100 {
        world.tick(0.01, 1.0, 1.0, true, i * 10);
        world.set_beep(false, i * 10);
    }
    let report = world.mission().report(&city);
    assert!(report.collections.is_empty());
    assert!(report.beeps.iter().all(|b| !b.on));
}

#[test]
fn av_may_traverse_several_cells_before_stopping() {
    let city = City::official_example();
    // From 1 heading S, 6 is a decision, so AV stops at 6 after one cell.
    let path = city.av_path(1, Orientation::S).unwrap();
    assert_eq!(path, vec![1, 6]);
    // From 12 heading S (after a turn), the road continues through 13 and 14;
    // 13 is a bank, so the stop is 13.
    let path = city.av_path(12, Orientation::E).unwrap();
    assert_eq!(path, vec![12, 13]);
    let path = city.av_path(12, Orientation::S).unwrap();
    assert_eq!(path, vec![12, 17, 22]);
    assert_eq!(cell_col_row(13, city.width), Some((3, 3)));
}
