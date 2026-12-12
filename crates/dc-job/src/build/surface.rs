// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What `build` says of the surface operations that no one operation's
//! generator can (`docs/specs/phase-7/design.md`, "The safety pass";
//! functional spec, capability 148): `surface_finish_outside_rough`,
//! which reads a Surface Finish and everything cut before it.
//!
//! # What is cleared
//!
//! Everything here is seen from above, on the stock, in millimetres.
//!
//! - **What a finish needs cleared** is everywhere its cutter's body can
//!   be: [`Surface::domain`] (where its centre may cut) grown by its
//!   tool's radius, on the stock.
//! - **What a Surface Rough clears** counts when the rough is enabled,
//!   is before the finish in cut order and shares a target with it. It
//!   is read from [`surface_rough_areas`], the areas the rough's
//!   generator cuts its levels from and its program is held to, and not
//!   from the rough's [`Surface::domain`], which is wider than anything
//!   a rough cuts. A point of the stock is cleared by a rough when, at
//!   one of the rough's levels at or above the finish's floor, the
//!   rough's cutter (a disc of its radius) can be over it with the
//!   whole of itself inside that level's bounds
//!   ([`RoughArea::bounds`]): the rough's boundary at that level, less
//!   the models it does not name, and in a recess only the Pockets
//!   whose floor the level is at or above. Four things follow.
//!   What the rough leaves beside every edge (its radial leave) is not
//!   counted against it: that skin is what a finish is there to take.
//!   The models are not a bound: where the rough stops for a model it
//!   names (over it, beside it within the leave, in a corner or a gap
//!   of the model its cutter does not fit) the point is cleared, since
//!   what is left there is the rough's own skin and not stock a
//!   boundary left out; uncut material after a finish is the gouge
//!   check's to show. The stock's own edge is not a bound either: off
//!   the stock there is nothing to clear, so the corners a round
//!   cutter leaves at the stock's corners are not counted, which no
//!   boundary could be widened to reach. Every other edge is: a
//!   boundary's shape, a neighbouring model and a recess's wall are
//!   reached by the rough's cutter along their sides and left round,
//!   by its radius, in their inside corners. A rough *To the model's
//!   edge* leaves the stock outside its models' outline standing at
//!   their rim: for a finish that stops there too that is the surface
//!   itself and the rule is as above, and for a finish with any other
//!   boundary, which goes on down there, the rough's bounds count only
//!   inside the outline. A rough clears only what it cuts (decided
//!   2026-12-06): one whose cutter fits at none of its levels at or
//!   above the finish's floor (every such level's regions, inset by
//!   its radius and its radial leave less [`REACH_TOLERANCE_MM`], are
//!   empty) cuts nothing there and clears nothing, as a rough whose
//!   tool fits at no level at all does (`surface_no_room`), and one
//!   whose levels cannot be made, or that has no level with anything
//!   to clear at or above the finish's floor. A finish after such a
//!   rough alone is told what it is told with no rough at all, and
//!   that the rough cuts nothing there. A rough that cuts at one level
//!   is counted at all of them, by their bounds, as above.
//! - **What a Pocket clears** counts when the Pocket is enabled, is
//!   before the finish in cut order, is no rest Pocket, has a depth, and
//!   its floor (`thickness − depth`) is at or below the finish's floor
//!   ([`Surface::floor_z_mm`]), so that the finish never goes lower than
//!   the Pocket went: then the Pocket's area as its own tool reaches it
//!   (its targets' closed outlines nested, inset by its tool's radius
//!   and its stock to leave, grown back by the radius) holds no stock
//!   the finish can meet. A Pocket that stops above the finish's floor
//!   counts for nothing.
//!
//! The finish is warned of when part of what it needs is more than
//! [`REACH_TOLERANCE_MM`] outside the union of those. The warning says
//! how far, and how deep the stock it would meet is.
//!
//! # How deep
//!
//! The depth is the deepest the finish's tool goes below the stock top
//! with any part of itself over what is not cleared, read from the
//! surface the finish is cut on ([`Surface::grid`], its boundary's
//! floor, rim and tabs with it) with its own tool's shape
//! ([`drop_tip_mm`]), and not the stock top above the operation's
//! floor: to the model's edge a finish of a part as thick as its stock
//! cuts no deeper than the part's hollows, and was told the whole
//! thickness (the maintainer's ratchet, 2026-12-06: 6.35 mm said, 2.54
//! cut). The tool is dropped on every cell of a grid of at most
//! [`DEPTH_CELLS`] cells whose middle is where its centre may cut and
//! within its radius of what is not cleared; round the lowest of those
//! the drop is made again on the finish's own refined surface
//! ([`Surface::refined`]), so the figure is the generator's within its
//! own tolerance and never deeper than it cuts.

