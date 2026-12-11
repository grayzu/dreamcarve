// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What a project's operations ask of a board (phase 6 functional spec,
//! capability 119; `docs/specs/phase-6/design.md`, "Algorithms → The
//! design surface"): the surface their shapes and depths describe, cut
//! with a perfectly sharp tool, for the check for uncut material to
//! compare the simulated stock with.
//!
//! Each operation's shapes are found from the project, the way the
//! safety pass finds an operation's material (`dc_gcode::material`):
//! its targets' outlines as placed, closed ones nested into regions with
//! their islands. Nothing is read from a generator but the stretches of
//! a Profile's path that ride over its tabs, which the preview finds for
//! the Viewport already.
//!
//! | Operation | What it asks for |
//! | --- | --- |
//! | Pocket | Its regions at its depth |
//! | Profile | A trench its tool's width wide beside its outlines (Inside, Outside), or what its tool sweeps along them (On line, Left, Right), at its depth, less its tabs |
//! | Bore | Its circles at its depth |
//! | V-Carve | In its regions, as deep as a sharp V of its bit's angle reaches from the nearest edge, no deeper than its flat depth |
//! | Surface Finish | Its models' surface where its cutter's centre may be, raised by what it leaves, and beside them its floor, or what its boundary continues the surface at |
//! | Drill, Engrave, Inlay, Photo V-Carve, Surface Rough | Nothing |
//!
//! A Surface Finish's surface is the one its generator follows
//! ([`dc_cam::surface::Surface::of_finish`], made again from the
//! project: nothing is read from its toolpath), sampled in the
//! simulation's own cell size. A Surface Rough leaves a skin on purpose
//! and asks for nothing (phase 7 functional spec, capability 151).
//!
//! Every visible model is material that must stay (phase 7 functional
//! spec, capabilities 133, 151 and 152; `docs/specs/phase-7/design.md`,
//! "Gouges" and "Seeing a model"): its heights where the project puts
//! it, on the simulation's own cells, kept in the design whether or not
//! an operation names it ([`dc_sim::Design::keep`]). Beside a
//! heightmap its surface continues flat at its edge's height, as the
//! surface operations cut it (the maintainer's decision of 2026-12-02),
//! and that is kept too where a Surface Finish of the heightmap reaches,
//! except in a cell an operation asks lower on purpose, a cut-out or a
//! Pocket through the margin
//! ([`dc_sim::Design::keep_unless_asked_lower`]). Round a mesh a finish
//! *To the model's edge* continues the surface at the model's rim (the
//! decision of 2026-12-06), and that is kept by the same rule: where
//! the finish reaches, unless an operation, the Profile that cuts the
//! part out, asks lower. A hidden model is
//! not kept, even when an operation cuts it: the kept surface is what
//! the Model layer shows, and what is hidden is not shown. The shapes an
//! enabled surface operation keeps out of stay at the stock's top
//! ([`dc_sim::Design::keep_regions`]). A project with no model keeps
//! nothing, and its design is what it was before models.
//!
//! **A design a face** (two-sided functional spec, capability 166;
//! `docs/specs/phase-7/two-sided-design.md`, "The stock from both
//! faces", "Compare, per face"). A two-sided stock has a design for
//! each face, made by the same code in that side's view
//! ([`crate::sides::view`]): the side's own operations, its Profile
//! tabs, and every model as that side sees it, from below for the
//! bottom. It is in the side's frame, as the face's field is, so the
//! two are compared cell for cell. An operation is still known by its
//! place in the *project's* list, whichever view it was read in. One
//! thing differs from what the side cuts: a Surface Finish is asked for
//! what it would cut with *Past the edge line* no less than 0, so a
//! side stopped short of the edge line has what it left reported as
//! uncut material.

use std::borrow::Cow;

use dc_cam::surface::Surface;
use dc_geometry::{
    Contour, Point, Polyline, Rect, Region, as_circle, nearest_point, nest, offset_open,
};
use dc_project::{Board, Boundary, Face, InstanceId, Operation, Project, Side, Tool};
use dc_sim::{BandSide, Design, Grid, KEPT_SHAPE};

use super::BoardPlan;
use crate::EmitOp;
use crate::model::{world_heights, world_surface};
use crate::preview::{Run, marks};

/// The design surface of `board` on `grid`: what `project`'s enabled
/// operations ask of it. `generated` are the project's runs, read for
/// where each Profile's path rides over its tabs. An operation is known
/// to the design by its place in the project's list.
///
/// For a two-sided project this is the top face's design
/// ([`design_on`]).
#[must_use]
pub fn design(project: &Project, board: &BoardPlan, generated: &[EmitOp], grid: Grid) -> Design {
    design_on(project, board, generated, grid, Face::Top)
}

