// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceSlope.test.ts (the range, the
//   planes, the missing samples and the ridge, the links)

//! Tests of the slope domain itself (`docs/specs/phase-7/design.md`,
//! "Test plan → The other strategies (slices 15–18)"). Each test that
//! is a port names the upstream test it is of. The generator's tests
//! with a slope range set are in `parallel/tests/slope.rs`.
//!
//! Nothing here was re-derived for Y-up: a slope is from absolute
//! differences, the same on both axes.
//!
//! Upstream cases not ported here, and why:
//! - the inch half of "analytic planes classify correctly": upstream's
//!   project units; DreamCarve's are millimetres throughout. A fine
//!   cell stands in for the small numbers.
//! - "slope, ordered regions, tabs and clamps compose" and "an eligible
//!   mask emptied by region composition": DreamCarve's boundary is
//!   shapes to cut within and to keep out of, and it has no clamps;
//!   what they are for is held by the generator's tests with a range
//!   and a boundary together.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "small counts of cells"
)]

use super::*;
use crate::surface::test_tips;
use dc_geometry::Rect;

fn op() -> OperationId {
    OperationId::new("o3")
}

fn range(min: Option<f64>, max: Option<f64>) -> SlopeRange {
    SlopeRange::of(&op(), min, max).unwrap().unwrap()
}

/// Upstream's `planeMap`: the heights of a plane `degrees` steep that
/// climbs along the direction `rotation_rad` from +X, at the middles of
/// 20 × 16 cells of `cell_mm`.
fn plane(degrees: f64, rotation_rad: f64, cell_mm: f64) -> Vec<f64> {
    let mut heights = Vec::new();
    for j in 0..16 {
        for i in 0..20 {
            let along = (f64::from(i) + 0.5) * rotation_rad.cos()
                + (f64::from(j) + 0.5) * rotation_rad.sin();
            heights.push(along * cell_mm * degrees.to_radians().tan());
        }
    }
    heights
}

fn of_heights(heights: &[f64], cell_mm: f64, range: SlopeRange) -> SlopeDomain {
    SlopeDomain::of_heights(
        &op(),
        Point::new(0.0, 0.0),
        cell_mm,
        (20, 16),
        heights,
        range,
    )
    .unwrap()
}

/// Port of "bounds are opt-in, one-sided, finite and ordered; bad saved
/// data never generates cuts": no end set is no filter; one end set
/// leaves the other at 0 or 90; both ends are included; and anything
/// else is the error, with the values as they were set, never a range.
#[test]
fn a_range_is_opt_in_one_sided_and_ordered() {
    assert_eq!(SlopeRange::of(&op(), None, None), Ok(None));
    let least = range(Some(20.0), None);
    assert_eq!((least.min_deg(), least.max_deg()), (20.0, 90.0));
    let most = range(None, Some(30.0));
    assert_eq!((most.min_deg(), most.max_deg()), (0.0, 30.0));
    // Equal ends are a range, and so are the two limits.
    let one = range(Some(45.0), Some(45.0));
    assert_eq!((one.min_deg(), one.max_deg()), (45.0, 45.0));
    let whole = range(Some(0.0), Some(90.0));
    assert_eq!((whole.min_deg(), whole.max_deg()), (0.0, 90.0));
    for (min, max) in [
        (Some(-1.0), None),
        (None, Some(91.0)),
        (Some(40.0), Some(30.0)),
        (None, Some(f64::NAN)),
        (Some(f64::NAN), Some(30.0)),
        (Some(f64::INFINITY), None),
        (Some(f64::NEG_INFINITY), Some(30.0)),
        (Some(-0.001), Some(90.0)),
        (Some(0.0), Some(90.001)),
    ] {
        let refused = SlopeRange::of(&op(), min, max).unwrap_err();
        let CamError::SurfaceSlopeInvalid {
            op: named,
            slope_min_deg,
            slope_max_deg,
        } = &refused
        else {
            panic!("{refused:?}");
        };
        assert_eq!(named, &op());
        // The values as set (a NaN is not equal to itself).
        assert_eq!(slope_min_deg.map(f64::to_bits), min.map(f64::to_bits));
        assert_eq!(slope_max_deg.map(f64::to_bits), max.map(f64::to_bits));
    }
    assert_eq!(
        SlopeRange::of(&op(), Some(60.0), Some(30.0))
            .unwrap_err()
            .to_string(),
        "operation `o3` has slope_min_deg 60° and slope_max_deg 30°; a slope is from 0 (flat) to 90 degrees (vertical), the least no greater than the greatest"
    );
    assert_eq!(
        SlopeRange::of(&op(), None, Some(120.0))
            .unwrap_err()
            .to_string(),
        "operation `o3` has slope_min_deg unset and slope_max_deg 120°; a slope is from 0 (flat) to 90 degrees (vertical), the least no greater than the greatest"
    );
}

