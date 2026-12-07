// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/retainedMaterial.ts (FootprintIndex,
//   buildRetainedMaterialCheck)

//! Kept material: what a surface operation must leave standing beside
//! its cut, and the test that the cutter's whole body, not only its
//! centre, stays out of it (S25; `docs/specs/phase-7/design.md`, "The
//! boundary, the floor and kept material").
//!
//! Upstream's retained material is a stack of bands made from its add
//! and subtract features. DreamCarve has no such features (ADR-0003), so
//! here it is one band: columns from the stock's bottom to its top over
//! the shapes an operation is told to keep out of, and over everything
//! outside the shapes it is told to cut within. The floor under a model
//! comes from Pockets and is the surface's own
//! ([`super::Surface::floor_at`]).
//!
//! The test is upstream's, exact and not rasterised: with `d` the
//! distance in plan from the cutter's axis to the nearest kept edge, 0
//! inside a column, the cutter is clear when `d` is its radius or more,
//! or its tip is at or above `top − h(d)`, `h` its underside's height
//! ([`Tip::height_mm`]; upstream's `profileZ`, with the tapered ball
//! nose's own shape added). A move is sampled every thirty-second of
//! the radius, and a pass that fails is broken where it fails: it is
//! never lifted over what it must not cut.
//!
//! Not taken: upstream's stock to leave in the test, which is there for
//! the plates a model stands on; a column here is not the model.
//! Containment and distance do not depend on Y-up or Y-down.

use super::tip::Tip;
use dc_geometry::{Point, Point3, Polyline, Region};

/// How near to touching the cutter may come to a column's side, mm,
/// before it counts as in it. A pass laid along the edge of where the
/// cutter may go is a radius from the column by construction, give or
/// take the chords the offsets and booleans that made that edge put on
/// its arcs (within a thousandth of a millimetre); without this it
/// would break all along its length. Upstream's
/// `RETAINED_CONTACT_TOLERANCE` is four of its Clipper's units for the
/// same reason.
pub const KEPT_CONTACT_TOLERANCE_MM: f64 = 0.002;

/// How far a tip may be below what a column asks before it counts as
/// cutting it, mm: rounding, upstream's `RETAINED_Z_TOLERANCE`.
const Z_TOLERANCE_MM: f64 = 1e-6;

/// How many samples a move gets to each radius of the cutter;
/// upstream's `SAMPLES_PER_RADIUS`. A chord of that length grazing a
/// disc of the radius hides a sagitta of 1/8192 of the radius.
const SAMPLES_PER_RADIUS: f64 = 32.0;

/// A column's outline is flattened to chords this near its arcs, mm,
/// well inside [`KEPT_CONTACT_TOLERANCE_MM`].
const FLATTEN_MM: f64 = 1e-4;

/// The most cells along the longer side of an outline's index.
const INDEX_CELLS: f64 = 128.0;

/// The material an operation must leave standing beside its cut, with
/// the cutter it is tested against.
#[derive(Debug, Clone)]
pub struct Kept {
    tip: Tip,
    /// The stock top, mm: every column's top.
    top_z_mm: f64,
    /// The shapes to keep out of.
    columns: Option<Outline>,
    /// The shapes to cut within: everything outside them is kept.
    within: Option<Outline>,
}

/// A run of a pass that keeps the cutter clear.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptRun {
    /// The run's points, mm.
    pub points: Vec<Point3>,
    /// Whether the run is a closed ring: only a ring that was clear all
    /// the way round comes back closed.
    pub closed: bool,
}

impl Kept {
    /// What `tip` must stay out of: `columns` from the stock's bottom to
    /// `top_z_mm`, and, when `within` is given, everything outside it.
    /// Regions are in project space, mm; those of one list may overlap.
    #[must_use]
    pub fn new(tip: Tip, top_z_mm: f64, columns: &[Region], within: Option<&[Region]>) -> Self {
        let reach_mm = tip.radius_mm();
        Self {
            tip,
            top_z_mm,
            columns: Outline::of(columns, reach_mm),
            within: within.map(|regions| {
                // Nothing to cut within is everything kept.
                Outline::of(regions, reach_mm).unwrap_or_else(|| Outline::empty(reach_mm))
            }),
        }
    }

