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
//! boundary, on the stock) less what is protected there: everything
//! the models have at or above the level lowered by what is left above
//! them, seen from above, and the tabs still standing at that height.
//! A flat cutter is a cylinder from its tip up, so that is the models'
//! section at the lowered level, everything protected at a level above
//! (so nothing is cut under an overhang), and what the models have
//! between this level and the one above that neither section shows
//! ([`super::shadow`]). The Pocket code insets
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
//! - A level keeps out of what a model has between two levels: the
//!   plan of its down-looking faces there. Upstream protects its
//!   levels' sections alone, and a model wider between two levels than
//!   at either (a ball about its equator) is cut into, by up to
//!   `step² / (8 r)` where it is round. S24 does not allow it.
//! - A cutting move that descends is fed so that it falls no faster
//!   than the plunge rate (S26); upstream feeds every move alike.
//!
//! Y-up: everything here is areas, distances and heights, which do not
//! change with the frame. The direction of a ring is the Pocket code's
//! rule (`pocket::ring_is_ccw`), derived there for Y-up.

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

/// Two levels closer than this, mm, are one (upstream's `Z_TOLERANCE`).
const Z_TOLERANCE_MM: f64 = 1e-6;

/// How far a level's area is closed and opened again to drop slivers,
/// mm (upstream's `cleanupEpsilon`).
const CLEANUP_MM: f64 = 0.001;

/// A section over this part of the models' outline is the whole of it:
/// the outline is then what stays protected below (upstream's solid
/// floor). Not for heightmaps alone, whose sections are all there is.
const SOLID_FLOOR_FRACTION: f64 = 0.95;

/// How long a link that stays down may be, in step-overs (upstream's
/// `maxLinkDistance`).
const LINK_STEPOVERS: f64 = 1.5;

/// Most levels one operation may have, its step-downs and its flats'
/// together. Bounds the work a tiny step-down, or a model with a great
/// many flats at heights of their own, can cause: every level costs a
/// section, an area and a clearing plan.
pub(super) const MAX_LEVELS: usize = 10_000;

/// Why [`levels_of`] gives no levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LevelsRefused {
    /// The step-down is not a positive size.
    Step,
    /// There would be this many levels, more than [`MAX_LEVELS`].
    TooMany(usize),
}

/// A height a Surface Rough clears at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct RoughLevel {
    /// The height, mm above the stock bottom.
    pub z_mm: f64,
    /// Whether it is there for a flat of the model, and not only as a
    /// step down.
    pub flat: bool,
}

/// The levels of a rough from `top_mm` down to `floor_mm` in steps of
/// `step_down_mm`, highest first (design step 1): the top itself is not
/// a level and the floor always is, so the last step may be thin; and
/// each of `flats_mm`, the heights the model's flats ask for, that lies
/// below the top and not below the floor. Levels within
/// [`Z_TOLERANCE_MM`] are one, the lower; no level when the floor is not
/// below the top.
///
/// # Errors
///
/// [`LevelsRefused::Step`] when the step is not a positive size, and
/// [`LevelsRefused::TooMany`] when the levels, the flats' with the
/// steps', would be more than [`MAX_LEVELS`]. Nothing is left out to
/// come under the limit: a level not cut is material left standing.
pub(super) fn levels_of(
    top_mm: f64,
    floor_mm: f64,
    step_down_mm: f64,
    flats_mm: &[f64],
) -> Result<Vec<RoughLevel>, LevelsRefused> {
    if !(step_down_mm.is_finite() && step_down_mm > 0.0) {
        return Err(LevelsRefused::Step);
    }
    if !(top_mm.is_finite() && floor_mm.is_finite()) || floor_mm >= top_mm - Z_TOLERANCE_MM {
        return Ok(Vec::new());
    }
    // Before a level is made: a step of a millionth of the depth is
    // counted, not walked.
    let steps = ((top_mm - floor_mm) / step_down_mm).ceil();
    #[allow(clippy::cast_precision_loss, reason = "a small constant")]
    if steps > MAX_LEVELS as f64 {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "positive, and a count too large to hold is said as the largest"
        )]
        return Err(LevelsRefused::TooMany(steps.min(usize::MAX as f64) as usize));
    }
    let mut levels: Vec<RoughLevel> = Vec::new();
    let mut k = 1.0_f64;
    while top_mm - k * step_down_mm > floor_mm + Z_TOLERANCE_MM {
        levels.push(RoughLevel {
            z_mm: top_mm - k * step_down_mm,
            flat: false,
        });
        k += 1.0;
    }
    levels.push(RoughLevel {
        z_mm: floor_mm,
        flat: false,
    });
    levels.extend(
        flats_mm
            .iter()
            .filter(|z| z.is_finite() && **z >= floor_mm - 1e-9 && **z < top_mm - Z_TOLERANCE_MM)
            .map(|&z_mm| RoughLevel { z_mm, flat: true }),
    );
    levels.sort_by(|a, b| b.z_mm.total_cmp(&a.z_mm));
    let mut merged: Vec<RoughLevel> = Vec::with_capacity(levels.len());
    for level in levels {
        match merged.last_mut() {
            Some(last) if (last.z_mm - level.z_mm).abs() <= Z_TOLERANCE_MM => {
                last.z_mm = last.z_mm.min(level.z_mm).max(floor_mm);
                last.flat |= level.flat;
            }
            _ => merged.push(RoughLevel {
                z_mm: level.z_mm.max(floor_mm),
                flat: level.flat,
            }),
        }
    }
    // Counted once the flats are in and levels at one height are one:
    // the steps alone were within the limit, the flats may not be.
    if merged.len() > MAX_LEVELS {
        return Err(LevelsRefused::TooMany(merged.len()));
    }
    Ok(merged)
}

