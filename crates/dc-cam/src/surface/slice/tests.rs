// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/meshSlicing.test.ts

//! The ports of `meshSlicing.test.ts`, and what this port changed.
//!
//! Upstream's outlines repeat their first point at the end; these do
//! not, so a count of points is one fewer. Its `testSliceCacheReuse` has
//! no port, since there is no cache. Its
//! `testOpenContourCostsWhatTheClosedRingCosts` compares two timings;
//! here it is the fact behind them, that an open contour is one chain,
//! which no clock can make flaky.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]

use super::*;
use dc_geometry::assert_approx_eq;
use std::f64::consts::TAU;

/// The area an outline encloses, mm².
fn area_mm2(polygon: &[Point]) -> f64 {
    let doubled: f64 = polygon
        .iter()
        .zip(polygon.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    doubled.abs() / 2.0
}

/// The lowest and highest X and Y of an outline.
fn bounds(polygon: &[Point]) -> (f64, f64, f64, f64) {
    polygon.iter().fold(
        (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ),
        |(x0, x1, y0, y1), p| (x0.min(p.x), x1.max(p.x), y0.min(p.y), y1.max(p.y)),
    )
}

/// Positions and triangles a test is building a mesh from.
#[derive(Default)]
struct Builder {
    positions: Vec<Point3>,
    triangles: Vec<[u32; 3]>,
}

impl Builder {
    fn first(&self) -> u32 {
        u32::try_from(self.positions.len()).expect("a fixture is small")
    }

    /// Upstream's `appendBox`: a box of eight corners and twelve faces.
    fn append_box(&mut self, [min_x, max_x, min_y, max_y, min_z, max_z]: [f64; 6]) {
        let offset = self.first();
        self.positions.extend([
            Point3::new(min_x, min_y, min_z),
            Point3::new(max_x, min_y, min_z),
            Point3::new(max_x, max_y, min_z),
            Point3::new(min_x, max_y, min_z),
            Point3::new(min_x, min_y, max_z),
            Point3::new(max_x, min_y, max_z),
            Point3::new(max_x, max_y, max_z),
            Point3::new(min_x, max_y, max_z),
        ]);
        let faces = [
            [0, 1, 2],
            [0, 2, 3],
            [4, 6, 5],
            [4, 7, 6],
            [0, 4, 5],
            [0, 5, 1],
            [1, 5, 6],
            [1, 6, 2],
            [2, 6, 7],
            [2, 7, 3],
            [3, 7, 4],
            [3, 4, 0],
        ];
        self.triangles
            .extend(faces.map(|face| face.map(|corner| offset + corner)));
    }

    /// Upstream's `appendVerticalQuad`: a wall from `a` to `b` in plan,
    /// from Z = −1 to Z = 1, in two triangles.
    fn append_vertical_quad(&mut self, a: (f64, f64), b: (f64, f64)) {
        let offset = self.first();
        self.positions.extend([
            Point3::new(a.0, a.1, -1.0),
            Point3::new(b.0, b.1, -1.0),
            Point3::new(b.0, b.1, 1.0),
            Point3::new(a.0, a.1, 1.0),
        ]);
        self.triangles.extend([
            [offset, offset + 1, offset + 2],
            [offset, offset + 2, offset + 3],
        ]);
    }

    fn index(self) -> SliceIndex {
        SliceIndex::new(&TriMesh::new(self.positions, self.triangles).expect("a fixture is a mesh"))
    }
}

/// Upstream's `makeBoxes`.
fn boxes(all: &[[f64; 6]]) -> SliceIndex {
    let mut builder = Builder::default();
    for one in all {
        builder.append_box(*one);
    }
    builder.index()
}

/// Upstream's `ringColumns`: `count` columns evenly round a circle.
fn ring_columns(count: u32, radius_mm: f64) -> Vec<(f64, f64)> {
    (0..count)
        .map(|i| {
            let at_rad = f64::from(i) / f64::from(count) * TAU;
            (radius_mm * at_rad.cos(), radius_mm * at_rad.sin())
        })
        .collect()
}

/// Upstream's `wallMesh`: one wall a pair of columns; `closed` adds the
/// one from the last back to the first.
fn wall(columns: &[(f64, f64)], closed: bool) -> SliceIndex {
    let mut builder = Builder::default();
    let quads = if closed {
        columns.len()
    } else {
        columns.len() - 1
    };
    for i in 0..quads {
        builder.append_vertical_quad(columns[i], columns[(i + 1) % columns.len()]);
    }
    builder.index()
}

/// Ports `testCubeMidSlice`: a cube cut half way up is its square.
#[test]
fn a_cube_cut_half_way_is_its_square() {
    let slice = boxes(&[[0.0, 10.0, 0.0, 10.0, -5.0, 5.0]]).slice(0.0);
    assert_eq!(slice.polygons.len(), 1);
    let polygon = &slice.polygons[0];
    // Upstream asks for five points, its first repeated at the end.
    assert!(polygon.len() >= 4, "{} points", polygon.len());
    assert_approx_eq!(area_mm2(polygon), 100.0, 1e-6);
    let (x0, x1, y0, y1) = bounds(polygon);
    assert_approx_eq!(x0, 0.0, 1e-6);
    assert_approx_eq!(x1, 10.0, 1e-6);
    assert_approx_eq!(y0, 0.0, 1e-6);
    assert_approx_eq!(y1, 10.0, 1e-6);
    assert_eq!(slice.open_chains, 0);
}

/// Ports `testSeparatedIslands`: two boxes apart are two outlines.
#[test]
fn boxes_apart_are_outlines_apart() {
    let slice = boxes(&[
        [0.0, 10.0, 0.0, 10.0, -5.0, 5.0],
        [20.0, 25.0, 20.0, 25.0, -5.0, 5.0],
    ])
    .slice(0.0);
    let mut areas: Vec<f64> = slice.polygons.iter().map(|p| area_mm2(p)).collect();
    areas.sort_by(f64::total_cmp);
    assert_eq!(areas.len(), 2);
    assert_approx_eq!(areas[0], 25.0, 1e-6);
    assert_approx_eq!(areas[1], 100.0, 1e-6);
}

/// The four walls of a square from (`x`, `y`) of side `side`, each a
/// hundred-thousandth of a millimetre short of the next.
fn gapped_square(builder: &mut Builder, x: f64, y: f64, side: f64) {
    let gap = 1e-5;
    let (far_x, far_y) = (x + side, y + side);
    builder.append_vertical_quad((x, y), (far_x, y));
    builder.append_vertical_quad((far_x + gap, y), (far_x + gap, far_y));
    builder.append_vertical_quad((far_x, far_y + gap), (x, far_y + gap));
    builder.append_vertical_quad((x - gap, far_y), (x - gap, y));
}

/// Ports `testSmallOpenGapsAreStitched`: walls that a file's rounding
/// left 10⁻⁵ mm apart at every corner are one closed outline.
#[test]
fn small_gaps_are_stitched() {
    let mut builder = Builder::default();
    gapped_square(&mut builder, 0.0, 0.0, 10.0);
    let slice = builder.index().slice(0.0);
    assert_eq!(slice.polygons.len(), 1);
    assert_eq!(slice.open_chains, 0);
    assert_approx_eq!(area_mm2(&slice.polygons[0]), 100.0, 1e-3);
}

/// Ports `testMultipleSmallGapLoopsStaySeparate`: stitching joins the
/// nearest ends, so two such squares stay two.
#[test]
fn gapped_loops_apart_stay_apart() {
    let mut builder = Builder::default();
    gapped_square(&mut builder, 0.0, 0.0, 10.0);
    gapped_square(&mut builder, 20.0, 20.0, 5.0);
    let slice = builder.index().slice(0.0);
    let mut areas: Vec<f64> = slice.polygons.iter().map(|p| area_mm2(p)).collect();
    areas.sort_by(f64::total_cmp);
    assert_eq!(areas.len(), 2);
    assert_eq!(slice.open_chains, 0);
    assert_approx_eq!(areas[0], 25.0, 1e-3);
    assert_approx_eq!(areas[1], 100.0, 1e-3);
}

/// Ports `testOpenSliceIsNotClosedWithShortcut`: two walls that meet at
/// one corner are an open chain, counted, and no outline. Closing it
/// with a straight line would invent a wall.
#[test]
fn an_open_slice_stays_open() {
    let positions = vec![
        Point3::new(0.0, 0.0, -1.0),
        Point3::new(10.0, 0.0, -1.0),
        Point3::new(10.0, 5.0, -1.0),
        Point3::new(0.0, 0.0, 1.0),
        Point3::new(10.0, 0.0, 1.0),
        Point3::new(10.0, 5.0, 1.0),
    ];
    let triangles = vec![[0, 1, 4], [0, 4, 3], [1, 2, 5], [1, 5, 4]];
    let slice = SliceIndex::new(&TriMesh::new(positions, triangles).unwrap()).slice(0.0);
    assert!(slice.polygons.is_empty(), "{:?}", slice.polygons);
    assert!(slice.open_chains > 0);
    assert_eq!(slice.segments, 4);
}

/// Ports `testRingSplitAtOneNodeSlicesAsOneContour`: a ring whose one
/// corner is displaced in one of its two walls, by more than the
/// lattice chain ends are told apart on and less than the stitching
/// tolerance, reaches the chaining as one open path and is stitched
/// closed. It holds the join of the two walks: the second half goes in
/// front, reversed, and the other way round would fold the outline.
#[test]
fn a_ring_split_at_one_point_is_one_outline() {
    let (half, per_side) = (10.0, 8_u32);
    let corners = [(-half, -half), (half, -half), (half, half), (-half, half)];
    let mut columns = Vec::new();
    for side in 0..4 {
        let (from, to) = (corners[side], corners[(side + 1) % 4]);
        for step in 0..per_side {
            let t = f64::from(step) / f64::from(per_side);
            columns.push((from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t));
        }
    }
    let split = 1e-5;
    let mut builder = Builder::default();
    for i in 0..columns.len() {
        let (a, b) = (columns[i], columns[(i + 1) % columns.len()]);
        let start = if i == 1 { (a.0, a.1 + split) } else { a };
        builder.append_vertical_quad(start, b);
    }
    let slice = builder.index().slice(0.0);
    assert_eq!(slice.polygons.len(), 1);
    assert_eq!(slice.open_chains, 0);
    let polygon = &slice.polygons[0];
    // Two crossings a wall, one on its upright edge and one on its
    // diagonal, and the point the split adds.
    assert!(
        polygon.len() >= columns.len() * 2 - 1,
        "{} points",
        polygon.len()
    );
    assert_approx_eq!(area_mm2(polygon), (half * 2.0).powi(2), 1e-2);
}

/// Ports the fact under `testOpenContourCostsWhatTheClosedRingCosts`
/// (upstream's issue #689): a wall that does not come round is one open
/// chain, however it was entered, and the same wall closed is one
/// outline of as many pieces. Without the second walk the open one
/// comes out two pieces at a time, hundreds of chains, and the
/// stitching's cost is the cube of that.
#[test]
fn an_open_contour_is_one_chain() {
    let quads = 400;
    let open = wall(&ring_columns(quads + 1, 10.0), false).slice(0.0);
    let closed = wall(&ring_columns(quads, 10.0), true).slice(0.0);
    assert_eq!(open.segments, closed.segments);
    assert_eq!(open.open_chains, 1);
    assert!(open.polygons.is_empty());
    assert_eq!(closed.open_chains, 0);
    assert_eq!(closed.polygons.len(), 1);
}

/// Not upstream's: a corner exactly on the level, between a corner
/// above and one below, is crossed by both its edges, and upstream then
/// takes that corner twice and drops the piece. Each wall here is two
/// such triangles and two that only touch the level, with a corner at
/// Z = 0 half way up each upright; the slice is the whole square.
#[test]
fn a_corner_on_the_level_loses_no_piece() {
    let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
    let mut positions = Vec::new();
    for (x, y) in square {
        positions.extend([
            Point3::new(x, y, -1.0),
            Point3::new(x, y, 0.0),
            Point3::new(x, y, 1.0),
        ]);
    }
    let mut triangles = Vec::new();
    for a in 0..4_u32 {
        let b = (a + 1) % 4;
        let (a_low, a_mid, a_high) = (a * 3, a * 3 + 1, a * 3 + 2);
        let (b_low, b_high) = (b * 3, b * 3 + 2);
        triangles.extend([
            // Touches the level from below, and from above: no piece.
            [a_low, b_low, a_mid],
            [a_mid, a_high, b_high],
            // Its second corner is on the level: the first two edges
            // both cross at it.
            [b_low, a_mid, b_high],
        ]);
    }
    let slice = SliceIndex::new(&TriMesh::new(positions, triangles).unwrap()).slice(0.0);
    assert_eq!(slice.segments, 4);
    assert_eq!(slice.open_chains, 0);
    assert_eq!(slice.polygons.len(), 1);
    assert_approx_eq!(area_mm2(&slice.polygons[0]), 100.0, 1e-9);
}

/// A level that only touches the mesh, or misses it, cuts nothing: a
/// face in the plane has no corner strictly on each side. This is why
/// every caller slices a hair above the level it means.
#[test]
fn a_level_on_a_face_cuts_nothing() {
    let index = boxes(&[[0.0, 10.0, 0.0, 10.0, 0.0, 5.0]]);
    for z_mm in [0.0, 5.0, -1.0, 6.0] {
        let slice = index.slice(z_mm);
        assert!(slice.polygons.is_empty(), "at {z_mm}");
        assert_eq!(slice.open_chains, 0, "at {z_mm}");
    }
    assert_eq!(index.slice(1e-6).polygons.len(), 1);
    assert_approx_eq!(index.min_z_mm(), 0.0, 1e-12);
    assert_approx_eq!(index.max_z_mm(), 5.0, 1e-12);
}
