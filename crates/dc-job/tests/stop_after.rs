// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Stop after an operation (`docs/specs/phase-7/stop-after.md`,
//! capabilities 238–243, acceptance 264–268 and 270, S38; slice 67), on
//! written programs. The maintainer's job, generated: four corner
//! circles bored, a rectangle profiled with tabs, one-sided and
//! two-sided with twin Profiles *To the middle*, on six post-processors
//! and both tool-change modes. The Bore is marked Stop after: it is
//! alone in the first program, the next starts afresh and carries the
//! note, no program holds moves of both, and the programs are those of
//! the project cut short at the stop and of the rest.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_geometry::{Point, Polyline, Transform, Vertex};
use dc_job::twins::copy_to_other_side;
use dc_job::{EmitOp, EstimateConfig, ExportError, Program, ProgramSplit, ProgramSummary};
use dc_project::test_support::{sample_bore, sample_pocket, sample_project, tool_6_35_upcut};
use dc_project::{
    DefinitionId, Depth, Face, FeatureDefinition, FeatureInstance, Flip, InstanceId, ModelTab,
    Operation, OperationId, PostProcessorRef, Project, Side, Sides, Stock, StopAfter, TabId,
    TabShape, Tool, ToolId,
};

use common::DATE;

/// The six bundled post-processors.
const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

/// The note the maintainer would type.
const NOTE: &str = "Pin the stock through the four holes";

/// The stock's thickness, mm.
const T_MM: f64 = 12.0;

fn op(id: &str) -> OperationId {
    OperationId::new(id)
}

/// A shape `id` of one outline, placed at `at`.
fn add_shape(project: &mut Project, id: &str, outline: Polyline, at: (f64, f64)) {
    let definition = DefinitionId::new(format!("d{id}"));
    project.definitions.insert(
        definition.clone(),
        FeatureDefinition {
            id: definition.clone(),
            name: format!("Shape {id}"),
            shape: None,
            profiles: vec![outline],
            model: None,
        },
    );
    project.instances.push(FeatureInstance {
        id: InstanceId::new(id),
        definition,
        transform: Transform::translate(at.0, at.1),
        name: format!("Shape {id}"),
        visible: true,
        locked: false,
        construction: false,
        group: None,
        z_top_mm: None,
        z_bottom_mm: None,
    });
}

/// A 60 × 40 rectangle at the origin, counter-clockwise.
fn rect() -> Polyline {
    Polyline::new(
        vec![
            Vertex::new(0.0, 0.0, 0.0),
            Vertex::new(60.0, 0.0, 0.0),
            Vertex::new(60.0, 40.0, 0.0),
            Vertex::new(0.0, 40.0, 0.0),
        ],
        true,
    )
}

/// The holes' centres: mirror images in pairs across both flip lines.
const HOLES: [(f64, f64); 4] = [(10.0, 10.0), (110.0, 10.0), (10.0, 70.0), (110.0, 70.0)];

