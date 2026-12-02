// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceParallel.ts
//   (generateFinishSurfaceParallel: the scanlines, the per-point chain,
//   the pick-up order, the links)
//   src/engine/toolpaths/finishSurface.ts (the order of the checks, the
//   depth limit, the final retract)
//   src/engine/toolpaths/pocket.ts (transitionToCutEntry)

//! Surface Finish with the Parallel strategy
//! (`docs/specs/phase-7/design.md`, "Surface Finish: Parallel").
//!
//! Not built yet: this is the stub the slice's tests are first written
//! against. [`generate`] refuses every operation, and [`merged`] drops
//! no point.

// The names the tests read, some of them through this module.
#![allow(unused_imports, dead_code)]

use super::cliffs::refine_at_cliffs;
use super::{Surface, Tip, asked_cell_mm, check_leave, descent_feed_mm_min, drop_tip_mm, scallop};
use crate::error::CamError;
use crate::toolpath::{Move, Toolpath};
use crate::warning::Warning;
use dc_geometry::{EPS_MM, HeightGrid, Point, Point3, Rect, Region};
use dc_project::{FinishDirection, FinishStrategy, Project, SurfaceFinishOp, Tool, ToolKind};

/// Most passes one operation may have.
pub(super) const MAX_PASSES: u64 = 100_000;

/// Most heights one operation may read along its passes, and most moves
/// it may then make.
pub(super) const MAX_POINTS: u64 = 10_000_000;

/// Most cells of the grid one operation may read.
pub(super) const MAX_CELL_READS: u64 = 100_000_000_000;

/// How far under a point it stands in for a straight move may run, and
/// how far over it, mm.
const MERGE_BELOW_MM: f64 = 0.002;
const MERGE_ABOVE_MM: f64 = 0.004;

/// The toolpath of Surface Finish `op` on `project`; see
/// [`super::generate_surface_finish`].
pub(super) fn generate(
    _project: &Project,
    op: &SurfaceFinishOp,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    Err(CamError::SurfaceNotBuilt {
        op: op.id.clone(),
        name: op.name.clone(),
        kind: "Surface Finish",
    })
}

/// The frame the passes are laid out in: `u` along them, `v` across, to
/// the left of `u`; the project's frame turned by the operation's angle,
/// counter-clockwise seen from above.
#[derive(Debug, Clone, Copy)]
struct Frame {
    cos: f64,
    sin: f64,
}

impl Frame {
    fn of(angle_deg: f64) -> Self {
        // A quarter turn is exact, so a pass along Y has one X.
        let quarters = angle_deg / 90.0;
        if (quarters - quarters.round()).abs() < 1e-12 {
            let (sin, cos) = match quarters.round().rem_euclid(4.0) {
                q if q < 0.5 => (0.0, 1.0),
                q if q < 1.5 => (1.0, 0.0),
                q if q < 2.5 => (0.0, -1.0),
                _ => (-1.0, 0.0),
            };
            return Self { cos, sin };
        }
        let (sin, cos) = angle_deg.to_radians().sin_cos();
        Self { cos, sin }
    }

    /// `p` as (`u`, `v`).
    fn uv(self, p: Point) -> (f64, f64) {
        (
            p.x * self.cos + p.y * self.sin,
            -p.x * self.sin + p.y * self.cos,
        )
    }

    /// The point at (`u`, `v`).
    fn xy(self, u: f64, v: f64) -> Point {
        Point::new(u * self.cos - v * self.sin, u * self.sin + v * self.cos)
    }
}

/// `points` without those a straight move can stand in for.
fn merged(points: &[Point3]) -> Vec<Point3> {
    points.to_vec()
}

#[cfg(test)]
mod tests;
