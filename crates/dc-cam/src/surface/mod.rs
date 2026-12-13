// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The surface: what the two surface operations cut, and the two
//! questions every strategy asks of it (`docs/specs/phase-7/design.md`,
//! "Data model → dc-cam" and "Algorithms"): the height grid under a
//! cutter ([`Surface::grid`], [`drop_tip_mm`]; for a finish, as finely
//! as its cut is held, [`Surface::refined`]) and the models' section
//! at a level ([`Surface::sections`]). With them come where the cutter
//! may go ([`Surface::domain`]), how low ([`Surface::floor_at`]), what
//! it must leave standing ([`Kept`]), and the feed of a move that goes
//! down ([`descent_feed_mm_min`]).
//!
//! [`Surface`] is public because three things must build the same one:
//! the generators here, `dc-gcode`'s safety pass, which rebuilds it from
//! the project and holds the written program to it (S23 to S25), and
//! `dc-job`'s design surface for the simulation. It is made from the
//! project alone, never from another operation's toolpath.
//!
//! Surface Rough is cut by the `rough` module, and Surface Finish's
//! Parallel strategy by `parallel`, every move of it held above what
//! [`Refined`] finds along it, and only where its slope range lets it
//! cut when it sets one ([`SlopeDomain`]); its Waterline strategy by
//! `waterline`, rings at levels held to the same surface; its Constant
//! scallop strategy by `constant_scallop`, the curves of a distance
//! field along the surface (`field`), held to it too. Any of them may
//! begin with the cleanup after roughing (`cleanup`): a pass along the
//! walls and over the floors of the terraces a Surface Rough left, held
//! to the same surface.
//!
//! **Two sides.** A surface operation of a project cut from two sides
//! is given its side's view ([`dc_project::Project::on_side`]): the
//! stock as it lies with that side up, the model seen from that side,
//! every operation on the top. Nothing here knows which face is up. One
//! thing is read of the stock's two sides: with the boundary *To the
//! model's edge* the surface beside the models continues at their edge
//! line less *Past the edge line*, where a project with one side has
//! their rim ([`Surface::continued_at`]; the `rim` module says what the
//! edge line is).
//!
//! Frames: project space, Y-up, Z-up, millimetres, Z = 0 at the stock's
//! bottom (ADR-0001). The files ported from PureCutCNC say what was
//! re-derived for Y-up; most of this is distances and heights, which do
//! not change.

mod boundary;
mod cleanup;
mod constant_scallop;
mod drop;
mod feed;
mod field;
mod heights;
mod held;
mod kept;
mod parallel;
mod refined;
mod rim;
mod rough;
pub mod scallop;
mod section;
mod shadow;
mod slice;
mod slope;
mod tip;
mod waterline;

pub use boundary::model_tab::{ModelTabBody, bodies as model_tab_bodies};
pub use drop::{
    MAX_SURFACE_CELLS, MIN_SURFACE_CELL_MM, asked_cell_mm, drop_tip_mm, limited_cell_mm,
};
pub use feed::descent_feed_mm_min;
pub use held::{Beside, HOLD_LEAST_MM, Held, Holding, ONE_PLACE_SHARE, Part, holding, loose_parts};
pub use kept::{KEPT_CONTACT_TOLERANCE_MM, Kept, KeptRun};
pub use parallel::PassLines;
pub use refined::{FINE_CELL_MM, MAX_TILES_HELD, Refined};
pub use rough::{
    PLACE_MIN_MM2, RestCentres, RoughArea, Unreached, rest_reach_share, surface_rest_centres,
    surface_rough_areas, surface_unreached,
};
pub use section::{
    ROUGH_SECTION_BUDGET, Section, SectionBudget, Sections, WATERLINE_SECTION_BUDGET,
    slice_decimation_tolerance_mm,
};
pub use slice::{MAX_STITCHED_CHAINS, Slice, SliceIndex};
pub use slope::{MAX_SLOPE_RECTANGLES, SlopeDomain, SlopeRange};
pub use tip::Tip;
pub use waterline::scallop_step_down_mm;

use crate::context::{check_diameter, thickness_mm, tool_of};
use crate::{CamError, Toolpath, Warning};
use boundary::{Bounds, Cut, Placed, TabFootprint, Target};
use dc_geometry::{EPS_MM, HeightGrid, Point, Rect, Region, TriMesh};
use dc_project::{
    Boundary, InstanceId, OperationId, Project, SurfaceFinishOp, SurfaceRoughOp, Tool, ToolKind,
    Turn,
};

/// The toolpath of Surface Rough `op` on `project`, in project space
/// (Y-up, mm, stock bottom at Z = 0, safe Z at `thickness +
/// op.safe_z_mm`): the stock over and round its models cleared in
/// levels from the stock top down to the operation's floor, each level
/// by the Pocket code, leaving the models standing with what the
/// operation leaves on them (`docs/specs/phase-7/design.md`, "Surface
/// Rough"). What cannot be cut as asked is skipped with a [`Warning`]:
/// a tool that fits at no level cuts nothing, with
/// [`Warning::SurfaceNoRoom`].
///
/// # Errors
///
/// No toolpath is returned when:
/// - it names no target, or one that is not a model that can be read
///   and placed ([`CamError::SurfaceNoTargets`],
///   [`CamError::SurfaceTarget`]);
/// - the tool is not in the project, lacks its feed or plunge rate
///   ([`CamError::MissingFeed`]: none is ever invented), or is neither
///   an end mill nor a ball nose ([`CamError::SurfaceRoughCutter`]);
/// - the step-over, a leave, the safe Z, the raster angle, the entry
///   or the step-down is unset or out of range, or it leaves more above
///   a model than the model is high;
/// - the boundary leaves nowhere to cut
///   ([`CamError::SurfaceEmptyBoundary`]);
/// - a level's outlines have more corners than can be worked with
///   ([`CamError::SurfaceTooDense`]);
/// - the cutter would leave the stock or a level's own material, which
///   is a defect ([`CamError::OffStock`], [`CamError::OffMaterial`]);
/// - it is on the bottom side and was not given as its side's view has
///   it ([`CamError::NotASideView`]), or, in a project cut from two
///   sides, it cuts round a model with a tab it cannot leave standing
///   ([`CamError::SurfaceModelTab`]).
#[must_use = "the toolpath is the whole point"]
pub fn generate_surface_rough(
    project: &Project,
    op: &SurfaceRoughOp,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    crate::context::from_above(&op.id, op.face)?;
    rough::generate(project, op)
}