/// The heights of the flats of `surface`'s meshes that could hold a
/// cutter kept `clear_mm` from the model: every height at which the
/// level faces that look up together have an area of at least `π ·
/// clear_mm²` (upstream's `minMachinableFloorArea`: a necessary bound,
/// which a long sliver passes and the level's own inset then refuses).
/// Heights within [`Z_TOLERANCE_MM`] are one. A picture heightmap has
/// no flats; a contour heightmap's are its terraces, each height its
/// visible parts stand at with their area (contour heightmap addendum,
/// capability 175).
///
/// Changed from upstream, which counts every level face: one that
/// looks down (a model's own bottom, the underside of an overhang) is
/// no floor a cutter can stand on, and a level for it would be warned
/// of as a flat with no room. A mesh wound inside out so gets no level
/// for its flats, which leaves more for the finish and never less.
pub(super) fn flats_mm(surface: &Surface, clear_mm: f64) -> Vec<f64> {
    let mut faces: Vec<(f64, f64)> = Vec::new();
    for target in &surface.targets {
        if let Placed::Contour(terraces) = &target.placed {
            faces.extend(terraces.levels(Z_TOLERANCE_MM));
            continue;
        }
        let Placed::Mesh { mesh, .. } = &target.placed else {
            continue;
        };
        for [a, b, c] in mesh.corners() {
            if (a.z - b.z).abs() < Z_TOLERANCE_MM && (b.z - c.z).abs() < Z_TOLERANCE_MM {
                // Counter-clockwise seen from above: the face looks up.
                let doubled = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
                if doubled > 0.0 {
                    faces.push((a.z, doubled / 2.0));
                }
            }
        }
    }
    faces.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (z_mm, face_mm2) in faces {
        match merged.last_mut() {
            Some((last_mm, sum_mm2)) if (*last_mm - z_mm).abs() <= Z_TOLERANCE_MM => {
                *last_mm = last_mm.min(z_mm);
                *sum_mm2 += face_mm2;
            }
            _ => merged.push((z_mm, face_mm2)),
        }
    }
    let least_mm2 = std::f64::consts::PI * clear_mm * clear_mm;
    merged
        .into_iter()
        .filter(|(_, sum_mm2)| *sum_mm2 >= least_mm2)
        .map(|(z_mm, _)| z_mm)
        .collect()
}

/// What every level of an operation is cut with, checked before its
/// models are read.
struct Setup<'p> {
    project: &'p Project,
    tool: &'p Tool,
    rates: LapRates,
    radius_mm: f64,
    step_down_mm: f64,
    step_over_fraction: f64,
    stepover_mm: f64,
    thickness_mm: f64,
    safe_z_mm: f64,
    tolerance_mm: f64,
    entry_tool: EntryTool,
}

/// One level as it was cut, for the check on its moves.
struct CutLevel {
    /// The material the level may cut.
    allowed: Vec<Region>,
    /// Where the tool's centre may be at it.
    centres: Vec<Region>,
    /// Its blocks, in cut order.
    blocks: Vec<CutBlock>,
}

/// The toolpath of Surface Rough `op` on `project`; see
/// [`super::generate_surface_rough`].
pub(super) fn generate(
    project: &Project,
    op: &SurfaceRoughOp,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    rough(project, op).map_err(|e| e.for_op(&op.id))
}

/// The bottom and top of the instance `id` names, a target of surface
/// operation `op`, for the checks made before anything is read.
///
/// # Errors
///
/// When the instance or its definition is not in the project, or is a
/// shape and not a model.
pub(super) fn target_heights(
    project: &Project,
    op: &dc_project::OperationId,
    id: &InstanceId,
) -> Result<Option<(f64, f64)>, CamError> {
    let instance = project
        .instances
        .iter()
        .find(|i| &i.id == id)
        .ok_or_else(|| CamError::UnknownInstance {
            op: op.clone(),
            instance: id.clone(),
        })?;
    let definition = project
        .definitions
        .get(&instance.definition)
        .ok_or_else(|| CamError::UnknownDefinition {
            instance: instance.id.clone(),
            definition: instance.definition.clone(),
        })?;
    if definition.model.is_none() {
        return Err(CamError::SurfaceTarget {
            op: op.clone(),
            instance: id.clone(),
            problem: crate::error::SurfaceTargetProblem::NotModel,
        });
    }
    Ok(instance.z_bottom_mm.zip(instance.z_top_mm))
}

impl<'p> Setup<'p> {
    /// Checks `op` in `project`, in upstream's order where it has one:
    /// the targets, the tool, its rates and cutter, the step-over, the
    /// leaves, then the rest.
    fn of(project: &'p Project, op: &SurfaceRoughOp) -> Result<Self, CamError> {
        if op.targets.is_empty() {
            return Err(CamError::SurfaceNoTargets { op: op.id.clone() });
        }
        // The targets before the tool, in upstream's order.
        for target in &op.targets {
            target_heights(project, &op.id, target)?;
        }
        let tool = tool_of(project, &op.id, &op.tool)?;
        Self::with_tool(project, op, tool)
    }

