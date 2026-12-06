// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceParallel.ts (HeightMap,
//   buildHeightMap, queryHeightMapTopZ)
//   src/engine/toolpaths/constantScallopField.ts (the marching squares of
//   extractConstantDistanceContours)

//! Height grids: a model seen from above, as the highest it reaches over
//! each square cell of a rectangle (`docs/specs/phase-7/design.md`, "Data
//! model → dc-geometry" and "Sampling: the height grid").
//!
//! The layout is upstream's: row-major square cells from the rectangle's
//! lowest corner, the highest surface a cell, and nothing where no
//! triangle is. Row 0 is at the lowest Y, which in this Y-up frame is the
//! edge nearest the operator; upstream's row 0 is its numerically lowest
//! Y too, and nothing here depends on which edge that is.
//!
//! Three things differ, all one way: **a grid is never below the model,
//! and an outline taken from it is never inside the model.**
//!
//! - *Sampling.* Upstream gives a cell the triangle's height at the
//!   cell's centre, so it can sit half a cell's rise low on a slope and
//!   misses a triangle that covers no centre. Here a cell holds the
//!   highest any triangle reaches anywhere over it, found by clipping the
//!   triangle to the cell. It is therefore exactly the model's highest
//!   point over the cell: at or above the model everywhere in the cell,
//!   and above it by no more than the model rises across the cell.
//! - *Walls on a cell line.* A triangle is over a cell when it reaches
//!   more than a billionth of a cell into it. A wall standing exactly on
//!   the line between two cells then belongs to the cells on its high
//!   side alone, and does not make the cells beyond it as high; their
//!   closed rectangles still hold every point of the model.
//! - *Contours.* Upstream's marching squares runs between cell centres.
//!   [`HeightGrid::contours`] runs between cell corners, a corner as high
//!   as the highest cell at it, so the outline it draws contains every
//!   cell that reaches the level.
//!
//! Winding is settled by [`Contour`] and [`nest`](crate::nest) as
//! everywhere in this crate (ADR-0001): nothing is copied from upstream's
//! Y-down tables, whose segment directions its own joining throws away.

use crate::GeometryError;
use crate::contour::Contour;
use crate::mesh::TriMesh;
use crate::point::{EPS_MM, Point, Point3, Rect};
use crate::polyline::{Polyline, Vertex};
use crate::region::{Region, nest_unchecked};
use std::collections::{HashMap, HashSet};

/// The most cells a grid may have (2²⁴: 128 MB of heights). The callers
/// that choose a cell size keep well under it with limits of their own
/// and a warning; this one only stops a slip in a cell size from asking
/// for memory that is not there.
pub const MAX_GRID_CELLS: usize = 1 << 24;

/// How far into a cell a triangle must reach to be over it, as a
/// fraction of a cell. Far above the rounding of the arithmetic that
/// places a triangle among the cells, so a wall meant to stand on a cell
/// line is on it; far below anything a cutter could tell.
const OVERLAP_MIN_CELLS: f64 = 1e-9;

/// A cell whose share of a blend is at or under this takes no part in
/// it ([`HeightGrid::top_at`]); upstream's `1e-12`.
const BLEND_MIN_WEIGHT: f64 = 1e-12;

/// Three points of an outline are in line, and the middle one dropped,
/// when the sine of the turn at it is at or under this.
const STRAIGHT_MAX_SINE: f64 = 1e-9;

/// Heights over a rectangle. Cell (i, j) covers
/// [x₀ + i·c, x₀ + (i+1)·c) × [y₀ + j·c, y₀ + (j+1)·c), with (x₀, y₀) the
/// rectangle's lowest corner and `c` the cell; row 0 is at the lowest Y.
/// A cell has no height where the model has no surface over it.
#[derive(Debug, Clone)]
pub struct HeightGrid {
    origin: Point,
    cell_mm: f64,
    nx: u32,
    ny: u32,
    /// Row-major, `j * nx + i`; NaN where there is no surface.
    z_mm: Vec<f64>,
}

impl HeightGrid {
    /// The grid of `mesh` over `area` in cells of `cell_mm`: each cell
    /// the highest the mesh reaches anywhere over it, millimetres, and
    /// none where it reaches more than a billionth of a cell into the
    /// cell nowhere. The last column and row reach past `area` when its
    /// size is not a whole number of cells.
    ///
    /// Fails with [`GeometryError::GridCell`] for a cell that is not a
    /// positive finite number, [`GeometryError::GridArea`] for an area
    /// that is not finite or is inside out, and
    /// [`GeometryError::GridTooLarge`] over [`MAX_GRID_CELLS`].
    pub fn of_mesh(mesh: &TriMesh, area: Rect, cell_mm: f64) -> Result<Self, GeometryError> {
        let mut grid = Self::empty(area, cell_mm)?;
        grid.z_mm = vec![f64::NAN; grid.nx as usize * grid.ny as usize];
        // The triangle's part in one row of cells, and the room to make
        // it in: kept between triangles so that none allocates.
        let (mut strip, mut scratch) = (Vec::with_capacity(8), Vec::with_capacity(8));
        for triangle in mesh.corners() {
            grid.raise_over(&triangle, &mut strip, &mut scratch);
        }
        Ok(grid)
    }

    /// The grid over `area` in cells of `cell_mm` whose cell is what `f`
    /// gives for the cell's rectangle, asked row by row from the lowest
    /// corner: a height in millimetres, or `None` for no surface.
    ///
    /// Fails as [`HeightGrid::of_mesh`] does, and with
    /// [`GeometryError::GridHeightNotFinite`] when `f` gives a height
    /// that is not a finite number.
    pub fn from_fn(
        area: Rect,
        cell_mm: f64,
        f: impl Fn(Rect) -> Option<f64>,
    ) -> Result<Self, GeometryError> {
        let mut grid = Self::empty(area, cell_mm)?;
        grid.z_mm.reserve_exact(grid.nx as usize * grid.ny as usize);
        for j in 0..grid.ny {
            for i in 0..grid.nx {
                let z_mm = match f(grid.cell_rect(i, j)) {
                    None => f64::NAN,
                    Some(z_mm) if z_mm.is_finite() => z_mm,
                    Some(_) => return Err(GeometryError::GridHeightNotFinite { i, j }),
                };
                grid.z_mm.push(z_mm);
            }
        }
        Ok(grid)
    }

    /// The grid's layout over `area`, with no heights yet.
    fn empty(area: Rect, cell_mm: f64) -> Result<Self, GeometryError> {
        if !cell_mm.is_finite() || cell_mm <= 0.0 {
            return Err(GeometryError::GridCell { cell_mm });
        }
        let (width_mm, height_mm) = (area.width_mm(), area.height_mm());
        let finite = [area.min.x, area.min.y, width_mm, height_mm]
            .iter()
            .all(|v| v.is_finite());
        if !finite || width_mm < 0.0 || height_mm < 0.0 {
            return Err(GeometryError::GridArea);
        }
        let across = (width_mm / cell_mm).ceil().max(1.0);
        let up = (height_mm / cell_mm).ceil().max(1.0);
        let cells = across * up;
        if cells > MAX_GRID_CELLS as f64 {
            return Err(GeometryError::GridTooLarge {
                cells,
                limit: MAX_GRID_CELLS,
            });
        }
        Ok(Self {
            origin: area.min,
            cell_mm,
            nx: whole(across),
            ny: whole(up),
            z_mm: Vec::new(),
        })
    }