/// The toolpath of Surface Finish `op` on `project`, in project space
/// (Y-up, mm, stock bottom at Z = 0, safe Z at `thickness +
/// op.safe_z_mm`): with the Parallel strategy, straight passes at
/// `op.angle_deg`, counter-clockwise from +X, a spacing apart, each
/// following the models with the tool's own shape and what the
/// operation leaves on them (`docs/specs/phase-7/design.md`, "Surface
/// Finish: Parallel"); with the Waterline strategy, rings round the
/// models at levels a step-down apart, at their flats and top, with
/// rings added where the surface is shallow when `adaptive` is set
/// (`waterline.rs` says how); with the Constant scallop strategy,
/// passes a spacing apart along the surface, so the ridges between them
/// are as high on a slope as on a flat (`constant_scallop.rs` says
/// how). With a cleanup after roughing (`cleanup`), the toolpath begins
/// with a pass along the walls and over the floors of the terraces the
/// nearest Surface Rough before it left, each at its final level
/// (`cleanup.rs` says how). With a slope range (`slope_min_deg`,
/// `slope_max_deg`) a pass is cut only where the cutter's path over the
/// surface is that steep, and a range no surface is in cuts nothing,
/// with [`Warning::SurfaceSlopeEmpty`]. No cutting point is below the
/// operation's floor or the stock's bottom (S23), no part of the cutter
/// is in a model (S24) or in material it must keep (S25), and every
/// move that goes down is fed so it falls no faster than the plunge
/// rate (S26).
///
/// # Errors
///
/// No toolpath is returned when:
/// - its cleanup asks for a pass its tool cannot cut
///   ([`CamError::SurfaceCleanupCutter`]); a Waterline or a Constant scallop is set to cut
///   both ways ([`CamError::SurfaceRingDirection`],
///   [`CamError::SurfaceScallopDirection`]), or a Waterline has no
///   step-down where its scallop height does not set one;
/// - a Constant scallop's spacing is finer than its surface can be
///   sampled ([`CamError::ScallopSpacingTooFine`]);
/// - its slope range is not one ([`CamError::SurfaceSlopeInvalid`]), or
///   picks out too many separate patches
///   ([`CamError::SurfaceSlopeTooComplex`]);
/// - it names no target, or one that is not a model that can be read
///   and placed ([`CamError::SurfaceNoTargets`],
///   [`CamError::SurfaceTarget`]);
/// - the tool is not in the project, lacks its feed or plunge rate
///   ([`CamError::MissingFeed`]: none is ever invented), or is a drill,
///   an engraving bit or a tapered ball nose with a value unset
///   ([`CamError::SurfaceCutter`]);
/// - the scallop height is 0 or less or not below the radius of the
///   tool's ball ([`CamError::SurfaceScallopOutOfRange`]), or the
///   stepover that spaces the passes is unset or out of range;
/// - the leave is negative or more than a model is high, or the safe Z
///   or the angle is not usable;
/// - the boundary leaves nowhere to cut on the stock
///   ([`CamError::SurfaceEmptyBoundary`]);
/// - it would take more passes, points or samples than one operation
///   may ([`CamError::SurfaceTooFine`]; a Constant scallop also more
///   cells of its field, curves or points of them), or a Waterline more levels
///   ([`CamError::SurfaceTooManyLevels`]) or a level with more corners
///   ([`CamError::SurfaceTooDense`]);
/// - it is on the bottom side and was not given as its side's view has
///   it ([`CamError::NotASideView`]), or, in a project cut from two
///   sides, it cuts round a model with a tab it cannot leave standing
///   ([`CamError::SurfaceModelTab`]).
#[must_use = "the toolpath is the whole point"]
pub fn generate_surface_finish(
    project: &Project,
    op: &SurfaceFinishOp,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    generate_surface_finish_on(project, op, None)
}

/// The lines Parallel Surface Finish `op` of `project` lays its passes
/// on, for [`generate_surface_finish_on`]; `None` for another strategy.
///
/// # Errors
///
/// What making its surface refuses.
pub fn surface_finish_lines(
    project: &Project,
    op: &SurfaceFinishOp,
) -> Result<Option<PassLines>, CamError> {
    parallel::pass_lines(project, op).map_err(|e| e.for_op(&op.id))
}

/// [`generate_surface_finish`], a Parallel finish's passes laid on
/// `lines` when they are given ([`surface_finish_lines`] of another
/// finish at the same angle): the flush-up's finish keeps the original
/// finish's lines (carved-inlay addendum, capability 211).
///
/// # Errors
///
/// As [`generate_surface_finish`].
pub fn generate_surface_finish_on(
    project: &Project,
    op: &SurfaceFinishOp,
    lines: Option<&PassLines>,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    crate::context::from_above(&op.id, op.face)?;
    let (passes, mut warnings) = match op.strategy {
        // A Waterline's surface is the same with or without the cleanup
        // (`cleanup::beyond_mm`), which it is not given.
        dc_project::FinishStrategy::Waterline => {
            waterline::generate(project, &cleanup::without(op))
        }
        dc_project::FinishStrategy::ConstantScallop => constant_scallop::generate(project, op),
        dc_project::FinishStrategy::Parallel => parallel::generate_on_lines(project, op, lines),
    }?;
    if cleanup::asked(op).is_none() {
        return Ok((passes, warnings));
    }
    // The cleanup first, on the surface the strategy was cut on.
    let (cleaned, said) = cleanup::generate(project, op, surface_finish_cell_mm(project, op)?)?;
    for warning in said {
        if !warnings.contains(&warning) {
            warnings.push(warning);
        }
    }
    let mut moves = cleaned.moves;
    moves.extend(passes.moves);
    Ok((Toolpath { moves }, warnings))
}

/// How far apart, at most, the points are that a Parallel finish reads
/// its surface at along a pass, mm: each point of a pass is as high as
/// the cutter must be anywhere on the step either side of it.
pub const FINISH_STEP_MM: f64 = parallel::FOLLOW_STEP_MM;

