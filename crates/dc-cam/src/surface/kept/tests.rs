// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/surfaceRetainedMaterial.test.ts

//! The cases of `surfaceRetainedMaterial.test.ts` that are of the
//! cutter-body check alone, and the properties S25 needs of it.
//!
//! Upstream's fixture is a block with a pocket sunk in it, the pocket
//! from (3, 3) to (37, 21), the block's top at 6. Here that is a shape
//! to cut within whose outside is kept to a stock top of 6: the same
//! walls. Upstream's floor under the pocket, at −1, is the surface's
//! own floor here and not kept material, so where upstream expects −1
//! this expects no constraint at all. Its stock to leave in the check
//! has no port (the module's notes say why).
//!
//! Nothing was flipped for Y-up: the cases are rectangles, distances
//! and heights. The cases that run whole toolpaths (every strategy
//! against a plate, a pocket and an L-shaped pocket; the 45° link) are
//! ported with the strategies, in slices 10, 11 and 16 to 18; their
//! oracle, the exact cutter against boxes, is the one used here.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]

use super::*;
use crate::surface::test_tips;
use dc_geometry::{Contour, Polyline, assert_approx_eq, nest};
use proptest::prelude::*;

const RADIUS: f64 = 3.0;
const TOP: f64 = 6.0;

/// The rectangle from (`x0`, `y0`) to (`x1`, `y1`) as a region.
fn rect_region(x0: f64, y0: f64, x1: f64, y1: f64) -> Region {
    let outline = Polyline::rect(Point::new(x0, y0), x1 - x0, y1 - y0);
    let (regions, _) = nest(vec![Contour::new(outline).unwrap()]).unwrap();
    regions.into_iter().next().unwrap()
}

/// Upstream's `pocketCrossingWalls`, as kept material: everything
/// outside the pocket from (3, 3) to (37, 21) stands to Z = 6.
fn pocket(tip: Tip) -> Kept {
    Kept::new(tip, TOP, &[], Some(&[rect_region(3.0, 3.0, 37.0, 21.0)]))
}

fn ball() -> Tip {
    Tip::Ball { radius_mm: RADIUS }
}

/// How far `p` is from the box from (`x0`, `y0`) to (`x1`, `y1`), 0
/// inside it: upstream's oracle, written out and not read from the code
/// under test.
fn box_distance(p: Point, (x0, y0, x1, y1): (f64, f64, f64, f64)) -> f64 {
    let dx = (x0 - p.x).max(p.x - x1).max(0.0);
    let dy = (y0 - p.y).max(p.y - y1).max(0.0);
    dx.hypot(dy)
}

/// Ports "a ball clears a wall top at top − r + sqrt(r² − d²)". In the
/// middle of the pocket nothing is within the ball's radius; 1.5 mm
/// from a wall the tip may be as low as the ball's side lets it; over
/// the wall it is the wall's top; and exactly a radius off, the ball
/// touches and nothing is asked.
#[test]
fn a_ball_clears_a_wall_top_by_its_own_curve() {
    let kept = pocket(ball());
    assert_eq!(kept.required_tip_mm(Point::new(20.0, 12.0)), None);
    assert_approx_eq!(
        kept.required_tip_mm(Point::new(4.5, 12.0)).unwrap(),
        TOP - RADIUS + (RADIUS * RADIUS - 1.5 * 1.5).sqrt(),
        1e-9
    );
    assert_approx_eq!(
        kept.required_tip_mm(Point::new(2.0, 12.0)).unwrap(),
        TOP,
        1e-12
    );
    assert_eq!(kept.required_tip_mm(Point::new(3.0 + RADIUS, 12.0)), None);
    assert!(kept.holds(Point::new(2.0, 12.0)));
    assert!(!kept.holds(Point::new(4.5, 12.0)));
    assert_approx_eq!(kept.top_z_mm(), TOP, 1e-15);
    assert_eq!(*kept.tip(), ball());
}

