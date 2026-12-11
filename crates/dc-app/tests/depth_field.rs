// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The depth field in the window (`docs/specs/phase-7/twins-and-through.md`,
//! capabilities 196–198, acceptance 226, 227 and 229; design addendum,
//! "The depth field", slice 47): its resolved text and muted choice, its
//! ⋯ menu with and without *To the middle*, the words it takes and
//! refuses, a number typed over a choice in one undo step, the note
//! while the thickness is unset, and the Stock step's list after a
//! change of the thickness with its *Make it Through*.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_app::editor::{self, depth, fields};
use dc_app::test_support::Harness;
use dc_app::{Command, Strings};
use dc_project::test_support::{profile_mut, sample_drill, sample_project};
use dc_project::{Depth, DrillCycle, Flip, Operation, OperationId, Project, Sides, Units};

/// The sample, 18 mm thick, two-sided when `two`, its Profile `depth`
/// deep with an allowance of 0.2 mm.
fn sample(two: bool, depth: Option<Depth>) -> Project {
    let mut p = sample_project();
    p.stock.thickness_mm = Some(18.0);
    if two {
        p.stock.sides = Sides::Two {
            flip: Flip::LeftToRight,
        };
    }
    let profile = profile_mut(&mut p);
    profile.depth = depth;
    profile.through_cut_allowance_mm = 0.2;
    p
}

fn profile(p: &Project) -> &Operation {
    &p.operations[0]
}

/// The depth row of `op`.
fn depth_row(op: &Operation) -> &'static fields::Row {
    fields::rows(op)
        .into_iter()
        .find(|row| row.key == "depth_mm")
        .expect("a depth row")
}

/// The field's text and muted prefix, as the panel draws them.
fn field(p: &Project) -> (String, Option<String>) {
    let strings = Strings::english();
    let op = profile(p);
    let text = editor::value_text(p, op, depth_row(op));
    let prefix = depth::shown(p, &strings, op).and_then(|s| s.prefix);
    (text, prefix)
}

#[test]
fn shown_text() {
    assert_eq!(
        field(&sample(false, Some(Depth::Through))),
        ("18.2".to_owned(), Some("Through ·".to_owned()))
    );
    assert_eq!(
        field(&sample(false, Some(Depth::Leave { leave_mm: 0.5 }))),
        ("17.5".to_owned(), Some("Leave 0.50 mm ·".to_owned()))
    );
    assert_eq!(
        field(&sample(true, Some(Depth::Middle))),
        ("9.2".to_owned(), Some("To the middle ·".to_owned()))
    );
    assert_eq!(
        field(&sample(false, Some(Depth::Mm(5.0)))),
        ("5".to_owned(), None)
    );
    // After the thickness is measured again, Through follows it.
    let mut p = sample(false, Some(Depth::Through));
    p.stock.thickness_mm = Some(17.6);
    assert_eq!(field(&p).0, "17.8");
}

#[test]
fn unset_thickness_note() {
    let strings = Strings::english();
    let mut p = sample(false, Some(Depth::Through));
    p.stock.thickness_mm = None;
    let shown = depth::shown(&p, &strings, profile(&p)).unwrap();
    assert_eq!(
        shown.needs_thickness.as_deref(),
        Some("needs the stock's thickness")
    );
    assert_eq!(field(&p).0, "");
}