    /// [`Setup::of`] with `tool` in place of the one `op` names, which
    /// need not be in the project: a bit a rest rough would be cut with
    /// (rest-rough spec, capability 246).
    fn with_tool(
        project: &'p Project,
        op: &SurfaceRoughOp,
        tool: &'p Tool,
    ) -> Result<Self, CamError> {
        if op.targets.is_empty() {
            return Err(CamError::SurfaceNoTargets { op: op.id.clone() });
        }
        let mut heights = Vec::with_capacity(op.targets.len());
        for target in &op.targets {
            heights.push((target, target_heights(project, &op.id, target)?));
        }
        let rates = rates_of(tool)?;
        if !matches!(tool.cutter, ToolKind::EndMill | ToolKind::BallNose) {
            return Err(CamError::SurfaceRoughCutter {
                op: op.id.clone(),
                tool: tool.name.clone(),
                tool_id: tool.id.clone(),
                cutter: tool.cutter.describe(),
            });
        }
        check_diameter(tool)?;
        let step_over_fraction = op
            .step_over_fraction
            .or(tool.step_over_fraction)
            .ok_or_else(|| CamError::MissingStepOver {
                op: op.id.clone(),
                tool: tool.name.clone(),
                tool_id: tool.id.clone(),
            })?;
        if !(step_over_fraction.is_finite()
            && step_over_fraction > 0.0
            && step_over_fraction <= 1.0)
        {
            return Err(CamError::InvalidStepOver {
                op: op.id.clone(),
                step_over_fraction,
            });
        }
        check_leave(&op.id, "leave_radial_mm", op.leave_radial_mm)?;
        check_leave(&op.id, "leave_axial_mm", op.leave_axial_mm)?;
        for (target, heights) in heights {
            if let Some((bottom_mm, top_mm)) = heights
                && op.leave_axial_mm > top_mm - bottom_mm + EPS_MM
            {
                return Err(CamError::SurfaceLeaveExceedsModel {
                    op: op.id.clone(),
                    instance: target.clone(),
                    leave_mm: op.leave_axial_mm,
                    height_mm: top_mm - bottom_mm,
                });
            }
        }
        check_safe_z(&op.id, op.safe_z_mm)?;
        if let ClearanceStrategy::Raster { angle_deg } = op.clearance
            && !(angle_deg.is_finite() && (0.0..180.0).contains(&angle_deg))
        {
            return Err(CamError::InvalidRasterAngle {
                op: op.id.clone(),
                angle_deg,
            });
        }
        entry::check(&op.id, &op.entry)?;
        let step_down_mm = context::step_down_mm(&op.id, op.step_down_mm, tool)?;
        if !(step_down_mm.is_finite() && step_down_mm > 0.0) {
            return Err(CamError::InvalidStepDown {
                op: op.id.clone(),
                step_down_mm,
            });
        }
        let thickness_mm = context::thickness_mm(project)?;
        Ok(Self {
            project,
            tool,
            rates,
            radius_mm: tool.diameter_mm / 2.0,
            step_down_mm,
            step_over_fraction,
            stepover_mm: tool.diameter_mm * step_over_fraction,
            thickness_mm,
            safe_z_mm: thickness_mm + op.safe_z_mm,
            tolerance_mm: project.flatten_tolerance_mm,
            entry_tool: EntryTool {
                diameter_mm: tool.diameter_mm,
                feed_mm_min: rates.feed_mm_min,
                plunge_mm_min: rates.plunge_mm_min,
                direction: op.direction,
                side: CutSide::Internal,
                quantum_mm: project
                    .post_processor
                    .decimal_places
                    .quantum_mm(project.display_units),
            },
        })
    }
}

/// [`generate`], before a defect it finds names `op`.
fn rough(project: &Project, op: &SurfaceRoughOp) -> Result<(Toolpath, Vec<Warning>), CamError> {
    // A rest rough cuts only what the rough it names left (`rest`).
    if op.rest_of.is_some() {
        return rest::rough(project, op);
    }
    let setup = Setup::of(project, op)?;
    let parts = parts_of(op);
    let whole = whole_of(project, op, &parts)?;
    let mut warnings = Vec::new();
    let mut entry_warnings = EntryWarnings::default();
    let mut blocks = Vec::new();
    let mut no_room = false;
    for part in &parts {
        let cut = cut_part(
            &setup,
            part,
            whole.as_ref(),
            &mut warnings,
            &mut entry_warnings,
        )?;
        // (A part whose floor leaves nothing has said so.)
        no_room |= cut.as_ref().is_some_and(Vec::is_empty);
        for level in cut.into_iter().flatten() {
            check_level(&setup, op, &level)?;
            blocks.extend(level.blocks);
        }
    }
    for warning in entry_warnings.into_warnings(&op.id) {
        push_once(&mut warnings, warning);
    }
    if blocks.is_empty() {
        // Nothing to cut is no error: a floor that leaves nothing has
        // said so, and a tool that fits at no level is said here, as a
        // Pocket with no room is (`pocket_no_room`). An error would
        // stop the export of every other operation.
        if no_room {
            push_once(
                &mut warnings,
                Warning::SurfaceNoRoom {
                    op: op.id.clone(),
                    tool: setup.tool.name.clone(),
                    tool_id: setup.tool.id.clone(),
                    diameter_mm: setup.tool.diameter_mm,
                    to_edge: op.boundary == dc_project::Boundary::ToModelEdge,
                },
            );
        }
        return Ok((Toolpath::default(), warnings));
    }

    let ctx = OpContext::new(
        project,
        &op.id,
        setup.tool,
        setup.rates,
        setup.thickness_mm,
        op.safe_z_mm,
    );
    let input = SequenceInput {
        stepover_mm: setup.stepover_mm,
        // The sequencer lets a link stay down for the diameter it is
        // given and a step-over; a rough's limit is a step-over and a
        // half (design step 5), and the diameter is read for nothing
        // else.
        tool_diameter_mm: (LINK_STEPOVERS - 1.0) * setup.stepover_mm,
        ..SequenceInput::new(&ctx, blocks)
    };
    let mut toolpath = sequence(&input)?;
    limit_descents(&mut toolpath, setup.rates);
    // The cutter stays on the stock: every level's area is cut from the
    // stock's own, so this fails only on a defect.
    ctx.check_on_stock(&toolpath, setup.radius_mm)?;
    Ok((toolpath, warnings))
}

/// The operations `op` is cut as (design step 4): by area, each target
/// apart, as an operation of its own that keeps out of the others, and
/// the sequencer takes the nearest next; by level, and with one target,
/// they are one surface cut a level at a time.
fn parts_of(op: &SurfaceRoughOp) -> Vec<SurfaceRoughOp> {
    if op.order == SurfaceOrder::ByArea && op.targets.len() > 1 {
        op.targets
            .iter()
            .map(|target| SurfaceRoughOp {
                targets: vec![target.clone()],
                ..op.clone()
            })
            .collect()
    } else {
        vec![op.clone()]
    }
}