/// Ports "a clear pass comes back as its own only run, and a pass into
/// a wall stops a radius short of it".
#[test]
fn a_clear_pass_is_whole_and_a_pass_into_a_wall_stops_a_radius_short() {
    let kept = pocket(ball());
    let clear = [Point3::new(10.0, 12.0, 0.0), Point3::new(30.0, 12.0, 0.0)];
    let runs = kept.split_polyline(&clear, false, None);
    assert_eq!(
        runs,
        vec![KeptRun {
            points: clear.to_vec(),
            closed: false
        }]
    );

    let into_wall = [Point3::new(-2.0, 12.0, 0.0), Point3::new(10.0, 12.0, 0.0)];
    let runs = kept.split_polyline(&into_wall, false, None);
    assert_eq!(runs.len(), 1);
    let start = runs[0].points[0];
    assert!(
        start.x >= 3.0 + RADIUS - 1e-3 && start.x <= 3.0 + RADIUS + RADIUS / 16.0,
        "the run starts at x {}",
        start.x
    );
    assert_eq!(runs[0].points.last(), Some(&into_wall[1]));
    // A pass is broken, never lifted: what is left is at the Z it had.
    assert!(runs[0].points.iter().all(|p| p.z.abs() < 1e-12));
}

/// Ports "a closed ring broken by a wall rejoins across its seam into
/// one open run". The seam, at (10, 8), is clear; only the side along
/// x = 1 is in the wall.
#[test]
fn a_ring_broken_by_a_wall_rejoins_across_its_seam() {
    let kept = pocket(ball());
    let ring = [
        Point3::new(10.0, 8.0, 0.0),
        Point3::new(10.0, 16.0, 0.0),
        Point3::new(1.0, 16.0, 0.0),
        Point3::new(1.0, 8.0, 0.0),
    ];
    let runs = kept.split_polyline(&ring, true, None);
    assert_eq!(runs.len(), 1, "{runs:?}");
    let run = &runs[0];
    assert!(!run.closed);
    assert_approx_eq!(run.points[0].y, 8.0, 1e-12);
    assert_approx_eq!(run.points.last().unwrap().y, 16.0, 1e-12);
    assert!(run.points.contains(&ring[0]) && run.points.contains(&ring[1]));
    // The seam is inside the run, once.
    assert_eq!(run.points.iter().filter(|p| **p == ring[0]).count(), 1);

    // A ring clear all the way round comes back closed and whole.
    let inside = [
        Point3::new(10.0, 8.0, 0.0),
        Point3::new(30.0, 8.0, 0.0),
        Point3::new(30.0, 16.0, 0.0),
        Point3::new(10.0, 16.0, 0.0),
    ];
    assert_eq!(
        kept.split_polyline(&inside, true, None),
        vec![KeptRun {
            points: inside.to_vec(),
            closed: true
        }]
    );
}

/// S25 for the four cutters: the whole body stays out of a column, not
/// only the centre. Beside a column from (10, 0) to (20, 10) the tip
/// may be as low as `top − h(d)` and no lower, `h` each cutter's own
/// underside: at the top for a flat, by the ball's curve, by the V's
/// flank, by the tapered ball nose's ball and cone. A radius away or
/// more, anywhere.
#[test]
fn each_cutters_whole_body_stays_out_of_a_column() {
    let column = (10.0, 0.0, 20.0, 10.0);
    for (name, tip) in test_tips() {
        let kept = Kept::new(
            tip,
            TOP,
            &[rect_region(column.0, column.1, column.2, column.3)],
            None,
        );
        let radius_mm = tip.radius_mm();
        for step in 0..=40 {
            // Along a line that passes the column's corner.
            let p = Point::new(4.0 + 0.2 * f64::from(step), -2.0 + 0.11 * f64::from(step));
            let d_mm = box_distance(p, column);
            let required = kept.required_tip_mm(p);
            if d_mm >= radius_mm {
                assert_eq!(required, None, "{name} at {p:?}");
                assert!(kept.clear_at(Point3::new(p.x, p.y, -50.0)));
                continue;
            }
            if d_mm > radius_mm - 2.0 * KEPT_CONTACT_TOLERANCE_MM {
                // Within the contact tolerance of touching: either.
                continue;
            }
            let want_mm = TOP - tip.height_mm(d_mm).unwrap();
            let got_mm = required.unwrap_or_else(|| panic!("{name} at {p:?}: nothing asked"));
            // The column's sides are straight, so the distance is exact.
            assert_approx_eq!(got_mm, want_mm, 1e-9);
            assert!(
                kept.clear_at(Point3::new(p.x, p.y, want_mm + 1e-4)),
                "{name}"
            );
            assert!(
                !kept.clear_at(Point3::new(p.x, p.y, want_mm - 1e-4)),
                "{name}"
            );
        }
        // In the column the tip is at its top or above, whatever the
        // cutter.
        let inside = Point::new(15.0, 5.0);
        assert_approx_eq!(kept.required_tip_mm(inside).unwrap(), TOP, 1e-12);
        assert!(kept.clear_at(Point3::new(15.0, 5.0, TOP)));
        assert!(!kept.clear_at(Point3::new(15.0, 5.0, TOP - 0.01)));
    }
}

