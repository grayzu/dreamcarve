// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Slice 18 of phase 4 (`docs/specs/phase-4/design.md`, "Architecture →
//! Export" and "Test plan → Export"; #547): `dc_app::export::plan` waits
//! for generation, then builds the snapshot afresh with `dc_job`'s own
//! entry points, so the programs the export sheet lists and writes are
//! the CLI's (functional capability 77, S20). The byte comparison with
//! the `dreamcarve` binary itself is `crates/dreamcarve/tests/gui_equality.rs`.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_app::export::{self, Boards, Options, Plan, Ready};
use dc_app::test_support::{DATE, Harness};
use dc_app::{Command, Strings};
use dc_job::summary::before_you_start;
use dc_job::{Built, EstimateConfig, ProgramSplit, Tier};
use dc_project::{Board, Project, ToolChangeMode};

use common::{fixture, plaque_bytes, read, repo_root};

/// The export options with the harness's date and the default estimate
/// settings.
fn options() -> Options {
    Options::new(DATE, EstimateConfig::default())
}

/// The plan, which must be ready.
fn ready(harness: &Harness, options: &Options) -> Ready {
    match export::plan(&harness.app, options) {
        Plan::Ready(ready) => *ready,
        Plan::Waiting => panic!("the plan waits after generation finished"),
    }
}

/// An app on `bytes`, every operation generated.
fn generated(bytes: &[u8]) -> Harness {
    let mut harness = Harness::open(bytes).expect("the fixture opens");
    harness.generate();
    harness
}

/// What the CLI builds for `project`: `dc_job::build_board` with the same
/// arguments `export` passes.
fn cli_build(project: &Project, split: ProgramSplit, board: Option<Board>) -> Built {
    dc_job::build_board(project, split, DATE, board)
}

/// Export waits while any operation is pending, generating or stale, and
/// is ready once every result is in; an edit makes it wait again, and so
/// does Stop, which leaves stale operations held.
#[test]
fn plan_waits_for_generation() {
    let mut harness = Harness::open(&plaque_bytes()).unwrap();
    assert!(!harness.app.pending().is_empty());
    assert_eq!(export::plan(&harness.app, &options()), Plan::Waiting);
    // Half done: one operation in, the rest still pending.
    let work = harness.app.next_work().unwrap();
    let result = dc_app::generation::execute(
        harness.app.project(),
        work,
        DATE,
        &EstimateConfig::default(),
    );
    harness.app.accept(result);
    assert_eq!(export::plan(&harness.app, &options()), Plan::Waiting);

    harness.generate();
    assert!(matches!(
        export::plan(&harness.app, &options()),
        Plan::Ready(_)
    ));

    let mut stock = harness.app.project().stock.clone();
    stock.width_mm += 5.0;
    harness.run(Command::SetStock(stock)).unwrap();
    assert_eq!(
        export::plan(&harness.app, &options()),
        Plan::Waiting,
        "every toolpath is stale after the stock changed"
    );
    harness.app.stop();
    assert!(harness.app.pending().is_empty());
    assert_eq!(
        export::plan(&harness.app, &options()),
        Plan::Waiting,
        "Stop leaves the toolpaths stale: export still waits"
    );
    harness.app.regenerate_all();
    harness.generate();
    assert!(matches!(
        export::plan(&harness.app, &options()),
        Plan::Ready(_)
    ));
}

