// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Twins in the window, through `App::run` (`docs/specs/phase-7/twins-and-through.md`,
//! capabilities 190 and 192–196, acceptance 220–223, 226 and 229; design
//! addendum, "Twins" and "Test plan", slice 49): *Copy to the other
//! side* (and *…, to the middle*), *Link to…* with what it changes,
//! *Unlink*, *Delete both*, *Add twins* and its note, *on both sides*,
//! an edit of either made to both, the row's mark and the editor's
//! strip, a broken or differing link's fixes in place, the Design
//! Tree's names with their side, and the empty depth field's offers.
//! Each command is one undo step, and its undo restores the project to
//! the byte.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_app::editor::depth;
use dc_app::operations::Kind;
use dc_app::test_support::Harness;
use dc_app::{Command, Strings, twins};
use dc_project::test_support::{profile_mut, sample_project, sample_surface_rough, sample_v_carve};
use dc_project::{Depth, Face, Flip, Operation, OperationId, Project, Sides};

fn id(s: &str) -> OperationId {
    OperationId::new(s)
}

/// The sample, 18 mm thick, its Profile `o1` `depth` deep; two-sided
/// when `two`.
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

fn get<'p>(p: &'p Project, s: &str) -> &'p Operation {
    p.operations
        .iter()
        .find(|o| o.id().as_str() == s)
        .unwrap_or_else(|| panic!("no operation {s}"))
}

/// Runs `command` on `h`, then checks its undo label and that undo
/// restores the file to the byte, and redoes it.
fn one_step(h: &mut Harness, command: Command, label: &str) {
    let before = h.save().unwrap();
    assert_eq!(h.run(command).unwrap(), label);
    let after = h.save().unwrap();
    assert_ne!(before, after, "{label} changed nothing");
    h.app.undo();
    assert_eq!(h.save().unwrap(), before, "undo of {label} to the byte");
    h.app.redo();
    assert_eq!(h.save().unwrap(), after, "redo of {label}");
}

/// The pair: the sample two-sided with `o1` copied to the bottom, the
/// copy's id.
fn pair(depth: Depth) -> (Harness, OperationId) {
    let mut h = Harness::from_project(sample(true, Some(depth)));
    h.run(Command::CopyToOtherSide {
        id: id("o1"),
        linked: true,
    })
    .unwrap();
    let new = h.app.project().operations.last().unwrap().id().clone();
    (h, new)
}

/// Capability 190, acceptance 220: *Copy to the other side* makes the
/// twin at the end of the bottom's list, same name, with the side switch
/// left on the top, in one undo step.
#[test]
fn copy_to_the_other_side_is_one_step() {
    let mut h = Harness::from_project(sample(true, Some(Depth::Mm(5.0))));
    let strings = Strings::english();
    let menu = twins::menu(h.app.project(), &strings, &id("o1"));
    let copy = menu.copy.clone().expect("offered");
    assert_eq!(copy.label, "Copy to the other side");
    assert!(copy.refused.is_none());
    assert!(menu.unlink.is_none() && menu.delete_both.is_none());
    one_step(
        &mut h,
        copy.command.unwrap(),
        "Copy “Cut out” to the other side",
    );
    let p = h.app.project();
    let new = p.operations.last().unwrap();
    assert_eq!(new.face(), Face::Bottom);
    assert_eq!(new.name(), get(p, "o1").name());
    assert_eq!(new.twin(), Some(&id("o1")));
    assert_eq!(get(p, "o1").twin(), Some(new.id()));
    // The editor shows the side shown: the original stays open, its
    // strip naming the twin, and the side switch stays.
    assert_eq!(h.app.face(), Face::Top, "the side switch stays");
    assert_ne!(h.app.editing(), Some(new.id()));
}

/// Capability 195, acceptance 226: a Through Profile's item reads *…, to
/// the middle* and makes both To the middle in its one step.
#[test]
fn copy_of_a_through_profile_goes_to_the_middle() {
    let mut h = Harness::from_project(sample(true, Some(Depth::Through)));
    let strings = Strings::english();
    let copy = twins::menu(h.app.project(), &strings, &id("o1"))
        .copy
        .unwrap();
    assert_eq!(copy.label, "Copy to the other side, to the middle");
    one_step(
        &mut h,
        copy.command.unwrap(),
        "Copy “Cut out” to the other side",
    );
    for op in &h.app.project().operations {
        assert_eq!(op.depth(), Some(Depth::Middle), "{}", op.name());
    }
}