/// The design surface of the face `face` of `board` on `grid`, in that
/// side's own frame (module docs, "A design a face"): what the side's
/// enabled operations ask of it, and the models as the side sees them.
/// For a project with one side the top's is [`design`] as it always
/// was, and the bottom's asks nothing.
#[must_use]
pub fn design_on(
    project: &Project,
    board: &BoardPlan,
    generated: &[EmitOp],
    grid: Grid,
    face: Face,
) -> Design {
    let top_mm = board.thickness_mm;
    let mut design = Design::uncut(grid, top_mm);
    // Only the stock is asked anything: the male board is an Inlay's.
    if board.board != Board::Female {
        return design;
    }
    // The side's view: the project itself for a project with one side.
    // A side that has no view (the bottom of one side) asks nothing.
    let whole = project;
    let Ok(view) = crate::sides::view(whole, face) else {
        return design;
    };
    let one_sided = matches!(view, Cow::Borrowed(_));
    let project: &Project = &view;
    for (index, op) in project.operations.iter().enumerate() {
        // An operation's number is its place in the project's list. A
        // view holds its own side's operations alone, so there it is
        // found again by its id.
        let index = if one_sided {
            Some(index)
        } else {
            whole.operations.iter().position(|o| o.id() == op.id())
        };
        let Some(index) = index else {
            continue;
        };
        let Ok(number) = u16::try_from(index) else {
            break;
        };
        if !op.enabled() {
            continue;
        }
        let tool = project.tools.iter().find(|t| &t.id == op.tool());
        match op {
            Operation::Pocket(pocket) => {
                if let (Some(depth_mm), Some(regions)) = (
                    op.cut_depth_mm(&project.stock),
                    regions_of(project, &pocket.targets),
                ) {
                    design.lower_regions(&regions, top_mm - depth_mm, number);
                }
            }
            Operation::Bore(bore) => {
                if let (Some(depth_mm), Some(paths)) = (
                    op.cut_depth_mm(&project.stock),
                    placed(project, &bore.targets),
                ) {
                    let holes: Vec<Polyline> = paths
                        .iter()
                        .filter_map(|p| as_circle(p, project.flatten_tolerance_mm))
                        .map(|(centre, radius_mm)| Polyline::circle(centre, radius_mm))
                        .collect();
                    if let Some(regions) = nested(holes) {
                        design.lower_regions(&regions, top_mm - depth_mm, number);
                    }
                }
            }
            Operation::Profile(profile) => {
                let (Some(depth_mm), Some(tool)) = (op.cut_depth_mm(&project.stock), tool) else {
                    continue;
                };
                let z_mm = top_mm - depth_mm;
                let radius_mm = tool.diameter_mm / 2.0;
                match profile.side {
                    Side::Inside | Side::Outside => {
                        let side = if profile.side == Side::Inside {
                            BandSide::Inside
                        } else {
                            BandSide::Outside
                        };
                        if let Some(regions) = regions_of(project, &profile.targets) {
                            design.lower_band(&regions, tool.diameter_mm, side, z_mm, number);
                        }
                    }
                    Side::OnLine => {
                        if let Some(paths) = placed(project, &profile.targets) {
                            design.lower_near(&paths, radius_mm, z_mm, number);
                        }
                    }
                    Side::Left | Side::Right => {
                        let left_mm = if profile.side == Side::Left {
                            radius_mm
                        } else {
                            -radius_mm
                        };
                        if let Some(paths) = placed(project, &profile.targets) {
                            let beside: Vec<Polyline> = paths
                                .iter()
                                .filter(|p| !p.is_closed())
                                .flat_map(|p| offset_open(p, left_mm))
                                .collect();
                            design.lower_near(&beside, radius_mm, z_mm, number);
                        }
                    }
                }
                if let Some(tab_top_mm) = tab_top_mm(project, op) {
                    for run in generated.iter().filter(|r| {
                        r.op.id() == op.id() && r.board == board.board && r.face == face
                    }) {
                        let rides = marks(&Run::from(run)).tab_marks;
                        // A cell of margin: the trench's edge is the grid's.
                        design.raise_near(&rides, radius_mm + grid.cell_mm(), tab_top_mm, number);
                    }
                }
            }
            Operation::VCarve(carve) => {
                let slope = tool.and_then(Tool::carve_profile).map(|p| p.slope());
                if let (Some(slope), Some(regions)) = (slope, regions_of(project, &carve.targets)) {
                    design.lower_cone(
                        &regions,
                        top_mm - carve.start_depth_mm,
                        slope,
                        carve.flat_depth_mm,
                        number,
                    );
                }
            }
            Operation::SurfaceFinish(finish) => {
                // The surface the generator follows, made again from
                // the project. One that cannot be made asks nothing:
                // the operation's own error says why.
                // In a two-sided project it is asked to reach the edge
                // line at least: what a side stopped short of it leaves
                // is uncut material (capability 162).
                let to_the_edge;
                let asked = if !one_sided && finish.past_edge_mm < 0.0 {
                    to_the_edge = dc_project::SurfaceFinishOp {
                        past_edge_mm: 0.0,
                        ..finish.clone()
                    };
                    &to_the_edge
                } else {
                    finish
                };
                if let Ok(surface) = Surface::of_finish(project, asked)
                    && let Ok((heights, _)) = surface.grid(grid.cell_mm())
                {
                    design.lower_to(&heights, finish.leave_mm, surface.domain(), number);
                }
                keep_shapes(project, &finish.boundary, &mut design);
            }
            // A rough leaves a skin on purpose: it asks for nothing.
            Operation::SurfaceRough(rough) => {
                keep_shapes(project, &rough.boundary, &mut design);
            }
            Operation::Drill(_)
            | Operation::Engrave(_)
            | Operation::Inlay(_)
            | Operation::PhotoVCarve(_) => {}
        }
    }
    keep_models(project, board, &mut design);
    design
}