/// Port of "analytic planes classify correctly at every angle and
/// rotation, in mm and inch": a plane's slope is exact whichever way it
/// climbs across the grid, in cells of a millimetre and of a fine
/// cell's 0.04 mm; a range that ends on the plane's own angle takes it.
#[test]
fn planes_are_classed_at_every_angle_and_rotation() {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
    for cell_mm in [1.0, 0.04] {
        let middle = Point::new(8.0 * cell_mm, 8.0 * cell_mm);
        for rotation in [0.0, FRAC_PI_4, FRAC_PI_2, 2.0, -FRAC_PI_4] {
            for degrees in [0.0, 10.0, 25.0, 45.0, 80.0] {
                let heights = plane(degrees, rotation, cell_mm);
                let what = format!("{degrees}° turned {rotation} in cells of {cell_mm}");
                let shallow = of_heights(&heights, cell_mm, range(None, Some(30.0)));
                assert_eq!(shallow.contains(middle), degrees < 30.0, "{what}");
                let narrow = of_heights(&heights, cell_mm, range(Some(24.0), Some(26.0)));
                assert_eq!(
                    narrow.contains(middle),
                    (degrees - 25.0).abs() < 1e-9,
                    "{what}"
                );
                let whole = of_heights(&heights, cell_mm, range(Some(0.0), Some(90.0)));
                assert!(whole.contains(middle), "{what}");
                // Both ends are in the range.
                let exact = of_heights(&heights, cell_mm, range(Some(degrees), Some(degrees)));
                assert!(exact.contains(middle), "{what}");
                // A plane is one slope all over: all in, in one
                // rectangle, or none.
                assert_eq!(shallow.is_empty(), degrees >= 30.0, "{what}");
                if !shallow.is_empty() {
                    assert_eq!(
                        shallow.rectangles(),
                        [Rect {
                            min: Point::new(0.0, 0.0),
                            max: Point::new(20.0 * cell_mm, 16.0 * cell_mm),
                        }],
                        "{what}"
                    );
                }
            }
        }
    }
}

/// Port of "missing samples and sharp ridges cannot be mistaken for
/// flat surface": a cell with no height is out and so are the four
/// beside it, since what is not known is not flat; a ridge whose two
/// sides fall away alike is as steep as its sides, not level; and a
/// range no surface is in is empty.
#[test]
fn what_is_missing_and_a_ridge_are_not_flat() {
    let mut heights = plane(0.0, 0.0, 1.0);
    heights[8 * 20 + 8] = f64::NAN;
    let flat = of_heights(&heights, 1.0, range(None, Some(30.0)));
    assert!(!flat.contains(Point::new(8.5, 8.5)));
    for beside in [(7.5, 8.5), (9.5, 8.5), (8.5, 7.5), (8.5, 9.5)] {
        assert!(!flat.contains(Point::new(beside.0, beside.1)), "{beside:?}");
    }
    assert!(flat.contains(Point::new(3.5, 3.5)));
    assert!(flat.contains(Point::new(7.5, 7.5)), "a corner neighbour");
    // An infinite height is no height.
    heights[8 * 20 + 8] = f64::NEG_INFINITY;
    assert_eq!(of_heights(&heights, 1.0, range(None, Some(30.0))), flat);

    // A ridge along X = 8.5, falling 1 in 1 either side.
    let ridge: Vec<f64> = (0..16)
        .flat_map(|_| (0..20).map(|i| -(f64::from(i) + 0.5 - 8.5).abs()))
        .collect();
    let gentle = of_heights(&ridge, 1.0, range(None, Some(30.0)));
    assert!(
        !gentle.contains(Point::new(8.5, 8.5)),
        "opposite slopes must not cancel"
    );
    assert!(gentle.is_empty(), "every cell is at 45°");
    assert!(of_heights(&ridge, 1.0, range(Some(45.0), Some(45.0))).contains(Point::new(8.5, 8.5)));

    let empty = of_heights(&plane(0.0, 0.0, 1.0), 1.0, range(Some(80.0), None));
    assert!(empty.is_empty());
    assert!(empty.rectangles().is_empty());
    assert!(!empty.contains(Point::new(8.5, 8.5)));

    // A grid one cell wide has no slope to measure.
    let strip = SlopeDomain::of_heights(
        &op(),
        Point::new(0.0, 0.0),
        1.0,
        (20, 1),
        &[0.0; 20],
        range(Some(0.0), Some(90.0)),
    )
    .unwrap();
    assert!(strip.is_empty());
}

