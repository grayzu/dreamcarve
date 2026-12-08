// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Slice 33 of phase 4 (#625; functional spec, capability 77b; acceptance
//! 102): the setup sheet `dc_job::setup_sheet::render` writes is one
//! self-contained HTML page that states the same facts as the programs
//! the export wrote: their files in run order, each one's tool, the step
//! before it, its extents and its estimate, in the project's display
//! units, byte-identical for the same date. Its labels are the app's
//! string table's `[setup_sheet]` entries, read here from
//! `crates/dc-app/strings/en.toml` where it lives.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_job::setup_sheet::{self, Label, Sheet};
use dc_job::summary::{describe_estimated_time, describe_length, describe_share_times};
use dc_job::{EstimateConfig, ProgramSplit, ProgramSummary};
use dc_project::{Project, Units};

use common::{DATE, load_dcv, repo_root};

/// The version the footer names in these tests, pinned so the committed
/// page does not change with a release.
const VERSION: &str = "0.0.0-test";

/// The committed page `deterministic_with_the_date_pinned` compares with.
const PLAQUE_HTML: &str = "crates/dc-job/tests/fixtures/setup_sheet/plaque.html";

/// The `[setup_sheet]` table of the app's English strings.
fn english() -> toml::Table {
    let path = repo_root().join("crates/dc-app/strings/en.toml");
    let text = std::fs::read_to_string(&path).expect("the string table is readable");
    let table: toml::Table = text.parse().expect("the string table parses");
    table
        .get("setup_sheet")
        .and_then(toml::Value::as_table)
        .cloned()
        .expect("the table has a [setup_sheet] section")
}

/// `label`'s English text, from the string table.
fn text(table: &toml::Table, label: Label) -> String {
    let key = label
        .key()
        .strip_prefix("setup_sheet.")
        .unwrap_or_else(|| panic!("{} is not a setup_sheet key", label.key()));
    table
        .get(key)
        .and_then(toml::Value::as_str)
        .unwrap_or_else(|| panic!("{} is not in the table", label.key()))
        .to_owned()
}

/// What the export of `project` built and listed: its program rows,
/// named under `stem`, and the warnings it found.
struct Exported {
    project: Project,
    programs: Vec<ProgramSummary>,
    names: Vec<String>,
    warnings: Vec<dc_job::Finding>,
}

/// `project` exported as `dreamcarve export` exports it, with the date
/// pinned.
fn export(project: Project, stem: &str) -> Exported {
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(built.findings.errors.is_empty(), "{:?}", built.findings);
    let generated = built.generated.clone().unwrap_or_default();
    let (programs, _) = dc_job::summarize(
        &project,
        &generated,
        built.programs,
        ProgramSplit::ProjectDefault,
        &EstimateConfig::default(),
    );
    let raw: Vec<dc_job::Program> = programs.iter().map(|p| p.program.clone()).collect();
    let names = dc_job::program_names(&project, stem, &raw);
    Exported {
        project,
        programs,
        names,
        warnings: built.findings.warnings,
    }
}

/// The quick-start plaque, exported.
fn plaque() -> Exported {
    export(
        load_dcv(&repo_root().join("tests/fixtures/plaque.dcv")),
        "plaque",
    )
}

/// The sheet of `exported`, dated [`DATE`].
fn render(exported: &Exported) -> String {
    let table = english();
    setup_sheet::render(
        &Sheet {
            project: &exported.project,
            programs: &exported.programs,
            names: &exported.names,
            warnings: &exported.warnings,
            split: ProgramSplit::ProjectDefault,
            estimate: EstimateConfig::default(),
            date: DATE,
            version: VERSION,
        },
        &|label| text(&table, label),
    )
}

/// `text` as the sheet escapes it.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Capability 77b: no script, no external resource, no image.
#[test]
fn render_is_self_contained() {
    for name in ["plaque", "sign", "dc"] {
        let exported = export(
            load_dcv(&repo_root().join(format!("tests/fixtures/{name}.dcv"))),
            name,
        );
        let html = render(&exported).to_ascii_lowercase();
        assert!(html.starts_with("<!doctype html>"), "{name}: a page");
        for banned in ["<script", "http", "<img", "url(", "<link", "@import"] {
            assert!(!html.contains(banned), "{name}: `{banned}` in the sheet");
        }
    }
}