/// The rows are the CLI's programs, built afresh: the same text, the
/// names `export` gives them under the chosen stem, the operations the
/// incremental `finish` lists, and the step before each as the CLI's
/// report says it. The plaque, the sign and the inlay fixture.
#[test]
fn plan_lists_programs_as_the_cli_prints_them() {
    for name in ["plaque", "sign", "dc"] {
        let harness = generated(&read(&fixture(&format!("{name}.dcv"))));
        let ready = ready(&harness, &options());
        let project = harness.app.project();
        let built = cli_build(project, ProgramSplit::ProjectDefault, None);
        assert!(built.findings.errors.is_empty(), "{name}: {built:?}");
        let texts: Vec<&str> = ready
            .programs
            .iter()
            .map(|p| p.program.text.as_str())
            .collect();
        let cli: Vec<&str> = built.programs.iter().map(|p| p.text.as_str()).collect();
        assert!(texts == cli, "{name}: the programs differ from build's");

        let stem = format!("{name}-out");
        assert_eq!(
            ready.names(&stem),
            dc_job::program_names(project, &stem, &built.programs),
            "{name}: the names"
        );
        assert_eq!(ready.by_board, name == "dc", "{name}: grouped by board");

        // The incremental results agree on what each program cuts.
        let incremental = harness.programs();
        assert_eq!(incremental.len(), ready.programs.len(), "{name}");
        for (row, finished) in ready.programs.iter().zip(incremental) {
            assert_eq!(row.operations, finished.operations, "{name}: {}", row.name);
            assert_eq!(row.estimate_line, finished.estimate_line, "{name}");
        }
        // The step before each, as `export` prints it.
        let mut k_in_board = 0;
        let mut board = None;
        let single = built.programs.len() == 1 && !ready.by_board;
        for (row, program) in ready.programs.iter().zip(&built.programs) {
            if board != Some(program.board) {
                board = Some(program.board);
                k_in_board = 0;
            }
            assert_eq!(row.before, before_you_start(program, k_in_board, single));
            k_in_board += 1;
        }
        assert!(ready.blocked().is_none(), "{name}: nothing blocks");
    }
}

/// Acceptance 76's clause "with the male thickness cleared … the Export
/// step lists the female board only" (capability 68a): the inlay
/// fixture's male board thickness emptied in the editor, as the window
/// empties it. Nothing blocks the export (`inlay_male_board_unset` is a
/// warning), every program the plan lists is the female board's, under
/// the names and with the bytes `dreamcarve export` writes for that file,
/// and there are fewer than with the thickness set, when the male's are
/// listed too.
#[test]
fn male_thickness_cleared_exports_the_female_board_only() {
    let bytes = read(&fixture("dc.dcv"));
    let mut harness = generated(&bytes);
    let both = ready(&harness, &options());
    assert!(both.programs.iter().any(|p| p.program.board == Board::Male));

    let inlay = harness.app.project().operations[0].clone();
    let thickness = dc_app::editor::fields::rows(&inlay)
        .into_iter()
        .find(|row| row.key == "male_board.thickness_mm")
        .expect("the male board's thickness row");
    let cleared = dc_app::editor::commit_text(harness.app.project(), &inlay, thickness, "")
        .expect("an empty thickness is accepted")
        .expect("and is a change");
    harness.run(cleared).unwrap();
    harness.generate();
    assert!(
        harness
            .warnings()
            .iter()
            .any(|f| f.code.as_deref() == Some("inlay_male_board_unset") && f.tier != Tier::Error),
        "{:?}",
        harness.warnings()
    );

    let ready = ready(&harness, &options());
    assert_eq!(ready.blocked(), None, "the female still exports");
    assert!(!ready.programs.is_empty());
    assert!(
        ready
            .programs
            .iter()
            .all(|p| p.program.board == Board::Female),
        "no male program is listed"
    );
    assert!(ready.programs.len() < both.programs.len());
    let names = ready.names("dc");
    assert!(
        names
            .iter()
            .all(|n| !n.contains("male") || n.contains("female")),
        "{names:?}"
    );
    let built = cli_build(harness.app.project(), ProgramSplit::ProjectDefault, None);
    let cli: Vec<&str> = built.programs.iter().map(|p| p.text.as_str()).collect();
    let texts: Vec<&str> = ready
        .programs
        .iter()
        .map(|p| p.program.text.as_str())
        .collect();
    assert!(texts == cli, "the programs are the CLI's for that file");
    assert_eq!(
        names,
        dc_job::program_names(harness.app.project(), "dc", &built.programs),
        "under the CLI's names"
    );
}

