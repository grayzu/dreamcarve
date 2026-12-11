// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Where a surface operation cuts and how low
//! (`docs/specs/phase-7/design.md`, "The boundary, the floor and kept
//! material"): its targets placed on the stock, the domain its cutter's
//! centre may be in, its floor, and the tabs the floor rises over.
//!
//! No upstream. PureCutCNC's surface operations take their bounds from
//! its add and subtract features, which DreamCarve does not have; here
//! they come from the operation's `Boundary`, the Pockets, the placed
//! tabs and, in a project cut from two sides, the models' own tabs
//! (`boundary/model_tab.rs`). Everything is worked out from the project, never from
//! another operation's toolpath.
//!
//! Y-up: outlines are [`Region`]s, outers counter-clockwise and holes
//! clockwise (ADR-0001), grown and inset by distance, so no winding
//! rule is written here. A mirrored instance mirrors its model: the
//! mesh by [`TriMesh::map`], which also reverses its faces' winding,
//! and a heightmap by reading it through the inverse of the instance's
//! transform.

use super::heights::Picture;
use super::slice::SliceIndex;
use crate::error::{CamError, SurfaceTargetProblem};
use crate::pocket::rest::grow_region;
use crate::pocket::rings::inset_region;
use crate::targets::target_profiles;
use dc_geometry::{
    Affine3, Contour, Point, Polyline, Rect, Region, TriMesh, difference, nearest_point, nest,
    union,
};
use dc_project::{
    Boundary, InstanceId, LoadError, ModelShape, Operation, OperationId, PlacedTab, Project, Side,
};

/// The tolerance of the booleans that make a domain, mm: arcs are
/// chords within it. A thousandth of a millimetre, well inside
/// [`super::kept::KEPT_CONTACT_TOLERANCE_MM`].
pub(crate) const BOUNDARY_TOLERANCE_MM: f64 = 0.001;

/// How much wider than twice the tool and its leave a Surface Rough's
/// ring round the model is, mm, so that the one pass it is for fits
/// (upstream's envelope).
pub(crate) const ROUGH_RING_SLACK_MM: f64 = 0.001;

/// Two Pockets' floors nearer than this are one floor, mm.
const RECESS_FLOOR_MM: f64 = 1e-9;

/// How closely a placed tab's stretch of outline is sampled, mm.
const TAB_SAMPLE_MM: f64 = 0.25;

/// Which of the two surface operations bounds are being made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cut {
    /// A Surface Rough.
    Rough,
    /// A Surface Finish.
    Finish,
}

/// A target model as its instance places it on the stock.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    /// The instance.
    pub instance: InstanceId,
    /// The model's outline in project space, holes filled.
    pub outline: Vec<Region>,
    /// Where the model's lowest point is, mm above the stock bottom.
    pub z_bottom_mm: f64,
    /// Where its highest is.
    pub z_top_mm: f64,
    /// The model itself.
    pub placed: Placed,
}

/// A placed model's geometry.
#[derive(Debug, Clone)]
pub(crate) enum Placed {
    /// A mesh in project space, and its triangles filed for slicing.
    Mesh {
        /// The mesh, placed.
        mesh: TriMesh,
        /// Its slicing index.
        index: SliceIndex,
    },
    /// A heightmap.
    Picture(Picture),
    /// A contour heightmap: its terraces in project space, heights in
    /// mm above the stock bottom (contour heightmap design addendum,
    /// "dc-cam").
    Contour(dc_geometry::terrace::Terraces),
}