    /// Raises every cell `triangle` is over to the highest it reaches
    /// over that cell.
    ///
    /// Row by row: the triangle is clipped to the row's strip, which
    /// leaves a flat polygon of five corners at most, and for each cell
    /// of the row that polygon reaches into, the highest of its edges
    /// between the cell's two sides is the highest of the triangle over
    /// the cell, since a flat face is highest at a corner of what is cut
    /// from it. Nothing is divided by the triangle's area, so a wall
    /// (no area seen from above) is its own top edge, and a sliver is
    /// as sound as any other.
    fn raise_over(
        &mut self,
        triangle: &[Point3; 3],
        strip: &mut Vec<Point3>,
        scratch: &mut Vec<Point3>,
    ) {
        let [a, b, c] = *triangle;
        let (origin, cell_mm) = (self.origin, self.cell_mm);
        let rows_span = (
            (a.y.min(b.y).min(c.y) - origin.y) / cell_mm,
            (a.y.max(b.y).max(c.y) - origin.y) / cell_mm,
        );
        let columns_span = (
            (a.x.min(b.x).min(c.x) - origin.x) / cell_mm,
            (a.x.max(b.x).max(c.x) - origin.x) / cell_mm,
        );
        let rows = cell_range(rows_span.0, rows_span.1, self.ny);
        let columns = cell_range(columns_span.0, columns_span.1, self.nx);
        let (Some((j0, j1)), Some((i0, i1))) = (rows, columns) else {
            return;
        };
        if (i0, j0) == (i1, j1) && on_grid(rows_span, self.ny) && on_grid(columns_span, self.nx) {
            // The whole triangle is over one cell: most of a fine mesh.
            // Only when all of it is on the grid: the cells it reaches
            // are held to the grid, and a triangle that hangs off it
            // with one cell of its part on it is not over that cell
            // alone, so its highest corner is not that cell's height.
            self.raise(i0, j0, a.z.max(b.z).max(c.z));
            return;
        }
        for j in j0..=j1 {
            let low_mm = origin.y + f64::from(j) * cell_mm;
            let high_mm = origin.y + f64::from(j + 1) * cell_mm;
            clip_y(triangle, scratch, low_mm, Keep::AtOrAbove);
            clip_y(scratch, strip, high_mm, Keep::AtOrBelow);
            let Some(first) = strip.first() else { continue };
            let (left_mm, right_mm) = strip
                .iter()
                .fold((first.x, first.x), |(l, r), p| (l.min(p.x), r.max(p.x)));
            let Some((s0, s1)) = cell_range(
                (left_mm - origin.x) / cell_mm,
                (right_mm - origin.x) / cell_mm,
                self.nx,
            ) else {
                continue;
            };
            for i in s0..=s1 {
                let from_mm = origin.x + f64::from(i) * cell_mm;
                let to_mm = origin.x + f64::from(i + 1) * cell_mm;
                if let Some(z_mm) = highest_between(strip, from_mm, to_mm) {
                    self.raise(i, j, z_mm);
                }
            }
        }
    }

    /// Makes cell (`i`, `j`) at least `z_mm` high.
    fn raise(&mut self, i: u32, j: u32, z_mm: f64) {
        let Some(index) = self.index(i, j) else {
            return;
        };
        if let Some(slot) = self.z_mm.get_mut(index)
            && (slot.is_nan() || z_mm > *slot)
        {
            *slot = z_mm;
        }
    }

    /// Where cell (`i`, `j`) is among the heights; `None` off the grid.
    fn index(&self, i: u32, j: u32) -> Option<usize> {
        (i < self.nx && j < self.ny).then(|| j as usize * self.nx as usize + i as usize)
    }

    /// [`HeightGrid::z_mm`] for a cell counted from anywhere, so that a
    /// cell's neighbours can be asked for without minding the edges.
    fn height(&self, i: i64, j: i64) -> Option<f64> {
        self.z_mm(u32::try_from(i).ok()?, u32::try_from(j).ok()?)
    }

    /// The lowest corner of cell (0, 0), millimetres.
    #[must_use]
    pub fn origin(&self) -> Point {
        self.origin
    }

    /// The side of a cell, millimetres.
    #[must_use]
    pub fn cell_mm(&self) -> f64 {
        self.cell_mm
    }

    /// How many cells there are along X.
    #[must_use]
    pub fn nx(&self) -> u32 {
        self.nx
    }

    /// How many cells there are along Y.
    #[must_use]
    pub fn ny(&self) -> u32 {
        self.ny
    }

    /// The rectangle cell (`i`, `j`) covers, millimetres, whether or not
    /// the grid has such a cell.
    #[must_use]
    pub fn cell_rect(&self, i: u32, j: u32) -> Rect {
        let corner = |i: f64, j: f64| {
            Point::new(
                self.origin.x + i * self.cell_mm,
                self.origin.y + j * self.cell_mm,
            )
        };
        Rect {
            min: corner(f64::from(i), f64::from(j)),
            max: corner(f64::from(i) + 1.0, f64::from(j) + 1.0),
        }
    }

    /// The cell `p` is over, or `None` when it is off the grid.
    #[must_use]
    pub fn cell_at(&self, p: Point) -> Option<(u32, u32)> {
        let i = cell_index((p.x - self.origin.x) / self.cell_mm, self.nx)?;
        let j = cell_index((p.y - self.origin.y) / self.cell_mm, self.ny)?;
        Some((i, j))
    }

    /// The height of cell (`i`, `j`), millimetres: the highest the model
    /// reaches over it. `None` where the model has no surface, and off
    /// the grid.
    #[must_use]
    pub fn z_mm(&self, i: u32, j: u32) -> Option<f64> {
        let z_mm = *self.z_mm.get(self.index(i, j)?)?;
        (!z_mm.is_nan()).then_some(z_mm)
    }