/// Acceptance 76 and 85: with the inlay fixture's female board unticked,
/// the plan lists the male board's programs alone, as `export --board
/// male` writes them, and nothing in the project changes; unticking both
/// leaves nothing to export.
#[test]
fn board_tick_filters_without_saving() {
    let bytes = read(&fixture("dc.dcv"));
    let harness = generated(&bytes);
    let before = harness.save().unwrap();
    let undo = harness.app.undo_label().map(str::to_owned);

    for (boards, board) in [
        (
            Boards {
                female: false,
                male: true,
            },
            Board::Male,
        ),
        (
            Boards {
                female: true,
                male: false,
            },
            Board::Female,
        ),
    ] {
        let options = Options {
            boards,
            ..options()
        };
        let ready = ready(&harness, &options);
        let built = cli_build(
            harness.app.project(),
            ProgramSplit::ProjectDefault,
            Some(board),
        );
        assert!(!ready.programs.is_empty(), "{board:?}");
        assert!(ready.programs.iter().all(|p| p.program.board == board));
        let texts: Vec<&str> = ready
            .programs
            .iter()
            .map(|p| p.program.text.as_str())
            .collect();
        let cli: Vec<&str> = built.programs.iter().map(|p| p.text.as_str()).collect();
        assert!(texts == cli, "{board:?}: the programs differ");
        let prefix = format!("dc-{}-", board.as_str());
        assert!(
            ready.names("dc").iter().all(|n| n.starts_with(&prefix)),
            "{:?}",
            ready.names("dc")
        );
    }

    let none = Options {
        boards: Boards {
            female: false,
            male: false,
        },
        ..options()
    };
    let ready = ready(&harness, &none);
    assert!(ready.programs.is_empty());
    assert!(
        ready.blocked().is_some(),
        "no board ticked: nothing to write"
    );

    assert_eq!(harness.save().unwrap(), before, "the project is unchanged");
    assert!(!harness.app.is_dirty());
    assert_eq!(harness.app.undo_label().map(str::to_owned), undo);
}

/// Acceptance 84: a tool without a feed is the CLI's error, which blocks
/// export; a project with warnings only (the version 14 plaque, whose
/// holes are too small for its drill) exports and lists them.
#[test]
fn errors_disable_warnings_do_not() {
    let mut harness = Harness::open(&plaque_bytes()).unwrap();
    // The first operation's tool: the plaque has one tool it never uses.
    let project = harness.app.project();
    let used = project.operations[0].run_tools()[0].clone();
    let mut tool = project.tools.iter().find(|t| t.id == used).unwrap().clone();
    tool.feed_mm_min = None;
    harness.run(Command::UpdateTool(tool)).unwrap();
    harness.generate();
    let blocked = ready(&harness, &options());
    let cli = cli_build(harness.app.project(), ProgramSplit::ProjectDefault, None);
    assert!(!cli.findings.errors.is_empty());
    assert_eq!(blocked.findings, cli.findings, "the CLI's findings");
    assert!(blocked.programs.is_empty());
    assert_eq!(
        blocked.blocked().as_deref(),
        Some(cli.findings.errors[0].message.as_str()),
        "Export is disabled with the first error"
    );

    let warned =
        repo_root().join("crates/dreamcarve/tests/fixtures/holds-slug-migration/plaque.dcv");
    let harness = generated(&read(&warned));
    let ready = ready(&harness, &options());
    assert!(ready.blocked().is_none(), "warnings do not block");
    assert!(!ready.programs.is_empty());
    assert!(
        ready
            .findings
            .warnings
            .iter()
            .any(|f| f.tier == Tier::Warning && f.code.as_deref() == Some("drill_hole_too_small")),
        "the warnings are listed: {:?}",
        ready.findings.warnings
    );
}

/// Acceptance 85: exporting the sign with *one program* overridden writes
/// one program with `M6` and leaves `tool_change_mode` as it was; on a
/// post-processor without `M6` the override is refused with the CLI's
/// message.
#[test]
fn override_not_saved() {
    let mut harness = generated(&read(&fixture("sign.dcv")));
    let before = harness.save().unwrap();
    let mode = harness.app.project().post_processor.tool_change_mode;
    assert_eq!(mode, ToolChangeMode::SeparatePrograms);

    let one = Options {
        split: ProgramSplit::OneProgram,
        ..options()
    };
    let ready = ready(&harness, &one);
    assert_eq!(ready.programs.len(), 1, "one program");
    assert!(ready.programs[0].program.text.contains("M6"));
    assert_eq!(harness.save().unwrap(), before, "the file is unchanged");
    assert_eq!(harness.app.project().post_processor.tool_change_mode, mode);

    harness
        .run(Command::SwitchPost {
            id: "grbl".to_owned(),
        })
        .unwrap();
    harness.generate();
    let refused = self::ready(&harness, &one);
    let cli = cli_build(harness.app.project(), ProgramSplit::OneProgram, None);
    assert!(refused.programs.is_empty());
    assert_eq!(refused.findings, cli.findings);
    assert_eq!(
        refused.blocked().as_deref(),
        Some(cli.findings.errors[0].message.as_str()),
        "refused with the CLI's message"
    );
}

