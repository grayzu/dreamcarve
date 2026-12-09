// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The maintainer's report on phase 7: a Surface Rough's toolpath
//! preview vanished when an operation after it was removed, "and in
//! other cases as well". Every kind of edit to the operations list
//! (remove before and after, reorder, disable and enable, duplicate,
//! move to the other side, another operation's tool changed, and the
//! undo and redo of each) is made on projects of several operations:
//! each operation the edit leaves alone keeps its preview through the
//! edit, and once generation settles every enabled operation's preview
//! is what a fresh generation of the project makes. The same edits are
//! then made while the rough is being generated, as a slow rough is
//! in the window: its result, which the edit left current, is kept.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use std::collections::BTreeMap;

use dc_app::Command;
use dc_app::generation::{self, Work};
use dc_app::test_support::{DATE, Harness};
use dc_job::{EmitOp, EstimateConfig};
use dc_project::{Face, Operation, OperationId, Project, ToolId};

fn id(id: &str) -> OperationId {
    OperationId::new(id)
}

/// The relief with its rough and finish first and the Profile last:
/// `o2` Rough, `o3` Finish, `o1` Cut out.
fn relief() -> Project {
    let mut project = dc_project::test_support::relief_project();
    project.operations.rotate_left(1);
    project
}

/// Fresh generations, by operation and digest: two projects whose
/// digests for an operation are equal generate the same for it
/// (`generation::digest`), so each is made once.
#[derive(Default)]
struct Fresh(BTreeMap<(OperationId, u64), Vec<EmitOp>>);

impl Fresh {
    fn runs(&mut self, project: &Project, op: &OperationId) -> &[EmitOp] {
        self.0
            .entry((op.clone(), generation::digest(project, op)))
            .or_insert_with(|| dc_job::generate_operation(project, op).runs)
    }
}

/// Whether `op` is drawn on the side `harness` shows.
fn on_shown_side(harness: &Harness, op: &Operation) -> bool {
    !harness.app.project().stock.sides.is_two() || op.face() == harness.app.scene().face()
}

/// Every enabled operation's preview in `harness`'s Scene against a
/// fresh generation: a line per operation whose preview is missing or
/// differs.
fn mismatches(harness: &Harness, fresh: &mut Fresh) -> Vec<String> {
    let project = harness.app.project();
    let mut wrong = Vec::new();
    for op in project.operations.iter().filter(|op| op.enabled()) {
        // A stale operation of a project validation refuses draws
        // nothing until it is valid again (capability 71).
        if !on_shown_side(harness, op) || harness.app.generation().is_blocked(op.id()) {
            continue;
        }
        let want = fresh.runs(project, op.id());
        match harness.app.scene().operation(op.id()) {
            None => wrong.push(format!("{}: not in the Scene", op.id())),
            Some(shown) => {
                let shown: Vec<EmitOp> = shown.runs.iter().map(|r| r.run.clone()).collect();
                if shown != want {
                    wrong.push(format!(
                        "{}: {} runs shown, {} generated",
                        op.id(),
                        shown.len(),
                        want.len()
                    ));
                }
            }
        }
    }
    wrong
}

/// What `edit` leaves wrong at once: every operation it leaves alone
/// (its digest unchanged) must still be drawn, and not stale.
fn kept_through(harness: &mut Harness, edit: &dyn Fn(&mut Harness)) -> Vec<String> {
    let before = harness.app.project().clone();
    let drawn: Vec<OperationId> = harness
        .app
        .scene()
        .operations()
        .iter()
        .filter(|o| !o.runs.is_empty())
        .map(|o| o.id.clone())
        .collect();
    edit(harness);
    let after = harness.app.project().clone();
    let mut wrong = Vec::new();
    for op in drawn {
        let Some(still) = after.operations.iter().find(|o| o.id() == &op) else {
            continue;
        };
        if !still.enabled()
            || !on_shown_side(harness, still)
            || generation::digest(&before, &op) != generation::digest(&after, &op)
        {
            continue;
        }
        match harness.app.scene().operation(&op) {
            Some(shown) if !shown.runs.is_empty() && !shown.stale => {}
            Some(shown) => wrong.push(format!(
                "{op}: {} runs, stale {}, right after it",
                shown.runs.len(),
                shown.stale
            )),
            None => wrong.push(format!("{op}: gone from the Scene right after it")),
        }
    }
    wrong
}

