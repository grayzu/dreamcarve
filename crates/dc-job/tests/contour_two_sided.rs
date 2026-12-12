// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A contour heightmap in a project cut from two sides, where twins and
//! depths from the stock meet it (`docs/specs/phase-7/twins-and-through.md`,
//! capabilities 191, 195 and 223, S29 and S36;
//! `docs/specs/phase-7/contour-heightmap-design.md`, "Reading it"). A
//! contour heightmap carries no model tabs and is its flat underside
//! from below, as a picture's heightmap is: a Surface Rough of it takes a
//! twin, which cuts that underside as a plane; and the never-loose check
//! asks it as it asks any model.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use common::DATE;
use dc_gcode::parse::MachineMove;
use dc_gcode::transform::MachineTransform;
use dc_geometry::Point3;
use dc_import::contour::pond::{self, Habit, PageUnits, Pond};
use dc_import::contour::read_regions;
use dc_job::model::{ContourChoice, ContourFile, add, footprint_outline, place_contour};
use dc_job::twins::copy_to_other_side;
use dc_job::{Program, ProgramSplit, generate_operation};
use dc_project::test_support::{sample_project, sample_surface_rough};
use dc_project::{
    Boundary, Depth, Face, Flip, InstanceId, ModelShape, Operation, OperationId, PostProcessorRef,
    Project, Sides, SurfaceRoughOp, ToolId,
};

const THICKNESS_MM: f64 = 18.0;

/// The six bundled post-processors.
const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

/// The nested pond read going down (Invert on), Top 0, Depth 7.5, on
/// 200 × 140 × 18 mm stock turned left to right: the model stands from
/// 10.5 mm above the stock's bottom to its top.
fn two_sided_pond() -> Project {
    let mut project = sample_project();
    project.operations.clear();
    project.instances.clear();
    project.definitions.clear();
    project.tabs.clear();
    project.stock.width_mm = 200.0;
    project.stock.height_mm = 140.0;
    project.stock.thickness_mm = Some(THICKNESS_MM);
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    let text = pond::pond_svg(&Pond {
        habit: Habit::Nested,
        units: PageUnits::Mm,
    });
    let (read, _) = read_regions(text.as_bytes(), 0).unwrap();
    let file = ContourFile {
        name: "pond.svg".into(),
        read,
        source: None,
    };
    let placed = place_contour(
        &project,
        &[file],
        &ContourChoice {
            name: "Pond".into(),
            group_by: None,
            top_mm: 0.0,
            depth_mm: 7.5,
            inverted: true,
            margin_mm: 0.0,
            rest: None,
            width_mm: None,
        },
    )
    .unwrap();
    add(&project, &placed).unwrap()
}

/// [`two_sided_pond`] without its first row, the land round the pond
/// that fills the page: the model is the pond alone, its outline the
/// pond's shore, with stock beside it.
fn two_sided_pond_alone() -> Project {
    let mut project = two_sided_pond();
    let ModelShape::Contour(contour) = &mut project.models[0].shape else {
        panic!("not a contour heightmap");
    };
    contour.rows[0].include = false;
    let outline = footprint_outline(contour).unwrap();
    project
        .definitions
        .values_mut()
        .for_each(|d| d.profiles.clone_from(&outline));
    // Room round the pond for a Profile's cutter.
    project.stock.width_mm = 240.0;
    project.stock.height_mm = 180.0;
    project.instances[0].transform = dc_geometry::Transform::translate(20.0, 20.0);
    project
}

fn pond_instance(project: &Project) -> InstanceId {
    project.instances.last().unwrap().id.clone()
}

fn rough(project: &Project, boundary: Boundary) -> Operation {
    Operation::SurfaceRough(SurfaceRoughOp {
        id: OperationId::new("o1"),
        targets: vec![pond_instance(project)],
        tool: ToolId::new("t1"),
        leave_radial_mm: 0.0,
        leave_axial_mm: 0.0,
        boundary,
        ..sample_surface_rough()
    })
}