use dc_cam::pocket::rest::grow_region;
use dc_cam::pocket::rings::inset_region;
use dc_cam::surface::{
    RoughArea, Surface, drop_tip_mm, limited_cell_mm, surface_finish_cell_mm, surface_rough_areas,
};
use dc_geometry::{
    Contour, Point, Polyline, Region, area_mm2, difference, intersection, nearest_point, nest,
    union,
};
use dc_project::{
    Boundary, Operation, OperationId, PocketOp, Project, SurfaceFinishOp, SurfaceRoughOp,
};

use super::Finding;

/// The code of [`FinishOutsideRough`].
pub const FINISH_OUTSIDE_ROUGH_CODE: &str = "surface_finish_outside_rough";

/// How far past what is cleared a finish may reach before it is warned
/// of, mm: the chords of the booleans and the offsets the areas are made
/// with, several times over. A rough leaves a ring a thousandth wider
/// than a finish of its own tool needs, which two offsets' chords can
/// use up.
pub const REACH_TOLERANCE_MM: f64 = 0.05;

/// The tolerance of the booleans here, mm: the surface boundary's own.
const TOLERANCE_MM: f64 = 0.001;

/// A Surface Finish reaches past what is cleared before it (functional
/// spec, capability 148): a warning, since the finish is still cut
/// safely, but slowly or badly, through stock no rough removed.
#[derive(Debug, Clone, PartialEq)]
pub struct FinishOutsideRough {
    /// The finish.
    pub finish: OperationId,
    /// The enabled Surface Roughs before it that share a target with
    /// it, in cut order; empty when there is none.
    pub roughs: Vec<OperationId>,
    /// How far past what is cleared its cutter reaches, mm; `None` when
    /// nothing at all is cleared before it.
    pub past_mm: Option<f64>,
    /// How deep the stock it would meet is, mm: the deepest its tool
    /// goes below the stock top over what is not cleared (the module's
    /// "How deep").
    pub depth_mm: f64,
}

/// `value` to two decimals, with no trailing zeros.
fn rounded(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

impl std::fmt::Display for FinishOutsideRough {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let depth = rounded(self.depth_mm);
        match (self.roughs.as_slice(), self.past_mm) {
            ([], None) => write!(
                f,
                "no Surface Rough before it cuts its models, so its tool would meet uncut stock up to {depth} mm deep; add a Surface Rough of the same models above it in the list"
            ),
            ([], Some(past_mm)) => write!(
                f,
                "no Surface Rough before it cuts its models, and its tool reaches {} mm past what the Pockets before it clear, where it would meet uncut stock up to {depth} mm deep; add a Surface Rough of the same models above it in the list, or set its boundary inside the Pocket",
                rounded(past_mm)
            ),
            (roughs, None) => {
                let names: Vec<String> = roughs
                    .iter()
                    .map(|id| format!("operation `{id}`"))
                    .collect();
                write!(
                    f,
                    "{} before it {} nothing where it cuts, so its tool would meet uncut stock up to {depth} mm deep; give the rough a tool that fits, or let this operation cut at full depth",
                    names.join(" and "),
                    if roughs.len() == 1 { "cuts" } else { "cut" }
                )
            }
            (roughs, past_mm) => {
                let names: Vec<String> = roughs
                    .iter()
                    .map(|id| format!("operation `{id}`"))
                    .collect();
                let past = past_mm.map_or_else(String::new, |mm| format!("{} mm ", rounded(mm)));
                write!(
                    f,
                    "its tool reaches {past}past what {} {}, where it would meet uncut stock up to {depth} mm deep; widen the rough's boundary or narrow this operation's",
                    names.join(" and "),
                    if roughs.len() == 1 { "clears" } else { "clear" }
                )
            }
        }
    }
}

