// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Programs a side (`docs/specs/phase-7/two-sided.md`, S28 and S30;
//! `docs/specs/phase-7/two-sided-design.md`, "Programs per side" and
//! "Test plan → Programs a side, 2.5D (slice 26)"). The emitter makes
//! each side's view of the project itself and writes that side's
//! programs apart; the safety pass holds each to the stock as it lies
//! and to the side its header names. Most tests here are sabotage: the
//! emitter and the pass are handed what the pipeline never makes.
//!
//! The fixture is the sample project made two-sided: its 50 × 30 mm
//! rectangle at (10, 10) on 100 × 100 × 6 mm stock, off both centre
//! lines, so the bottom view has it somewhere else for either flip.

use super::*;
use crate::emit::{EmitOp, ProgramSplit, emit_programs, side_lines};
use dc_cam::{generate_pocket, generate_profile};
use dc_project::test_support::{photo_project, sample_pocket, two_sided_project};
use dc_project::{Face, Flip, PostProcessorRef, SideError, Sides};

const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];
const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

/// The sample project cut from two sides: its Profile `o1` on the top,
/// 3 mm deep with no tabs, and a Pocket `o2` of the same rectangle on
/// the bottom, 2 mm deep.
fn two_sided(flip: Flip) -> Project {
    let mut project = sample_project();
    project.stock.sides = Sides::Two { flip };
    if let Some(Operation::Profile(op)) = project.operations.first_mut() {
        op.depth_mm = Some(3.0);
        op.tabs = None;
    }
    let mut pocket = sample_pocket();
    pocket.depth_mm = Some(2.0);
    pocket.face = Face::Bottom;
    project.operations.push(Operation::Pocket(pocket));
    project
}

/// Every operation of `project` generated in its side's view, as the
/// pipeline hands them to the emitter: the operation as the view has it,
/// its toolpath in the view's frame, tagged with its side.
fn runs(project: &Project) -> Vec<EmitOp> {
    let mut runs = Vec::new();
    for face in [Face::Top, Face::Bottom] {
        let view = project.on_side(face).unwrap();
        for operation in &view.operations {
            let toolpath = match operation {
                Operation::Profile(op) => generate_profile(&view, op).unwrap().0,
                Operation::Pocket(op) => generate_pocket(&view, op).unwrap().0,
                other => panic!("the fixture has no {other:?}"),
            };
            let tool = view.tools[0].clone();
            runs.push(EmitOp {
                face,
                ..(operation.clone(), tool, toolpath).into()
            });
        }
    }
    runs
}

/// Acceptance 204 and S28: the two sides are two programs, the top's
/// first, though one tool cuts both and the project asks for one program
/// a tool run; each says its side; and one program of both is refused by
/// name.
#[test]
fn no_program_holds_two_sides() {
    for flip in FLIPS {
        let project = two_sided(flip);
        let runs = runs(&project);
        for split in [ProgramSplit::ProjectDefault, ProgramSplit::ProgramPerTool] {
            let (programs, _) = emit_programs(&project, &runs, split, "2026-10-15").unwrap();
            let faces: Vec<Option<Face>> = programs.iter().map(|p| p.face).collect();
            assert_eq!(faces, [Some(Face::Top), Some(Face::Bottom)], "{flip:?}");
            assert!(programs[0].text.contains("Cut out"), "{flip:?}");
            assert!(!programs[0].text.contains("Pocket"), "{flip:?}");
            assert!(programs[1].text.contains("Pocket"), "{flip:?}");
            assert!(!programs[1].text.contains("Cut out"), "{flip:?}");
        }
        let err = emit(&project, &runs, "2026-10-15").unwrap_err();
        assert!(
            matches!(&err, ExportError::MixedSides { first, other }
                if first.as_str() == "o1" && other.as_str() == "o2"),
            "{flip:?}: {err:?}"
        );
        assert_eq!(
            err.to_string(),
            "operation `o2` is cut from the other side than operation `o1`, the program's first; a program is of one side, and the stock is turned over between them"
        );
        // Each side by itself is one program of that side.
        for (run, face) in runs.iter().zip([Face::Top, Face::Bottom]) {
            let (program, _) = emit(&project, std::slice::from_ref(run), "2026-10-15").unwrap();
            assert_eq!(program.face, Some(face), "{flip:?}");
        }
    }
}

