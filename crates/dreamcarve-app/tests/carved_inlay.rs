// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Carved-inlay addendum, slice 58 (capability 213, acceptance 239):
//! *On the model's surface* in the window, driven through the
//! accessibility tree on egui's CPU harness. An Inlay's switch turns it
//! on with the model under its design and the defaults, in one undo
//! step; its rows (Raise, Surface margin, Clean-up pass, Flush up) then
//! show, each edit one undo step, and off again writes `null`. With one
//! model in the project its models are implied; with two, a list names
//! them. A V-Carve has the switch and the models only. In the
//! Operations list a *Glue-up* divider follows an Inlay on the surface.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use std::path::{Path, PathBuf};

use common::{QueuedDialogs, go_to, harness, open_operation, options, scratch, settle};
use dc_app::Strings;
use dc_app::operations::{Kind, new_operation};
use dc_project::{InlaySurface, InstanceId, Operation, OperationId};
use dreamcarve_app::Shell;
use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

type H = Harness<'static, Shell>;

/// The surface job ([`common::surface_job`]) with an Inlay `inlay` and a
/// V-Carve `carve` of the `island` (over the relief), and, when
/// `second`, a second instance of the relief's model 200 mm off to the
/// right, under no design: written into `dir`.
fn job(dir: &Path, second: bool) -> PathBuf {
    let path = common::surface_job(dir);
    let mut project = dc_project::load(&std::fs::read(&path).unwrap())
        .unwrap()
        .project;
    let island = [InstanceId::new("island")];
    let strings = Strings::english();
    for (kind, id, name) in [
        (Kind::Inlay, "inlay", "Star inlay"),
        (Kind::VCarve, "carve", "Island carve"),
    ] {
        let mut op = new_operation(&project, &strings, kind, &island).unwrap();
        match &mut op {
            Operation::Inlay(inlay) => {
                inlay.id = OperationId::new(id);
                inlay.name = name.to_owned();
            }
            Operation::VCarve(carve) => {
                carve.id = OperationId::new(id);
                carve.name = name.to_owned();
            }
            _ => unreachable!(),
        }
        project.operations.push(op);
    }
    if second {
        let mut other = project
            .instances
            .iter()
            .find(|i| i.id.as_str() == "i1")
            .unwrap()
            .clone();
        other.id = InstanceId::new("i2");
        other.name = "relief far".to_owned();
        other.transform = other
            .transform
            .then(dc_geometry::Transform::translate(200.0, 0.0));
        project.instances.push(other);
    }
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    path
}

/// The window on [`job`], its operation `name` open with every group of
/// its editor open.
fn window(name: &str, second: bool, op: &str) -> H {
    let dir = scratch(name);
    let dialogs = QueuedDialogs::default();
    let mut h = harness(
        options(&dir.join("config"), Some(job(&dir, second)), &dialogs),
        1280.0,
        1600.0,
    );
    settle(&mut h);
    go_to(&mut h, "Operations");
    open_operation(&mut h, op);
    let sections = &mut h.state_mut().app_mut().prefs_mut().sections;
    for kind in [
        dc_app::operations::Kind::Inlay,
        dc_app::operations::Kind::VCarve,
    ] {
        for group in dc_app::editor::Group::ALL {
            sections.insert(group.section(kind), true);
        }
    }
    h.run();
    settle(&mut h);
    h
}

/// Operation `id` of the window's project.
fn operation(h: &H, id: &str) -> Operation {
    h.state()
        .app()
        .project()
        .operations
        .iter()
        .find(|o| o.id().as_str() == id)
        .unwrap()
        .clone()
}

/// The Inlay's surface.
fn surface(h: &H) -> Option<InlaySurface> {
    match operation(h, "inlay") {
        Operation::Inlay(inlay) => inlay.surface,
        other => panic!("not an Inlay: {other:?}"),
    }
}

/// The V-Carve's models.
fn carve_models(h: &H) -> Vec<String> {
    match operation(h, "carve") {
        Operation::VCarve(carve) => carve
            .surface_models
            .iter()
            .map(|m| m.as_str().to_owned())
            .collect(),
        other => panic!("not a V-Carve: {other:?}"),
    }
}

fn undo_steps(h: &H) -> usize {
    h.state().app().history().undo_labels().count()
}

/// Clicks the switch `label`.
fn switch(h: &mut H, label: &str) {
    h.get_by_role_and_label(Role::Switch, label).click();
    h.run();
    settle(h);
}

/// Types `text` over what the field `label` holds, and leaves it.
fn type_in(h: &mut H, label: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, label).focus();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.event(egui::Event::Text(text.to_owned()));
    h.run();
    h.key_press(egui::Key::Tab);
    h.run();
    settle(h);
}