    /// The height at `p`, millimetres, blended between the four cells
    /// whose centres surround it, a cell's height standing at its centre
    /// (upstream's `queryHeightMapTopZ`). Cells with no surface, and
    /// cells off the grid, take no part and the rest share their weight,
    /// so beside the model's edge it is the height of the cells that are
    /// there. `None` when none of the four has a surface.
    ///
    /// A picture of the surface for the eye and for estimates, not a
    /// bound: it can be below the model. What must clear the model reads
    /// [`HeightGrid::z_mm`]. Not taken from upstream: its search of the
    /// cells two away when the four have no surface.
    #[must_use]
    pub fn top_at(&self, p: Point) -> Option<f64> {
        // In cells, from the centre of cell (0, 0).
        let x = (p.x - self.origin.x) / self.cell_mm - 0.5;
        let y = (p.y - self.origin.y) / self.cell_mm - 0.5;
        let (column, row) = (x.floor(), y.floor());
        let (tx, ty) = (x - column, y - row);
        let (mut sum_mm, mut weight) = (0.0, 0.0);
        for (i, j, share) in [
            (column, row, (1.0 - tx) * (1.0 - ty)),
            (column + 1.0, row, tx * (1.0 - ty)),
            (column, row + 1.0, (1.0 - tx) * ty),
            (column + 1.0, row + 1.0, tx * ty),
        ] {
            if share <= BLEND_MIN_WEIGHT {
                continue;
            }
            let cell = cell_index(i, self.nx).zip(cell_index(j, self.ny));
            if let Some(z_mm) = cell.and_then(|(i, j)| self.z_mm(i, j)) {
                sum_mm += z_mm * share;
                weight += share;
            }
        }
        (weight > BLEND_MIN_WEIGHT).then(|| sum_mm / weight)
    }

    /// The cells that have a surface, as outlines along the cell edges:
    /// each region an outer outline and its holes, nested even-odd.
    /// Cells that meet only at a corner are separate outlines there. An
    /// outline can touch itself at such a corner (a ring of cells closed
    /// by a diagonal step), which [`Contour::new`] would refuse; these
    /// are built without that test.
    ///
    /// Fails with [`GeometryError::Internal`] alone.
    pub fn mask(&self) -> Result<Vec<Region>, GeometryError> {
        // The corners of the cells are a lattice of points, one more
        // each way than there are cells. Every edge between a cell that
        // has a surface and one that has none is walked with the surface
        // on its left, and marked at the point it leaves.
        let across = self.nx as usize + 1;
        let at = |(i, j): (u32, u32)| j as usize * across + i as usize;
        let mut leaving = vec![0u8; across * (self.ny as usize + 1)];
        for j in 0..self.ny {
            for i in 0..self.nx {
                if self.z_mm(i, j).is_none() {
                    continue;
                }
                let empty =
                    |di: i64, dj: i64| self.height(i64::from(i) + di, i64::from(j) + dj).is_none();
                let edges = [
                    (empty(0, -1), (i, j), Heading::East),
                    (empty(1, 0), (i + 1, j), Heading::North),
                    (empty(0, 1), (i + 1, j + 1), Heading::West),
                    (empty(-1, 0), (i, j + 1), Heading::South),
                ];
                for (_, from, heading) in edges.into_iter().filter(|(open, ..)| *open) {
                    if let Some(bits) = leaving.get_mut(at(from)) {
                        *bits |= heading.bit();
                    }
                }
            }
        }
        let mut outlines = Vec::new();
        for j in 0..=self.ny {
            for i in 0..=self.nx {
                for heading in Heading::ALL {
                    let marked = |bits: &u8| bits & heading.bit() != 0;
                    if leaving.get(at((i, j))).is_some_and(marked) {
                        outlines.push(self.outline_from(&mut leaving, (i, j), heading)?);
                    }
                }
            }
        }
        Ok(nest_unchecked(outlines))
    }

    /// The outline that leaves lattice point `start` towards `first`,
    /// its edges unmarked in `leaving` as they are walked.
    ///
    /// Where two outlines meet at a point (cells touching at a corner)
    /// the walk turns left, which keeps it round the cell it is on: an
    /// edge arriving there has exactly one such edge to go on by, so the
    /// outlines are the same whichever is walked first.
    fn outline_from(
        &self,
        leaving: &mut [u8],
        start: (u32, u32),
        first: Heading,
    ) -> Result<Contour, GeometryError> {
        let open = GeometryError::Internal {
            what: "the outline of a height grid's cells does not close",
        };
        let across = self.nx as usize + 1;
        let at = |(i, j): (u32, u32)| j as usize * across + i as usize;
        let mut corners = Vec::new();
        let (mut from, mut heading) = (start, first);
        loop {
            // Each turn of the loop unmarks an edge, so it ends.
            match leaving.get_mut(at(from)) {
                Some(bits) if *bits & heading.bit() != 0 => *bits &= !heading.bit(),
                _ => return Err(open),
            }
            let to = heading.step(from).ok_or_else(|| open.clone())?;
            // The first edge is unmarked by now, and still the one that
            // closes the outline.
            let closing = if to == start { first.bit() } else { 0 };
            let marked = leaving.get(at(to)).copied().unwrap_or(0) | closing;
            let next = [heading.left(), heading, heading.right()]
                .into_iter()
                .find(|h| marked & h.bit() != 0)
                .ok_or_else(|| open.clone())?;
            if next != heading {
                corners.push(Vertex::line(
                    self.origin.x + f64::from(to.0) * self.cell_mm,
                    self.origin.y + f64::from(to.1) * self.cell_mm,
                ));
            }
            if to == start && next == first {
                break;
            }
            (from, heading) = (to, next);
        }
        Contour::oriented(Polyline::new(corners, true))
    }

    /// Outlines of where the surface is at or above `z_mm`, by marching
    /// squares: every loop, outer outlines and the outlines of holes
    /// alike, each counter-clockwise as a [`Contour`] is;
    /// [`nest`](crate::nest) makes regions of them.
    ///
    /// The squares are the cells and the samples their corners, a corner
    /// being as high as the highest cell at it. So the outlines contain
    /// every cell whose height is at or above `z_mm`, and with it every
    /// point where the model is: the outline is never inside the model.
    /// They pass beyond those cells by less than one cell, where the
    /// corner heights say the level is crossed; a gap between two parts
    /// of the surface closes when it is under two cells wide.
    ///
    /// A cell with no surface is below every level, and so is everything
    /// off the grid. An outline next to either runs along the edge of the
    /// cells that have a surface, cutting no corner off them; a corner
    /// with no cell that has a surface draws nothing towards itself. A
    /// cell below the level whose opposite corners alone are above it
    /// keeps them apart. A loop may touch itself at a corner, as
    /// [`HeightGrid::mask`]'s may, and one that encloses no area (a hole
    /// closed to a point) is left out.
    ///
    /// Fails with [`GeometryError::Internal`] alone.
    pub fn contours(&self, z_mm: f64) -> Result<Vec<Contour>, GeometryError> {
        let lattice = Lattice::of(self, z_mm);
        // Each piece of outline crosses one square, from the side where
        // it comes in to the side where it goes out; the side it goes
        // out by is where the next square's piece comes in. The lookup is
        // read by key alone, and the loops are started in the order
        // their pieces were found.
        let mut next: HashMap<Side, Side> = HashMap::new();
        let mut starts = Vec::new();
        for j in -1..=i64::from(self.ny) {
            for i in -1..=i64::from(self.nx) {
                lattice.cross_square(i, j, |from, to| {
                    next.insert(from, to);
                    starts.push(from);
                });
            }
        }
        let mut walked: HashSet<Side> = HashSet::new();
        let mut loops = Vec::new();
        for start in starts {
            if walked.contains(&start) {
                continue;
            }
            let mut points = Vec::new();
            let mut side = start;
            loop {
                if !walked.insert(side) {
                    return Err(GeometryError::Internal {
                        what: "a contour of a height grid runs into another",
                    });
                }
                points.push(lattice.crossing(side)?);
                side = *next.get(&side).ok_or(GeometryError::Internal {
                    what: "a contour of a height grid does not close",
                })?;
                if side == start {
                    break;
                }
            }
            loops.extend(outline(&points)?);
        }
        Ok(loops)
    }
}