/// S28 on six post-processors: the emitter writes the two lines of
/// [`side_lines`] into every program of a two-sided project, in the
/// definition's own comment form, and into no program of a one-sided
/// one. The words are the design's.
#[test]
fn every_header_names_its_side_on_six_posts() {
    for id in POSTS {
        for flip in FLIPS {
            let mut project = two_sided(flip);
            project.post_processor = PostProcessorRef::latest(id).unwrap();
            let post = project.post_processor.resolve().unwrap();
            let (programs, _) = emit_programs(
                &project,
                &runs(&project),
                ProgramSplit::ProgramPerTool,
                "2026-10-15",
            )
            .unwrap();
            for (program, face) in programs.iter().zip([Face::Top, Face::Bottom]) {
                for line in side_lines(&post, face, flip) {
                    let found = program
                        .text
                        .lines()
                        .filter(|written| without_line_number(written) == line)
                        .count();
                    assert_eq!(found, 1, "{id}, {flip:?}: `{line}`");
                }
            }
        }
    }
    let grbl = sample_project().post_processor.resolve().unwrap();
    assert_eq!(
        side_lines(&grbl, Face::Top, Flip::LeftToRight),
        ["; Side 1 of 2: top", "; Stock as set up, top face up"]
    );
    assert_eq!(
        side_lines(&grbl, Face::Bottom, Flip::FrontToBack),
        ["; Side 2 of 2: bottom", "; Stock turned over front to back"]
    );
    let mach3 = PostProcessorRef::latest("mach3")
        .unwrap()
        .resolve()
        .unwrap();
    assert_eq!(
        side_lines(&mach3, Face::Bottom, Flip::LeftToRight),
        [
            "( Side 2 of 2: bottom )",
            "( Stock turned over left to right )"
        ]
    );
    let (project, op, tool) = partless_fixture();
    let text = emit_one(&project, &op, &tool, one_cut(3.0)).unwrap();
    assert!(
        !text.contains("Side ") && !text.contains("Stock "),
        "{text}"
    );
}

/// Sabotage, S28: a run handed to the emitter under the other side's
/// name is refused, whichever way it is wrong. The operation is not on
/// that side; or it is, but was taken from the project as drawn and not
/// from the side's view, so nothing says its toolpath is in the view's
/// frame.
#[test]
fn a_program_given_the_other_sides_span_is_refused() {
    for flip in FLIPS {
        let project = two_sided(flip);
        let runs = runs(&project);
        let not_on_side = |runs: &[EmitOp], op: &str, face: Face| {
            let err = emit_programs(&project, runs, ProgramSplit::ProjectDefault, "2026-10-15")
                .unwrap_err();
            assert!(
                matches!(&err, ExportError::NotOnSide { op: named, face: said }
                    if named.as_str() == op && *said == face),
                "{flip:?}: {err:?}"
            );
        };
        // The top's Profile, said to be the bottom's.
        let mut swapped = runs.clone();
        swapped[0].face = Face::Bottom;
        not_on_side(&swapped, "o1", Face::Bottom);
        // The bottom's Pocket, said to be the top's.
        let mut swapped = runs.clone();
        swapped[1].face = Face::Top;
        not_on_side(&swapped, "o2", Face::Top);
        // The bottom's Pocket as the project draws it, not as its view
        // has it: still marked as on the bottom.
        let mut as_drawn = runs.clone();
        as_drawn[1].op = project.operations[1].clone();
        not_on_side(&as_drawn, "o2", Face::Bottom);
    }
    assert_eq!(
        ExportError::NotOnSide {
            op: dc_project::OperationId::new("o2"),
            face: Face::Bottom
        }
        .to_string(),
        "operation `o2` was not given as the bottom side's view of the project has it, so its run is not known to be cut from that side; nothing is exported"
    );

    // A project with one side has no bottom to cut from.
    let (project, op, tool) = partless_fixture();
    let run = EmitOp {
        face: Face::Bottom,
        ..(Operation::Profile(op), tool, one_cut(3.0)).into()
    };
    let err = emit(&project, &[run], "2026-10-15").unwrap_err();
    assert!(
        matches!(
            err,
            ExportError::SideView {
                face: Face::Bottom,
                reason: SideError::OneSided
            }
        ),
        "{err:?}"
    );
}

