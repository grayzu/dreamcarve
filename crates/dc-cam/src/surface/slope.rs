// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceSlope.ts

//! The slope range of a Surface Finish
//! (`docs/specs/phase-7/design.md`, "The slope range"; functional spec,
//! capability 144): *Slope from* and *Slope to* cut only where the
//! surface is that steep, 0° flat to 90° vertical, so that a Waterline
//! takes the steep parts of a model and a Parallel the rest.
//!
//! The range only ever takes passes away. It changes no height: what
//! is cut inside it is cut exactly as high as without it, by the same
//! drop on the same fine cells ([`super::Refined`]).
//!
//! # What is measured
//!
//! The slope is the **cutter-location surface's**, not the model's: how
//! steeply the tool's tip climbs as the cutter is moved across the
//! surface, which for a ball is the model's slope where the ball
//! touches it, and for any cutter is the slope the machine moves at. A
//! wall a cutter cannot reach the foot of is as steep as the cutter's
//! own flank rides over its top edge, no steeper.
//!
//! It is measured on **the surface's own grid** ([`Surface::grid`]: an
//! eighth of the tool's radius or a quarter of the spacing, whichever
//! is finer), one height a cell: the cutter's location over the cell's
//! middle, by upstream's own kernel (`location_mm`). A cell's slope is
//! from the differences to its four neighbours, the larger of the two
//! on each axis, so it is the slope over the two cells either side of
//! its middle; the mask is whole cells.
//!
//! Why that grid and not the fine cells the heights of a pass are read
//! from ([`super::Refined`]):
//!
//! - *Accuracy at the boundary.* The middles of the cells are all
//!   placed alike on their cells, so on a plane every height is over by
//!   the same amount and the slope is exact, at any angle to the grid.
//!   On a curved surface the mask's edge is a cell's step from where
//!   the grid's slope crosses the range's end, and a cell holding its
//!   highest puts that up to half a cell's diagonal uphill: on a
//!   hemisphere the two halves of a range meet from 0.6 of a cell
//!   inside the 45° circle to 1.1 outside it (0.2 mm for a 3.175 mm
//!   ball). The fine cells are five times finer, but they are not
//!   placed alike under the points a slope would be read at: their
//!   heights would be over by different amounts, up to 0.04 mm in a
//!   0.2 mm step, which is ±5° at 45°, a ragged edge where this one is
//!   a clean one a cell out.
//! - *Cost.* The grid is made already, and a height on it reads a few
//!   hundred cells: one or two hundredths of what the passes cost. On
//!   the fine cells it would be a third to a half more drops than the
//!   passes make, and every tile of the area made, the ones the range
//!   leaves out among them, which the passes then never read.
//!
//! # Changed from upstream
//!
//! - *The grid is conservative*, each cell the highest the models
//!   reach over it, and holds the floor beside the models and the stock
//!   top over them: every cell has a slope, and the floor beside a
//!   model is flat.
//! - *A pass keeps its line.* The passes are laid out as without a
//!   range and each is cut down to the cells that are in
//!   ([`SlopeDomain::spans`]), where upstream lays its passes out over
//!   the mask's own bounds. Two ranges that share no slope then cut the
//!   same lines and share no stretch of them.
//! - *The domain's questions are asked of the cells*, not of polygons
//!   made from them: a point is inside when it is in a cell that is,
//!   and a segment when every cell it crosses is. The same answers as
//!   upstream's union of rectangles gives, with no boolean of fifty
//!   thousand rectangles to make. The rectangles are still made
//!   ([`SlopeDomain::rectangles`]), for the limit on them and for
//!   whoever draws the mask.
//! - *Too many patches is an error*
//!   ([`CamError::SurfaceSlopeTooComplex`]), where upstream warns and
//!   cuts nothing; an invalid range likewise
//!   ([`CamError::SurfaceSlopeInvalid`]).
//!
//! Nothing here depends on Y-up or Y-down: the differences are absolute
//! and the same on both axes.

