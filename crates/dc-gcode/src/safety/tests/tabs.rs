// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! No cut goes into a tab (`docs/specs/phase-7/twins-and-through.md`,
//! capability 276, S39, acceptance 277–279; slice 70). The emitter
//! holds every cutting move of every operation of a program to the
//! bodies of its side's tabs, made from the project as the stock the
//! Profiles that cross each tab leave by the span rule. Most tests here
//! are sabotage: the emitter is handed a toolpath that does not leave
//! the tab, one the generator never writes.
//!
//! The fixture is the sample project: its 50 × 30 mm rectangle (X 10 to
//! 60, Y 10 to 40) on 6 mm stock, profiled outside through the stock
//! with the 6.35 mm end mill, and one placed 6 mm tab, 2 mm tall, in
//! the middle of its bottom edge (X 35, Y 10). The bit's path there is
//! Y 6.825, its trench Y 3.65 to 10.

use super::*;
use crate::emit::{EmitOp, ProgramSplit, emit_programs};
use crate::material::TabBodies;
use dc_cam::{generate_pocket, generate_profile};
use dc_geometry::{Polyline, Transform, Vertex};
use dc_project::test_support::{profile_mut, sample_pocket, sample_tab};
use dc_project::{
    DefinitionId, Depth, FeatureDefinition, FeatureInstance, InstanceId, OperationId,
    PostProcessorRef, Side, StartAt, TabShape,
};

const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

/// The sample with no tab request and the one placed tab `tab1`, of
/// `shape`, its cut starting at the rectangle's top right corner, far
/// from the tab, on `post`.
fn tabbed(shape: TabShape, post: &str) -> Project {
    let mut project = sample_project();
    project.post_processor = PostProcessorRef::latest(post).expect("bundled");
    let profile = profile_mut(&mut project);
    profile.tabs = None;
    profile.start = StartAt::Near {
        x_mm: 60.0,
        y_mm: 40.0,
    };
    project.tabs = vec![dc_project::PlacedTab {
        shape,
        ..sample_tab("tab1", 25.0, 0.0)
    }];
    project
}

/// The Profile's toolpath as generated in `from`, and its entry.
fn profile_run(from: &Project) -> EmitOp {
    let op = from.operations[0].clone();
    let Operation::Profile(profile) = &op else {
        panic!("the sample's operation is a Profile");
    };
    let (toolpath, _) = generate_profile(from, profile).unwrap();
    (op, from.tools[0].clone(), toolpath).into()
}

/// Whether `result` is S39's refusal of operation `op` at tab `tab`,
/// whose message names both.
fn refused_at(result: &Result<(), ExportError>, op: &str, tab: &str) -> bool {
    match result {
        Err(e @ ExportError::CutIntoTab { op: at, tab: t, .. }) => {
            let message = e.to_string();
            at.as_str() == op
                && t.as_str() == tab
                && message.contains(&format!("operation `{op}`"))
                && message.contains(&format!("tab `{tab}`"))
        }
        _ => false,
    }
}

/// Acceptance 277: a Profile whose toolpath runs along its bit's path
/// at full depth, through its tab, rising nowhere (generated as if the
/// tab were not there), is refused by name on all six post-processors,
/// a rect tab and a smooth one; the same Profile generated with the
/// tab, which rises over it, is written. S9's own tab rule holds a
/// Profile's straight plunges only, so the run through passes it.
#[test]
fn s39_refuses_a_profile_that_runs_through_its_tab() {
    for post in POSTS {
        for shape in [TabShape::Rect, TabShape::Smooth] {
            let project = tabbed(shape, post);
            let mut blind = project.clone();
            blind.tabs.clear();
            let through = emit(&project, &[profile_run(&blind)], "2026-12-12").map(|_| ());
            assert!(
                refused_at(&through, "o1", "tab1"),
                "{post}, {shape:?}: {through:?}"
            );
            let kept = emit(&project, &[profile_run(&project)], "2026-12-12").map(|_| ());
            assert!(kept.is_ok(), "{post}, {shape:?}: {kept:?}");
        }
    }
}

