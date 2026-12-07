// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Two-sided machining through the pipeline
//! (`docs/specs/phase-7/two-sided-design.md`, "Test plan"). Slice 23
//! holds the project format alone, so what is here is the refusal: a
//! project with two sides, or with an operation on the bottom side,
//! writes no program until the slices that cut a side are built (25, 26
//! and 28). Each of them replaces its part of this file with its tests.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_job::ProgramSplit;
use dc_project::test_support::{relief_project, sample_project, two_sided_project};
use dc_project::{Face, Flip, Operation, OperationId, Sides};

use common::DATE;

const SPLITS: [ProgramSplit; 3] = [
    ProgramSplit::ProjectDefault,
    ProgramSplit::ProgramPerTool,
    ProgramSplit::OneProgram,
];

/// The error findings of a build, as (operation, message).
fn errors(built: &dc_job::Built) -> Vec<(Option<OperationId>, String)> {
    built
        .findings
        .errors
        .iter()
        .map(|finding| (finding.op.clone(), finding.message.clone()))
        .collect()
}

/// The two-sided fixture is a valid project, and nothing is written for
/// it, on either board and with every split: each of its enabled
/// operations, top and bottom, has an error that names the slice that
/// will cut it, and there is no program and no generated run.
#[test]
fn a_two_sided_project_writes_nothing_until_a_side_can_be_cut() {
    let project = two_sided_project();
    assert!(!dc_job::validation(&project).has_errors());
    for split in SPLITS {
        let built = dc_job::build(&project, split, DATE);
        assert!(built.programs.is_empty(), "{split:?}");
        assert!(built.generated.is_none(), "{split:?}");
        let errors = errors(&built);
        let refused: Vec<(String, &str)> = errors
            .iter()
            .map(|(op, message)| {
                let slice = message
                    .split_once("slice ")
                    .and_then(|(_, rest)| rest.get(..2))
                    .unwrap_or_else(|| panic!("no slice in {message}"));
                assert!(message.contains("cannot cut a two-sided project yet"));
                (op.clone().expect("on its operation").to_string(), slice)
            })
            .collect();
        assert_eq!(
            refused,
            vec![
                ("o1".to_owned(), "26"),
                ("o2".to_owned(), "28"),
                ("o3".to_owned(), "28"),
                ("o4".to_owned(), "28"),
                ("o5".to_owned(), "28"),
            ],
            "{split:?}"
        );
    }
    for id in ["o1", "o4"] {
        let generated = dc_job::generate_operation(&project, &OperationId::new(id));
        assert!(generated.runs.is_empty(), "{id}");
        assert!(generated.findings.has_errors(), "{id}");
    }
}

/// A project with one side made two-sided, with nothing on its bottom:
/// its top operations are not cut as before either, since their programs
/// would lack the side's name and its header (S28).
#[test]
fn the_top_side_alone_writes_nothing_either() {
    for mut project in [sample_project(), relief_project()] {
        assert!(
            !dc_job::build(&project, ProgramSplit::ProjectDefault, DATE)
                .programs
                .is_empty()
        );
        project.stock.sides = Sides::Two {
            flip: Flip::FrontToBack,
        };
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert!(built.programs.is_empty(), "{}", project.name);
        assert!(built.findings.has_errors(), "{}", project.name);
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