/// The cell Surface Finish `op` of `project` asks its surface for, mm:
/// `surface.refined(surface_finish_cell_mm(project, op)?)` is the
/// surface its generator dropped its cutter on, and every cutting
/// point of its toolpath is at or above [`Refined::drop_mm`] there plus
/// what the operation leaves. `dc-gcode`'s safety pass holds the
/// written program to the same surface (S24).
///
/// # Errors
///
/// As [`generate_surface_finish`], for what is refused before the
/// surface is made: a strategy or an option that is not built, a tool
/// with no shape or no rates, a scallop height or a stepover out of
/// range.
pub fn surface_finish_cell_mm(project: &Project, op: &SurfaceFinishOp) -> Result<f64, CamError> {
    match op.strategy {
        dc_project::FinishStrategy::Waterline => {
            waterline::asked_cell_of(project, &cleanup::without(op))
        }
        dc_project::FinishStrategy::ConstantScallop => constant_scallop::asked_cell_of(project, op),
        dc_project::FinishStrategy::Parallel => parallel::asked_cell_of(project, op),
    }
}

/// The most slack [`Surface::domain_holds`] gives, mm.
pub const DOMAIN_REACH_MM: f64 = 0.1;

/// The shortest stretch [`Surface::domain_holds_along`] halves, mm: one
/// whose middle is held is held, the rest being rounding.
const ALONG_LEAST_MM: f64 = 1e-6;

/// What a surface operation cuts: its models placed on the stock as one
/// surface, where its cutter's centre may be, its floor, and what it
/// must leave standing. Project space, millimetres, Z from the stock's
/// bottom.
#[derive(Debug, Clone)]
pub struct Surface {
    op: OperationId,
    targets: Vec<Target>,
    /// The mesh targets as one mesh, for the height grid; `None` when
    /// every target is a heightmap.
    mesh: Option<TriMesh>,
    tip: Tip,
    /// The targets' outlines, united.
    outline: Vec<Region>,
    /// The mesh targets' rim, which the surface continues at outside
    /// the outline: for the boundary *To the model's edge* alone.
    rim: Option<rim::Rim>,
    /// *Past the edge line*, mm, when the surface continues outside the
    /// outline at the models' edge line and not at their rim: for the
    /// boundary *To the model's edge* in a project cut from two sides.
    /// `None` with one side and for every other boundary.
    past_edge_mm: Option<f64>,
    domain: Vec<Region>,
    /// The domain's edges, for [`Surface::domain_holds`]; `None` for a
    /// domain that encloses nothing.
    domain_edges: Option<kept::Outline>,
    /// The box round the domain, grown by the cutter's radius: every
    /// point the cutter can be over.
    area: Rect,
    floor_z_mm: f64,
    stock_top_z_mm: f64,
    model_top_z_mm: f64,
    kept: Kept,
    tabs: Vec<TabFootprint>,
    warnings: Vec<Warning>,
    /// What a Surface Rough makes its levels from.
    reach: Reach,
    /// How far from the models' sides the cutter's centre runs, mm: its
    /// radius and what the operation leaves beside the models.
    beside_mm: f64,
    /// What a rough leaves above the models, mm, and so above the
    /// surface continued beside them; 0 for a finish.
    leave_above_mm: f64,
    /// Whether the boundary is *To the model's edge*.
    to_edge: bool,
}

/// The areas a surface's domain was made from, before the cutter's
/// radius was taken off them: what a Surface Rough, which insets every
/// level by its radius itself, cuts its levels from.
#[derive(Debug, Clone)]
struct Reach {
    /// The stock seen from above.
    stock: Vec<Region>,
    /// The outlines of the models the operation does not name, united.
    neighbours: Vec<Region>,
    /// The shapes to keep out of.
    keep_out: Vec<Region>,
    /// The shapes to cut within, when the boundary names any.
    within: Option<Vec<Region>>,
    /// Whether the boundary is *Around the model*.
    around_model: bool,
    /// The enabled Pockets whose area contains every target's outline,
    /// each as its floor, mm above the stock bottom, and its area.
    pockets: Vec<(f64, Vec<Region>)>,
}

/// What of an operation a surface is made from.
struct Asked<'a> {
    op: &'a OperationId,
    targets: &'a [InstanceId],
    boundary: &'a Boundary,
    cut: Cut,
    tip: Tip,
    /// What is left beside the models and what is kept out of, mm.
    leave_beside_mm: f64,
    /// What the floor is raised by, mm.
    leave_above_floor_mm: f64,
    /// How far past the cutter's radius round the models a finish
    /// *Around the model* reaches, mm: a Waterline's rings stand off the
    /// models' walls ([`waterline::beyond_mm`]).
    beyond_mm: f64,
    /// *Past the edge line*, mm: read with the boundary *To the model's
    /// edge* in a project cut from two sides, and nowhere else.
    past_edge_mm: f64,
}

/// Checks that `leave_mm`, the `field` of operation `op`, is 0 or more.
fn check_leave(op: &OperationId, field: &'static str, leave_mm: f64) -> Result<(), CamError> {
    if leave_mm.is_finite() && leave_mm >= 0.0 {
        Ok(())
    } else {
        Err(CamError::SurfaceLeave {
            op: op.clone(),
            field,
            leave_mm,
        })
    }
}

impl Surface {
    /// The surface of Surface Rough `op` in `project`.
    ///
    /// A rough clears each level with a flat cutter's footprint, so its
    /// [`Surface::tip`] is flat whatever its cutter: a ball nose of the
    /// same radius is inside it. Its domain is wide enough for the
    /// finish that follows, and its floor is raised by what it leaves
    /// above the models.
    ///
    /// # Errors
    ///
    /// As [`Surface::of_finish`]; and [`CamError::SurfaceRoughCutter`]
    /// for a tool that is neither an end mill nor a ball nose.
    pub fn of_rough(project: &Project, op: &SurfaceRoughOp) -> Result<Self, CamError> {
        let tool = tool_of(project, &op.id, &op.tool)?;
        Self::of_rough_with(project, op, tool)
    }