/// Target `instance_id` of operation `op`, placed: its model's own
/// heights, 0 at its lowest point, mapped onto the instance's
/// `z_bottom_mm` to `z_top_mm`, and its plan by the instance's
/// transform.
///
/// # Errors
///
/// [`CamError::UnknownInstance`], [`CamError::UnknownDefinition`],
/// [`CamError::SurfaceTarget`] with what is wrong, or
/// [`CamError::InvalidTarget`] when the outline cannot be placed.
pub(crate) fn target_of(
    project: &Project,
    op: &OperationId,
    instance_id: &InstanceId,
) -> Result<Target, CamError> {
    let refused = |problem| CamError::SurfaceTarget {
        op: op.clone(),
        instance: instance_id.clone(),
        problem,
    };
    let instance = project
        .instances
        .iter()
        .find(|i| &i.id == instance_id)
        .ok_or_else(|| CamError::UnknownInstance {
            op: op.clone(),
            instance: instance_id.clone(),
        })?;
    let definition = project
        .definitions
        .get(&instance.definition)
        .ok_or_else(|| CamError::UnknownDefinition {
            instance: instance.id.clone(),
            definition: instance.definition.clone(),
        })?;
    let model_id = definition
        .model
        .as_ref()
        .ok_or_else(|| refused(SurfaceTargetProblem::NotModel))?;
    let model = project
        .models
        .iter()
        .find(|m| &m.id == model_id)
        .ok_or_else(|| {
            refused(SurfaceTargetProblem::ModelMissing {
                model: model_id.clone(),
            })
        })?;
    let (z_bottom_mm, z_top_mm) = match (instance.z_bottom_mm, instance.z_top_mm) {
        (Some(bottom), Some(top)) if bottom.is_finite() && top.is_finite() && top > bottom => {
            (bottom, top)
        }
        _ => return Err(refused(SurfaceTargetProblem::NoHeights)),
    };
    let unreadable = |error: LoadError| match error {
        LoadError::Model { reason, .. } => refused(SurfaceTargetProblem::Unreadable(reason)),
        _ => CamError::internal("reading a model's geometry failed as reading a file does"),
    };
    let placed = match &model.shape {
        ModelShape::Mesh(_) => {
            let local = model
                .local_mesh()
                .map_err(unreadable)?
                .ok_or_else(|| CamError::internal("a mesh model has no mesh"))?;
            let stretch = (z_top_mm - z_bottom_mm) / local.bounds().height_mm();
            if !(stretch.is_finite() && stretch > 0.0) {
                return Err(refused(SurfaceTargetProblem::Flat));
            }
            // The plan transform keeps Z, so it does not matter that
            // the heights are set first.
            let place = Affine3::scale(1.0, 1.0, stretch)
                .then(Affine3::translate(0.0, 0.0, z_bottom_mm))
                .then(Affine3::from_plan(instance.transform));
            let mesh = local.map(&place)?;
            let index = SliceIndex::new(&mesh);
            Placed::Mesh { mesh, index }
        }
        ModelShape::Heightmap(_) => {
            let samples = model
                .local_heights()
                .map_err(unreadable)?
                .ok_or_else(|| CamError::internal("a heightmap model has no heights"))?;
            Placed::Picture(
                Picture::new(samples, instance.transform, z_bottom_mm, z_top_mm)
                    .ok_or_else(|| refused(SurfaceTargetProblem::NotPlaceable))?,
            )
        }
        ModelShape::Contour(_) => {
            let local = model
                .local_terraces()
                .map_err(unreadable)?
                .ok_or_else(|| CamError::internal("a contour heightmap has no terraces"))?;
            let span_mm = z_top_mm - z_bottom_mm;
            Placed::Contour(
                local
                    .placed(instance.transform, |f| z_bottom_mm + f * span_mm)
                    .map_err(|_| refused(SurfaceTargetProblem::NotPlaceable))?,
            )
        }
    };
    Ok(Target {
        instance: instance.id.clone(),
        outline: model_outline(project, op, instance_id)?,
        z_bottom_mm,
        z_top_mm,
        placed,
    })
}

/// The region `contour` alone encloses.
fn single_region(contour: Contour) -> Option<Region> {
    nest(vec![contour])
        .ok()
        .and_then(|(regions, _)| regions.into_iter().next())
}

