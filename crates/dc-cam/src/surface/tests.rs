// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tests of [`Surface`] as a whole, and the projects the modules' own
//! tests build theirs from.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]

mod held;
mod sides;
mod tabs;
mod toothed;

use super::*;
use crate::WarningCode;
use crate::error::{SurfaceCutterProblem, SurfaceTargetProblem};
use dc_geometry::mesh::shapes::{self, ExactShape};
use dc_geometry::{Polyline, Transform, Vertex, assert_approx_eq};
use dc_project::test_support::{
    relief_project, sample_project, sample_surface_finish, sample_surface_rough, tool_6_35_upcut,
    tool_ball_3_175, tool_tbn_fine, tool_v_bit_90,
};
use dc_project::{
    DefinitionId, FeatureDefinition, FeatureInstance, MeshData, MeshModel, MeshUnits, Model,
    ModelId, ModelShape, Operation, Tool, ToolId, ToolKind, UpAxis,
};
use std::sync::Arc;

/// `mesh` as a model a file gave: its numbers in single precision,
/// millimetres, Z up.
pub(super) fn mesh_model(id: &str, mesh: &TriMesh) -> Model {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a file holds single precision"
    )]
    let positions: Vec<[f32; 3]> = mesh
        .positions()
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    Model {
        id: ModelId::new(id),
        name: id.to_owned(),
        source: None,
        shape: ModelShape::Mesh(MeshModel {
            units: MeshUnits::Mm,
            up: UpAxis::Z,
            flipped: false,
            turn_x_deg: 0.0,
            turn_y_deg: 0.0,
            data: Arc::new(MeshData::from_buffers(&positions, mesh.triangles())),
        }),
        seen_from: dc_project::Face::Top,
    }
}

/// A project with no shape and no operation on stock `width_mm` ×
/// `height_mm` × `thickness_mm`, with four tools: `t1` a 6.35 mm end
/// mill, `t2` a 3.175 mm ball nose, `t3` a 90° V-bit and `t4` the fine
/// tapered ball nose.
pub(super) fn bare_project(width_mm: f64, height_mm: f64, thickness_mm: f64) -> Project {
    let mut project = sample_project();
    project.stock.width_mm = width_mm;
    project.stock.height_mm = height_mm;
    project.stock.thickness_mm = Some(thickness_mm);
    project.operations.clear();
    project.instances.clear();
    project.definitions.clear();
    let renamed = |tool: Tool, id: &str| Tool {
        id: ToolId::new(id),
        ..tool
    };
    project.tools = vec![
        tool_6_35_upcut(),
        tool_ball_3_175(),
        renamed(tool_v_bit_90(), "t3"),
        renamed(tool_tbn_fine(), "t4"),
    ];
    project
}

/// Adds to `project` a definition `d-<instance>` with `profiles` and an
/// instance `instance` of it placed by `transform`, of `model` when one
/// is named, from `z.0` to `z.1`.
pub(super) fn place(
    project: &mut Project,
    instance: &str,
    model: Option<&str>,
    profiles: Vec<Polyline>,
    transform: Transform,
    z: Option<(f64, f64)>,
) {
    let definition = FeatureDefinition {
        id: DefinitionId::new(format!("d-{instance}")),
        name: instance.to_owned(),
        shape: None,
        profiles,
        model: model.map(ModelId::new),
    };
    project.instances.push(FeatureInstance {
        id: InstanceId::new(instance),
        definition: definition.id.clone(),
        transform,
        name: instance.to_owned(),
        visible: true,
        locked: false,
        construction: false,
        group: None,
        z_top_mm: z.map(|(_, top)| top),
        z_bottom_mm: z.map(|(bottom, _)| bottom),
    });
    project
        .definitions
        .insert(definition.id.clone(), definition);
}

/// A rectangle from the origin as an outline.
pub(super) fn rect(width_mm: f64, height_mm: f64) -> Polyline {
    Polyline::rect(Point::new(0.0, 0.0), width_mm, height_mm)
}