use super::{Surface, Tip};
use crate::error::CamError;
use dc_geometry::{HeightGrid, Point, Rect};
use dc_project::{OperationId, SurfaceFinishOp};
use std::collections::HashMap;

/// Most rectangles a slope mask may be made of (upstream's
/// `MAX_SLOPE_RECTANGLES`): a surface that crosses the range's ends in
/// a checkerboard would be cut in as many pieces, each with a retract.
/// A mask of more is refused, never cut short.
pub const MAX_SLOPE_RECTANGLES: usize = 50_000;

/// How far outside the range a slope may be and count as in it, degrees
/// (upstream): a plane at exactly an end of the range is in it.
const RANGE_SLACK_DEG: f64 = 1e-8;

/// How far outside a cell a point may be and count as in it, in cells:
/// the rounding of a point laid on a cell's edge.
const EDGE_SLACK_CELLS: f64 = 1e-9;

/// The most slack [`SlopeDomain::holds`] gives, mm.
const MOST_SLACK_MM: f64 = 0.1;

/// A stretch of a segment shorter than this fraction of it is none.
const MIN_SPAN: f64 = 1e-12;

/// The slopes a Surface Finish cuts, degrees from horizontal, both ends
/// included.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlopeRange {
    min_deg: f64,
    max_deg: f64,
}

impl SlopeRange {
    /// The range `slope_min_deg` and `slope_max_deg` of operation `op`
    /// set: `None` when neither is set, which is no filter; an end that
    /// is not set is 0 or 90 (upstream's `surfaceSlopeRange`).
    ///
    /// # Errors
    ///
    /// [`CamError::SurfaceSlopeInvalid`] when an end is not a number
    /// from 0 to 90, or the least is above the greatest. A range that
    /// cannot be read is never taken for no range.
    pub fn of(
        op: &OperationId,
        slope_min_deg: Option<f64>,
        slope_max_deg: Option<f64>,
    ) -> Result<Option<Self>, CamError> {
        if slope_min_deg.is_none() && slope_max_deg.is_none() {
            return Ok(None);
        }
        let (min_deg, max_deg) = (slope_min_deg.unwrap_or(0.0), slope_max_deg.unwrap_or(90.0));
        // False for an end that is not a number, too.
        if min_deg >= 0.0 && max_deg <= 90.0 && min_deg <= max_deg {
            Ok(Some(Self { min_deg, max_deg }))
        } else {
            Err(CamError::SurfaceSlopeInvalid {
                op: op.clone(),
                slope_min_deg,
                slope_max_deg,
            })
        }
    }

    /// The least slope cut, degrees.
    #[must_use]
    pub fn min_deg(self) -> f64 {
        self.min_deg
    }

    /// The greatest slope cut, degrees.
    #[must_use]
    pub fn max_deg(self) -> f64 {
        self.max_deg
    }

    /// Whether a slope of `slope_deg` is cut. Not for a slope that is
    /// not a number.
    fn takes(self, slope_deg: f64) -> bool {
        slope_deg >= self.min_deg - RANGE_SLACK_DEG && slope_deg <= self.max_deg + RANGE_SLACK_DEG
    }
}

/// Where a Surface Finish's slope range lets its cutter's centre cut:
/// the cells of the surface's grid whose cutter-location slope is in
/// the range. The module's notes say what is measured.
///
/// A cell is taken with its edges: a point on the edge between a cell
/// that is in and one that is not is in.
#[derive(Debug, Clone, PartialEq)]
pub struct SlopeDomain {
    range: SlopeRange,
    origin: Point,
    cell_mm: f64,
    nx: u32,
    ny: u32,
    /// Whether each cell is in, row by row from the lowest corner.
    eligible: Vec<bool>,
    rectangles: Vec<Rect>,
}

/// A grid's place and size: its lowest corner, its cell and how many
/// cells it has each way.
#[derive(Debug, Clone, Copy)]
struct Lattice {
    origin: Point,
    cell_mm: f64,
    nx: u32,
    ny: u32,
}