/// The surface of all of `op`'s targets when it is cut in several
/// `parts`, for each part to keep above: a part keeps out of the other
/// targets' outlines as of any model it does not name, and beside a
/// heightmap target the surface continues at its edge's height (the
/// maintainer's decision of 2026-12-02), which no outline holds. `None`
/// for one part, whose own surface is all of it.
fn whole_of(
    project: &Project,
    op: &SurfaceRoughOp,
    parts: &[SurfaceRoughOp],
) -> Result<Option<Surface>, CamError> {
    if parts.len() > 1 {
        Surface::of_rough(project, op).map(Some)
    } else {
        Ok(None)
    }
}

/// What a Surface Rough may cut at one of its levels, worked out from
/// the project alone ([`surface_rough_areas`]).
#[derive(Debug, Clone, PartialEq)]
pub struct RoughArea {
    /// The level, mm above the stock bottom.
    pub z_mm: f64,
    /// What the cutter's whole body may be over at the level and
    /// above it, grown by what the operation leaves beside the models:
    /// the cutter's centre stays its radius and that leave inside
    /// every edge. Nested regions, as a Pocket's.
    pub regions: Vec<Region>,
    /// The same before the models and the tabs were taken off it: the
    /// operation's boundary at the level, on the stock, less the
    /// models it does not name. A cutter inside this and not inside
    /// `regions` is at the models; one outside it is in material the
    /// operation must keep.
    pub bounds: Vec<Region>,
}

/// Where Surface Rough `op` of `project` may cut, level by level, from
/// the project alone: the areas its generator clears, made the way it
/// makes them and before any path is laid in them. `dc-gcode`'s safety
/// pass holds the written program to these (S24, S25), as it holds a
/// Pocket's to its regions.
///
/// A cutter at a level's height, or anywhere above it, whose centre is
/// its radius and the radial leave inside a level's regions has no
/// part in the models (lowered by the axial leave), in a model the
/// operation does not name, in a shape it keeps out of, outside the
/// shapes it cuts within or the recess it stands in, in a tab still
/// standing at that height, or off the stock: a level's area has
/// everything protected at the levels above it taken off.
///
/// With several targets cut by area, each target's levels are listed in
/// turn. A level with nothing to clear is left out.
///
/// # Errors
///
/// As [`super::generate_surface_rough`], for whatever stops the levels
/// being made.
pub fn surface_rough_areas(
    project: &Project,
    op: &SurfaceRoughOp,
) -> Result<Vec<RoughArea>, CamError> {
    let areas = || -> Result<Vec<RoughArea>, CamError> {
        // A rest rough's own areas at its own levels (`rest`).
        if op.rest_of.is_some() {
            return rest::areas(project, op);
        }
        let setup = Setup::of(project, op)?;
        let parts = parts_of(op);
        let whole = whole_of(project, op, &parts)?;
        let mut all = Vec::new();
        for part in parts {
            let surface = Surface::of_rough(project, &part)?;
            if !surface.warnings().is_empty() {
                // A floor that leaves nothing: no level.
                continue;
            }
            let shape = shape_of(project, &part)?;
            for level in level_areas(&setup, &surface, whole.as_ref(), &part)? {
                if level.clearable.is_empty() {
                    continue;
                }
                let (regions, _) = nested(&level.clearable, &shape)?;
                all.push(RoughArea {
                    z_mm: level.level.z_mm,
                    regions,
                    bounds: level.bounds,
                });
            }
        }
        Ok(all)
    };
    areas().map_err(|e| e.for_op(&op.id))
}

/// One level of a Surface Rough as a cleanup after it reads it
/// (`super::cleanup`): the terraces it leaves are its levels' own areas,
/// made here and not again.
#[derive(Debug, Clone)]
pub(super) struct Terrace {
    /// The level, mm above the stock bottom.
    pub z_mm: f64,
    /// Whether the level is there for a flat of the models.
    pub flat: bool,
    /// Whether it is the operation's floor, its lowest level.
    pub lowest: bool,
    /// What the rough's cutter's body, grown by its radial leave, may be
    /// over at the level: [`RoughArea::regions`].
    pub clearable: Vec<Region>,
    /// The boundary at the level: [`RoughArea::bounds`].
    pub bounds: Vec<Region>,
    /// How far inside the true sections `clearable` was made, mm.
    pub deviation_mm: f64,
    /// What making the level's section had to say.
    pub warnings: Vec<Warning>,
    /// What each rest rough of the chain read reached at the level, its
    /// tool centers, and its clearance (its radius and radial leave),
    /// mm (rest-rough spec, capability 232); empty without one.
    pub reached: Vec<(Vec<Region>, f64)>,
}

/// The terraces of Surface Rough `op` of `project`, each part's levels
/// highest first, and the radius of its cutter, mm: what a cleanup
/// after it cleans. A part whose floor leaves nothing has none. A rest
/// rough's are its chain's first rough's, with what each rest reached
/// (capability 232).
///
/// # Errors
///
/// As [`surface_rough_areas`].
pub(super) fn terraces(
    project: &Project,
    op: &SurfaceRoughOp,
) -> Result<(Vec<Vec<Terrace>>, f64), CamError> {
    if op.rest_of.is_some() {
        return rest::terraces(project, op);
    }
    terraces_plain(project, op)
}

