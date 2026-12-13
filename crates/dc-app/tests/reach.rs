// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What a Surface Rough could not reach, in the app without a window
//! (`docs/specs/phase-7/rest-rough.md`, capabilities 244 to 247,
//! acceptance 273 and 274): worked out only when the window asks,
//! stopped when it no longer does, kept until the rough changes; the
//! bits *Add rest rough* offers with a share, and a library bit added
//! with its rest rough in one step.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_app::command::Command;
use dc_app::reach::{self, Answer, Answered, Ask, Shown};
use dc_app::test_support::Harness;
use dc_library::{LIBRARY_VERSION, Library, LibraryTool, LibraryToolId};
use dc_project::test_support::{relief_project, tool_6_35_upcut};
use dc_project::{Boundary, Operation, OperationId, SurfaceRoughOp, Tool, ToolId, ToolKind};

fn op(id: &str) -> OperationId {
    OperationId::new(id)
}

/// The relief with its rough `o2` (the 6.35 mm end mill `t1`), and the
/// 3.175 mm end mill `t5` beside its 3.175 mm ball nose `t2`.
fn relief() -> Harness {
    let mut project = relief_project();
    project.tools.push(Tool {
        id: ToolId::new("t5"),
        name: "1/8 end mill".into(),
        diameter_mm: 3.175,
        ..tool_6_35_upcut()
    });
    Harness::from_project(project)
}

/// The rough `o2` of `h`.
fn rough(h: &Harness) -> SurfaceRoughOp {
    h.app
        .project()
        .operations
        .iter()
        .find_map(|o| match o {
            Operation::SurfaceRough(r) if r.id.as_str() == "o2" => Some(r.clone()),
            _ => None,
        })
        .unwrap()
}

/// Acceptance 274: generating every operation works out nothing of what
/// a rough could not reach; with nothing asked, there is no job.
#[test]
fn generating_works_out_nothing_of_it() {
    let mut h = relief();
    h.generate();
    assert!(!h.app.generation().busy());
    assert_eq!(h.app.reach_kept(), 0);
    assert!(h.app.reach_jobs(usize::MAX).is_empty());
    assert!(!h.app.reach_busy());
    assert_eq!(h.reach(), 0);
}

/// Capabilities 244 and 246: asked for, the read-out is being worked
/// out until its job's answer is in; asked again with nothing changed,
/// it is shown at once with no job; once the rough's Leave across
/// changes it is worked out again.
#[test]
fn the_read_out_is_worked_out_when_asked_and_kept_until_the_rough_changes() {
    let mut h = relief();
    h.app.want_reach(&[Ask::Unreached(op("o2"))]);
    assert_eq!(h.app.reach_unreached(&op("o2")), Shown::Working);
    assert!(h.app.reach_busy());
    assert_eq!(h.reach(), 1);
    let Shown::Ready(first) = h.app.reach_unreached(&op("o2")) else {
        panic!("{:?}", h.app.reach_unreached(&op("o2")));
    };
    let line = reach::unreached_line(
        h.app.strings(),
        h.app.project().display_units,
        &rough(&h).boundary,
        &Shown::Ready(first.clone()),
    )
    .unwrap();
    assert!(
        line.starts_with("Left unreached: ") || line == "Nothing left unreached",
        "{line}"
    );
    // Asked again: kept.
    h.app.want_reach(&[Ask::Unreached(op("o2"))]);
    assert!(h.app.reach_jobs(usize::MAX).is_empty());
    assert!(!h.app.reach_busy());
    // The rough changes: worked out again.
    let changed = SurfaceRoughOp {
        leave_radial_mm: 0.2,
        ..rough(&h)
    };
    h.run(Command::UpdateOperation(Operation::SurfaceRough(changed)))
        .unwrap();
    assert_eq!(h.app.reach_unreached(&op("o2")), Shown::Working);
    h.app.want_reach(&[Ask::Unreached(op("o2"))]);
    assert_eq!(h.reach(), 1);
    assert!(matches!(h.app.reach_unreached(&op("o2")), Shown::Ready(_)));
}

/// Capability 246 and acceptance 274: a job no longer asked for is no
/// longer wanted, so the worker stops it; its answer, stopped, is not
/// kept, and asked again it is handed out again.
#[test]
fn a_read_out_no_longer_asked_for_is_stopped_and_not_kept() {
    let mut h = relief();
    h.app.want_reach(&[Ask::Unreached(op("o2"))]);
    let jobs = h.app.reach_jobs(usize::MAX);
    assert_eq!(jobs.len(), 1);
    let key = jobs[0].key;
    assert!(h.app.reach_wants(key));
    h.app.want_reach(&[]);
    assert!(!h.app.reach_wants(key), "closed: the worker stops it");
    let project = h.app.project().clone();
    let mut asked = 0;
    let answered = reach::execute(&project, &jobs[0], &mut || {
        asked += 1;
        true
    });
    assert_eq!(asked, 1, "it stops at the first step");
    assert_eq!(
        answered,
        Answered {
            key,
            answer: Answer::Stopped
        }
    );
    h.app.accept_reach(answered);
    assert_eq!(h.app.reach_kept(), 0);
    h.app.want_reach(&[Ask::Unreached(op("o2"))]);
    assert_eq!(h.app.reach_jobs(usize::MAX).len(), 1);
}

