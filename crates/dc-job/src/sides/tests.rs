// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tests of a toolpath brought back to project space
//! (`docs/specs/phase-7/two-sided-design.md`, "Test plan → The mirror
//! (slice 25)"; S30), with every expected point worked out by hand on a
//! 100 × 60 × 18 mm stock.

#![allow(clippy::unwrap_used, clippy::panic, reason = "tests fail by panicking")]

use super::to_project;
use dc_cam::{Move, MoveKind, Toolpath};
use dc_geometry::{Point, Point3};
use dc_project::test_support::two_sided_project;
use dc_project::{Flip, Sides, Turn};

fn turn(flip: Flip) -> Turn {
    let mut project = two_sided_project();
    project.stock.width_mm = 100.0;
    project.stock.height_mm = 60.0;
    project.stock.thickness_mm = Some(18.0);
    project.stock.sides = Sides::Two { flip };
    Turn::of(&project).unwrap()
}

/// A bottom side's toolpath, in its own frame: a rapid over (10, 20), a
/// plunge to 3 mm below the face that is up (Z 15), a cut along +X, a
/// clockwise quarter arc about (30, 10) from (30, 20) to (40, 10), a
/// counter-clockwise one back, a dwell, and a retract.
fn bottom_toolpath() -> Toolpath {
    let arc = |kind: MoveKind, x: f64, y: f64| Move {
        kind,
        to: Point3::new(x, y, 15.0),
        feed_mm_min: Some(600.0),
    };
    Toolpath {
        moves: vec![
            Move::rapid(Point3::new(10.0, 20.0, 23.0)),
            Move::linear(Point3::new(10.0, 20.0, 15.0), 200.0),
            Move::linear(Point3::new(30.0, 20.0, 15.0), 600.0),
            arc(
                MoveKind::ArcCw {
                    centre: Point::new(30.0, 10.0),
                },
                40.0,
                10.0,
            ),
            arc(
                MoveKind::ArcCcw {
                    centre: Point::new(30.0, 10.0),
                },
                30.0,
                20.0,
            ),
            Move {
                kind: MoveKind::Dwell { seconds: 0.5 },
                to: Point3::new(30.0, 20.0, 15.0),
                feed_mm_min: None,
            },
            Move::rapid(Point3::new(30.0, 20.0, 23.0)),
        ],
    }
}

/// S30: brought back to project space, every point of a bottom side's
/// toolpath is at its mirror image about the flip line and at `18 − z`:
/// the cut 3 mm below the bottom face is 3 mm above the project's bed,
/// and the safe height above the turned stock is below the bed, where
/// the tool is when the stock is drawn top face up. Feeds and the dwell
/// are as they were.
#[test]
fn a_bottom_toolpath_comes_back_to_where_it_cut() {
    for (flip, ends, centre) in [
        (
            Flip::LeftToRight,
            [
                (90.0, 20.0, -5.0),
                (90.0, 20.0, 3.0),
                (70.0, 20.0, 3.0),
                (60.0, 10.0, 3.0),
                (70.0, 20.0, 3.0),
                (70.0, 20.0, 3.0),
                (70.0, 20.0, -5.0),
            ],
            Point::new(70.0, 10.0),
        ),
        (
            Flip::FrontToBack,
            [
                (10.0, 40.0, -5.0),
                (10.0, 40.0, 3.0),
                (30.0, 40.0, 3.0),
                (40.0, 50.0, 3.0),
                (30.0, 40.0, 3.0),
                (30.0, 40.0, 3.0),
                (30.0, 40.0, -5.0),
            ],
            Point::new(30.0, 50.0),
        ),
    ] {
        let below = bottom_toolpath();
        let back = to_project(&turn(flip), &below);
        assert_eq!(back.moves.len(), below.moves.len());
        for ((mv, was), (x, y, z)) in back.moves.iter().zip(&below.moves).zip(ends) {
            assert_eq!(mv.to, Point3::new(x, y, z), "{flip:?}");
            assert_eq!(mv.feed_mm_min, was.feed_mm_min, "{flip:?}");
        }
        // Clockwise in the bottom's program is counter-clockwise in
        // project space, about the mirrored centre; and the other way.
        assert_eq!(back.moves[3].kind, MoveKind::ArcCcw { centre }, "{flip:?}");
        assert_eq!(back.moves[4].kind, MoveKind::ArcCw { centre }, "{flip:?}");
        assert_eq!(back.moves[0].kind, MoveKind::Rapid);
        assert_eq!(back.moves[1].kind, MoveKind::Linear);
        assert_eq!(back.moves[5].kind, MoveKind::Dwell { seconds: 0.5 });
    }
}

/// The swap is right from first principles, not by convention. A quarter
/// arc from `s` to `e` about `c` is clockwise when `(s − c) × (e − c)`
/// is below 0 and counter-clockwise when it is above. Mapped back, the
/// product changes sign, and the kind that names the arc changes with
/// it, so the arc drawn in project space is the arc that was cut.
#[test]
fn an_arc_keeps_its_shape_and_swaps_its_sense() {
    let sense = |from: Point3, to: Point3, centre: Point| {
        (from.x - centre.x) * (to.y - centre.y) - (from.y - centre.y) * (to.x - centre.x)
    };
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        let below = bottom_toolpath();
        let back = to_project(&turn(flip), &below);
        for (path, clockwise_at) in [(&below, 3), (&back, 4)] {
            for k in [3, 4] {
                let (from, to) = (path.moves[k - 1].to, path.moves[k].to);
                let (centre, clockwise) = match path.moves[k].kind {
                    MoveKind::ArcCw { centre } => (centre, true),
                    MoveKind::ArcCcw { centre } => (centre, false),
                    other => panic!("move {k} is {other:?}"),
                };
                assert_eq!(clockwise, k == clockwise_at, "{flip:?} move {k}");
                let product = sense(from, to, centre);
                assert!(product.abs() > 1.0, "a quarter turn of radius 10");
                assert_eq!(product < 0.0, clockwise, "{flip:?} move {k}: {product}");
                // The centre is as far from both ends as it was.
                let radius = |p: Point3| (p.x - centre.x).hypot(p.y - centre.y);
                assert!((radius(from) - 10.0).abs() < 1e-12);
                assert!((radius(to) - 10.0).abs() < 1e-12);
            }
        }
    }
}

/// It is its own inverse: brought back twice, a toolpath is the toolpath
/// it was. These numbers are whole, so to the bit.
#[test]
fn back_to_project_space_twice_is_the_toolpath() {
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        let below = bottom_toolpath();
        let turn = turn(flip);
        let back = to_project(&turn, &below);
        assert_ne!(back, below);
        assert_eq!(to_project(&turn, &back), below, "{flip:?}");
    }
}