/// The closed profiles of instance `instance_id`, placed.
fn contours_of(
    project: &Project,
    op: &OperationId,
    instance_id: &InstanceId,
) -> Result<Vec<Contour>, CamError> {
    target_profiles(project, op, std::slice::from_ref(instance_id))
        .map(|profile| profile?.contour())
        .collect()
}

/// A model instance's outline in project space: the area inside any of
/// its definition's profiles, which are the model seen from above with
/// its holes filled.
///
/// # Errors
///
/// [`CamError::InvalidTarget`] for a profile that is not a closed
/// outline or cannot be placed.
pub(crate) fn model_outline(
    project: &Project,
    op: &OperationId,
    instance_id: &InstanceId,
) -> Result<Vec<Region>, CamError> {
    let each: Vec<Region> = contours_of(project, op, instance_id)?
        .into_iter()
        .filter_map(single_region)
        .collect();
    Ok(united(&each))
}

/// The area a boundary's shapes enclose: each instance's closed
/// outlines nested, an outline inside another its hole, and the
/// instances' areas united.
///
/// # Errors
///
/// [`CamError::InvalidTarget`] for a profile that is open or cannot be
/// placed (`boundary_shape_open`), and [`CamError::Geometry`] when an
/// instance's outlines cross.
fn shapes_area(
    project: &Project,
    op: &OperationId,
    instances: &[InstanceId],
) -> Result<Vec<Region>, CamError> {
    let mut all = Vec::new();
    for instance_id in instances {
        let (regions, _) = nest(contours_of(project, op, instance_id)?)?;
        all.extend(regions);
    }
    Ok(united(&all))
}

/// `regions` as one area: overlapping ones joined.
pub(crate) fn united(regions: &[Region]) -> Vec<Region> {
    if regions.is_empty() {
        return Vec::new();
    }
    union(regions, &[], BOUNDARY_TOLERANCE_MM)
}

/// The area within `by_mm` of `regions`, joined; `regions` itself for a
/// distance of nothing or less.
pub(crate) fn grown(regions: &[Region], by_mm: f64) -> Vec<Region> {
    if by_mm <= 0.0 || by_mm.is_nan() {
        return united(regions);
    }
    let each: Vec<Region> = regions
        .iter()
        .flat_map(|r| grow_region(r, by_mm, BOUNDARY_TOLERANCE_MM))
        .collect();
    united(&each)
}

/// The part of `regions` more than `by_mm` from their edges.
pub(crate) fn inset(regions: &[Region], by_mm: f64) -> Vec<Region> {
    regions
        .iter()
        .flat_map(|r| inset_region(r, by_mm, BOUNDARY_TOLERANCE_MM))
        .collect()
}

/// The stock seen from above.
pub(crate) fn stock_area(project: &Project) -> Vec<Region> {
    let rect = Polyline::rect(
        Point::new(0.0, 0.0),
        project.stock.width_mm,
        project.stock.height_mm,
    );
    Contour::new(rect)
        .ok()
        .and_then(single_region)
        .into_iter()
        .collect()
}

/// The outlines of every model instance of `project` that is not among
/// `targets`, united: the neighbours an operation keeps out of.
///
/// # Errors
///
/// As [`model_outline`], for a neighbour whose outline cannot be
/// placed: what cannot be kept out of is not cut beside.
pub(crate) fn neighbours(
    project: &Project,
    op: &OperationId,
    targets: &[InstanceId],
) -> Result<Vec<Region>, CamError> {
    let mut all = Vec::new();
    for instance in &project.instances {
        let is_model = project
            .definitions
            .get(&instance.definition)
            .is_some_and(|d| d.model.is_some());
        if is_model && !targets.contains(&instance.id) {
            all.extend(model_outline(project, op, &instance.id)?);
        }
    }
    Ok(united(&all))
}