/// `regions` grown by `by_mm`, joined.
fn grown(regions: &[Region], by_mm: f64) -> Vec<Region> {
    let each: Vec<Region> = regions
        .iter()
        .flat_map(|region| grow_region(region, by_mm, TOLERANCE_MM))
        .collect();
    joined(&each)
}

/// `regions` as one area.
fn joined(regions: &[Region]) -> Vec<Region> {
    if regions.is_empty() {
        Vec::new()
    } else {
        union(regions, &[], TOLERANCE_MM)
    }
}

/// The stock seen from above.
fn stock_area(project: &Project) -> Vec<Region> {
    let rect = Polyline::rect(
        Point::new(0.0, 0.0),
        project.stock.width_mm,
        project.stock.height_mm,
    );
    Contour::new(rect)
        .ok()
        .and_then(|contour| nest(vec![contour]).ok())
        .map(|(regions, _)| regions)
        .unwrap_or_default()
}

/// A level of a rough counts for a finish whose floor is this far above
/// it, mm: the two floors are worked out apart.
const LEVEL_TOLERANCE_MM: f64 = 1e-6;

/// What Surface Rough `rough` clears for a finish whose floor is
/// `floor_z_mm`, on `stock` (the module's rule), or nothing when its
/// levels cannot be made: it has its own error. `to_edge` is whether
/// the finish, too, stops at the models' rim outside their outline.
fn rough_cleared(
    project: &Project,
    rough: &SurfaceRoughOp,
    floor_z_mm: f64,
    stock: &[Region],
    to_edge: bool,
) -> Vec<Region> {
    let Ok(areas) = surface_rough_areas(project, rough) else {
        return Vec::new();
    };
    let Some(tool) = project.tools.iter().find(|t| t.id == rough.tool) else {
        return Vec::new();
    };
    let reach_mm = tool.diameter_mm / 2.0;
    if !(reach_mm.is_finite() && reach_mm > 0.0) {
        return Vec::new();
    }
    // Everything off the stock, as far as the cutter is wide and more:
    // joined to a level's bounds, so that the stock's edge does not
    // hold the cutter back.
    let frame_mm = 4.0 * reach_mm + 1.0;
    let around = Contour::new(Polyline::rect(
        Point::new(-frame_mm, -frame_mm),
        project.stock.width_mm + 2.0 * frame_mm,
        project.stock.height_mm + 2.0 * frame_mm,
    ))
    .ok()
    .and_then(|contour| nest(vec![contour]).ok())
    .map(|(regions, _)| regions)
    .unwrap_or_default();
    let off_stock = difference(&around, stock, TOLERANCE_MM);

    // A rough *To the model's edge* leaves the stock outside its models'
    // outline standing at their rim. A finish that stops there too has
    // nothing to meet; for one that goes on down, to the models' base
    // or a boundary's floor, the rough cleared the outline and no more.
    let outline = if rough.boundary == Boundary::ToModelEdge && !to_edge {
        match Surface::of_rough(project, rough) {
            Ok(surface) => Some(surface.outline().to_vec()),
            Err(_) => return Vec::new(),
        }
    } else {
        None
    };
    let mut cleared = Vec::new();
    // A rough's levels mostly share their bounds: each distinct one is
    // worked out once.
    let mut last: Option<&RoughArea> = None;
    // A rough clears only what it cuts: one whose cutter fits at none
    // of its levels at or above the finish's floor cuts nothing there,
    // and clears nothing. Where the cutter's centre may be at a level
    // is its radius and the radial leave inside the level's regions
    // ([`RoughArea::regions`]); less the tolerance here, since the ring
    // round a model is as wide as the cutter and its leave and no
    // wider, and the centre's place in it is a line, which an inset by
    // the whole of it leaves nothing of.
    let centre_inset_mm = (reach_mm + rough.leave_radial_mm.max(0.0) - REACH_TOLERANCE_MM).max(0.0);
    let cuts = areas
        .iter()
        .filter(|area| area.z_mm >= floor_z_mm - LEVEL_TOLERANCE_MM)
        .flat_map(|area| &area.regions)
        .any(|region| !inset_region(region, centre_inset_mm, TOLERANCE_MM).is_empty());
    if !cuts {
        return Vec::new();
    }
    for area in &areas {
        if area.z_mm < floor_z_mm - LEVEL_TOLERANCE_MM
            || last.is_some_and(|l| l.bounds == area.bounds)
        {
            continue;
        }
        last = Some(area);
        let bounds = match &outline {
            Some(outline) => intersection(&area.bounds, outline, TOLERANCE_MM),
            None => area.bounds.clone(),
        };
        if bounds.is_empty() {
            continue;
        }
        let open = union(&bounds, &off_stock, TOLERANCE_MM);
        let centres: Vec<Region> = open
            .iter()
            .flat_map(|region| inset_region(region, reach_mm, TOLERANCE_MM))
            .collect();
        cleared.extend(intersection(
            &grown(&centres, reach_mm),
            stock,
            TOLERANCE_MM,
        ));
    }
    joined(&cleared)
}