    /// Nothing kept: every point is clear.
    #[must_use]
    pub fn none(tip: Tip, top_z_mm: f64) -> Self {
        Self {
            tip,
            top_z_mm,
            columns: None,
            within: None,
        }
    }

    /// True when there is nothing to keep out of.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.columns.is_none() && self.within.is_none()
    }

    /// The top of the kept material, mm: the stock top.
    #[must_use]
    pub fn top_z_mm(&self) -> f64 {
        self.top_z_mm
    }

    /// The cutter this is tested against.
    #[must_use]
    pub fn tip(&self) -> &Tip {
        &self.tip
    }

    /// True when `p` is in kept material: in a column, or outside every
    /// shape to cut within.
    #[must_use]
    pub fn holds(&self, p: Point) -> bool {
        self.columns.as_ref().is_some_and(|c| c.contains(p))
            || self.within.as_ref().is_some_and(|w| !w.contains(p))
    }

    /// The distance in plan from `p` to the nearest kept material, mm: 0
    /// in it, and `None` when it is the cutter's radius or more, less
    /// [`KEPT_CONTACT_TOLERANCE_MM`], away.
    #[must_use]
    pub fn distance_mm(&self, p: Point) -> Option<f64> {
        if self.is_empty() {
            return None;
        }
        if self.holds(p) {
            return Some(0.0);
        }
        let nearest = [&self.columns, &self.within]
            .into_iter()
            .flatten()
            .filter_map(|outline| outline.edge_distance_mm(p))
            .fold(f64::INFINITY, f64::min);
        (nearest < self.tip.radius_mm() - KEPT_CONTACT_TOLERANCE_MM).then_some(nearest)
    }

    /// The lowest the tip may be at `p` and keep the cutter out of kept
    /// material, mm: `top − h(d)`; `None` where nothing is within the
    /// cutter's radius, so the tip may be anywhere (upstream's
    /// `requiredTipZ`).
    #[must_use]
    pub fn required_tip_mm(&self, p: Point) -> Option<f64> {
        let d_mm = self.distance_mm(p)?;
        // `None` only at the radius, which `distance_mm` has refused.
        let under_mm = self.tip.height_mm(d_mm)?;
        Some(self.top_z_mm - under_mm)
    }

    /// True when the cutter with its tip at `tip` has no part in kept
    /// material.
    #[must_use]
    pub fn clear_at(&self, tip: Point3) -> bool {
        self.required_tip_mm(tip.xy())
            .is_none_or(|required_mm| tip.z + Z_TOLERANCE_MM >= required_mm)
    }

    /// [`Kept::clear_at`] for a tip that was written at `tip` and may
    /// have been meant up to `plan_mm` away in plan and `up_mm` higher:
    /// true when the cutter is clear at some such place. The nearest
    /// kept edge is taken `plan_mm` farther than it measures, and a
    /// cutter's underside never falls going out, so a tip that is clear
    /// where it was meant is clear here. What `dc-gcode`'s safety pass
    /// asks of a program's points, which are rounded to its last
    /// decimal place.
    #[must_use]
    pub fn clear_within(&self, tip: Point3, plan_mm: f64, up_mm: f64) -> bool {
        let Some(d_mm) = self.distance_mm(tip.xy()) else {
            return true;
        };
        let d_mm = d_mm + plan_mm.max(0.0);
        if d_mm >= self.tip.radius_mm() - KEPT_CONTACT_TOLERANCE_MM {
            return true;
        }
        self.tip.height_mm(d_mm).is_none_or(|under_mm| {
            tip.z + up_mm.max(0.0) + Z_TOLERANCE_MM >= self.top_z_mm - under_mm
        })
    }

    /// The spacing a move is sampled at, mm: a thirty-second of the
    /// cutter's radius.
    fn spacing_mm(&self) -> f64 {
        (self.tip.radius_mm() / SAMPLES_PER_RADIUS).max(KEPT_CONTACT_TOLERANCE_MM)
    }

    /// How many steps of [`Self::spacing_mm`] a move of `length_mm` in
    /// plan is sampled in.
    fn steps(&self, length_mm: f64) -> u32 {
        let steps = (length_mm / self.spacing_mm()).ceil().max(1.0);
        // A move across the largest stock at the finest spacing is a few
        // million steps; the cast saturates for one that is not finite.
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "at least 1; saturates"
        )]
        let steps = steps as u32;
        steps.max(1)
    }

    /// True when the straight move from `from` to `to` keeps the cutter
    /// out of kept material all along: it is tested every thirty-second
    /// of the cutter's radius, its Z between its ends'.
    #[must_use]
    pub fn segment_is_clear(&self, from: Point3, to: Point3) -> bool {
        if self.is_empty() || from.z.min(to.z) + Z_TOLERANCE_MM >= self.top_z_mm {
            return true;
        }
        let steps = self.steps((to.x - from.x).hypot(to.y - from.y));
        (0..=steps).all(|step| self.clear_at(along(from, to, step, steps)))
    }

    /// `points`, a pass (`closed` for a ring), as the runs of it that
    /// keep the cutter clear. A pass that is clear comes back whole, as
    /// its only run. Otherwise each move that is not clear is sampled
    /// at a thirty-second of the radius, the samples that are not clear
    /// are dropped, and what is left comes back as open runs of two
    /// points or more; a ring that is clear across its seam has its
    /// last run joined to its first.
    ///
    /// `emitted_z`, when given, is the Z the caller will write at a
    /// point it did not have: a new point is kept only when it is clear
    /// at the lower of that and its Z along the move.
    #[must_use]
    pub fn split_polyline(
        &self,
        points: &[Point3],
        closed: bool,
        emitted_z: Option<&dyn Fn(Point) -> f64>,
    ) -> Vec<KeptRun> {
        let whole = || {
            vec![KeptRun {
                points: points.to_vec(),
                closed,
            }]
        };
        if points.len() < 2 {
            return whole();
        }
        let edges: Vec<(Point3, Point3)> = points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .take(if closed {
                points.len()
            } else {
                points.len() - 1
            })
            .map(|(&a, &b)| (a, b))
            .collect();
        let clear: Vec<bool> = edges
            .iter()
            .map(|&(a, b)| self.segment_is_clear(a, b))
            .collect();
        if clear.iter().all(|&c| c) {
            return whole();
        }
        let mut runs: Vec<Vec<Point3>> = Vec::new();
        let mut current: Vec<Point3> = Vec::new();
        // Whether the first run starts at the pass's first point.
        let mut first_run_from_start = false;
        for (index, (&(from, to), &is_clear)) in edges.iter().zip(&clear).enumerate() {
            if is_clear {
                if current.is_empty() {
                    if runs.is_empty() {
                        first_run_from_start = index == 0;
                    }
                    current.push(from);
                }
                current.push(to);
                continue;
            }
            let steps = self.steps((to.x - from.x).hypot(to.y - from.y));
            for step in 0..=steps {
                // The move before ended on this point.
                if step == 0 && !current.is_empty() {
                    continue;
                }
                let at = along(from, to, step, steps);
                let tested_z = match emitted_z {
                    Some(z_of) if step != 0 && step != steps => at.z.min(z_of(at.xy())),
                    _ => at.z,
                };
                if !self.clear_at(Point3::new(at.x, at.y, tested_z)) {
                    flush(&mut current, &mut runs);
                    continue;
                }
                if current.is_empty() && runs.is_empty() {
                    first_run_from_start = index == 0 && step == 0;
                }
                current.push(at);
            }
        }
        // A ring that is clear across its seam ends its last run on its
        // first point and starts its first run there.
        let ends_on_seam = closed && current.len() >= 2;
        flush(&mut current, &mut runs);
        if ends_on_seam && first_run_from_start && runs.len() >= 2 {
            let mut joined = runs.pop().unwrap_or_default();
            joined.extend(runs.first().into_iter().flatten().skip(1));
            if let Some(first) = runs.first_mut() {
                *first = joined;
            }
        }
        runs.into_iter()
            .map(|points| KeptRun {
                points,
                closed: false,
            })
            .collect()
    }
}