/// A whole, positive number of cells held in a float, as a count.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is a whole number between 0 and MAX_GRID_CELLS"
)]
fn whole(cells: f64) -> u32 {
    cells as u32
}

/// The cell, of `count` in a row, that a place `cells` along the row is
/// in; `None` off either end.
fn cell_index(cells: f64, count: u32) -> Option<u32> {
    let index = cells.floor();
    (index >= 0.0 && index < f64::from(count)).then(|| whole(index))
}

/// The first and last cells, of `count` in a row, that a span from
/// `from_cells` to `to_cells` along the row reaches more than
/// [`OVERLAP_MIN_CELLS`] into; `None` when it reaches into none. A span
/// of no length inside a cell is in that cell.
fn cell_range(from_cells: f64, to_cells: f64, count: u32) -> Option<(u32, u32)> {
    let first = (from_cells + OVERLAP_MIN_CELLS).floor().max(0.0);
    let last = ((to_cells - OVERLAP_MIN_CELLS).ceil() - 1.0).min(f64::from(count) - 1.0);
    (first <= last).then(|| (whole(first), whole(last)))
}

/// True when a span from `from_cells` to `to_cells` along a row of
/// `count` cells reaches into no cell off either end of the row, by
/// [`cell_range`]'s own measure: what [`cell_range`] holds to the row
/// was on it already.
fn on_grid((from_cells, to_cells): (f64, f64), count: u32) -> bool {
    (from_cells + OVERLAP_MIN_CELLS).floor() >= 0.0
        && (to_cells - OVERLAP_MIN_CELLS).ceil() - 1.0 <= f64::from(count) - 1.0
}

/// Which side of a line a clip keeps.
#[derive(Clone, Copy)]
enum Keep {
    AtOrAbove,
    AtOrBelow,
}

/// `polygon` cut by the line Y = `y_mm`, the side `keep` names kept, into
/// `out` (Sutherland–Hodgman). A flat polygon stays flat: a new corner is
/// on the edge it cuts.
fn clip_y(polygon: &[Point3], out: &mut Vec<Point3>, y_mm: f64, keep: Keep) {
    out.clear();
    let kept = |p: Point3| match keep {
        Keep::AtOrAbove => p.y >= y_mm,
        Keep::AtOrBelow => p.y <= y_mm,
    };
    let Some(mut before) = polygon.last().copied() else {
        return;
    };
    for &p in polygon {
        if kept(before) != kept(p) {
            // The two are on opposite sides, so their Y differs.
            let t = (y_mm - before.y) / (p.y - before.y);
            out.push(Point3::new(
                between(before.x, p.x, t),
                y_mm,
                between(before.z, p.z, t),
            ));
        }
        if kept(p) {
            out.push(p);
        }
        before = p;
    }
}

/// The value `t` of the way from `a` to `b`, and never outside them: a
/// height found on an edge is not above the edge's higher end.
fn between(a: f64, b: f64, t: f64) -> f64 {
    (a + (b - a) * t).clamp(a.min(b), a.max(b))
}

/// The highest `polygon` reaches where X is from `from_mm` to `to_mm`,
/// millimetres: the highest of its edges there, since a flat polygon cut
/// by two lines is highest at a corner, and every such corner is on an
/// edge. `None` when no edge is there.
fn highest_between(polygon: &[Point3], from_mm: f64, to_mm: f64) -> Option<f64> {
    let mut before = *polygon.last()?;
    let mut highest: Option<f64> = None;
    for &p in polygon {
        let (near, far) = if before.x <= p.x {
            (before, p)
        } else {
            (p, before)
        };
        if far.x >= from_mm && near.x <= to_mm {
            let run_mm = far.x - near.x;
            let z_mm = if run_mm > 0.0 {
                let at = |x_mm: f64| between(near.z, far.z, (x_mm - near.x) / run_mm);
                at(near.x.max(from_mm)).max(at(far.x.min(to_mm)))
            } else {
                near.z.max(far.z)
            };
            highest = Some(highest.map_or(z_mm, |h| h.max(z_mm)));
        }
        before = p;
    }
    highest
}

/// A way along the cell edges, for [`HeightGrid::mask`]'s walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Heading {
    East,
    North,
    West,
    South,
}

impl Heading {
    const ALL: [Heading; 4] = [Self::East, Self::North, Self::West, Self::South];

    /// This heading's mark among a lattice point's edges.
    const fn bit(self) -> u8 {
        match self {
            Self::East => 1,
            Self::North => 2,
            Self::West => 4,
            Self::South => 8,
        }
    }

    /// A quarter turn counter-clockwise.
    const fn left(self) -> Self {
        match self {
            Self::East => Self::North,
            Self::North => Self::West,
            Self::West => Self::South,
            Self::South => Self::East,
        }
    }

    /// A quarter turn clockwise.
    const fn right(self) -> Self {
        match self {
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
            Self::North => Self::East,
        }
    }

    /// The lattice point one cell this way from `from`; `None` past the
    /// lattice's low edges.
    fn step(self, (i, j): (u32, u32)) -> Option<(u32, u32)> {
        Some(match self {
            Self::East => (i.checked_add(1)?, j),
            Self::North => (i, j.checked_add(1)?),
            Self::West => (i.checked_sub(1)?, j),
            Self::South => (i, j.checked_sub(1)?),
        })
    }
}

/// A side of a marching square: the cell edge from lattice point
/// (`i`, `j`) to the next along X or up Y. Points are counted from the
/// grid's lowest corner, and from −1 to one past the last, so that the
/// squares round the grid have sides too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    Along { i: i64, j: i64 },
    Up { i: i64, j: i64 },
}

/// A grid's cell corners with their heights, and a level to cut them at
/// ([`HeightGrid::contours`]).
struct Lattice<'a> {
    grid: &'a HeightGrid,
    /// Row-major over the lattice points, `nx + 1` to a row: the highest
    /// cell at each point, NaN where no cell at it has a surface.
    corner_mm: Vec<f64>,
    level_mm: f64,
}

