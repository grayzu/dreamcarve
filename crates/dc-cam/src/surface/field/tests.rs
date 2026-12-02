// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/constantScallopField.test.ts

//! Tests of the constant scallop field: the pure maths, on grids made by
//! hand. The five upstream tests are ported under names that say what
//! they show; the rest are DreamCarve's own (the knight's move, ties,
//! the saddle the other way, the direction of a curve in Y-up, the
//! limits).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]
#![allow(clippy::cast_precision_loss, reason = "small counts of cells")]

use super::*;
use dc_geometry::assert_approx_eq;

/// A `nx` × `ny` grid of 1 mm cells from the origin, every cell valid,
/// the tip at `z(i, j)` (upstream's `grid`).
fn grid(nx: u32, ny: u32, z: impl Fn(u32, u32) -> f64) -> ClGrid {
    let mut z_mm = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            z_mm.push(z(i, j));
        }
    }
    ClGrid {
        origin: Point::new(0.0, 0.0),
        cell_mm: 1.0,
        nx,
        ny,
        z_mm,
        valid: vec![true; (nx * ny) as usize],
    }
}

fn field_of(grid: ClGrid) -> Field {
    distance_field(grid, MAX_FIELD_CELLS).unwrap().unwrap()
}

/// Port of `testFlatDistanceUsesNearestBoundary`: on a flat 7 × 7 grid
/// the middle cell is three cells from the nearest seed, the ring of
/// cells round the edge.
#[test]
fn on_a_flat_the_distance_is_to_the_nearest_edge() {
    let field = field_of(grid(7, 7, |_, _| 4.0));
    assert_approx_eq!(field.distance_mm(3, 3), 3.0, 1e-9);
    assert_approx_eq!(field.distance_mm(0, 3), 0.0, 1e-12);
    assert_approx_eq!(field.distance_mm(1, 1), 1.0, 1e-9);
}

/// Port of `testInclinedDistanceUsesTrue3DEdgeLength`: on a grid
/// rising 1 mm a cell along X, the middle of a 7-wide strip is three
/// cells from its long edges, `3 · √2` along the slope.
#[test]
fn on_a_slope_the_distance_is_along_it() {
    let field = field_of(grid(7, 101, |i, _| f64::from(i)));
    assert_approx_eq!(field.distance_mm(3, 50), 3.0 * 2.0_f64.sqrt(), 1e-9);
}

/// Port of `testHoleAndDisconnectedComponentsSeedIndependently`: a
/// column of cells that may not be cut splits the grid in two, and a
/// cell that may not be cut makes a hole; a cell beside the hole is a
/// seed, and the second part has its own distances.
#[test]
fn a_hole_and_a_second_part_have_their_own_seeds() {
    let mut input = grid(9, 7, |_, _| 0.0);
    for j in 0..7 {
        input.valid[(j * 9 + 4) as usize] = false;
    }
    input.valid[3 * 9 + 1] = false;
    let field = field_of(input);
    assert_eq!(field.distance_mm(2, 3), 0.0, "beside the hole");
    assert!(field.distance_mm(6, 3).is_finite(), "the second part");
    assert!(field.distance_mm(4, 3).is_infinite(), "not cut");
}

/// Port of `testLevelSetsJoinIntoStableClosedContours`: a flat 9 × 9
/// grid at a spacing of 2 has curves, closed ones among them, and the
/// same ones every time.
#[test]
fn curves_close_and_are_the_same_every_time() {
    let field = field_of(grid(9, 9, |_, _| 0.0));
    let first = level_sets(&field, 2.0, MAX_CONTOUR_POINTS).unwrap();
    let second = level_sets(&field_of(grid(9, 9, |_, _| 0.0)), 2.0, MAX_CONTOUR_POINTS).unwrap();
    assert!(!first.is_empty());
    assert!(first.iter().any(|c| c.closed));
    assert_eq!(first, second);
    // The curve at 2 is the square of cells 2 from the edge.
    let two: Vec<&LevelSet> = first.iter().filter(|c| c.level == 1).collect();
    assert_eq!(two.len(), 1);
    for p in &two[0].points {
        let inset = (p.x - 0.5).min(8.5 - p.x).min(p.y - 0.5).min(8.5 - p.y);
        assert!((inset - 2.0).abs() < 1e-9, "{p:?}");
    }
}

