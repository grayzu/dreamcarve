// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Twins and depths from the stock in the window, slice 49
//! (`docs/specs/phase-7/twins-and-through.md`, capabilities 190 and
//! 192–198, acceptance 226, 227 and 229; design addendum, "The window"
//! and "Test plan"): driven through the accessibility tree on egui's
//! CPU harness. A row's *Copy to the other side*, its link glyph and
//! the editor's strip with **Go to twin** and **Unlink**; *Link to…*
//! with what it changes, and *Delete both*; the *Add twins* note and
//! its close button; *on both sides* in Add; the depth field's ⋯ menu
//! with and without *To the middle*, its muted prefix, and what the
//! empty field offers; and the Stock step's list of the operations a
//! thickness change left short. The model under these is `dc-app`'s
//! `tests/twins.rs` and `tests/depth_field.rs`.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use std::path::{Path, PathBuf};

use common::{copy_fixture, go_to, harness, open_operation, options, run_or_settle, scratch, settle};
use dc_app::Command;
use dc_project::{Depth, Face, Flip, Operation, OperationId, Sides};
use dreamcarve_app::Shell;
use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

type H = Harness<'static, Shell>;

/// The plaque in `dir`, two-sided when `two` with its *Square recess*
/// Pocket (`op2`) and its *Screw holes* Bore (`op3`) on the bottom side.
fn plaque(dir: &Path, two: bool) -> PathBuf {
    let path = copy_fixture("plaque.dcv", dir);
    if !two {
        return path;
    }
    let mut project = dc_project::load(&std::fs::read(&path).unwrap())
        .unwrap()
        .project;
    for command in [
        Command::SetSides(Sides::Two {
            flip: Flip::LeftToRight,
        }),
        Command::MoveOperationToSide {
            id: OperationId::new("op2"),
            side: Face::Bottom,
        },
        Command::MoveOperationToSide {
            id: OperationId::new("op3"),
            side: Face::Bottom,
        },
    ] {
        project = command.apply(&project).unwrap();
    }
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    path
}

/// The window on `project`, settled.
fn window(dir: &Path, project: PathBuf) -> H {
    let dialogs = common::QueuedDialogs::default();
    let mut h = harness(
        options(&dir.join("config"), Some(project), &dialogs),
        1440.0,
        1000.0,
    );
    settle(&mut h);
    h
}

fn op(h: &H, id: &str) -> Operation {
    h.state()
        .app()
        .project()
        .operations
        .iter()
        .find(|o| o.id().as_str() == id)
        .unwrap_or_else(|| panic!("no operation {id}"))
        .clone()
}