/// Capabilities 190 and 191: nothing in a one-sided project; a refused
/// kind's item is disabled with the reason and has no *Link to…*; a
/// twin offers *Unlink* and *Delete both* in place of the copy.
#[test]
fn the_menu_offers_and_refuses() {
    let strings = Strings::english();
    let one = sample(false, Some(Depth::Mm(5.0)));
    assert_eq!(
        twins::menu(&one, &strings, &id("o1")),
        twins::TwinMenu::default()
    );

    let mut p = sample(true, Some(Depth::Mm(5.0)));
    let mut carve = sample_v_carve();
    carve.id = id("v1");
    p.operations.push(Operation::VCarve(carve));
    let menu = twins::menu(&p, &strings, &id("v1"));
    let copy = menu.copy.unwrap();
    assert!(copy.command.is_none());
    assert!(
        copy.refused.as_deref().unwrap().contains("V-Carve"),
        "{:?}",
        copy.refused
    );
    assert!(menu.link.is_none(), "no Link to… for a refused kind");

    let (h, new) = pair(Depth::Mm(5.0));
    for of in [id("o1"), new] {
        let menu = twins::menu(h.app.project(), &strings, &of);
        assert!(menu.copy.is_none() && menu.link.is_none());
        assert_eq!(menu.unlink.unwrap().label, "Unlink");
        assert_eq!(menu.delete_both.unwrap().label, "Delete both");
    }
}

/// Capability 192, acceptance 222: *Link to…* lists the other side's
/// operations of the kind, each with what linking changes on it; the
/// invoked one's settings win, in one step; one already linked is
/// listed disabled with its reason.
#[test]
fn link_to_lists_what_changes() {
    let mut p = sample(true, Some(Depth::Mm(5.0)));
    let mut bottom = get(&p, "o1")
        .clone()
        .with_id(id("o7"))
        .with_face(Face::Bottom);
    if let Operation::Profile(o) = &mut bottom {
        o.name = "Back cut".into();
        o.depth = Some(Depth::Mm(4.0));
    }
    p.operations.push(bottom);
    let strings = Strings::english();
    let mut h = Harness::from_project(p);
    let items = twins::menu(h.app.project(), &strings, &id("o1"))
        .link
        .unwrap();
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].label, "Back cut (bottom)");
    assert_eq!(items[0].line.as_deref(), Some("Changes 1 setting: depth"));
    assert!(items[0].refused.is_none());
    one_step(
        &mut h,
        items[0].command.clone().unwrap(),
        "Link “Back cut” to “Cut out”",
    );
    let p = h.app.project();
    assert_eq!(get(p, "o7").depth(), Some(Depth::Mm(5.0)), "o1's wins");
    assert_eq!(get(p, "o7").name(), "Back cut", "its own name stays");
    assert_eq!(get(p, "o7").twin(), Some(&id("o1")));

    // Once linked, a third operation on the top lists Back cut
    // disabled, linked.
    let mut q = p.clone();
    q.operations
        .push(get(p, "o1").clone().with_id(id("o8")).with_twin(None));
    let items = twins::menu(&q, &strings, &id("o8")).link.unwrap();
    assert_eq!(items.len(), 1);
    assert!(items[0].command.is_none());
    assert!(
        items[0]
            .refused
            .as_deref()
            .unwrap()
            .contains("unlink it first"),
        "{:?}",
        items[0].refused
    );
}

/// Capability 192, acceptance 222: *Unlink* keeps both, unlinked;
/// *Delete both* removes both; Delete leaves the other unlinked; each
/// one step.
#[test]
fn unlink_delete_both_and_delete() {
    let (mut h, new) = pair(Depth::Mm(5.0));
    one_step(&mut h, Command::Unlink(new.clone()), "Unlink “Cut out”");
    assert!(
        h.app
            .project()
            .operations
            .iter()
            .all(|o| o.twin().is_none())
    );
    h.app.undo();
    one_step(
        &mut h,
        Command::DeleteBoth(id("o1")),
        "Delete “Cut out” and the other twin",
    );
    assert!(h.app.project().operations.is_empty());
    h.app.undo();
    h.run(Command::DeleteOperation(new)).unwrap();
    assert_eq!(get(h.app.project(), "o1").twin(), None);
}