/// Where a surface operation's cutter may go, and what it must leave.
#[derive(Debug, Clone)]
pub(crate) struct Bounds {
    /// Where the cutter's centre may cut.
    pub domain: Vec<Region>,
    /// The shapes to keep out of: columns to the stock top.
    pub keep_out: Vec<Region>,
    /// The shapes to cut within, when the boundary names any:
    /// everything outside them is kept.
    pub within: Option<Vec<Region>>,
}

/// The bounds of operation `op` for a cutter of `radius_mm` leaving
/// `leave_mm` beside what it keeps out of (a rough's radial leave, a
/// finish's leave), round targets whose outline is `outline`, beside
/// `neighbours`:
///
/// - *Around the model*: the outline grown by the radius for a finish,
///   so its cutter reaches a diameter past the outline, and by
///   `beyond_mm` more (what a Waterline's rings stand off the model's
///   walls: its leave and its stand-off); and by `2 · (R + leave) +
///   0.001` for a rough, the ring one pass wide a finish with no larger
///   a tool needs cleared.
/// - *The whole stock*: the stock's rectangle, grown by the radius for
///   a rough.
/// - *Inside shapes*: the shapes to cut within, inset by the radius so
///   the cutter stays inside them, less the shapes to keep out of grown
///   by `R + leave`.
/// - Less, always, the neighbours grown by `R + leave`.
///
/// # Errors
///
/// [`CamError::SurfaceEmptyBoundary`] when nothing is left, and as
/// [`shapes_area`] for a boundary shape.
#[allow(clippy::too_many_arguments)] // each is one thing the bounds are made of
pub(crate) fn bounds_of(
    project: &Project,
    op: &OperationId,
    boundary: &Boundary,
    cut: Cut,
    radius_mm: f64,
    leave_mm: f64,
    beyond_mm: f64,
    outline: &[Region],
    neighbours: &[Region],
) -> Result<Bounds, CamError> {
    let clear_mm = radius_mm + leave_mm;
    let (reach, keep_out, within) = match boundary {
        Boundary::ToModelEdge | Boundary::AroundModel => {
            let by_mm = match cut {
                Cut::Finish => radius_mm + beyond_mm.max(0.0),
                Cut::Rough => 2.0 * clear_mm + ROUGH_RING_SLACK_MM,
            };
            (grown(outline, by_mm), Vec::new(), None)
        }
        Boundary::WholeStock => {
            let stock = stock_area(project);
            let reach = match cut {
                Cut::Finish => stock,
                Cut::Rough => grown(&stock, radius_mm),
            };
            (reach, Vec::new(), None)
        }
        Boundary::Shapes { within, keep_out } => {
            let within = shapes_area(project, op, within)?;
            let keep_out = shapes_area(project, op, keep_out)?;
            (inset(&within, radius_mm), keep_out, Some(within))
        }
    };
    let mut domain = reach;
    for avoid in [&keep_out[..], neighbours] {
        if !avoid.is_empty() && !domain.is_empty() {
            domain = difference(&domain, &grown(avoid, clear_mm), BOUNDARY_TOLERANCE_MM);
        }
    }
    if domain.is_empty() {
        return Err(CamError::SurfaceEmptyBoundary { op: op.clone() });
    }
    Ok(Bounds {
        domain,
        keep_out,
        within,
    })
}

/// The box round `regions`, grown by `by_mm`; `None` for none.
pub(crate) fn bounds_grown(regions: &[Region], by_mm: f64) -> Option<Rect> {
    let mut all: Option<Rect> = None;
    for rect in regions.iter().filter_map(|r| r.outer().polyline().bounds()) {
        all = Some(match all {
            None => rect,
            Some(a) => a.including(rect.min).including(rect.max),
        });
    }
    all.map(|r| Rect {
        min: Point::new(r.min.x - by_mm, r.min.y - by_mm),
        max: Point::new(r.max.x + by_mm, r.max.y + by_mm),
    })
}