/// Sabotage, S28, on the written text: a program of a two-sided stock
/// whose side line is gone, is there twice, names the other side, or
/// tells the other way of turning the stock over, is refused; so is one
/// written for no side, and one written for a side of a stock that has
/// one. A definition that numbers its lines is read through the number.
#[test]
fn a_program_with_its_side_line_removed_is_refused() {
    for id in ["grbl", "mach3"] {
        for flip in FLIPS {
            let mut project = two_sided(flip);
            project.post_processor = PostProcessorRef::latest(id).unwrap();
            let post = project.post_processor.resolve().unwrap();
            let (programs, _) = emit_programs(
                &project,
                &runs(&project),
                ProgramSplit::ProjectDefault,
                "2026-10-15",
            )
            .unwrap();
            let stock = &project.stock;
            for (program, face) in programs.iter().zip([Face::Top, Face::Bottom]) {
                let what = format!("{id}, {flip:?}, {face:?}");
                let side =
                    |text: &str, face: Option<Face>| check_side(text, &post, stock, face, &[]);
                side(&program.text, Some(face)).unwrap_or_else(|e| panic!("{what}: {e}"));
                let refused = |text: &str, why: &str| {
                    let err = side(text, Some(face)).unwrap_err();
                    assert!(
                        matches!(err, ExportError::SideHeader { expected: Some(f) } if f == face),
                        "{what}, {why}: {err:?}"
                    );
                };
                let [names, lies] = side_lines(&post, face, flip);
                let is = |line: &str, wanted: &str| without_line_number(line) == wanted;
                let lines: Vec<&str> = program.text.lines().collect();
                let without = |wanted: &str| -> String {
                    lines
                        .iter()
                        .filter(|line| !is(line, wanted))
                        .map(|line| format!("{line}\n"))
                        .collect()
                };
                refused(&without(&names), "the side's name removed");
                refused(&without(&lies), "how the stock lies removed");
                let twice: String = lines
                    .iter()
                    .flat_map(|line| std::iter::repeat_n(*line, 1 + usize::from(is(line, &names))))
                    .map(|line| format!("{line}\n"))
                    .collect();
                refused(&twice, "named twice");
                // The other side's lines in place of its own.
                let [other_names, other_lies] = side_lines(&post, face.other(), flip);
                let other = program
                    .text
                    .replace(&names, &other_names)
                    .replace(&lies, &other_lies);
                refused(&other, "the other side named");
                // Written for the other side, the text is that side's.
                assert!(matches!(
                    side(&program.text, Some(face.other())),
                    Err(ExportError::SideHeader { .. })
                ));
                // The other flip's line beside its own.
                let other_flip = match flip {
                    Flip::LeftToRight => Flip::FrontToBack,
                    Flip::FrontToBack => Flip::LeftToRight,
                };
                let [_, turned_otherwise] = side_lines(&post, Face::Bottom, other_flip);
                refused(
                    &format!("{turned_otherwise}\n{}", program.text),
                    "the other flip told",
                );
                // For no side at all.
                let err = side(&program.text, None).unwrap_err();
                assert!(
                    matches!(err, ExportError::SideHeader { expected: None }),
                    "{what}: {err:?}"
                );
            }
        }
    }
    assert_eq!(
        ExportError::SideHeader {
            expected: Some(Face::Bottom)
        }
        .to_string(),
        "the program's header does not name the bottom side and how the stock lies for it, once each and nothing else; nothing is exported"
    );

    // The whole pass asks it first: a program of a two-sided stock
    // checked for no side, and one of a one-sided stock for a side.
    let (mut project, op, tool) = partless_fixture();
    let text = emit_one(&project, &op, &tool, one_cut(3.0)).unwrap();
    let post = project.post_processor.resolve().unwrap();
    let transform = MachineTransform::new(&project, &post).unwrap();
    let tolerances = Tolerances {
        flatten_mm: 0.01,
        arc_fit_mm: None,
    };
    let whole = |stock: &Stock, face: Option<Face>| {
        check_parsed(
            &text,
            &post,
            &transform,
            stock,
            6.0,
            tolerances,
            ProgramHeights::default(),
            face,
            &[],
        )
        .unwrap_err()
    };
    let err = whole(&project.stock, Some(Face::Top));
    assert!(
        matches!(
            err,
            ExportError::SideView {
                reason: SideError::OneSided,
                ..
            }
        ),
        "{err:?}"
    );
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    let err = whole(&project.stock, None);
    assert!(
        matches!(err, ExportError::SideHeader { expected: None }),
        "{err:?}"
    );
    // A span still on the bottom side was not taken from a view.
    let mut bottom = op.clone();
    bottom.face = Face::Bottom;
    let bottom = Operation::Profile(bottom);
    let toolpath = one_cut(3.0);
    let spans = [OpSpan {
        op: &bottom,
        tool: &tool,
        toolpath: &toolpath,
        material: &NO_MATERIAL,
        tabs: &[],
        lines: 1..2,
    }];
    let err = check_side(&text, &post, &project.stock, Some(Face::Bottom), &spans).unwrap_err();
    assert!(matches!(err, ExportError::NotOnSide { .. }), "{err:?}");
}