/// What Pocket `pocket` leaves with no stock above `floor_z_mm`, or
/// nothing when it does not count (the module's rule).
fn pocket_cleared(
    project: &Project,
    pocket: &PocketOp,
    floor_z_mm: f64,
    thickness_mm: f64,
) -> Vec<Region> {
    let depth_mm = project
        .stock
        .resolve_depth_mm(pocket.depth, pocket.through_cut_allowance_mm)
        .ok()
        .filter(|d| d.is_finite() && *d > 0.0);
    let Some(depth_mm) = depth_mm else {
        return Vec::new();
    };
    if !pocket.enabled
        || pocket.rest_of.is_some()
        || thickness_mm - depth_mm > floor_z_mm + dc_geometry::EPS_MM
    {
        return Vec::new();
    }
    let Some(tool) = project.tools.iter().find(|t| t.id == pocket.tool) else {
        return Vec::new();
    };
    let radius_mm = tool.diameter_mm / 2.0;
    if !(radius_mm.is_finite() && radius_mm > 0.0) {
        return Vec::new();
    }
    let mut contours = Vec::new();
    for target in &pocket.targets {
        let Some(instance) = project.instances.iter().find(|i| i.id == *target) else {
            return Vec::new();
        };
        let Some(definition) = project.definitions.get(&instance.definition) else {
            return Vec::new();
        };
        for profile in definition.profiles.iter().filter(|p| p.is_closed()) {
            let placed = instance
                .transform
                .apply_polyline(profile)
                .ok()
                .and_then(|placed| Contour::new(placed).ok());
            match placed {
                Some(contour) => contours.push(contour),
                // What cannot be placed is not counted as cleared.
                None => return Vec::new(),
            }
        }
    }
    let Ok((area, _)) = nest(contours) else {
        return Vec::new();
    };
    let leave_mm = pocket.stock_to_leave_mm.max(0.0);
    let centres: Vec<Region> = area
        .iter()
        .flat_map(|region| inset_region(region, radius_mm + leave_mm, TOLERANCE_MM))
        .collect();
    grown(&centres, radius_mm)
}