/// A step made on the harness: an edit, an undo or a redo.
type Step<'a> = &'a dyn Fn(&mut Harness);

/// One edit, its undo and its redo, each generated to the end: what
/// each left wrong.
fn check(
    name: &str,
    project: &Project,
    edit: &dyn Fn(&mut Harness),
    fresh: &mut Fresh,
) -> Vec<String> {
    let mut harness = Harness::from_project(project.clone());
    harness.generate();
    let start = mismatches(&harness, fresh);
    assert!(start.is_empty(), "{name}: before the edit {start:?}");
    let mut wrong = Vec::new();
    let undo = |h: &mut Harness| {
        h.app.undo().expect("an undo");
    };
    let redo = |h: &mut Harness| {
        h.app.redo().expect("a redo");
    };
    let steps: [(&str, Step<'_>); 3] = [("edit", edit), ("undo", &undo), ("redo", &redo)];
    for (step, run) in steps {
        let at_once = kept_through(&mut harness, run);
        wrong.extend(at_once.into_iter().map(|w| format!("{name}, {step}: {w}")));
        harness.generate();
        let settled = mismatches(&harness, fresh);
        wrong.extend(
            settled
                .into_iter()
                .map(|w| format!("{name}, {step}, generated: {w}")),
        );
    }
    wrong
}

fn run(harness: &mut Harness, command: Command) {
    harness.run(command).expect("the edit applies");
}

/// Operation `op` of `project` cutting with `tool`.
fn with_tool(project: &Project, op: &str, tool: &str) -> Operation {
    let mut operation = project
        .operations
        .iter()
        .find(|o| o.id().as_str() == op)
        .unwrap()
        .clone();
    match &mut operation {
        Operation::Profile(profile) => profile.tool = ToolId::new(tool),
        _ => panic!("{op} is a Profile"),
    }
    operation
}

/// An edit to the operations list.
type Edit = Box<dyn Fn(&mut Harness)>;

/// The edits of the relief's list, by name.
fn relief_edits() -> Vec<(&'static str, Edit)> {
    let delete =
        |op: &'static str| -> Edit { Box::new(move |h| run(h, Command::DeleteOperation(id(op)))) };
    let enable = |op: &'static str, enabled: bool| -> Edit {
        Box::new(move |h| {
            run(
                h,
                Command::SetOperationEnabled {
                    id: id(op),
                    enabled,
                },
            );
        })
    };
    let reorder = |op: &'static str, to: usize| -> Edit {
        Box::new(move |h| run(h, Command::ReorderOperation { id: id(op), to }))
    };
    let duplicate = |op: &'static str| -> Edit {
        Box::new(move |h| run(h, Command::DuplicateOperation(id(op))))
    };
    vec![
        ("remove the finish, after the rough", delete("o3")),
        ("remove the Profile, last", delete("o1")),
        ("remove the rough, before the finish", delete("o2")),
        ("reorder the Profile first", reorder("o1", 0)),
        ("reorder the finish first", reorder("o3", 0)),
        ("reorder the rough last", reorder("o2", 2)),
        ("disable the finish", enable("o3", false)),
        ("disable the rough", enable("o2", false)),
        ("duplicate the rough", duplicate("o2")),
        ("duplicate the Profile", duplicate("o1")),
        (
            "change the Profile's tool",
            Box::new(|h| {
                let op = with_tool(h.app.project(), "o1", "t2");
                run(h, Command::UpdateOperation(op));
            }),
        ),
    ]
}