/// Keeps at the stock's top the shapes a surface operation's `boundary`
/// keeps out of (phase 7 functional spec, capabilities 147 and 152).
fn keep_shapes(project: &Project, boundary: &Boundary, design: &mut Design) {
    if let Boundary::Shapes { keep_out, .. } = boundary
        && !keep_out.is_empty()
        && let Some(regions) = regions_of(project, keep_out)
        && !regions.is_empty()
    {
        design.keep_regions(&regions, f64::INFINITY, KEPT_SHAPE);
    }
}

/// Keeps every visible model's heights in `design`, each as the model's
/// place in the project's list. A model that cannot be read or placed
/// keeps nothing: validation says what is wrong with it.
fn keep_models(project: &Project, board: &BoardPlan, design: &mut Design) {
    let area = Rect {
        min: Point::new(0.0, 0.0),
        max: Point::new(board.width_mm, board.height_mm),
    };
    let cell_mm = design.grid().cell_mm();
    for instance in project.instances.iter().filter(|i| i.visible) {
        let Some(model) = project
            .definitions
            .get(&instance.definition)
            .and_then(|definition| definition.model.as_ref())
        else {
            continue;
        };
        let Some(owner) = project
            .models
            .iter()
            .position(|m| m.id == *model)
            .and_then(|at| u16::try_from(at).ok())
        else {
            continue;
        };
        if let Ok(heights) = world_heights(project, &instance.id, area, cell_mm) {
            design.keep(&heights, owner);
        }
        // Beside a heightmap its surface continues at its edge's height,
        // as the surface operations cut it: kept where a Surface Finish
        // of it reaches, except where an operation cuts the margin on
        // purpose.
        // Round a mesh the surface continues at its rim for a finish
        // *To the model's edge* (the decision of 2026-12-06), and is
        // kept by the same rule.
        let beside = match project.models.get(usize::from(owner)).map(|m| &m.shape) {
            Some(dc_project::ModelShape::Heightmap(_) | dc_project::ModelShape::Contour(_)) => {
                finished_beside(project, &instance.id, area, cell_mm)
            }
            Some(dc_project::ModelShape::Mesh(_)) => {
                finished_to_edge(project, &instance.id, area, cell_mm)
            }
            None => None,
        };
        if let Some(heights) = beside {
            design.keep_unless_asked_lower(&heights, owner);
        }
    }
}

/// True when `p` is where the cutter of the finish whose surface is
/// `surface` can be over: its centre in the finish's domain, or within
/// its radius of it.
fn reached(surface: &Surface, p: Point) -> bool {
    let radius_mm = surface.tip().radius_mm();
    surface.domain().iter().any(|region| {
        region.contains_point(p)
            || std::iter::once(region.outer())
                .chain(region.holes())
                .filter_map(|contour| nearest_point(contour.polyline(), p))
                .any(|nearest| nearest.gap_mm <= radius_mm)
    })
}

/// The surfaces of the enabled Surface Finishes that name `instance`
/// and that `wanted` takes.
fn finishes_of(
    project: &Project,
    instance: &InstanceId,
    wanted: impl Fn(&dc_project::SurfaceFinishOp) -> bool,
) -> Vec<Surface> {
    project
        .operations
        .iter()
        .filter_map(|op| match op {
            Operation::SurfaceFinish(finish)
                if finish.enabled && finish.targets.contains(instance) && wanted(finish) =>
            {
                Surface::of_finish(project, finish).ok()
            }
            _ => None,
        })
        .collect()
}

