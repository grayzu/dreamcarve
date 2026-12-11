// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Depths from the stock through the pipeline, on written programs
//! (`docs/specs/phase-7/twins-and-through.md`, capabilities 195–198,
//! acceptance 225–227, S32; design addendum, "Test plan", slice 46):
//! Through writes what a depth typed as the thickness writes; Leave and
//! To the middle cut from the far face and the middle; the deepest Z of
//! every program is the resolved depth and never below the stock bottom
//! but by the through-cut allowance; safe Z and feeds are those of the
//! same depth typed as a number; a change of the thickness is followed.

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
use dc_geometry::{Point, Point3, Polyline, Transform, assert_approx_eq};
use dc_job::{Program, ProgramSplit};
use dc_project::test_support::{
    sample_bore, sample_drill, sample_engrave, sample_pocket, sample_project,
};
use dc_project::{
    DefinitionId, Depth, Face, FeatureDefinition, FeatureInstance, Flip, InstanceId, Operation,
    OperationId, PlacedTab, PostProcessorRef, Project, Sides, Stock, TabId, TabShape, Units,
};

use common::DATE;

/// The six bundled post-processors.
const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];
/// Three of them, for the slower sweeps.
const THREE: [&str; 3] = ["grbl", "linuxcnc", "mach3"];

/// The stock's width and height, mm.
const W: f64 = 100.0;
const H: f64 = 60.0;