/// Whether a node whose label holds `text` is in the window.
fn shows(h: &H, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

/// Capability 213: an Inlay's *On the model's surface* is off, its rows
/// hidden; on, it names the one model and writes Raise 6 mm, no margin,
/// no clean-up and Flush up on, in one undo step, and with one model
/// there is no list of models; then Raise typed, the clean-up pass
/// switched on and typed, and Flush up ticked off (the flush-up taken
/// away) and on again, each one step; off again writes `null` and hides
/// the rows.
#[test]
fn an_inlays_surface_is_a_group_of_its_own() {
    let mut h = window("carved_inlay_group", false, "Star inlay");
    assert!(surface(&h).is_none());
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Raise")
            .is_none()
    );
    let steps = undo_steps(&h);
    switch(&mut h, "On the model's surface");
    let on = surface(&h).expect("turned on");
    assert_eq!(on.models, [InstanceId::new("i1")]);
    assert_eq!(on.raise_mm, InlaySurface::RAISE_MM);
    assert_eq!(on.margin_mm, None);
    assert_eq!(on.clean_up_mm, None);
    assert!(on.flush_up);
    assert_eq!(undo_steps(&h), steps + 1);
    assert!(
        h.query_by_role_and_label(Role::ComboBox, "Models")
            .is_none(),
        "one model is implied"
    );

    type_in(&mut h, "Raise", "8");
    assert_eq!(surface(&h).unwrap().raise_mm, 8.0);
    assert_eq!(undo_steps(&h), steps + 2);

    assert!(
        h.query_by_role_and_label(Role::Switch, "Surface margin")
            .is_some()
    );
    switch(&mut h, "Clean-up pass");
    type_in(&mut h, "Clean-up pass", "0.5");
    assert_eq!(surface(&h).unwrap().clean_up_mm, Some(0.5));
    assert_eq!(undo_steps(&h), steps + 3);

    h.get_by_role_and_label(Role::CheckBox, "Flush up").click();
    h.run();
    settle(&mut h);
    assert!(!surface(&h).unwrap().flush_up);
    assert_eq!(undo_steps(&h), steps + 4);
    h.get_by_role_and_label(Role::CheckBox, "Flush up").click();
    h.run();
    settle(&mut h);
    assert!(surface(&h).unwrap().flush_up);
    assert_eq!(undo_steps(&h), steps + 5);

    switch(&mut h, "On the model's surface");
    assert!(surface(&h).is_none());
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Raise")
            .is_none()
    );
    assert_eq!(undo_steps(&h), steps + 6);
}

/// Capability 205 with two models: turning the surface on names the
/// model under the design and not the one off to the side, and the list
/// of models is shown; ticking the other in is one undo step.
#[test]
fn with_two_models_the_list_names_the_one_under_the_design() {
    let mut h = window("carved_inlay_models", true, "Star inlay");
    switch(&mut h, "On the model's surface");
    assert_eq!(surface(&h).unwrap().models, [InstanceId::new("i1")]);
    let steps = undo_steps(&h);
    h.get_by_role_and_label(Role::ComboBox, "Models").click();
    h.run();
    h.get_by_role_and_label(Role::CheckBox, "relief far")
        .click();
    h.run();
    settle(&mut h);
    assert_eq!(
        surface(&h).unwrap().models,
        [InstanceId::new("i1"), InstanceId::new("i2")]
    );
    assert_eq!(undo_steps(&h), steps + 1);
}

/// Capability 213: a V-Carve has the switch and the models only: on, it
/// names the model under its design in one step, and none of the
/// Inlay's rows show; off, none. With two models the list is under the
/// switch.
#[test]
fn a_v_carve_has_the_switch_and_the_models() {
    let mut h = window("carved_inlay_vcarve", true, "Island carve");
    assert!(carve_models(&h).is_empty());
    let steps = undo_steps(&h);
    switch(&mut h, "On the model's surface");
    assert_eq!(carve_models(&h), ["i1"]);
    assert_eq!(undo_steps(&h), steps + 1);
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Raise")
            .is_none()
    );
    assert!(
        h.query_by_role_and_label(Role::ComboBox, "Models")
            .is_some()
    );
    switch(&mut h, "On the model's surface");
    assert!(carve_models(&h).is_empty());
    assert_eq!(undo_steps(&h), steps + 2);
}

/// Capability 213: in the Operations list a *Glue-up* divider follows
/// an Inlay on the model's surface, and only while it is on it.
#[test]
fn a_glue_up_divider_follows_an_inlay_on_the_surface() {
    let mut h = window("carved_inlay_divider", false, "Star inlay");
    assert!(!shows(&h, "Glue-up:"));
    switch(&mut h, "On the model's surface");
    assert!(shows(&h, "Glue-up:"), "the divider after the Inlay");
    switch(&mut h, "On the model's surface");
    assert!(!shows(&h, "Glue-up:"));
}
