// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The glue-up and the flush-up
//! (`docs/specs/phase-7/both-ways-and-carved-inlay.md`, capabilities 211
//! and 212, S34; design addendum, "The glue-up and the flush-up").
//!
//! An Inlay on the model's surface divides the stock's programs at a
//! **glue-up**: the plug is glued into the pocket and its back sawn down
//! to the stock top. After it, over the plug's **footprint**
//! ([`footprint_of`]: the male's band edge taken back through `W⁻¹`),
//! the stock is solid to its top whatever was cut before (S34).
//!
//! The **flush-up** cuts that solid back to the relief's surface: the
//! relief's own enabled Surface Roughs and Surface Finishes before the
//! Inlay that name its models, each copied with its boundary *Inside
//! shapes* of the footprint grown by the relief finish cutter's
//! diameter ([`FlushUp::project`]), a Parallel finish's passes on the
//! original finish's lines ([`crate::surface::surface_finish_lines`]),
//! so they leave no seam. The rough treats the area as uncut stock to
//! the top, which over the plug it is.

use dc_geometry::{Polyline, Region, Transform};
use dc_project::{Board, Boundary, InlayOp, InstanceId, Operation, OperationId, Project};

use super::male::{add_shape, footprint_of};
use super::{finish_of, offset_regions};
use crate::context::tool_of;
use crate::error::CamError;
use crate::run::{RunLabel, ToolRun};
use crate::warning::Warning;

/// The id of the flush-up area's definition (with `d-`) and instance in
/// [`FlushUp::project`]: the finishes' area.
pub const FLUSH_AREA_ID: &str = "flush-area";

/// The id of the flush-up roughs' area in [`FlushUp::project`]: the
/// finishes' grown by the widest rough cutter's diameter, so a rough has
/// room beside the relief to take the plug's back down (as built in
/// slice 57; the design addendum bounds both by the finishes' area, where
/// a 1/4 in rough over a lens has no room at all and the finish would
/// cut the whole plug).
pub const FLUSH_ROUGH_AREA_ID: &str = "flush-rough-area";

/// The stock after the glue-up of an Inlay on the model's surface,
/// worked out once.
#[derive(Debug, Clone)]
pub struct FlushUp {
    /// The stock's project after the glue-up: the project, with the
    /// flush-up's area as a shape ([`FLUSH_AREA_ID`]) and the relief
    /// operations the flush-up copies bounded *Inside shapes* of it, each
    /// under its own id. Every other operation is as drawn.
    pub project: Project,
    /// The plug's footprint, on the stock ([`footprint_of`]).
    pub footprint: Vec<Region>,
    /// The flush-up's area: the footprint grown by the relief finish
    /// cutter's diameter. Its roughs' is that grown by the widest rough
    /// cutter's diameter ([`FLUSH_ROUGH_AREA_ID`]).
    pub area: Vec<Region>,
    /// The relief operations copied, in list order.
    pub copies: Vec<OperationId>,
}