/// How far the farthest point of `outside` is from `cleared`, mm.
fn farthest_mm(outside: &[Region], cleared: &[Region]) -> f64 {
    let edges: Vec<&Polyline> = cleared
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .map(Contour::polyline)
        .collect();
    outside
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .flat_map(|contour| contour.polyline().vertices().iter().map(|v| v.point()))
        .map(|p| {
            edges
                .iter()
                .filter_map(|edge| nearest_point(edge, p))
                .map(|nearest| nearest.gap_mm)
                .fold(f64::INFINITY, f64::min)
        })
        .filter(|gap_mm| gap_mm.is_finite())
        .fold(0.0, f64::max)
}

/// The most cells of the grid the depth is first read on: a drop on
/// each takes the cells under the tool, so a few hundred thousand keep
/// the warning a fraction of the finish's own work.
const DEPTH_CELLS: f64 = 250_000.0;

/// How deep below the stock top `finish`'s tool goes with any part of
/// itself over `outside`, mm (the module's "How deep"); the stock top
/// above the operation's floor, the most it could be, when its surface
/// cannot be read.
fn deepest_mm(
    project: &Project,
    finish: &SurfaceFinishOp,
    surface: &Surface,
    outside: &[Region],
) -> f64 {
    let top_mm = surface.stock_top_z_mm();
    let most_mm = (top_mm - surface.floor_z_mm()).max(0.0);
    let tip = *surface.tip();
    let radius_mm = tip.radius_mm();
    let area = surface.area();
    let Ok(asked_mm) = surface_finish_cell_mm(project, finish) else {
        return most_mm;
    };
    let within_budget_mm = (area.width_mm() * area.height_mm() / DEPTH_CELLS).sqrt();
    let cell_mm = limited_cell_mm(area, asked_mm.max(within_budget_mm));
    let Ok((grid, _)) = surface.grid(cell_mm) else {
        return most_mm;
    };
    // The tool's body is over `outside` when its centre is this near.
    let near = grown(outside, radius_mm);
    let mut lowest: Option<(f64, Point)> = None;
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            let cell = grid.cell_rect(i, j);
            let p = Point::new(
                f64::midpoint(cell.min.x, cell.max.x),
                f64::midpoint(cell.min.y, cell.max.y),
            );
            if !near.iter().any(|region| region.contains_point(p)) || !surface.domain_holds(p, 0.0)
            {
                continue;
            }
            if let Some(z_mm) = drop_tip_mm(&grid, &tip, p)
                && lowest.is_none_or(|(least_mm, _)| z_mm < least_mm)
            {
                lowest = Some((z_mm, p));
            }
        }
    }
    let Some((mut lowest_mm, at)) = lowest else {
        return most_mm;
    };
    // Again round there on the surface the finish is cut on, which is
    // never above the grid's: half a cell apart, two cells each way.
    if let Ok((mut refined, _)) = surface.refined(asked_mm) {
        for b in -4_i32..=4 {
            for a in -4_i32..=4 {
                let p = Point::new(
                    at.x + f64::from(a) * cell_mm / 2.0,
                    at.y + f64::from(b) * cell_mm / 2.0,
                );
                if !surface.domain_holds(p, 0.0) {
                    continue;
                }
                if let Ok(Some(z_mm)) = refined.drop_mm(&tip, p) {
                    lowest_mm = lowest_mm.min(z_mm);
                }
            }
        }
    }
    (top_mm - (lowest_mm + finish.leave_mm.max(0.0))).clamp(0.0, most_mm)
}

