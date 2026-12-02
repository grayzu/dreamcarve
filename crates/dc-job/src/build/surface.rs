// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What `build` says of the surface operations that no one operation's
//! generator can (`docs/specs/phase-7/design.md`, "The safety pass";
//! functional spec, capability 148): `surface_finish_outside_rough`,
//! which reads a Surface Finish and everything cut before it, and, until
//! the safety pass knows a surface operation's material, that no program
//! is written for one ([`export_closed`]).
//!
//! # What is cleared
//!
//! Everything here is seen from above, on the stock, in millimetres.
//!
//! - **What a finish needs cleared** is everywhere its cutter's body can
//!   be: [`Surface::domain`] (where its centre may cut) grown by its
//!   tool's radius, on the stock.
//! - **What a Surface Rough clears** counts when the rough is enabled,
//!   is before the finish in cut order and shares a target with it. For
//!   *Inside shapes* it is the rough's domain grown by its tool's
//!   radius: the cutter's centre stays a radius inside the shapes, so
//!   its edge reaches them. For *Around the model* and *The whole stock*
//!   it is the rough's domain as it stands, on the stock: there the
//!   domain is already the area the rough's levels are cut from (the
//!   models' outline grown by `2·(R + leave)`, or the stock a radius
//!   wider), and the cutter's whole body stays inside it. Growing it
//!   again, as the draft of the design had it, would count a ring one
//!   radius wide that no rough cuts.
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

use dc_cam::pocket::rest::grow_region;
use dc_cam::pocket::rings::inset_region;
use dc_cam::surface::Surface;
use dc_geometry::{
    Contour, Point, Polyline, Region, area_mm2, difference, intersection, nearest_point, nest,
    union,
};
use dc_project::{Boundary, Operation, OperationId, PocketOp, Project};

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
    /// How deep the stock it would meet is, mm: the stock top above its
    /// floor.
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

/// What Pocket `pocket` leaves with no stock above `floor_z_mm`, or
/// nothing when it does not count (the module's rule).
fn pocket_cleared(
    project: &Project,
    pocket: &PocketOp,
    floor_z_mm: f64,
    thickness_mm: f64,
) -> Vec<Region> {
    let depth_mm = pocket.depth_mm.filter(|d| d.is_finite() && *d > 0.0);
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
                Operation::SurfaceRough(rough)
                    if rough.enabled
                        && rough.targets.iter().any(|t| finish.targets.contains(t)) =>
                {
                    roughs.push(rough.id.clone());
                    // A rough that cannot be made clears nothing, and
                    // has its own error.
                    if let Ok(of) = Surface::of_rough(project, rough) {
                        let reach = match rough.boundary {
                            Boundary::Shapes { .. } => grown(of.domain(), of.tip().radius_mm()),
                            Boundary::AroundModel | Boundary::WholeStock => of.domain().to_vec(),
                        };
                        cleared.extend(intersection(&reach, &stock, TOLERANCE_MM));
                    }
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
            depth_mm: (surface.stock_top_z_mm() - surface.floor_z_mm()).max(0.0),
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

/// PHASE 7, SLICE 12 (THE SAFETY PASS): DELETE THIS FUNCTION AND ITS CALL
/// IN `emit` when `dc_gcode`'s safety pass gains `Material::Surface`.
///
/// Until then no program is written for a Surface Rough or a Surface
/// Finish: the safety pass has no material for one and refuses its first
/// cutting move by line number, which tells a user nothing. This says it
/// in plain words instead: one error, naming every enabled surface
/// operation among `ops`, so `check`, `export` and the app's Export step
/// all say why no program is written. It is the project's error and not
/// an operation's: nothing is wrong with the operations, whose toolpaths
/// are still generated, previewed, estimated and simulated, and whose
/// rows keep their own warnings. `None` when there is no surface
/// operation among `ops`.
pub(super) fn export_closed<'a>(ops: impl IntoIterator<Item = &'a Operation>) -> Option<Finding> {
    let mut seen: Vec<&OperationId> = Vec::new();
    for op in ops {
        if matches!(op, Operation::SurfaceRough(_) | Operation::SurfaceFinish(_))
            && !seen.contains(&op.id())
        {
            seen.push(op.id());
        }
    }
    if seen.is_empty() {
        return None;
    }
    let named: Vec<String> = seen.iter().map(|id| format!("operation `{id}`")).collect();
    let (are, they, them) = if named.len() == 1 {
        ("is", "it is", "it")
    } else {
        ("are", "they are", "them")
    };
    Some(Finding::error(format!(
        "this build of DreamCarve cannot export surface operations yet: {} {are} generated, previewed and simulated, but no program is written while {they} enabled; untick {them} to export the rest",
        named.join(" and ")
    )))
}