    /// [`Surface::of_rough`] cut with `tool` in place of the one `op`
    /// names, which need not be in the project (rest-rough spec,
    /// capability 246).
    ///
    /// # Errors
    ///
    /// As [`Surface::of_rough`].
    pub(crate) fn of_rough_with(
        project: &Project,
        op: &SurfaceRoughOp,
        tool: &Tool,
    ) -> Result<Self, CamError> {
        if !matches!(tool.cutter, ToolKind::EndMill | ToolKind::BallNose) {
            return Err(CamError::SurfaceRoughCutter {
                op: op.id.clone(),
                tool: tool.name.clone(),
                tool_id: tool.id.clone(),
                cutter: tool.cutter.describe(),
            });
        }
        check_diameter(tool)?;
        check_leave(&op.id, "leave_radial_mm", op.leave_radial_mm)?;
        check_leave(&op.id, "leave_axial_mm", op.leave_axial_mm)?;
        Self::build(
            project,
            &Asked {
                op: &op.id,
                targets: &op.targets,
                boundary: &op.boundary,
                cut: Cut::Rough,
                tip: Tip::flat(tool.diameter_mm / 2.0),
                leave_beside_mm: op.leave_radial_mm,
                leave_above_floor_mm: op.leave_axial_mm,
                beyond_mm: 0.0,
                past_edge_mm: op.past_edge_mm,
            },
        )
        .map_err(|e| e.for_op(&op.id))
    }

    /// The surface of Surface Finish `op` in `project`, for its tool's
    /// true shape.
    ///
    /// # Errors
    ///
    /// No surface is made when:
    /// - the tool, a target, its definition or a boundary shape is not
    ///   in the project;
    /// - the tool cannot cut a surface ([`Tip::of`]), or the stock has
    ///   no thickness;
    /// - a leave is negative ([`CamError::SurfaceLeave`]);
    /// - there is no target ([`CamError::SurfaceNoTargets`]), or one is
    ///   not a model that can be read and placed with a height
    ///   ([`CamError::SurfaceTarget`]);
    /// - an outline cannot be placed, or a boundary shape is open
    ///   ([`CamError::InvalidTarget`]);
    /// - the boundary leaves the cutter nowhere to go
    ///   ([`CamError::SurfaceEmptyBoundary`]);
    /// - *Past the edge line* is read and is not a number
    ///   ([`CamError::SurfacePastEdge`]);
    /// - in a project cut from two sides, a target has a tab that cannot
    ///   be left standing ([`CamError::SurfaceModelTab`]).
    pub fn of_finish(project: &Project, op: &SurfaceFinishOp) -> Result<Self, CamError> {
        let tool = tool_of(project, &op.id, &op.tool)?;
        let tip = Tip::of(tool)?;
        check_leave(&op.id, "leave_mm", op.leave_mm)?;
        Self::build(
            project,
            &Asked {
                op: &op.id,
                targets: &op.targets,
                boundary: &op.boundary,
                cut: Cut::Finish,
                tip,
                leave_beside_mm: op.leave_mm,
                leave_above_floor_mm: 0.0,
                beyond_mm: waterline::beyond_mm(op).max(cleanup::beyond_mm(op)),
                past_edge_mm: op.past_edge_mm,
            },
        )
        .map_err(|e| e.for_op(&op.id))
    }

    fn build(project: &Project, asked: &Asked<'_>) -> Result<Self, CamError> {
        let op = asked.op;
        let stock_top_z_mm = thickness_mm(project)?;
        if asked.targets.is_empty() {
            return Err(CamError::SurfaceNoTargets { op: op.clone() });
        }
        let targets = asked
            .targets
            .iter()
            .map(|instance| boundary::target_of(project, op, instance))
            .collect::<Result<Vec<Target>, CamError>>()?;
        let each: Vec<Region> = targets.iter().flat_map(|t| t.outline.clone()).collect();
        let outline = boundary::united(&each);
        let radius_mm = asked.tip.radius_mm();
        let neighbours = boundary::neighbours(project, op, asked.targets)?;
        let Bounds {
            mut domain,
            keep_out,
            mut within,
        } = boundary::bounds_of(
            project,
            op,
            asked.boundary,
            asked.cut,
            radius_mm,
            asked.leave_beside_mm,
            asked.beyond_mm,
            &outline,
            &neighbours,
        )?;
        // A finish *Around the model* in a recess keeps the recess's
        // walls: the margin round a model is the recess it stands in,
        // and the stock a Pocket did not cut is not the operation's to
        // cut. (A rough holds each of its levels to the Pockets itself.)
        let pockets = boundary::containing_pockets(project, &outline, stock_top_z_mm);
        if asked.cut == Cut::Finish
            && asked.boundary.follows_outline()
            && let Some(recess) = boundary::recess(&pockets)
        {
            domain = boundary::within_walls(&domain, &recess, radius_mm);
            if domain.is_empty() {
                return Err(CamError::SurfaceEmptyBoundary { op: op.clone() });
            }
            within = Some(recess);
        }
        let area = boundary::bounds_grown(&domain, radius_mm)
            .ok_or_else(|| CamError::SurfaceEmptyBoundary { op: op.clone() })?;

        let lowest_mm = targets
            .iter()
            .map(|t| t.z_bottom_mm)
            .fold(f64::INFINITY, f64::min);
        let model_top_z_mm = targets
            .iter()
            .map(|t| t.z_top_mm)
            .fold(f64::NEG_INFINITY, f64::max);
        let pocket_mm = pockets
            .iter()
            .map(|(floor_mm, _)| *floor_mm)
            .reduce(f64::min);
        let floor_z_mm =
            lowest_mm.max(pocket_mm.unwrap_or(0.0)).max(0.0) + asked.leave_above_floor_mm;
        let mut warnings = Vec::new();
        // Nothing above the stock top is material, so a floor at the
        // stock top leaves nothing either.
        let top_z_mm = model_top_z_mm.min(stock_top_z_mm);
        if floor_z_mm >= top_z_mm - EPS_MM {
            warnings.push(Warning::SurfaceNoDepth {
                op: op.clone(),
                floor_z_mm,
                top_z_mm,
            });
        }

        let meshes: Vec<TriMesh> = targets
            .iter()
            .filter_map(|t| match &t.placed {
                Placed::Mesh { mesh, .. } => Some(mesh.clone()),
                Placed::Picture(_) | Placed::Contour(_) => None,
            })
            .collect();
        let mesh = if meshes.is_empty() {
            None
        } else {
            Some(TriMesh::concat(&meshes)?)
        };
        // *To the model's edge*: outside the outline the surface is the
        // meshes' rim, and in a stock cut from both sides their edge
        // line, less what the operation goes past it. (A heightmap
        // continues at its edge by its own rule, whatever the boundary.)
        let past_edge_mm = (project.stock.sides.is_two()
            && *asked.boundary == Boundary::ToModelEdge)
            .then_some(asked.past_edge_mm);
        if let Some(past_edge_mm) = past_edge_mm
            && !past_edge_mm.is_finite()
        {
            // Not a number, it would be read as no stop at all.
            return Err(CamError::SurfacePastEdge {
                op: op.clone(),
                past_edge_mm,
            });
        }
        // The middle of the stock's thickness, which the edge line of a
        // model with an upright wall is held to (the band rule): asked
        // of the turn only where an edge line is read, in a stock cut
        // from both sides, so it is one plane from either face.
        let mid_stock_mm = || -> Result<f64, CamError> {
            Ok(Turn::of(project).map_err(held::no_view)?.mid_z_mm())
        };
        let rim = match (&mesh, asked.boundary) {
            (Some(mesh), Boundary::ToModelEdge) => {
                let edge_mid_mm = match past_edge_mm {
                    Some(_) => Some(mid_stock_mm()?),
                    None => None,
                };
                rim::Rim::of(&outline, mesh, edge_mid_mm)
            }
            _ => None,
        };
        let reach = Reach {
            stock: boundary::stock_area(project),
            neighbours,
            keep_out: keep_out.clone(),
            within: within.clone(),
            around_model: asked.boundary.follows_outline(),
            pockets,
        };
        let kept = if keep_out.is_empty() && within.is_none() {
            Kept::none(asked.tip, stock_top_z_mm)
        } else {
            Kept::new(asked.tip, stock_top_z_mm, &keep_out, within.as_deref())
        };
        let mut tabs = boundary::tab_footprints(project, asked.targets, radius_mm);
        if boundary::model_tab::any(project, asked.targets) {
            // A model's tab stands about the edge line whatever the
            // boundary, so the line is read for it where the boundary
            // itself reads none.
            let read;
            let edges = if past_edge_mm.is_some() {
                rim.as_ref()
            } else {
                let mid_mm = mid_stock_mm()?;
                read = mesh
                    .as_ref()
                    .and_then(|mesh| rim::Rim::of(&outline, mesh, Some(mid_mm)));
                read.as_ref()
            };
            let around = boundary::model_tab::Around {
                op,
                targets: asked.targets,
                radius_mm,
                outline: &outline,
                area,
                stock_top_z_mm,
            };
            tabs.extend(boundary::model_tab::footprints(project, &around, edges)?);
        }
        Ok(Self {
            op: op.clone(),
            tabs,
            targets,
            mesh,
            tip: asked.tip,
            outline,
            rim,
            past_edge_mm,
            domain_edges: kept::Outline::of(&domain, DOMAIN_REACH_MM),
            domain,
            area,
            floor_z_mm,
            stock_top_z_mm,
            model_top_z_mm,
            kept,
            warnings,
            reach,
            beside_mm: radius_mm + asked.leave_beside_mm,
            leave_above_mm: asked.leave_above_floor_mm,
            to_edge: *asked.boundary == Boundary::ToModelEdge,
        })
    }