/// Ends `current` as a run when it has two points or more, and empties
/// it.
fn flush(current: &mut Vec<Point3>, runs: &mut Vec<Vec<Point3>>) {
    let run = std::mem::take(current);
    if run.len() >= 2 {
        runs.push(run);
    }
}

/// The point `step` of `steps` of the way from `from` to `to`, its ends
/// exactly themselves.
fn along(from: Point3, to: Point3, step: u32, steps: u32) -> Point3 {
    if step == 0 {
        return from;
    }
    if step >= steps {
        return to;
    }
    let t = f64::from(step) / f64::from(steps);
    Point3::new(
        from.x + (to.x - from.x) * t,
        from.y + (to.y - from.y) * t,
        from.z + (to.z - from.z) * t,
    )
}

/// The edges of some regions, for exact questions of them (upstream's
/// `FootprintIndex`): a grid of the edges for the nearest one within
/// reach, and the same edges by row for an even-odd test of
/// containment.
#[derive(Debug, Clone)]
pub(super) struct Outline {
    /// Each edge's two ends, mm.
    edges: Vec<[Point; 2]>,
    min: Point,
    cell_mm: f64,
    columns: usize,
    rows: usize,
    /// The edges that pass through each cell, row-major.
    cells: Vec<Vec<usize>>,
    /// The edges that pass through each row.
    row_edges: Vec<Vec<usize>>,
    reach_mm: f64,
}