/// [`terraces`] of a rough that rests on none.
fn terraces_plain(
    project: &Project,
    op: &SurfaceRoughOp,
) -> Result<(Vec<Vec<Terrace>>, f64), CamError> {
    let setup = Setup::of(project, op)?;
    let rough_parts = parts_of(op);
    // The terraces are the rough's own levels: a part of a by-area
    // rough keeps above every target's sections, as it does when cut.
    let whole = whole_of(project, op, &rough_parts)?;
    let mut parts = Vec::new();
    for part in rough_parts {
        let surface = Surface::of_rough(project, &part)?;
        if !surface.warnings().is_empty() {
            continue;
        }
        let floor_mm = surface.floor_z_mm();
        let levels = level_areas(&setup, &surface, whole.as_ref(), &part)?;
        parts.push(
            levels
                .into_iter()
                .map(|area| Terrace {
                    z_mm: area.level.z_mm,
                    flat: area.level.flat,
                    lowest: (area.level.z_mm - floor_mm).abs() <= Z_TOLERANCE_MM,
                    clearable: area.clearable,
                    bounds: area.bounds,
                    deviation_mm: area.deviation_mm,
                    warnings: area.warnings,
                    reached: Vec::new(),
                })
                .collect(),
        );
    }
    Ok((parts, setup.radius_mm))
}

/// One level of a part before it is cut: its height, what it may clear,
/// and what its section's making has to say.
struct LevelArea {
    level: RoughLevel,
    /// What the cutter's body, grown by the radial leave, may be over.
    clearable: Vec<Region>,
    /// The boundary at the level, before the models were taken off.
    bounds: Vec<Region>,
    /// The most thinning has moved a section at this level or above,
    /// mm: `clearable` is that much inside the true sections.
    deviation_mm: f64,
    warnings: Vec<Warning>,
}

/// `warning` added to `warnings` unless it is there.
fn push_once(warnings: &mut Vec<Warning>, warning: Warning) {
    if !warnings.contains(&warning) {
        warnings.push(warning);
    }
}

/// S26: every straight cutting move of `toolpath` that goes down is fed
/// no faster than lets it fall at the plunge rate. The Pocket code's
/// plunges and entries already are; this holds whatever it is given.
fn limit_descents(toolpath: &mut Toolpath, rates: LapRates) {
    let mut from = None;
    for mv in &mut toolpath.moves {
        if let (Some(a), MoveKind::Linear, Some(feed_mm_min)) = (from, mv.kind, mv.feed_mm_min) {
            let limit = descent_feed_mm_min(a, mv.to, rates.feed_mm_min, rates.plunge_mm_min);
            mv.feed_mm_min = Some(feed_mm_min.min(limit));
        }
        from = Some(mv.to);
    }
}

/// Two areas as one.
fn joined(a: &[Region], b: &[Region]) -> Vec<Region> {
    if a.is_empty() {
        b.to_vec()
    } else if b.is_empty() {
        a.to_vec()
    } else {
        union(a, b, BOUNDARY_TOLERANCE_MM)
    }
}

/// How many corners the outlines of `regions` have.
fn corners(regions: &[Region]) -> usize {
    regions
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .map(|c| c.polyline().vertices().len())
        .sum()
}

/// What the whole of a rough's cutter may be over before the models are
/// taken off, mm, with the ring round the models `shift_mm` wider:
///
/// - *Around the model*: the models' outline grown by twice the radius
///   and the leave and a thousandth, the ring one pass wide (upstream's
///   envelope, which moves out by what thinning the sections cost).
/// - *The whole stock*: the stock.
/// - *Inside shapes*: the shapes to cut within, less those to keep out
///   of.
///
/// Less the models the operation does not name, and nothing off the
/// stock: the cutter's edge reaches the stock's edge and does not pass
/// it, as every operation's is held (the stock is taken `leave_mm`
/// wider, since the level's inset takes the leave off again and there
/// is nothing at the stock's edge to leave it on).
///
/// This is not [`Surface::domain`], which is where a cutter's centre may
/// be: the level code insets what it is given by the radius itself, and
/// what it then cuts is inside the domain.
fn body(
    surface: &Surface,
    footprint: &[Region],
    clear_mm: f64,
    leave_mm: f64,
    shift_mm: f64,
) -> Vec<Region> {
    let reach = &surface.reach;
    let on_stock = boundary::grown(&reach.stock, leave_mm);
    let mut area = match &reach.within {
        Some(within) if reach.keep_out.is_empty() => within.clone(),
        Some(within) => difference(within, &reach.keep_out, BOUNDARY_TOLERANCE_MM),
        None if reach.around_model => {
            boundary::grown(footprint, 2.0 * clear_mm + ROUGH_RING_SLACK_MM + shift_mm)
        }
        None => on_stock.clone(),
    };
    if !reach.neighbours.is_empty() && !area.is_empty() {
        area = difference(&area, &reach.neighbours, BOUNDARY_TOLERANCE_MM);
    }
    if area.is_empty() {
        return area;
    }
    intersection(&area, &on_stock, BOUNDARY_TOLERANCE_MM)
}

/// `regions` as [`plan_level`] takes them: nested from their own
/// outlines, every one named `shape`.
#[allow(clippy::type_complexity, reason = "the two lists plan_level takes")]
fn nested(
    regions: &[Region],
    shape: &ShapeRef,
) -> Result<(Vec<Region>, Vec<(ShapeRef, Contour)>), CamError> {
    let contours: Vec<Contour> = regions
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()).cloned())
        .collect();
    let shapes = contours
        .iter()
        .map(|c| (shape.clone(), c.clone()))
        .collect();
    let (regions, _) = nest(contours)?;
    Ok((regions, shapes))
}

/// `regions` nearest first from `from`, each next one the nearest to
/// where the one before was reached (upstream's `orderRegionsGreedy`,
/// by the outline's nearest point where upstream takes its first
/// corner); as given when the tool has been nowhere yet.
fn nearest_first(regions: Vec<Region>, from: Option<Point>) -> Vec<Region> {
    let Some(mut at) = from else {
        return regions;
    };
    let mut left = regions;
    let mut ordered = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let reach = |r: &Region| nearest_point(r.outer().polyline(), at);
        let pick = crate::sequence::nearest_of(left.iter().enumerate().map(|(i, r)| {
            let gap_mm = reach(r).map_or(f64::INFINITY, |n| n.gap_mm);
            (i, gap_mm)
        }))
        .unwrap_or(0);
        let region = left.remove(pick);
        if let Some(nearest) = reach(&region) {
            at = nearest.point;
        }
        ordered.push(region);
    }
    ordered
}