/// How much of `inner`, mm², a region may leave outside `outer` and
/// still be inside it: a strip thinner than the tolerance along its
/// outline, which is the booleans' rounding.
fn noise_mm2(inner: &[Region]) -> f64 {
    let perimeter_mm: f64 = inner
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .map(|c| c.polyline().length_mm())
        .sum();
    BOUNDARY_TOLERANCE_MM * perimeter_mm
}

/// True when every part of `inner` is inside `outer`.
fn contains(outer: &[Region], inner: &[Region]) -> bool {
    if outer.is_empty() {
        return false;
    }
    let outside = difference(inner, outer, BOUNDARY_TOLERANCE_MM);
    dc_geometry::area_mm2(&outside) <= noise_mm2(inner)
}

/// Every enabled Pocket whose area, its targets' closed outlines nested
/// as it cuts them, contains every part of `outline`: each as its
/// floor, mm above the stock bottom (the stock top less its depth), and
/// its area. The lowest of the floors is the floor a surface operation
/// is raised to; each area bounds a Surface Rough's levels at and above
/// its floor (upstream's related subtracts). A Pocket under only part of
/// the outline does not count: the rest of the model stands on uncut
/// stock.
///
/// A Pocket whose own targets cannot be resolved is passed over: it
/// fails its own generation, and passing it over leaves this
/// operation's floor lower, at the models' own bottom, never below it.
pub(crate) fn containing_pockets(
    project: &Project,
    outline: &[Region],
    thickness_mm: f64,
) -> Vec<(f64, Vec<Region>)> {
    if outline.is_empty() {
        return Vec::new();
    }
    project
        .operations
        .iter()
        .filter_map(|operation| match operation {
            Operation::Pocket(pocket) if pocket.enabled => Some(pocket),
            _ => None,
        })
        .filter_map(|pocket| {
            let depth_mm = project
                .stock
                .resolve_depth_mm(pocket.depth, pocket.through_cut_allowance_mm)
                .ok()
                .filter(|d| d.is_finite() && *d > 0.0)?;
            let contours: Vec<Contour> = target_profiles(project, &pocket.id, &pocket.targets)
                .filter(|profile| profile.as_ref().map_or(true, |p| p.is_closed()))
                .map(|profile| profile.and_then(|p| p.contour()))
                .collect::<Result<_, _>>()
                .ok()?;
            let (area, _) = nest(contours).ok()?;
            contains(&area, outline).then_some((thickness_mm - depth_mm, area))
        })
        .collect()
}

/// The recess a model stands in: the areas, joined, of the Pockets of
/// `pockets` ([`containing_pockets`]) whose floor is the lowest, which
/// is the floor a surface operation on the model is raised to. `None`
/// when no Pocket contains the model.
///
/// Where several Pockets of different depths contain the model, a
/// shallower one has cleared more than this above its own floor. What
/// it cleared is taken as standing: a finish then keeps out of more
/// than is there, never less.
pub(crate) fn recess(pockets: &[(f64, Vec<Region>)]) -> Option<Vec<Region>> {
    let lowest_mm = pockets
        .iter()
        .map(|(floor_mm, _)| *floor_mm)
        .reduce(f64::min)?;
    let deepest: Vec<Region> = pockets
        .iter()
        .filter(|(floor_mm, _)| *floor_mm <= lowest_mm + RECESS_FLOOR_MM)
        .flat_map(|(_, area)| area.clone())
        .collect();
    let joined = united(&deepest);
    (!joined.is_empty()).then_some(joined)
}

/// The part of `domain` where a cutter of `radius_mm` is clear of the
/// walls of `recess`: inside it, the radius from its edge.
pub(crate) fn within_walls(domain: &[Region], recess: &[Region], radius_mm: f64) -> Vec<Region> {
    let room = inset(recess, radius_mm);
    if room.is_empty() || domain.is_empty() {
        return Vec::new();
    }
    dc_geometry::intersection(domain, &room, BOUNDARY_TOLERANCE_MM)
}