/// The edge of the grid: the one difference there is counts, so the
/// outermost cells of a plane are classed as the rest are, and a step
/// at the edge is seen from the cell inside it.
#[test]
fn the_grids_edge_is_measured_from_inside() {
    let whole = of_heights(&plane(25.0, 0.3, 1.0), 1.0, range(Some(24.0), Some(26.0)));
    for corner in [(0.5, 0.5), (19.5, 0.5), (0.5, 15.5), (19.5, 15.5)] {
        assert!(whole.contains(Point::new(corner.0, corner.1)), "{corner:?}");
    }
    assert!(!whole.contains(Point::new(-0.5, 5.0)), "off the grid");
    assert!(!whole.contains(Point::new(5.0, 16.5)), "off the grid");
    assert!(!whole.contains(Point::new(f64::NAN, 5.0)));
}

/// A mask made by hand, 10 × 10 cells of 1 mm from (2, 3): cell (i, j)
/// is in when `is_in` says so.
fn mask(is_in: &dyn Fn(u32, u32) -> bool) -> SlopeDomain {
    let cells = (0..10)
        .flat_map(|j| (0..10).map(move |i| (i, j)))
        .map(|(i, j)| is_in(i, j))
        .collect();
    SlopeDomain::of_mask(Point::new(2.0, 3.0), 1.0, (10, 10), cells).unwrap()
}

/// Port of "links reject holes and gaps even when contour winding is
/// lost": a link may not cross one cell that is out, nor the gap
/// between two islands, and may run anywhere inside one piece. Both
/// its ends must be in.
#[test]
fn a_link_crosses_no_hole_and_no_gap() {
    // A hole of one cell at (4, 4): X 6 to 7, Y 7 to 8.
    let holed = mask(&|i, j| !(i == 4 && j == 4));
    let p = Point::new;
    assert!(!holed.link_inside(p(3.0, 7.5), p(11.0, 7.5)), "the hole");
    assert!(holed.link_inside(p(3.0, 5.0), p(11.0, 5.0)), "clear of it");
    assert!(
        !holed.link_inside(p(3.0, 5.0), p(10.9, 9.9)),
        "across its corner"
    );
    assert!(holed.link_inside(p(3.0, 3.5), p(11.5, 6.4)), "past it");
    assert!(!holed.link_inside(p(3.0, 5.0), p(6.5, 7.5)), "an end in it");
    assert!(
        !holed.link_inside(p(1.0, 5.0), p(6.0, 5.0)),
        "an end off the grid"
    );
    // Along the hole's own edge is in: a cell is taken with its edges.
    assert!(holed.link_inside(p(5.0, 7.0), p(8.0, 7.0)));
    assert!(holed.contains(p(6.0, 7.5)), "on the hole's edge");
    assert!(!holed.contains(p(6.5, 7.5)), "in the hole");

    // Two islands with three columns out between them.
    let islands = mask(&|i, _| !(3..6).contains(&i));
    assert!(!islands.link_inside(p(3.0, 4.0), p(11.0, 4.0)), "the gap");
    assert!(islands.link_inside(p(2.5, 4.0), p(4.5, 12.0)), "one island");
    assert!(islands.link_inside(p(8.5, 12.5), p(11.5, 3.5)), "the other");
    assert!(!islands.segment_stays_inside(p(4.0, 4.0), p(9.0, 4.5)));
    // A link of no length is its point.
    assert!(islands.link_inside(p(3.0, 4.0), p(3.0, 4.0)));
    assert!(!islands.link_inside(p(6.0, 4.0), p(6.0, 4.0)));

    // A checkerboard: every other cell. A link along a diagonal of
    // cells that are in touches the ones that are out at corners only.
    let board = mask(&|i, j| (i + j) % 2 == 0);
    assert!(board.link_inside(p(2.5, 3.5), p(5.5, 6.5)));
    assert!(!board.link_inside(p(2.5, 3.5), p(4.5, 3.5)));
}