#[test]
fn menu_choices_one_and_two_sided() {
    let strings = Strings::english();
    let names = |p: &Project| -> Vec<(String, bool)> {
        depth::menu(p, &strings, profile(p))
            .into_iter()
            .map(|item| (item.label, item.ticked))
            .collect()
    };
    assert_eq!(
        names(&sample(false, Some(Depth::Through))),
        vec![
            ("Depth".to_owned(), false),
            ("Through".to_owned(), true),
            ("Leave at the bottom".to_owned(), false),
        ]
    );
    assert_eq!(
        names(&sample(true, Some(Depth::Mm(5.0)))),
        vec![
            ("Depth".to_owned(), true),
            ("Through".to_owned(), false),
            ("Leave at the bottom".to_owned(), false),
            ("To the middle".to_owned(), false),
        ]
    );
    let middle = depth::menu(&sample(true, None), &strings, profile(&sample(true, None)));
    assert!(middle[3].line.contains("0.20 mm"), "{}", middle[3].line);
    // A countersink takes no choice.
    let mut p = sample(true, None);
    let mut sink = sample_drill();
    sink.cycle = DrillCycle::Countersink {
        diameter_mm: 6.0,
        start_depth_mm: 0.0,
        start_plane_cleared_externally: false,
    };
    p.operations.push(Operation::Drill(sink));
    assert!(depth::menu(&p, &strings, &p.operations[1]).is_empty());
}

/// The depth `text` typed into the sample's depth field sets, or why not.
fn typed(p: &Project, text: &str) -> Result<Option<Depth>, String> {
    let op = profile(p);
    match editor::commit_text(p, op, depth_row(op), text) {
        Ok(Some(Command::UpdateOperation(next))) => Ok(next.depth()),
        Ok(None) => Ok(op.depth()),
        Ok(other) => panic!("{other:?}"),
        Err(e) => Err(e.to_string()),
    }
}

#[test]
fn typed_words() {
    let one = sample(false, Some(Depth::Mm(5.0)));
    let two = sample(true, Some(Depth::Mm(5.0)));
    assert_eq!(typed(&one, "through"), Ok(Some(Depth::Through)));
    assert_eq!(typed(&one, " Stock "), Ok(Some(Depth::Through)));
    assert_eq!(
        typed(&one, "stock - 0.5"),
        Ok(Some(Depth::Leave { leave_mm: 0.5 }))
    );
    assert_eq!(
        typed(&one, "stock − 1/32 in"),
        Ok(Some(Depth::Leave { leave_mm: 0.793_75 }))
    );
    assert_eq!(typed(&two, "middle"), Ok(Some(Depth::Middle)));
    assert_eq!(typed(&two, "mid"), Ok(Some(Depth::Middle)));
    // The sums still read.
    assert_eq!(typed(&one, "5.5 + 1 / 2"), Ok(Some(Depth::Mm(6.0))));
}

#[test]
fn stock_plus_refused() {
    let one = sample(false, Some(Depth::Mm(5.0)));
    let why = typed(&one, "stock + 1").unwrap_err();
    assert!(why.contains("through-cut allowance's to say"), "{why}");
    let why = typed(&one, "middle").unwrap_err();
    assert!(why.contains("To the middle needs two sides"), "{why}");
}

#[test]
fn middle_arithmetic_refused() {
    let two = sample(true, Some(Depth::Mm(5.0)));
    for text in ["middle + 1", "middle - 1", "mid − 2"] {
        let why = typed(&two, text).unwrap_err();
        assert!(why.contains("past the middle"), "{text}: {why}");
    }
}

/// Acceptance 226's last words and open question 8: a number typed over
/// a choice replaces it, and one undo step brings the choice back.
#[test]
fn number_replaces_choice_one_undo() {
    let mut h = Harness::from_project(sample(false, Some(Depth::Through)));
    let op = h.app.project().operations[0].clone();
    let command = editor::commit_text(h.app.project(), &op, depth_row(&op), "12")
        .unwrap()
        .unwrap();
    h.run(command).unwrap();
    assert_eq!(h.app.project().operations[0].depth(), Some(Depth::Mm(12.0)));
    h.app.undo();
    assert_eq!(h.app.project().operations[0].depth(), Some(Depth::Through));
    // From the menu: Leave starts at 0.5 mm, Depth keeps the resolved
    // number.
    let p = h.app.project().clone();
    let Some(Command::UpdateOperation(left)) =
        depth::choose(&p, &p.operations[0], depth::Choice::Leave).unwrap()
    else {
        panic!("a command");
    };
    assert_eq!(left.depth(), Some(Depth::Leave { leave_mm: 0.5 }));
    let Some(Command::UpdateOperation(plain)) =
        depth::choose(&p, &p.operations[0], depth::Choice::Depth).unwrap()
    else {
        panic!("a command");
    };
    assert_eq!(plain.depth(), Some(Depth::Mm(18.2)));
    let mut inch = p.clone();
    inch.display_units = Units::Inch;
    let Some(Command::UpdateOperation(left)) =
        depth::choose(&inch, &inch.operations[0], depth::Choice::Leave).unwrap()
    else {
        panic!("a command");
    };
    assert_eq!(left.depth(), Some(Depth::Leave { leave_mm: 0.793_75 }));
}

