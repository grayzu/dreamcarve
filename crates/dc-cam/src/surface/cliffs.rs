// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/surfacePathCliffs.ts

//! Keeping a pass that follows the surface from cutting across what lies
//! between its points (`docs/specs/phase-7/design.md`, "Surface Finish:
//! Parallel"; upstream's issue #938).
//!
//! A pass is a line of points, each on the cutter-location surface. Each
//! point is right; the straight move between two of them is not when the
//! surface rises between them: over a ridge, round the edge of a step,
//! beside a wall the cutter has not yet passed. [`refine_at_cliffs`]
//! looks along every move and gives back the pass with the points
//! between that hold it on the surface.
//!
//! The method is upstream's at heart: the height the strategy asks is
//! read every half cell along a move, and where that is not enough the
//! move is halved again, down to a sixteenth of a cell.
//!
//! Changed from upstream, each towards never cutting the model (S24
//! allows a cutting move 0.01 mm):
//!
//! - *Every height read is a point of the pass.* Upstream adds only the
//!   point a move runs furthest under, and only when that is more than a
//!   quarter of a cell, 0.06 mm for a 6 mm tool; the points that turn
//!   out to be in a line are merged afterwards by the caller, to its own
//!   tolerance.
//! - *Every move is looked at.* Upstream skips a move whose ends are
//!   level, on the grounds that anything between them raises one end; a
//!   V-bit over a ridge half way between two points raises both alike
//!   and dips into it between them.
//! - *A cliff is squared.* Where the height still jumps between two
//!   points a sixteenth of a cell apart, the pass goes up at the lower
//!   one, across at the height of the higher, and down: a wall is never
//!   crossed on a slant, however near its top the two points are.
//!   Upstream stops at a quarter of a cell and joins the two with a
//!   straight move; the finer stop here keeps the square corner to the
//!   size of the step itself, on a slope as well.
//!
//! # What is and is not looked into
//!
//! Between two heights half a cell apart the surface is taken to run
//! straight when they differ by no more than [`LEVEL_MM`], or when the
//! heights either side lie in a line with them within [`LEVEL_MM`]: a
//! flat, or a slope. Nothing higher can stand between two such points:
//! the grid's cell holds the highest the model reaches over it, the
//! cells a feature stands in are crossed over at least 0.7 of a cell by
//! any line, and a cutter over such a cell is held up by it, so a point
//! every half cell has one of them. Anywhere else the middle is read,
//! and the halves again while the three heights are not in a line.
//!
//! Nothing here depends on Y-up or Y-down.

use crate::error::CamError;
use dc_geometry::{Point, Point3};

/// Heights that differ by no more than this are level, and three
/// heights whose middle one is within this of the line through the
/// others are in a line, mm. A step smaller than twice this between two
/// points may go unseen, which with the caller's merging of points is
/// inside the 0.01 mm S24 allows.
pub(super) const LEVEL_MM: f64 = 0.002;

/// How many times a move is halved before what is left is squared,
/// whatever its length; upstream's limit. The length below is reached
/// at the third.
const MAX_DEPTH: u32 = 32;

/// The length, in cells, at which a move whose heights are still not in
/// a line is squared. Upstream stops at a quarter of a cell.
const SQUARED_CELLS: f64 = 1.0 / 16.0;

/// Two heights nearer than this are one, mm: no move is made between
/// them.
const SAME_Z_MM: f64 = 1e-9;

/// The height the strategy gives a point of a pass at a place, mm, with
/// every clamp it applies; `None` where nothing holds the cutter up.
type Required<'a> = dyn FnMut(Point) -> Result<Option<f64>, CamError> + 'a;