/// The levels of `part`, an operation on targets that are cut as one
/// surface, each with its blocks: design steps 1 to 3. `None` when its
/// floor leaves nothing to cut, which its surface has warned of.
fn cut_part(
    setup: &Setup<'_>,
    part: &SurfaceRoughOp,
    whole: Option<&Surface>,
    warnings: &mut Vec<Warning>,
    entry_warnings: &mut EntryWarnings,
) -> Result<Option<Vec<CutLevel>>, CamError> {
    let project = setup.project;
    let surface = Surface::of_rough(project, part)?;
    let had_no_depth = !surface.warnings().is_empty();
    for warning in surface.warnings() {
        push_once(warnings, warning.clone());
    }
    let lowest_mm = surface
        .targets
        .iter()
        .map(|t| t.z_bottom_mm)
        .fold(f64::INFINITY, f64::min);
    if lowest_mm < -EPS_MM {
        push_once(
            warnings,
            Warning::SurfaceBelowStock {
                op: part.id.clone(),
                by_mm: -lowest_mm,
            },
        );
    }
    if had_no_depth {
        return Ok(None);
    }
    let shape = shape_of(project, part)?;
    let radius_mm = setup.radius_mm;
    let settings = LevelSettings {
        op: &part.id,
        strategy: &part.clearance,
        // Upstream's rough cuts the ring along the walls first.
        wall: WallRings::First,
        direction: part.direction,
        entry: &part.entry,
        entry_tool: setup.entry_tool,
        step_over_fraction: setup.step_over_fraction,
        stepover_mm: setup.stepover_mm,
        radius_mm,
        stock_to_leave_mm: part.leave_radial_mm,
        tolerance_mm: setup.tolerance_mm,
        references: &[],
        left: None,
        relief_sites: false,
    };
    let mut cut = Vec::new();
    let mut anchor: Option<Point> = None;
    for LevelArea {
        level,
        clearable,
        warnings: said,
        ..
    } in level_areas(setup, &surface, whole, part)?
    {
        for warning in said {
            push_once(warnings, warning);
        }
        let mut was_cut = false;
        if !clearable.is_empty() {
            let (regions, shapes) = nested(&clearable, &shape)?;
            let regions = nearest_first(regions, anchor);
            let plan = plan_level(&settings, &regions, &shapes, &mut anchor)?;
            // Entries always start from safe Z: a level can reach where
            // no level above cut (upstream's `roughSurface.ts`).
            let at = Level {
                pass: cut.len(),
                z_mm: level.z_mm,
                descent_from_z_mm: setup.safe_z_mm,
            };
            let blocks = cut_level(&plan, at, setup.rates, entry_warnings);
            if !blocks.is_empty() {
                was_cut = true;
                cut.push(CutLevel {
                    allowed: plan.allowed,
                    centres: plan.centre_regions,
                    blocks,
                });
            }
        }
        if level.flat && !was_cut {
            push_once(
                warnings,
                Warning::SurfaceFloorCollapsed {
                    op: part.id.clone(),
                    z_mm: level.z_mm,
                },
            );
        }
    }
    // A ring round a model cut through the stock all the way round
    // frees it (`surface_frees_model`); a part that cut nothing frees
    // nothing.
    if !cut.is_empty() {
        for warning in surface.frees() {
            push_once(warnings, warning);
        }
    }
    Ok(Some(cut))
}

/// The levels of `part`, whose surface is `surface`, highest first,
/// each with what it may clear: design steps 1 and 2. Nothing here
/// lays a path, so the safety pass reads the same areas the generator
/// cuts ([`surface_rough_areas`]).
fn level_areas(
    setup: &Setup<'_>,
    surface: &Surface,
    whole: Option<&Surface>,
    part: &SurfaceRoughOp,
) -> Result<Vec<LevelArea>, CamError> {
    let levels = levels_for(setup, surface, part)?;
    level_areas_at(setup, surface, whole, part, levels)
}

/// The levels of `part`, whose surface is `surface`, highest first:
/// design step 1, its step-downs and its flats.
fn levels_for(
    setup: &Setup<'_>,
    surface: &Surface,
    part: &SurfaceRoughOp,
) -> Result<Vec<RoughLevel>, CamError> {
    let clear_mm = setup.radius_mm + part.leave_radial_mm;
    let flats: Vec<f64> = flats_mm(surface, clear_mm)
        .into_iter()
        .map(|z_mm| z_mm + part.leave_axial_mm)
        .collect();
    levels_of(
        surface.stock_top_z_mm(),
        surface.floor_z_mm(),
        setup.step_down_mm,
        &flats,
    )
    .map_err(|refused| match refused {
        LevelsRefused::Step => CamError::InvalidStepDown {
            op: part.id.clone(),
            step_down_mm: setup.step_down_mm,
        },
        LevelsRefused::TooMany(levels) => CamError::SurfaceTooManyLevels {
            op: part.id.clone(),
            levels,
            limit: MAX_LEVELS,
        },
    })
}