    /// The operation the surface is of.
    #[must_use]
    pub fn op(&self) -> &OperationId {
        &self.op
    }

    /// The cutter the surface is cut with: the operation's tool for a
    /// finish, a flat of its radius for a rough.
    #[must_use]
    pub fn tip(&self) -> &Tip {
        &self.tip
    }

    /// The models' outlines seen from above, united, mm.
    #[must_use]
    pub fn outline(&self) -> &[Region] {
        &self.outline
    }

    /// Where the cutter's centre may cut, mm: the boundary, less the
    /// shapes and the neighbouring models it keeps out of.
    #[must_use]
    pub fn domain(&self) -> &[Region] {
        &self.domain
    }

    /// True when `p` is where the cutter's centre may cut, or within
    /// `slack_mm` of it: in [`Surface::domain`], or that near its edge.
    /// A slack over [`DOMAIN_REACH_MM`] is that much, and one that is
    /// not a number is none. What `dc-gcode`'s safety pass asks of
    /// every cutting point of a program (S25).
    #[must_use]
    pub fn domain_holds(&self, p: Point, slack_mm: f64) -> bool {
        let Some(edges) = &self.domain_edges else {
            return false;
        };
        edges.contains(p)
            || edges
                .edge_distance_mm(p)
                .is_some_and(|d_mm| d_mm <= slack_mm.min(DOMAIN_REACH_MM))
    }

    /// True when every point of the straight move from `a` to `b` is
    /// where the cutter's centre may cut, or within `slack_mm` of it:
    /// [`Surface::domain_holds`] all along the move, not at points of it.
    /// What a link that stays down is held to, so the safety pass, which
    /// reads a move at points, finds every one of them held (slice 21's
    /// benchmark found a link tried every half cell crossing a small
    /// inside corner of the domain's edge between two of its points).
    ///
    /// Exact up to rounding: the distance to the domain's edge, counted
    /// below zero inside, changes by no more than a point moves, so a
    /// stretch whose middle is `d` from the edge and which is `2h` long
    /// is nowhere more than `d + h` outside it. A stretch that bound does
    /// not settle is halved, down to a millionth of a millimetre.
    #[must_use]
    pub fn domain_holds_along(&self, a: Point, b: Point, slack_mm: f64) -> bool {
        let Some(edges) = &self.domain_edges else {
            return false;
        };
        let slack_mm = if slack_mm.is_nan() {
            0.0
        } else {
            slack_mm.clamp(0.0, DOMAIN_REACH_MM)
        };
        let mut stack = vec![(a, b)];
        while let Some((p, q)) = stack.pop() {
            let half_mm = p.distance_to(q) / 2.0;
            let middle = Point::new((p.x + q.x) / 2.0, (p.y + q.y) / 2.0);
            let inside = edges.contains(middle);
            // How far outside the edge the middle is; inside, below zero,
            // and at least the reach inside when no edge is that near.
            let outside_mm = match (inside, edges.edge_distance_mm(middle)) {
                (true, Some(d_mm)) => -d_mm,
                (true, None) => -DOMAIN_REACH_MM,
                (false, Some(d_mm)) => d_mm,
                (false, None) => return false,
            };
            if outside_mm > slack_mm || !outside_mm.is_finite() || !half_mm.is_finite() {
                return false;
            }
            if outside_mm + half_mm <= slack_mm || half_mm <= ALONG_LEAST_MM {
                continue;
            }
            stack.push((middle, q));
            stack.push((p, middle));
        }
        true
    }

