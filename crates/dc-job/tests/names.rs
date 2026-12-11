// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Program names (`docs/specs/phase-4/design.md`, "Test plan → dc-job
//! (slice 1)"): as the CLI wrote them before the move.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_job::{ProgramSplit, program_names, program_suffixes};

use common::{DATE, load_dcv, repo_root};

/// The names the CLI wrote for a one-tool project (`<stem>.nc`), a
/// project with one program per tool run (`<stem>-<k>-T<n>.nc`) and an
/// Inlay's two boards (`<stem>-<board>-<k>-T<n>.nc`, #498), read off the
/// files the build before the move left (`expected/golden/`,
/// `expected/quick-start/`).
#[test]
fn program_names_match_the_cli() {
    let names = |path: &str, stem: &str| {
        let project = load_dcv(&repo_root().join(path));
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert!(
            built.findings.errors.is_empty(),
            "{stem}: {:?}",
            built.findings
        );
        (
            program_names(&project, stem, &built.programs),
            program_suffixes(&project, &built.programs),
        )
    };
    // One tool: one program, named after the stem alone.
    let (single, suffixes) = names("tests/golden/profile-ramp/dreamcarve.dcv", "profile-ramp");
    assert_eq!(single, ["profile-ramp.nc"]);
    assert_eq!(suffixes, [""]);
    // Two tools, one program per run: the run's place and tool number.
    let (per_tool, _) = names("tests/fixtures/plaque.dcv", "plaque");
    assert_eq!(per_tool, ["plaque-1-T2.nc", "plaque-2-T1.nc"]);
    let (per_tool, _) = names("tests/fixtures/sign.dcv", "sign");
    assert_eq!(
        per_tool,
        [
            "sign-1-T2.nc",
            "sign-2-T1.nc",
            "sign-3-T3.nc",
            "sign-4-T1.nc"
        ]
    );
    // An Inlay: each board's programs, counted from 1 within the board.
    let (boards, suffixes) = names("tests/fixtures/dc.dcv", "dc");
    assert_eq!(
        boards,
        [
            "dc-female-1-T2.nc",
            "dc-female-2-T1.nc",
            "dc-male-1-T2.nc",
            "dc-male-2-T1.nc",
            "dc-male-3-T2.nc",
        ]
    );
    assert_eq!(suffixes[2], "-male-1-T2");
    // The stem is the caller's: the app names programs after the file it
    // saves to, as `-o` does.
    let (renamed, _) = names("tests/fixtures/plaque.dcv", "job");
    assert_eq!(renamed, ["job-1-T2.nc", "job-2-T1.nc"]);
}

/// S28 (`docs/specs/phase-7/two-sided-design.md`, "Programs per side"):
/// a two-sided project's programs are named after their side, counted
/// from 1 within the side, one program a side included; with an Inlay
/// too, after the side and the board, and a male board's after the board
/// alone, since it is never turned over. A one-sided project's names are
/// what they were.
#[test]
fn programs_are_named_by_side() {
    use dc_project::test_support::{sample_inlay, sample_pocket, sample_project, tool_v_bit_90};
    use dc_project::{Face, Flip, MaleBoard, Operation, OperationId, Sides};

    let build = |project: &dc_project::Project, split| {
        let built = dc_job::build(project, split, DATE);
        assert!(built.findings.errors.is_empty(), "{:?}", built.findings);
        let faces: Vec<Option<Face>> = built.programs.iter().map(|p| p.face).collect();
        (program_names(project, "job", &built.programs), faces)
    };

    // The sample's Profile on the top (`t1`), and on the bottom a Pocket
    // with the same tool and an Inlay's female with the V-bit `t2`.
    let mut project = sample_project();
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    project.tools.push(tool_v_bit_90());
    // The Profile cuts inside the rectangle: no part of drawn shapes is
    // cut out (twins-and-through capability 200), which these names do
    // not need.
    if let Some(Operation::Profile(profile)) = project.operations.first_mut() {
        profile.side = dc_project::Side::Inside;
    }
    let mut pocket = sample_pocket();
    pocket.face = Face::Bottom;
    project.operations.push(Operation::Pocket(pocket));
    let (names, faces) = build(&project, ProgramSplit::ProjectDefault);
    assert_eq!(names, ["job-top-1-T1.nc", "job-bottom-1-T1.nc"]);
    assert_eq!(faces, [Some(Face::Top), Some(Face::Bottom)]);

    // One side alone cut: still its side's name.
    let mut top_only = project.clone();
    top_only.operations.truncate(1);
    assert_eq!(
        build(&top_only, ProgramSplit::ProjectDefault).0,
        ["job-top-1-T1.nc"]
    );
    let mut one_sided = top_only.clone();
    one_sided.stock.sides = Sides::One;
    assert_eq!(
        build(&one_sided, ProgramSplit::ProjectDefault),
        (vec!["job.nc".to_owned()], vec![None])
    );

    // An Inlay on each side, each with its male: the female of each on
    // its side of the stock, both males on the male board, which has no
    // side.
    let inlay = |id: &str, face: Face| {
        let mut inlay = sample_inlay();
        inlay.id = OperationId::new(id);
        inlay.face = face;
        // The male engages the bit `depth − glue gap + plug depth`,
        // within its 3.175 mm cone.
        inlay.plug_depth_mm = Some(0.9);
        inlay.male_board = MaleBoard {
            thickness_mm: Some(8.0),
            ..MaleBoard::default()
        };
        Operation::Inlay(inlay)
    };
    project.operations.push(inlay("o7", Face::Top));
    project.operations.push(inlay("o8", Face::Bottom));
    let (names, faces) = build(&project, ProgramSplit::ProgramPerTool);
    assert_eq!(
        names,
        [
            "job-top-female-1-T1.nc",
            "job-top-female-2-T2.nc",
            "job-bottom-female-1-T1.nc",
            "job-bottom-female-2-T2.nc",
            "job-male-1-T2.nc",
            "job-male-2-T2.nc",
        ]
    );
    assert_eq!(
        faces,
        [
            Some(Face::Top),
            Some(Face::Top),
            Some(Face::Bottom),
            Some(Face::Bottom),
            None,
            None
        ]
    );
}