impl SlopeDomain {
    /// The domain of `range` for `tip` on `grid`, for operation `op`:
    /// each cell with a height is given the cutter-location height at
    /// its middle ([`drop_tip_mm`](super::drop_tip_mm)), and is in when
    /// its slope is in the range.
    ///
    /// # Errors
    ///
    /// [`CamError::SurfaceSlopeTooComplex`] over
    /// [`MAX_SLOPE_RECTANGLES`].
    pub fn of(
        op: &OperationId,
        grid: &HeightGrid,
        tip: &Tip,
        range: SlopeRange,
    ) -> Result<Self, CamError> {
        let (nx, ny) = (grid.nx(), grid.ny());
        let mut heights_mm = Vec::with_capacity(nx as usize * ny as usize);
        for j in 0..ny {
            for i in 0..nx {
                let cell = grid.cell_rect(i, j);
                let middle = Point::new(
                    (cell.min.x + cell.max.x) / 2.0,
                    (cell.min.y + cell.max.y) / 2.0,
                );
                // A cell with no height has no slope, whatever the
                // cutter stands on beside it (upstream).
                let z_mm = grid
                    .z_mm(i, j)
                    .and_then(|_| location_mm(grid, tip, middle))
                    .unwrap_or(f64::NAN);
                heights_mm.push(z_mm);
            }
        }
        Self::of_heights(
            op,
            grid.origin(),
            grid.cell_mm(),
            (nx, ny),
            &heights_mm,
            range,
        )
    }

    /// The domain of `range` over `cells.0` × `cells.1` cells of
    /// `cell_mm` from `origin`, given the cutter-location height at each
    /// cell's middle, row by row from the lowest corner; a height that
    /// is not a finite number is a cell with none.
    ///
    /// A cell's slope is `atan(hypot(dx, dy))`, each of `dx` and `dy`
    /// the larger of the two one-sided differences on its axis, so that
    /// the two sides of a ridge cannot cancel into a flat. At the
    /// grid's edge the one difference there is counts. A cell beside
    /// one with no height has no slope and is out: what is not known is
    /// not flat. So is every cell of a grid one cell wide.
    ///
    /// # Errors
    ///
    /// [`CamError::SurfaceSlopeTooComplex`] over
    /// [`MAX_SLOPE_RECTANGLES`].
    pub fn of_heights(
        op: &OperationId,
        origin: Point,
        cell_mm: f64,
        cells: (u32, u32),
        heights_mm: &[f64],
        range: SlopeRange,
    ) -> Result<Self, CamError> {
        let (nx, ny) = cells;
        let height = |i: u32, j: u32| {
            heights_mm
                .get(j as usize * nx as usize + i as usize)
                .copied()
                .filter(|z| z.is_finite())
                .unwrap_or(f64::NAN)
        };
        // The larger one-sided difference along one axis, mm a mm.
        let steepest = |here: f64, before: Option<f64>, after: Option<f64>| {
            let side = |other: Option<f64>| other.map_or(0.0, |z| (here - z).abs() / cell_mm);
            let (a, b) = (side(before), side(after));
            if a.is_nan() || b.is_nan() {
                f64::NAN
            } else {
                a.max(b)
            }
        };
        let mut eligible = Vec::with_capacity(nx as usize * ny as usize);
        for j in 0..ny {
            for i in 0..nx {
                let here = height(i, j);
                let known = here.is_finite() && nx >= 2 && ny >= 2;
                let slope_deg = if known {
                    let dx = steepest(
                        here,
                        (i > 0).then(|| height(i - 1, j)),
                        (i + 1 < nx).then(|| height(i + 1, j)),
                    );
                    let dy = steepest(
                        here,
                        (j > 0).then(|| height(i, j - 1)),
                        (j + 1 < ny).then(|| height(i, j + 1)),
                    );
                    if dx.is_nan() || dy.is_nan() {
                        f64::NAN
                    } else {
                        dx.hypot(dy).atan().to_degrees()
                    }
                } else {
                    f64::NAN
                };
                eligible.push(slope_deg.is_finite() && range.takes(slope_deg));
            }
        }
        Self::of_cells(
            op,
            Lattice {
                origin,
                cell_mm,
                nx,
                ny,
            },
            eligible,
            range,
        )
    }