impl Outline {
    /// The index of `regions`' outlines, united so that an even-odd
    /// test is right where two overlap, for questions within `reach_mm`.
    /// `None` when they enclose nothing.
    pub(super) fn of(regions: &[Region], reach_mm: f64) -> Option<Self> {
        let united = dc_geometry::union(regions, &[], FLATTEN_MM);
        let mut edges = Vec::new();
        for contour in united
            .iter()
            .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        {
            let flat = contour.polyline().with_arcs_flattened(FLATTEN_MM);
            let vertices = flat.vertices();
            edges.extend(
                vertices
                    .iter()
                    .zip(vertices.iter().cycle().skip(1))
                    .map(|(a, b)| [a.point(), b.point()]),
            );
        }
        if edges.is_empty() {
            return None;
        }
        Some(Self::of_edges(edges, reach_mm))
    }

    /// The index of `paths` as they are, open or closed, for questions
    /// within `reach_mm`: nothing is united, so [`Outline::contains`]
    /// is an even-odd test of the closed ones (an outline inside
    /// another is its hole) and means nothing for an open one. `None`
    /// for no edge.
    pub(super) fn of_paths(paths: &[Polyline], reach_mm: f64) -> Option<Self> {
        let mut edges = Vec::new();
        for path in paths {
            let flat = path.with_arcs_flattened(FLATTEN_MM);
            let vertices = flat.vertices();
            edges.extend(vertices.windows(2).filter_map(|pair| match pair {
                [a, b] => Some([a.point(), b.point()]),
                _ => None,
            }));
            if path.is_closed()
                && let (Some(last), Some(first)) = (vertices.last(), vertices.first())
            {
                edges.push([last.point(), first.point()]);
            }
        }
        if edges.is_empty() {
            return None;
        }
        Some(Self::of_edges(edges, reach_mm))
    }

    /// An outline of nothing: it contains no point and has no edge.
    fn empty(reach_mm: f64) -> Self {
        Self::of_edges(Vec::new(), reach_mm)
    }

