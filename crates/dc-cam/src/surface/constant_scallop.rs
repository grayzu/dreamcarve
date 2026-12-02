// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceConstantScallop.ts

//! Surface Finish with the Constant scallop strategy: not built yet
//! (phase 7, slice 17). Refused by name, as before; the types its tests
//! are written against.

#![allow(unused_imports, reason = "what the tests are written against")]

use super::field::{MAX_CONTOUR_POINTS, MAX_FIELD_CELLS};
use super::parallel::{MAX_HEIGHTS, MAX_POINTS};
use super::{MIN_SURFACE_CELL_MM, Surface, boundary};
use crate::error::CamError;
use crate::toolpath::Toolpath;
use crate::warning::Warning;
use dc_geometry::{Point, Point3, intersection};
use dc_project::{FinishDirection, Project, SurfaceFinishOp};

/// How far a keep-down link may reach, in spacings.
pub(super) const LINK_REACH_IN_SPACINGS: f64 = 12.0;

/// Most curves one finish may cut.
pub(super) const MAX_CONTOURS: u64 = 100_000;

/// What bounds a Constant scallop's work.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limits {
    pub field_cells: u64,
    pub contours: u64,
    pub contour_points: u64,
    pub heights: u64,
    pub points: u64,
}

impl Limits {
    pub(super) const DEFAULT: Self = Self {
        field_cells: MAX_FIELD_CELLS,
        contours: MAX_CONTOURS,
        contour_points: MAX_CONTOUR_POINTS,
        heights: MAX_HEIGHTS,
        points: MAX_POINTS,
    };
}

/// A pass as it was cut.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Piece {
    pub first: usize,
    pub last: usize,
    pub closed: bool,
    pub level: u32,
}

fn not_built(op: &SurfaceFinishOp) -> CamError {
    CamError::SurfaceNotBuilt {
        op: op.id.clone(),
        name: op.name.clone(),
        kind: "Surface Finish with the Constant scallop strategy",
    }
}

pub(super) fn generate(
    project: &Project,
    op: &SurfaceFinishOp,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    traced(project, op, &Limits::DEFAULT).map(|(toolpath, warnings, _)| (toolpath, warnings))
}

pub(super) fn traced(
    project: &Project,
    op: &SurfaceFinishOp,
    limits: &Limits,
) -> Result<(Toolpath, Vec<Warning>, Vec<Piece>), CamError> {
    let _ = (project, limits);
    Err(not_built(op))
}

pub(super) fn asked_cell_of(project: &Project, op: &SurfaceFinishOp) -> Result<f64, CamError> {
    let _ = project;
    Err(not_built(op))
}

#[cfg(test)]
mod tests;