fn says(h: &H, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

fn rows(h: &H) -> Vec<String> {
    h.query_all_by_role(Role::ListItem)
        .filter_map(|n| n.accesskit_node().label())
        .collect()
}

/// Opens row `name`'s right-click menu.
fn row_menu(h: &mut H, name: &str) {
    h.get_by_role_and_label(Role::ListItem, name)
        .click_secondary();
    h.run();
}

/// Clicks the side switch's `side`.
fn show_side(h: &mut H, side: &str) {
    h.query_all_by_role(Role::RadioButton)
        .find(|n| n.accesskit_node().label().as_deref() == Some(side))
        .unwrap_or_else(|| panic!("no side {side}"))
        .click();
    run_or_settle(h);
}

/// Capabilities 190 and 193, acceptance 229: *Copy to the other side* on
/// a row's menu makes the twin, one undo step; the row's link glyph
/// names the twin and, clicked, turns the side switch and opens it; the
/// editor's strip says what is shared, **Go to twin** comes back, and
/// **Unlink** ends the link.
#[test]
fn copy_the_glyph_and_the_strip() {
    let dir = scratch("twins-copy");
    let mut h = window(&dir, plaque(&dir, true));
    go_to(&mut h, "Operations");
    row_menu(&mut h, "Panel");
    assert!(h.query_by_label("Unlink").is_none());
    h.get_by_label("Copy to the other side").click();
    run_or_settle(&mut h);
    settle(&mut h);
    let twin = op(&h, "op1").twin().cloned().expect("a twin");
    assert_eq!(op(&h, twin.as_str()).face(), Face::Bottom);
    assert_eq!(
        h.state().app().undo_label(),
        Some("Copy “Panel” to the other side")
    );
    assert_eq!(h.state().app().face(), Face::Top, "the switch stays");

    // The row's glyph, and its hover.
    let glyph = "Twin of “Panel” on the bottom side";
    h.get_by_role_and_label(Role::Button, glyph).click();
    run_or_settle(&mut h);
    settle(&mut h);
    assert_eq!(h.state().app().face(), Face::Bottom);
    assert_eq!(h.state().app().editing(), Some(&twin));
    assert!(rows(&h).contains(&"Panel".to_owned()));
    assert!(
        says(
            &h,
            "Twin of “Panel” on the top side. Changes here change both, except the name, on/off, list place and tabs."
        ),
        "the editor's strip"
    );
    h.get_by_role_and_label(Role::Button, "Go to twin").click();
    run_or_settle(&mut h);
    assert_eq!(h.state().app().face(), Face::Top);
    assert_eq!(
        h.state().app().editing(),
        Some(&OperationId::new("op1"))
    );
    h.get_by_role_and_label(Role::Button, "Unlink").click();
    run_or_settle(&mut h);
    assert_eq!(op(&h, "op1").twin(), None);
    assert_eq!(op(&h, twin.as_str()).twin(), None);
    assert_eq!(h.state().app().undo_label(), Some("Unlink “Panel”"));
    assert!(!says(&h, "Twin of"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Capability 192, acceptance 222 and 229: *Link to…* lists the other
/// side's Pockets with what linking changes; the chosen one takes the
/// row's settings in one step; *Delete both* removes the pair.
#[test]
fn link_to_and_delete_both() {
    let dir = scratch("twins-link");
    let mut h = window(&dir, plaque(&dir, true));
    go_to(&mut h, "Operations");
    row_menu(&mut h, "Panel");
    h.get_by_label("Link to…").click();
    h.run();
    let item = h.get_by_label_contains("Square recess (bottom)");
    let _ = item;
    assert!(says(&h, "settings change"), "the count of changes");
    h.get_by_label_contains("Square recess (bottom)").click();
    run_or_settle(&mut h);
    let recess = op(&h, "op2");
    assert_eq!(recess.twin(), Some(&OperationId::new("op1")));
    assert_eq!(recess.name(), "Square recess", "its name stays");
    assert_eq!(recess.depth(), op(&h, "op1").depth(), "Panel's wins");
    assert_eq!(
        h.state().app().undo_label(),
        Some("Link “Square recess” to “Panel”")
    );
    row_menu(&mut h, "Panel");
    assert!(h.query_by_label("Copy to the other side").is_none());
    h.get_by_label("Delete both").click();
    run_or_settle(&mut h);
    let ids: Vec<String> = h
        .state()
        .app()
        .project()
        .operations
        .iter()
        .map(|o| o.id().as_str().to_owned())
        .collect();
    assert!(!ids.contains(&"op1".to_owned()) && !ids.contains(&"op2".to_owned()));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Capability 190, acceptance 229: a two-sided project whose top-side
/// surface operations have no twin shows the note above the list, in
/// place; **Add twins** makes them in one step; the close button hides
/// the note. Add offers *on both sides* for the surface kinds.
#[test]
fn the_add_twins_note_and_on_both_sides() {
    let dir = scratch("twins-note");
    let path = copy_fixture("plaque.dcv", &dir);
    let ball = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../dc-project/tests/fixtures/dcv/v33/two-sided.dcv");
    let mut project = dc_project::load(&std::fs::read(ball).unwrap())
        .unwrap()
        .project;
    // The bottom side's operations go: the top's have no twin.
    project.operations.retain(|o| o.face() == Face::Top);
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    let surfaces = project
        .operations
        .iter()
        .filter(|o| matches!(o, Operation::SurfaceRough(_) | Operation::SurfaceFinish(_)))
        .count();
    assert!(surfaces > 0, "the fixture's top has surface operations");
    let mut h = window(&dir, path);
    go_to(&mut h, "Operations");
    assert!(says(&h, "no twin on the bottom side"), "the note");
    let before = h.state().app().project().operations.len();
    h.get_by_role_and_label(Role::Button, "Add twins").click();
    run_or_settle(&mut h);
    assert_eq!(
        h.state().app().project().operations.len(),
        before + surfaces
    );
    assert_eq!(h.state().app().undo_label(), Some("Add twins"));
    assert!(!says(&h, "no twin on the bottom side"));
    h.state_mut().app_mut().undo();
    run_or_settle(&mut h);
    assert!(says(&h, "no twin on the bottom side"));
    h.get_by_role_and_label(Role::Button, "Close the note").click();
    run_or_settle(&mut h);
    assert!(!says(&h, "no twin on the bottom side"), "closed");

    // Add ▸ Surface Rough on both sides, with the model selected.
    let model = h.state().app().project().instances[0].id.clone();
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![model]));
    h.run();
    let before = h.state().app().project().operations.len();
    h.query_all_by_role(Role::Button)
        .find(|n| n.accesskit_node().label().as_deref() == Some("Add"))
        .unwrap()
        .click();
    h.run();
    h.get_by_role_and_label(Role::MenuItem, "Surface Rough on both sides")
        .click();
    run_or_settle(&mut h);
    let p = h.state().app().project();
    assert_eq!(p.operations.len(), before + 2);
    let twin = p.operations.last().unwrap();
    assert_eq!(twin.face(), Face::Bottom);
    assert!(twin.twin().is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Capability 196, acceptance 229: the depth field's ⋯ menu lists
/// *Depth*, *Through*, *Leave at the bottom* and, two-sided, *To the
/// middle*, each with its line; *Through* sets it, and the field shows
/// the muted *Through ·* in front of the resolved depth.
#[test]
fn the_depth_menu_and_its_prefix() {
    for two in [false, true] {
        let dir = scratch(if two { "twins-depth-two" } else { "twins-depth-one" });
        let mut h = window(&dir, plaque(&dir, two));
        open_operation(&mut h, "Cut out");
        settle(&mut h);
        assert!(!says(&h, "Through ·"));
        h.get_by_role_and_label(Role::Button, "Depth choices").click();
        h.run();
        for choice in ["Depth", "Through", "Leave at the bottom"] {
            assert!(
                h.query_all_by_label(choice).next().is_some(),
                "{choice}"
            );
        }
        assert!(says(&h, "The stock's thickness, and on by the through-cut allowance"));
        assert_eq!(
            h.query_all_by_label("To the middle").next().is_some(),
            two,
            "To the middle, two-sided only"
        );
        h.query_all_by_label("Through")
            .next()
            .unwrap()
            .click();
        run_or_settle(&mut h);
        settle(&mut h);
        assert_eq!(op(&h, "op4").depth(), Some(Depth::Through));
        assert!(says(&h, "Through ·"), "the muted prefix");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// Capability 195: an unset depth of a two-sided project's Profile
/// offers *To the middle* first, then *Through*, beside the field; a
/// click sets it.
#[test]
fn the_empty_depth_offers_the_middle_first() {
    let dir = scratch("twins-empty-depth");
    let path = plaque(&dir, true);
    let mut project = dc_project::load(&std::fs::read(&path).unwrap())
        .unwrap()
        .project;
    for o in &mut project.operations {
        if let Operation::Profile(p) = o {
            p.depth = None;
        }
    }
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    let mut h = window(&dir, path);
    open_operation(&mut h, "Cut out");
    settle(&mut h);
    let offered: Vec<String> = h
        .query_all_by_role(Role::Button)
        .filter_map(|n| n.accesskit_node().label())
        .filter(|l| l == "Set To the middle" || l == "Set Through")
        .collect();
    assert_eq!(offered, ["Set To the middle", "Set Through"]);
    h.get_by_role_and_label(Role::Button, "Set To the middle")
        .click();
    run_or_settle(&mut h);
    assert_eq!(op(&h, "op4").depth(), Some(Depth::Middle));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Capability 198, acceptance 227: after the thickness is raised on the
/// Stock step, the list under it names the Profile that went through
/// and now does not, with **Make it Through**, one undo step.
#[test]
fn the_stock_steps_left_short_list() {
    let dir = scratch("twins-left-short");
    let mut h = window(&dir, plaque(&dir, false));
    go_to(&mut h, "Stock");
    h.get_by_role_and_label(Role::TextInput, "Thickness").focus();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.event(egui::Event::Text("12.7".to_owned()));
    h.run();
    h.key_press(egui::Key::Enter);
    run_or_settle(&mut h);
    settle(&mut h);
    assert!(
        says(&h, "`Cut out` went through at 12.00 mm and now leaves 0.70 mm"),
        "the list"
    );
    h.get_by_role_and_label(Role::Button, "Make it Through")
        .click();
    run_or_settle(&mut h);
    assert_eq!(op(&h, "op4").depth(), Some(Depth::Through));
    assert!(!says(&h, "went through at"));
    std::fs::remove_dir_all(&dir).unwrap();
}