/// Which side of its outline a Profile's cutter runs, and so where a
/// tab of it stands.
#[derive(Debug, Clone)]
enum Kerf {
    /// Inside the outline.
    Inside(Region),
    /// Outside it.
    Outside(Region),
    /// On it, or beside an open path: either side.
    Both,
}

/// The material a tab leaves, seen from above, as a surface operation
/// with a cutter of some radius must treat it: a placed tab's stretch of
/// outline as wide as its Profile's kerf ([`KerfStrip`]), or a model
/// tab's bar across the cut round its model ([`model_tab::Bridge`]);
/// the whole grown by the cutter's radius.
#[derive(Debug, Clone)]
pub(crate) struct TabFootprint {
    /// The box round everything the footprint can hold: a point outside
    /// it is not asked anything more.
    reach: Option<Rect>,
    /// The surface operation's cutter radius, mm.
    radius_mm: f64,
    /// The tab's top, mm above the stock bottom.
    pub top_z_mm: f64,
    plan: Plan,
}

/// A tab's material seen from above, before the cutter's radius.
#[derive(Debug, Clone)]
enum Plan {
    /// A placed tab, as a Profile's tool leaves it.
    Kerf(KerfStrip),
    /// A model's tab, which the surface operations of both sides leave.
    Bridge(model_tab::Bridge),
}

/// A placed tab seen from above: the stretch of outline the tab is on,
/// as wide as the Profile's kerf on the kerf's side.
#[derive(Debug, Clone)]
struct KerfStrip {
    /// The stretch of the outline the tab is on, as points along it.
    stretch: Vec<Point>,
    /// Where the stretch starts and ends, mm along the outline. On a
    /// closed outline the start may be below 0 and the end past its
    /// length: the stretch runs through the outline's first point.
    span_mm: (f64, f64),
    /// The whole outline, placed.
    outline: Polyline,
    kerf: Kerf,
    /// How wide the kerf is from the outline, mm.
    kerf_mm: f64,
}

impl TabFootprint {
    /// The material the tab is, seen from above, without the cutter's
    /// radius. A Surface Rough keeps its cutter's edge out of this at
    /// the levels below the tab's top. For a placed tab, everything
    /// within the kerf's width of the stretch of outline the tab is on,
    /// either side of it: the side of the outline the kerf is not on is
    /// the model's own. For a model's tab, its bar outside the models.
    pub(crate) fn column(&self) -> Vec<Region> {
        match &self.plan {
            Plan::Kerf(strip) => strip.column(),
            Plan::Bridge(bridge) => bridge.column(),
        }
    }

    /// True when `p`, or any point within `extra_mm` of it, is in the
    /// footprint.
    pub(crate) fn holds(&self, p: Point, extra_mm: f64) -> bool {
        let near = self.reach.is_some_and(|r| {
            p.x >= r.min.x - extra_mm
                && p.x <= r.max.x + extra_mm
                && p.y >= r.min.y - extra_mm
                && p.y <= r.max.y + extra_mm
        });
        if !near {
            return false;
        }
        match &self.plan {
            Plan::Kerf(strip) => strip.holds(p, self.radius_mm, extra_mm),
            Plan::Bridge(bridge) => bridge.holds(p, self.radius_mm + extra_mm),
        }
    }
}

impl TabFootprint {
    /// True when `p` is in the tab's own material seen from above: the
    /// footprint without the cutter's radius, which no cutter's edge
    /// enters under the tab's top. What says where a tab holds a part
    /// (`held.rs`, S29).
    pub(crate) fn stands_at(&self, p: Point) -> bool {
        match &self.plan {
            Plan::Kerf(strip) => strip.holds(p, 0.0, 0.0),
            Plan::Bridge(bridge) => bridge.holds(p, 0.0),
        }
    }
}