/// An Outside Profile round the pond's footprint from the top, `depth`
/// deep, with the sample's tab request or none.
fn profile_round(project: &Project, depth: Depth, tabs: bool) -> Operation {
    let Some(Operation::Profile(mut p)) = sample_project().operations.into_iter().next() else {
        panic!("the sample starts with a Profile");
    };
    p.id = OperationId::new("o9");
    p.targets = vec![pond_instance(project)];
    p.depth = Some(depth);
    if !tabs {
        p.tabs = None;
    }
    Operation::Profile(p)
}

fn with(mut project: Project, operations: Vec<Operation>) -> Project {
    project.operations = operations;
    project
}

/// The errors `build` finds for `project`.
fn build_errors(project: &Project) -> Vec<String> {
    let built = dc_job::build(project, ProgramSplit::ProjectDefault, DATE);
    built
        .findings
        .errors
        .iter()
        .map(|f| f.message.clone())
        .collect()
}

/// `project` with `post`.
fn on(project: &Project, post: &str) -> Project {
    let mut project = project.clone();
    project.post_processor = PostProcessorRef::latest(post).expect("bundled");
    project
}

/// The lowest Z any move of `program` reaches, in its frame, mm above
/// the stock's face that is down while it runs.
fn deepest_z_mm(project: &Project, post: &str, program: &Program) -> f64 {
    let project = on(project, post);
    let resolved = project.post_processor.resolve().expect("bundled");
    let transform = MachineTransform::new(&project, &resolved).expect("a transform");
    let model = dc_gcode::CycleModel::of(&resolved);
    let moves: Vec<MachineMove> =
        dc_gcode::parse_motion_with(&program.text, &model).expect("the program parses");
    moves
        .into_iter()
        .filter_map(|mv| {
            let to = mv.to;
            Some(
                transform
                    .to_project(Point3::new(to.x?, to.y?, to.z?), mv.units)
                    .z,
            )
        })
        .fold(f64::INFINITY, f64::min)
}

/// A Surface Rough of a contour heightmap may have a twin (capability
/// 191 lists the surface operations whatever they target). From below
/// the model is its flat underside, 10.5 mm above the stock's bottom
/// here, so the bottom twin cuts that plane and nothing deeper: on all
/// six post-processors the bottom program goes no nearer the top face
/// than 7.5 mm, and reaches it; the top program never goes below the
/// lake's floor.
#[test]
fn a_rough_of_a_contour_heightmap_twins_and_cuts_its_flat_underside() {
    let project = two_sided_pond_alone();
    let base = with(
        project.clone(),
        vec![rough(&project, Boundary::ToModelEdge)],
    );
    let (pair, twin) = copy_to_other_side(&base, &OperationId::new("o1"), true).unwrap();
    let Some(Operation::SurfaceRough(bottom)) = pair.operations.iter().find(|o| o.id() == &twin)
    else {
        panic!("the twin is a Surface Rough");
    };
    assert_eq!(bottom.face, Face::Bottom);
    assert_eq!(bottom.twin, Some(OperationId::new("o1")));
    assert_eq!(bottom.targets, vec![pond_instance(&pair)]);
    let underside_mm = THICKNESS_MM - 7.5;
    for post in POSTS {
        let built = dc_job::build(&on(&pair, post), ProgramSplit::ProjectDefault, DATE);
        assert!(
            !built.findings.has_errors(),
            "{post}: {:?}",
            built.findings.errors
        );
        assert_eq!(built.programs.len(), 2, "{post}: a program a side");
        let (top, under) = (&built.programs[0], &built.programs[1]);
        assert_eq!(under.face, Some(Face::Bottom), "{post}");
        let top_deepest = deepest_z_mm(&pair, post, top);
        assert!(top_deepest >= underside_mm - 1e-3, "{post}: {top_deepest}");
        let under_deepest = deepest_z_mm(&pair, post, under);
        assert!(
            (under_deepest - (THICKNESS_MM - underside_mm)).abs() <= 1e-3,
            "{post}: the bottom twin cuts the underside's plane, {under_deepest}"
        );
    }
}

