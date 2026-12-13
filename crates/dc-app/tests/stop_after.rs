// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Stop after in the window (`docs/specs/phase-7/stop-after.md`,
//! capability 243, acceptance 269 and 270; slice 68): the switch and its
//! note on every kind's editor, each edit one undo step; the divider in
//! the Operations list; the export's Program Details line; Simulate's
//! pause at the stop. The plaque: Screw holes (a Bore), Border and
//! squiggle, Panel, Square recess and Cut out.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_app::editor::{self, fields};
use dc_app::operations::{self, Kind};
use dc_app::strings::Strings;
use dc_app::test_support::Harness;
use dc_app::{Command, CommandError};
use dc_job::EstimateConfig;
use dc_project::{Operation, StopAfter};

/// The operation `id` of the harness's project.
fn op_of(h: &Harness, id: &str) -> Operation {
    h.app
        .project()
        .operations
        .iter()
        .find(|o| o.id().as_str() == id)
        .cloned()
        .unwrap_or_else(|| panic!("no operation {id}"))
}

/// The row of `op` at `key`, which must apply.
fn row_of(op: &Operation, key: &str) -> &'static fields::Row {
    fields::rows(op)
        .into_iter()
        .find(|r| r.key == key)
        .unwrap_or_else(|| panic!("{}: no row `{key}`", op.name()))
}

/// Runs `command`, which must be an edit, and returns its undo label.
fn run_edit(h: &mut Harness, command: Result<Option<Command>, CommandError>) -> String {
    let command = command
        .expect("the edit is accepted")
        .expect("and changes something");
    h.run(command).expect("the edit runs")
}

fn steps(h: &Harness) -> usize {
    h.app.history().undo_labels().count()
}

/// Every kind has the switch, at the end of its Order group, and the
/// note only while it is on.
#[test]
fn every_kind_has_the_switch_and_the_note_only_when_on() {
    let strings = Strings::english();
    let base = common::plaque();
    for kind in Kind::ALL {
        let Some(op) = operations::new_operation(&base, &strings, kind, &[]) else {
            continue;
        };
        let keys: Vec<&str> = fields::rows(&op).iter().map(|r| r.key).collect();
        assert!(keys.contains(&"stop_after"), "{kind:?}: {keys:?}");
        assert!(!keys.contains(&"stop_after.note"), "{kind:?}: {keys:?}");
        let groups = fields::groups(&op);
        let (_, order) = groups
            .iter()
            .find(|(g, _)| *g == fields::Group::Order)
            .expect("an Order group");
        assert_eq!(order.last().map(|r| r.key), Some("stop_after"), "{kind:?}");
        let on = op.clone().with_stop_after(Some(StopAfter::default()));
        let keys: Vec<&str> = fields::rows(&on).iter().map(|r| r.key).collect();
        assert!(keys.contains(&"stop_after.note"), "{kind:?}: {keys:?}");
    }
}

/// Acceptance 270: on, typed, off: each one undo step, named for the
/// field; the note is written trimmed; Undo takes each back.
#[test]
fn the_switch_and_the_note_are_one_step_each() {
    let mut h = Harness::from_project(common::plaque());
    let bore = op_of(&h, "op3");
    let before = steps(&h);
    let edit = editor::switch(h.app.project(), &bore, row_of(&bore, "stop_after"), true);
    run_edit(&mut h, edit);
    assert_eq!(steps(&h), before + 1);
    let on = op_of(&h, "op3");
    assert_eq!(on.stop_after(), Some(&StopAfter::default()));
    let edit = editor::commit_text(
        h.app.project(),
        &on,
        row_of(&on, "stop_after.note"),
        "  Pin the stock through the four holes ",
    );
    run_edit(&mut h, edit);
    assert_eq!(steps(&h), before + 2);
    assert_eq!(
        op_of(&h, "op3").stop_after().map(|s| s.note.as_str()),
        Some("Pin the stock through the four holes")
    );
    // The divider says it.
    assert_eq!(
        operations::stop_after(h.app.project(), h.app.strings(), bore.id()).as_deref(),
        Some("Stop: Pin the stock through the four holes")
    );
    // Undo takes the note back, then the switch.
    h.app.undo().expect("the note");
    assert_eq!(op_of(&h, "op3").stop_after(), Some(&StopAfter::default()));
    assert_eq!(
        operations::stop_after(h.app.project(), h.app.strings(), bore.id()).as_deref(),
        Some("Stop: the program ends here.")
    );
    h.app.undo().expect("the switch");
    assert_eq!(op_of(&h, "op3").stop_after(), None);
    assert_eq!(
        operations::stop_after(h.app.project(), h.app.strings(), bore.id()),
        None
    );
    // Off again, one step.
    h.app.redo().expect("the switch");
    let on = op_of(&h, "op3");
    let edit = editor::switch(h.app.project(), &on, row_of(&on, "stop_after"), false);
    run_edit(&mut h, edit);
    assert_eq!(op_of(&h, "op3").stop_after(), None);
}

