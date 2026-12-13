// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Two-sided machining through the pipeline
//! (`docs/specs/phase-7/two-sided-design.md`, "Test plan"). Slice 25 is
//! the mirror, and its tests here are of the model: placed by the
//! pipeline's own `world_mesh` from the bottom view, each generated shape
//! is the same solid turned over (S30). Slice 26 is the programs of a
//! side for the 2.5D operations, in `sides/programs.rs`. Slice 28 is
//! the surface operations from below and the edge line, in
//! `sides/surfaces.rs`. Slice 30 is the part never left loose, in
//! `sides/held.rs`. The edge line of a model with an upright wall (the
//! band rule, 2026-12-07) is in `sides/band.rs`. The test part, the
//! generated spoon's project and programs, is in `sides/spoon.rs`.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

#[path = "sides/band.rs"]
mod band;
#[path = "sides/centre.rs"]
mod centre;
mod common;
#[path = "sides/held.rs"]
mod held;
#[path = "sides/holes.rs"]
mod holes;
#[path = "sides/model_tab_cuts.rs"]
mod model_tab_cuts;
#[path = "sides/programs.rs"]
mod programs;
#[path = "sides/spoon.rs"]
mod spoon;
#[path = "sides/surfaces.rs"]
mod surfaces;

use dc_geometry::mesh::shapes::{self, ExactShape, TwoFaced};
use dc_geometry::{Point, Point3, Polyline, Transform, TriMesh, assert_approx_eq};
use dc_job::ProgramSplit;
use dc_job::model::world_mesh;
use dc_project::test_support::{relief_project, sample_project, two_sided_project};
use dc_project::{
    Face, FeatureDefinition, Flip, InstanceId, MeshData, MeshModel, MeshUnits, Model, ModelId,
    ModelShape, Operation, OperationId, Project, Sides, Turn, UpAxis,
};
use std::collections::BTreeMap;
use std::sync::Arc;

use common::DATE;

/// The error findings of a build, as (operation, message).
fn errors(built: &dc_job::Built) -> Vec<(Option<OperationId>, String)> {
    built
        .findings
        .errors
        .iter()
        .map(|finding| (finding.op.clone(), finding.message.clone()))
        .collect()
}

/// A project with one side made two-sided, with nothing on its bottom,
/// is cut from its top as it was: the same moves, in programs that are
/// now the top side's, named after it and saying so (S28), with every
/// split. So is the relief, with its two surface operations *Around
/// the model*, which read no edge line (slice 28).
#[test]
fn the_top_side_alone_is_cut_as_it_was_and_says_its_side() {
    let one = sample_project();
    // GRBL has no `M6`, so no one program with tool changes.
    for split in [ProgramSplit::ProjectDefault, ProgramSplit::ProgramPerTool] {
        let before = dc_job::build(&one, split, DATE);
        for flip in [Flip::LeftToRight, Flip::FrontToBack] {
            let mut two = one.clone();
            two.stock.sides = Sides::Two { flip };
            let built = dc_job::build(&two, split, DATE);
            assert!(errors(&built).is_empty(), "{split:?}: {:?}", errors(&built));
            assert_eq!(built.programs.len(), before.programs.len(), "{split:?}");
            for (program, was) in built.programs.iter().zip(&before.programs) {
                assert_eq!(program.face, Some(Face::Top));
                assert_eq!(was.face, None);
                let side_lines = ["; Side 1 of 2: top", "; Stock as set up, top face up"];
                let without: Vec<&str> = program
                    .text
                    .lines()
                    .filter(|line| !side_lines.contains(line))
                    .collect();
                assert_eq!(without, was.text.lines().collect::<Vec<_>>(), "{split:?}");
                assert_eq!(
                    program.text.lines().count(),
                    was.text.lines().count() + 2,
                    "{split:?}"
                );
            }
            assert_eq!(
                dc_job::program_names(&two, "sample", &built.programs),
                ["sample-top-1-T1.nc"]
            );
            assert_eq!(
                dc_job::program_names(&one, "sample", &before.programs),
                ["sample.nc"]
            );
        }
    }
    let relief = relief_project();
    let before = dc_job::build(&relief, ProgramSplit::ProjectDefault, DATE);
    assert!(errors(&before).is_empty(), "{:?}", errors(&before));
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        let mut two = relief.clone();
        two.stock.sides = Sides::Two { flip };
        let built = dc_job::build(&two, ProgramSplit::ProjectDefault, DATE);
        assert!(errors(&built).is_empty(), "{:?}", errors(&built));
        assert_eq!(built.programs.len(), before.programs.len());
        assert!(built.programs.len() >= 2, "a program a tool");
        for (program, was) in built.programs.iter().zip(&before.programs) {
            assert_eq!(program.face, Some(Face::Top));
            let without: Vec<&str> = program
                .text
                .lines()
                .filter(|line| {
                    !line.starts_with("; Side 1 of 2") && !line.starts_with("; Stock as")
                })
                .collect();
            assert_eq!(without, was.text.lines().collect::<Vec<_>>());
        }
    }
}