/// The areas of `part` at `levels`, highest first: design step 2 at
/// any levels, its own ([`level_areas`]) or a rest rough's.
fn level_areas_at(
    setup: &Setup<'_>,
    surface: &Surface,
    whole: Option<&Surface>,
    part: &SurfaceRoughOp,
    levels: Vec<RoughLevel>,
) -> Result<Vec<LevelArea>, CamError> {
    let radius_mm = setup.radius_mm;
    let clear_mm = radius_mm + part.leave_radial_mm;
    let thinning_mm = slice_decimation_tolerance_mm(radius_mm);
    let asked_mm = asked_cell_mm(radius_mm, setup.stepover_mm);
    let (sections, reduced) = surface.sections(asked_mm)?;
    // What each level keeps above: the part's own sections, and with
    // several parts all the operation's targets', so that a part never
    // cuts what another target's surface holds beside it.
    let guard = match whole {
        Some(whole) => Some(whole.sections(asked_mm)?.0),
        None => None,
    };
    let outline_mm2 = area_mm2(&surface.outline);
    let has_picture = surface
        .targets
        .iter()
        .any(|t| matches!(t.placed, Placed::Picture(_) | Placed::Contour(_)));
    // A heightmap is a height over every point: its section at a level
    // holds every section above, and nothing of it is under anything.
    let all_heightmaps = surface
        .targets
        .iter()
        .all(|t| matches!(t.placed, Placed::Picture(_) | Placed::Contour(_)));

    // Each tab's material, made once: a level reads it, and there may be
    // thousands of levels. In a stock cut from both sides, with several
    // parts, every target's tabs (`whole`'s, which hold each part's own):
    // a model's tab may cross the ring round another target, and is left
    // there too (S29: `holding` reads the operation as one surface).
    let standing = match whole {
        Some(whole) if setup.project.stock.sides.is_two() => &whole.tabs,
        _ => &surface.tabs,
    };
    let tabs: Vec<(f64, Vec<Region>)> = standing
        .iter()
        .map(|tab| (tab.top_z_mm, tab.column()))
        .collect();
    let mut out: Vec<LevelArea> = Vec::with_capacity(levels.len());
    // Everything protected at a level above: nothing below it is cut.
    let mut protected_above: Vec<Region> = Vec::new();
    // The most thinning has moved any section so far, which every level
    // from there down pays for.
    let mut deviation_mm = 0.0_f64;
    let mut reach: Option<(f64, Vec<Region>)> = None;
    // Every level's section, taken at the surface the tip must stay
    // above: the level lowered by what is left above the models.
    let mut level_sections = Vec::with_capacity(levels.len());
    // And what the meshes have between each level and the one above
    // (above the first, everything) that no section shows: the plan of
    // their down-looking faces there, exact and not thinned. With the
    // sections it is everything the models have at or above the level.
    let undersides = sections.undersides();
    let mut between = undersides.walk();
    let mut level_overhangs = Vec::with_capacity(levels.len());
    let mut guarded = Vec::with_capacity(if guard.is_some() { levels.len() } else { 0 });
    for level in &levels {
        let protection_z_mm = level.z_mm - part.leave_axial_mm;
        level_sections.push(sections.at(protection_z_mm, thinning_mm, ROUGH_SECTION_BUDGET)?);
        level_overhangs.push(between.down_to(protection_z_mm));
        if let Some(guard) = &guard {
            guarded.push(
                guard
                    .at(protection_z_mm, thinning_mm, ROUGH_SECTION_BUDGET)?
                    .regions,
            );
        }
    }
    let mut guarded = guarded.into_iter();
    // What the ring round the models is grown from. In a Pocket's
    // recess it is the models as they stand above the floor, every
    // level's section together, and not their stored outline: what of a
    // model is under the floor is stock, and must not widen the ring
    // into a pass over ground the model does not stand on (upstream's
    // `useModelFloorEnvelope`). With no section at all the outline
    // stands in.
    let pockets = &surface.reach.pockets;
    let in_recess = surface.reach.around_model && !pockets.is_empty();
    let standing: Vec<Region> = if in_recess {
        level_sections
            .iter()
            .map(|section| &section.regions)
            .chain(&level_overhangs)
            .fold(Vec::new(), |all, regions| joined(&all, regions))
    } else {
        Vec::new()
    };
    let in_recess = in_recess && !standing.is_empty();
    let footprint: &[Region] = if in_recess {
        &standing
    } else {
        &surface.outline
    };
    let mut first = true;
    for ((level, section), overhang) in levels.into_iter().zip(level_sections).zip(level_overhangs)
    {
        let mut said: Vec<Warning> = Vec::new();
        if std::mem::take(&mut first)
            && let Some(warning) = reduced.clone()
        {
            said.push(warning);
        }
        said.extend(section.warnings.iter().cloned());
        deviation_mm = deviation_mm.max(section.deviation_mm);
        if reach.as_ref().is_none_or(|(d, _)| *d < deviation_mm) {
            let area = body(
                surface,
                footprint,
                clear_mm,
                part.leave_radial_mm,
                2.0 * deviation_mm,
            );
            reach = Some((deviation_mm, area));
        }
        let envelope: &[Region] = reach.as_ref().map_or(&[], |(_, area)| area);
        // In a recess the ring is held to the Pockets whose floor the
        // level is at or above: each bounds its own area (upstream's
        // active subtracts).
        let bounded: Vec<Region>;
        let outline: &[Region] = if in_recess {
            let active = pockets
                .iter()
                .filter(|(floor_mm, _)| level.z_mm >= floor_mm - 1e-9)
                .fold(Vec::new(), |all, (_, area)| joined(&all, area));
            bounded = if active.is_empty() || envelope.is_empty() {
                Vec::new()
            } else {
                intersection(envelope, &active, BOUNDARY_TOLERANCE_MM)
            };
            &bounded
        } else {
            envelope
        };

        let mut protected = joined(&protected_above, &section.regions);
        if !overhang.is_empty() {
            protected = joined(&protected, &overhang);
        }
        let others = guarded.next().unwrap_or_default();
        if !others.is_empty() {
            protected = joined(&protected, &others);
            protected_above = joined(&protected_above, &others);
        }
        for (_, column) in tabs
            .iter()
            .filter(|(top_z_mm, _)| *top_z_mm > level.z_mm + Z_TOLERANCE_MM)
        {
            protected = joined(&protected, column);
        }
        let vertices = corners(&protected);
        if vertices > ROUGH_SECTION_BUDGET.most {
            return Err(CamError::SurfaceTooDense {
                op: part.id.clone(),
                z_mm: level.z_mm,
                vertices,
                budget: ROUGH_SECTION_BUDGET.most,
                model: sections.dense_model(),
            });
        }
        let clearable = if protected.is_empty() {
            outline.to_vec()
        } else {
            difference(outline, &protected, BOUNDARY_TOLERANCE_MM)
        };
        // Closing by a thousandth and the thinning's cost, then opening
        // by a thousandth, drops slivers and keeps the area inside what
        // the true sections allow.
        let clearable = boundary::grown(
            &boundary::inset(&clearable, CLEANUP_MM + deviation_mm),
            CLEANUP_MM,
        );
        out.push(LevelArea {
            level,
            clearable,
            bounds: outline.to_vec(),
            deviation_mm,
            warnings: said,
        });

        // What stays protected below. A section that is nearly the whole
        // outline is taken as the outline: the models' own section, not
        // the margin that continues beside them (at the meshes' rim, or
        // at a heightmap's edge), which is in every level's section
        // under it and is no part of the outline. A heightmap's own is
        // what of the section is inside the outline: weighed with its
        // margin, the first level of a hollow in a picture was "the
        // whole outline" and nothing was cut below it (the lake quick
        // start's rough, 2026-12-02 to 2026-12-06).
        if !section.regions.is_empty() {
            let standing_mm2 = section.models_mm2.unwrap_or_else(|| {
                if has_picture {
                    area_mm2(&intersection(
                        &section.regions,
                        &surface.outline,
                        BOUNDARY_TOLERANCE_MM,
                    ))
                } else {
                    area_mm2(&section.regions)
                }
            });
            // (In a recess the sections themselves are the footprint.)
            // Heightmaps alone have no solid floor: their sections are
            // all there is, and the rule only sealed a pit under a
            // twentieth of the outline below a step level above its
            // floor, which was then never cut (2026-12-11).
            let shadow = if !in_recess
                && !all_heightmaps
                && standing_mm2 > SOLID_FLOOR_FRACTION * outline_mm2
            {
                joined(&section.regions, &surface.outline)
            } else {
                section.regions
            };
            protected_above = joined(&protected_above, &shadow);
        }
        if !overhang.is_empty() {
            protected_above = joined(&protected_above, &overhang);
        }
    }
    Ok(out)
}

