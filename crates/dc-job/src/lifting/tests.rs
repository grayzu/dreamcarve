// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Acceptance 231 and 232 (both-ways addendum): what lifting costs on the
//! generated dome, and the hint that says it.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use super::*;
use dc_cam::test_support::relief::dome;
use dc_cam::{MoveKind, generate_surface_finish};
use dc_geometry::Point3;
use dc_project::{FinishDirection, FinishStrategy, Project, SurfaceFinishOp};

/// The assumptions of the functional spec's "Time saved": rapids at
/// 5,000 mm/min, nothing scaled.
const SETTINGS: EstimateConfig = EstimateConfig {
    rapid_mm_min: Some(5000.0),
    scale_factor: 1.0,
};

/// The dome's Parallel finish at `direction`, with the spec's feed
/// 1,500 mm/min and plunge 500 mm/min on its ball nose.
fn dome_finish(direction: FinishDirection) -> (Project, SurfaceFinishOp, Toolpath) {
    let mut project = dome();
    for tool in &mut project.tools {
        tool.feed_mm_min = Some(1500.0);
        tool.plunge_mm_min = Some(500.0);
    }
    let Some(Operation::SurfaceFinish(finish)) = project
        .operations
        .iter()
        .find(|o| o.id().as_str() == "finish")
        .cloned()
    else {
        panic!("the dome has a finish")
    };
    let finish = SurfaceFinishOp {
        direction,
        ..finish
    };
    let (toolpath, _) = generate_surface_finish(&project, &finish).unwrap();
    (project, finish, toolpath)
}

/// The time of `moves` as the estimator times a program: each feed move
/// its length over its feed, arcs by their arc, rapids at the rapid rate.
fn hand_timed_s(moves: &[dc_cam::Move]) -> f64 {
    let mut at: Option<Point3> = None;
    let mut seconds = 0.0;
    for mv in moves {
        if let Some(from) = at {
            let length = match mv.kind {
                MoveKind::ArcCw { centre } | MoveKind::ArcCcw { centre } => {
                    let r = from.xy().distance_to(centre);
                    let a0 = (from.y - centre.y).atan2(from.x - centre.x);
                    let a1 = (mv.to.y - centre.y).atan2(mv.to.x - centre.x);
                    let turn = if matches!(mv.kind, MoveKind::ArcCcw { .. }) {
                        a1 - a0
                    } else {
                        a0 - a1
                    };
                    let mut sweep = turn.rem_euclid(std::f64::consts::TAU);
                    if sweep <= 1e-9 {
                        sweep = std::f64::consts::TAU;
                    }
                    (r * sweep).hypot(mv.to.z - from.z)
                }
                _ => {
                    let (dx, dy, dz) = (mv.to.x - from.x, mv.to.y - from.y, mv.to.z - from.z);
                    (dx * dx + dy * dy + dz * dz).sqrt()
                }
            };
            seconds += match (mv.kind, mv.feed_mm_min) {
                (MoveKind::Rapid, _) => length / 5000.0 * 60.0,
                (_, Some(feed)) => length / feed * 60.0,
                (_, None) => 0.0,
            };
        }
        at = Some(mv.to);
    }
    seconds
}

/// Acceptance 231, as measured: on the dome, Both ways lifts less and
/// takes less time than Conventional. The functional spec reasoned
/// "fewer than a fifth" and "at least 40 %" from whole passes; the
/// Parallel finish as built also breaks each pass where it climbs the
/// dome's steep rim and lifts there whatever the direction (`Cut::link`:
/// the straight line would be under the surface), which the spec's
/// estimate left out. Measured on `hemisphere(30.0, 48, 12)`: 341 lifts
/// and 2,217 s Conventional, 254 lifts and 1,745 s Both ways (21 %
/// less). Held here to a quarter fewer lifts and 15 % less time, so a
/// change to the linking is seen (design addendum, open question D-5).
#[test]
fn both_ways_on_the_dome_lifts_less_and_takes_less_time() {
    let (_, _, conventional) = dome_finish(FinishDirection::Conventional);
    let (_, _, both) = dome_finish(FinishDirection::BothWays);
    let one_way = lift_time(&conventional).expect("lifts");
    let both_ways = lift_time(&both).expect("lifts");
    // Conventional lifts before every pass but the first.
    assert!(one_way.lifts > 150, "{} lifts", one_way.lifts);
    assert!(
        both_ways.lifts * 4 < one_way.lifts * 3,
        "Both ways lifts {} times of {} passes",
        both_ways.lifts,
        one_way.lifts
    );
    let (t1, t2) = (one_way.total_s(&SETTINGS), both_ways.total_s(&SETTINGS));
    assert!(t2 <= 0.85 * t1, "Both ways {t2} s against {t1} s");
}