impl KerfStrip {
    fn column(&self) -> Vec<Region> {
        let pieces: Vec<Region> = self
            .stretch
            .windows(2)
            .filter_map(|pair| match pair {
                [a, b] => crate::footprint::capsule(*a, *b, self.kerf_mm),
                _ => None,
            })
            .collect();
        united(&pieces)
    }

    /// True when `p`, or any point within `extra_mm` of it, is in the
    /// strip grown by a cutter's `radius_mm`.
    fn holds(&self, p: Point, radius_mm: f64, extra_mm: f64) -> bool {
        let d_mm = distance_to_path_mm(&self.stretch, p);
        if d_mm <= radius_mm + extra_mm {
            return true;
        }
        if d_mm > self.kerf_mm + radius_mm + extra_mm {
            return false;
        }
        // Farther than the cutter's radius from the stretch: in the
        // footprint only when abreast of the stretch, on the kerf's
        // side of the outline.
        let Some(near) = nearest_point(&self.outline, p) else {
            return false;
        };
        let beside_mm = radius_mm + extra_mm;
        if !self.abreast(near.along_mm, beside_mm) {
            return false;
        }
        let on_kerf_side = match &self.kerf {
            Kerf::Both => true,
            Kerf::Inside(region) => region.contains_point(p),
            Kerf::Outside(region) => !region.contains_point(p),
        };
        // A point just across the outline has neighbours on the kerf's
        // side.
        on_kerf_side || (extra_mm > 0.0 && near.gap_mm <= extra_mm)
    }

    /// True when a point `along_mm` along the outline is on the
    /// stretch, or within `beside_mm` of its ends.
    fn abreast(&self, along_mm: f64, beside_mm: f64) -> bool {
        let (from_mm, to_mm) = (self.span_mm.0 - beside_mm, self.span_mm.1 + beside_mm);
        let length_mm = self.outline.length_mm();
        let turns: &[f64] = if self.outline.is_closed() {
            &[-1.0, 0.0, 1.0]
        } else {
            &[0.0]
        };
        turns.iter().any(|turn| {
            let at_mm = along_mm + turn * length_mm;
            at_mm >= from_mm && at_mm <= to_mm
        })
    }
}

