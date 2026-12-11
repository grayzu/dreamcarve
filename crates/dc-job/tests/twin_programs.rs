// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Twins and depths from the stock on written programs, on all six
//! post-processors (`docs/specs/phase-7/twins-and-through.md`,
//! capabilities 189, 195 and 223, acceptance 220, 225, 226 and 248,
//! S32, S33 and S36; design addendum, "Test plan", slice 50): a drawn
//! part cut round To the middle from both faces is refused by the build
//! and by the emitter with no tab, and with tabs each program's deepest
//! Z is the resolved depth; the pair follows a change of the thickness
//! and writes what the same depths typed write; and an open path's twin
//! writes what a Duplicate, a Move and Left and Right swapped by hand
//! write.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_gcode::parse::MachineMove;
use dc_gcode::transform::MachineTransform;
use dc_geometry::{Point, Point3, Polyline, Transform, Vertex, assert_approx_eq};
use dc_job::twins::copy_to_other_side;
use dc_job::{Program, ProgramSplit};
use dc_project::test_support::sample_project;
use dc_project::{
    DefinitionId, Depth, Face, FeatureDefinition, FeatureInstance, Flip, InstanceId, Operation,
    OperationId, PlacedTab, PostProcessorRef, ProfileOp, Project, Side, Sides, Stock, TabId,
    TabShape,
};

use common::DATE;

/// The six bundled post-processors.
const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];
/// The through-cut allowance of every Profile here, mm.
const ALLOWANCE_MM: f64 = 0.2;

fn op(id: &str) -> OperationId {
    OperationId::new(id)
}

/// A stock 100 × 60 mm, `thickness_mm` thick, turned left to right, on
/// `post`: the part `i1`, a 50 × 30 rectangle at (10, 12), and the open
/// path `i4`.
fn plaque(thickness_mm: f64) -> Project {
    let mut project = sample_project();
    project.stock = Stock {
        width_mm: 100.0,
        height_mm: 60.0,
        thickness_mm: Some(thickness_mm),
        sides: Sides::Two {
            flip: Flip::LeftToRight,
        },
    };
    project.operations.clear();
    project.definitions.clear();
    project.instances.clear();
    let open = Polyline::new(
        vec![
            Vertex::new(66.0, 34.0, 0.0),
            Vertex::new(84.0, 44.0, 0.0),
            Vertex::new(74.0, 54.0, 0.0),
        ],
        false,
    );
    for (n, profile, at) in [
        (
            "1",
            Polyline::rect(Point::new(0.0, 0.0), 50.0, 30.0),
            (10.0, 12.0),
        ),
        ("4", open, (0.0, 0.0)),
    ] {
        let definition = DefinitionId::new(format!("d{n}"));
        project.definitions.insert(
            definition.clone(),
            FeatureDefinition {
                id: definition.clone(),
                name: format!("Shape {n}"),
                shape: None,
                profiles: vec![profile],
                model: None,
            },
        );
        project.instances.push(FeatureInstance {
            id: InstanceId::new(format!("i{n}")),
            definition,
            transform: Transform::translate(at.0, at.1),
            name: format!("Shape {n}"),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: None,
            z_bottom_mm: None,
        });
    }
    project
}

/// The sample's Profile as `o1`, round `target`, `depth`, no tab request.
fn profile(target: &str, depth: Depth) -> ProfileOp {
    let Some(Operation::Profile(mut p)) = sample_project().operations.into_iter().next() else {
        panic!("the sample starts with a Profile");
    };
    p.id = op("o1");
    p.name = "Cut out".into();
    p.targets = vec![InstanceId::new(target)];
    p.depth = Some(depth);
    p.through_cut_allowance_mm = ALLOWANCE_MM;
    p.tabs = None;
    p
}

/// `project` with `post`.
fn on(project: &Project, post: &str) -> Project {
    let mut project = project.clone();
    project.post_processor = PostProcessorRef::latest(post).expect("bundled");
    project
}