/// The sample's Profile with tool `t1` and its tab, then a Pocket `o2`
/// with a second, equal tool `t2` of a 20 × 9.5 mm rectangle (X 25 to
/// 45, Y 0 to 9.5) just below the part, `depth_mm` deep: the Pocket
/// clears across the tab's trench.
fn pocket_beside(post: &str, depth_mm: f64) -> (Project, Vec<EmitOp>) {
    let mut project = tabbed(TabShape::Rect, post);
    let mut t2 = project.tools[0].clone();
    t2.id = dc_project::ToolId::new("t2");
    t2.name = "second 6.35 mm end mill".into();
    project.tools.push(t2.clone());
    project.definitions.insert(
        DefinitionId::new("d2"),
        FeatureDefinition {
            id: DefinitionId::new("d2"),
            name: "Strip".into(),
            shape: None,
            profiles: vec![Polyline::rect(Point::new(0.0, 0.0), 20.0, 9.5)],
            model: None,
        },
    );
    project.instances.push(FeatureInstance {
        id: InstanceId::new("i2"),
        definition: DefinitionId::new("d2"),
        transform: Transform::translate(25.0, 0.0),
        name: "Strip 1".into(),
        visible: true,
        locked: false,
        construction: false,
        group: None,
        z_top_mm: None,
        z_bottom_mm: None,
    });
    let mut pocket = sample_pocket();
    pocket.id = OperationId::new("o2");
    pocket.targets = vec![InstanceId::new("i2")];
    pocket.tool = t2.id.clone();
    pocket.depth = Some(Depth::Mm(depth_mm));
    project.operations.push(Operation::Pocket(pocket.clone()));
    let (toolpath, _) = generate_pocket(&project, &pocket).unwrap();
    let runs = vec![
        profile_run(&project),
        (Operation::Pocket(pocket), t2, toolpath).into(),
    ];
    (project, runs)
}

/// Acceptance 277: a Pocket whose path crosses the Profile's tab below
/// its top is refused by name, though the Profile is in another program
/// (one program per tool); 1 mm deep, above the tab's top (4 mm up),
/// it is written. On all six post-processors.
#[test]
fn s39_refuses_a_pocket_across_another_programs_tab() {
    for post in POSTS {
        let (project, runs) = pocket_beside(post, 5.0);
        let deep =
            emit_programs(&project, &runs, ProgramSplit::ProgramPerTool, "2026-12-12").map(|_| ());
        assert!(refused_at(&deep, "o2", "tab1"), "{post}: {deep:?}");
        let (project, runs) = pocket_beside(post, 1.0);
        let shallow = emit_programs(&project, &runs, ProgramSplit::ProgramPerTool, "2026-12-12");
        assert!(shallow.is_ok(), "{post}: {shallow:?}");
    }
}

/// S39 alone on hand-written `text`, a program of the sample's Profile
/// (the only cut that crosses the tab) in `project`, every line its.
fn s39_text(text: &str, project: &Project, crossing: bool) -> Result<(), ExportError> {
    let post = project.post_processor.resolve().unwrap();
    let transform = MachineTransform::new(project, &post).unwrap();
    let blocks = parse_program_with(text, &CycleModel::of(&post)).unwrap();
    let op = project.operations[0].clone();
    let tool = project.tools[0].clone();
    let toolpath = Toolpath::default();
    let entry: EmitOp = (op.clone(), tool.clone(), toolpath.clone()).into();
    let spans = [OpSpan {
        op: &op,
        tool: &tool,
        toolpath: &toolpath,
        material: &NO_MATERIAL,
        tabs: &[],
        lines: 1..text.lines().count() + 1,
    }];
    let tolerances = Tolerances {
        flatten_mm: project.flatten_tolerance_mm,
        arc_fit_mm: project.arc_fit_tolerance_mm,
    };
    let cutting: Vec<&EmitOp> = if crossing { vec![&entry] } else { Vec::new() };
    TabBodies::of(project, &cutting)?.check(&blocks, &post, &transform, tolerances, &spans)
}

/// A straight cut from X `x0` to `x1` at Y `y`, its tip at `z` above the
/// stock bottom (the program's Z is from the stock top, 6 mm up).
fn across(x0: f64, x1: f64, y: f64, z: f64) -> String {
    let z = z - 6.0;
    format!("G21 G90\nG54\nG0 Z5\nX{x0} Y{y}\nG1 Z{z} F300\nX{x1} F1000\nG0 Z5\n")
}