/// Acceptance 232: the hint's two numbers are the estimator's sums of
/// the toolpath's lift moves and of all of it, within a second; the
/// total is the hand timing of every move, and the lifting the hand
/// timing of the lifts found by their definition: from a rapid up to
/// the last straight-down feed after the run of rapids.
#[test]
fn lift_time_equals_estimate_of_lift_moves() {
    let (_, op, toolpath) = dome_finish(FinishDirection::Conventional);
    let hint = lifting_hint(&Operation::SurfaceFinish(op), &[&toolpath], &SETTINGS)
        .expect("shown on Conventional over the dome");
    let total_s = hand_timed_s(&toolpath.moves);
    assert!(
        (hint.total_s(&SETTINGS) - total_s).abs() < 1.0,
        "{} against {total_s}",
        hint.total_s(&SETTINGS)
    );
    // The lifts by hand: each rapid with the move before it as its
    // start, and each straight-down feed that follows a rapid.
    let mut lifting_s = 0.0;
    let mut after_rapid = toolpath.moves[0].is_rapid();
    for pair in toolpath.moves.windows(2) {
        let (from, mv) = (pair[0], pair[1]);
        let down =
            !mv.is_rapid() && mv.to.xy().distance_to(from.to.xy()) < 1e-9 && mv.to.z < from.to.z;
        if mv.is_rapid() || (after_rapid && down) {
            lifting_s += hand_timed_s(&[from, mv]);
        }
        after_rapid = mv.is_rapid() || (after_rapid && down);
    }
    assert!(
        (hint.lifting_s(&SETTINGS) - lifting_s).abs() < 1.0,
        "{} against {lifting_s}",
        hint.lifting_s(&SETTINGS)
    );
    // The spec's estimate: about 18 min of 29; generated here, so held
    // to the shape of it, lifting more than a third of the time.
    assert!(hint.lifting_s(&SETTINGS) > total_s / 3.0);
}

/// Acceptance 232: no hint on Both ways, on a Waterline or a Constant
/// scallop.
#[test]
fn lift_hint_absent_on_both_ways_waterline_scallop() {
    let (_, op, toolpath) = dome_finish(FinishDirection::BothWays);
    assert_eq!(
        lifting_hint(
            &Operation::SurfaceFinish(op.clone()),
            &[&toolpath],
            &SETTINGS
        ),
        None
    );
    let (_, conventional, toolpath) = dome_finish(FinishDirection::Conventional);
    for strategy in [FinishStrategy::Waterline, FinishStrategy::ConstantScallop] {
        let other = SurfaceFinishOp {
            strategy,
            ..conventional.clone()
        };
        assert_eq!(
            lifting_hint(&Operation::SurfaceFinish(other), &[&toolpath], &SETTINGS),
            None,
            "{strategy:?}"
        );
    }
}

/// Acceptance 232: no hint where lifting is under a tenth of the time or
/// under a minute. Two long passes with one short lift between: the
/// lift is a few seconds of minutes.
#[test]
fn lift_hint_absent_when_lifting_is_small() {
    let (_, op, _) = dome_finish(FinishDirection::Conventional);
    let at = |x: f64, y: f64, z: f64| Point3::new(x, y, z);
    let toolpath = Toolpath {
        moves: vec![
            dc_cam::Move::rapid(at(0.0, 0.0, 40.0)),
            dc_cam::Move::linear(at(0.0, 0.0, 30.0), 500.0),
            dc_cam::Move::linear(at(3000.0, 0.0, 30.0), 1500.0),
            dc_cam::Move::rapid(at(3000.0, 0.0, 40.0)),
            dc_cam::Move::rapid(at(3000.0, 1.0, 40.0)),
            dc_cam::Move::linear(at(3000.0, 1.0, 30.0), 500.0),
            dc_cam::Move::linear(at(0.0, 1.0, 30.0), 1500.0),
        ],
    };
    let lifts = lift_time(&toolpath).expect("timed");
    assert_eq!(lifts.lifts, 2);
    assert!(lifts.lifting_s(&SETTINGS) < 60.0);
    assert_eq!(
        lifting_hint(&Operation::SurfaceFinish(op), &[&toolpath], &SETTINGS),
        None
    );
}