/// A contour heightmap holds no model tabs, so a Profile round it from
/// both faces, To the middle, is held by the Profile's tabs or by
/// nothing: without tabs the never-loose check (S29) refuses it on the
/// bottom twin that frees it, as a model (`PartLoose`, not the drawn
/// part's `ShapeLoose`: S36 asks drawn shapes only), on the build and
/// on the emitter called directly; with a tab request standing above
/// the middle it builds.
#[test]
fn a_contour_heightmap_cut_round_from_both_faces_is_never_loose() {
    let project = two_sided_pond_alone();
    let base = with(
        project.clone(),
        vec![profile_round(&project, Depth::Middle, false)],
    );
    let (pair, twin) = copy_to_other_side(&base, &OperationId::new("o9"), true).unwrap();
    let errors = build_errors(&pair);
    assert!(
        errors
            .iter()
            .any(|e| e.contains(&format!("`{twin}`")) && e.contains("leave `Pond` loose")),
        "{errors:?}"
    );
    let generated: Vec<dc_job::EmitOp> = pair
        .operations
        .iter()
        .flat_map(|o| generate_operation(&pair, o.id()).runs)
        .collect();
    let emitted = dc_gcode::emit_programs(&pair, &generated, ProgramSplit::ProjectDefault, DATE);
    assert!(
        matches!(emitted, Err(dc_gcode::ExportError::PartLoose { .. })),
        "{emitted:?}"
    );

    // Tabs 12 mm high stand 3 mm above the middle, where neither side
    // cuts them away.
    let mut held = with(
        project.clone(),
        vec![profile_round(&project, Depth::Middle, true)],
    );
    if let Some(Operation::Profile(p)) = held.operations.first_mut() {
        p.tabs.as_mut().unwrap().height_mm = 12.0;
    }
    let (held, _) = copy_to_other_side(&held, &OperationId::new("o9"), true).unwrap();
    assert_eq!(build_errors(&held), Vec::<String>::new());
}

/// Rest roughing (`docs/specs/phase-7/rest-rough.md`, capability 230,
/// acceptance 255): a rest rough's twin rests on its rough's twin. With
/// no twin of the rough the rest is not copied across; with one, the
/// copy names it, is on the bottom after it, and the pair builds.
#[test]
fn a_rest_roughs_twin_rests_on_the_roughs_twin() {
    let mut project = two_sided_pond_alone();
    let small = dc_project::Tool {
        id: ToolId::new("t9"),
        name: "1/8 in end mill".into(),
        diameter_mm: 3.175,
        ..project.tools[0].clone()
    };
    project.tools.push(small);
    let Operation::SurfaceRough(top) = rough(&project, Boundary::ToModelEdge) else {
        panic!("a Surface Rough");
    };
    let rest = SurfaceRoughOp {
        id: OperationId::new("o2"),
        name: "Rough rest".into(),
        tool: ToolId::new("t9"),
        rest_of: Some(OperationId::new("o1")),
        ..top.clone()
    };
    let base = with(
        project,
        vec![Operation::SurfaceRough(top), Operation::SurfaceRough(rest)],
    );
    assert!(
        copy_to_other_side(&base, &OperationId::new("o2"), true).is_err(),
        "the rough has no twin yet"
    );
    let (pair, rough_twin) = copy_to_other_side(&base, &OperationId::new("o1"), true).unwrap();
    let (pair, rest_twin) = copy_to_other_side(&pair, &OperationId::new("o2"), true).unwrap();
    let position = |id: &OperationId| pair.operations.iter().position(|o| o.id() == id);
    assert!(position(&rough_twin) < position(&rest_twin));
    let Some(Operation::SurfaceRough(bottom)) =
        pair.operations.iter().find(|o| o.id() == &rest_twin)
    else {
        panic!("the twin is a Surface Rough");
    };
    assert_eq!(bottom.face, Face::Bottom);
    assert_eq!(bottom.rest_of, Some(rough_twin));
    assert_eq!(build_errors(&on(&pair, "grbl")), Vec::<String>::new());
}