/// Capability 192, acceptance 221: an edit of either twin's shared
/// setting is made to both in one step; an own one to one.
#[test]
fn an_edit_of_either_is_made_to_both() {
    let (mut h, new) = pair(Depth::Mm(5.0));
    let mut edited = get(h.app.project(), new.as_str()).clone();
    if let Operation::Profile(o) = &mut edited {
        o.step_down_mm = Some(1.5);
        o.name = "Underside".into();
    }
    h.run(Command::UpdateOperation(edited)).unwrap();
    let p = h.app.project();
    for of in ["o1", new.as_str()] {
        let Operation::Profile(o) = get(p, of) else {
            panic!("a Profile")
        };
        assert_eq!(o.step_down_mm, Some(1.5), "{of}");
    }
    assert_eq!(get(p, "o1").name(), "Cut out", "the name is its own");
    h.app.undo();
    let Operation::Profile(o) = get(h.app.project(), "o1") else {
        panic!("a Profile")
    };
    assert_eq!(o.step_down_mm, None, "one undo step");
}

/// Capability 193: the row's mark names the twin and its side; the
/// editor's strip says what is shared.
#[test]
fn the_mark_and_the_strip() {
    let (h, new) = pair(Depth::Mm(5.0));
    let strings = Strings::english();
    let p = h.app.project();
    let mark = twins::mark(p, &strings, &id("o1")).unwrap();
    assert_eq!(mark.twin, new);
    assert_eq!(mark.twin_face, Face::Bottom);
    assert_eq!(mark.side, "bottom");
    assert_eq!(mark.hover, "Twin of “Cut out” on the bottom side");
    assert_eq!(
        twins::strip(p, &strings, &new).unwrap(),
        "Twin of “Cut out” on the top side. Changes here change both, \
         except the name, on/off, list place and tabs."
    );
    let one = sample(true, Some(Depth::Mm(5.0)));
    assert!(twins::mark(&one, &strings, &id("o1")).is_none());
    assert!(twins::strip(&one, &strings, &id("o1")).is_none());
}

/// Capability 194, acceptance 223: twins whose shared settings differ
/// offer **Unlink**, **Take the top's** and **Take the bottom's** in
/// place; each leaves no twin Problem.
#[test]
fn differing_twins_offer_take_the_tops_and_the_bottoms() {
    let (h, new) = pair(Depth::Mm(5.0));
    let mut p = h.app.project().clone();
    for op in &mut p.operations {
        if op.id() == &new
            && let Operation::Profile(o) = op
        {
            o.depth = Some(Depth::Mm(4.0));
        }
    }
    let mut h = Harness::from_project(p);
    h.generate();
    let strings = Strings::english();
    let fix = twins::fix(
        h.app.project(),
        &strings,
        h.warnings(),
        get(h.app.project(), "o1"),
    )
    .expect("a fix");
    assert!(
        fix.lines.iter().any(|l| l.contains("differ in Depth")),
        "{:?}",
        fix.lines
    );
    let labels: Vec<&str> = fix.actions.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(labels, ["Unlink", "Take the top's", "Take the bottom's"]);
    for (label, command) in fix.actions {
        let before = h.save().unwrap();
        h.run(command).unwrap();
        let problems = dc_project::validate(h.app.project());
        assert!(
            !problems.iter().any(|p| p.code().starts_with("twin_")),
            "{label}: {problems:?}"
        );
        h.app.undo();
        assert_eq!(h.save().unwrap(), before);
    }
    let taken = {
        let fix = twins::fix(h.app.project(), &strings, &[], get(h.app.project(), "o1")).unwrap();
        fix.actions[2].1.clone()
    };
    h.run(taken).unwrap();
    assert_eq!(get(h.app.project(), "o1").depth(), Some(Depth::Mm(4.0)));
}

/// Capability 194: a broken link (here a twin that names no operation)
/// offers **Unlink** alone, which ends it.
#[test]
fn a_broken_link_offers_unlink() {
    let mut p = sample(true, Some(Depth::Mm(5.0)));
    p.operations[0] = p.operations[0].clone().with_twin(Some(id("op9")));
    let strings = Strings::english();
    let fix = twins::fix(&p, &strings, &[], &p.operations[0]).unwrap();
    assert_eq!(fix.actions.len(), 1);
    assert_eq!(fix.actions[0].0, "Unlink");
    let mut h = Harness::from_project(p);
    h.run(fix.actions[0].1.clone()).unwrap();
    let problems = dc_project::validate(h.app.project());
    assert!(
        !problems.iter().any(|p| p.code().starts_with("twin_")),
        "{problems:?}"
    );
    // A pair that agrees has nothing to fix.
    let (h, _) = pair(Depth::Mm(5.0));
    assert!(twins::fix(h.app.project(), &strings, &[], get(h.app.project(), "o1")).is_none());
}