    /// The domain of the cells `eligible` says are in.
    fn of_cells(
        op: &OperationId,
        lattice: Lattice,
        mut eligible: Vec<bool>,
        range: SlopeRange,
    ) -> Result<Self, CamError> {
        let Lattice {
            origin,
            cell_mm,
            nx,
            ny,
        } = lattice;
        eligible.resize(nx as usize * ny as usize, false);
        let is_in = |i: u32, j: u32| {
            eligible
                .get(j as usize * nx as usize + i as usize)
                .copied()
                .unwrap_or(false)
        };
        let edge = |i: u32, j: u32| {
            Point::new(
                origin.x + f64::from(i) * cell_mm,
                origin.y + f64::from(j) * cell_mm,
            )
        };
        // Upstream's rectangles: a row's runs of cells that are in, and
        // a run that is the very run of the row below is that
        // rectangle made a row taller.
        let mut rectangles: Vec<Rect> = Vec::new();
        let mut below: HashMap<(u32, u32), usize> = HashMap::new();
        for j in 0..ny {
            let mut row: HashMap<(u32, u32), usize> = HashMap::new();
            let mut i = 0;
            while i < nx {
                if !is_in(i, j) {
                    i += 1;
                    continue;
                }
                let start = i;
                while i < nx && is_in(i, j) {
                    i += 1;
                }
                let run = (start, i);
                let top = edge(i, j + 1);
                if let Some(&index) = below.get(&run)
                    && let Some(rectangle) = rectangles.get_mut(index)
                {
                    rectangle.max.y = top.y;
                    row.insert(run, index);
                    continue;
                }
                if rectangles.len() >= MAX_SLOPE_RECTANGLES {
                    return Err(CamError::SurfaceSlopeTooComplex {
                        op: op.clone(),
                        limit: MAX_SLOPE_RECTANGLES as u64,
                    });
                }
                row.insert(run, rectangles.len());
                rectangles.push(Rect {
                    min: edge(start, j),
                    max: top,
                });
            }
            below = row;
        }
        Ok(Self {
            range,
            origin,
            cell_mm,
            nx,
            ny,
            eligible,
            rectangles,
        })
    }

    /// The range the domain is of.
    #[must_use]
    pub fn range(&self) -> SlopeRange {
        self.range
    }

    /// The side of a cell, mm: how finely the domain's edge is known.
    #[must_use]
    pub fn cell_mm(&self) -> f64 {
        self.cell_mm
    }