/// An operation on the bottom side of a project with one side is
/// validation's error, so no generator sees it and nothing is written.
#[test]
fn a_bottom_operation_in_a_one_sided_project_stops_at_validation() {
    let mut project = sample_project();
    project.operations = project
        .operations
        .into_iter()
        .map(|op: Operation| op.with_face(Face::Bottom))
        .collect();
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(built.programs.is_empty());
    let errors = errors(&built);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].0, Some(OperationId::new("o1")));
    assert!(
        errors[0].1.starts_with(
            "the project has one side, but operation `Cut out` (`o1`) is on the bottom side"
        ),
        "{errors:?}"
    );
}

// The mirror (slice 25): a model seen from below.

/// The stock the shapes are turned in, mm: three different sizes.
const STOCK_MM: (f64, f64, f64) = (120.0, 90.0, 40.0);

/// The bottom of every placed shape, mm above the bed on the top side.
const Z_BOTTOM_MM: f64 = 4.0;

/// A generated shape to turn over: its mesh, standing on Z = 0, the
/// closed form of its top face and, where it has one, of its underside,
/// and how its plan is scaled before it is placed.
struct Shape {
    name: &'static str,
    mesh: TriMesh,
    top: Box<dyn Fn(Point) -> Option<f64>>,
    under: Option<Box<dyn Fn(Point) -> Option<f64>>>,
    plan_scale: f64,
}

impl Shape {
    fn of(shape: ExactShape) -> Self {
        Self {
            name: shape.name(),
            mesh: shape.mesh().clone(),
            top: Box::new(move |p| shape.top_mm(p)),
            under: None,
            plan_scale: 1.0,
        }
    }

    fn two_faced(shape: &TwoFaced, plan_scale: f64) -> Self {
        let (above, below) = (shape.clone(), shape.clone());
        Self {
            name: shape.name(),
            mesh: shape.mesh().clone(),
            top: Box::new(move |p| above.top_mm(p)),
            under: Some(Box::new(move |p| below.under_mm(p))),
            plan_scale,
        }
    }
}

/// The eight shapes with one closed form (a cube, a cone, a dome, a
/// wedge, a stepped mesa, a mushroom, a ball and a toothed bar) and the
/// two with a closed form for each face: the lens, and the two-sided
/// spoon at two fifths of its size in plan, 100 mm long, so it lies in
/// the stock however it is placed.
fn shapes_to_turn() -> Vec<Shape> {
    let mut all: Vec<Shape> = shapes::all().into_iter().map(Shape::of).collect();
    all.push(Shape::of(shapes::ball(12.0, 24, 8)));
    all.push(Shape::of(shapes::toothed_bar(5, 8.0, 12.0, 4.0, 3.0, 6.0)));
    assert_eq!(all.len(), 8);
    all.push(Shape::two_faced(&shapes::lens(14.0, 6.0, 3.0, 24, 6), 1.0));
    all.push(Shape::two_faced(&shapes::two_sided_spoon(), 0.4));
    all
}