/// A square of four cells with distances `values` at its corners,
/// counter-clockwise from its lowest.
fn square(values: [f64; 4]) -> Field {
    let grid = ClGrid {
        origin: Point::new(0.0, 0.0),
        cell_mm: 1.0,
        nx: 2,
        ny: 2,
        z_mm: vec![0.0; 4],
        valid: vec![true; 4],
    };
    // Row by row: (0, 0), (1, 0), (0, 1), (1, 1).
    let [a, b, c, d] = values;
    Field::of_distances(grid, vec![a, b, d, c])
}

/// Port of `testAmbiguousCellProducesTwoDeterministicSegments`, on its
/// own grid: distances 2, 0, 2, 0 row by row, so 2 and 0 along the
/// bottom and 2 and 0 along the top. Read so, the square is not a
/// saddle (upstream's name says it is): its two corners at 2 are on one
/// side. At a spacing of 1 it has one open piece of two points at each
/// of the levels 1 and 2, the same every time.
#[test]
fn a_square_crossed_once_has_one_piece_a_level() {
    // Counter-clockwise from the lowest corner: (0, 0), (1, 0), (1, 1),
    // (0, 1).
    let field = square([2.0, 0.0, 0.0, 2.0]);
    let curves = level_sets(&field, 1.0, MAX_CONTOUR_POINTS).unwrap();
    assert_eq!(curves.len(), 2, "{curves:?}");
    assert!(curves.iter().all(|c| !c.closed && c.points.len() == 2));
    assert_eq!(curves, level_sets(&field, 1.0, MAX_CONTOUR_POINTS).unwrap());
    // At 1 it crosses half way along the bottom and the top.
    let one = &curves[0];
    assert_eq!(one.level, 1);
    for p in &one.points {
        assert_approx_eq!(p.x, 1.0, 1e-12);
    }
}

/// A saddle: a square with its two opposite corners at 2 and the others
/// at 0. At level 1 its mean, 1, is at the level, so the corners at 2
/// are joined through the middle and each corner at 0 is cut off by a
/// piece of its own.
#[test]
fn a_saddle_at_its_mean_joins_the_corners_above() {
    let field = square([2.0, 0.0, 2.0, 0.0]);
    let curves: Vec<LevelSet> = level_sets(&field, 1.0, MAX_CONTOUR_POINTS)
        .unwrap()
        .into_iter()
        .filter(|c| c.level == 1)
        .collect();
    assert_eq!(curves.len(), 2, "{curves:?}");
    assert!(curves.iter().all(|c| !c.closed && c.points.len() == 2));
    let cut_off = |corner: Point| {
        curves.iter().any(|c| {
            c.points
                .iter()
                .all(|p| (p.x - corner.x).abs() + (p.y - corner.y).abs() <= 0.5 + 1e-9)
        })
    };
    assert!(cut_off(Point::new(1.5, 0.5)) && cut_off(Point::new(0.5, 1.5)));
}

/// The saddle the other way: at 1.5 the mean, 1, is below the level, so
/// the two corners above are kept apart, each cut off by its own piece.
#[test]
fn a_saddle_below_its_mean_keeps_the_corners_above_apart() {
    let field = square([2.0, 0.0, 2.0, 0.0]);
    let curves = level_sets(&field, 1.5, MAX_CONTOUR_POINTS).unwrap();
    assert_eq!(curves.len(), 2, "{curves:?}");
    let cut_off = |corner: Point| {
        curves.iter().any(|c| {
            c.points
                .iter()
                .all(|p| (p.x - corner.x).abs() + (p.y - corner.y).abs() <= 0.5 + 1e-9)
        })
    };
    assert!(cut_off(Point::new(0.5, 0.5)) && cut_off(Point::new(1.5, 1.5)));
}

/// A knight's move is weighed by its own length in space: on a plane
/// rising half a millimetre a cell along Y, with one cell that may not
/// be cut, the cell five knight's moves of (2, 1) from the seed beside
/// it is `5 · √(2² + 1² + 0.5²)` away, the straight line in space, where
/// the eight neighbours alone would make it 9 % farther.
#[test]
fn a_knights_move_weighs_its_length_in_space() {
    let mut input = grid(81, 81, |_, j| 0.5 * f64::from(j));
    input.valid[20 * 81 + 20] = false;
    let field = field_of(input);
    assert_eq!(field.distance_mm(21, 21), 0.0, "a seed beside the hole");
    assert_approx_eq!(field.distance_mm(31, 26), 5.0 * 5.25_f64.sqrt(), 1e-9);
}