    /// The rectangle every grid of the surface covers, mm: the box
    /// round the domain, grown by the cutter's radius, so that
    /// everything under a cutter anywhere in the domain is in it.
    #[must_use]
    pub fn area(&self) -> Rect {
        self.area
    }

    /// The operation's floor, mm above the stock bottom: the lowest of
    /// its models' bottoms, raised to the stock bottom and to the floor
    /// of the deepest enabled Pocket whose area contains every model's
    /// outline, and, for a rough, by what it leaves above the models.
    /// No cutting point is below it (S23).
    #[must_use]
    pub fn floor_z_mm(&self) -> f64 {
        self.floor_z_mm
    }

    /// The stock top, mm: nothing above it is material.
    #[must_use]
    pub fn stock_top_z_mm(&self) -> f64 {
        self.stock_top_z_mm
    }

    /// The highest any model reaches, mm above the stock bottom; it may
    /// be above the stock top.
    #[must_use]
    pub fn model_top_z_mm(&self) -> f64 {
        self.model_top_z_mm
    }

    /// The lowest the cutter's tip may be at `p`, mm:
    /// [`Surface::floor_z_mm`], and inside the footprint of a placed
    /// tab that holds a target, grown by the cutter's radius, the tab's
    /// top when that is higher. A tab counts for each enabled Profile
    /// that names its target. In a project cut from two sides a target's
    /// own tabs ([`dc_project::ModelTab`]) count as well, each a bar
    /// across the cut round the model whose top is half its thickness
    /// above the edge line where it stands, whatever the boundary: the
    /// other side's view holds the same bar that far below the line, so
    /// the two sides leave the tab's thickness between them (two-sided
    /// functional spec, capability 163; S29). Off a heightmap target's rectangle, the
    /// heightmap's surface continued flat at its edge height (the
    /// maintainer's decision of 2026-12-02) when that is higher; and
    /// with the boundary *To the model's edge*, outside the models'
    /// outline, the mesh targets' rim, or in a stock cut from both sides
    /// their edge line less *Past the edge line*
    /// ([`Surface::continued_at`], the decision of 2026-12-06). Never above the stock top, above which
    /// nothing is material: the tip of any cutter is its lowest point,
    /// and is never under the surface at its own centre.
    #[must_use]
    pub fn floor_at(&self, p: Point) -> f64 {
        let floor_mm = self.floor_within(p, 0.0);
        self.continued_at(p)
            .map_or(floor_mm, |z_mm| z_mm.max(floor_mm))
    }

    /// The height the surface continues at beside its models at `p`,
    /// mm above the stock bottom, and never above the stock top; `None`
    /// where it does not continue, and the operation's floor is all
    /// there is. The one definition of both rules, which every reader
    /// has from here or from the grids made with it:
    ///
    /// - off a heightmap target's rectangle, the heightmap's height at
    ///   the nearest point of the rectangle (2026-12-02), whatever the
    ///   boundary;
    /// - with the boundary *To the model's edge*, outside the targets'
    ///   outline, the height the mesh targets have, seen from above, at
    ///   the nearest point of the outline: their rim (2026-12-06);
    /// - with that boundary in a project cut from two sides, in place
    ///   of the rim: the models' edge line there
    ///   ([`Surface::edge_at`]) less the operation's *Past the edge
    ///   line*, and never below the operation's floor. Each side cuts
    ///   down to it and no further, so the two sides' cuts are `−(past
    ///   of one + past of the other)` apart: they meet at 0 and 0
    ///   (two-sided functional spec, capability 162).
    ///
    /// The simulation keeps this where a Surface Finish reaches.
    #[must_use]
    pub fn continued_at(&self, p: Point) -> Option<f64> {
        let beside = match (&self.rim, self.past_edge_mm) {
            (None, _) => None,
            (Some(rim), None) => rim.at(p),
            (Some(rim), Some(past_edge_mm)) => rim
                .edge_at(p)
                .map(|edge_mm| self.stops_mm(edge_mm, past_edge_mm)),
        };
        self.targets
            .iter()
            .filter_map(|t| beyond_at(&t.placed, p))
            .chain(beside)
            .map(|z_mm| z_mm.min(self.stock_top_z_mm))
            .reduce(f64::max)
    }

    /// The models' edge line beside them at `p`, mm above the stock
    /// bottom: from the highest and the lowest the mesh targets reach at
    /// the nearest point of their outline, by the band rule (the `rim`
    /// module's `edge_of_band`; the maintainer's decision of
    /// 2026-12-07): that height where the two are one, and where they
    /// are a band (an upright wall), the middle of the stock's thickness
    /// if the band crosses it, else the end of the band nearest it. It is
    /// what this side and the other both cut down to: the other side's
    /// view reads `thickness −` this at the same place of the stock.
    ///
    /// `None` where [`Surface::continued_at`] reads no edge line: with
    /// one side, with any boundary but *To the model's edge*, inside
    /// the outline, and where the nearest of the outline is no mesh's.
    #[must_use]
    pub fn edge_at(&self, p: Point) -> Option<f64> {
        self.past_edge_mm?;
        self.rim.as_ref()?.edge_at(p)
    }

    /// Where the surface continues beside an edge line at `edge_mm`,
    /// for an operation that goes `past_edge_mm` past it: that much
    /// below the line (above it, when negative), and never below the
    /// operation's floor before what a rough leaves above it, nor above
    /// the stock top.
    fn stops_mm(&self, edge_mm: f64, past_edge_mm: f64) -> f64 {
        (edge_mm - past_edge_mm)
            .max(self.floor_z_mm - self.leave_above_mm)
            .min(self.stock_top_z_mm)
    }

