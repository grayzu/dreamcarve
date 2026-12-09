// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A model's tabs in the window (two-sided functional spec, capability
//! 163; the maintainer's report of 2026-12-09: "How do I add tabs to my
//! two sided 3d model? I am not seeing an option in the UI", and "Tabs
//! placed on double sided carves don't show in design panel"), driven
//! through the accessibility tree on egui's CPU harness: the **Tabs**
//! group in a model's Properties (*Place tabs*, *Count* with *Add
//! evenly*, *Clear tabs*, and a count the outline is too short for said
//! at the field); the model's tabs in the Design Tree, a click there
//! selecting the tab the Viewport selects, and Delete; the **Tab Tool**
//! in the Viewport's tool strip. A one-sided project shows none of it.
//! The model under it is `dc-app`'s `tests/model_tabs_evenly.rs`.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use std::path::{Path, PathBuf};

use common::{
    QueuedDialogs, copy_fixture, go_to, harness, options, run_or_settle, scratch, settle,
};
use dc_app::{Command, Selection, Tool};
use dc_project::{InstanceId, OperationId};
use dreamcarve_app::Shell;
use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

type H = Harness<'static, Shell>;

/// The committed two-sided fixture in `dir` with only its ball (a square
/// on its corner, 56.6 mm round), no alignment hole and no model tab: a
/// rough and a finish a side.
fn untabbed_ball(dir: &Path) -> PathBuf {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../dc-project/tests/fixtures/dcv/v33/two-sided.dcv");
    let mut project = dc_project::load(&std::fs::read(fixture).unwrap())
        .unwrap()
        .project;
    for command in [
        Command::DeleteInstances(
            ["i2", "i3", "i4", "i5"]
                .into_iter()
                .map(InstanceId::new)
                .collect(),
        ),
        Command::DeleteOperation(OperationId::new("o1")),
    ] {
        project = command.apply(&project).unwrap();
    }
    project.model_tabs.clear();
    let path = dir.join("two-sided.dcv");
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    path
}

/// The window on `project`, settled, on the Design step.
fn window(dir: &Path, project: PathBuf) -> H {
    let dialogs = QueuedDialogs::default();
    let mut h = harness(
        options(&dir.join("config"), Some(project), &dialogs),
        1440.0,
        1000.0,
    );
    settle(&mut h);
    go_to(&mut h, "Design");
    settle(&mut h);
    h
}

fn says(h: &H, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

/// Types `text` over what the text field named `label` holds, and Enter.
fn type_in(h: &mut H, label: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, label).focus();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.event(egui::Event::Text(text.to_owned()));
    h.run();
    h.key_press(egui::Key::Enter);
    run_or_settle(h);
}

fn ball() -> InstanceId {
    InstanceId::new("i1")
}

fn select_ball(h: &mut H) {
    h.state_mut()
        .app_mut()
        .select(Selection::Instances(vec![ball()]));
    settle(h);
}

fn button_enabled(h: &H, label: &str) -> bool {
    !h.get_by_role_and_label(Role::Button, label)
        .accesskit_node()
        .is_disabled()
}