/// Capability 77 and acceptance 102: when errors block export, the sheet
/// says so in one line above its footer, counting the errors the CLI
/// found: one gives `1 error blocks export`, two `2 errors block export`;
/// a project with none has no line. The sheet writes the programs and
/// nothing else: the toolpath preview is the Viewport's SVG dump
/// (`scene::svg_dump_equals_preview`), and `export --preview` writes it
/// from the CLI.
#[test]
fn blocking_line_names_the_error_count() {
    let strings = Strings::english();
    let plaque = generated(&plaque_bytes());
    let clear = ready(&plaque, &options());
    assert!(clear.findings.errors.is_empty());
    assert_eq!(clear.blocking_line(&strings), None, "no error, no line");
    let files = clear.files("plaque");
    assert_eq!(files.len(), clear.programs.len(), "the programs only");
    assert!(files.iter().all(|(name, _)| !name.ends_with(".svg")));

    // Tools without a feed: the CLI's errors.
    let mut harness = Harness::open(&plaque_bytes()).unwrap();
    let mut used: Vec<_> = harness
        .app
        .project()
        .operations
        .iter()
        .flat_map(dc_project::Operation::run_tools)
        .cloned()
        .collect();
    used.sort();
    used.dedup();
    let mut lines = Vec::new();
    for id in used.iter().take(2) {
        let project = harness.app.project();
        let mut tool = project.tools.iter().find(|t| &t.id == id).unwrap().clone();
        tool.feed_mm_min = None;
        harness.run(Command::UpdateTool(tool)).unwrap();
        harness.generate();
        let blocked = ready(&harness, &options());
        let cli = cli_build(harness.app.project(), ProgramSplit::ProjectDefault, None);
        assert_eq!(blocked.findings, cli.findings, "the CLI's findings");
        lines.push((
            blocked.findings.errors.len(),
            blocked.blocking_line(&strings),
        ));
    }
    assert_eq!(
        lines,
        [
            (1, Some("1 error blocks export".to_owned())),
            (2, Some("2 errors block export".to_owned())),
        ]
    );
}

/// The folder the result tests name: never written, only shown.
fn folder() -> std::path::PathBuf {
    std::path::PathBuf::from("/Users/sam/cnc")
}

/// Capability 77a and acceptance 102 (#625): the plaque's export result
/// reads, in three parts, `2 programs written`; the files
/// `plaque-1-T2.nc`, `plaque-2-T1.nc` in run order and the folder they
/// went to; and run instructions whose steps are the CLI's step-before
/// lines and whose notes are the controller notes `export` prints (the
/// `G43.1` and `G51` lines), in the CLI's order.
#[test]
fn result_parts_are_status_files_and_instructions() {
    let strings = Strings::english();
    let harness = generated(&plaque_bytes());
    let ready = ready(&harness, &options());
    let names = ready.names("plaque");
    let result = ready.result(&names, &folder(), &strings);

    assert_eq!(result.status.headline, "2 programs written");
    let files: Vec<&str> = result.files.rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(files, ["plaque-1-T2.nc", "plaque-2-T1.nc"]);
    let numbers: Vec<usize> = result.files.rows.iter().map(|r| r.number).collect();
    assert_eq!(numbers, [1, 2], "run order");
    assert_eq!(result.files.rows[0].tool, "T2 1/8 end mill");
    assert_eq!(
        Some(result.files.rows[0].time.clone()),
        ready.estimate(0),
        "the CLI's estimate"
    );
    assert_eq!(result.files.folder, folder().display().to_string());

    let report = ready.report(&names, None);
    let steps: Vec<&str> = report
        .iter()
        .map(|l| l.trim())
        .filter(|l| l.contains("Before you start:"))
        .collect();
    assert_eq!(steps.len(), 2, "{report:#?}");
    let before: Vec<&str> = result
        .instructions
        .steps
        .iter()
        .map(|s| s.before.as_str())
        .collect();
    assert_eq!(before, steps, "the CLI's step-before lines");
    let notes: Vec<&str> = report
        .iter()
        .map(|l| l.trim())
        .filter(|l| l.contains("G43.1") || l.contains("G51"))
        .collect();
    assert_eq!(notes.len(), 2, "grblHAL's two notes: {report:#?}");
    assert_eq!(result.instructions.notes, notes, "the CLI's notes");
    // Each step carries its program's extents, as the CLI prints them.
    for (k, step) in result.instructions.steps.iter().enumerate() {
        let summary = &ready.programs[k];
        let radius_mm = dc_job::summary::tool_radius_mm(ready.project(), &summary.program);
        let extents: Vec<String> =
            dc_job::summary::describe_extents(ready.project(), &summary.program, radius_mm)
                .iter()
                .map(|l| l.trim().to_owned())
                .collect();
        assert_eq!(step.extents, extents, "program {k}'s extents");
    }
}

