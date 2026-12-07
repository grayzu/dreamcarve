// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Two-sided machining before its programs are built
//! (`docs/specs/phase-7/two-sided-design.md`, "Slices → 23"): the safety
//! pass refuses every program written for a stock cut from two sides, or
//! holding an operation of the bottom side, whatever its caller checked.
//! Slice 26 replaces this refusal with S28 and the tests of it.

use super::*;
use dc_project::{Face, Flip, Sides};

/// A program the fixture writes and the pass accepts, as text.
fn accepted() -> (Project, dc_project::ProfileOp, Tool, Toolpath) {
    let (project, op, tool) = partless_fixture();
    let toolpath = one_cut(3.0);
    emit_one(&project, &op, &tool, toolpath.clone()).expect("the one-sided program is written");
    (project, op, tool, toolpath)
}

/// Sabotage: the emitter is handed runs the pipeline never generated,
/// for a project with two sides. It writes nothing: the safety pass
/// refuses the written program by name, for either flip.
#[test]
fn a_program_of_a_two_sided_project_is_refused() {
    let (mut project, op, tool, toolpath) = accepted();
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        project.stock.sides = Sides::Two { flip };
        let err = emit_one(&project, &op, &tool, toolpath.clone()).unwrap_err();
        assert!(
            matches!(&err, ExportError::SidesNotBuilt { op: named, bottom: false } if *named == op.id),
            "{flip:?}: {err:?}"
        );
        assert_eq!(
            err.to_string(),
            "operation `o1` is in a project cut from two sides, and this build of DreamCarve cannot write a two-sided project's programs yet (two-sided machining, slice 26); nothing is exported"
        );
    }
}

/// Sabotage: a run of an operation on the bottom side, in a project with
/// one side or two, is never written as if it were the top's.
#[test]
fn a_program_of_a_bottom_side_operation_is_refused() {
    let (mut project, mut op, tool, toolpath) = accepted();
    op.face = Face::Bottom;
    for sides in [
        Sides::One,
        Sides::Two {
            flip: Flip::LeftToRight,
        },
    ] {
        project.stock.sides = sides;
        let err = emit_one(&project, &op, &tool, toolpath.clone()).unwrap_err();
        assert!(
            matches!(&err, ExportError::SidesNotBuilt { op: named, bottom: true } if *named == op.id),
            "{sides:?}: {err:?}"
        );
    }
}