    /// The floor a pass along the surface is broken at where it
    /// changes, mm: a step in it (a tab's side) is no surface to follow,
    /// so a strategy cuts up to it and starts again beyond it.
    ///
    /// With one side it is [`Surface::floor_at`], as it was. In a stock
    /// cut from both sides, where the surface continues beside the
    /// models at their edge line, it is the floor without that line:
    /// the edge line is part of the surface a cutter is dropped on, it
    /// rises and falls along an outline as a model's edge does, and a
    /// pass follows it across the outline in one piece. (Broken at
    /// every change of it, a pass beside a model whose edge line is not
    /// level is left in pieces too short to cut.)
    pub(crate) fn floor_step_at(&self, p: Point) -> f64 {
        if self.past_edge_mm.is_none() {
            return self.floor_at(p);
        }
        let floor_mm = self.floor_within(p, 0.0);
        self.targets
            .iter()
            .filter_map(|t| beyond_at(&t.placed, p))
            .map(|z_mm| z_mm.min(self.stock_top_z_mm))
            .fold(floor_mm, f64::max)
    }

    /// The highest [`Surface::floor_at`] is at `p` or within `extra_mm`
    /// of it.
    fn floor_within(&self, p: Point, extra_mm: f64) -> f64 {
        self.tabs
            .iter()
            .filter(|tab| tab.top_z_mm > self.floor_z_mm && tab.holds(p, extra_mm))
            .map(|tab| tab.top_z_mm)
            .fold(self.floor_z_mm, f64::max)
    }

    /// What the cutter must leave standing beside its cut.
    #[must_use]
    pub fn kept(&self) -> &Kept {
        &self.kept
    }

    /// What the user should know of the surface as it was made:
    /// `surface_no_depth`.
    #[must_use]
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// The warning that the models were sampled at `used_mm` where
    /// `asked_mm` was asked for; `None` when they were not.
    fn reduced(&self, asked_mm: f64, used_mm: f64) -> Option<Warning> {
        (used_mm > asked_mm).then(|| Warning::SurfaceSamplingReduced {
            op: self.op.clone(),
            asked_mm,
            used_mm,
        })
    }

    /// The models alone over `area` in cells of `cell_mm`: each cell the
    /// highest any model reaches over it, and none where no model is.
    fn models_over(&self, area: Rect, cell_mm: f64) -> Result<HeightGrid, CamError> {
        self.models_from(self.mesh.as_ref(), area, cell_mm)
    }

    /// [`Surface::models_over`] with `mesh` standing for the mesh
    /// targets: the whole of them, or the triangles that reach `area`.
    fn models_from(
        &self,
        mesh: Option<&TriMesh>,
        area: Rect,
        cell_mm: f64,
    ) -> Result<HeightGrid, CamError> {
        let pictures: Vec<&Placed> = self
            .targets
            .iter()
            .map(|t| &t.placed)
            .filter(|placed| !matches!(placed, Placed::Mesh { .. }))
            .collect();
        let of_mesh = match mesh {
            Some(mesh) => Some(HeightGrid::of_mesh(mesh, area, cell_mm)?),
            None => None,
        };
        let Some(of_mesh) = of_mesh else {
            return Ok(HeightGrid::from_fn(area, cell_mm, |cell| {
                self.beside_over(&pictures, cell)
            })?);
        };
        if pictures.is_empty() && self.rim.is_none() {
            return Ok(of_mesh);
        }
        Ok(HeightGrid::from_fn(area, cell_mm, |cell| {
            self.beside_over(&pictures, cell)
                .into_iter()
                .chain(height_in(&of_mesh, cell))
                .reduce(f64::max)
        })?)
    }

    /// The highest over `cell` of what is not a mesh's own triangles:
    /// the heightmaps `pictures`, each continued beyond its rectangle,
    /// and the meshes' rim outside the outline, or their edge line less
    /// what the operation goes past it, when the boundary continues the
    /// surface there ([`Surface::continued_at`]). Never below either at
    /// any point of the cell.
    fn beside_over(&self, pictures: &[&Placed], cell: Rect) -> Option<f64> {
        let beside = match (&self.rim, self.past_edge_mm) {
            (None, _) => None,
            (Some(rim), None) => rim.highest_over(cell),
            (Some(rim), Some(past_edge_mm)) => rim
                .edge_over(cell)
                .map(|edge_mm| self.stops_mm(edge_mm, past_edge_mm)),
        };
        pictures
            .iter()
            .filter_map(|placed| match placed {
                Placed::Picture(picture) => picture.highest_over(cell),
                Placed::Contour(terraces) => Some(terraces.highest_over(cell)),
                Placed::Mesh { .. } => None,
            })
            .chain(beside)
            .reduce(f64::max)
    }

    /// The models' heights over [`Surface::area`], and nothing where no
    /// model is: each cell the highest any model reaches over it, never
    /// below a model. The cell is `asked_cell_mm` ([`asked_cell_mm`]),
    /// or larger when that would be more than [`MAX_SURFACE_CELLS`]
    /// cells, with the `surface_sampling_reduced` warning that says so.
    /// Not clamped to the stock or raised to the floor: what the
    /// simulation asks to be kept.
    ///
    /// # Errors
    ///
    /// [`CamError::Geometry`] for a cell that is not a positive size.
    pub fn model_grid(
        &self,
        asked_cell_mm: f64,
    ) -> Result<(HeightGrid, Option<Warning>), CamError> {
        let cell_mm = limited_cell_mm(self.area, asked_cell_mm);
        let grid = self.models_over(self.area, cell_mm)?;
        Ok((grid, self.reduced(asked_cell_mm, cell_mm)))
    }

    /// The surface a strategy sees, over [`Surface::area`]: in every
    /// cell the higher of the models and the floor, and never above the
    /// stock top. So a cell with no model is the floor (a tab's top
    /// where a tab's footprint reaches it), a model that stands above
    /// the stock is cut only as far as the stock goes, and
    /// [`drop_tip_mm`] on it puts a cutter beside the models down on
    /// the floor and no lower. Every cell has a height. The cell is
    /// chosen as [`Surface::model_grid`] chooses it.
    ///
    /// # Errors
    ///
    /// As [`Surface::model_grid`].
    pub fn grid(&self, asked_cell_mm: f64) -> Result<(HeightGrid, Option<Warning>), CamError> {
        let (models, warning) = self.model_grid(asked_cell_mm)?;
        Ok((self.seen(&models, self.area)?, warning))
    }