/// The surface mesh instance `instance` continues with outside its
/// outline, over `area` in cells of `cell_mm`, where an enabled Surface
/// Finish *To the model's edge* that names it reaches ([`reached`]):
/// each such cell holds what the finish's own surface continues at
/// over its middle ([`Surface::continued_at`], the one definition the
/// generators and the safety pass read), the models' rim. That is where
/// the finish follows the continued surface, so where a cut below it
/// is a gouge; farther out it is stock any operation may cut. `None`
/// when no such finish names it.
fn finished_to_edge(
    project: &Project,
    instance: &InstanceId,
    area: Rect,
    cell_mm: f64,
) -> Option<dc_geometry::HeightGrid> {
    let finishes = finishes_of(project, instance, |finish| {
        finish.boundary == Boundary::ToModelEdge
    });
    if finishes.is_empty() {
        return None;
    }
    dc_geometry::HeightGrid::from_fn(area, cell_mm, |cell| {
        let middle = Point::new(
            f64::midpoint(cell.min.x, cell.max.x),
            f64::midpoint(cell.min.y, cell.max.y),
        );
        finishes
            .iter()
            // The box round everything the cutter can be over first:
            // most of a board is far from any model.
            .filter(|surface| {
                let area = surface.area();
                middle.x >= area.min.x
                    && middle.x <= area.max.x
                    && middle.y >= area.min.y
                    && middle.y <= area.max.y
                    && reached(surface, middle)
            })
            .filter_map(|surface| surface.continued_at(middle))
            .reduce(f64::max)
    })
    .ok()
}

/// The surface heightmap instance `instance` continues with beyond its
/// rectangle ([`world_surface`]), over `area` in cells of `cell_mm`,
/// where an enabled Surface Finish that names it reaches: each cell
/// whose middle the finish's cutter can be over, its centre in the
/// finish's domain or within its radius of it. That is where the finish
/// follows the continued surface, so where a cut below it is a gouge;
/// farther out the margin is stock any operation may cut, as beside a
/// mesh. `None` when no finish names it, or nothing can be made.
fn finished_beside(
    project: &Project,
    instance: &InstanceId,
    area: Rect,
    cell_mm: f64,
) -> Option<dc_geometry::HeightGrid> {
    let finishes = finishes_of(project, instance, |_| true);
    if finishes.is_empty() {
        return None;
    }
    let near = |p: Point| finishes.iter().any(|surface| reached(surface, p));
    let continued = world_surface(project, instance, area, cell_mm).ok()?;
    dc_geometry::HeightGrid::from_fn(area, cell_mm, |cell| {
        let middle = Point::new(
            f64::midpoint(cell.min.x, cell.max.x),
            f64::midpoint(cell.min.y, cell.max.y),
        );
        let (i, j) = continued.cell_at(middle)?;
        let z_mm = continued.z_mm(i, j)?;
        near(middle).then_some(z_mm)
    })
    .ok()
}

/// The top of the tallest tab `op` leaves, mm above the board's bottom:
/// of its placed tabs and of its tab request. `None` for an operation
/// with no tab.
fn tab_top_mm(project: &Project, op: &Operation) -> Option<f64> {
    let Operation::Profile(profile) = op else {
        return None;
    };
    let placed = project
        .tabs
        .iter()
        .filter(|tab| profile.targets.contains(&tab.instance))
        .map(|tab| tab.height_mm);
    let asked = profile.tabs.as_ref().map(|spec| spec.height_mm);
    placed.chain(asked).fold(None, |top: Option<f64>, h| {
        Some(top.map_or(h, |t| t.max(h)))
    })
}

/// The outlines of `targets` as placed on the board; `None` when a
/// target or its definition is not in the project.
fn placed(project: &Project, targets: &[InstanceId]) -> Option<Vec<Polyline>> {
    let mut paths = Vec::new();
    for id in targets {
        let instance = project.instances.iter().find(|i| &i.id == id)?;
        let definition = project.definitions.get(&instance.definition)?;
        for polyline in &definition.profiles {
            paths.push(instance.transform.apply_polyline(polyline).ok()?);
        }
    }
    Some(paths)
}

/// The closed outlines of `targets` as regions, islands as holes.
fn regions_of(project: &Project, targets: &[InstanceId]) -> Option<Vec<Region>> {
    nested(
        placed(project, targets)?
            .into_iter()
            .filter(Polyline::is_closed)
            .collect(),
    )
}

/// `outlines` nested into regions; `None` when one is no simple outline.
fn nested(outlines: Vec<Polyline>) -> Option<Vec<Region>> {
    let contours: Option<Vec<Contour>> =
        outlines.into_iter().map(|p| Contour::new(p).ok()).collect();
    let (regions, _) = nest(contours?).ok()?;
    Some(regions)
}
