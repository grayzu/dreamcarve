// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/surfaceStepdown3d.ts (resolve3DSurfaceStepdown:
//   the levels, the flats, the envelope, the per-level clearable area
//   and the shadow of the levels above)
//   src/engine/toolpaths/roughSurface.ts (the order of regions, entries
//   from safe Z, the limit on a link that stays down, the machining
//   order)

//! Surface Rough (`docs/specs/phase-7/design.md`, "Surface Rough"): the
//! stock over and round the models cleared in levels, each level a flat
//! area cut at one Z by the Pocket code ([`crate::pocket::level`]).
//!
//! A level's area is what the cutter's whole body may be over (the
//! boundary, on the stock) less what is protected there: the models'
//! section at the level lowered by what is left above them, everything
//! protected at a level above (so nothing is cut under an overhang),
//! and the tabs still standing at that height. The Pocket code insets
//! it by the tool's radius and what is left beside the models, so the
//! cutter's edge stays that far from the models at and above the level,
//! and everything of the models below it is at least the axial leave
//! under the cutter (S24).
//!
//! Changed from upstream:
//! - The clearing is DreamCarve's Pocket code a level at a time, not
//!   upstream's own; seeded offset, trochoidal and the corner options
//!   are not taken.
//! - The levels start at the stock top, never above it: nothing above
//!   the stock is material. Upstream starts at the higher of the stock
//!   and the model.
//! - There are no add and subtract features. A Pocket round the models
//!   raises the floor ([`Surface::floor_z_mm`]); the boundary's shapes
//!   and the stock's own edge bound every level; a model the operation
//!   does not name is kept out of by its whole outline at every level,
//!   where upstream takes its section level by level.
//! - The level's budget of corners counts the protected area as it is
//!   used, joined, where upstream sums its parts before joining them.
//! - A cutting move that descends is fed so that it falls no faster
//!   than the plunge rate (S26); upstream feeds every move alike.
//!
//! Y-up: everything here is areas, distances and heights, which do not
//! change with the frame. The direction of a ring is the Pocket code's
//! rule (`pocket::ring_is_ccw`), derived there for Y-up.

#![allow(unused_imports, dead_code)] // the generator follows its tests

use super::boundary::{self, BOUNDARY_TOLERANCE_MM, Placed, ROUGH_RING_SLACK_MM};
use super::{
    ROUGH_SECTION_BUDGET, Surface, asked_cell_mm, check_leave, descent_feed_mm_min,
    slice_decimation_tolerance_mm,
};
use crate::block::CutBlock;
use crate::context::{self, OpContext, check_diameter, check_safe_z, rates_of, tool_of};
use crate::entry::{self, CutSide, EntryTool, EntryWarnings};
use crate::error::{CamError, ShapeRef};
use crate::footprint::footprint_at;
use crate::pocket::level::{Level, LevelSettings, cut_level, plan_level};
use crate::pocket::rings::WallRings;
use crate::sequence::{SequenceInput, sequence};
use crate::tabs::LapRates;
use crate::toolpath::{Move, MoveKind, Toolpath};
use crate::warning::Warning;
use dc_geometry::{
    Contour, EPS_MM, Point, Region, area_mm2, difference, intersection, nearest_point, nest, union,
};
use dc_project::{
    ClearanceStrategy, InstanceId, Project, SurfaceOrder, SurfaceRoughOp, Tool, ToolKind,
};

/// A height a Surface Rough clears at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct RoughLevel {
    /// The height, mm above the stock bottom.
    pub z_mm: f64,
    /// Whether it is there for a flat of the model.
    pub flat: bool,
}

/// Not built yet.
pub(super) fn levels_of(
    _top_mm: f64,
    _floor_mm: f64,
    _step_down_mm: f64,
    _flats_mm: &[f64],
) -> Option<Vec<RoughLevel>> {
    None
}

/// Not built yet.
pub(super) fn flats_mm(_surface: &Surface, _clear_mm: f64) -> Vec<f64> {
    Vec::new()
}

/// Not built yet: always [`CamError::SurfaceNotBuilt`].
pub(super) fn generate(
    _project: &Project,
    op: &SurfaceRoughOp,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    Err(CamError::SurfaceNotBuilt {
        op: op.id.clone(),
        name: op.name.clone(),
        kind: "Surface Rough",
    })
}

#[cfg(test)]
mod tests;