    /// True when no cell is in: no surface falls in the range.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rectangles.is_empty()
    }

    /// The domain as rectangles along the cells' edges, mm, which do
    /// not overlap: at most [`MAX_SLOPE_RECTANGLES`].
    #[must_use]
    pub fn rectangles(&self) -> &[Rect] {
        &self.rectangles
    }

    /// Whether cell (`i`, `j`) is in; not, off the grid.
    fn cell_is_in(&self, i: u32, j: u32) -> bool {
        i < self.nx
            && j < self.ny
            && self
                .eligible
                .get(j as usize * self.nx as usize + i as usize)
                .copied()
                .unwrap_or(false)
    }

    /// The cells along one axis that reach from `low_mm` to `high_mm`,
    /// each taken a hair wider: the first and the last. `None` when
    /// none does or an end is not a number.
    fn cells_between(
        &self,
        low_mm: f64,
        high_mm: f64,
        origin_mm: f64,
        count: u32,
    ) -> Option<(u32, u32)> {
        let first = ((low_mm - origin_mm) / self.cell_mm - EDGE_SLACK_CELLS).floor();
        let last = ((high_mm - origin_mm) / self.cell_mm + EDGE_SLACK_CELLS).floor();
        // `max` and `min` pass over what is not a number.
        if count == 0 || first.is_nan() || last.is_nan() {
            return None;
        }
        let (first, last) = (first.max(0.0), last.min(f64::from(count - 1)));
        if first > last {
            return None;
        }
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to the grid's cells above"
        )]
        Some((first as u32, last as u32))
    }

    /// True when `p` is in the domain or within `slack_mm` of it: in a
    /// cell that is in, its edges included, or that near one. A slack
    /// over 0.1 mm is 0.1 mm, and one that is not a number is none.
    /// What `dc-gcode`'s safety pass asks of every cutting point of a
    /// finish with a slope range (S25), with the rounding of a written
    /// point as the slack.
    #[must_use]
    pub fn holds(&self, p: Point, slack_mm: f64) -> bool {
        let slack_mm = if slack_mm.is_nan() {
            0.0
        } else {
            slack_mm.clamp(0.0, MOST_SLACK_MM)
        };
        let columns = self.cells_between(p.x - slack_mm, p.x + slack_mm, self.origin.x, self.nx);
        let rows = self.cells_between(p.y - slack_mm, p.y + slack_mm, self.origin.y, self.ny);
        let (Some((i0, i1)), Some((j0, j1))) = (columns, rows) else {
            return false;
        };
        // A slack of at most 0.1 mm over cells of 0.02 mm or more: a
        // few cells each way.
        let reach_mm = slack_mm + self.cell_mm * EDGE_SLACK_CELLS;
        (j0..=j1).any(|j| {
            (i0..=i1).any(|i| {
                if !self.cell_is_in(i, j) {
                    return false;
                }
                let low = Point::new(
                    self.origin.x + f64::from(i) * self.cell_mm,
                    self.origin.y + f64::from(j) * self.cell_mm,
                );
                let dx = (low.x - p.x).max(p.x - low.x - self.cell_mm).max(0.0);
                let dy = (low.y - p.y).max(p.y - low.y - self.cell_mm).max(0.0);
                dx.hypot(dy) <= reach_mm
            })
        })
    }

    /// True when `p` is in the domain: in a cell that is in, its edges
    /// included (upstream's `containsPoint`).
    #[must_use]
    pub fn contains(&self, p: Point) -> bool {
        self.holds(p, 0.0)
    }

    /// The stretches of the straight segment from `a` to `b` that are
    /// in the domain, each as the fractions of the way along it where
    /// it starts and ends, in order; they do not touch. The segment is
    /// cut where it crosses a cell's edge, and each piece is in when
    /// its middle is. What a pass is cut down to.
    ///
    /// Here, and here alone, a point on a cell's edge is in one cell
    /// only, the one above it or to its right: a pass that runs along a
    /// line of the grid, as passes a whole number of cells apart do, is
    /// then cut by one of two ranges that share no slope, never by
    /// both and never by neither.
    #[must_use]
    pub fn spans(&self, a: Point, b: Point) -> Vec<(f64, f64)> {
        self.spans_where(a, b, |p| {
            let i = ((p.x - self.origin.x) / self.cell_mm).floor();
            let j = ((p.y - self.origin.y) / self.cell_mm).floor();
            // False off the grid, and for what is not a number.
            let on_grid = i >= 0.0 && j >= 0.0 && i < f64::from(self.nx) && j < f64::from(self.ny);
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "whole numbers within the grid's cells"
            )]
            let is_in = on_grid && self.cell_is_in(i as u32, j as u32);
            is_in
        })
    }

    /// [`SlopeDomain::spans`], with `is_in` saying whether a point is
    /// in the domain.
    fn spans_where(&self, a: Point, b: Point, is_in: impl Fn(Point) -> bool) -> Vec<(f64, f64)> {
        let mut cuts = vec![0.0, 1.0];
        for (from, to, origin_mm, count) in [
            (a.x, b.x, self.origin.x, self.nx),
            (a.y, b.y, self.origin.y, self.ny),
        ] {
            let across = to - from;
            if across == 0.0 {
                continue;
            }
            // The grid's lines the segment reaches: at most one more
            // than the grid has cells that way.
            let mut line = ((from.min(to) - origin_mm) / self.cell_mm).ceil().max(0.0);
            let last = ((from.max(to) - origin_mm) / self.cell_mm)
                .floor()
                .min(f64::from(count));
            while line <= last {
                let t = (origin_mm + line * self.cell_mm - from) / across;
                if t > 0.0 && t < 1.0 {
                    cuts.push(t);
                }
                line += 1.0;
            }
        }
        cuts.sort_by(f64::total_cmp);
        let mut spans: Vec<(f64, f64)> = Vec::new();
        // Whether the last piece of any length was in.
        let mut running = false;
        for (&from, &to) in cuts.iter().zip(cuts.iter().skip(1)) {
            if to - from <= MIN_SPAN {
                continue;
            }
            let middle = (from + to) / 2.0;
            let inside = is_in(Point::new(
                a.x + (b.x - a.x) * middle,
                a.y + (b.y - a.y) * middle,
            ));
            if inside {
                match spans.last_mut() {
                    Some(span) if running => span.1 = to,
                    _ => spans.push((from, to)),
                }
            }
            running = inside;
        }
        spans
    }

    /// True when the straight segment from `a` to `b` never leaves the
    /// domain (upstream's `segmentStaysInside`), a cell taken with its
    /// edges: a link may run along the domain's own edge, where passes
    /// end. A segment of no length does not leave it: its one point is
    /// [`SlopeDomain::contains`]' to say.
    #[must_use]
    pub fn segment_stays_inside(&self, a: Point, b: Point) -> bool {
        if b.x - a.x == 0.0 && b.y - a.y == 0.0 {
            return true;
        }
        match self.spans_where(a, b, |p| self.contains(p)).as_slice() {
            [(from, to)] => *from <= MIN_SPAN && *to >= 1.0 - MIN_SPAN,
            _ => false,
        }
    }

    /// True when the tool may go straight from `a` to `b` without
    /// lifting, as far as the slope range goes: both ends are in the
    /// domain and the segment never leaves it (upstream's `linkInside`).
    /// A link across what the range leaves out is surface the operation
    /// was told not to cut.
    #[must_use]
    pub fn link_inside(&self, a: Point, b: Point) -> bool {
        self.contains(a) && self.contains(b) && self.segment_stays_inside(a, b)
    }

    /// The domain of the cells `eligible` says are in, to try the
    /// domain's questions on a mask made by hand.
    #[cfg(test)]
    fn of_mask(
        origin: Point,
        cell_mm: f64,
        cells: (u32, u32),
        eligible: Vec<bool>,
    ) -> Result<Self, CamError> {
        Self::of_cells(
            &OperationId::new("op"),
            Lattice {
                origin,
                cell_mm,
                nx: cells.0,
                ny: cells.1,
            },
            eligible,
            SlopeRange {
                min_deg: 0.0,
                max_deg: 90.0,
            },
        )
    }
}