/// The wedge the tests stand on the stock: 30 mm along X, 20 mm along
/// Y, rising from nothing at X = 0 to 10 mm at X = 30. Every number of
/// it is exact in single precision.
pub(super) fn wedge() -> shapes::ExactShape {
    shapes::wedge(30.0, 20.0, 10.0)
}

/// A 100 × 80 × 20 mm stock with the wedge as model `m1`, instance
/// `w`, placed by `transform` with its bottom at 5 mm and its top at
/// 15 mm: its own height.
pub(super) fn wedge_project(transform: Transform) -> Project {
    let mut project = bare_project(100.0, 80.0, 20.0);
    project.models.push(mesh_model("m1", wedge().mesh()));
    place(
        &mut project,
        "w",
        Some("m1"),
        vec![rect(30.0, 20.0)],
        transform,
        Some((5.0, 15.0)),
    );
    project
}

/// The wedge standing at (20, 30).
pub(super) fn wedge_at_20_30() -> Project {
    wedge_project(Transform::translate(20.0, 30.0))
}

/// The convex outline of `mesh` seen from above, counter-clockwise: the
/// six shapes are all convex in plan.
pub(super) fn hull(mesh: &TriMesh) -> Polyline {
    let mut points: Vec<Point> = mesh.positions().iter().map(|p| p.xy()).collect();
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup_by(|a, b| a.distance_to(*b) < 1e-9);
    let turn = |o: Point, a: Point, b: Point| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let chain = |points: &mut dyn Iterator<Item = Point>| {
        let mut out: Vec<Point> = Vec::new();
        for p in points {
            while out.len() >= 2 && turn(out[out.len() - 2], out[out.len() - 1], p) <= 1e-12 {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut ring = chain(&mut points.iter().copied());
    ring.extend(chain(&mut points.iter().rev().copied()));
    Polyline::new(ring.iter().map(|p| Vertex::line(p.x, p.y)).collect(), true)
}

/// A shape standing on the stock, and its top surface where it stands.
pub(super) struct Stood {
    pub project: Project,
    pub shape: ExactShape,
    pub at: Point,
    pub z_bottom_mm: f64,
}

impl Stood {
    /// The model's top over `p`, mm above the stock bottom.
    pub(super) fn top_mm(&self, p: Point) -> Option<f64> {
        self.shape
            .top_mm(Point::new(p.x - self.at.x, p.y - self.at.y))
            .map(|z| z + self.z_bottom_mm)
    }
}

/// `shape` as model `m1`, instance `s`, on a 100 × 80 mm stock
/// `thickness_mm` thick, its own origin at `at` and its bottom
/// `z_bottom_mm` above the stock's, at its own height.
pub(super) fn stood(shape: ExactShape, at: Point, z_bottom_mm: f64, thickness_mm: f64) -> Stood {
    let mut project = bare_project(100.0, 80.0, thickness_mm);
    project.models.push(mesh_model("m1", shape.mesh()));
    let height_mm = shape.mesh().bounds().height_mm();
    place(
        &mut project,
        "s",
        Some("m1"),
        vec![hull(shape.mesh())],
        Transform::translate(at.x, at.y),
        Some((z_bottom_mm, z_bottom_mm + height_mm)),
    );
    Stood {
        project,
        shape,
        at,
        z_bottom_mm,
    }
}

/// A Surface Finish of `targets` with tool `tool`, around the model.
pub(super) fn finish_of(targets: &[&str], tool: &str) -> SurfaceFinishOp {
    SurfaceFinishOp {
        targets: targets.iter().map(|t| InstanceId::new(*t)).collect(),
        tool: ToolId::new(tool),
        ..sample_surface_finish()
    }
}

/// A Surface Rough of `targets` with the end mill `t1`, leaving
/// nothing, around the model.
pub(super) fn rough_of(targets: &[&str]) -> SurfaceRoughOp {
    SurfaceRoughOp {
        targets: targets.iter().map(|t| InstanceId::new(*t)).collect(),
        leave_radial_mm: 0.0,
        leave_axial_mm: 0.0,
        ..sample_surface_rough()
    }
}

/// `warnings` but for `surface_frees_model`: most of the tests' shapes
/// stand on the stock's bottom and are cut round down to their base,
/// which frees them and is said (2026-12-06; `rim::tests` and
/// `boundary::tests` hold that warning itself).
pub(super) fn but_freed(warnings: &[Warning]) -> Vec<Warning> {
    warnings
        .iter()
        .filter(|w| w.code() != WarningCode::SurfaceFreesModel)
        .cloned()
        .collect()
}

/// True when `p` is in one of `regions`.
pub(super) fn within(regions: &[Region], p: Point) -> bool {
    regions.iter().any(|r| r.contains_point(p))
}

/// Both surface operations of the relief are generated: a project that
/// holds them loads, saves, validates and cuts (slices 10 and 11).
#[test]
fn both_surface_operations_are_generated() {
    let project = relief_project();
    let (rough, _) = generate_surface_rough(&project, &sample_surface_rough()).unwrap();
    assert!(!rough.moves.is_empty());
    let (finish, warnings) = generate_surface_finish(&project, &sample_surface_finish()).unwrap();
    assert!(!finish.moves.is_empty());
    assert!(warnings.is_empty(), "{warnings:?}");
}

/// Design, "Targets": a model's own heights, 0 at its lowest point,
/// are mapped onto its instance's bottom and top, and its plan by the
/// instance's transform. The wedge at (20, 30) from 5 to 15 mm is at
/// its own size; from 2 to 18 mm it is stretched in Z alone, so half
/// way along it is at 2 + 8.
#[test]
fn targets_stand_where_their_instances_put_them() {
    let project = wedge_at_20_30();
    let surface = Surface::of_finish(&project, &finish_of(&["w"], "t2")).unwrap();
    assert_approx_eq!(surface.model_top_z_mm(), 15.0, 1e-12);
    assert_approx_eq!(surface.stock_top_z_mm(), 20.0, 1e-12);
    assert_approx_eq!(surface.floor_z_mm(), 5.0, 1e-12);
    let (grid, warning) = surface.model_grid(0.25).unwrap();
    assert!(warning.is_none());
    // The cell over (35, 40), half way along the ramp, holds the ramp
    // between 5 + 5 and a cell's rise more.
    let (i, j) = grid.cell_at(Point::new(35.0, 40.0)).unwrap();
    let z_mm = grid.z_mm(i, j).unwrap();
    assert!((10.0..=10.0 + 0.25 / 3.0 + 1e-9).contains(&z_mm), "{z_mm}");
    // Off the model there is no model.
    let (i, j) = grid.cell_at(Point::new(19.0, 40.0)).unwrap();
    assert!(grid.z_mm(i, j).is_none());

    let mut stretched = project;
    stretched.instances[0].z_bottom_mm = Some(2.0);
    stretched.instances[0].z_top_mm = Some(18.0);
    let surface = Surface::of_finish(&stretched, &finish_of(&["w"], "t2")).unwrap();
    let (grid, _) = surface.model_grid(0.25).unwrap();
    let (i, j) = grid.cell_at(Point::new(35.0, 40.0)).unwrap();
    let z_mm = grid.z_mm(i, j).unwrap();
    assert!(
        (10.0..=10.0 + 1.6 * 0.25 / 3.0 + 1e-9).contains(&z_mm),
        "{z_mm}"
    );
    assert_approx_eq!(surface.floor_z_mm(), 2.0, 1e-12);
}

/// Design, "Targets", and the survey's M3: a mirrored instance cuts the
/// mirror image. The wedge mirrored in X and moved to end at X = 50
/// rises towards −X: its high end is at X = 20 where the plain one's
/// is at X = 50, and the cutter's lowest tip over a point of one is its
/// lowest over the mirror point of the other, for every cutter.
#[test]
fn a_mirrored_instance_cuts_the_mirror_image() {
    let plain = wedge_at_20_30();
    // x ↦ 70 − x maps the footprint 20..50 onto itself.
    let mirrored =
        wedge_project(Transform::mirror_x_about(0.0).then(Transform::translate(50.0, 30.0)));
    for tool in ["t1", "t2", "t3", "t4"] {
        let op = finish_of(&["w"], tool);
        let (a, b) = (
            Surface::of_finish(&plain, &op).unwrap(),
            Surface::of_finish(&mirrored, &op).unwrap(),
        );
        let (grid_a, _) = a.grid(0.2).unwrap();
        let (grid_b, _) = b.grid(0.2).unwrap();
        let mut highest = f64::NEG_INFINITY;
        // Points over the ramp and the floor before it, a cutter's
        // radius and more from the wedge's walls: beside a wall a
        // cutter stands off by up to a cell, which the two grids, whose
        // cells do not mirror onto each other, need not do alike.
        for step in 0..60 {
            let p = Point::new(18.0 + 0.47 * f64::from(step), 33.8 + 0.2 * f64::from(step));
            let q = Point::new(70.0 - p.x, p.y);
            let on_plain = drop_tip_mm(&grid_a, a.tip(), p).unwrap();
            let on_mirrored = drop_tip_mm(&grid_b, b.tip(), q).unwrap();
            // Each is within a cell's rise across its diagonal of the
            // contact height, on a ramp of 1 in 3.
            assert!(
                (on_plain - on_mirrored).abs() <= 0.2 * 2.0_f64.sqrt() / 3.0 + 1e-6,
                "{tool} at {p:?}: {on_plain} against {on_mirrored}"
            );
            highest = highest.max(on_mirrored);
        }
        assert!(highest > 13.0, "{tool}: the mirrored ramp is not cut");
        // The high end, with its wall, is where the mirror puts it.
        let near_wall = drop_tip_mm(&grid_b, b.tip(), Point::new(20.5, 40.0)).unwrap();
        let far_end = drop_tip_mm(&grid_b, b.tip(), Point::new(49.5, 40.0)).unwrap();
        assert!(
            near_wall > 14.0 && far_end < 8.0,
            "{tool}: {near_wall}, {far_end}"
        );
    }
}

/// Design, "Targets": several targets are one surface. The relief's
/// block and its heightmap are two models an operation names together:
/// one outline of two parts, one grid with both in it, one section.
#[test]
fn several_targets_are_one_surface() {
    let project = relief_project();
    let surface = Surface::of_finish(&project, &sample_surface_finish()).unwrap();
    assert_eq!(surface.outline().len(), 2);
    assert_approx_eq!(
        dc_geometry::area_mm2(surface.outline()),
        200.0 + 400.0,
        1e-6
    );
    let (grid, _) = surface.model_grid(0.2).unwrap();
    let height_at = |x: f64, y: f64| {
        let (i, j) = grid.cell_at(Point::new(x, y))?;
        grid.z_mm(i, j)
    };
    // The block is 4 mm tall from 2 mm; the terrain is between 3 and 6.
    assert_approx_eq!(height_at(20.0, 55.0).unwrap(), 6.0, 1e-9);
    let terrain = height_at(70.0, 60.0).unwrap();
    assert!((3.0..=6.0).contains(&terrain), "{terrain}");
    // Between them the terrain's edge continues (the maintainer's
    // decision of 2026-12-02): no cell of the area is without a height.
    assert!(height_at(45.0, 55.0).is_some());

    let (sections, warning) = surface.sections(0.2).unwrap();
    assert!(warning.is_none());
    let section = sections.at(4.0, 0.01, ROUGH_SECTION_BUDGET).unwrap();
    assert!(within(&section.regions, Point::new(20.0, 55.0)));
    // The terrain's highest corner is its bottom right.
    assert!(within(&section.regions, Point::new(78.0, 52.0)));
    let edge = height_at(45.0, 55.0).unwrap();
    if (edge - 4.0).abs() > 0.1 {
        assert_eq!(within(&section.regions, Point::new(45.0, 55.0)), edge > 4.0);
    }
    assert_eq!(section.open_chains, 0);
    assert!(section.warnings.is_empty());
}

/// A heightmap target's cells hold its blended surface: never below it
/// at any point, and its own height where it is highest.
#[test]
fn a_heightmaps_grid_is_never_below_its_surface() {
    let project = relief_project();
    let surface = Surface::of_finish(&project, &finish_of(&["i3"], "t2")).unwrap();
    let Placed::Picture(picture) = &surface.targets[0].placed else {
        panic!("the terrain is a heightmap");
    };
    let (grid, _) = surface.model_grid(0.3).unwrap();
    let mut highest = f64::NEG_INFINITY;
    for a in 0..=80 {
        for b in 0..=80 {
            let p = Point::new(60.0 + 0.25 * f64::from(a), 50.0 + 0.25 * f64::from(b));
            let Some(z_mm) = picture.top_at(p) else {
                continue;
            };
            let (i, j) = grid.cell_at(p).unwrap();
            let cell_mm = grid.z_mm(i, j).unwrap();
            assert!(cell_mm >= z_mm - 1e-9, "at {p:?}: {cell_mm} under {z_mm}");
            highest = highest.max(cell_mm);
        }
    }
    // White, the top, is the picture's last pixel: the bottom right.
    assert_approx_eq!(highest, 6.0, 1e-9);
    assert_approx_eq!(surface.model_top_z_mm(), 6.0, 1e-12);
}

/// The maintainer's decision of 2026-12-02, for every reader of the
/// surface: outside a heightmap's rectangle the surface continues flat
/// at the picture's edge height (each point the height of the nearest
/// point of the rectangle's border), and a mesh's outline is where its
/// material ends. On the relief: beside the terrain the models' grid
/// holds the extended edge, never below it; its sections are there at a
/// level under the edge; `floor_at` is the edge there; and beside the
/// block nothing stands and the strategy's grid is the floor.
#[test]
fn a_heightmap_continues_at_its_edge_and_a_mesh_ends_at_its_outline() {
    let project = relief_project();
    let surface = Surface::of_finish(&project, &finish_of(&["i3"], "t2")).unwrap();
    let Placed::Picture(picture) = &surface.targets[0].placed else {
        panic!("the terrain is a heightmap");
    };
    // The terrain is 20 × 20 mm from (60, 50).
    let extended = |p: Point| {
        let nearest = Point::new(p.x.clamp(60.0, 80.0), p.y.clamp(50.0, 70.0));
        picture.top_at(nearest).unwrap()
    };
    let cell_mm = 0.2;
    let (models, _) = surface.model_grid(cell_mm).unwrap();
    let (seen, _) = surface.grid(cell_mm).unwrap();
    let area = surface.area();
    let mut margin = 0;
    for a in 0..=60 {
        for b in 0..=60 {
            let p = Point::new(
                area.min.x + (area.max.x - area.min.x) * f64::from(a) / 60.0,
                area.min.y + (area.max.y - area.min.y) * f64::from(b) / 60.0,
            );
            let outside = p.x < 59.9 || p.x > 80.1 || p.y < 49.9 || p.y > 70.1;
            let Some((i, j)) = models.cell_at(p) else {
                continue;
            };
            if !outside {
                continue;
            }
            margin += 1;
            let want = extended(p);
            let got = models
                .z_mm(i, j)
                .unwrap_or_else(|| panic!("nothing beside the terrain at {p:?}"));
            // The edge rises at most a pixel's slope across a cell.
            assert!(
                got >= want - 1e-9 && got <= want + 0.5,
                "at {p:?}: {got} against the edge's {want}"
            );
            let (i, j) = seen.cell_at(p).unwrap();
            assert!(seen.z_mm(i, j).unwrap() >= want - 1e-9, "at {p:?}");
            assert!(
                surface.floor_at(p) >= want - 1e-9 && surface.floor_at(p) <= want + 1e-9,
                "floor_at {p:?}: {} against {want}",
                surface.floor_at(p)
            );
        }
    }
    assert!(margin > 100, "{margin} points beside the terrain");
    // A level under the lowest of the edge is all material beside it.
    let lowest_edge = (0..=200)
        .map(|k| f64::from(k) / 10.0)
        .flat_map(|t| {
            [
                extended(Point::new(60.0 + t, 50.0)),
                extended(Point::new(60.0 + t, 70.0)),
                extended(Point::new(60.0, 50.0 + t)),
                extended(Point::new(80.0, 50.0 + t)),
            ]
        })
        .fold(f64::INFINITY, f64::min);
    let (sections, _) = surface.sections(cell_mm).unwrap();
    let section = sections
        .at(lowest_edge - 0.05, 0.01, ROUGH_SECTION_BUDGET)
        .unwrap();
    for p in [
        Point::new(58.5, 60.0),
        Point::new(70.0, 71.5),
        Point::new(81.5, 48.5),
    ] {
        assert!(within(&section.regions, p), "the section misses {p:?}");
    }

    // A mesh's margin is as it was: nothing beside the block, and the
    // floor, its own bottom, in the strategy's grid.
    let block = Surface::of_finish(&project, &finish_of(&["i2"], "t2")).unwrap();
    let (models, _) = block.model_grid(cell_mm).unwrap();
    let (seen, _) = block.grid(cell_mm).unwrap();
    let beside = Point::new(8.5, 55.0);
    let (i, j) = models.cell_at(beside).unwrap();
    assert_eq!(models.z_mm(i, j), None, "nothing stands beside the block");
    let (i, j) = seen.cell_at(beside).unwrap();
    assert_approx_eq!(seen.z_mm(i, j).unwrap(), 2.0, 1e-12);
    assert_approx_eq!(block.floor_at(beside), 2.0, 1e-12);
}

/// Design, "The floor": a floor at or above the top of the models
/// leaves nothing to cut, and says so. A rough of the relief leaving
/// 4 mm above models that are at most 4 mm tall has its floor at 6 mm.
#[test]
fn a_floor_at_the_models_top_warns_of_no_depth() {
    let project = relief_project();
    let mut op = sample_surface_rough();
    assert!(
        Surface::of_rough(&project, &op)
            .unwrap()
            .warnings()
            .is_empty()
    );
    op.leave_axial_mm = 4.0;
    let surface = Surface::of_rough(&project, &op).unwrap();
    assert_approx_eq!(surface.floor_z_mm(), 6.0, 1e-12);
    let [warning] = surface.warnings() else {
        panic!("{:?}", surface.warnings());
    };
    assert_eq!(warning.code(), WarningCode::SurfaceNoDepth);
    assert_eq!(
        warning.to_string(),
        "its floor is 6 mm above the stock bottom, at or above the top of its models at 6 mm, so there is nothing to cut; lower the Pocket round the models, raise the models, or leave less"
    );
    assert_eq!(warning.op().map(OperationId::as_str), Some("o2"));
}

/// A rough clears with a flat cutter's footprint whatever its cutter,
/// and takes an end mill or a ball nose only; a finish cuts with its
/// tool's own shape.
#[test]
fn a_rough_is_flat_and_a_finish_is_its_tool() {
    let project = wedge_at_20_30();
    let mut rough = rough_of(&["w"]);
    let flat = Surface::of_rough(&project, &rough).unwrap();
    assert_eq!(*flat.tip(), Tip::flat(3.175));
    rough.tool = ToolId::new("t2");
    let ball = Surface::of_rough(&project, &rough).unwrap();
    assert_eq!(*ball.tip(), Tip::flat(1.5875));
    rough.tool = ToolId::new("t3");
    let refused = Surface::of_rough(&project, &rough).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "operation `o2` roughs with tool `90° V-bit`, a V-bit; a Surface Rough needs an end mill or a ball nose"
    );
    let finish = Surface::of_finish(&project, &finish_of(&["w"], "t2")).unwrap();
    assert_eq!(*finish.tip(), Tip::Ball { radius_mm: 1.5875 });
    assert_eq!(finish.op().as_str(), "o3");
}

/// What makes no surface, each by its own error: nothing is cut on a
/// guess.
#[test]
fn a_surface_that_cannot_be_trusted_is_refused() {
    let project = wedge_at_20_30();
    let finish = || finish_of(&["w"], "t2");

    let no_targets = Surface::of_finish(&project, &finish_of(&[], "t2")).unwrap_err();
    assert_eq!(
        no_targets.to_string(),
        "operation `o3` names no model to cut"
    );

    let mut with_shape = project.clone();
    place(
        &mut with_shape,
        "r",
        None,
        vec![rect(10.0, 10.0)],
        Transform::IDENTITY,
        None,
    );
    let not_model = Surface::of_finish(&with_shape, &finish_of(&["r"], "t2")).unwrap_err();
    assert_eq!(
        not_model.to_string(),
        "operation `o3` targets instance `r`, which is a shape and not a model"
    );

    let mut no_top = project.clone();
    no_top.instances[0].z_top_mm = None;
    let mut upside_down = project.clone();
    upside_down.instances[0].z_top_mm = Some(4.0);
    for broken in [&no_top, &upside_down] {
        let refused = Surface::of_finish(broken, &finish()).unwrap_err();
        assert!(
            matches!(
                refused,
                CamError::SurfaceTarget {
                    problem: SurfaceTargetProblem::NoHeights,
                    ..
                }
            ),
            "{refused:?}"
        );
    }

    let mut no_model = project.clone();
    no_model.models.clear();
    assert!(matches!(
        Surface::of_finish(&no_model, &finish()),
        Err(CamError::SurfaceTarget {
            problem: SurfaceTargetProblem::ModelMissing { .. },
            ..
        })
    ));

    let mut flat = project.clone();
    flat.models[0] = mesh_model(
        "m1",
        &TriMesh::new(
            vec![
                dc_geometry::Point3::new(0.0, 0.0, 1.0),
                dc_geometry::Point3::new(30.0, 0.0, 1.0),
                dc_geometry::Point3::new(0.0, 20.0, 1.0),
            ],
            vec![[0, 1, 2]],
        )
        .unwrap(),
    );
    assert!(matches!(
        Surface::of_finish(&flat, &finish()),
        Err(CamError::SurfaceTarget {
            problem: SurfaceTargetProblem::Flat,
            ..
        })
    ));

    let mut squashed = relief_project();
    squashed.instances[2].transform = Transform::scale(0.0, 1.0);
    assert!(Surface::of_finish(&squashed, &finish_of(&["i3"], "t2")).is_err());

    let mut drill = project.clone();
    drill.tools[1].cutter = ToolKind::Drill;
    assert!(matches!(
        Surface::of_finish(&drill, &finish()),
        Err(CamError::SurfaceCutter {
            problem: SurfaceCutterProblem::NoShape,
            ..
        })
    ));

    let mut unknown_tool = finish();
    unknown_tool.tool = ToolId::new("t9");
    assert!(matches!(
        Surface::of_finish(&project, &unknown_tool),
        Err(CamError::UnknownTool { .. })
    ));
    assert!(matches!(
        Surface::of_finish(&project, &finish_of(&["nobody"], "t2")),
        Err(CamError::UnknownInstance { .. })
    ));

    let mut negative = finish();
    negative.leave_mm = -0.1;
    assert_eq!(
        Surface::of_finish(&project, &negative)
            .unwrap_err()
            .to_string(),
        "operation `o3` has leave_mm -0.1; it must be 0 or more"
    );
    let mut rough = rough_of(&["w"]);
    rough.leave_axial_mm = f64::NAN;
    assert!(matches!(
        Surface::of_rough(&project, &rough),
        Err(CamError::SurfaceLeave {
            field: "leave_axial_mm",
            ..
        })
    ));

    let mut no_thickness = project.clone();
    no_thickness.stock.thickness_mm = None;
    assert!(matches!(
        Surface::of_finish(&no_thickness, &finish()),
        Err(CamError::MissingThickness)
    ));

    // A model whose stored numbers are not a mesh.
    let mut unreadable = project;
    unreadable.models[0].shape = ModelShape::Mesh(MeshModel {
        units: MeshUnits::Mm,
        up: UpAxis::Z,
        flipped: false,
        turn_x_deg: 0.0,
        turn_y_deg: 0.0,
        data: Arc::new(MeshData::new("!".into(), "!".into())),
    });
    let refused = Surface::of_finish(&unreadable, &finish()).unwrap_err();
    assert!(
        matches!(
            refused,
            CamError::SurfaceTarget {
                problem: SurfaceTargetProblem::Unreadable(_),
                ..
            }
        ),
        "{refused:?}"
    );
}

/// The surface is the same however often it is made: nothing in it is
/// in an order a hash gave.
#[test]
fn the_same_project_gives_the_same_surface() {
    let project = relief_project();
    let make = || {
        let surface = Surface::of_rough(&project, &sample_surface_rough()).unwrap();
        let (grid, _) = surface.grid(0.5).unwrap();
        let heights: Vec<Option<f64>> = (0..grid.ny())
            .flat_map(|j| (0..grid.nx()).map(move |i| (i, j)))
            .map(|(i, j)| grid.z_mm(i, j))
            .collect();
        (surface.domain().to_vec(), heights)
    };
    assert_eq!(make(), make());
    // The relief's Profile and rectangle are still what they were.
    assert!(matches!(project.operations[0], Operation::Profile(_)));
}

/// Design, "Surface Finish: Waterline and Constant scallop" (functional
/// 144, open question 9): a tapered ball nose's scallop height sets the
/// spacing of a Parallel and of a Constant scallop finish by its tip's
/// radius while the ridge is inside the ball, `h < r_tip · (1 − sin
/// taper)`; past that the stepover spaces the passes and
/// `surface_scallop_not_used` names the height the ball ends at. The
/// fine tapered ball nose: a 1.143 mm ball, 6.7° a side, so the ball
/// ends 1.0096 mm up; its shank is 6.35 mm.
///
/// A Waterline's step-down follows the same rule
/// (`a_tapered_ball_nose_steps_down_by_its_tip_radius`, in
/// `waterline`'s tests).
#[test]
fn a_tapered_ball_nose_uses_its_tip_radius() {
    let project = wedge_at_20_30();
    let tip_mm = 1.143;
    let ball_ends_mm = tip_mm * (1.0 - 6.7_f64.to_radians().sin());
    assert_approx_eq!(ball_ends_mm, 1.009_645, 1e-6);
    let not_used = |warnings: &[Warning]| {
        warnings
            .iter()
            .filter(|w| w.code() == WarningCode::SurfaceScallopNotUsed)
            .cloned()
            .collect::<Vec<_>>()
    };
    for strategy in [
        dc_project::FinishStrategy::Parallel,
        dc_project::FinishStrategy::ConstantScallop,
    ] {
        let op = |height_mm: f64| SurfaceFinishOp {
            strategy,
            scallop_height_mm: Some(height_mm),
            step_over_fraction: Some(0.25),
            ..finish_of(&["w"], "t4")
        };
        // Inside the ball, small and just under where it ends: the
        // ball's formula with the tip's radius, and nothing said.
        for height_mm in [0.1, ball_ends_mm - 1e-6] {
            let setup = parallel::Setup::of(&project, &op(height_mm)).unwrap();
            assert_approx_eq!(
                setup.spacing_mm,
                2.0 * (2.0 * tip_mm * height_mm - height_mm * height_mm).sqrt(),
                1e-12
            );
            assert_eq!(setup.hints, [], "{strategy:?} at {height_mm}");
        }
        let (_, warnings) = generate_surface_finish(&project, &op(0.1)).unwrap();
        assert_eq!(not_used(&warnings), [], "{strategy:?}");
        // Past it: the stepover, and why.
        let setup = parallel::Setup::of(&project, &op(1.05)).unwrap();
        assert_approx_eq!(setup.spacing_mm, 0.25 * 6.35, 1e-12);
        let (_, warnings) = generate_surface_finish(&project, &op(1.05)).unwrap();
        let [
            Warning::SurfaceScallopNotUsed {
                ball_height_mm: Some(named),
                spacing_mm,
                scallop_height_mm,
                ..
            },
        ] = &not_used(&warnings)[..]
        else {
            panic!("{strategy:?}: {warnings:?}");
        };
        assert_approx_eq!(*named, ball_ends_mm, 1e-9);
        assert_approx_eq!(*spacing_mm, 0.25 * 6.35, 1e-12);
        assert_approx_eq!(*scallop_height_mm, 1.05, 1e-12);
        // At the tip's radius and over it, refused.
        assert!(matches!(
            generate_surface_finish(&project, &op(tip_mm)).unwrap_err(),
            CamError::SurfaceScallopOutOfRange {
                ball_radius_mm: Some(r),
                ..
            } if (r - tip_mm).abs() < 1e-12
        ));
    }
}
