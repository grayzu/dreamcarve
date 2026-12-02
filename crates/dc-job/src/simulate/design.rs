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
//! | Surface Finish | Its models' surface where its cutter's centre may be, raised by what it leaves, and its floor beside them |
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
//! ([`dc_sim::Design::keep_unless_asked_lower`]). A hidden model is
//! not kept, even when an operation cuts it: the kept surface is what
//! the Model layer shows, and what is hidden is not shown. The shapes an
//! enabled surface operation keeps out of stay at the stock's top
//! ([`dc_sim::Design::keep_regions`]). A project with no model keeps
//! nothing, and its design is what it was before models.

use dc_cam::surface::Surface;
use dc_geometry::{
    Contour, Point, Polyline, Rect, Region, as_circle, nearest_point, nest, offset_open,
};
use dc_project::{Board, Boundary, InstanceId, Operation, Project, Side, Tool};
use dc_sim::{BandSide, Design, Grid, KEPT_SHAPE};

use super::BoardPlan;
use crate::EmitOp;
use crate::model::{world_heights, world_surface};
use crate::preview::{Run, marks};

/// The design surface of `board` on `grid`: what `project`'s enabled
/// operations ask of it. `generated` are the project's runs, read for
/// where each Profile's path rides over its tabs. An operation is known
/// to the design by its place in the project's list.
#[must_use]
pub fn design(project: &Project, board: &BoardPlan, generated: &[EmitOp], grid: Grid) -> Design {
    let top_mm = board.thickness_mm;
    let mut design = Design::uncut(grid, top_mm);
    // Only the stock is asked anything: the male board is an Inlay's.
    if board.board != Board::Female {
        return design;
    }
    for (index, op) in project.operations.iter().enumerate() {
        let Ok(number) = u16::try_from(index) else {
            break;
        };
        if !op.enabled() {
            continue;
        }
        let tool = project.tools.iter().find(|t| &t.id == op.tool());
        match op {
            Operation::Pocket(pocket) => {
                if let (Some(depth_mm), Some(regions)) =
                    (pocket.depth_mm, regions_of(project, &pocket.targets))
                {
                    design.lower_regions(&regions, top_mm - depth_mm, number);
                }
            }
            Operation::Bore(bore) => {
                if let (Some(depth_mm), Some(paths)) =
                    (bore.depth_mm, placed(project, &bore.targets))
                {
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
                let (Some(depth_mm), Some(tool)) = (profile.depth_mm, tool) else {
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
                    for run in generated
                        .iter()
                        .filter(|r| r.op.id() == op.id() && r.board == board.board)
                    {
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
                if let Ok(surface) = Surface::of_finish(project, finish)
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
        if matches!(
            project.models.get(usize::from(owner)).map(|m| &m.shape),
            Some(dc_project::ModelShape::Heightmap(_))
        ) && let Some(heights) = finished_beside(project, &instance.id, area, cell_mm)
        {
            design.keep_unless_asked_lower(&heights, owner);
        }
    }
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
    let reaches: Vec<(Vec<Region>, f64)> = project
        .operations
        .iter()
        .filter_map(|op| match op {
            Operation::SurfaceFinish(finish)
                if finish.enabled && finish.targets.contains(instance) =>
            {
                let surface = Surface::of_finish(project, finish).ok()?;
                Some((surface.domain().to_vec(), surface.tip().radius_mm()))
            }
            _ => None,
        })
        .collect();
    if reaches.is_empty() {
        return None;
    }
    let near = |p: Point| {
        reaches.iter().any(|(domain, radius_mm)| {
            domain.iter().any(|region| {
                region.contains_point(p)
                    || std::iter::once(region.outer())
                        .chain(region.holes())
                        .filter_map(|contour| nearest_point(contour.polyline(), p))
                        .any(|nearest| nearest.gap_mm <= *radius_mm)
            })
        })
    };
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