impl<'a> Lattice<'a> {
    fn of(grid: &'a HeightGrid, level_mm: f64) -> Self {
        let across = grid.nx as usize + 1;
        let mut corner_mm = vec![f64::NAN; across * (grid.ny as usize + 1)];
        for j in 0..grid.ny {
            for i in 0..grid.nx {
                let Some(z_mm) = grid.z_mm(i, j) else {
                    continue;
                };
                for (ci, cj) in [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)] {
                    if let Some(slot) = corner_mm.get_mut(cj as usize * across + ci as usize)
                        && (slot.is_nan() || z_mm > *slot)
                    {
                        *slot = z_mm;
                    }
                }
            }
        }
        Self {
            grid,
            corner_mm,
            level_mm,
        }
    }

    /// The height of lattice point (`i`, `j`); `None` where no cell at it
    /// has a surface, and off the lattice.
    fn height_mm(&self, (i, j): (i64, i64)) -> Option<f64> {
        let (i, j) = (u32::try_from(i).ok()?, u32::try_from(j).ok()?);
        if i > self.grid.nx || j > self.grid.ny {
            return None;
        }
        let across = self.grid.nx as usize + 1;
        let z_mm = *self.corner_mm.get(j as usize * across + i as usize)?;
        (!z_mm.is_nan()).then_some(z_mm)
    }

    /// True when the point is at or above the level.
    fn above(&self, point: (i64, i64)) -> bool {
        self.height_mm(point).is_some_and(|z| z >= self.level_mm)
    }

    /// Gives `link` each piece of outline in the square whose lowest
    /// corner is lattice point (`i`, `j`): the side it comes in by and
    /// the side it goes out by, with what is above the level on its
    /// left.
    ///
    /// Round the square counter-clockwise, a piece starts on the side
    /// that runs from a corner above the level to one below, and ends on
    /// the side that runs from one below to one above. With two of each
    /// (opposite corners above), each piece ends on the side before the
    /// one it starts on, round the one corner: the two corners are kept
    /// apart, because all four corners of a cell that reaches the level
    /// are above it, so this cell does not.
    fn cross_square(&self, i: i64, j: i64, mut link: impl FnMut(Side, Side)) {
        let [a, b, c, d] =
            [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)].map(|point| self.above(point));
        if a == b && b == c && c == d {
            return;
        }
        let sides = [
            Side::Along { i, j },
            Side::Up { i: i + 1, j },
            Side::Along { i, j: j + 1 },
            Side::Up { i, j },
        ];
        let [bottom, right, top, left] = sides;
        let starts = [a && !b, b && !c, c && !d, d && !a];
        let ends = [!a && b, !b && c, !c && d, !d && a];
        if starts.iter().filter(|start| **start).count() == 2 {
            let before = [left, bottom, right, top];
            for ((_, from), to) in starts.into_iter().zip(sides).zip(before).filter(|x| x.0.0) {
                link(from, to);
            }
            return;
        }
        let pick = |on: [bool; 4]| on.into_iter().zip(sides).find(|(on, _)| *on).map(|x| x.1);
        if let (Some(from), Some(to)) = (pick(starts), pick(ends)) {
            link(from, to);
        }
    }

    /// Where the outline crosses `side`, millimetres: between its two
    /// points in proportion to their heights, and at the point above the
    /// level when the other has no height.
    fn crossing(&self, side: Side) -> Result<Point, GeometryError> {
        let (p, q) = match side {
            Side::Along { i, j } => ((i, j), (i + 1, j)),
            Side::Up { i, j } => ((i, j), (i, j + 1)),
        };
        let (high, low) = if self.above(p) { (p, q) } else { (q, p) };
        let high_mm = self.height_mm(high).ok_or(GeometryError::Internal {
            what: "a contour of a height grid crosses a side with no end above the level",
        })?;
        let t = self.height_mm(low).map_or(0.0, |low_mm| {
            ((high_mm - self.level_mm) / (high_mm - low_mm)).clamp(0.0, 1.0)
        });
        let along = |high: i64, low: i64| high as f64 + (low - high) as f64 * t;
        Ok(Point::new(
            self.grid.origin.x + along(high.0, low.0) * self.grid.cell_mm,
            self.grid.origin.y + along(high.1, low.1) * self.grid.cell_mm,
        ))
    }
}