    /// What a strategy sees over `area`, the area `models` was made
    /// over: in every cell the higher of `models` and the floor, and
    /// never above the stock top.
    fn seen(&self, models: &HeightGrid, area: Rect) -> Result<HeightGrid, CamError> {
        let half_diagonal_mm = models.cell_mm() * std::f64::consts::FRAC_1_SQRT_2;
        Ok(HeightGrid::from_fn(area, models.cell_mm(), |cell| {
            let middle = Point::new(
                (cell.min.x + cell.max.x) / 2.0,
                (cell.min.y + cell.max.y) / 2.0,
            );
            // The highest the floor is anywhere over the cell.
            let floor_mm = self.floor_within(middle, half_diagonal_mm);
            let z_mm = height_in(models, cell).map_or(floor_mm, |model_mm| model_mm.max(floor_mm));
            Some(z_mm.min(self.stock_top_z_mm))
        })?)
    }

    /// [`Surface::grid`] over `area` alone in cells of `cell_mm`: what a
    /// carve on the model's surface measures its depths from
    /// ([`crate::carved::CarvedSurface`]).
    ///
    /// # Errors
    ///
    /// As [`Surface::model_grid`].
    pub(crate) fn heights_over(&self, area: Rect, cell_mm: f64) -> Result<HeightGrid, CamError> {
        self.seen_over(area, cell_mm, self.mesh.as_ref())
    }

    /// [`Surface::grid`] over `area` alone in cells of `cell_mm`, with
    /// `mesh` standing for the mesh targets: the triangles that reach
    /// `area`, or `None` when none does. What [`Refined`] makes a tile
    /// from.
    fn seen_over(
        &self,
        area: Rect,
        cell_mm: f64,
        mesh: Option<&TriMesh>,
    ) -> Result<HeightGrid, CamError> {
        let models = self.models_from(mesh, area, cell_mm)?;
        self.seen(&models, area)
    }

    /// The surface a finish's cutter is dropped on: [`Surface::grid`]
    /// for `asked_cell_mm`, made finer wherever a cutter comes near
    /// touching it, in cells of [`FINE_CELL_MM`] or less
    /// ([`Refined`]). The warning is [`Surface::grid`]'s.
    ///
    /// # Errors
    ///
    /// As [`Surface::model_grid`].
    pub fn refined(&self, asked_cell_mm: f64) -> Result<(Refined<'_>, Option<Warning>), CamError> {
        let (grid, warning) = self.grid(asked_cell_mm)?;
        Ok((Refined::new(self, &grid), warning))
    }

    /// What answers for the models' sections ([`Sections::at`]), with
    /// the heightmap targets sampled in cells of `asked_cell_mm` or
    /// larger, as [`Surface::model_grid`] chooses, over their own
    /// outlines. A mesh's sections are cut from the mesh and read no
    /// grid.
    ///
    /// # Errors
    ///
    /// As [`Surface::model_grid`].
    pub fn sections(
        &self,
        asked_cell_mm: f64,
    ) -> Result<(Sections<'_>, Option<Warning>), CamError> {
        // What continues beside the models: the heightmaps, beyond their
        // rectangles, and with the boundary *To the model's edge* the
        // meshes' rim outside the outline. A section takes it in
        // wherever a level is under it, so the grid covers the
        // heightmaps' rectangles and all of the surface's area.
        let continues: Vec<Region> = self
            .targets
            .iter()
            .filter(|t| self.rim.is_some() || matches!(t.placed, Placed::Picture(_)))
            .flat_map(|t| t.outline.clone())
            .collect();
        let (grid, warning) = match boundary::bounds_grown(&continues, 0.0) {
            None => (None, None),
            Some(own) => {
                let area = Rect {
                    min: Point::new(
                        own.min.x.min(self.area.min.x),
                        own.min.y.min(self.area.min.y),
                    ),
                    max: Point::new(
                        own.max.x.max(self.area.max.x),
                        own.max.y.max(self.area.max.y),
                    ),
                };
                let cell_mm = limited_cell_mm(area, asked_cell_mm);
                // A contour heightmap's sections are cut from its
                // vectors, so it is not in the grid.
                let pictures: Vec<&Placed> = self
                    .targets
                    .iter()
                    .map(|t| &t.placed)
                    .filter(|placed| matches!(placed, Placed::Picture(_)))
                    .collect();
                let grid =
                    HeightGrid::from_fn(area, cell_mm, |cell| self.beside_over(&pictures, cell))?;
                (Some(grid), self.reduced(asked_cell_mm, cell_mm))
            }
        };
        Ok((
            Sections {
                op: &self.op,
                targets: &self.targets,
                grid,
                rim: self.rim.is_some(),
                asked_cell_mm,
                area: self.area,
            },
            warning,
        ))
    }
}

/// Where the surface of `placed` continues beyond its footprint at `p`,
/// mm: a picture's edge height off its rectangle, a contour heightmap's
/// Rest off its footprint; `None` on them, and for a mesh.
fn beyond_at(placed: &Placed, p: Point) -> Option<f64> {
    match placed {
        Placed::Picture(picture) => picture.beyond_at(p),
        Placed::Contour(terraces) => (!terraces.on_footprint(p)).then(|| terraces.beyond()),
        Placed::Mesh { .. } => None,
    }
}

/// The height `grid` holds for `cell`, a cell of another grid laid over
/// the same area in cells of the same size.
fn height_in(grid: &HeightGrid, cell: Rect) -> Option<f64> {
    let middle = Point::new(
        (cell.min.x + cell.max.x) / 2.0,
        (cell.min.y + cell.max.y) / 2.0,
    );
    let (i, j) = grid.cell_at(middle)?;
    grid.z_mm(i, j)
}

/// The four cutters a surface is cut with, by name: a 6 mm flat, a 6 mm
/// ball, a 90° V and the bench's fine tapered ball nose.
#[cfg(test)]
pub(crate) fn test_tips() -> Vec<(&'static str, Tip)> {
    use dc_project::test_support::{tool_tbn_fine, tool_v_bit_90};
    #[allow(
        clippy::expect_used,
        reason = "a fixture that cannot be built is a broken test"
    )]
    let of = |tool| Tip::of(&tool).expect("a fixture's tool has a tip");
    vec![
        ("flat", Tip::flat(3.0)),
        ("ball", Tip::Ball { radius_mm: 3.0 }),
        ("v", of(tool_v_bit_90())),
        ("tapered", of(tool_tbn_fine())),
    ]
}

#[cfg(test)]
mod tests;