/// Sabotage, S30: a bottom Pocket's toolpath, made in the bottom view,
/// handed to the emitter as the same Pocket on the top side. The moves
/// are where the pocket is once the stock is turned over, and the top
/// view has the pocket where it was drawn: the pass refuses the cut as
/// outside its pocket (S9). So a missing mirror is caught on the written
/// program, not only by the tests of the mirror.
#[test]
fn a_bottom_program_cut_into_the_top_view_is_refused() {
    for flip in FLIPS {
        let project = two_sided(flip);
        let runs = runs(&project);
        let mut on_top = project.clone();
        on_top.operations = on_top
            .operations
            .into_iter()
            .map(|op| op.with_face(Face::Top))
            .collect();
        let unturned = EmitOp {
            op: on_top.operations[1].clone(),
            face: Face::Top,
            ..runs[1].clone()
        };
        let err = emit(&on_top, std::slice::from_ref(&unturned), "2026-10-15").unwrap_err();
        assert!(
            matches!(&err, ExportError::OffMaterial { op, .. } if op.as_str() == "o2"),
            "{flip:?}: {err:?}"
        );
        // And the top view's own pocket toolpath is accepted there.
        let top_view = on_top.on_side(Face::Top).unwrap();
        let Operation::Pocket(pocket) = &top_view.operations[1] else {
            panic!("a Pocket");
        };
        let own = EmitOp {
            toolpath: generate_pocket(&top_view, pocket).unwrap().0,
            ..unturned
        };
        emit(&on_top, &[own], "2026-10-15").unwrap();
    }
}

/// Sabotage, S30: a bottom program written for the stock turned over
/// front to back, checked against the project turned over left to right
/// (and the reverse). The pocket is somewhere else in each view, so the
/// pass refuses the cut.
#[test]
fn a_bottom_program_of_the_other_flip_is_refused() {
    for (flip, other) in [
        (Flip::LeftToRight, Flip::FrontToBack),
        (Flip::FrontToBack, Flip::LeftToRight),
    ] {
        let project = two_sided(flip);
        let own = runs(&project);
        let of_other_flip = EmitOp {
            toolpath: runs(&two_sided(other))[1].toolpath.clone(),
            ..own[1].clone()
        };
        assert_ne!(of_other_flip.toolpath, own[1].toolpath);
        let err = emit(&project, &[of_other_flip], "2026-10-15").unwrap_err();
        assert!(
            matches!(&err, ExportError::OffMaterial { op, .. } if op.as_str() == "o2"),
            "{flip:?}: {err:?}"
        );
    }
}

/// What the emitter still refuses of a two-sided project, whatever its
/// caller checked: a surface operation that cuts round a model with
/// tabs (slice 29 builds a model's tabs into the surface; written now,
/// the program would cut them away), and a Photo V-Carve on the bottom
/// (a picture has no mirrored form).
#[test]
fn a_surface_run_round_a_tabbed_model_and_a_bottom_photo_are_refused_by_name() {
    let project = two_sided_project();
    assert_eq!(project.model_tabs.len(), 4);
    let tool = project.tools[0].clone();
    for face in [Face::Top, Face::Bottom] {
        let view = project.on_side(face).unwrap();
        let rough = view
            .operations
            .iter()
            .find(|op| matches!(op, Operation::SurfaceRough(_)))
            .unwrap()
            .clone();
        let run = EmitOp {
            face,
            ..(rough.clone(), tool.clone(), one_cut(20.0)).into()
        };
        let err = emit_programs(&project, &[run], ProgramSplit::ProjectDefault, "2026-10-15")
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            format!(
                "operation `{}` cuts round instance `i1`, a model with tabs, and this build of DreamCarve cannot leave a model's tabs standing yet (two-sided machining, slice 29); nothing is exported",
                rough.id()
            ),
            "{face:?}: {err:?}"
        );
    }

    let mut photo = photo_project();
    photo.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    photo.operations = photo
        .operations
        .into_iter()
        .map(|op| match op {
            Operation::PhotoVCarve(_) => op.with_face(Face::Bottom),
            other => other,
        })
        .collect();
    let view = photo.on_side(Face::Bottom).unwrap();
    let carve = view.operations[0].clone();
    assert!(matches!(carve, Operation::PhotoVCarve(_)));
    let run = EmitOp {
        face: Face::Bottom,
        ..(carve, photo.tools[1].clone(), one_cut(5.0)).into()
    };
    let err = emit(&photo, &[run], "2026-10-15").unwrap_err();
    assert!(matches!(err, ExportError::PhotoOnBottom { .. }), "{err:?}");
}