/// A straight plunge at (`x`, `y`) to `z` above the stock bottom.
fn plunge(x: f64, y: f64, z: f64) -> String {
    let z = z - 6.0;
    format!("G21 G90\nG54\nG0 Z5\nX{x} Y{y}\nG1 Z{z} F300\nG0 Z5\n")
}

/// Acceptance 279, measured. A cut along X past the tab whose cutter
/// reaches 0.5 mm over the trench's far edge (Y 3.65), at the floor, is
/// refused at the cut (line 6); one whose cutter stops 0.1 mm short of
/// it passes, and so does a cut at 3 mm, above the tab's top. With no
/// Profile crossing the tab (the Profile cuts nothing) there is no
/// body, and the cut that reached in passes.
#[test]
fn s39_holds_a_cut_to_the_tabs_body() {
    let project = tabbed(TabShape::Rect, "grbl");
    let into = s39_text(&across(30.0, 40.0, 0.975, 0.0), &project, true);
    assert!(
        matches!(&into, Err(ExportError::CutIntoTab { line: 6, tab, .. }) if tab.as_str() == "tab1"),
        "{into:?}"
    );
    s39_text(&across(30.0, 40.0, 0.375, 0.0), &project, true).unwrap();
    s39_text(&across(30.0, 40.0, 0.975, 3.0), &project, true).unwrap();
    s39_text(&across(30.0, 40.0, 0.975, 0.0), &project, false).unwrap();
}

/// Acceptance 279: the tool is whole from its tip up. The Profile cut 5
/// mm deep (its floor 1 mm up, the tab standing from there to 2 mm):
/// the cut that reaches into the trench is refused at 1.5 mm up, and at
/// 0.5 mm, below the floor, where its tool passes up through the tab;
/// at 2.5 mm, above the tab's top, it passes.
#[test]
fn s39_holds_the_tool_whole_from_its_tip_up() {
    let mut project = tabbed(TabShape::Rect, "grbl");
    profile_mut(&mut project).depth = Some(Depth::Mm(5.0));
    for z in [1.5, 0.5] {
        let into = s39_text(&across(30.0, 40.0, 0.975, z), &project, true);
        assert!(
            matches!(&into, Err(ExportError::CutIntoTab { .. })),
            "{z}: {into:?}"
        );
    }
    s39_text(&across(30.0, 40.0, 0.975, 2.5), &project, true).unwrap();
}

/// Acceptance 279: a smooth tab's slope. The tab holds the top over the
/// tool's radius either side of its middle, then slopes to the floor
/// over half its width, 3 mm: 4 mm along the bit's path from its middle
/// it stands 1.45 mm. A plunge there to 1.5 mm passes; to 0.95 mm, 0.5
/// mm under the slope, it is refused. A rect tab stands its whole top
/// there, and the plunge to 1.5 mm is refused.
#[test]
fn s39_follows_a_smooth_tabs_slope() {
    let smooth = tabbed(TabShape::Smooth, "grbl");
    s39_text(&plunge(39.0, 6.825, 1.5), &smooth, true).unwrap();
    let under = s39_text(&plunge(39.0, 6.825, 0.95), &smooth, true);
    assert!(
        matches!(&under, Err(ExportError::CutIntoTab { line: 5, .. })),
        "{under:?}"
    );
    let rect = tabbed(TabShape::Rect, "grbl");
    let into = s39_text(&plunge(39.0, 6.825, 1.5), &rect, true);
    assert!(
        matches!(&into, Err(ExportError::CutIntoTab { line: 5, .. })),
        "{into:?}"
    );
}