/// `points`, a pass whose every point is at the height `required_z_mm`
/// gives there, with the points between that keep it on that surface:
/// one every half of `cell_mm`, the cell of the grid the heights are
/// read from, more where the surface bends, and a square corner at each
/// cliff, placed within a sixteenth of a cell. Every point given is kept, in order; the points added lie on
/// the straight lines between them in plan.
///
/// # Errors
///
/// Whatever `required_z_mm` fails with: the caller's budget.
pub(super) fn refine_at_cliffs(
    points: &[Point3],
    required_z_mm: &mut Required<'_>,
    cell_mm: f64,
) -> Result<Vec<Point3>, CamError> {
    if points.len() < 2 || !(cell_mm.is_finite() && cell_mm > 0.0) {
        return Ok(points.to_vec());
    }
    // The pass with a height every half cell.
    let mut lattice: Vec<Point3> = Vec::with_capacity(points.len() * 3);
    for pair in points.windows(2) {
        let [a, b] = pair else { continue };
        if lattice.is_empty() {
            lattice.push(*a);
        }
        let length_mm = (b.x - a.x).hypot(b.y - a.y);
        let steps = (length_mm / (cell_mm / 2.0)).ceil().max(1.0);
        let mut step = 1.0;
        // Bounded by the caller's budget, which every height is charged
        // to.
        while step < steps {
            let t = step / steps;
            step += 1.0;
            let at = Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
            if let Some(z_mm) = required_z_mm(at)? {
                lattice.push(Point3::new(at.x, at.y, z_mm));
            }
        }
        lattice.push(*b);
    }
    // How far each height is from the line through its neighbours'.
    let bends: Vec<f64> = (0..lattice.len())
        .map(|k| {
            let (Some(k_before), Some(after)) = (k.checked_sub(1), lattice.get(k + 1)) else {
                return f64::INFINITY;
            };
            let (Some(before), Some(here)) = (lattice.get(k_before), lattice.get(k)) else {
                return f64::INFINITY;
            };
            let (to_here, to_after) = (plan_mm(*before, *here), plan_mm(*here, *after));
            if to_here <= 0.0 || to_after <= 0.0 {
                return f64::INFINITY;
            }
            let in_line = before.z + (after.z - before.z) * to_here / (to_here + to_after);
            (here.z - in_line).abs()
        })
        .collect();
    let mut out = Vec::with_capacity(lattice.len());
    out.extend(lattice.first().copied());
    for (pair, bend) in lattice.windows(2).zip(bends.windows(2)) {
        let ([p, q], [bend_p, bend_q]) = (pair, bend) else {
            continue;
        };
        let straight =
            (q.z - p.z).abs() <= LEVEL_MM || (*bend_p <= LEVEL_MM && *bend_q <= LEVEL_MM);
        if straight {
            out.push(*q);
        } else {
            span(*p, *q, 0, required_z_mm, cell_mm, &mut out)?;
        }
    }
    Ok(out)
}

/// The distance in plan between two points, mm.
fn plan_mm(a: Point3, b: Point3) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

/// Adds to `out` the points after `p` of the pass from `p` to `q`, `q`
/// the last, for two points whose heights are not known to be joined by
/// a straight run of the surface.
fn span(
    p: Point3,
    q: Point3,
    depth: u32,
    required_z_mm: &mut Required<'_>,
    cell_mm: f64,
    out: &mut Vec<Point3>,
) -> Result<(), CamError> {
    let length_mm = plan_mm(p, q);
    // A move straight up or down is over one point, which both its ends
    // are on, and level ends hide nothing at this size.
    if length_mm.is_nan() || length_mm <= 0.0 || (q.z - p.z).abs() <= LEVEL_MM {
        out.push(q);
        return Ok(());
    }
    let middle = Point::new(f64::midpoint(p.x, q.x), f64::midpoint(p.y, q.y));
    let Some(z_mm) = required_z_mm(middle)? else {
        out.push(q);
        return Ok(());
    };
    let middle = Point3::new(middle.x, middle.y, z_mm);
    if (z_mm - f64::midpoint(p.z, q.z)).abs() <= LEVEL_MM {
        // A slope.
        out.push(middle);
        out.push(q);
        return Ok(());
    }
    if length_mm <= cell_mm * SQUARED_CELLS || depth >= MAX_DEPTH {
        // A cliff: up at `p`, across above everything asked between,
        // down at `q`. Both ends are on what is asked at them.
        let over_mm = z_mm.max(p.z).max(q.z);
        if over_mm > p.z + SAME_Z_MM {
            out.push(Point3::new(p.x, p.y, over_mm));
        }
        if over_mm > q.z + SAME_Z_MM {
            out.push(Point3::new(q.x, q.y, over_mm));
        }
        out.push(q);
        return Ok(());
    }
    span(p, middle, depth + 1, required_z_mm, cell_mm, out)?;
    span(middle, q, depth + 1, required_z_mm, cell_mm, out)
}

#[cfg(test)]
mod tests;