/// Ties are broken the same way every time, by the lower cell: a
/// symmetric grid gives a symmetric field, and two walks the same
/// distances to the last bit.
#[test]
fn ties_are_broken_the_same_way_every_time() {
    let make = || {
        field_of(grid(21, 21, |i, j| {
            ((f64::from(i) - 10.0).hypot(f64::from(j) - 10.0) * 0.7).sin()
        }))
    };
    let (a, b) = (make(), make());
    for j in 0..21 {
        for i in 0..21 {
            assert_eq!(a.distance_mm(i, j).to_bits(), b.distance_mm(i, j).to_bits());
            assert_approx_eq!(a.distance_mm(i, j), a.distance_mm(20 - i, j), 1e-9);
            assert_approx_eq!(a.distance_mm(i, j), a.distance_mm(j, i), 1e-9);
        }
    }
}

/// Y-up: a curve has the side farther from the seeds on its left. On a
/// flat grid the curves are squares inside the edge, so each goes round
/// counter-clockwise, its middle on its left.
#[test]
fn a_curve_has_the_farther_side_on_its_left() {
    let field = field_of(grid(15, 11, |_, _| 0.0));
    let curves = level_sets(&field, 1.5, MAX_CONTOUR_POINTS).unwrap();
    assert!(curves.len() >= 3);
    for curve in &curves {
        assert!(curve.closed, "{curve:?}");
        let doubled: f64 = curve
            .points
            .iter()
            .zip(curve.points.iter().cycle().skip(1))
            .map(|(a, b)| a.x * b.y - b.x * a.y)
            .sum();
        assert!(doubled > 0.0, "level {}: clockwise", curve.level);
    }
}

/// No field is made of more cells than it may have, nor curves of more
/// points: each is a [`TooMany`] that names it. A grid with no cell to
/// cut has no field.
#[test]
fn the_field_and_its_curves_are_bounded() {
    assert_eq!(
        distance_field(grid(10, 10, |_, _| 0.0), 99).unwrap_err(),
        TooMany {
            what: "distance field cells",
            count: 100,
            limit: 99
        }
    );
    let field = field_of(grid(30, 30, |_, _| 0.0));
    let all = level_sets(&field, 1.0, MAX_CONTOUR_POINTS).unwrap();
    let points: usize = all.iter().map(|c| c.points.len()).sum();
    let refused = level_sets(&field, 1.0, 10).unwrap_err();
    assert_eq!((refused.what, refused.limit), ("contour points", 10));
    assert!(points > 10);
    let mut none = grid(4, 4, |_, _| 0.0);
    none.valid = vec![false; 16];
    assert!(distance_field(none, MAX_FIELD_CELLS).unwrap().is_none());
    // A spacing that is not one has no curves.
    for spacing in [0.0, -1.0, f64::NAN] {
        assert!(
            level_sets(&field, spacing, MAX_CONTOUR_POINTS)
                .unwrap()
                .is_empty()
        );
    }
}

/// A curve that meets the edge of the cells that take part is open: on
/// a grid whose middle column cannot be cut the field's curves near it
/// end where the squares stop, and are walked from their start.
#[test]
fn a_curve_that_meets_cells_not_cut_is_open() {
    let mut input = grid(12, 12, |_, _| 0.0);
    // Cells that are valid but have no distance from a seed do not take
    // part; here a strip is cut off from the seeds by distances made
    // infinite by hand.
    input.valid = vec![true; 144];
    let mut field = field_of(input);
    for j in 0..12 {
        field.distance_mm[(j * 12 + 6) as usize] = f64::INFINITY;
    }
    let curves = level_sets(&field, 2.0, MAX_CONTOUR_POINTS).unwrap();
    assert!(curves.iter().any(|c| !c.closed), "{curves:?}");
    for curve in curves.iter().filter(|c| !c.closed) {
        assert!(curve.points.len() >= 2);
    }
}