/// Acceptance 278: generated Profiles that keep their tabs are written:
/// Inside, Outside and On line round the sample with its four tab
/// request, rect and smooth, plunging and ramping; and Left and Right
/// of an open path with a placed tab; on all six post-processors.
#[test]
fn generated_profiles_keep_their_tabs_under_s39() {
    let ramp = dc_project::Entry::Ramp { angle_deg: 10.0 };
    for post in POSTS {
        for side in [Side::Outside, Side::Inside, Side::OnLine] {
            for shape in [TabShape::Rect, TabShape::Smooth] {
                for entry in [dc_project::Entry::Plunge, ramp.clone()] {
                    let mut project = sample_project();
                    project.post_processor = PostProcessorRef::latest(post).expect("bundled");
                    let profile = profile_mut(&mut project);
                    profile.side = side;
                    profile.entry = entry.clone();
                    if let Some(tabs) = profile.tabs.as_mut() {
                        tabs.shape = shape;
                    }
                    let written = emit(&project, &[profile_run(&project)], "2026-12-12");
                    assert!(
                        written.is_ok(),
                        "{post}, {side:?}, {shape:?}, {entry:?}: {written:?}"
                    );
                }
            }
        }
        for side in [Side::Left, Side::Right] {
            let mut project = sample_project();
            project.post_processor = PostProcessorRef::latest(post).expect("bundled");
            if let Some(definition) = project.definitions.values_mut().next() {
                definition.profiles = vec![Polyline::new(
                    vec![Vertex::line(0.0, 0.0), Vertex::line(50.0, 0.0)],
                    false,
                )];
            }
            let profile = profile_mut(&mut project);
            profile.side = side;
            profile.tabs = None;
            project.tabs = vec![sample_tab("tab1", 25.0, 0.0)];
            let written = emit(&project, &[profile_run(&project)], "2026-12-12");
            assert!(written.is_ok(), "{post}, {side:?}: {written:?}");
        }
    }
}

/// Acceptance 277: an Inlay's cut-out on the male board leaves the tabs
/// its request places, as the On line Profile it is. A cut-out run made
/// with no tab request, which runs along its path through the board and
/// rises nowhere, handed to the emitter as the cut-out of the Inlay that
/// asks for four tabs, is refused naming the Inlay and one of them, on
/// all six post-processors; the run generated with the request is
/// written. S9 holds the cut-out's straight plunges only, so the run
/// through passes it.
#[test]
fn s39_refuses_an_inlay_cut_out_through_its_tabs() {
    use super::inlay::{cut_out, four_tabs, inlay, two_shapes};
    use dc_project::{Board, InlayOp};
    let op = InlayOp {
        cut_out: Some(cut_out(Some(four_tabs()))),
        ..inlay(Board::Male, "t2", 1.0, 6.0)
    };
    let blind = InlayOp {
        cut_out: Some(cut_out(None)),
        ..op.clone()
    };
    for post in POSTS {
        let mut project = two_shapes();
        project.post_processor = PostProcessorRef::latest(post).expect("bundled");
        project.operations = vec![Operation::Inlay(op.clone())];
        // The male board's runs as `from` generates them, each the run of
        // the Inlay that asks for the tabs.
        let runs = |from: &InlayOp| -> Vec<EmitOp> {
            let mut made = project.clone();
            made.operations = vec![Operation::Inlay(from.clone())];
            let (runs, _) = dc_cam::generate_inlay_board(&made, from, Board::Male).unwrap();
            runs.into_iter()
                .map(|run| EmitOp {
                    op: Operation::Inlay(op.clone()),
                    tool: project
                        .tools
                        .iter()
                        .find(|t| t.id == run.tool)
                        .cloned()
                        .expect("the run's tool"),
                    toolpath: run.toolpath,
                    holes: None,
                    label: run.label,
                    board: run.board,
                    face: dc_project::Face::Top,
                })
                .collect()
        };
        let through = emit_programs(
            &project,
            &runs(&blind),
            ProgramSplit::ProgramPerTool,
            "2026-12-12",
        )
        .map(|_| ());
        let named = match &through {
            Err(e @ ExportError::CutIntoTab { op: at, tab, .. }) => {
                *at == op.id
                    && e.to_string().contains(&format!("operation `{}`", op.id))
                    && e.to_string().contains(&format!("tab `{tab}`"))
            }
            _ => false,
        };
        assert!(named, "{post}: {through:?}");
        let kept = emit_programs(
            &project,
            &runs(&op),
            ProgramSplit::ProgramPerTool,
            "2026-12-12",
        );
        assert!(kept.is_ok(), "{post}: {kept:?}");
    }
}