/// `shape` as the one model of a two-sided project, placed by
/// `transform` from [`Z_BOTTOM_MM`] up, `stretch` times its own height.
/// A model's positions are stored as `f32`, so the placed mesh is the
/// shape's within a few millionths of a millimetre, not to the bit.
fn shape_project(shape: &Shape, flip: Flip, transform: Transform, stretch: f64) -> Project {
    let mut project = two_sided_project();
    project.stock.width_mm = STOCK_MM.0;
    project.stock.height_mm = STOCK_MM.1;
    project.stock.thickness_mm = Some(STOCK_MM.2);
    project.stock.sides = Sides::Two { flip };
    #[allow(clippy::cast_possible_truncation, reason = "a model stores f32")]
    let positions: Vec<[f32; 3]> = shape
        .mesh
        .positions()
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    project.models = vec![Model {
        id: ModelId::new("m1"),
        name: shape.name.into(),
        source: None,
        shape: ModelShape::Mesh(MeshModel {
            units: MeshUnits::Mm,
            up: UpAxis::Z,
            flipped: false,
            turn_x_deg: 0.0,
            turn_y_deg: 0.0,
            data: Arc::new(MeshData::from_buffers(&positions, shape.mesh.triangles())),
        }),
        seen_from: Face::Top,
    }];
    let definition = FeatureDefinition {
        id: project.instances[0].definition.clone(),
        name: shape.name.into(),
        shape: None,
        profiles: vec![Polyline::rect(Point::new(-1.0, -1.0), 2.0, 2.0)],
        model: Some(ModelId::new("m1")),
    };
    project.instances.truncate(1);
    project.instances[0].transform = transform;
    project.instances[0].z_bottom_mm = Some(Z_BOTTOM_MM);
    project.instances[0].z_top_mm = Some(Z_BOTTOM_MM + stretch * shape.mesh.bounds().height_mm());
    project.definitions = BTreeMap::from([(definition.id.clone(), definition)]);
    project.model_tabs.clear();
    project
}

/// Six times the volume a mesh encloses, positive when its faces are
/// counter-clockwise seen from outside: the sum of `a · (b × c)`.
fn six_volumes(mesh: &TriMesh) -> f64 {
    mesh.corners()
        .map(|[a, b, c]| {
            a.x * (b.y * c.z - b.z * c.y) - a.y * (b.x * c.z - b.z * c.x)
                + a.z * (b.x * c.y - b.y * c.x)
        })
        .sum()
}

/// True when every edge of the mesh is shared by two triangles that run
/// along it opposite ways: closed, and wound one way throughout. Corners
/// at one place are one corner, whatever their indices.
fn is_closed(mesh: &TriMesh) -> bool {
    let key = |p: Point3| (p.x.to_bits(), p.y.to_bits(), p.z.to_bits());
    let mut edges: BTreeMap<_, i32> = BTreeMap::new();
    for [a, b, c] in mesh.corners() {
        for (from, to) in [(a, b), (b, c), (c, a)] {
            *edges.entry((key(from), key(to))).or_default() += 1;
        }
    }
    edges
        .iter()
        .all(|(&(from, to), &count)| count == 1 && edges.get(&(to, from)) == Some(&1))
}

/// A reference sampler, for these tests alone and nothing of
/// `HeightGrid`'s: the heights at which the vertical line through `p`
/// meets `mesh`, a triangle at a time, by the triangle's own plane.
/// Upright triangles have no height over a point and are left out.
fn heights_over(mesh: &TriMesh, p: Point) -> Vec<f64> {
    let cross = |ux: f64, uy: f64, vx: f64, vy: f64| ux * vy - uy * vx;
    mesh.corners()
        .filter_map(|[a, b, c]| {
            let area = cross(b.x - a.x, b.y - a.y, c.x - a.x, c.y - a.y);
            if area.abs() < 1e-12 {
                return None;
            }
            let u = cross(p.x - a.x, p.y - a.y, c.x - a.x, c.y - a.y) / area;
            let v = cross(b.x - a.x, b.y - a.y, p.x - a.x, p.y - a.y) / area;
            (u >= 0.0 && v >= 0.0 && u + v <= 1.0)
                .then_some(a.z + u * (b.z - a.z) + v * (c.z - a.z))
        })
        .collect()
}

/// The highest `mesh` reaches over `p`: its top surface there.
fn top_over(mesh: &TriMesh, p: Point) -> Option<f64> {
    heights_over(mesh, p).into_iter().reduce(f64::max)
}

/// The lowest `mesh` reaches over `p`: its underside there.
fn underside_over(mesh: &TriMesh, p: Point) -> Option<f64> {
    heights_over(mesh, p).into_iter().reduce(f64::min)
}