/// The stretches of a segment that are in: cut at the cells' edges,
/// joined where they touch, as fractions of the way along it. What a
/// pass is cut into.
#[test]
fn a_segment_is_cut_at_the_cells_edges() {
    let islands = mask(&|i, _| !(3..6).contains(&i));
    let p = Point::new;
    // From X 0 to 14 at Y 5: the grid is X 2 to 12, out from 5 to 8.
    let spans = islands.spans(p(0.0, 5.0), p(14.0, 5.0));
    assert_eq!(spans.len(), 2, "{spans:?}");
    for ((from, to), (x0, x1)) in spans.iter().zip([(2.0, 5.0), (8.0, 12.0)]) {
        assert!((from * 14.0 - x0).abs() < 1e-9, "{spans:?}");
        assert!((to * 14.0 - x1).abs() < 1e-9, "{spans:?}");
    }
    // Backwards, the same stretches from the other end.
    let back = islands.spans(p(14.0, 5.0), p(0.0, 5.0));
    assert_eq!(back.len(), 2);
    assert!((back[0].0 * 14.0 - 2.0).abs() < 1e-9 && (back[0].1 * 14.0 - 6.0).abs() < 1e-9);
    // Aslant, through both islands.
    let aslant = islands.spans(p(2.0, 3.0), p(12.0, 13.0));
    assert_eq!(aslant.len(), 2);
    assert!((aslant[0].0 - 0.0).abs() < 1e-12 && (aslant[0].1 - 0.3).abs() < 1e-9);
    assert!((aslant[1].0 - 0.6).abs() < 1e-9 && (aslant[1].1 - 1.0).abs() < 1e-12);
    // Wholly in is the whole of it, exactly; wholly out is nothing.
    assert_eq!(islands.spans(p(8.5, 4.0), p(11.0, 9.0)), [(0.0, 1.0)]);
    assert!(islands.spans(p(5.5, 4.0), p(7.5, 9.0)).is_empty());
    assert!(islands.spans(p(-5.0, -5.0), p(1.0, 20.0)).is_empty());
    // Along an edge between a column that is in and one that is out,
    // a point is in the column to its right: one cell only, so that
    // two ranges that share no slope share no stretch of a pass.
    assert!(islands.spans(p(5.0, 4.0), p(5.0, 9.0)).is_empty());
    assert_eq!(islands.spans(p(8.0, 4.0), p(8.0, 9.0)), [(0.0, 1.0)]);
    // A link is asked with the edges: it may run along either.
    assert!(islands.segment_stays_inside(p(5.0, 4.0), p(5.0, 9.0)));
    assert!(islands.segment_stays_inside(p(8.0, 4.0), p(8.0, 9.0)));
    // The complement's stretches are what is left, exactly.
    let rest = mask(&|i, _| (3..6).contains(&i));
    for (a, b) in [
        (p(0.0, 5.0), p(14.0, 5.0)),
        (p(2.0, 3.0), p(12.0, 13.0)),
        (p(5.0, 4.0), p(5.0, 9.0)),
        (p(3.0, 8.0), p(11.0, 8.0)),
    ] {
        let both: f64 = islands
            .spans(a, b)
            .iter()
            .chain(&rest.spans(a, b))
            .map(|(from, to)| to - from)
            .sum();
        let on_grid: f64 = mask(&|_, _| true)
            .spans(a, b)
            .iter()
            .map(|(from, to)| to - from)
            .sum();
        assert!((both - on_grid).abs() < 1e-12, "{a:?} to {b:?}");
    }
    // What is not a number is nowhere.
    assert!(islands.spans(p(f64::NAN, 4.0), p(5.0, 9.0)).is_empty());
}

/// [`SlopeDomain::holds`]: a point a rounding outside a cell that is in
/// is held with that much slack, and not without; the slack is at most
/// a tenth of a millimetre.
#[test]
fn a_point_is_held_with_the_slack_given() {
    let islands = mask(&|i, _| !(3..6).contains(&i));
    let p = Point::new;
    assert!(islands.holds(p(5.0, 6.0), 0.0), "on the edge");
    assert!(!islands.holds(p(5.0007, 6.0), 0.0));
    assert!(islands.holds(p(5.0007, 6.0), 0.001));
    assert!(!islands.holds(p(5.0007, 6.0), 0.0005));
    assert!(islands.holds(p(7.9993, 6.0), 0.001), "from the other side");
    assert!(islands.holds(p(1.9993, 2.9993), 0.001), "past a corner");
    assert!(!islands.holds(p(1.9993, 2.9993), 0.0009));
    assert!(!islands.holds(p(5.5, 6.0), 10.0), "no more than 0.1 mm");
    assert!(islands.holds(p(5.09, 6.0), 10.0));
    assert!(!islands.holds(p(5.0007, 6.0), f64::NAN));
    assert!(!islands.holds(p(5.0007, 6.0), -1.0));
}