/// The maintainer's job on 120 × 80 × 12 mm stock: four 8 mm circles
/// `h1`–`h4` in the corners bored Through (`o1`, Stop after with the
/// note), the rectangle `part` at (30, 20) profiled outside (`o2`) with
/// the 6.35 mm end mill. One-sided, the Profile goes Through with four
/// tabs; two-sided (left to right), it goes *To the middle* with its
/// twin on the bottom (`op1`) and a tab of the shape on each edge.
fn job(two: bool) -> Project {
    let mut project = sample_project();
    project.name = "Pinned".into();
    project.stock = Stock {
        width_mm: 120.0,
        height_mm: 80.0,
        thickness_mm: Some(T_MM),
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
    project.tabs.clear();
    for (k, &(x, y)) in HOLES.iter().enumerate() {
        add_shape(
            &mut project,
            &format!("h{}", k + 1),
            Polyline::circle(Point::new(0.0, 0.0), 4.0),
            (x, y),
        );
    }
    add_shape(&mut project, "part", rect(), (30.0, 20.0));
    let mut bore = sample_bore();
    bore.id = op("o1");
    bore.targets = (1..=4).map(|k| InstanceId::new(format!("h{k}"))).collect();
    bore.depth = Some(Depth::Through);
    bore.stop_after = Some(StopAfter {
        note: NOTE.to_owned(),
    });
    let Some(Operation::Profile(mut profile)) = sample_project().operations.into_iter().next()
    else {
        panic!("the sample starts with a Profile");
    };
    profile.id = op("o2");
    profile.name = "Cut out".into();
    profile.side = Side::Outside;
    profile.targets = vec![InstanceId::new("part")];
    project.operations = vec![Operation::Bore(bore)];
    if two {
        profile.depth = Some(Depth::Middle);
        profile.tabs = None;
        let thickness_mm = dc_project::shape_tab_thickness_mm(&project.stock);
        for (k, (x, y)) in [(30.0, 0.0), (60.0, 20.0), (30.0, 40.0), (0.0, 20.0)]
            .into_iter()
            .enumerate()
        {
            project.model_tabs.push(ModelTab {
                id: TabId::new(format!("tab{}", k + 1)),
                instance: InstanceId::new("part"),
                profile: 0,
                x_mm: x,
                y_mm: y,
                width_mm: 8.0,
                thickness_mm,
                shape: TabShape::Rect,
            });
        }
        project.operations.push(Operation::Profile(profile));
        project = copy_to_other_side(&project, &op("o2"), true).unwrap().0;
    } else {
        profile.depth = Some(Depth::Through);
        project.operations.push(Operation::Profile(profile));
    }
    project
}

/// `project` on `post`.
fn on(project: &Project, post: &str) -> Project {
    let mut project = project.clone();
    project.post_processor = PostProcessorRef::latest(post).expect("bundled");
    project
}

/// The tool-change modes `post` has: one program per tool always, one
/// program for all tools where its tool change has `M6`.
fn splits(post: &str) -> Vec<ProgramSplit> {
    let project = on(&sample_project(), post);
    let has_m6 = project
        .post_processor
        .resolve()
        .unwrap()
        .tool_change
        .has_m6();
    let mut splits = vec![ProgramSplit::ProgramPerTool];
    if has_m6 {
        splits.push(ProgramSplit::OneProgram);
    }
    splits
}

/// What `build` writes for `project` with `split`, with no error, and
/// each program's summary.
fn written(project: &Project, split: ProgramSplit) -> (dc_job::Built, Vec<ProgramSummary>) {
    let built = dc_job::build(project, split, DATE);
    assert!(
        !built.findings.has_errors(),
        "{}: {:?}",
        project.post_processor.id,
        built.findings.errors
    );
    let generated = built.generated.clone().expect("generated");
    let (rows, _) = dc_job::summarize(
        project,
        &generated,
        built.programs.clone(),
        split,
        &EstimateConfig::default(),
    );
    (built, rows)
}

/// Each program's operations, in run order.
fn operations(rows: &[ProgramSummary]) -> Vec<Vec<&str>> {
    rows.iter()
        .map(|row| row.operations.iter().map(OperationId::as_str).collect())
        .collect()
}

/// The stop's header line, as `post` writes a comment.
fn stop_line(project: &Project) -> String {
    let post = project.post_processor.resolve().unwrap();
    format!(
        "{} Stopped after o1 Bore: {NOTE} {}",
        post.program.comment_prefix, post.program.comment_suffix
    )
    .trim_end()
    .to_owned()
}

/// `line` without a leading `N` number.
fn bare(line: &str) -> &str {
    let Some(rest) = line.strip_prefix('N') else {
        return line;
    };
    let digits = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    if digits.len() == rest.len() {
        line
    } else {
        digits.trim_start()
    }
}

/// How many lines of `text` are `line`.
fn count(text: &str, line: &str) -> usize {
    text.lines().filter(|l| bare(l) == line).count()
}

/// The first motion of `program`: its first block with an axis word.
/// It must be a rapid straight up (Z only), and the spindle start (or
/// the router pause) comes before the first feed move.
fn starts_afresh(program: &Program, project: &Project, what: &str) {
    let post = project.post_processor.resolve().unwrap();
    let code = |l: &str| -> String {
        let l = bare(l);
        let end = l.find(['(', ';']).unwrap_or(l.len());
        l[..end].trim().to_owned()
    };
    let has_axis = |c: &str| c.split_whitespace().any(|w| w.starts_with(['X', 'Y', 'Z']));
    let first = program
        .text
        .lines()
        .map(code)
        .find(|c| has_axis(c) && !c.contains("G53"))
        .unwrap_or_else(|| panic!("{what}: no motion"));
    let words: Vec<&str> = first.split_whitespace().collect();
    assert!(
        words.iter().any(|w| *w == "G0" || *w == "G00"),
        "{what}: first motion `{first}` is not a rapid"
    );
    assert!(
        words.iter().any(|w| w.starts_with('Z'))
            && !words.iter().any(|w| w.starts_with(['X', 'Y'])),
        "{what}: first motion `{first}` is not straight up"
    );
    let feed = program
        .text
        .lines()
        .position(|l| {
            let c = code(l);
            c.split_whitespace()
                .any(|w| ["G1", "G01", "G2", "G02", "G3", "G03"].contains(&w))
        })
        .unwrap_or_else(|| panic!("{what}: no feed move"));
    let spindle = post.feed_speed.spindle_on_cw.trim().to_owned();
    let started = program.text.lines().take(feed).any(|l| {
        let c = code(l);
        c.starts_with(&spindle) || c.split_whitespace().any(|w| w == "M0")
    });
    assert!(started, "{what}: no spindle start before the first cut");
}

/// Acceptance 264: with Stop after on the Bore, the Bore is alone in
/// the first program and nothing of the Profile is in it; the program
/// after the stop starts with a retract and a spindle start and carries
/// the note once; no program holds moves of both. One-sided and
/// two-sided, six post-processors, both tool-change modes.
#[test]
fn the_bore_is_alone_before_the_stop() {
    for two in [false, true] {
        for post in POSTS {
            for split in splits(post) {
                let project = on(&job(two), post);
                let what = format!("{post}, {split:?}, two-sided {two}");
                let (built, rows) = written(&project, split);
                let expected: Vec<Vec<&str>> = if two {
                    vec![vec!["o1"], vec!["o2"], vec!["op1"]]
                } else {
                    vec![vec!["o1"], vec!["o2"]]
                };
                assert_eq!(operations(&rows), expected, "{what}");
                let line = stop_line(&project);
                let [before, after] = [&built.programs[0], &built.programs[1]];
                assert!(!before.text.contains("Cut out"), "{what}");
                assert_eq!(count(&before.text, &line), 0, "{what}");
                assert_eq!(count(&after.text, &line), 1, "{what}");
                let others: String = after.text.lines().filter(|l| bare(l) != line).collect();
                assert!(!others.contains("Bore"), "{what}: {}", after.text);
                starts_afresh(after, &project, &what);
                for program in &built.programs[2..] {
                    assert_eq!(count(&program.text, &line), 0, "{what}");
                }
                let stop = after.stop.as_ref().expect("the program after the stop");
                assert_eq!(stop.op, op("o1"), "{what}");
                assert_eq!(stop.note, NOTE, "{what}");
                assert!(stop.tool_kept, "{what}: the same bit cuts on");
                assert!(before.stop.is_none(), "{what}");
            }
        }
    }
}

/// The names keep the numbering: a stop adds a program and a number.
#[test]
fn names_number_on() {
    let names = |project: &Project| {
        let built = dc_job::build(project, ProgramSplit::ProjectDefault, DATE);
        dc_job::program_names(project, "t", &built.programs)
    };
    let one = on(&job(false), "grbl");
    assert_eq!(names(&one), ["t-1-T1.nc", "t-2-T1.nc"]);
    let two = on(&job(true), "grbl");
    assert_eq!(
        names(&two),
        ["t-top-1-T1.nc", "t-top-2-T1.nc", "t-bottom-1-T1.nc"]
    );
    // Without the stop, as before.
    let mut plain = one.clone();
    plain.operations[0] = plain.operations[0].clone().with_stop_after(None);
    assert_eq!(names(&plain), ["t.nc"]);
}

/// `project` with the enabled state of each operation `ids` set.
fn enabled(project: &Project, ids: &[&str], on: bool) -> Project {
    let mut project = project.clone();
    for operation in &mut project.operations {
        if ids.contains(&operation.id().as_str()) {
            *operation = operation.clone().with_enabled(on);
        }
    }
    project
}

/// Acceptance 265: the program before the stop is byte-identical to
/// the export of the project with every operation after the stop
/// disabled, and the program after it to the export with the stop's
/// operation disabled, but for its stop line. One-sided, six
/// post-processors, both modes.
#[test]
fn programs_are_the_project_cut_short_and_the_rest() {
    for post in POSTS {
        for split in splits(post) {
            let project = on(&job(false), post);
            let what = format!("{post}, {split:?}");
            let (built, _) = written(&project, split);
            let (short, _) = written(&enabled(&project, &["o2"], false), split);
            let (rest, _) = written(&enabled(&project, &["o1"], false), split);
            assert_eq!(short.programs.len(), 1, "{what}");
            assert_eq!(rest.programs.len(), 1, "{what}");
            assert_eq!(built.programs[0].text, short.programs[0].text, "{what}");
            let line = stop_line(&project);
            let without: String = built.programs[1]
                .text
                .lines()
                .filter(|l| bare(l) != line)
                .map(|l| format!("{l}\n"))
                .collect();
            // A definition that numbers its lines numbers them on.
            if built.programs[1].text.lines().all(|l| !l.starts_with('N')) {
                assert_eq!(without, rest.programs[0].text, "{what}");
            } else {
                assert_eq!(
                    without.lines().map(bare).collect::<Vec<_>>(),
                    rest.programs[0].text.lines().map(bare).collect::<Vec<_>>(),
                    "{what}"
                );
            }
        }
    }
}

/// Acceptance 265: the feed length and feed time of the programs add
/// up to the no-stop export's, every operation is in exactly one
/// program, and the stop adds one spin-up dwell.
#[test]
fn estimates_add_up() {
    for two in [false, true] {
        for post in ["grbl", "linuxcnc"] {
            let project = on(&job(two), post);
            let mut plain = project.clone();
            plain.operations[0] = plain.operations[0].clone().with_stop_after(None);
            let (_, with) = written(&project, ProgramSplit::ProjectDefault);
            let (_, without) = written(&plain, ProgramSplit::ProjectDefault);
            let sum = |rows: &[ProgramSummary]| {
                rows.iter()
                    .map(|r| r.estimate.expect("estimated"))
                    .fold(dc_job::Estimate::default(), |a, b| a + b)
            };
            let (a, b) = (sum(&with), sum(&without));
            let what = format!("{post}, two-sided {two}");
            assert!((a.feed_mm - b.feed_mm).abs() < 1e-6, "{what}: {a:?} {b:?}");
            assert!((a.feed_s - b.feed_s).abs() < 1e-6, "{what}: {a:?} {b:?}");
            let dwell_s = project
                .post_processor
                .resolve()
                .unwrap()
                .feed_speed
                .spindle_on_dwell
                .duration_s;
            assert!(
                (a.dwell_s - b.dwell_s - dwell_s).abs() < 1e-6,
                "{what}: {a:?} {b:?}"
            );
            let mut all: Vec<&str> = operations(&with).into_iter().flatten().collect();
            let mut none: Vec<&str> = operations(&without).into_iter().flatten().collect();
            all.sort_unstable();
            none.sort_unstable();
            assert_eq!(all, none, "{what}");
        }
    }
}

/// A second tool, `t2`, a 5 mm end mill.
fn small_bit() -> Tool {
    Tool {
        id: ToolId::new("t2"),
        name: "5 mm upcut".into(),
        diameter_mm: 5.0,
        step_down_mm: Some(1.0),
        ..tool_6_35_upcut()
    }
}

/// Acceptance 266: the Bore with the small bit and its stop, then a
/// Pocket of the part with the big bit, then the Profile with the small
/// one again. One program per tool writes three programs; one program
/// for all tools writes two, the second changing tools inside it, and
/// never a tool change across the stop.
#[test]
fn two_tools_either_side_of_the_stop() {
    let mut project = job(false);
    project.tools.push(small_bit());
    if let Operation::Bore(bore) = &mut project.operations[0] {
        bore.tool = ToolId::new("t2");
    }
    let mut pocket = sample_pocket();
    pocket.id = op("o3");
    pocket.targets = vec![InstanceId::new("part")];
    pocket.depth = Some(Depth::Mm(2.0));
    project.operations.insert(1, Operation::Pocket(pocket));
    if let Operation::Profile(profile) = &mut project.operations[2] {
        profile.tool = ToolId::new("t2");
    }
    for post in POSTS {
        let project = on(&project, post);
        let (_, rows) = written(&project, ProgramSplit::ProgramPerTool);
        assert_eq!(
            operations(&rows),
            vec![vec!["o1"], vec!["o3"], vec!["o2"]],
            "{post}"
        );
        if splits(post).contains(&ProgramSplit::OneProgram) {
            let (built, rows) = written(&project, ProgramSplit::OneProgram);
            assert_eq!(
                operations(&rows),
                vec![vec!["o1"], vec!["o3", "o2"]],
                "{post}"
            );
            let changes = |p: &Program| {
                p.pauses
                    .iter()
                    .filter(|p| p.message.contains("Fit"))
                    .count()
            };
            assert_eq!(changes(&built.programs[0]), 0, "{post}");
            assert_eq!(changes(&built.programs[1]), 1, "{post}");
            let stop = built.programs[1].stop.as_ref().unwrap();
            assert!(
                !stop.tool_kept,
                "{post}: the program starts with another bit"
            );
        }
    }
}

fn codes(project: &Project) -> Vec<String> {
    let built = dc_job::build(project, ProgramSplit::ProjectDefault, DATE);
    built
        .findings
        .warnings
        .iter()
        .filter_map(|w| w.code.clone())
        .collect()
}

/// Acceptance 267: a stop on the last operation of its side, and on a
/// disabled one, writes the programs of no stop, byte for byte, with
/// its hint.
#[test]
fn a_stop_that_ends_nothing() {
    let project = on(&job(false), "grbl");
    let mut plain = project.clone();
    plain.operations[0] = plain.operations[0].clone().with_stop_after(None);
    let texts = |p: &Project| -> Vec<String> {
        dc_job::build(p, ProgramSplit::ProjectDefault, DATE)
            .programs
            .into_iter()
            .map(|p| p.text)
            .collect()
    };
    // On the last.
    let mut last = plain.clone();
    last.operations[1] = last.operations[1]
        .clone()
        .with_stop_after(Some(StopAfter { note: NOTE.into() }));
    assert_eq!(texts(&last), texts(&plain));
    assert!(codes(&last).contains(&"stop_after_last".to_owned()));
    assert!(!codes(&plain).iter().any(|c| c.starts_with("stop_after")));
    // On the last of the top side, in a two-sided project: the turn.
    let two = on(&job(true), "grbl");
    let mut top_last = two.clone();
    top_last.operations[0] = top_last.operations[0].clone().with_stop_after(None);
    let base = texts(&top_last);
    top_last.operations[1] = top_last.operations[1]
        .clone()
        .with_stop_after(Some(StopAfter { note: NOTE.into() }));
    assert_eq!(texts(&top_last), base);
    assert!(codes(&top_last).contains(&"stop_after_last".to_owned()));
    // On a disabled one: ignored.
    let mut disabled = enabled(&project, &["o1"], false);
    let unstopped = {
        let mut p = disabled.clone();
        p.operations[0] = p.operations[0].clone().with_stop_after(None);
        p
    };
    assert_eq!(texts(&disabled), texts(&unstopped));
    assert!(codes(&disabled).contains(&"stop_after_disabled".to_owned()));
    // A note too long is an error by name.
    disabled = project.clone();
    disabled.operations[0] = disabled.operations[0]
        .clone()
        .with_stop_after(Some(StopAfter {
            note: "x".repeat(65),
        }));
    let built = dc_job::build(&disabled, ProgramSplit::ProjectDefault, DATE);
    assert!(built.programs.is_empty());
    assert!(
        built
            .findings
            .errors
            .iter()
            .any(|e| e.message.contains("64 characters")),
        "{:?}",
        built.findings.errors
    );
}

/// Acceptance 267: a stop on an operation that cuts nothing still ends
/// the program: a Pocket of a hole too small for the bit, between the
/// Bore and the Profile.
#[test]
fn a_stop_on_an_operation_that_cuts_nothing() {
    let mut project = job(false);
    project.operations[0] = project.operations[0].clone().with_stop_after(None);
    add_shape(
        &mut project,
        "tiny",
        Polyline::circle(Point::new(0.0, 0.0), 2.0),
        (60.0, 40.0),
    );
    let mut pocket = sample_pocket();
    pocket.id = op("o3");
    pocket.targets = vec![InstanceId::new("tiny")];
    pocket.depth = Some(Depth::Mm(1.0));
    pocket.stop_after = Some(StopAfter::default());
    project.operations.insert(1, Operation::Pocket(pocket));
    let project = on(&project, "grbl");
    let (built, rows) = written(&project, ProgramSplit::ProjectDefault);
    // Beside the Bore, of the same tool, it is written as its comment.
    assert_eq!(operations(&rows), vec![vec!["o1", "o3"], vec!["o2"]]);
    let post = project.post_processor.resolve().unwrap();
    let line = format!(
        "{} Stopped after o3 Pocket {}",
        post.program.comment_prefix, post.program.comment_suffix
    );
    assert_eq!(count(&built.programs[1].text, line.trim_end()), 1);
}

/// Acceptance 267: with the turn, each stop adds one boundary where it
/// is. A stop on the bottom twin, followed by a bottom Pocket, divides
/// the bottom side's programs too.
#[test]
fn stops_on_both_sides_of_the_turn() {
    let mut project = job(true);
    let mut pocket = sample_pocket();
    pocket.id = op("o3");
    pocket.face = Face::Bottom;
    pocket.targets = vec![InstanceId::new("h1")];
    pocket.depth = Some(Depth::Mm(1.0));
    project.operations.push(Operation::Pocket(pocket));
    let bottom = project
        .operations
        .iter()
        .position(|o| o.id() == &op("op1"))
        .unwrap();
    project.operations[bottom] =
        project.operations[bottom]
            .clone()
            .with_stop_after(Some(StopAfter {
                note: "Check the tabs".into(),
            }));
    for post in POSTS {
        let project = on(&project, post);
        let (built, rows) = written(&project, ProgramSplit::ProjectDefault);
        assert_eq!(
            operations(&rows),
            vec![vec!["o1"], vec!["o2"], vec!["op1"], vec!["o3"]],
            "{post}"
        );
        let faces: Vec<Option<Face>> = built.programs.iter().map(|p| p.face).collect();
        assert_eq!(
            faces,
            [
                Some(Face::Top),
                Some(Face::Top),
                Some(Face::Bottom),
                Some(Face::Bottom)
            ],
            "{post}"
        );
        let stops: Vec<Option<&str>> = built
            .programs
            .iter()
            .map(|p| p.stop.as_ref().map(|s| s.note.as_str()))
            .collect();
        assert_eq!(
            stops,
            [None, Some(NOTE), None, Some("Check the tabs")],
            "{post}"
        );
        let names = dc_job::program_names(&project, "t", &built.programs);
        assert_eq!(
            names,
            ["t-top-1-T1", "t-top-2-T1", "t-bottom-1-T1", "t-bottom-2-T1"]
                .map(|n| format!("{n}.{}", built.programs[0].extension)),
            "{post}"
        );
    }
}

/// Acceptance 268, S38 sabotaged: the Bore and the Profile merged into
/// one program, as `emit` writes the runs it is given, are refused by
/// name.
#[test]
fn one_program_across_the_stop_is_refused() {
    for post in POSTS {
        let project = on(&job(false), post);
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        let generated: Vec<EmitOp> = built.generated.unwrap();
        let err = dc_gcode::emit(&project, &generated, DATE).unwrap_err();
        assert!(
            matches!(&err, ExportError::StopRunsOn { op: o, next } if o == &op("o1") && next == &op("o2")),
            "{post}: {err:?}"
        );
        // The rest alone, as the emitter divides it, is written.
        assert!(
            dc_gcode::emit(&project, &generated[1..], DATE).is_ok(),
            "{post}"
        );
    }
}

/// The report, the setup sheet and the summary: the stop's line before
/// the program after it, and its step keeps the bit and work zero.
#[test]
fn the_report_says_the_stop() {
    let project = on(&job(false), "grbl");
    let (built, rows) = written(&project, ProgramSplit::ProjectDefault);
    let stop =
        "Stop after o1 `Bore`: Pin the stock through the four holes. Leave the stock where it is.";
    assert_eq!(
        dc_job::summary::stop_instruction(&built.programs[1]).as_deref(),
        Some(stop)
    );
    assert_eq!(dc_job::summary::stop_instruction(&built.programs[0]), None);
    assert_eq!(
        rows[1].before,
        "keep T1 6.35 mm upcut fitted and keep work zero (X, Y and Z)."
    );
    let outputs = ["t-1-T1.nc".to_owned(), "t-2-T1.nc".to_owned()];
    let generated = built.generated.clone().unwrap();
    let estimates = dc_job::Estimates::new(&project, &built.programs, EstimateConfig::default());
    let text = dc_job::report::export_report(
        &project,
        &dc_job::report::Written {
            programs: &built.programs,
            outputs: &outputs,
            split: ProgramSplit::ProjectDefault,
            generated: &generated,
            preview: None,
            switched: &[],
        },
        &estimates,
    );
    let at = text
        .iter()
        .position(|l| l.contains(stop))
        .expect("the stop's line");
    assert!(text[at + 1].contains("2. t-2-T1.nc"), "{text:#?}");
    assert!(
        text[..at].iter().any(|l| l.contains("1. t-1-T1.nc")),
        "{text:#?}"
    );
}

/// Acceptance 269: the simulation's plan holds the stop after the
/// Bore's last run, with its note, where playing pauses once.
#[test]
fn the_plan_pauses_at_the_stop() {
    for two in [false, true] {
        let project = on(&job(two), "grbl");
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        let generated = built.generated.unwrap();
        let plan =
            dc_job::simulate::plan(&project, &generated, &EstimateConfig::default()).unwrap();
        let stock = &plan.boards[0];
        let bore_runs = stock.runs.iter().filter(|r| r.op == op("o1")).count();
        assert_eq!(
            stock.stops,
            [dc_job::simulate::PlanStop {
                at: bore_runs,
                op: op("o1"),
                note: NOTE.to_owned(),
            }],
            "two-sided {two}"
        );
    }
}
