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
//! Not built yet: this is the stub the slice's tests are first written
//! against. [`refine_at_cliffs`] gives a pass back as it was.

use crate::error::CamError;
use dc_geometry::{Point, Point3};

/// Heights that differ by no more than this are level, mm.
#[allow(
    dead_code,
    reason = "the tests read it; the generator is not built yet"
)]
pub(super) const LEVEL_MM: f64 = 0.002;

/// The height the strategy gives a point of a pass at a place, mm;
/// `None` where nothing holds the cutter up.
type Required<'a> = dyn FnMut(Point) -> Result<Option<f64>, CamError> + 'a;

/// `points`, a pass, with the points between that keep it on the
/// surface `required_z_mm` gives.
///
/// # Errors
///
/// Whatever `required_z_mm` fails with.
#[allow(dead_code, reason = "the generator that calls it is not built yet")]
pub(super) fn refine_at_cliffs(
    points: &[Point3],
    _required_z_mm: &mut Required<'_>,
    _cell_mm: f64,
) -> Result<Vec<Point3>, CamError> {
    Ok(points.to_vec())
}

#[cfg(test)]
mod tests;