/// Capability 245: a candidate's share waits for the read-out, then is
/// the whole percent `dc_job` works out for the rest rough *Add rest
/// rough* would make, and its label says so.
#[test]
fn a_share_follows_the_read_out_and_is_the_rest_roughs() {
    let mut h = relief();
    let candidates = reach::candidates(h.app.project(), None, &op("o2"));
    let small = candidates
        .iter()
        .find(|c| c.tool.id.as_str() == "t5")
        .expect("the 1/8 end mill is offered")
        .clone();
    let ask = reach::candidate_ask(h.app.project(), &op("o2"), &small).unwrap();
    h.app.want_reach(std::slice::from_ref(&ask));
    let Ask::Share { rest, tool } = &ask else {
        panic!("{ask:?}");
    };
    assert_eq!(h.app.reach_share(rest, tool), Shown::Working);
    // The read-out first, then the share.
    let first = h.app.reach_jobs(usize::MAX);
    assert_eq!(first.len(), 1);
    assert!(matches!(first[0].work, reach::Work::Unreached(_)));
    let project = h.app.project().clone();
    let answered = reach::execute(&project, &first[0], &mut || false);
    h.app.accept_reach(answered);
    h.reach();
    let base = dc_job::reach::surface_unreached(&project, &rough(&h), &mut || false)
        .unwrap()
        .unwrap();
    let expected = if base.regions.is_empty() {
        0
    } else {
        dc_job::reach::whole_percent(
            dc_job::reach::rest_reach_share(&project, rest, tool, &base, &mut || false)
                .unwrap()
                .unwrap(),
        )
    };
    assert_eq!(h.app.reach_share(rest, tool), Shown::Ready(expected));
    let label = reach::share_label(
        h.app.strings(),
        &small.tool.name,
        false,
        &Shown::Ready(expected),
    );
    assert_eq!(label, format!("1/8 end mill: {expected} % of what is left"));
    assert_eq!(
        reach::share_label(h.app.strings(), "1/8 end mill", true, &Shown::Working),
        "1/8 end mill (library): working it out…"
    );
}

/// A library tool `id` named `name`: a `cutter` `diameter_mm` across.
fn library_tool(id: &str, name: &str, cutter: ToolKind, diameter_mm: f64) -> LibraryTool {
    LibraryTool {
        id: LibraryToolId::new(id),
        source: None,
        tool: Tool {
            id: ToolId::new(id),
            name: name.into(),
            cutter,
            diameter_mm,
            ..tool_6_35_upcut()
        },
    }
}

/// Acceptance 273: with ten smaller end mills and ball noses in the
/// project and the library, the eight largest are offered, largest
/// first; a library tool of a project tool's kind and size is not; a
/// bit no smaller and a V-bit are not.
#[test]
fn the_eight_largest_smaller_bits_are_offered_largest_first() {
    let mut project = relief_project();
    for (id, cutter, diameter_mm) in [
        ("t5", ToolKind::EndMill, 3.175),
        ("t6", ToolKind::EndMill, 1.5875),
        ("t7", ToolKind::EndMill, 2.0),
        ("t8", ToolKind::EndMill, 6.35),
        (
            "t9",
            ToolKind::VBit {
                included_angle_deg: 60.0,
            },
            3.0,
        ),
    ] {
        project.tools.push(Tool {
            id: ToolId::new(id),
            name: format!("{id} bit"),
            cutter,
            diameter_mm,
            ..tool_6_35_upcut()
        });
    }
    let library = Library {
        version: LIBRARY_VERSION,
        tools: vec![
            library_tool("lt1", "lib 1/8 end mill", ToolKind::EndMill, 3.175),
            library_tool("lt2", "lib 4 mm end mill", ToolKind::EndMill, 4.0),
            library_tool("lt3", "lib 5 mm end mill", ToolKind::EndMill, 5.0),
            library_tool("lt4", "lib 1 mm end mill", ToolKind::EndMill, 1.0),
            library_tool("lt5", "lib 0.8 mm end mill", ToolKind::EndMill, 0.8),
            library_tool("lt6", "lib 2.5 mm ball nose", ToolKind::BallNose, 2.5),
            library_tool("lt7", "lib 0.5 mm end mill", ToolKind::EndMill, 0.5),
            library_tool("lt8", "lib 1/2 in end mill", ToolKind::EndMill, 12.7),
        ],
    };
    let offered = reach::candidates(&project, Some(&library), &op("o2"));
    let sizes: Vec<f64> = offered.iter().map(|c| c.tool.diameter_mm).collect();
    assert_eq!(sizes, [5.0, 4.0, 3.175, 3.175, 2.5, 2.0, 1.5875, 1.0]);
    // The two 3.175 mm bits are the project's ball nose and end mill.
    assert!(offered[2..4].iter().all(|c| c.library.is_none()));
    assert!(
        offered
            .iter()
            .all(|c| c.tool.name != "lib 1/8 end mill" && c.tool.name != "t9 bit"),
        "{offered:?}"
    );
    // A library bit is offered under an id the project does not have.
    let lib = offered.iter().find(|c| c.library.is_some()).unwrap();
    assert!(project.tools.iter().all(|t| t.id != lib.tool.id));
    // Only Surface Roughs have candidates.
    assert!(reach::candidates(&project, Some(&library), &op("o1")).is_empty());
}