/// The stock after the glue-up of Inlay `op` on the model's surface in
/// `project` (module docs).
///
/// # Errors
///
/// [`CamError::Internal`] for an Inlay on no surface;
/// [`CamError::InlaySurfaceNotCarved`] with no relief finish; what
/// [`footprint_of`], the finish's tool and the geometry refuse.
pub fn flush_of(project: &Project, op: &InlayOp) -> Result<FlushUp, CamError> {
    let surface = op
        .surface
        .as_ref()
        .ok_or_else(|| CamError::internal("a glue-up of an Inlay that is on no surface"))?;
    let footprint = footprint_of(project, op)?;
    let finish = finish_of(project, &op.id, &surface.models)?;
    let diameter_mm = tool_of(project, &finish.id, &finish.tool)?.diameter_mm;
    let area = offset_regions(&footprint, diameter_mm)?;
    let names_a_model = |targets: &[InstanceId]| targets.iter().any(|t| surface.models.contains(t));
    let index = project
        .operations
        .iter()
        .position(|o| o.id() == &op.id)
        .ok_or_else(|| CamError::UnknownOperation { op: op.id.clone() })?;
    let mut rough_mm: f64 = 0.0;
    for o in project.operations.iter().take(index) {
        if let Operation::SurfaceRough(r) = o
            && r.enabled
            && r.face == op.face
            && names_a_model(&r.targets)
        {
            rough_mm = rough_mm.max(tool_of(project, &r.id, &r.tool)?.diameter_mm);
        }
    }
    let rough_area = offset_regions(&area, rough_mm.max(diameter_mm))?;
    let mut after = project.clone();
    for (id, regions) in [(FLUSH_AREA_ID, &area), (FLUSH_ROUGH_AREA_ID, &rough_area)] {
        let outlines: Vec<Polyline> = regions
            .iter()
            .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
            .map(|c| c.polyline().clone())
            .collect();
        add_shape(&mut after, id, None, outlines, Transform::IDENTITY, None);
    }
    let index = after
        .operations
        .iter()
        .position(|o| o.id() == &op.id)
        .ok_or_else(|| CamError::UnknownOperation { op: op.id.clone() })?;
    let within = |id: &str| Boundary::Shapes {
        within: vec![InstanceId::new(id)],
        keep_out: Vec::new(),
    };
    let mut copies = Vec::new();
    for o in after.operations.iter_mut().take(index) {
        match o {
            Operation::SurfaceRough(r)
                if r.enabled && r.face == op.face && names_a_model(&r.targets) =>
            {
                r.boundary = within(FLUSH_ROUGH_AREA_ID);
                copies.push(r.id.clone());
            }
            Operation::SurfaceFinish(f)
                if f.enabled && f.face == op.face && names_a_model(&f.targets) =>
            {
                f.boundary = within(FLUSH_AREA_ID);
                copies.push(f.id.clone());
            }
            _ => {}
        }
    }
    Ok(FlushUp {
        project: after,
        footprint,
        area,
        copies,
    })
}

/// The flush-up of Inlay `op` on the model's surface in `project`: each
/// relief operation's copy ([`FlushUp::copies`]) generated on
/// [`FlushUp::project`], a [`RunLabel::FlushUp`] run on the stock, a
/// Parallel finish on its original's lines. Nothing when the Inlay's
/// Flush up is off, or it is on no surface.
///
/// # Errors
///
/// What [`flush_of`] and the surface generators refuse.
pub fn flush_up_runs(
    project: &Project,
    op: &InlayOp,
) -> Result<(Vec<ToolRun>, Vec<Warning>), CamError> {
    if !op.surface.as_ref().is_some_and(|s| s.flush_up) {
        return Ok((Vec::new(), Vec::new()));
    }
    let flush = flush_of(project, op)?;
    let mut runs = Vec::new();
    let mut warnings = Vec::new();
    for id in &flush.copies {
        let copy = flush.project.operations.iter().find(|o| o.id() == id);
        let (toolpath, tool, more) = match copy {
            Some(Operation::SurfaceRough(rough)) => {
                let (toolpath, more) =
                    crate::surface::generate_surface_rough(&flush.project, rough)?;
                (toolpath, rough.tool.clone(), more)
            }
            Some(Operation::SurfaceFinish(finish)) => {
                // The original's lines, read from the project as drawn.
                let original = project.operations.iter().find_map(|o| match o {
                    Operation::SurfaceFinish(f) if &f.id == id => Some(f),
                    _ => None,
                });
                let original =
                    original.ok_or_else(|| CamError::internal("a flushed finish is gone"))?;
                let lines = crate::surface::surface_finish_lines(project, original)?;
                let (toolpath, more) = crate::surface::generate_surface_finish_on(
                    &flush.project,
                    finish,
                    lines.as_ref(),
                )?;
                (toolpath, finish.tool.clone(), more)
            }
            _ => return Err(CamError::internal("a copied relief operation is gone")),
        };
        for w in more {
            if !warnings.contains(&w) {
                warnings.push(w);
            }
        }
        runs.push(ToolRun {
            label: RunLabel::FlushUp(id.clone()),
            tool,
            toolpath,
            board: Board::Female,
        });
    }
    Ok((runs, warnings))
}