/// Capability 77b and acceptance 102: the programs in run order, each
/// with its file, its tool, the step before it as `export` says it, its
/// extents (tool centre, bit edge, Z range) as the CLI writes the numbers
/// and its estimate, equal what `build` and `summarize` give; then the
/// warnings and the controller notes.
#[test]
fn matches_the_export() {
    let exported = plaque();
    let html = render(&exported);
    let project = &exported.project;
    assert_eq!(exported.names, ["plaque-1-T2.nc", "plaque-2-T1.nc"]);
    let mut last = 0;
    for (summary, name) in exported.programs.iter().zip(&exported.names) {
        let at = html
            .find(&escaped(name))
            .unwrap_or_else(|| panic!("{name} is on the sheet"));
        assert!(at > last, "{name}: the programs in run order");
        last = at;
        let tool = &summary.program.first_tool;
        let block = &html[at..];
        assert!(block.contains(&format!("T{}", tool.number)), "{name}");
        assert!(block.contains(&escaped(&tool.name)), "{name}: its tool");
        let fitted = project.tools.iter().find(|t| t.id == tool.id).unwrap();
        assert!(
            block.contains(&escaped(&describe_length(project, fitted.diameter_mm))),
            "{name}: its tool's diameter"
        );
        assert!(
            block.contains(&escaped(&summary.before)),
            "{name}: the step before, as export says it: {}",
            summary.before
        );
        let time = describe_estimated_time(
            &summary.estimate.expect("the plaque estimates"),
            &EstimateConfig::default(),
        );
        assert!(block.contains(&time), "{name}: its estimate {time}");
        for range in setup_sheet::ranges(project, summary) {
            assert!(block.contains(&escaped(&range)), "{name}: extent {range}");
        }
        for id in &summary.operations {
            let op = project.operations.iter().find(|o| o.id() == id).unwrap();
            assert!(block.contains(&escaped(op.name())), "{name}: {}", op.name());
        }
    }
    // The extents are the CLI's: its numbers, in its order.
    let first = &exported.programs[0];
    let ranges = setup_sheet::ranges(project, first);
    assert_eq!(
        ranges,
        [
            "X 15.000..155.000, Y 15.000..105.000",
            "X 13.412..156.588, Y 13.412..106.588",
            "Z -12.000..15.000",
        ]
    );
    for warning in &exported.warnings {
        assert!(
            html.contains(&escaped(&warning.message)),
            "the warning {}",
            warning.message
        );
    }
    for note in dc_job::report::notes(project, &exported.programs, ProgramSplit::ProjectDefault) {
        assert!(html.contains(&escaped(&note)), "the note {note}");
    }
    assert!(html.contains(DATE), "the export date");
    assert!(html.contains("grblHAL"), "the post-processor");
}

/// Capability 77b (the maintainer's smoke test, 2026-11-20): the sheet of
/// one program for all tools says what the window's Program Details say.
/// It counts the program's tools and tool changes, then gives each tool
/// in the order they run, with that tool's own type and diameter, the
/// operations it cuts and its share of the time, where it used to give
/// the first tool alone; the program's own time, the sum, comes after.
#[test]
fn one_program_lists_every_tool_in_run_order() {
    let mut project = load_dcv(&repo_root().join("tests/fixtures/plaque.dcv"));
    project.post_processor.tool_change_mode = dc_project::ToolChangeMode::M6;
    let exported = export(project, "plaque");
    assert_eq!(exported.names, ["plaque.nc"]);
    let html = render(&exported);
    let project = &exported.project;
    let [program] = exported.programs.as_slice() else {
        panic!("one program");
    };
    assert_eq!(program.runs.len(), 2, "the plaque cuts with two tools");
    let row = |label: &str, value: &str| format!("<tr><th>{label}</th><td>{value}</td></tr>");
    assert!(html.contains(&row("Tools", "2")), "{html}");
    assert!(html.contains(&row("Tool changes", "1")), "{html}");
    let settings = EstimateConfig::default();
    let starts: Vec<usize> = program
        .runs
        .iter()
        .map(|run| {
            // The plaque numbers its tools in cut order (a new project's
            // default), so each name has its own number beside it.
            assert!(run.numbered.is_some(), "{}", run.name);
            let name = dc_job::summary::numbered_name(&run.name, run.numbered);
            let tool = row("Tool", &escaped(&format!("T{} {name}", run.number)));
            html.find(&tool)
                .unwrap_or_else(|| panic!("{tool} is on the sheet:\n{html}"))
        })
        .collect();
    assert!(starts[0] < starts[1], "the tools in the order they run");
    let total = program.estimate.expect("the program estimates");
    let shares: Vec<dc_job::Estimate> = program
        .runs
        .iter()
        .map(|run| run.estimate.expect("each run estimates"))
        .collect();
    let times = describe_share_times(&shares, &total, &settings);
    for (k, run) in program.runs.iter().enumerate() {
        let end = starts.get(k + 1).copied().unwrap_or(html.len());
        let block = &html[starts[k]..end];
        let fitted = project.tools.iter().find(|t| t.id == run.tool).unwrap();
        assert!(
            block.contains(&row(
                "Diameter",
                &escaped(&describe_length(project, fitted.diameter_mm))
            )),
            "{}: its own diameter",
            run.name
        );
        let operations: Vec<&str> = run
            .operations
            .iter()
            .map(|id| {
                let op = project.operations.iter().find(|o| o.id() == id).unwrap();
                op.name()
            })
            .collect();
        assert!(
            block.contains(&row("Operations", &escaped(&operations.join(", ")))),
            "{}: what it cuts: {operations:?}",
            run.name
        );
        let time = &times[k];
        assert!(
            block.contains(&row("Time with this tool", time)),
            "{}: its share of the time, {time}",
            run.name
        );
    }
    // The tools' times add up to the program's, as both are written:
    // rounded each on its own the first reads 46 s, a second too many.
    assert_eq!(times, ["45 s", "2 min 54 s"]);
    let total = describe_estimated_time(&total, &settings);
    assert_eq!(total, "3 min 39 s");
    let at = html
        .find(&row("Estimated time", &total))
        .unwrap_or_else(|| panic!("the program's own time, {total}:\n{html}"));
    assert!(at > starts[1], "after its tools");
}