/// The ball's Properties have **Tabs**: none yet, the count 4, which the
/// ball is too short for at the default width, said at the field with
/// how many fit and *Add evenly* off; 2 typed, *Add evenly* adds two
/// tabs, one undo step; *Clear tabs* deletes them, one undo step.
#[test]
fn a_models_properties_have_its_tabs() {
    let dir = scratch("model-tabs-properties");
    let mut h = window(&dir, untabbed_ball(&dir));
    select_ball(&mut h);
    assert!(says(&h, "No tabs yet"), "how many tabs it has");
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, "Count")
            .value()
            .unwrap_or_default(),
        "4"
    );
    assert!(
        says(&h, "too short for 4 tabs this wide"),
        "the problem at the field"
    );
    assert!(says(&h, "2 fit"));
    assert!(!button_enabled(&h, "Add evenly"));
    assert!(!button_enabled(&h, "Clear tabs"), "no tab to clear");

    type_in(&mut h, "Count", "2");
    assert!(!says(&h, "too short"), "2 fit");
    assert!(button_enabled(&h, "Add evenly"));
    h.get_by_role_and_label(Role::Button, "Add evenly").click();
    run_or_settle(&mut h);
    settle(&mut h);
    let app = h.state().app();
    assert_eq!(app.project().model_tabs.len(), 2);
    assert_eq!(app.undo_label(), Some("Add 2 tabs evenly round “Ball 1”"));
    assert_eq!(app.selection(), &Selection::Instances(vec![ball()]));
    assert!(says(&h, "2 tabs"));

    h.get_by_role_and_label(Role::Button, "Clear tabs").click();
    run_or_settle(&mut h);
    settle(&mut h);
    assert!(h.state().app().project().model_tabs.is_empty());
    assert_eq!(
        h.state().app().undo_label(),
        Some("Clear the tabs of “Ball 1”")
    );
    assert!(says(&h, "No tabs yet"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// *Place tabs* in the ball's Properties selects it and arms the Tab
/// tool on the Design step.
#[test]
fn place_tabs_arms_the_tab_tool_on_the_model() {
    let dir = scratch("model-tabs-place");
    let mut h = window(&dir, untabbed_ball(&dir));
    select_ball(&mut h);
    h.get_by_role_and_label(Role::Button, "Place tabs").click();
    run_or_settle(&mut h);
    assert_eq!(h.state().app().tool(), Tool::Tab);
    assert_eq!(
        h.state().app().selection(),
        &Selection::Instances(vec![ball()])
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The ball's tabs are in the Design Tree, under the Tabs section on the
/// ball's row, each with its point; a click on one selects it, as a
/// click on its mark on the Viewport does, and shows its Properties;
/// Delete deletes it.
#[test]
fn a_models_tabs_are_listed_in_the_design_tree() {
    let dir = scratch("model-tabs-tree");
    let mut h = window(&dir, untabbed_ball(&dir));
    select_ball(&mut h);
    type_in(&mut h, "Count", "2");
    h.get_by_role_and_label(Role::Button, "Add evenly").click();
    run_or_settle(&mut h);
    settle(&mut h);
    assert!(
        h.query_by_role_and_label(Role::TreeItem, "Ball 1 · 2 tabs")
            .is_some(),
        "the ball's row of tabs"
    );
    let ids: Vec<_> = h
        .state()
        .app()
        .project()
        .model_tabs
        .iter()
        .map(|t| t.id.clone())
        .collect();
    let first = ids[0].clone();
    let item = h
        .query_all_by_role(Role::TreeItem)
        .find(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with(&format!("{first}  (")))
        })
        .unwrap_or_else(|| panic!("a row for {first}"));
    item.click();
    run_or_settle(&mut h);
    settle(&mut h);
    assert_eq!(
        h.state().app().selection(),
        &Selection::Tabs(vec![first.clone()])
    );
    assert!(h.query_by_label(&format!("Properties · {first}")).is_some());
    h.key_press(egui::Key::Delete);
    run_or_settle(&mut h);
    settle(&mut h);
    let left: Vec<_> = h
        .state()
        .app()
        .project()
        .model_tabs
        .iter()
        .map(|t| t.id.clone())
        .collect();
    assert_eq!(left, ids[1..]);
    assert_eq!(h.state().app().undo_label(), Some("Delete tab"));
    assert!(
        h.query_by_role_and_label(Role::TreeItem, "Ball 1 · 1 tab")
            .is_some()
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// In a two-sided project the Viewport's tool strip has the **Tab Tool**,
/// which arms it.
#[test]
fn the_tab_tool_is_in_the_tool_strip_with_two_sides() {
    let dir = scratch("model-tabs-strip");
    let mut h = window(&dir, untabbed_ball(&dir));
    h.get_by_role_and_label(Role::Button, "Tab Tool").click();
    run_or_settle(&mut h);
    assert_eq!(h.state().app().tool(), Tool::Tab);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A one-sided project shows none of it: no Tab Tool in the strip, and
/// no Tabs group in a shape's Properties.
#[test]
fn a_one_sided_project_has_no_model_tab_controls() {
    let dir = scratch("model-tabs-one-sided");
    let path = copy_fixture("plaque.dcv", &dir);
    let mut h = window(&dir, path);
    assert!(
        h.query_by_role_and_label(Role::Button, "Tab Tool")
            .is_none()
    );
    let first = h.state().app().project().instances[0].id.clone();
    h.state_mut()
        .app_mut()
        .select(Selection::Instances(vec![first]));
    settle(&mut h);
    assert!(
        h.query_by_role_and_label(Role::Button, "Add evenly")
            .is_none()
    );
    assert!(
        h.query_by_role_and_label(Role::Button, "Clear tabs")
            .is_none()
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