/// Capabilities 77 and 77a (the maintainer's smoke test, 2026-11-20: with
/// *One program for all tools* the plaque's one file was listed with its
/// first tool alone, so a two-tool job read as a one-tool job). The plaque
/// planned as one program lists its two tool runs in the order they are
/// cut, each with its tool, the operations it cuts and its time, and says
/// *2 tools, 1 tool change* where a tool run's program names its tool.
/// The runs' times come from the estimate of the program itself, read up
/// to its tool change, so they add up to the program's, in seconds and as
/// they are written. The result's Files row carries the same lines.
/// Written one program per tool, each program has its one tool and no
/// run lines.
#[test]
fn one_program_lists_each_tool_run_with_its_time() {
    let strings = Strings::english();
    let harness = generated(&plaque_bytes());
    let one = Options {
        split: ProgramSplit::OneProgram,
        ..options()
    };
    let ready_one = ready(&harness, &one);
    assert!(ready_one.blocked().is_none(), "nothing blocks");
    assert_eq!(ready_one.names("plaque"), ["plaque.nc"]);
    assert_eq!(ready_one.tool(0, &strings), "2 tools, 1 tool change");
    let runs = ready_one.runs(0, &strings);
    let listed: Vec<(&str, &str)> = runs
        .iter()
        .map(|run| (run.tool.as_str(), run.operations.as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            (
                "T1 1/8 end mill, numbered 2",
                "Screw holes, Border and squiggle"
            ),
            (
                "T2 1/4 end mill, numbered 1",
                "Panel, Square recess, Cut out"
            ),
        ],
        "each tool run, in the order they are cut, numbered in cut order \
         (the plaque is a new project, format 32) with its own number beside"
    );

    // The times: the program's own estimate, divided at its tool change.
    let settings = EstimateConfig::default();
    let program = &ready_one.programs[0];
    let total = program.estimate.expect("the plaque estimates");
    let total_s = dc_job::summary::estimated_s(&total, &settings);
    let shares: Vec<dc_job::Estimate> = program
        .runs
        .iter()
        .map(|run| run.estimate.expect("each run estimates"))
        .collect();
    let sum_s: f64 = shares
        .iter()
        .map(|share| dc_job::summary::estimated_s(share, &settings))
        .sum();
    assert!(
        (sum_s - total_s).abs() < 1e-6,
        "the runs take {sum_s} s, the program {total_s} s"
    );
    let seconds = dc_job::summary::share_seconds(&shares, &total, &settings);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a few minutes, in seconds"
    )]
    let whole = total_s.round() as u64;
    assert_eq!(seconds.iter().sum::<u64>(), whole, "as they are written");
    let times: Vec<&str> = runs.iter().map(|run| run.time.as_str()).collect();
    assert_eq!(
        times,
        dc_job::summary::describe_share_times(&shares, &total, &settings)
    );
    assert_eq!(times, ["45 s", "2 min 54 s"]);
    assert_eq!(ready_one.estimate(0).as_deref(), Some("3 min 39 s"));

    // The result's Files row says the same.
    let names = ready_one.names("plaque");
    let result = ready_one.result(&names, &folder(), &strings);
    let [row] = result.files.rows.as_slice() else {
        panic!("one file: {:?}", result.files.rows);
    };
    assert_eq!(row.tool, "2 tools, 1 tool change");
    assert_eq!(row.time, "3 min 39 s");
    assert_eq!(row.runs, runs);
    let (_, files) = &result.parts()[1];
    for run in &runs {
        for text in [&run.tool, &run.operations, &run.time] {
            assert!(files.contains(text), "Files holds `{text}`: {files:?}");
        }
    }

    // One program per tool: a file has its one tool, as before.
    let ready_each = ready(&harness, &options());
    assert_eq!(ready_each.programs.len(), 2);
    assert_eq!(ready_each.tool(0, &strings), "T2 1/8 end mill");
    assert_eq!(ready_each.tool(1, &strings), "T1 1/4 end mill");
    let names = ready_each.names("plaque");
    let result = ready_each.result(&names, &folder(), &strings);
    for (k, row) in result.files.rows.iter().enumerate() {
        assert!(ready_each.runs(k, &strings).is_empty(), "program {k}");
        assert!(row.runs.is_empty(), "{}: no run lines", row.name);
        assert_eq!(row.tool, ready_each.tool(k, &strings));
    }
}