/// The cutter-location height of `tip` over `p` on `grid`, mm, for a
/// slope: upstream's kernel as it is (`safeToolTipZAt`), each cell
/// under the cutter weighed by the distance to its **middle**, the
/// highest of `z − h(d)`. `None` when no cell with a height is under
/// the cutter.
///
/// Not [`super::drop_tip_mm`], which measures to a cell's nearest point
/// so that no height is ever under the model: that puts the surface a
/// cell's diagonal further uphill than it is, and the edge of a slope's
/// mask with it. A slope sets no height, so it has no need of that
/// margin, and measured to the middles its mask's edge is within a cell
/// of where the surface's own slope crosses the range's end.
pub(super) fn location_mm(grid: &HeightGrid, tip: &Tip, p: Point) -> Option<f64> {
    let cell_mm = grid.cell_mm();
    let origin = grid.origin();
    let reach_mm = tip.radius_mm() + cell_mm;
    // The cells from `low` to `high` along an axis of `count` cells.
    let cells = |low_mm: f64, high_mm: f64, origin_mm: f64, count: u32| {
        let first = ((low_mm - origin_mm) / cell_mm).floor();
        let last = ((high_mm - origin_mm) / cell_mm).floor();
        if count == 0 || first.is_nan() || last.is_nan() {
            return None;
        }
        let (first, last) = (first.max(0.0), last.min(f64::from(count - 1)));
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to the grid's cells above"
        )]
        (first <= last).then_some((first as u32, last as u32))
    };
    let (i0, i1) = cells(p.x - reach_mm, p.x + reach_mm, origin.x, grid.nx())?;
    let (j0, j1) = cells(p.y - reach_mm, p.y + reach_mm, origin.y, grid.ny())?;
    let mut highest: Option<f64> = None;
    for j in j0..=j1 {
        for i in i0..=i1 {
            let Some(z_mm) = grid.z_mm(i, j) else {
                continue;
            };
            let dx = origin.x + (f64::from(i) + 0.5) * cell_mm - p.x;
            let dy = origin.y + (f64::from(j) + 0.5) * cell_mm - p.y;
            // `None` past the radius: the cell is not under the cutter.
            let Some(under_mm) = tip.height_mm((dx * dx + dy * dy).sqrt()) else {
                continue;
            };
            if highest.is_none_or(|h| z_mm - under_mm > h) {
                highest = Some(z_mm - under_mm);
            }
        }
    }
    highest
}