/// The contact tolerance: a pass laid a radius from a column, as the
/// domain's edge is, is clear at any depth along its whole length; one
/// a hundredth of a millimetre nearer is not.
#[test]
fn a_pass_a_radius_from_a_column_is_clear() {
    let kept = Kept::new(
        Tip::flat(RADIUS),
        TOP,
        &[rect_region(10.0, 0.0, 20.0, 10.0)],
        None,
    );
    let along = |x: f64| (Point3::new(x, -5.0, 1.0), Point3::new(x, 15.0, 1.0));
    let (a, b) = along(10.0 - RADIUS);
    assert!(kept.segment_is_clear(a, b));
    let (a, b) = along(10.0 - RADIUS + 0.01);
    assert!(!kept.segment_is_clear(a, b));
    // At or above the column's top nothing is asked of a move.
    let (a, b) = (
        Point3::new(0.0, 5.0, TOP),
        Point3::new(30.0, 5.0, TOP + 2.0),
    );
    assert!(kept.segment_is_clear(a, b));
}

/// After upstream's "a keep-down link does not cut across a standing
/// inside corner" (the L-shaped pocket): a straight move between two
/// clear points either side of a column's corner is not clear, though
/// both its ends are, and a move that goes round is.
#[test]
fn a_link_across_a_standing_corner_is_refused() {
    // The block standing in the L's inside corner: from (18, 10) up.
    let kept = Kept::new(ball(), TOP, &[rect_region(18.0, 10.0, 37.0, 21.0)], None);
    let (from, to) = (Point3::new(14.0, 12.0, 0.0), Point3::new(22.0, 6.0, 0.0));
    assert!(kept.clear_at(from) && kept.clear_at(to));
    assert!(!kept.segment_is_clear(from, to));
    let round = Point3::new(14.0, 6.0, 0.0);
    assert!(kept.segment_is_clear(from, round) && kept.segment_is_clear(round, to));
    // The pass that cuts the corner is broken in two, a radius from it.
    let runs = kept.split_polyline(&[from, to], false, None);
    assert_eq!(runs.len(), 2, "{runs:?}");
    for run in &runs {
        for p in &run.points {
            assert!(
                box_distance(p.xy(), (18.0, 10.0, 37.0, 21.0)) >= RADIUS - 1e-2,
                "{p:?} is in the corner"
            );
        }
    }
}

/// Columns that overlap are one column: where two shapes to keep out of
/// lie over each other, the overlap is kept, not a hole.
#[test]
fn overlapping_columns_are_one() {
    let kept = Kept::new(
        Tip::flat(1.0),
        TOP,
        &[
            rect_region(0.0, 0.0, 10.0, 10.0),
            rect_region(5.0, 5.0, 15.0, 15.0),
        ],
        None,
    );
    for p in [
        Point::new(7.0, 7.0),
        Point::new(2.0, 2.0),
        Point::new(13.0, 13.0),
    ] {
        assert!(kept.holds(p), "{p:?}");
        assert_approx_eq!(kept.required_tip_mm(p).unwrap(), TOP, 1e-12);
    }
    assert!(!kept.holds(Point::new(13.0, 2.0)));
    assert_eq!(kept.distance_mm(Point::new(13.0, 2.0)), None);
    assert_approx_eq!(kept.distance_mm(Point::new(10.5, 2.0)).unwrap(), 0.5, 1e-9);
}