/// Upstream's rectangles: a row's runs, and a run that is the very run
/// of the row below makes that rectangle a row taller. They cover the
/// cells that are in exactly, and do not overlap.
#[test]
fn the_mask_is_rectangles_on_the_cells_edges() {
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| Rect {
        min: Point::new(x0, y0),
        max: Point::new(x1, y1),
    };
    assert_eq!(
        mask(&|_, _| true).rectangles(),
        [rect(2.0, 3.0, 12.0, 13.0)]
    );
    assert_eq!(
        mask(&|i, _| !(3..6).contains(&i)).rectangles(),
        [rect(2.0, 3.0, 5.0, 13.0), rect(8.0, 3.0, 12.0, 13.0)]
    );
    // An L: the foot is one rectangle, the leg another.
    assert_eq!(
        mask(&|i, j| j < 2 || i < 3).rectangles(),
        [rect(2.0, 3.0, 12.0, 5.0), rect(2.0, 5.0, 5.0, 13.0)]
    );
    assert!(mask(&|_, _| false).rectangles().is_empty());
    // Every cell that is in is in exactly one rectangle.
    let board = mask(&|i, j| (i * 7 + j * 3) % 5 < 3);
    for j in 0..10 {
        for i in 0..10 {
            let middle = Point::new(2.5 + f64::from(i), 3.5 + f64::from(j));
            let holding = board
                .rectangles()
                .iter()
                .filter(|r| {
                    middle.x > r.min.x
                        && middle.x < r.max.x
                        && middle.y > r.min.y
                        && middle.y < r.max.y
                })
                .count();
            assert_eq!(
                holding,
                usize::from((i * 7 + j * 3) % 5 < 3),
                "cell ({i}, {j})"
            );
        }
    }
}

/// Upstream's `MAX_SLOPE_RECTANGLES`: a mask of more pieces than one
/// operation may cut is refused with a typed error and the limit, where
/// upstream warns `finishSlopeTooComplex`; one of exactly the limit is
/// made.
#[test]
fn a_mask_of_too_many_pieces_is_refused() {
    // A checkerboard of 400 × 251 cells: 50 200 cells in, none beside
    // another.
    let board = |ny: u32| {
        let cells = (0..ny)
            .flat_map(|j| (0..400).map(move |i| (i + j) % 2 == 0))
            .collect();
        SlopeDomain::of_mask(Point::new(0.0, 0.0), 0.1, (400, ny), cells)
    };
    assert_eq!(board(250).unwrap().rectangles().len(), MAX_SLOPE_RECTANGLES);
    let refused = board(251).unwrap_err();
    assert_eq!(
        refused,
        CamError::SurfaceSlopeTooComplex {
            op: OperationId::new("op"),
            limit: 50_000,
        }
    );
    assert_eq!(
        refused.to_string(),
        "operation `op` has a slope range that picks out more than 50000 separate patches of its surface; widen the range (slope_min_deg, slope_max_deg), smooth the model, or cut a smaller area with a boundary"
    );
}

/// The slope is the cutter-location surface's, for each of the four
/// cutters: on a grid that is a plane 20° steep, with a flat round it
/// wide enough that no cutter reaches the grid's edge, every cell a
/// cutter's reach inside the plane is 20° to a thousandth of a degree,
/// whichever way the plane climbs. A plane's cutter-location surface is
/// the plane, lifted by a constant.
#[test]
fn a_planes_slope_is_its_own_for_every_cutter() {
    let cell_mm = 0.25;
    for rotation in [0.0_f64, 0.5, 1.2] {
        let area = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(30.0, 30.0),
        };
        let grid = HeightGrid::from_fn(area, cell_mm, |cell| {
            let middle = Point::new(
                (cell.min.x + cell.max.x) / 2.0,
                (cell.min.y + cell.max.y) / 2.0,
            );
            let along = middle.x * rotation.cos() + middle.y * rotation.sin();
            Some(20.0 + along * 20.0_f64.to_radians().tan())
        })
        .unwrap();
        for (name, tip) in test_tips() {
            let narrow =
                SlopeDomain::of(&op(), &grid, &tip, range(Some(19.999), Some(20.001))).unwrap();
            let reach_mm = tip.radius_mm() + 2.0 * cell_mm;
            let mut counted = 0;
            let mut at = reach_mm;
            while at < 30.0 - reach_mm {
                let mut across = reach_mm;
                while across < 30.0 - reach_mm {
                    assert!(
                        narrow.contains(Point::new(at + 0.01, across + 0.01)),
                        "{name} turned {rotation}: ({at}, {across}) is not at 20°"
                    );
                    counted += 1;
                    across += 1.3;
                }
                at += 1.3;
            }
            assert!(counted > 100, "{name}: {counted}");
        }
    }
}