/// Capability 198 and Jo's scenario: 12 mm deep in 12 mm stock, then
/// 12.7 mm: the Stock step lists it, and *Make it Through* is one undo
/// step.
#[test]
fn went_short_list_and_make_through() {
    let strings = Strings::english();
    let mut before = sample(false, Some(Depth::Mm(12.0)));
    before.stock.thickness_mm = Some(12.0);
    let mut after = before.clone();
    after.stock.thickness_mm = Some(12.7);
    let short = depth::went_short(&before, &after);
    assert_eq!(short.len(), 1);
    assert_eq!(
        depth::went_short_text(&strings, Units::Mm, &short[0]),
        "`Cut out` went through at 12.00 mm and now leaves 0.70 mm"
    );
    // Thicker to thinner: nothing went short.
    assert!(depth::went_short(&after, &before).is_empty());
    let mut h = Harness::from_project(after.clone());
    let command = depth::make_through(h.app.project(), &[OperationId::new("o1")]).unwrap();
    h.run(command).unwrap();
    assert_eq!(h.app.project().operations[0].depth(), Some(Depth::Through));
    h.app.undo();
    assert_eq!(h.app.project(), &after);
}

/// The Stock step's list lives in the app: after the thickness is
/// changed in the window, until another command; *Make it Through*
/// takes its operation off it and keeps the rest.
#[test]
fn the_app_keeps_the_list_after_a_thickness_change() {
    let mut before = sample(false, Some(Depth::Mm(12.0)));
    before.stock.thickness_mm = Some(12.0);
    let mut h = Harness::from_project(before.clone());
    assert!(h.app.went_short().is_empty());
    let mut stock = before.stock.clone();
    stock.thickness_mm = Some(12.7);
    h.run(Command::SetStock(stock)).unwrap();
    assert_eq!(h.app.went_short().len(), 1);
    let command = depth::make_through(h.app.project(), &[OperationId::new("o1")]).unwrap();
    h.run(command).unwrap();
    assert!(h.app.went_short().is_empty());
    h.app.undo();
    // An undo forgets the old thickness: nothing to compare with.
    assert!(h.app.went_short().is_empty());
}

/// Capability 198: a plain depth that leaves less than 1 mm offers, in
/// place, **Make it Through** and **Leave this much**, each one undo
/// step; a millimetre short or more offers nothing.
#[test]
fn short_of_through_offers_through_and_leave_this_much() {
    let strings = Strings::english();
    let p = sample(false, Some(Depth::Mm(17.5)));
    let fix = depth::fix(&p, &strings, profile(&p)).expect("a fix");
    assert_eq!(
        fix.text,
        "17.50 mm deep, with 0.50 mm left above the far face of the 18.00 mm stock"
    );
    let labels: Vec<&str> = fix.actions.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(labels, ["Make it Through", "Leave this much"]);
    let mut h = Harness::from_project(p.clone());
    h.run(fix.actions[1].1.clone()).unwrap();
    assert_eq!(
        profile(h.app.project()).depth(),
        Some(Depth::Leave { leave_mm: 0.5 })
    );
    h.app.undo();
    assert_eq!(h.app.project(), &p);
    h.run(fix.actions[0].1.clone()).unwrap();
    assert_eq!(profile(h.app.project()).depth(), Some(Depth::Through));
    let far = sample(false, Some(Depth::Mm(17.0)));
    assert!(depth::fix(&far, &strings, profile(&far)).is_none());
}