    fn of_edges(edges: Vec<[Point; 2]>, reach_mm: f64) -> Self {
        let ends = || edges.iter().flatten();
        let fold = |of: fn(&Point) -> f64| {
            ends()
                .map(of)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
                    (l.min(v), h.max(v))
                })
        };
        let ((min_x, max_x), (min_y, max_y)) = if edges.is_empty() {
            ((0.0, 0.0), (0.0, 0.0))
        } else {
            (fold(|p| p.x), fold(|p| p.y))
        };
        // A cell no narrower than the reach keeps a question to the nine
        // cells round a point; the cap bounds the grid for a small
        // cutter.
        let span_mm = (max_x - min_x).max(max_y - min_y).max(0.0);
        let cell_mm = reach_mm.max(span_mm / INDEX_CELLS).max(1e-9);
        let min = Point::new(min_x - reach_mm, min_y - reach_mm);
        let count = |extent_mm: f64| {
            let cells = ((extent_mm + 2.0 * reach_mm) / cell_mm).floor() + 1.0;
            // At most `INDEX_CELLS` and two for the reach.
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a small positive whole number; saturates"
            )]
            let cells = cells.clamp(1.0, 4096.0) as usize;
            cells
        };
        let (columns, rows) = (count(max_x - min_x), count(max_y - min_y));
        let mut outline = Self {
            edges,
            min,
            cell_mm,
            columns,
            rows,
            cells: vec![Vec::new(); columns * rows],
            row_edges: vec![Vec::new(); rows],
            reach_mm,
        };
        for index in 0..outline.edges.len() {
            let Some(&[a, b]) = outline.edges.get(index) else {
                continue;
            };
            let (row_from, row_to) = (outline.row_of(a.y.min(b.y)), outline.row_of(a.y.max(b.y)));
            let (column_from, column_to) = (
                outline.column_of(a.x.min(b.x)),
                outline.column_of(a.x.max(b.x)),
            );
            for row in row_from..=row_to {
                if let Some(of_row) = outline.row_edges.get_mut(row) {
                    of_row.push(index);
                }
                for column in column_from..=column_to {
                    if let Some(cell) = outline.cells.get_mut(row * columns + column) {
                        cell.push(index);
                    }
                }
            }
        }
        outline
    }

    /// The cell `v_mm` falls in along an axis of `count` cells from
    /// `min_mm`, the end cells standing in for what is beyond them.
    fn cell_of(&self, v_mm: f64, min_mm: f64, count: usize) -> usize {
        let last = count.saturating_sub(1);
        let cell = ((v_mm - min_mm) / self.cell_mm).floor();
        if cell.is_nan() || cell <= 0.0 {
            return 0;
        }
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "positive, and held to the grid below"
        )]
        let cell = cell.min(4096.0) as usize;
        cell.min(last)
    }

    fn column_of(&self, x_mm: f64) -> usize {
        self.cell_of(x_mm, self.min.x, self.columns)
    }

    fn row_of(&self, y_mm: f64) -> usize {
        self.cell_of(y_mm, self.min.y, self.rows)
    }

    /// The far corner of the grid.
    fn max(&self) -> Point {
        #[allow(clippy::cast_precision_loss, reason = "a count of cells, at most 4096")]
        let (across, up) = (self.columns as f64, self.rows as f64);
        Point::new(
            self.min.x + across * self.cell_mm,
            self.min.y + up * self.cell_mm,
        )
    }

    /// True when `p` is inside the outlines, by an even-odd count of the
    /// edges a ray towards +X crosses.
    pub(super) fn contains(&self, p: Point) -> bool {
        let max = self.max();
        if p.x < self.min.x || p.x > max.x || p.y < self.min.y || p.y > max.y {
            return false;
        }
        let Some(row) = self.row_edges.get(self.row_of(p.y)) else {
            return false;
        };
        let crossings = row
            .iter()
            .filter_map(|&index| self.edges.get(index))
            .filter(|[a, b]| {
                (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y)
            })
            .count();
        crossings % 2 == 1
    }

    /// The distance from `p` to the nearest edge, mm, when it is under
    /// the reach; `None` otherwise.
    pub(super) fn edge_distance_mm(&self, p: Point) -> Option<f64> {
        let max = self.max();
        let reach_mm = self.reach_mm;
        if p.x + reach_mm < self.min.x
            || p.x - reach_mm > max.x
            || p.y + reach_mm < self.min.y
            || p.y - reach_mm > max.y
        {
            return None;
        }
        let mut nearest = f64::INFINITY;
        for row in self.row_of(p.y - reach_mm)..=self.row_of(p.y + reach_mm) {
            for column in self.column_of(p.x - reach_mm)..=self.column_of(p.x + reach_mm) {
                let Some(cell) = self.cells.get(row * self.columns + column) else {
                    continue;
                };
                for &[a, b] in cell.iter().filter_map(|&index| self.edges.get(index)) {
                    let (dx, dy) = (b.x - a.x, b.y - a.y);
                    let length_sq = dx * dx + dy * dy;
                    let t = if length_sq > 0.0 {
                        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length_sq).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    nearest = nearest.min((p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy)));
                }
            }
        }
        (nearest < reach_mm).then_some(nearest)
    }
}

#[cfg(test)]
mod tests;
