// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Rest roughing (`docs/specs/phase-7/rest-rough.md`, capabilities 224
//! to 232 and S37; `rest-rough-design.md`). Not built yet: every entry
//! refuses, so a rest rough generates nothing and is never exported.

use super::{LevelsRefused, RoughLevel, Terrace};
use crate::error::CamError;
use crate::toolpath::{Move, Toolpath};
use crate::warning::Warning;
use dc_geometry::Region;
use dc_project::{Operation, OperationId, Project, SurfaceOrder, SurfaceRoughOp};

/// What a rest rough refuses with until it is built.
fn not_built() -> CamError {
    CamError::internal("rest roughing is not built yet")
}

/// Where a rest rough's tool center may be at one of its levels (S37).
#[derive(Debug, Clone, PartialEq)]
pub struct RestCentres {
    /// The level, mm above the stock bottom.
    pub z_mm: f64,
    /// The tool-center regions its cuts at the level keep to.
    pub centres: Vec<Region>,
}

/// Where Surface Rough `op`'s tool center may be at each of its levels;
/// not built yet.
///
/// # Errors
///
/// Always, for a rest rough.
pub fn surface_rest_centres(
    _project: &Project,
    op: &SurfaceRoughOp,
) -> Result<Option<Vec<RestCentres>>, CamError> {
    if op.rest_of.is_none() {
        return Ok(None);
    }
    Err(not_built())
}

/// The levels of a rest rough; not built yet.
pub(super) fn rest_levels(
    _root: &[RoughLevel],
    _top_mm: f64,
    _step_down_mm: f64,
) -> Result<Vec<(RoughLevel, usize)>, LevelsRefused> {
    Err(LevelsRefused::Step)
}

/// The areas of a rest rough; not built yet.
pub(super) fn areas(
    _project: &Project,
    _op: &SurfaceRoughOp,
) -> Result<Vec<super::RoughArea>, CamError> {
    Err(not_built())
}

/// The terraces a cleanup after a rest rough cleans; not built yet.
pub(super) fn terraces(
    _project: &Project,
    _op: &SurfaceRoughOp,
) -> Result<(Vec<Vec<Terrace>>, f64), CamError> {
    Err(not_built())
}

/// The toolpath of a rest rough; not built yet.
pub(super) fn rough(
    _project: &Project,
    _op: &SurfaceRoughOp,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    Err(not_built())
}

/// S37 on a rest rough's toolpath: not built yet, so nothing holds.
#[must_use]
pub(crate) fn check_moves(
    _toolpath: &Toolpath,
    _top_mm: f64,
    _levels: &[(f64, Vec<Region>)],
    _tolerance_mm: f64,
) -> Option<&'static str> {
    Some("rest roughing is not built yet")
}

#[cfg(test)]
mod tests;