impl Surface {
    /// Where the slope range of Surface Finish `op` lets the cutter's
    /// centre cut, on this surface, which is `op`'s
    /// ([`Surface::of_finish`]), sampled as its generator samples it
    /// (`asked_cell_mm`: `asked_cell_mm(R, spacing)`); `None` when `op`
    /// sets no slope range, which cuts everywhere.
    ///
    /// Every cutting point of the operation's toolpath, links that stay
    /// down among them, is in [`Surface::domain`] **and** in this. It
    /// is what `dc-gcode`'s safety pass asks beside
    /// [`Surface::domain`]: [`SlopeDomain::holds`] at every cutting
    /// point, with the slack it gives the domain.
    ///
    /// # Errors
    ///
    /// [`CamError::SurfaceSlopeInvalid`] for a range that is not one,
    /// [`CamError::SurfaceSlopeTooComplex`] for a mask of too many
    /// pieces, [`CamError::SurfaceTooFine`] for a tool too large for how
    /// finely the surface is sampled, and as [`Surface::grid`].
    pub fn slope_domain(
        &self,
        op: &SurfaceFinishOp,
        asked_cell_mm: f64,
    ) -> Result<Option<SlopeDomain>, CamError> {
        let Some(range) = SlopeRange::of(&op.id, op.slope_min_deg, op.slope_max_deg)? else {
            return Ok(None);
        };
        let (grid, _) = self.grid(asked_cell_mm)?;
        self.slope_domain_on(&grid, range).map(Some)
    }

    /// [`Surface::slope_domain`] of `range` on `grid`, the surface's own
    /// ([`Surface::grid`]).
    pub(super) fn slope_domain_on(
        &self,
        grid: &HeightGrid,
        range: SlopeRange,
    ) -> Result<SlopeDomain, CamError> {
        // A height reads every cell under the cutter, and there is one
        // a cell: bounded as a finish's other reads are.
        let limit = super::parallel::MAX_CELL_READS;
        let across = (2.0 * (self.tip.radius_mm() + grid.cell_mm()) / grid.cell_mm()).ceil() + 1.0;
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a count of cells, compared with a limit far under what an f64 holds exactly"
        )]
        {
            let reads = f64::from(grid.nx()) * f64::from(grid.ny()) * across * across;
            if reads > limit as f64 {
                return Err(CamError::SurfaceTooFine {
                    op: self.op.clone(),
                    what: "surface samples",
                    count: reads.min(u64::MAX as f64) as u64,
                    limit,
                });
            }
        }
        SlopeDomain::of(&self.op, grid, &self.tip, range)
    }
}

#[cfg(test)]
mod tests;