/// Every edit of the operations list keeps the preview of every
/// operation it leaves alone, and settles on what a fresh generation
/// makes, through its undo and its redo.
#[test]
fn every_list_edit_keeps_the_previews_it_leaves_alone() {
    let mut fresh = Fresh::default();
    let relief = relief();
    let mut wrong = Vec::new();
    for (name, edit) in relief_edits() {
        wrong.extend(check(name, &relief, &*edit, &mut fresh));
    }
    // Enabling: from the relief with its finish off.
    let mut finish_off = relief.clone();
    for op in &mut finish_off.operations {
        if let Operation::SurfaceFinish(finish) = op {
            finish.enabled = false;
        }
    }
    wrong.extend(check(
        "enable the finish",
        &finish_off,
        &|h| {
            run(
                h,
                Command::SetOperationEnabled {
                    id: id("o3"),
                    enabled: true,
                },
            );
        },
        &mut fresh,
    ));
    // Two sides: an operation moved to the other side, and one removed.
    let two = dc_project::test_support::two_sided_project();
    let first = two.operations[0].id().clone();
    let other = if two.operations[0].face() == Face::Top {
        Face::Bottom
    } else {
        Face::Top
    };
    let moved = first.clone();
    wrong.extend(check(
        "move the first to the other side",
        &two,
        &move |h| {
            run(
                h,
                Command::MoveOperationToSide {
                    id: moved.clone(),
                    side: other,
                },
            );
        },
        &mut fresh,
    ));
    let last = two.operations.last().unwrap().id().clone();
    wrong.extend(check(
        "remove the last, two sides",
        &two,
        &move |h| run(h, Command::DeleteOperation(last.clone())),
        &mut fresh,
    ));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The same edits made while the rough is being generated (it was just
/// edited, and its job is out), its result landing after the edit. An
/// edit that leaves the rough's digest as it was must keep that result:
/// it is the current project's, and dropping it left the rough with no
/// preview, or the old one faded, until it was generated all over again
/// (the maintainer's report: removing an operation after the rough).
/// An edit that changes the rough's digest drops it, and the rough is
/// generated again. Either way the settled previews are a fresh
/// generation's.
#[test]
fn a_result_that_lands_after_a_list_edit_is_kept_when_still_current() {
    let mut fresh = Fresh::default();
    let mut wrong = Vec::new();
    for (name, edit) in relief_edits() {
        let mut harness = Harness::from_project(relief());
        harness.generate();
        let mut rough = harness
            .app
            .project()
            .operations
            .iter()
            .find(|o| o.id() == &id("o2"))
            .unwrap()
            .clone();
        let Operation::SurfaceRough(r) = &mut rough else {
            panic!("o2 is the rough");
        };
        r.leave_radial_mm = 0.25;
        run(&mut harness, Command::UpdateOperation(rough));
        let Some(Work::Operation(job)) = harness.app.next_work() else {
            panic!("{name}: the rough's job is out");
        };
        assert_eq!(job.op, id("o2"), "{name}");
        let generating = harness.app.project().clone();

        edit(&mut harness);
        let current = harness
            .app
            .generation()
            .digest(&job.op)
            .is_some_and(|d| d == job.digest);
        let result = generation::execute(
            &generating,
            Work::Operation(job.clone()),
            DATE,
            &EstimateConfig::default(),
        );
        let kept = harness.app.accept(result);
        if kept != current {
            wrong.push(format!(
                "{name}: the rough's result, current {current}, was kept {kept}"
            ));
        }
        if current {
            let project = harness.app.project().clone();
            match harness.app.scene().operation(&job.op) {
                Some(shown)
                    if !shown.stale
                        && shown
                            .runs
                            .iter()
                            .map(|r| &r.run)
                            .eq(fresh.runs(&project, &job.op)) => {}
                Some(shown) => wrong.push(format!(
                    "{name}: the rough draws {} runs, stale {}",
                    shown.runs.len(),
                    shown.stale
                )),
                None => wrong.push(format!("{name}: the rough is not in the Scene")),
            }
            if harness.app.pending().iter().any(|j| j.op == job.op) {
                wrong.push(format!("{name}: the rough is generated again"));
            }
        }
        harness.generate();
        wrong.extend(
            mismatches(&harness, &mut fresh)
                .into_iter()
                .map(|w| format!("{name}, generated: {w}")),
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