/// The programs `build` writes for `project` on `post`, which must have
/// no error.
fn programs(project: &Project, post: &str) -> Vec<Program> {
    let built = dc_job::build(&on(project, post), ProgramSplit::ProjectDefault, DATE);
    assert!(
        !built.findings.has_errors(),
        "{post}: {:?}",
        built.findings.errors
    );
    assert!(!built.programs.is_empty(), "{post}: no program");
    built.programs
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

/// Four 6 mm tabs `height_mm` high on the part's outline, on `face`.
fn tabs(face: Face, height_mm: f64) -> Vec<PlacedTab> {
    [(25.0, 0.0), (25.0, 30.0), (0.0, 15.0), (50.0, 15.0)]
        .iter()
        .enumerate()
        .map(|(k, (x_mm, y_mm))| PlacedTab {
            id: TabId::new(format!("tab{k}")),
            instance: InstanceId::new("i1"),
            profile: 0,
            x_mm: *x_mm,
            y_mm: *y_mm,
            width_mm: 6.0,
            height_mm,
            shape: TabShape::Rect,
            holds_slug: Some(false),
            face,
        })
        .collect()
}

/// The drawn part round by an Outside Profile To the middle on the top
/// and its twin, `thickness_mm` thick: with no tab, and with tabs on the
/// bottom twin.
fn middle_pair(thickness_mm: f64) -> (Project, Project) {
    let mut top = profile("i1", Depth::Middle);
    top.side = Side::Outside;
    let mut base = plaque(thickness_mm);
    base.operations = vec![Operation::Profile(top)];
    let (pair, _) = copy_to_other_side(&base, &op("o1"), true).unwrap();
    let mut held = pair.clone();
    held.tabs = tabs(Face::Bottom, 12.0);
    (pair, held)
}

/// Capability 223, S36 and acceptance 248, on every post-processor: with
/// no tab the build refuses the pair (`shape_loose`) and so does the
/// emitter called directly; with tabs on the bottom twin it is written,
/// and each side's program goes no deeper than the resolved depth, half
/// the thickness and the allowance, from its own face.
#[test]
fn a_drawn_part_is_refused_and_held_on_six_posts() {
    let (pair, held) = middle_pair(18.0);
    for post in POSTS {
        let project = on(&pair, post);
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert!(built.programs.is_empty(), "{post}: nothing is written");
        assert!(
            built
                .findings
                .errors
                .iter()
                .any(|f| f.message.contains("would leave `Shape 1` loose")),
            "{post}: {:?}",
            built.findings.errors
        );
        let generated: Vec<dc_job::EmitOp> = project
            .operations
            .iter()
            .flat_map(|o| dc_job::generate_operation(&project, o.id()).runs)
            .collect();
        let emitted =
            dc_gcode::emit_programs(&project, &generated, ProgramSplit::ProjectDefault, DATE);
        assert!(
            matches!(emitted, Err(dc_gcode::ExportError::ShapeLoose { .. })),
            "{post}: {emitted:?}"
        );

        let written = programs(&held, post);
        assert_eq!(written.len(), 2, "{post}: a program a side");
        for program in &written {
            assert_approx_eq!(
                deepest_z_mm(&held, post, program),
                18.0 - (9.0 + ALLOWANCE_MM),
                1e-3
            );
        }
    }
}

/// S32 and acceptance 226: To the middle on both twins follows a change
/// of the thickness with no other edit, on every post-processor: the
/// programs are those of the same pair with the new depth typed, and
/// each still meets the other past the middle by the allowance.
#[test]
fn a_middle_pair_follows_the_thickness_on_six_posts() {
    for thickness_mm in [18.0, 20.0, 15.5] {
        let (_, held) = middle_pair(thickness_mm);
        let typed_mm = thickness_mm / 2.0 + ALLOWANCE_MM;
        let mut typed = held.clone();
        for o in &mut typed.operations {
            if let Operation::Profile(p) = o {
                p.depth = Some(Depth::Mm(typed_mm));
            }
        }
        for post in POSTS {
            let (got, want) = (programs(&held, post), programs(&typed, post));
            assert_eq!(got.len(), want.len(), "{thickness_mm} {post}");
            for (g, w) in got.iter().zip(&want) {
                assert_eq!(g.text, w.text, "{thickness_mm} {post}");
                assert_approx_eq!(deepest_z_mm(&held, post, g), thickness_mm - typed_mm, 1e-3);
            }
        }
    }
}

/// Capability 189, S33 and acceptance 220: an open path's twin cuts the
/// same physical side of the line. On every post-processor its programs
/// are byte-equal to those of the top's Duplicate moved to the bottom
/// with Left and Right swapped by hand; the copy that keeps its setting,
/// as a moved operation does, writes something else.
#[test]
fn an_open_paths_twin_writes_as_one_swapped_by_hand() {
    for side in [Side::Left, Side::Right] {
        let mut top = profile("i4", Depth::Mm(3.0));
        top.side = side;
        let mut base = plaque(18.0);
        base.operations = vec![Operation::Profile(top.clone())];
        let (twinned, new) = copy_to_other_side(&base, &op("o1"), true).unwrap();
        let unlinked = |p: &Project| {
            let mut p = p.clone();
            for o in &mut p.operations {
                *o = o.clone().with_twin(None);
            }
            p
        };
        let by_hand = |swap: bool| {
            let mut copy = top.clone();
            copy.id = new.clone();
            copy.face = Face::Bottom;
            if swap {
                copy.side = match side {
                    Side::Left => Side::Right,
                    _ => Side::Left,
                };
            }
            let mut p = base.clone();
            p.operations.push(Operation::Profile(copy));
            p
        };
        for post in POSTS {
            let got = programs(&unlinked(&twinned), post);
            let want = programs(&by_hand(true), post);
            assert_eq!(got.len(), want.len(), "{side:?} {post}");
            for (g, w) in got.iter().zip(&want) {
                assert_eq!(g.text, w.text, "{side:?} {post}");
            }
            let kept = programs(&by_hand(false), post);
            assert!(
                got.iter().zip(&kept).any(|(g, k)| g.text != k.text),
                "{side:?} {post}: the swap is seen in the program"
            );
        }
    }
}
