// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceCleanup.ts

//! The cleanup after roughing (phase 7, slice 18): not built yet. Its
//! tests are in place, failing against these stubs.

#![allow(dead_code, unused_imports, reason = "stubs, ahead of the cleanup")]

pub(super) use super::parallel::MAX_PASSES;
pub(super) use super::waterline::stand_off_mm;
pub(super) use super::{FINE_CELL_MM, Surface};
pub(super) use crate::error::CamError;
pub(super) use crate::toolpath::Toolpath;
pub(super) use crate::warning::Warning;
pub(super) use dc_geometry::{Point, Point3};
pub(super) use dc_project::{Cleanup, Operation, Project, SurfaceFinishOp, SurfaceRoughOp};

/// How far past its radius a finish with a cleanup reaches: not built.
pub(super) fn beyond_mm(_: &SurfaceFinishOp) -> f64 {
    0.0
}

/// The cleanup of `op`: not built.
pub(super) fn generate(
    _: &Project,
    op: &SurfaceFinishOp,
    _: f64,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    Err(CamError::SurfaceOptionNotBuilt {
        op: op.id.clone(),
        name: op.name.clone(),
        option: "the cleanup after roughing (cleanup)",
    })
}

/// The terraces' heights: not built.
#[cfg(test)]
pub(super) fn terrace_levels(_: &Project, op: &SurfaceFinishOp) -> Result<Vec<f64>, CamError> {
    Err(CamError::SurfaceOptionNotBuilt {
        op: op.id.clone(),
        name: op.name.clone(),
        option: "the cleanup after roughing (cleanup)",
    })
}

#[cfg(test)]
mod tests;