/// Every enabled Surface Finish of `project` that reaches past what is
/// cleared before it (the module's rule), in cut order. A finish whose
/// surface cannot be made, or whose floor leaves it nothing to cut, is
/// passed over: its own error or warning says so.
#[must_use]
pub fn finish_outside_rough(project: &Project) -> Vec<FinishOutsideRough> {
    let Some(thickness_mm) = project.stock.thickness_mm else {
        return Vec::new();
    };
    let stock = stock_area(project);
    let mut found = Vec::new();
    for (index, operation) in project.operations.iter().enumerate() {
        let Operation::SurfaceFinish(finish) = operation else {
            continue;
        };
        if !finish.enabled {
            continue;
        }
        let Ok(surface) = Surface::of_finish(project, finish) else {
            continue;
        };
        // `surface_no_depth`: nothing is cut, so nothing is met.
        if !surface.warnings().is_empty() {
            continue;
        }
        let needed = intersection(
            &grown(surface.domain(), surface.tip().radius_mm()),
            &stock,
            TOLERANCE_MM,
        );
        let mut roughs = Vec::new();
        let mut cleared = Vec::new();
        for earlier in project.operations.iter().take(index) {
            match earlier {
                // A rest rough cuts only inside what its rough's level
                // areas hold, which that rough's bounds count already;
                // its own bounds would count stock it never cuts
                // (rest-rough spec, capability 232).
                Operation::SurfaceRough(rough)
                    if rough.enabled
                        && rough.rest_of.is_none()
                        && rough.targets.iter().any(|t| finish.targets.contains(t)) =>
                {
                    roughs.push(rough.id.clone());
                    cleared.extend(rough_cleared(
                        project,
                        rough,
                        surface.floor_z_mm(),
                        &stock,
                        finish.boundary == Boundary::ToModelEdge,
                    ));
                }
                Operation::Pocket(pocket) => {
                    cleared.extend(pocket_cleared(
                        project,
                        pocket,
                        surface.floor_z_mm(),
                        thickness_mm,
                    ));
                }
                _ => {}
            }
        }
        let cleared = joined(&cleared);
        let outside = if cleared.is_empty() {
            needed
        } else {
            difference(&needed, &grown(&cleared, REACH_TOLERANCE_MM), TOLERANCE_MM)
        };
        if area_mm2(&outside) <= TOLERANCE_MM {
            continue;
        }
        found.push(FinishOutsideRough {
            finish: finish.id.clone(),
            roughs,
            past_mm: (!cleared.is_empty()).then(|| farthest_mm(&outside, &cleared)),
            depth_mm: deepest_mm(project, finish, &surface, &outside),
        });
    }
    found
}

/// The spacing of a Surface Finish's passes that a scallop height of
/// `height_mm` comes to with `tool`, mm, as the generator spaces them
/// ([`dc_cam::surface::scallop::scallop_spacing_mm`]): what an editor
/// reads back beside the height. `None` when the tool has no ball, or
/// the height leaves no ridge a ball of its radius can (0 or less, or
/// not below where the ball ends).
#[must_use]
pub fn scallop_spacing_mm(tool: &dc_project::Tool, height_mm: f64) -> Option<f64> {
    let tip = dc_cam::surface::Tip::of(tool).ok()?;
    dc_cam::surface::scallop::scallop_spacing_mm(&tip, height_mm)
}

/// The step-down a Waterline Surface Finish's scallop height sets with
/// `tool`, mm, as its generator cuts with it
/// (`dc_cam::surface::scallop_step_down_mm`); `None` when the Step-down
/// field or the tool's step-down is used. What the editor's Step-down
/// field shows while it is so.
#[must_use]
pub fn scallop_step_down_mm(
    tool: &dc_project::Tool,
    op: &dc_project::SurfaceFinishOp,
) -> Option<f64> {
    dc_cam::surface::scallop_step_down_mm(tool, op)
}

/// [`finish_outside_rough`] as findings, each on its finish, worded as
/// `check` prints an operation's warning.
pub(super) fn findings(project: &Project) -> Vec<Finding> {
    finish_outside_rough(project)
        .into_iter()
        .map(|warning| {
            Finding::warning(
                FINISH_OUTSIDE_ROUGH_CODE,
                format!("operation `{}`: {warning}", warning.finish),
            )
            .for_op(Some(warning.finish.clone()))
        })
        .collect()
}