/// Capability 77b: with the date pinned, two renders are byte-identical
/// and equal the committed page.
#[test]
fn deterministic_with_the_date_pinned() {
    let exported = plaque();
    let first = render(&exported);
    assert!(first == render(&exported), "two renders differ");
    let committed = repo_root().join(PLAQUE_HTML);
    let expected = std::fs::read_to_string(&committed)
        .unwrap_or_else(|e| panic!("{}: {e}", committed.display()));
    assert!(
        first == expected,
        "the sheet differs from {PLAQUE_HTML}; the new page:\n{first}"
    );
}

/// Capability 77b: an inch project's sheet states its lengths in inches,
/// the stock's and the tools' as the CLI states lengths and the extents
/// as the programs write them.
#[test]
fn uses_display_units() {
    let mut project = load_dcv(&repo_root().join("tests/fixtures/plaque.dcv"));
    project.display_units = Units::Inch;
    let exported = export(project, "plaque");
    let html = render(&exported);
    let project = &exported.project;
    let width = describe_length(project, project.stock.width_mm);
    assert!(width.ends_with(" in"), "{width}");
    assert!(html.contains(&width), "the stock width in inches: {width}");
    for summary in &exported.programs {
        assert_eq!(summary.program.extents.units, Units::Inch);
        for range in setup_sheet::ranges(project, summary) {
            assert!(html.contains(&escaped(&range)), "extent {range}");
        }
    }
    assert!(!html.contains(" mm"), "no length in millimetres:\n{html}");
}

/// Two-sided machining (functional 168; slice 26's unverified setup
/// sheet): a two-sided project's sheet lists the top side's programs
/// under the top side's heading, then the turn's instruction once, then
/// the bottom side's heading and programs, as `export` prints them; each
/// program is numbered from 1 within its side.
#[test]
fn a_two_sided_sheet_has_the_turn_between_the_sides() {
    let project = dc_project::test_support::two_sided_project();
    let turn = dc_job::summary::turn_instruction(&project).expect("two sides");
    let exported = export(project, "two-sides");
    let html = render(&exported);
    let faces: Vec<_> = exported
        .programs
        .iter()
        .map(|summary| summary.program.face.expect("a side"))
        .collect();
    assert!(faces.contains(&dc_project::Face::Top), "{faces:?}");
    assert!(faces.contains(&dc_project::Face::Bottom), "{faces:?}");

    assert_eq!(html.matches(&escaped(&turn)).count(), 1, "{html}");
    let at = |needle: &str| {
        html.find(needle)
            .unwrap_or_else(|| panic!("the sheet has no `{needle}`:\n{html}"))
    };
    let top = at("<h2>Top side, the stock as set up");
    let turned = at(&escaped(&turn));
    let bottom = at("<h2>Bottom side, the stock turned over left to right");
    assert!(top < turned && turned < bottom, "{html}");
    for (name, summary) in exported.names.iter().zip(&exported.programs) {
        let program = html.find(&escaped(name)).expect("each program is listed");
        match summary.program.face.expect("a side") {
            dc_project::Face::Top => assert!(program > top && program < turned, "{name}"),
            dc_project::Face::Bottom => assert!(program > bottom, "{name}"),
        }
    }
    // Numbered from 1 again on the bottom side.
    let first_bottom = exported
        .names
        .iter()
        .zip(&exported.programs)
        .find(|(_, summary)| summary.program.face == Some(dc_project::Face::Bottom))
        .map(|(name, _)| name)
        .expect("a bottom program");
    let first = text(&english(), Label::Program)
        .replace("{number}", "1")
        .replace("{file}", first_bottom);
    assert!(
        html[bottom..].contains(&escaped(&first)),
        "the bottom side's first program is numbered 1:\n{html}"
    );
}