/// Acceptance 273: a library bit chosen in *Add rest rough* adds the tool
/// and the rest rough as one step, which Undo takes back whole.
#[test]
fn a_library_bit_is_added_with_its_rest_rough_in_one_step() {
    let mut h = relief();
    let library = Library {
        version: LIBRARY_VERSION,
        tools: vec![library_tool(
            "lt1",
            "1/16 end mill",
            ToolKind::EndMill,
            1.5875,
        )],
    };
    let before = h.app.project().clone();
    let candidates = reach::candidates(h.app.project(), Some(&library), &op("o2"));
    let chosen = candidates.iter().find(|c| c.library.is_some()).unwrap();
    h.run(reach::add_command(&op("o2"), chosen)).unwrap();
    assert_eq!(h.app.undo_label(), Some("Add rest rough of “Rough”"));
    let project = h.app.project();
    let added = project
        .tools
        .iter()
        .find(|t| t.name == "1/16 end mill")
        .expect("the library's tool is in the project");
    let at = project
        .operations
        .iter()
        .position(|o| o.id().as_str() == "o2")
        .unwrap();
    let Some(Operation::SurfaceRough(rest)) = project.operations.get(at + 1) else {
        panic!("the rest rough follows the rough");
    };
    assert_eq!(rest.tool, added.id);
    assert_eq!(rest.rest_of, Some(op("o2")));
    // The share was worked out for this very rest rough.
    let asked = reach::rest_for(&before, &op("o2"), &chosen.tool.id).unwrap();
    assert_eq!(
        SurfaceRoughOp {
            name: rest.name.clone(),
            ..asked
        },
        rest.clone()
    );
    h.app.undo();
    assert_eq!(h.app.project(), &before);
}

/// Capability 280 and acceptance 281: a rough that cuts nothing at all
/// (here the relief's, with a bit too wide to fit anywhere) reads so,
/// not "Nothing left unreached"; under *To the model's edge* the line
/// suggests *Around the model*, under any other boundary it does not.
#[test]
fn a_rough_that_cuts_nothing_says_so_and_suggests_around_the_model_at_the_edge() {
    let mut project = relief_project();
    project.tools.push(Tool {
        id: ToolId::new("t9"),
        name: "200 mm end mill".into(),
        diameter_mm: 200.0,
        ..tool_6_35_upcut()
    });
    for operation in &mut project.operations {
        if let Operation::SurfaceRough(r) = operation
            && r.id.as_str() == "o2"
        {
            r.tool = ToolId::new("t9");
        }
    }
    let mut h = Harness::from_project(project);
    h.app.want_reach(&[Ask::Unreached(op("o2"))]);
    assert_eq!(h.reach(), 1);
    let shown = h.app.reach_unreached(&op("o2"));
    let Shown::Ready(unreached) = &shown else {
        panic!("{shown:?}");
    };
    assert!(unreached.cuts_nothing, "{unreached:?}");
    let line = |boundary: Boundary| {
        reach::unreached_line(
            h.app.strings(),
            h.app.project().display_units,
            &boundary,
            &shown,
        )
        .unwrap()
    };
    assert_eq!(line(Boundary::AroundModel), "This rough cuts nothing");
    assert_eq!(line(Boundary::WholeStock), "This rough cuts nothing");
    assert_eq!(
        line(Boundary::ToModelEdge),
        "This rough cuts nothing. Set Boundary to Around the model to cut round and between the models"
    );
}