/// S30 on the generated shapes (a cube, a cone, a dome, a wedge, a
/// stepped mesa, a mushroom with its overhang, a ball, a toothed bar,
/// the lens and the spoon), both flips, an instance turned and moved and
/// one already mirrored and stretched: the mesh the pipeline places from
/// the bottom view is the top view's turned over.
///
/// - Corner for corner it is [`Turn::affine3`] of the top's, with the
///   same triangles: a rotation, so nothing is rewound.
/// - It is closed and wound outward, with the volume it had.
/// - By the reference sampler, its top surface over the mirrored point
///   is the thickness less the top view's underside over the point, and
///   its underside the thickness less the top view's top: the underside
///   is up.
/// - By the shape's closed form, which knows nothing of meshes: its
///   underside over the mirrored point is the thickness less where the
///   shape's top is on the top side; and for the lens and the spoon,
///   which have a closed form for their underside too, its top over the
///   mirrored point is the thickness less where that underside is.
/// - Turned twice the model gives the mesh it gave, bit for bit, and is
///   placed where it was within 10⁻⁹ mm.
#[test]
fn a_turned_shape_is_the_same_solid_with_its_underside_up() {
    let all = shapes_to_turn();
    assert_eq!(all.len(), 10);
    let placings = [
        (
            Transform::rotate(0.35).then(Transform::translate(52.0, 41.0)),
            1.0,
        ),
        (
            Transform::scale(-1.0, 1.0)
                .then(Transform::rotate(-1.2))
                .then(Transform::translate(61.0, 47.0)),
            1.5,
        ),
    ];
    let id = InstanceId::new("i1");
    for shape in &all {
        for flip in [Flip::LeftToRight, Flip::FrontToBack] {
            for (placing, stretch) in placings {
                let transform = Transform::scale(shape.plan_scale, shape.plan_scale).then(placing);
                let case = format!("{} {flip:?} ×{stretch}", shape.name);
                let project = shape_project(shape, flip, transform, stretch);
                let turn = Turn::of(&project).unwrap();
                let view = project.on_side(Face::Bottom).unwrap();
                let above = world_mesh(&project, &id).unwrap().unwrap();
                let below = world_mesh(&view, &id).unwrap().unwrap();

                // Corner for corner.
                assert_eq!(below.triangles(), above.triangles(), "{case}");
                for (a, b) in above.positions().iter().zip(below.positions()) {
                    let image = turn.affine3().apply(*a);
                    assert!(
                        (b.x - image.x).abs() <= 1e-9
                            && (b.y - image.y).abs() <= 1e-9
                            && (b.z - image.z).abs() <= 1e-9,
                        "{case}: {b:?} is not {image:?}"
                    );
                }

                // Closed, outward, the same volume.
                assert!(is_closed(&above), "{case}: the top view's");
                assert!(is_closed(&below), "{case}: the bottom view's");
                let (was, now) = (six_volumes(&above), six_volumes(&below));
                assert!(was > 1.0, "{case}: {was}");
                assert!(
                    (now - was).abs() <= 1e-9 * was,
                    "{case}: {now} against {was}"
                );

                // The faces, by the sampler and by the closed form.
                let inverse = transform.inverse().unwrap();
                let height_mm = shape.mesh.bounds().height_mm();
                let on_top_side =
                    |q: Point| (shape.top)(q).map(|top_mm| Z_BOTTOM_MM + stretch * top_mm);
                let (mut sampled, mut by_form, mut by_under_form) = (0, 0, 0);
                let mut y = 0.317;
                while y < STOCK_MM.1 {
                    let mut x = 0.123;
                    while x < STOCK_MM.0 {
                        let p = Point::new(x, y);
                        let image = turn.point(p);
                        let (top, under) = (top_over(&above, p), underside_over(&above, p));
                        let (turned_top, turned_under) =
                            (top_over(&below, image), underside_over(&below, image));
                        assert_eq!(turned_top.is_some(), under.is_some(), "{case}: at {p:?}");
                        if let (Some(top), Some(under), Some(turned_top), Some(turned_under)) =
                            (top, under, turned_top, turned_under)
                        {
                            sampled += 1;
                            assert_approx_eq!(turned_top, STOCK_MM.2 - under, 1e-9);
                            assert_approx_eq!(turned_under, STOCK_MM.2 - top, 1e-9);

                            // The closed form, away from the walls,
                            // where a height is not one number: there a
                            // millionth of a millimetre of `f32` moves
                            // the answer by the wall's height.
                            let q = inverse.apply(p);
                            let near: Vec<Option<f64>> = [
                                (0.0, 0.0),
                                (2e-3, 0.0),
                                (-2e-3, 0.0),
                                (0.0, 2e-3),
                                (0.0, -2e-3),
                            ]
                            .iter()
                            .map(|(dx, dy)| on_top_side(Point::new(q.x + dx, q.y + dy)))
                            .collect();
                            let level = near
                                .iter()
                                .flatten()
                                .copied()
                                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), z| {
                                    (low.min(z), high.max(z))
                                });
                            let smooth = near.iter().all(Option::is_some)
                                && level.1 - level.0 < 0.01 * height_mm.max(1.0);
                            if let (true, Some(Some(expected_top))) = (smooth, near.first()) {
                                by_form += 1;
                                assert_approx_eq!(top, *expected_top, 1e-4);
                                assert_approx_eq!(turned_under, STOCK_MM.2 - expected_top, 1e-4);
                                // The face that is up once turned, by
                                // its own closed form.
                                if let Some(expected_under) =
                                    shape.under.as_ref().and_then(|under_mm| under_mm(q))
                                {
                                    by_under_form += 1;
                                    let expected_under = Z_BOTTOM_MM + stretch * expected_under;
                                    assert_approx_eq!(under, expected_under, 1e-4);
                                    assert_approx_eq!(
                                        turned_top,
                                        STOCK_MM.2 - expected_under,
                                        1e-4
                                    );
                                }
                            }
                        }
                        x += 1.871;
                    }
                    y += 1.633;
                }
                assert!(sampled > 60, "{case}: only {sampled} points over the shape");
                assert!(by_form > 40, "{case}: only {by_form} by the closed form");
                if shape.under.is_some() {
                    assert!(
                        by_under_form > 40,
                        "{case}: only {by_under_form} by the underside's closed form"
                    );
                }

                // The underside is up: what stood on the top side's
                // `Z_BOTTOM_MM` is the highest thing of the bottom view.
                assert_approx_eq!(below.bounds().max.z, STOCK_MM.2 - Z_BOTTOM_MM, 1e-9);
                assert_approx_eq!(
                    below.bounds().min.z,
                    STOCK_MM.2 - (Z_BOTTOM_MM + stretch * height_mm),
                    1e-9
                );

                // Turned twice.
                let twice = project.turned().unwrap().turned().unwrap();
                assert_eq!(
                    twice.models[0].local_mesh().unwrap(),
                    project.models[0].local_mesh().unwrap(),
                    "{case}"
                );
                let again = world_mesh(&twice, &id).unwrap().unwrap();
                assert_eq!(again.triangles(), above.triangles(), "{case}");
                for (a, b) in above.positions().iter().zip(again.positions()) {
                    assert!(
                        (b.x - a.x).abs() <= 1e-9
                            && (b.y - a.y).abs() <= 1e-9
                            && (b.z - a.z).abs() <= 1e-9,
                        "{case}: {b:?} is not {a:?}"
                    );
                }
            }
        }
    }
}

/// The model's own mesh seen from below is closed and wound outward by
/// itself too, with the volume it had and standing on 0: the step
/// `Model::local_mesh` adds reverses the winding as it mirrors.
#[test]
fn a_shapes_own_mesh_seen_from_below_is_wound_outward() {
    for shape in shapes_to_turn() {
        let project = shape_project(&shape, Flip::LeftToRight, Transform::IDENTITY, 1.0);
        let above = project.models[0].local_mesh().unwrap().unwrap();
        let below = project.turned().unwrap().models[0]
            .local_mesh()
            .unwrap()
            .unwrap();
        assert!(is_closed(&below), "{}", shape.name);
        let (was, now) = (six_volumes(&above), six_volumes(&below));
        assert!(was > 1.0, "{}", shape.name);
        assert!((now - was).abs() <= 1e-9 * was, "{}: {now}", shape.name);
        assert_approx_eq!(below.bounds().min.z, 0.0, 0.0);
        assert_approx_eq!(below.bounds().max.z, above.bounds().max.z, 0.0);
    }
}