/// With nothing kept everything is clear, and with nowhere to cut
/// within everything is kept.
#[test]
fn nothing_kept_is_all_clear_and_nowhere_within_is_all_kept() {
    let none = Kept::none(ball(), TOP);
    assert!(none.is_empty());
    assert!(none.clear_at(Point3::new(1.0, 2.0, -9.0)));
    assert!(none.segment_is_clear(Point3::new(0.0, 0.0, -9.0), Point3::new(50.0, 9.0, -9.0)));
    let pass = [Point3::new(0.0, 0.0, 1.0), Point3::new(5.0, 0.0, 1.0)];
    assert_eq!(none.split_polyline(&pass, false, None).len(), 1);

    let all = Kept::new(ball(), TOP, &[], Some(&[]));
    assert!(!all.is_empty());
    assert!(all.holds(Point::new(3.0, 4.0)));
    assert!(!all.clear_at(Point3::new(3.0, 4.0, 0.0)));
    assert!(all.clear_at(Point3::new(3.0, 4.0, TOP)));
    assert!(all.split_polyline(&pass, false, None).is_empty());
}

/// The Z a caller will write at a new point is what the point is held
/// to: a pass whose own Z is clear but whose written Z is lower is
/// broken where the written Z is not.
#[test]
fn a_new_point_is_held_to_the_z_it_will_be_written_at() {
    let kept = Kept::new(
        Tip::flat(RADIUS),
        TOP,
        &[rect_region(18.0, 0.0, 22.0, 10.0)],
        None,
    );
    // Along the pass, ends in a column's way at Z 2 but high in between.
    let pass = [
        Point3::new(10.0, 5.0, 2.0),
        Point3::new(20.0, 5.0, 7.0),
        Point3::new(30.0, 5.0, 2.0),
    ];
    let as_is = kept.split_polyline(&pass, false, None);
    let lower = |_: Point| 2.0;
    let written = kept.split_polyline(&pass, false, Some(&lower));
    let kept_points = |runs: &[KeptRun]| runs.iter().map(|r| r.points.len()).sum::<usize>();
    assert!(
        kept_points(&written) < kept_points(&as_is),
        "{} against {}",
        kept_points(&written),
        kept_points(&as_is)
    );
    for run in &written {
        for p in &run.points {
            assert!(
                box_distance(p.xy(), (18.0, 0.0, 22.0, 10.0)) >= RADIUS - 1e-2,
                "{p:?} would be written into the column"
            );
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// S25 as a property, by upstream's oracle: whatever the pass and
    /// the cutter, no point of any run that comes back puts the
    /// cutter's body in a column or outside the shape to cut within,
    /// and every point is one of the pass's own or lies on it at the Z
    /// the pass has there. The oracle is the exact cutter against the
    /// boxes, written out here.
    #[test]
    fn no_run_puts_the_cutter_in_kept_material(
        tip in 0..4_usize,
        points in proptest::collection::vec((-5.0..55.0_f64, -5.0..45.0_f64, -2.0..9.0_f64), 2..7),
        closed in any::<bool>(),
    ) {
        let (_, tip) = test_tips()[tip];
        let radius_mm = tip.radius_mm();
        let columns = [(10.0, 10.0, 18.0, 30.0), (30.0, 5.0, 40.0, 12.0)];
        let within = (0.0, 0.0, 50.0, 40.0);
        let kept = Kept::new(
            tip,
            TOP,
            &columns.map(|(x0, y0, x1, y1)| rect_region(x0, y0, x1, y1)),
            Some(&[rect_region(within.0, within.1, within.2, within.3)]),
        );
        let pass: Vec<Point3> = points.iter().map(|&(x, y, z)| Point3::new(x, y, z)).collect();
        // How far the cutter's axis is from kept material.
        let distance = |p: Point| {
            let outside = p.x < within.0 || p.x > within.2 || p.y < within.1 || p.y > within.3;
            let to_edge = (p.x - within.0).min(within.2 - p.x).min(p.y - within.1).min(within.3 - p.y);
            let to_columns = columns.iter().map(|c| box_distance(p, *c)).fold(f64::INFINITY, f64::min);
            if outside { 0.0 } else { to_edge.min(to_columns) }
        };
        let edges: Vec<(Point3, Point3)> = pass
            .iter()
            .zip(pass.iter().cycle().skip(1))
            .take(if closed { pass.len() } else { pass.len() - 1 })
            .map(|(a, b)| (*a, *b))
            .collect();
        for run in kept.split_polyline(&pass, closed, None) {
            prop_assert!(run.points.len() >= 2);
            for p in &run.points {
                let d_mm = distance(p.xy());
                if d_mm < radius_mm - 2.0 * KEPT_CONTACT_TOLERANCE_MM {
                    let required_mm = TOP - tip.height_mm(d_mm).unwrap();
                    prop_assert!(
                        p.z >= required_mm - 1e-5,
                        "{p:?} is {} below what keeps the cutter clear, {d_mm} from kept material",
                        required_mm - p.z
                    );
                }
                // Not lifted and not moved: on the pass, at its Z.
                let on_pass = edges.iter().any(|&(a, b)| {
                    let (dx, dy) = (b.x - a.x, b.y - a.y);
                    let length_sq = dx * dx + dy * dy;
                    let t = if length_sq > 0.0 {
                        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length_sq).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let at = Point3::new(a.x + t * dx, a.y + t * dy, a.z + t * (b.z - a.z));
                    (at.x - p.x).abs() < 1e-9 && (at.y - p.y).abs() < 1e-9 && (at.z - p.z).abs() < 1e-9
                });
                prop_assert!(on_pass, "{p:?} is not on the pass");
            }
        }
    }
}

/// Slice 12: what the safety pass asks of a written point. A point
/// meant a radius from a wall and written a rounding nearer is clear
/// with that rounding given back, in plan or in height, and not with
/// less; a point well in the wall is in it whatever is given.
#[test]
fn a_rounded_point_is_clear_where_it_was_meant() {
    let kept = pocket(Tip::flat(RADIUS));
    // The wall is at X = 3: the cutter's centre may be at X = 6.
    let meant = Point3::new(6.0 - KEPT_CONTACT_TOLERANCE_MM + 1e-6, 12.0, 2.0);
    assert!(kept.clear_at(meant));
    let written = Point3::new(meant.x - 0.0018, 12.0, 2.0);
    assert!(!kept.clear_at(written));
    assert!(kept.clear_within(written, 0.0018, 0.0));
    assert!(!kept.clear_within(written, 0.0009, 0.0));
    assert!(!kept.clear_within(Point3::new(5.0, 12.0, 2.0), 0.0018, 0.0013));

    // In height: the ball 1.5 mm from the wall may be as low as its
    // side lets it, and a tip written 0.001 under that is clear with
    // 0.001 given back.
    let kept = pocket(ball());
    let d = 1.5_f64;
    let lowest = TOP - (RADIUS - (RADIUS * RADIUS - d * d).sqrt());
    let low = Point3::new(3.0 + d, 12.0, lowest - 0.001);
    assert!(!kept.clear_at(low));
    assert!(kept.clear_within(low, 0.0, 0.001));
    assert!(!kept.clear_within(low, 0.0, 0.0005));
    // With nothing given it is `clear_at`.
    for x in [3.2, 4.5, 5.9, 6.1, 20.0] {
        for z in [0.0, 3.0, 5.9, 6.0] {
            let p = Point3::new(x, 12.0, z);
            assert_eq!(kept.clear_within(p, 0.0, 0.0), kept.clear_at(p), "{p:?}");
        }
    }
}