/// Capability 77a (#625): the CLI's report text is no longer shown as one
/// block; every line of it is in exactly one of the result's three parts,
/// Status, Files and Run instructions, on the plaque, the sign, the inlay
/// fixture (by board) and the plaque as one program with `M6` (the
/// one-program report).
#[test]
fn result_holds_every_fact_of_the_cli_report() {
    let strings = Strings::english();
    for (name, split) in [
        ("plaque", ProgramSplit::ProjectDefault),
        ("plaque-svg", ProgramSplit::ProjectDefault),
        ("sign", ProgramSplit::ProjectDefault),
        ("dc", ProgramSplit::ProjectDefault),
        ("plaque", ProgramSplit::OneProgram),
    ] {
        let harness = generated(&read(&fixture(&format!("{name}.dcv"))));
        let options = Options { split, ..options() };
        let ready = ready(&harness, &options);
        assert!(ready.blocked().is_none(), "{name}: nothing blocks");
        let names = ready.names(name);
        let report = ready.report(&names, None);
        let result = ready.result(&names, &folder(), &strings);
        let parts = result.parts();
        assert_eq!(
            parts.iter().map(|(part, _)| *part).collect::<Vec<_>>(),
            ["Status", "Files", "Run instructions"]
        );
        for line in &report {
            let line = line.trim();
            let holding: Vec<&str> = parts
                .iter()
                .filter(|(_, texts)| texts.iter().any(|t| t == line))
                .map(|(part, _)| *part)
                .collect();
            assert_eq!(
                holding.len(),
                1,
                "{name} ({split:?}): `{line}` is in {holding:?}"
            );
        }
    }
}

/// The Export step offers the program split only where it changes what
/// is written: with enabled operations that cut with two tools or more.
/// The plaque cuts with two; with every operation but its first disabled
/// it cuts with one, and a project with no operation with none.
#[test]
fn the_program_split_applies_with_several_tools() {
    let mut harness = generated(&plaque_bytes());
    assert!(export::several_tools(harness.app.project()), "the plaque");

    let ops = harness.app.project().operations.clone();
    for op in ops.iter().skip(1) {
        harness
            .run(Command::SetOperationEnabled {
                id: op.id().clone(),
                enabled: false,
            })
            .unwrap();
    }
    assert!(
        !export::several_tools(harness.app.project()),
        "one enabled operation, one tool"
    );
    let empty = dc_app::App::new_project().unwrap();
    assert!(!export::several_tools(&empty));
}

/// The findings the Export step lists when export is blocked are the
/// Warnings drawer's error rows, in its order: a tool an operation cuts
/// with, without its feed, is one row that names the tool's field, and a
/// project with warnings alone has none.
#[test]
fn blocking_rows_are_the_drawers_errors() {
    let mut harness = generated(&plaque_bytes());
    assert!(dc_app::warnings::blocking(&harness.app).is_empty());

    let used = harness.app.project().operations[0].tool().clone();
    let mut tool = harness
        .app
        .project()
        .tools
        .iter()
        .find(|t| t.id == used)
        .unwrap()
        .clone();
    tool.feed_mm_min = None;
    harness.run(Command::UpdateTool(tool)).unwrap();
    let rows = dc_app::warnings::blocking(&harness.app);
    let errors: Vec<dc_app::warnings::Row> = dc_app::warnings::panel(&harness.app)
        .into_iter()
        .flat_map(|group| group.rows)
        .filter(|row| row.level == dc_app::warnings::Level::Error)
        .collect();
    assert_eq!(rows, errors);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        rows[0].field.as_deref(),
        Some(format!("tools[{used}].feed_mm_min").as_str())
    );
}