/// A disabled operation's stop is ignored: no divider. A duplicate does
/// not carry the stop.
#[test]
fn a_disabled_stop_has_no_divider_and_a_copy_no_stop() {
    let mut project = common::plaque();
    project.operations[0] = project.operations[0]
        .clone()
        .with_stop_after(Some(StopAfter::default()));
    let mut h = Harness::from_project(project);
    let id = op_of(&h, "op3").id().clone();
    h.run(Command::SetOperationEnabled {
        id: id.clone(),
        enabled: false,
    })
    .unwrap();
    assert_eq!(
        operations::stop_after(h.app.project(), h.app.strings(), &id),
        None
    );
    h.run(Command::DuplicateOperation(id)).unwrap();
    assert_eq!(h.app.project().operations[1].stop_after(), None);
}

/// Program Details: the stop's line is said before the program after
/// it, as the export report says it.
#[test]
fn program_details_say_the_stop() {
    let mut project = common::plaque();
    project.operations[0] = project.operations[0]
        .clone()
        .with_stop_after(Some(StopAfter {
            note: "Pin the stock".into(),
        }));
    let mut h = Harness::from_project(project);
    h.generate();
    let options =
        dc_app::export::Options::new(dc_app::test_support::DATE, EstimateConfig::default());
    let dc_app::export::Plan::Ready(ready) = dc_app::export::plan(&h.app, &options) else {
        panic!("the plan is ready once generation finished");
    };
    let setups = ready.setups();
    let turns: Vec<Option<&str>> = setups.iter().map(|s| s.turn.as_deref()).collect();
    let at = turns
        .iter()
        .position(Option::is_some)
        .expect("a program after the stop");
    assert!(at > 0, "{turns:?}");
    assert_eq!(
        turns[at],
        Some("Stop after op3 `Screw holes`: Pin the stock. Leave the stock where it is.")
    );
    assert_eq!(turns.iter().filter(|t| t.is_some()).count(), 1);
}

/// Acceptance 269: the simulation's stops come where the Bore's runs
/// end, and the transport stops there once.
#[test]
fn simulate_pauses_at_the_stop() {
    let mut project = common::plaque();
    project.operations[0] = project.operations[0]
        .clone()
        .with_stop_after(Some(StopAfter {
            note: "Pin the stock".into(),
        }));
    let mut h = Harness::from_project(project);
    h.app.prefs_mut().sim.quality = dc_job::sim::Quality::Draft;
    h.generate();
    let (job, runs) = h.app.next_sim_job().expect("a job is due");
    let result = dc_app::sim::execute(
        h.app.project(),
        &runs,
        &job,
        &EstimateConfig::default(),
        &mut |_| true,
    );
    assert!(h.app.accept_sim(result));
    let built = h.app.sim_built().expect("a simulation");
    let stops = built.stops();
    assert_eq!(stops.len(), 1, "{stops:?}");
    let bore_runs = built
        .plan
        .runs
        .iter()
        .filter(|r| r.op.as_str() == "op3")
        .count();
    assert_eq!(stops[0].1.at, bore_runs);
    assert_eq!(stops[0].1.note, "Pin the stock");
    let timeline = dc_job::sim::Timeline::of(&built.runs);
    assert!((stops[0].0 - timeline.run_span_s(bore_runs).unwrap().0).abs() < 1e-9);
    assert_eq!(built.transport(Default::default()).pauses_s(), [stops[0].0]);
}