/// Capability 190: the note over the list, while a top-side surface
/// operation has no twin, and **Add twins** in one step; the note's
/// close button is the app's for the session.
#[test]
fn the_add_twins_note() {
    let mut p = sample(true, Some(Depth::Mm(5.0)));
    p.operations
        .push(Operation::SurfaceRough(sample_surface_rough()));
    let strings = Strings::english();
    assert_eq!(
        twins::add_twins_note(&p, &strings).as_deref(),
        Some("1 surface operation has no twin on the bottom side")
    );
    let mut one = p.clone();
    one.stock.sides = Sides::One;
    assert!(twins::add_twins_note(&one, &strings).is_none());
    let mut h = Harness::from_project(p);
    one_step(&mut h, Command::AddTwins, "Add twins");
    assert!(twins::add_twins_note(h.app.project(), &strings).is_none());
    let twin = h.app.project().operations.last().unwrap();
    assert_eq!(twin.face(), Face::Bottom);
    assert_eq!(twin.twin(), Some(&id("o2")));

    assert!(!h.app.add_twins_dismissed());
    h.app.dismiss_add_twins();
    assert!(h.app.add_twins_dismissed());
}

/// Capability 190: *on both sides* in Add, for the surface kinds of a
/// two-sided project, adds the operation and its twin in one step.
#[test]
fn on_both_sides_adds_a_pair() {
    let p = sample(true, Some(Depth::Mm(5.0)));
    assert_eq!(
        twins::both_sides_kinds(
            &p,
            &[Kind::Profile, Kind::SurfaceRough, Kind::SurfaceFinish]
        ),
        [Kind::SurfaceRough, Kind::SurfaceFinish]
    );
    let mut one = p.clone();
    one.stock.sides = Sides::One;
    assert!(twins::both_sides_kinds(&one, &[Kind::SurfaceRough]).is_empty());

    let mut h = Harness::from_project(p);
    let mut rough = sample_surface_rough();
    rough.targets.clear();
    one_step(
        &mut h,
        Command::AddOnBothSides(Box::new(Operation::SurfaceRough(rough))),
        "Add “Rough” on both sides",
    );
    let p = h.app.project();
    let top = get(p, "o2");
    let twin = p.operations.last().unwrap();
    assert_eq!(top.face(), Face::Top);
    assert_eq!(twin.face(), Face::Bottom);
    assert_eq!(twin.twin(), Some(top.id()));
    assert_eq!(top.twin(), Some(twin.id()));
}

/// Capability 193: the Design Tree's hover names each operation with its
/// side in a two-sided project.
#[test]
fn the_tree_names_the_side() {
    let (h, new) = pair(Depth::Mm(5.0));
    let strings = Strings::english();
    let p = h.app.project();
    assert_eq!(
        twins::listed_name(p, &strings, get(p, "o1")),
        "Cut out (top)"
    );
    assert_eq!(
        twins::listed_name(p, &strings, get(p, new.as_str())),
        "Cut out (bottom)"
    );
    let one = sample(false, Some(Depth::Mm(5.0)));
    assert_eq!(
        twins::listed_name(&one, &strings, get(&one, "o1")),
        "Cut out"
    );
}

/// Capability 195: the empty depth field of a two-sided project offers
/// To the middle first, then Through; one-sided, Through alone; a set
/// depth, nothing.
#[test]
fn the_empty_depth_offers_the_middle_first() {
    use depth::Choice;
    let two = sample(true, None);
    assert_eq!(
        depth::offers(&two, &two.operations[0]),
        [Choice::Middle, Choice::Through]
    );
    let one = sample(false, None);
    assert_eq!(depth::offers(&one, &one.operations[0]), [Choice::Through]);
    let set = sample(true, Some(Depth::Mm(5.0)));
    assert!(depth::offers(&set, &set.operations[0]).is_empty());
}