/// A plaque `thickness_mm` thick: the part `i1`, a 50 × 30 rectangle at
/// (10, 12); the hole `i2`, a circle of radius 4 at (22, 22); the pocket
/// `i3`, a 24 × 12 rectangle at (30, 26). Two-sided when `two`.
fn plaque(thickness_mm: f64, two: bool) -> Project {
    let mut project = sample_project();
    project.stock = Stock {
        width_mm: W,
        height_mm: H,
        thickness_mm: Some(thickness_mm),
        sides: if two {
            Sides::Two {
                flip: Flip::LeftToRight,
            }
        } else {
            Sides::One
        },
    };
    project.operations.clear();
    project.definitions.clear();
    project.instances.clear();
    for (n, profile, at) in [
        (
            "1",
            Polyline::rect(Point::new(0.0, 0.0), 50.0, 30.0),
            (10.0, 12.0),
        ),
        (
            "2",
            Polyline::circle(Point::new(0.0, 0.0), 4.0),
            (22.0, 22.0),
        ),
        (
            "3",
            Polyline::rect(Point::new(0.0, 0.0), 24.0, 12.0),
            (30.0, 26.0),
        ),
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

/// The five kinds the through-cut rule covers, each named `o<kind>`,
/// targeting its shape, with `depth`, the allowance `allowance_mm`, cut
/// from `face`. The Profile cuts outside the part with four tabs
/// requested, so it is held on its own side.
fn of_kind(kind: &str, depth: Depth, allowance_mm: f64, face: Face) -> Operation {
    let id = OperationId::new(format!("o{kind}"));
    let mut operation = match kind {
        "profile" => {
            let Some(Operation::Profile(mut op)) = sample_project().operations.into_iter().next()
            else {
                panic!("the sample project starts with a Profile");
            };
            op.targets = vec![InstanceId::new("i1")];
            Operation::Profile(op)
        }
        "pocket" => {
            let mut op = sample_pocket();
            op.targets = vec![InstanceId::new("i3")];
            Operation::Pocket(op)
        }
        "engrave" => {
            let mut op = sample_engrave();
            op.targets = vec![InstanceId::new("i3")];
            Operation::Engrave(op)
        }
        "bore" => {
            let mut op = sample_bore();
            op.targets = vec![InstanceId::new("i2")];
            Operation::Bore(op)
        }
        "drill" => {
            let mut op = sample_drill();
            op.targets = vec![InstanceId::new("i2")];
            Operation::Drill(op)
        }
        other => panic!("no kind {other}"),
    };
    match &mut operation {
        Operation::Profile(op) => {
            op.id = id;
            op.depth = Some(depth);
            op.through_cut_allowance_mm = allowance_mm;
        }
        Operation::Pocket(op) => {
            op.id = id;
            op.depth = Some(depth);
            op.through_cut_allowance_mm = allowance_mm;
        }
        Operation::Engrave(op) => {
            op.id = id;
            op.depth = Some(depth);
            op.through_cut_allowance_mm = allowance_mm;
        }
        Operation::Bore(op) => {
            op.id = id;
            op.depth = Some(depth);
            op.through_cut_allowance_mm = allowance_mm;
        }
        Operation::Drill(op) => {
            op.id = id;
            op.depth = Some(depth);
            op.through_cut_allowance_mm = allowance_mm;
        }
        _ => unreachable!(),
    }
    operation.with_face(face)
}

const KINDS: [&str; 5] = ["profile", "pocket", "engrave", "bore", "drill"];

/// The programs of `project` on post-processor `post`, built with no
/// error.
fn programs(project: &Project, post: &str) -> Vec<Program> {
    let mut project = project.clone();
    project.post_processor = PostProcessorRef::latest(post).expect("bundled");
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        !built.findings.has_errors(),
        "{post}: {:?}",
        built.findings.errors
    );
    assert!(!built.programs.is_empty(), "{post}: no program");
    built.programs
}

/// Every move of `program`, in the frame it was written from (project
/// space for the top side, the stock turned over for the bottom), mm.
fn moves(project: &Project, post: &str, program: &Program) -> Vec<Point3> {
    let mut project = project.clone();
    project.post_processor = PostProcessorRef::latest(post).expect("bundled");
    let resolved = project.post_processor.resolve().expect("bundled");
    let transform = MachineTransform::new(&project, &resolved).expect("a transform");
    let model = dc_gcode::CycleModel::of(&resolved);
    let moves: Vec<MachineMove> =
        dc_gcode::parse_motion_with(&program.text, &model).expect("the program parses");
    moves
        .into_iter()
        .filter_map(|mv| {
            let to = mv.to;
            Some(transform.to_project(Point3::new(to.x?, to.y?, to.z?), mv.units))
        })
        .collect()
}

/// The lowest Z any move of `program` reaches, in its frame, mm above
/// the stock bottom.
fn deepest_z_mm(project: &Project, post: &str, program: &Program) -> f64 {
    moves(project, post, program)
        .iter()
        .map(|p| p.z)
        .fold(f64::INFINITY, f64::min)
}

/// `project` with `operations`.
fn with(mut project: Project, operations: Vec<Operation>) -> Project {
    project.operations = operations;
    project
}

/// Acceptance 225: for each of the five kinds, in a millimetre and an
/// inch project, with allowances 0 and 0.2 mm, cut from either face:
/// Through writes the programs of the same project with the depth typed
/// as the thickness, on all six post-processors.
#[test]
fn through_writes_as_typed_thickness() {
    for (units, thickness_mm) in [(Units::Mm, 18.0), (Units::Inch, 19.05)] {
        for allowance_mm in [0.0, 0.2] {
            for face in [Face::Top, Face::Bottom] {
                for kind in KINDS {
                    let mut base = plaque(thickness_mm, face == Face::Bottom);
                    base.display_units = units;
                    let through = with(
                        base.clone(),
                        vec![of_kind(kind, Depth::Through, allowance_mm, face)],
                    );
                    let typed = with(
                        base,
                        vec![of_kind(kind, Depth::Mm(thickness_mm), allowance_mm, face)],
                    );
                    for post in POSTS {
                        let what = format!("{kind} {units:?} {allowance_mm} {face:?} {post}");
                        let (got, want) = (programs(&through, post), programs(&typed, post));
                        assert_eq!(got.len(), want.len(), "{what}");
                        for (g, w) in got.iter().zip(&want) {
                            assert_eq!(g.text, w.text, "{what}");
                        }
                    }
                }
            }
        }
    }
}

/// S1 and S32: the deepest Z of every program with a Through depth is
/// exactly the stock bottom less the allowance, on three
/// post-processors, from either face.
#[test]
fn deepest_z_is_bottom_minus_allowance() {
    for allowance_mm in [0.0, 0.2] {
        for face in [Face::Top, Face::Bottom] {
            for kind in KINDS {
                let project = with(
                    plaque(18.0, face == Face::Bottom),
                    vec![of_kind(kind, Depth::Through, allowance_mm, face)],
                );
                for post in THREE {
                    for program in programs(&project, post) {
                        assert_approx_eq!(
                            deepest_z_mm(&project, post, &program),
                            -allowance_mm,
                            1e-3
                        );
                    }
                }
            }
        }
    }
}

/// Acceptance 225 and 227: after the thickness is changed, Through and
/// Leave write the programs of the new thickness, with no other edit;
/// a plain number does not follow.
#[test]
fn thickness_change_follows_through_and_leave() {
    for kind in KINDS {
        for (from_mm, to_mm) in [(18.0, 19.0), (18.0, 17.6)] {
            let through = with(
                plaque(from_mm, false),
                vec![of_kind(kind, Depth::Through, 0.2, Face::Top)],
            );
            let mut changed = through.clone();
            changed.stock.thickness_mm = Some(to_mm);
            let typed = with(
                plaque(to_mm, false),
                vec![of_kind(kind, Depth::Mm(to_mm), 0.2, Face::Top)],
            );
            for post in THREE {
                let (got, want) = (programs(&changed, post), programs(&typed, post));
                for (g, w) in got.iter().zip(&want) {
                    assert_eq!(g.text, w.text, "{kind} {from_mm} → {to_mm} {post}");
                }
                for program in &got {
                    assert_approx_eq!(deepest_z_mm(&changed, post, program), -0.2, 1e-3);
                }
            }
            let leave = Depth::Leave { leave_mm: 0.5 };
            let mut skin = with(
                plaque(from_mm, false),
                vec![of_kind(kind, leave, 0.2, Face::Top)],
            );
            skin.stock.thickness_mm = Some(to_mm);
            for post in THREE {
                for program in programs(&skin, post) {
                    assert_approx_eq!(deepest_z_mm(&skin, post, &program), 0.5, 1e-3);
                }
            }
        }
    }
}

/// Acceptance 226: Leave 0.5 mm cuts to 17.5 mm in 18 mm stock and to
/// 24.5 mm in 25 mm stock, from either face, and writes what the same
/// depth typed writes; Leave 0 is Through.
#[test]
fn leave_cuts_from_the_far_face() {
    for (thickness_mm, deep_mm) in [(18.0, 17.5), (25.0, 24.5)] {
        for face in [Face::Top, Face::Bottom] {
            for kind in KINDS {
                let base = plaque(thickness_mm, face == Face::Bottom);
                let leave = with(
                    base.clone(),
                    vec![of_kind(kind, Depth::Leave { leave_mm: 0.5 }, 0.2, face)],
                );
                let typed = with(
                    base.clone(),
                    vec![of_kind(kind, Depth::Mm(deep_mm), 0.2, face)],
                );
                let none = with(
                    base.clone(),
                    vec![of_kind(kind, Depth::Leave { leave_mm: 0.0 }, 0.2, face)],
                );
                let through = with(base, vec![of_kind(kind, Depth::Through, 0.2, face)]);
                for post in THREE {
                    let what = format!("{kind} {thickness_mm} {face:?} {post}");
                    for (g, w) in programs(&leave, post).iter().zip(&programs(&typed, post)) {
                        assert_eq!(g.text, w.text, "{what}");
                        assert_approx_eq!(deepest_z_mm(&leave, post, g), 0.5, 1e-3);
                    }
                    for (g, w) in programs(&none, post).iter().zip(&programs(&through, post)) {
                        assert_eq!(g.text, w.text, "Leave 0, {what}");
                    }
                }
            }
        }
    }
}

/// Four 6 mm tabs `height_mm` high on the part's outline, on `face`: on
/// the bottom, 12 mm high, they stand above the top's cut to the middle,
/// so a Profile round the part from both faces leaves it held (S36).
fn part_tabs(face: Face, height_mm: f64) -> Vec<PlacedTab> {
    [(25.0, 0.0), (25.0, 30.0), (0.0, 15.0), (50.0, 15.0)]
        .iter()
        .enumerate()
        .map(|(k, (x_mm, y_mm))| PlacedTab {
            id: TabId::new(format!("tab{}{k}", if face == Face::Top { 1 } else { 2 })),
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

/// Acceptance 226 and the design's "The resolver": a Profile and a
/// Pocket and their counterparts on the bottom, all To the middle, in
/// 18 mm stock with an allowance of 0.2 mm, cut to 9.2 mm from each
/// face: each goes past the middle by exactly the allowance, so the
/// two cuts overlap by twice it, and each writes what 9.2 typed writes,
/// its safe Z and feeds unchanged, on three post-processors.
#[test]
fn middle_from_both_faces_overlaps_by_twice_the_allowance() {
    for allowance_mm in [0.0, 0.2] {
        for kind in ["profile", "pocket", "bore", "drill"] {
            let pair = |depth: Depth| {
                let mut top = of_kind(kind, depth, allowance_mm, Face::Top);
                let mut bottom = of_kind(kind, depth, allowance_mm, Face::Bottom);
                // The placed tabs below hold the part, not a request.
                for op in [&mut top, &mut bottom] {
                    if let Operation::Profile(op) = op {
                        op.tabs = None;
                    }
                }
                match &mut bottom {
                    Operation::Profile(op) => op.id = OperationId::new("oprofile2"),
                    Operation::Pocket(op) => op.id = OperationId::new("opocket2"),
                    Operation::Bore(op) => op.id = OperationId::new("obore2"),
                    Operation::Drill(op) => op.id = OperationId::new("odrill2"),
                    _ => {}
                }
                let mut project = with(plaque(18.0, true), vec![top, bottom]);
                project.tabs = part_tabs(Face::Bottom, 12.0);
                project
            };
            let middle = pair(Depth::Middle);
            let typed = pair(Depth::Mm(9.0 + allowance_mm));
            for post in THREE {
                let what = format!("{kind} {allowance_mm} {post}");
                let (got, want) = (programs(&middle, post), programs(&typed, post));
                assert_eq!(got.len(), want.len(), "{what}");
                let mut faces = Vec::new();
                for (g, w) in got.iter().zip(&want) {
                    assert_eq!(g.text, w.text, "{what}");
                    let deepest_mm = deepest_z_mm(&middle, post, g);
                    // Each from its own face, to the middle and past it
                    // by the allowance.
                    assert_approx_eq!(deepest_mm, 9.0 - allowance_mm, 1e-3);
                    faces.push((g.face, deepest_mm));
                }
                // The top's cut reaches down to 9 − a above the bottom;
                // the bottom's, in project space, up to 9 + a: they
                // overlap by twice the allowance.
                let top = faces.iter().find(|(f, _)| *f == Some(Face::Top)).unwrap().1;
                let bottom = faces
                    .iter()
                    .find(|(f, _)| *f == Some(Face::Bottom))
                    .unwrap()
                    .1;
                let reaches_up_mm = 18.0 - bottom;
                assert_approx_eq!(reaches_up_mm - top, 2.0 * allowance_mm, 1e-3);
            }
        }
    }
}

/// The pipeline never writes below the material bottom but by the
/// allowance, whatever the depth's form, on all six post-processors; and
/// the highest Z and the feeds of a program with a choice are those of
/// the same depth typed.
#[test]
fn safe_z_and_feeds_unchanged() {
    for kind in KINDS {
        for depth in [
            Depth::Through,
            Depth::Leave { leave_mm: 1.5 },
            Depth::Mm(18.0),
        ] {
            let project = with(
                plaque(18.0, false),
                vec![of_kind(kind, depth, 0.2, Face::Top)],
            );
            for post in POSTS {
                for program in programs(&project, post) {
                    let all = moves(&project, post, &program);
                    let lowest = all.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
                    assert!(lowest >= -0.2 - 1e-6, "{kind} {depth:?} {post}: {lowest}");
                    // Safe Z: 5 mm over the stock top.
                    let highest = all.iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max);
                    assert!(
                        highest >= 18.0 + 5.0 - 1e-3,
                        "{kind} {depth:?} {post}: {highest}"
                    );
                    let feeds: Vec<&str> = program
                        .text
                        .split_whitespace()
                        .filter(|w| w.starts_with('F'))
                        .collect();
                    assert!(!feeds.is_empty(), "{kind} {depth:?} {post}");
                }
            }
        }
    }
}