/// The distance from `p` to the path through `points`, mm; infinite for
/// no point.
fn distance_to_path_mm(points: &[Point], p: Point) -> f64 {
    let to_segment = |a: Point, b: Point| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let length_sq = dx * dx + dy * dy;
        let t = if length_sq > 0.0 {
            (((p.x - a.x) * dx + (p.y - a.y) * dy) / length_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
    };
    match points {
        [] => f64::INFINITY,
        [only] => only.distance_to(p),
        _ => points
            .windows(2)
            .filter_map(|pair| match pair {
                [a, b] => Some(to_segment(*a, *b)),
                _ => None,
            })
            .fold(f64::INFINITY, f64::min),
    }
}

/// The footprints of the placed tabs that hold `targets`: each tab on a
/// target's outline, once for every enabled Profile that names the
/// target, as that Profile's tool leaves it. A tab is as long as its
/// `width_mm` and half the Profile's tool at each end, since the
/// Profile centres it on its own path, which is not the outline.
pub(crate) fn tab_footprints(
    project: &Project,
    targets: &[InstanceId],
    radius_mm: f64,
) -> Vec<TabFootprint> {
    let mut footprints = Vec::new();
    for tab in project
        .tabs
        .iter()
        .filter(|t| targets.contains(&t.instance))
    {
        let Some((outline, at)) = tab_on_outline(project, tab) else {
            continue;
        };
        for operation in &project.operations {
            let Operation::Profile(profile) = operation else {
                continue;
            };
            if !profile.enabled || !profile.targets.contains(&tab.instance) {
                continue;
            }
            let Some(diameter_mm) = project
                .tools
                .iter()
                .find(|t| t.id == profile.tool)
                .map(|t| t.diameter_mm)
                .filter(|d| d.is_finite() && *d > 0.0)
            else {
                continue;
            };
            let region = || Contour::new(outline.clone()).ok().and_then(single_region);
            let (kerf, kerf_mm) = match profile.side {
                Side::Inside => match region() {
                    Some(region) => (Kerf::Inside(region), diameter_mm),
                    None => continue,
                },
                Side::Outside => match region() {
                    Some(region) => (Kerf::Outside(region), diameter_mm),
                    None => continue,
                },
                Side::OnLine => (Kerf::Both, diameter_mm / 2.0),
                Side::Left | Side::Right => (Kerf::Both, diameter_mm),
            };
            let half_mm = tab.width_mm / 2.0 + diameter_mm / 2.0;
            let (stretch, span_mm) = stretch_of(&outline, at, half_mm);
            let by_mm = kerf_mm + radius_mm;
            let reach = stretch
                .iter()
                .fold(None, |all: Option<Rect>, &p| {
                    Some(all.map_or(Rect::from_point(p), |r| r.including(p)))
                })
                .map(|r| Rect {
                    min: Point::new(r.min.x - by_mm, r.min.y - by_mm),
                    max: Point::new(r.max.x + by_mm, r.max.y + by_mm),
                });
            footprints.push(TabFootprint {
                reach,
                radius_mm,
                top_z_mm: tab.height_mm,
                plan: Plan::Kerf(KerfStrip {
                    stretch,
                    span_mm,
                    outline: outline.clone(),
                    kerf,
                    kerf_mm,
                }),
            });
        }
    }
    footprints
}

/// The outline `tab` is on, placed, and how far along it the tab is,
/// mm. `None` when its instance, definition or profile is not in the
/// project, or the outline cannot be placed.
fn tab_on_outline(project: &Project, tab: &PlacedTab) -> Option<(Polyline, f64)> {
    let instance = project.instances.iter().find(|i| i.id == tab.instance)?;
    let drawn = project
        .definitions
        .get(&instance.definition)?
        .profiles
        .get(tab.profile)?;
    let outline = instance.transform.apply_polyline(drawn).ok()?;
    let at = instance.transform.apply(Point::new(tab.x_mm, tab.y_mm));
    let along_mm = nearest_point(&outline, at)?.along_mm;
    Some((outline, along_mm))
}

/// Points along `outline` from `half_mm` before `at_mm` to `half_mm`
/// after it, every [`TAB_SAMPLE_MM`] or closer, and where along the
/// outline they start and end: round a closed outline past its start,
/// and no farther than an open one's ends.
fn stretch_of(outline: &Polyline, at_mm: f64, half_mm: f64) -> (Vec<Point>, (f64, f64)) {
    let length_mm = outline.length_mm();
    if !(length_mm > 0.0 && half_mm.is_finite() && half_mm >= 0.0) {
        return (Vec::new(), (0.0, 0.0));
    }
    let closed = outline.is_closed();
    let (from_mm, to_mm) = if closed {
        // More than the whole outline is the whole outline, once.
        let half_mm = half_mm.min(length_mm / 2.0);
        (at_mm - half_mm, at_mm + half_mm)
    } else {
        ((at_mm - half_mm).max(0.0), (at_mm + half_mm).min(length_mm))
    };
    let span_mm = (to_mm - from_mm).max(0.0);
    // A tab is millimetres long; the cap is for one that is not.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 8..=100 000"
    )]
    let steps = (span_mm / TAB_SAMPLE_MM).ceil().clamp(8.0, 100_000.0) as u32;
    let points = (0..=steps)
        .filter_map(|step| {
            let along_mm = from_mm + span_mm * f64::from(step) / f64::from(steps);
            let along_mm = if closed {
                along_mm.rem_euclid(length_mm)
            } else {
                along_mm
            };
            outline.point_at(along_mm).map(|(point, _)| point)
        })
        .collect();
    (points, (from_mm, to_mm))
}

pub(crate) mod model_tab;

#[cfg(test)]
mod tests;
