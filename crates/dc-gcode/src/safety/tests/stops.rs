// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A program never runs on across a stop (`docs/specs/phase-7/stop-after.md`,
//! capabilities 238–241, S38; slice 67). The emitter ends a program after
//! an operation marked Stop after, and the safety pass refuses a program
//! whose spans run on past one, or whose header does not name its stop
//! once. Most tests here are sabotage: the pass is handed what the
//! emitter never writes.
//!
//! The fixture is the sample project: its rectangle profiled 3 mm deep
//! with no tabs (`o1`, Stop after, a note), then pocketed 2 mm deep
//! (`o2`), one tool.

use super::*;
use crate::emit::{EmitOp, ProgramSplit, emit_programs, stop_line};
use dc_cam::{generate_pocket, generate_profile};
use dc_project::test_support::sample_pocket;
use dc_project::{Depth, OperationId, PostProcessorRef, StopAfter};

const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

/// The note.
const NOTE: &str = "Pin the stock (through the holes)!";

/// The sample's Profile `o1`, 3 mm, no tabs, stopped after with
/// [`NOTE`], and a Pocket `o2` of the same rectangle, 2 mm deep.
fn stopped() -> Project {
    let mut project = sample_project();
    if let Some(Operation::Profile(op)) = project.operations.first_mut() {
        op.depth = Some(Depth::Mm(3.0));
        op.tabs = None;
        op.stop_after = Some(StopAfter {
            note: NOTE.to_owned(),
        });
    }
    let mut pocket = sample_pocket();
    pocket.id = OperationId::new("o2");
    pocket.depth = Some(Depth::Mm(2.0));
    project.operations.push(Operation::Pocket(pocket));
    project
}

/// Every operation of `project`, generated, in list order.
fn runs(project: &Project) -> Vec<EmitOp> {
    project
        .operations
        .iter()
        .map(|operation| {
            let toolpath = match operation {
                Operation::Profile(op) => generate_profile(project, op).unwrap().0,
                Operation::Pocket(op) => generate_pocket(project, op).unwrap().0,
                other => panic!("the fixture has no {other:?}"),
            };
            (operation.clone(), project.tools[0].clone(), toolpath).into()
        })
        .collect()
}

/// S38: in both tool-change modes the stop ends the program, though one
/// tool cuts both; the program after it names it, once, in the words
/// the comment sanitizer leaves; and one program of both is refused by
/// name.
#[test]
fn a_stop_ends_the_program_in_both_modes() {
    for id in POSTS {
        let mut project = stopped();
        project.post_processor = PostProcessorRef::latest(id).unwrap();
        let post = project.post_processor.resolve().unwrap();
        let runs = runs(&project);
        let line = stop_line(&post, &project.operations[0]);
        assert!(
            line.contains("Stopped after o1 Cut out: Pin the stock through the holes"),
            "{id}: {line}"
        );
        let mut splits = vec![ProgramSplit::ProgramPerTool];
        if post.tool_change.has_m6() {
            splits.push(ProgramSplit::OneProgram);
        }
        for split in splits {
            let (programs, _) = emit_programs(&project, &runs, split, "2026-10-15").unwrap();
            assert_eq!(programs.len(), 2, "{id}, {split:?}");
            let count = |text: &str| {
                text.lines()
                    .filter(|l| without_line_number(l) == line)
                    .count()
            };
            assert_eq!(count(&programs[0].text), 0, "{id}, {split:?}");
            assert_eq!(count(&programs[1].text), 1, "{id}, {split:?}");
            assert!(programs[0].stop.is_none(), "{id}");
            assert_eq!(
                programs[1].stop.as_ref().map(|s| s.note.as_str()),
                Some(NOTE),
                "{id}"
            );
        }
        let err = emit(&project, &runs, "2026-10-15").unwrap_err();
        assert!(
            matches!(&err, ExportError::StopRunsOn { op, next }
                if op.as_str() == "o1" && next.as_str() == "o2"),
            "{id}: {err:?}"
        );
    }
    assert_eq!(
        ExportError::StopRunsOn {
            op: OperationId::new("o1"),
            next: OperationId::new("o2"),
        }
        .to_string(),
        "operation `o2` is in the same program as `o1`, which is marked Stop after; the program ends after it; nothing is exported"
    );
}

/// Sabotage, S38 on the written text: the program after a stop whose
/// stop line is gone, or there twice, is refused.
#[test]
fn a_program_with_its_stop_line_removed_is_refused() {
    for id in ["grbl", "mach3"] {
        let mut project = stopped();
        project.post_processor = PostProcessorRef::latest(id).unwrap();
        let post = project.post_processor.resolve().unwrap();
        let (programs, _) = emit_programs(
            &project,
            &runs(&project),
            ProgramSplit::ProjectDefault,
            "2026-10-15",
        )
        .unwrap();
        let stop = &project.operations[0];
        let text = &programs[1].text;
        check_stop(text, &post, &[], Some(stop)).unwrap();
        let line = stop_line(&post, stop);
        let lines: Vec<&str> = text.lines().collect();
        let without: String = lines
            .iter()
            .filter(|l| without_line_number(l) != line)
            .map(|l| format!("{l}\n"))
            .collect();
        let refused = |text: &str, stop: Option<&Operation>, why: &str| {
            let err = check_stop(text, &post, &[], stop).unwrap_err();
            assert!(
                matches!(&err, ExportError::StopHeader { .. }),
                "{id}, {why}: {err:?}"
            );
        };
        refused(&without, Some(stop), "the line removed");
        refused(&format!("{line}\n{text}"), Some(stop), "named twice");
    }
}