/// The shape a part's blocks are named after: its first target. Every
/// block of a part has it, so the sequencer keeps a part's levels in
/// order and takes parts nearest first.
fn shape_of(project: &Project, part: &SurfaceRoughOp) -> Result<ShapeRef, CamError> {
    let id = part
        .targets
        .first()
        .ok_or_else(|| CamError::SurfaceNoTargets {
            op: part.id.clone(),
        })?;
    let instance = project
        .instances
        .iter()
        .find(|i| &i.id == id)
        .ok_or_else(|| CamError::UnknownInstance {
            op: part.id.clone(),
            instance: id.clone(),
        })?;
    Ok(ShapeRef {
        instance: instance.id.clone(),
        instance_name: instance.name.clone(),
        profile: 0,
    })
}

/// S9 for one level, as a Pocket's passes are held: the cutter's
/// footprint along the level's cuts lies in the material the level may
/// cut, and the tool's centre on every ramp and helix in the level's
/// tool-centre area, where the whole cutter is in that material. A link
/// the sequencer adds between two blocks is held by its own rule, to the
/// area the two have cleared.
///
/// # Errors
///
/// [`CamError::OffMaterial`], which here is a defect: the level's paths
/// are laid out inside that area.
fn check_level(setup: &Setup<'_>, op: &SurfaceRoughOp, level: &CutLevel) -> Result<(), CamError> {
    let mut moves = Vec::new();
    for block in &level.blocks {
        let from = block.descent_from;
        moves.push(Move::rapid(dc_geometry::Point3::new(
            from.x,
            from.y,
            block.descent_from_z_mm,
        )));
        if block.descent.is_empty() {
            moves.push(Move::rapid(dc_geometry::Point3::new(
                block.entry.x,
                block.entry.y,
                block.entry_z_mm,
            )));
        }
        moves.extend(block.descent.iter().copied());
        moves.extend(block.cuts.iter().copied());
    }
    let toolpath = Toolpath { moves };
    let off_material = |area_mm2: f64| -> Result<(), CamError> {
        let shape = level
            .blocks
            .first()
            .map(|b| b.shape.clone())
            .ok_or_else(|| CamError::internal("a level with no block cuts outside its material"))?;
        Err(CamError::OffMaterial {
            op: op.id.clone(),
            shape,
            area_mm2,
        })
    };
    let tolerance_mm = setup.tolerance_mm;
    if let Some(index) = entry::first_descent_outside(&toolpath, &level.centres, tolerance_mm) {
        let stray = toolpath
            .moves
            .get(index.saturating_sub(1)..=index)
            .map(|pair| Toolpath {
                moves: pair.to_vec(),
            })
            .unwrap_or_default();
        return off_material(area_mm2(&footprint_at(
            &stray,
            setup.radius_mm,
            tolerance_mm,
        )));
    }
    let swept = footprint_at(
        &entry::without_descents(&toolpath),
        setup.radius_mm,
        tolerance_mm,
    );
    if swept.is_empty() {
        return Ok(());
    }
    let boundary_mm: f64 = level
        .allowed
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .map(|c| c.polyline().length_mm())
        .sum();
    let outside_mm2 = area_mm2(&difference(&swept, &level.allowed, tolerance_mm));
    if outside_mm2 <= (tolerance_mm + EPS_MM) * boundary_mm {
        Ok(())
    } else {
        off_material(outside_mm2)
    }
}

mod rest;
pub(super) use rest::root_of;
pub use rest::{PLACE_MIN_MM2, Unreached, rest_reach_share, surface_unreached};
pub use rest::{RestCentres, surface_rest_centres};

#[cfg(test)]
pub(super) mod tests;