/// The closed outline through `points`, with points that repeat and the
/// middles of straight runs dropped; `None` when it encloses no area.
fn outline(points: &[Point]) -> Result<Option<Contour>, GeometryError> {
    let mut apart: Vec<Point> = Vec::with_capacity(points.len());
    for &p in points {
        if apart.last().is_none_or(|last| last.distance_to(p) > EPS_MM) {
            apart.push(p);
        }
    }
    while let [first, .., last] = apart.as_slice()
        && first.distance_to(*last) <= EPS_MM
    {
        apart.pop();
    }
    let count = apart.len();
    let corners: Vec<Vertex> = (0..count)
        .filter_map(|k| {
            let before = apart.get((k + count - 1) % count)?;
            let (here, after) = (apart.get(k)?, apart.get((k + 1) % count)?);
            let (u, v) = (*here - *before, *after - *here);
            let straight =
                u.cross(v).abs() <= STRAIGHT_MAX_SINE * u.length() * v.length() && u.dot(v) > 0.0;
            (!straight).then(|| Vertex::line(here.x, here.y))
        })
        .collect();
    match Contour::oriented(Polyline::new(corners, true)) {
        Ok(contour) => Ok(Some(contour)),
        Err(GeometryError::Degenerate(_)) => Ok(None),
        Err(other) => Err(other),
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "test code reports failure by panicking"
    )]

    use super::*;
    use crate::assert_approx_eq;
    use crate::mesh::shapes::{self, ExactShape};
    use crate::point::Point3;
    use crate::region::area_mm2;
    use proptest::prelude::*;
    use proptest::test_runner::RngSeed;
    use std::f64::consts::{PI, TAU};

    /// A grid of `shape` in cells of `cell_mm` over its box grown by a
    /// cell and a half, the lowest corner moved back by `shift` of a
    /// cell on each axis so that the model's edges fall anywhere in a
    /// cell.
    fn grid_of(shape: &ExactShape, cell_mm: f64, shift: (f64, f64)) -> HeightGrid {
        let plan = shape.mesh().bounds().plan();
        let margin_mm = 1.5 * cell_mm;
        let area = Rect {
            min: Point::new(
                plan.min.x - margin_mm - shift.0 * cell_mm,
                plan.min.y - margin_mm - shift.1 * cell_mm,
            ),
            max: Point::new(plan.max.x + margin_mm, plan.max.y + margin_mm),
        };
        HeightGrid::of_mesh(shape.mesh(), area, cell_mm).unwrap()
    }

    /// The point `at` of the way across the grid on each axis.
    fn point_in(grid: &HeightGrid, at: (f64, f64)) -> Point {
        Point::new(
            grid.origin().x + at.0 * f64::from(grid.nx()) * grid.cell_mm(),
            grid.origin().y + at.1 * f64::from(grid.ny()) * grid.cell_mm(),
        )
    }

    /// The highest of `shape`'s closed form over a lattice of points on
    /// `rect` grown by an eighth of a cell: a stand-in for the highest
    /// the shape reaches over the cell, fine enough that any part of the
    /// shape that enters the cell holds a point of the lattice.
    fn highest_near(shape: &ExactShape, rect: Rect, cell_mm: f64) -> Option<f64> {
        const STEPS: u32 = 16;
        let grow_mm = cell_mm / 8.0;
        let step_mm = (cell_mm + 2.0 * grow_mm) / f64::from(STEPS);
        (0..=STEPS)
            .flat_map(|a| (0..=STEPS).map(move |b| (a, b)))
            .filter_map(|(a, b)| {
                shape.top_mm(Point::new(
                    rect.min.x - grow_mm + f64::from(a) * step_mm,
                    rect.min.y - grow_mm + f64::from(b) * step_mm,
                ))
            })
            .reduce(f64::max)
    }

    fn unit() -> impl Strategy<Value = (f64, f64)> {
        (0.0..1.0f64, 0.0..1.0f64)
    }

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 48,
            rng_seed: RngSeed::Fixed(0x0701_0701),
            failure_persistence: None,
            ..ProptestConfig::default()
        })]

        /// The design's rule ("Sampling: the height grid"): a grid is
        /// never below the model. For each exact shape, at any cell size
        /// and any placing of the cells, the cell a point is over is at
        /// least as high as the shape's closed form at the point.
        #[test]
        fn a_grid_is_never_below_the_shape(
            which in 0..6usize,
            cell_mm in 0.25..2.5f64,
            shift in unit(),
            points in proptest::collection::vec(unit(), 64),
        ) {
            let shape = &shapes::all()[which];
            let grid = grid_of(shape, cell_mm, shift);
            for at in points {
                let p = point_in(&grid, at);
                let Some(top_mm) = shape.top_mm(p) else { continue };
                let (i, j) = grid.cell_at(p).unwrap();
                let z_mm = grid.z_mm(i, j);
                prop_assert!(
                    z_mm.is_some_and(|z| z >= top_mm - 1e-9),
                    "{}: cell ({i}, {j}) holds {z_mm:?} under ({}, {}), where the shape is at {top_mm}",
                    shape.name(), p.x, p.y
                );
            }
        }

        /// The other half of the rule: a cell is above the model by no
        /// more than the model rises across a cell. Every cell that has
        /// a height has the shape in or at it, and holds no more than
        /// the shape's highest there plus its steepest slope times a
        /// cell; for the flat-topped shapes that is the flat's height
        /// and nothing more.
        #[test]
        fn a_grid_is_within_a_cells_rise_of_the_shape(
            which in 0..6usize,
            cell_mm in 0.25..2.5f64,
            shift in unit(),
            cells in proptest::collection::vec(unit(), 24),
        ) {
            let shape = &shapes::all()[which];
            let grid = grid_of(shape, cell_mm, shift);
            let rise_mm = shape.steepest_slope() * cell_mm;
            for at in cells {
                let (i, j) = grid.cell_at(point_in(&grid, at)).unwrap();
                let Some(z_mm) = grid.z_mm(i, j) else { continue };
                let near_mm = highest_near(shape, grid.cell_rect(i, j), cell_mm);
                prop_assert!(
                    near_mm.is_some_and(|near| z_mm <= near + rise_mm + 1e-9),
                    "{}: cell ({i}, {j}) holds {z_mm}, and the shape reaches {near_mm:?} there",
                    shape.name()
                );
            }
        }
    }

    /// Upstream samples a triangle at cell centres and so misses one
    /// that covers none (the survey's C). Here the cell it lies in holds
    /// its highest corner.
    #[test]
    fn a_triangle_smaller_than_a_cell_is_not_missed() {
        let mesh = TriMesh::new(
            vec![
                Point3::new(0.1, 0.1, 1.0),
                Point3::new(0.2, 0.1, 3.0),
                Point3::new(0.1, 0.2, 2.0),
            ],
            vec![[0, 1, 2]],
        )
        .unwrap();
        let area = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(2.0, 2.0),
        };
        let grid = HeightGrid::of_mesh(&mesh, area, 1.0).unwrap();
        assert_eq!((grid.nx(), grid.ny()), (2, 2));
        assert_approx_eq!(grid.z_mm(0, 0).unwrap(), 3.0, 1e-12);
        assert_eq!(grid.z_mm(1, 0), None);
        assert_eq!(grid.z_mm(0, 1), None);
        assert_eq!(grid.z_mm(1, 1), None);
    }

    /// A cell holds the highest the triangle reaches over the cell, not
    /// the triangle's highest corner: a ramp across four cells gives
    /// each cell the ramp's height at its high edge.
    #[test]
    fn a_cell_holds_the_highest_over_itself_alone() {
        let ramp = shapes::wedge(4.0, 1.0, 8.0);
        let area = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(4.0, 1.0),
        };
        let grid = HeightGrid::of_mesh(ramp.mesh(), area, 1.0).unwrap();
        assert_eq!((grid.nx(), grid.ny()), (4, 1));
        for i in 0..4 {
            assert_approx_eq!(grid.z_mm(i, 0).unwrap(), 2.0 * f64::from(i + 1), 1e-12);
        }
    }

    /// A triangle that hangs off the grid gives a cell only what it has
    /// over that cell. A ramp 4 mm long rising 8 mm, read on a grid of
    /// one cell over its low first millimetre, is 2 mm high there, not
    /// its own top: the cells a triangle reaches were counted after they
    /// were held to the grid, so a triangle whose part on the grid was
    /// one cell gave that cell its highest corner, wherever that was.
    /// (Found on the relief quick start, 2026-12-06: a finish's fine
    /// tile held 4.13 mm in its corner cell, over a surface 3.67 mm
    /// high, from a triangle that crossed the corner.) A grid over the
    /// whole ramp agrees with it cell for cell.
    #[test]
    fn a_triangle_hanging_off_the_grid_raises_only_what_it_is_over() {
        let ramp = shapes::wedge(4.0, 1.0, 8.0);
        let whole = HeightGrid::of_mesh(
            ramp.mesh(),
            Rect {
                min: Point::new(0.0, 0.0),
                max: Point::new(4.0, 1.0),
            },
            1.0,
        )
        .unwrap();
        for i in 0..4 {
            let area = Rect {
                min: Point::new(f64::from(i), 0.0),
                max: Point::new(f64::from(i + 1), 1.0),
            };
            let one = HeightGrid::of_mesh(ramp.mesh(), area, 1.0).unwrap();
            assert_eq!((one.nx(), one.ny()), (1, 1));
            assert_approx_eq!(one.z_mm(0, 0).unwrap(), whole.z_mm(i, 0).unwrap(), 1e-12);
        }
        // And a corner cell of a grid the mesh passes diagonally.
        let corner = HeightGrid::of_mesh(
            ramp.mesh(),
            Rect {
                min: Point::new(0.0, 0.0),
                max: Point::new(0.5, 0.5),
            },
            0.5,
        )
        .unwrap();
        assert_approx_eq!(corner.z_mm(0, 0).unwrap(), 1.0, 1e-12);
    }

    /// Where no triangle is there is no height, on the grid and off it;
    /// and a wall standing exactly on a line between cells does not make
    /// the cell beyond it as high.
    #[test]
    fn cells_off_the_model_have_no_height() {
        let cone = shapes::cone(15.0, 20.0, 48);
        let cell_mm = 0.5;
        let grid = grid_of(&cone, cell_mm, (0.3, 0.7));
        assert_eq!(grid.z_mm(0, 0), None);
        assert_eq!(grid.z_mm(grid.nx() - 1, grid.ny() - 1), None);
        assert_eq!(grid.z_mm(grid.nx(), 0), None, "off the grid");
        assert_eq!(grid.z_mm(0, grid.ny()), None, "off the grid");
        assert_eq!(grid.cell_at(Point::new(1000.0, 0.0)), None);
        let (mut with, mut without) = (0, 0);
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                let rect = grid.cell_rect(i, j);
                // The cell's nearest point to the cone's axis.
                let near = Point::new(
                    0f64.clamp(rect.min.x, rect.max.x),
                    0f64.clamp(rect.min.y, rect.max.y),
                );
                let centre = Point::new(
                    f64::midpoint(rect.min.x, rect.max.x),
                    f64::midpoint(rect.min.y, rect.max.y),
                );
                if near.x.hypot(near.y) > 15.0 {
                    assert_eq!(grid.z_mm(i, j), None, "cell ({i}, {j}) is off the cone");
                    without += 1;
                }
                if cone.top_mm(centre).is_some() {
                    assert!(grid.z_mm(i, j).is_some(), "cell ({i}, {j}) is on the cone");
                    with += 1;
                }
            }
        }
        assert!(with > 2000 && without > 500, "{with} on, {without} off");

        // A cube from 0 to 20 on a grid whose lines fall on its walls.
        let cube = shapes::cube(20.0);
        let area = Rect {
            min: Point::new(-2.0, -2.0),
            max: Point::new(22.0, 22.0),
        };
        let grid = HeightGrid::of_mesh(cube.mesh(), area, 0.5).unwrap();
        assert_eq!((grid.nx(), grid.ny()), (48, 48));
        assert_eq!(grid.z_mm(3, 10), None, "the cell before the wall at X = 0");
        assert_approx_eq!(grid.z_mm(4, 10).unwrap(), 20.0, 1e-12);
        assert_approx_eq!(grid.z_mm(43, 10).unwrap(), 20.0, 1e-12);
        assert_eq!(grid.z_mm(44, 10), None, "the cell past the wall at X = 20");
        assert_eq!(grid.z_mm(10, 3), None);
        assert_eq!(grid.z_mm(10, 44), None);
        let cells = (0..48)
            .flat_map(|j| (0..48).map(move |i| (i, j)))
            .filter(|&(i, j)| grid.z_mm(i, j).is_some())
            .count();
        assert_eq!(cells, 40 * 40);
    }

    /// Three cells in a row, 2 mm each, holding 1, 3 and nothing: at a
    /// cell's centre the height is the cell's, between two centres their
    /// blend, and beside a cell with no surface the height of the one
    /// that has (upstream's `queryHeightMapTopZ`).
    #[test]
    fn top_at_blends_between_cells() {
        let area = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(6.0, 2.0),
        };
        let grid = HeightGrid::from_fn(area, 2.0, |rect| {
            if rect.min.x < 1.0 {
                Some(1.0)
            } else if rect.min.x < 3.0 {
                Some(3.0)
            } else {
                None
            }
        })
        .unwrap();
        assert_eq!((grid.nx(), grid.ny()), (3, 1));
        assert_eq!(grid.z_mm(0, 0), Some(1.0));
        assert_eq!(grid.z_mm(2, 0), None);
        assert_approx_eq!(grid.top_at(Point::new(1.0, 1.0)).unwrap(), 1.0, 1e-12);
        assert_approx_eq!(grid.top_at(Point::new(2.0, 1.0)).unwrap(), 2.0, 1e-12);
        assert_approx_eq!(grid.top_at(Point::new(1.5, 0.2)).unwrap(), 1.5, 1e-12);
        assert_approx_eq!(grid.top_at(Point::new(3.0, 1.0)).unwrap(), 3.0, 1e-12);
        assert_approx_eq!(grid.top_at(Point::new(4.5, 1.0)).unwrap(), 3.0, 1e-12);
        assert_approx_eq!(grid.top_at(Point::new(0.2, 1.7)).unwrap(), 1.0, 1e-12);
        assert_eq!(grid.top_at(Point::new(5.0, 1.0)), None);
        assert_eq!(grid.top_at(Point::new(50.0, 1.0)), None);
    }

    #[test]
    fn a_grid_refuses_a_cell_or_an_area_it_cannot_lay_out() {
        let area = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(10.0, 10.0),
        };
        let flat = |_: Rect| Some(1.0);
        for cell_mm in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(
                matches!(
                    HeightGrid::from_fn(area, cell_mm, flat),
                    Err(GeometryError::GridCell { .. })
                ),
                "{cell_mm}"
            );
        }
        let inside_out = Rect {
            min: area.max,
            max: area.min,
        };
        assert_eq!(
            HeightGrid::from_fn(inside_out, 1.0, flat).err(),
            Some(GeometryError::GridArea)
        );
        let endless = Rect {
            min: area.min,
            max: Point::new(f64::INFINITY, 10.0),
        };
        assert_eq!(
            HeightGrid::from_fn(endless, 1.0, flat).err(),
            Some(GeometryError::GridArea)
        );
        assert!(matches!(
            HeightGrid::from_fn(area, 0.001, flat),
            Err(GeometryError::GridTooLarge {
                limit: MAX_GRID_CELLS,
                ..
            })
        ));
        assert_eq!(
            HeightGrid::from_fn(area, 5.0, |rect| (rect.min.x > 1.0).then_some(f64::NAN)).err(),
            Some(GeometryError::GridHeightNotFinite { i: 1, j: 0 })
        );
        // An area with no width is one column: a mesh can be a wall.
        let line = Rect {
            min: area.min,
            max: Point::new(0.0, 10.0),
        };
        let grid = HeightGrid::from_fn(line, 4.0, flat).unwrap();
        assert_eq!((grid.nx(), grid.ny()), (1, 3));
    }

    /// The sections of a cone are its circles: at each level one loop,
    /// which contains the cone's own section there (a 48-gon, whose
    /// sides are nearer the axis than its corners) and passes it by
    /// under two cells. Above the point there is nothing; below the base
    /// there is the base.
    #[test]
    fn contours_of_a_cone_are_its_circles() {
        let cone = shapes::cone(15.0, 20.0, 48);
        let cell_mm = 0.25;
        let grid = grid_of(&cone, cell_mm, (0.4, 0.1));
        for level_mm in [2.0, 10.0, 16.0] {
            let loops = grid.contours(level_mm).unwrap();
            assert_eq!(loops.len(), 1, "at {level_mm}");
            let radius_mm = 15.0 * (1.0 - level_mm / 20.0);
            let inner_mm = radius_mm * (PI / 48.0).cos();
            for v in loops[0].polyline().vertices() {
                let from_axis_mm = v.x.hypot(v.y);
                assert!(
                    from_axis_mm >= inner_mm - 1e-9 && from_axis_mm <= radius_mm + 2.0 * cell_mm,
                    "at {level_mm} a vertex is {from_axis_mm} from the axis, the circle {radius_mm}"
                );
            }
            let section_mm2 = 0.5 * 48.0 * radius_mm * radius_mm * (TAU / 48.0).sin();
            assert!(loops[0].signed_area_mm2() >= section_mm2);
        }
        assert!(grid.contours(20.5).unwrap().is_empty());
        let base = grid.contours(-1.0).unwrap();
        assert_eq!(base.len(), 1);
        let mask_mm2 = area_mm2(&grid.mask().unwrap());
        assert!(base[0].signed_area_mm2() >= mask_mm2 - 1e-9);
        assert!(base[0].signed_area_mm2() <= mask_mm2 * 1.05);
    }

    /// "At or above": a flat exactly at the level is inside its outline,
    /// whole. A cube's top at its own height is the cube's square, and a
    /// hair above it nothing; a mesa's terraces at their own heights are
    /// their own discs, never less.
    #[test]
    fn a_flat_at_the_level_is_inside_its_contour() {
        let cube = shapes::cube(20.0);
        let area = Rect {
            min: Point::new(-2.0, -2.0),
            max: Point::new(22.0, 22.0),
        };
        let grid = HeightGrid::of_mesh(cube.mesh(), area, 0.5).unwrap();
        let top = grid.contours(20.0).unwrap();
        assert_eq!(top.len(), 1);
        assert_approx_eq!(top[0].signed_area_mm2(), 400.0, 1e-9);
        assert_eq!(
            top[0].polyline().vertices().len(),
            4,
            "collinear points are merged"
        );
        assert!(grid.contours(20.0 + 1e-9).unwrap().is_empty());

        let mesa = shapes::stepped_mesa(&[(20.0, 4.0), (13.0, 9.0), (6.0, 15.0)], 32);
        let grid = grid_of(&mesa, 0.5, (0.2, 0.6));
        for (radius_mm, flat_mm) in [(20.0, 4.0), (13.0, 9.0), (6.0, 15.0)] {
            let loops = grid.contours(flat_mm).unwrap();
            assert_eq!(loops.len(), 1, "at {flat_mm}");
            let disc_mm2 = 0.5 * 32.0 * radius_mm * radius_mm * (TAU / 32.0).sin();
            let area_mm2 = loops[0].signed_area_mm2();
            assert!(
                area_mm2 >= disc_mm2,
                "at {flat_mm}: {area_mm2} < {disc_mm2}"
            );
            let grown_mm2 = PI * (radius_mm + 1.5) * (radius_mm + 1.5);
            assert!(
                area_mm2 <= grown_mm2,
                "at {flat_mm}: {area_mm2} > {grown_mm2}"
            );
        }
    }

    /// A ring of cells with one cell standing in its hole, every height
    /// 5: at a level they reach, the ring's outline, the hole's and the
    /// island's; nested, a region with a hole and a region inside it.
    /// Cells with no surface are below every level.
    #[test]
    fn contours_keep_holes_and_islands() {
        let grid = ring_and_island();
        let loops = grid.contours(5.0).unwrap();
        assert_eq!(loops.len(), 3);
        let (regions, warnings) = crate::nest(loops).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(regions.len(), 2);
        let ring = regions.iter().find(|r| r.depth() == 0).unwrap();
        assert_eq!(ring.holes().len(), 1);
        // 56 cells of the ring and the island's one, and no corner cut
        // off any of them: the outline is at least their area.
        assert!(area_mm2(&regions) >= 57.0 - 1e-9);
        assert!(area_mm2(&regions) <= 57.0 + 4.0);
        assert!(grid.contours(5.1).unwrap().is_empty());
    }

    /// Eleven cells by eleven of 1 mm, by how many cells in from the
    /// edge each is: the outermost has no surface, the next two are a
    /// ring at 5 (56 cells), the two inside them have none (a hole of 25
    /// cells with the centre), and the centre cell is at 5.
    fn ring_and_island() -> HeightGrid {
        let area = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(11.0, 11.0),
        };
        HeightGrid::from_fn(area, 1.0, |rect| {
            let from_edge = |v: f64| v.min(10.0 - v);
            let depth = from_edge(rect.min.x).min(from_edge(rect.min.y));
            let on_ring = (0.5..2.5).contains(&depth);
            let centre = depth > 4.5;
            (on_ring || centre).then_some(5.0)
        })
        .unwrap()
    }

    /// The outline of a cone's grid is its base: one region with no
    /// hole, containing every corner of the base, and larger than the
    /// base by no more than a ring a cell and a half wide.
    #[test]
    fn the_mask_of_a_cone_is_its_base() {
        let cone = shapes::cone(15.0, 20.0, 48);
        let cell_mm = 0.25;
        let grid = grid_of(&cone, cell_mm, (0.4, 0.1));
        let mask = grid.mask().unwrap();
        assert_eq!(mask.len(), 1);
        assert!(mask[0].holes().is_empty());
        for p in cone.mesh().positions() {
            assert!(
                mask[0].contains_point(p.xy()),
                "({}, {}) is outside",
                p.x,
                p.y
            );
        }
        let base_mm2 = 0.5 * 48.0 * 15.0 * 15.0 * (TAU / 48.0).sin();
        let grown_mm2 = PI * (15.0 + 1.5 * cell_mm) * (15.0 + 1.5 * cell_mm);
        let area_mm2 = mask[0].area_mm2();
        assert!(area_mm2 >= base_mm2 && area_mm2 <= grown_mm2, "{area_mm2}");
        // Every corner of the outline is a corner of a cell.
        for v in mask[0].outer().polyline().vertices() {
            let cells = (v.x - grid.origin().x) / cell_mm;
            assert_approx_eq!(cells, cells.round(), 1e-9);
        }
    }

    /// The mask is of the cells: a ring is a region with a hole, the
    /// cell in the hole a region of its own; and two cells that meet
    /// only at a corner are two outlines.
    #[test]
    fn a_mask_keeps_holes_and_islands_and_parts_cells_at_a_corner() {
        let mask = ring_and_island().mask().unwrap();
        assert_eq!(mask.len(), 2);
        let ring = mask.iter().find(|r| r.depth() == 0).unwrap();
        let island = mask.iter().find(|r| r.depth() == 2).unwrap();
        assert_eq!(ring.holes().len(), 1);
        assert_approx_eq!(ring.area_mm2(), 56.0, 1e-9);
        assert_approx_eq!(island.area_mm2(), 1.0, 1e-9);
        assert_eq!(ring.outer().polyline().vertices().len(), 4);

        let area = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(2.0, 2.0),
        };
        let diagonal = HeightGrid::from_fn(area, 1.0, |rect| {
            ((rect.min.x < 0.5) == (rect.min.y < 0.5)).then_some(1.0)
        })
        .unwrap();
        let mask = diagonal.mask().unwrap();
        assert_eq!(mask.len(), 2);
        for region in &mask {
            assert_approx_eq!(region.area_mm2(), 1.0, 1e-9);
        }
        let none = HeightGrid::from_fn(area, 1.0, |_| None).unwrap();
        assert!(none.mask().unwrap().is_empty());
        assert!(none.contours(0.0).unwrap().is_empty());
    }
}
