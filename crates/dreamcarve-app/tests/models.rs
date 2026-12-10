// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 7, slice 7 (`docs/specs/phase-7/design.md`, "Test plan → The
//! window" and "Slices → 7"; functional spec, capabilities 128 to 134
//! and 154, acceptance 194): the window with a model in it, driven
//! through the accessibility tree on egui's CPU harness. The model
//! sheet's units gate; Properties' Size, Top and Turn; the Model layer
//! on Simulate; the shape commands off on a model, with the reason; an
//! undo after adding a model; a dropped picture still a picture; and the
//! start screen's example with a model, which opens and simulates.
//!
//! What a frame looks like is the review pictures'
//! (`tests/review.rs`, `phase7_review`), and a rendered frame's own test
//! below, which is skipped on a machine with no wgpu adapter.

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
    QueuedDialogs, RecordedSources, box_stl, command_key, copy_fixture, fixture, go_to,
    gouged_plaque, harness, options, options_with, scratch, settle, settle_picture, settle_sources,
    wgpu_harness, with_model,
};
use dc_app::Selection;
use dc_project::{InstanceId, MeshUnits, ModelShape};
use dreamcarve_app::{Shell, theme};
use eframe::egui;
use eframe::egui::accesskit::{Role, Toggled};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

type H = Harness<'static, Shell>;

/// A file dropped on the window.
#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

/// Drops `path` on the window and waits for the sheet it opens.
fn drop_file(h: &mut H, path: &Path) {
    h.input_mut()
        .dropped_files
        .push(std::sync::Arc::new(Dropped(path.to_path_buf())));
    settle_picture(h);
}

/// A window on a new project whose stock is 20 mm thick, so a model has
/// a top to stand at.
fn stocked(dir: &Path, dialogs: &QueuedDialogs) -> H {
    let mut h = harness(options(&dir.join("config"), None, dialogs), 1280.0, 900.0);
    let mut stock = h.state().app().project().stock.clone();
    stock.thickness_mm = Some(20.0);
    h.state_mut()
        .app_mut()
        .run(dc_app::Command::SetStock(stock))
        .expect("a thickness");
    h.run();
    h
}

/// A window on the relief example's project, a copy of it in `dir`.
fn relief(dir: &Path, height: f32) -> H {
    let dialogs = QueuedDialogs::default();
    let project = copy_fixture("relief.dcv", dir);
    let mut h = harness(
        options(&dir.join("config"), Some(project), &dialogs),
        1280.0,
        height,
    );
    settle(&mut h);
    // A project with no tool opens on the Tools step: the model is the
    // Design step's.
    go_to(&mut h, "Design");
    h
}

fn id(s: &str) -> InstanceId {
    InstanceId::new(s)
}

fn field_value(h: &H, label: &str) -> String {
    h.get_by_role_and_label(Role::TextInput, label)
        .accesskit_node()
        .value()
        .unwrap_or_default()
}

/// Types `text` over what the field `label` holds and leaves it.
fn type_in(h: &mut H, label: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, label).focus();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.event(egui::Event::Text(text.to_owned()));
    h.run();
    h.key_press(egui::Key::Tab);
    h.run();
}

fn button<'h>(h: &'h H, label: &str) -> egui_kittest::Node<'h> {
    h.query_all_by_role(Role::Button)
        .find(|n| n.accesskit_node().label().as_deref() == Some(label))
        .unwrap_or_else(|| panic!("no button {label}"))
}

/// Draws frames until the models' pictures for the 2D Viewport are made.
fn settle_pictures(h: &mut H) {
    let started = std::time::Instant::now();
    h.step();
    while h.state().model_pictures().1 {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(30),
            "the model's picture never landed"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
        h.step();
    }
    h.run();
}

/// Acceptance 162 and 194, capabilities 128 and 129: *Add model* on the
/// Design step opens the model sheet on the file chosen. An STL does not
/// say what its numbers are: the sheet says so in words, and its button,
/// which says what it adds, is off until Units is chosen. Chosen, it
/// adds the model as one undo step, selected; and an undo takes it away.
#[test]
fn the_sheet_waits_for_units() {
    let dir = scratch("model-sheet-units");
    let dialogs = QueuedDialogs::default();
    let mut h = stocked(&dir, &dialogs);
    assert!(h.query_by_role(Role::Dialog).is_none());
    let steps = h.state().app().history().undo_labels().count();

    dialogs.answer(&fixture("models/cube.stl"));
    button(&h, "Add model").click();
    settle_picture(&mut h);
    assert_eq!(
        dialogs.asked().last().map(String::as_str),
        Some("open_model")
    );
    let sheet = h.get_by_role(Role::Dialog);
    assert!(sheet.query_by_label("Add model to project").is_some());
    assert!(
        sheet.query_by_label_contains("cube.stl").is_some(),
        "the sheet names the file"
    );
    assert!(
        sheet
            .query_by_label("STL · 12 triangles · 1 body · 10 × 10 × 10, no units")
            .is_some(),
        "its facts, in the file's own numbers"
    );
    assert!(
        sheet
            .query_by_label_contains("does not say whether its numbers are millimetres")
            .is_some(),
        "the reason is written under Units"
    );
    let add = sheet.get_by_label("Add 1 model");
    assert!(
        add.accesskit_node().is_disabled(),
        "nothing is added until the units are chosen"
    );
    // Units is a dropdown of five, and none is chosen for the user.
    assert_eq!(
        sheet.get_by_role_and_label(Role::ComboBox, "Units").value(),
        Some("Choose the units".to_owned()),
        "no unit is chosen for the user"
    );
    // Which way is up is asked too, Z until another is chosen.
    assert_eq!(
        sheet
            .get_by_role_and_label(Role::RadioButton, "Z")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    assert!(
        sheet
            .query_by_role_and_label(Role::Switch, "Flip over")
            .is_some()
    );
    assert!(
        sheet.query_by_label("Cancel").is_none(),
        "a sheet has no Cancel"
    );
    assert!(h.state().app().project().models.is_empty());

    // The five units, in a dropdown: an STL may be modelled in any.
    h.get_by_role_and_label(Role::ComboBox, "Units").click();
    h.run();
    for units in ["Millimetres", "Centimetres", "Metres", "Inches", "Feet"] {
        assert!(
            h.query_by_role_and_label(Role::Button, units).is_some(),
            "{units} is offered"
        );
    }
    h.get_by_role_and_label(Role::Button, "Millimetres").click();
    h.run();
    let sheet = h.get_by_role(Role::Dialog);
    assert!(
        sheet
            .query_by_label("STL · 12 triangles · 1 body · 10 × 10 × 10 mm")
            .is_some(),
        "the size reads in the project's units once they are known"
    );
    assert!(
        sheet
            .query_by_label_contains("does not say whether")
            .is_none(),
        "the reason goes with the choice"
    );
    assert!(
        !sheet
            .get_by_label("Add 1 model")
            .accesskit_node()
            .is_disabled()
    );
    // Up follows a click: the sheet's own state, nothing in the project.
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::RadioButton, "Y")
        .click();
    h.run();
    assert_eq!(
        h.state().model_sheet().map(dc_app::import::ModelImport::up),
        Some(dc_project::UpAxis::Y)
    );
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::RadioButton, "Z")
        .click();
    h.run();

    h.get_by_role(Role::Dialog)
        .get_by_label("Add 1 model")
        .click();
    h.run();
    assert!(h.query_by_role(Role::Dialog).is_none(), "the sheet closes");
    let app = h.state().app();
    assert_eq!(app.project().models.len(), 1);
    assert_eq!(app.undo_label(), Some("Add model “cube”"));
    assert_eq!(
        app.history().undo_labels().count(),
        steps + 1,
        "one undo step"
    );
    let placed = app.project().instances.last().unwrap().id.clone();
    assert_eq!(app.selection(), &Selection::Instances(vec![placed]));
    let ModelShape::Mesh(mesh) = &app.project().models[0].shape else {
        panic!("a mesh");
    };
    assert_eq!(mesh.units, MeshUnits::Mm);
    assert_eq!(
        app.project().models[0]
            .source
            .as_ref()
            .map(|source| source.bytes),
        Some(684),
        "where it came from is recorded"
    );
    // The Inspector shows it, and the Viewport draws its picture.
    settle_pictures(&mut h);
    assert_eq!(h.state().model_pictures(), (1, false));
    assert_eq!(field_value(&h, "Size X"), "10");

    // An undo after adding a model removes it.
    command_key(&h, egui::Key::Z);
    h.run();
    assert!(h.state().app().project().models.is_empty());
    assert!(h.state().app().project().instances.is_empty());
    assert_eq!(h.state().model_pictures().0, 0, "and its picture goes");
    std::fs::remove_dir_all(&dir).ok();
}

/// Capabilities 128 and 132, and the rule for a dropped picture: a
/// dropped STL opens the model sheet; a dropped PNG is still a picture,
/// for the Add picture sheet, as it was before there were models, and
/// that sheet's *Add as a model instead…* reads it as heights. The
/// heightmap's sheet asks for a width and the two depths, and guesses
/// none.
#[test]
fn a_dropped_picture_is_a_picture_until_it_is_made_a_model() {
    let dir = scratch("model-sheet-drop");
    let dialogs = QueuedDialogs::default();
    let mut h = stocked(&dir, &dialogs);

    drop_file(&mut h, &fixture("models/cube.stl"));
    assert!(
        h.get_by_role(Role::Dialog)
            .query_by_label("Add model to project")
            .is_some(),
        "a dropped mesh is a model"
    );
    h.get_by_role(Role::Dialog).get_by_label("Close").click();
    h.run();
    assert!(h.query_by_role(Role::Dialog).is_none());
    assert!(h.state().app().project().models.is_empty(), "nothing added");

    drop_file(&mut h, &fixture("models/gradient.png"));
    let sheet = h.get_by_role(Role::Dialog);
    assert!(
        sheet.query_by_label("Add picture to project").is_some(),
        "a dropped picture is a picture"
    );
    assert!(sheet.query_by_label("Add model to project").is_none());
    sheet.get_by_label("Add as a model instead…").click();
    settle_picture(&mut h);
    let sheet = h.get_by_role(Role::Dialog);
    assert!(sheet.query_by_label("Add model to project").is_some());
    assert!(sheet.query_by_label("PNG · 64 × 16 px").is_some());
    assert!(
        sheet.query_all_by_label("Units").next().is_none(),
        "a picture has no units to choose"
    );
    assert!(
        sheet
            .get_by_label("Add 1 model")
            .accesskit_node()
            .is_disabled()
    );
    assert!(
        sheet
            .query_by_label("Type the model's width on the stock")
            .is_some()
    );
    type_in(&mut h, "Width", "80");
    assert_eq!(field_value(&h, "Height"), "20", "the picture's proportions");
    assert_eq!(field_value(&h, "Top"), "0", "the stock top");
    type_in(&mut h, "Depth", "12");
    let sheet = h.get_by_role(Role::Dialog);
    assert!(
        !sheet
            .get_by_label("Add 1 model")
            .accesskit_node()
            .is_disabled()
    );
    // Invert says white is the low end; the depths stay.
    sheet.get_by_label("Invert").click();
    h.run();
    assert_eq!(field_value(&h, "Top"), "0");
    assert_eq!(field_value(&h, "Depth"), "12");
    h.get_by_role(Role::Dialog)
        .get_by_label("Add 1 model")
        .click();
    h.run();
    assert!(h.query_by_role(Role::Dialog).is_none());
    let project = h.state().app().project();
    assert_eq!(project.models.len(), 1);
    assert!(project.bitmaps.is_empty(), "a model, not a picture");
    let ModelShape::Heightmap(heightmap) = &project.models[0].shape else {
        panic!("a heightmap");
    };
    assert!(!heightmap.white_is_high, "inverted: black is the top");
    let placed = project.instances.last().unwrap();
    assert_eq!(
        (placed.z_top_mm, placed.z_bottom_mm),
        (Some(20.0), Some(8.0))
    );
    // Its Properties are a heightmap's: no turn, its depths.
    assert_eq!(field_value(&h, "Width"), "80");
    assert_eq!(field_value(&h, "Depth"), "12");
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Turn X")
            .is_none()
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// Acceptance 164 and 194, capability 131: Properties of a model show
/// its Size along X, Y and Z, its Top with Bottom read back, and its
/// Turn. A typed size scales the whole model while the lock is closed
/// and Z alone once it is opened; Top moves it in Z; a quarter turn and
/// Reset are one step each. The model's Source is slice 14's.
#[test]
fn properties_show_size_top_turn_and_source() {
    let dir = scratch("model-properties");
    let mut h = relief(&dir, 1300.0);
    h.state_mut()
        .app_mut()
        .select(Selection::Instances(vec![id("i1")]));
    h.run();
    assert_eq!(field_value(&h, "Size X"), "60");
    assert_eq!(field_value(&h, "Size Y"), "60");
    assert_eq!(field_value(&h, "Size Z"), "8");
    assert_eq!(field_value(&h, "Top"), "0");
    assert!(
        h.query_by_label("Bottom 8.00 mm below the stock top")
            .is_some()
    );
    assert_eq!(field_value(&h, "Turn X"), "0");
    assert_eq!(field_value(&h, "Turn Y"), "0");
    assert!(
        button(&h, "Reset").accesskit_node().is_disabled(),
        "nothing to reset yet"
    );
    let size = |h: &H| {
        dc_job::model::placement(h.state().app().project(), &id("i1"))
            .unwrap()
            .size_mm
    };

    // Locked together: half the size all round.
    type_in(&mut h, "Size X", "30");
    let [x, y, z] = size(&h);
    assert!((x - 30.0).abs() < 1e-6 && (y - 30.0).abs() < 1e-6 && (z - 4.0).abs() < 1e-6);
    assert_eq!(h.state().app().undo_label(), Some("Resize “relief”"));
    command_key(&h, egui::Key::Z);
    h.run();
    // The lock opened: Z alone, the way a relief is made shallower.
    button(&h, "Scale the model as a whole").click();
    h.run();
    type_in(&mut h, "Size Z", "5");
    let [x, _, z] = size(&h);
    assert!(
        (x - 60.0).abs() < 1e-6 && (z - 5.0).abs() < 1e-6,
        "{x}, {z}"
    );
    assert_eq!(field_value(&h, "Top"), "0", "the top stays where it is");

    type_in(&mut h, "Top", "1.5");
    assert_eq!(h.state().app().undo_label(), Some("Set top of “relief”"));
    assert!(
        h.query_by_label("Bottom 6.50 mm below the stock top")
            .is_some()
    );
    // Raised above the stock: allowed, and Top is marked with the
    // warning, which is in what it is described by.
    type_in(&mut h, "Top", "-1");
    let top = h.get_by_role_and_label(Role::TextInput, "Top");
    assert!(
        top.accesskit_node()
            .description()
            .is_some_and(|said| said.contains("above the stock top")),
        "{:?}",
        top.accesskit_node().description()
    );
    type_in(&mut h, "Top", "0");

    // A quarter turn about X, then Reset.
    button(&h, "Turn X by +90°").click();
    h.run();
    assert_eq!(field_value(&h, "Turn X"), "90");
    assert_eq!(h.state().app().undo_label(), Some("Turn “relief”"));
    button(&h, "Turn Y by −90°").click();
    h.run();
    assert_eq!(field_value(&h, "Turn Y"), "-90");
    button(&h, "Reset").click();
    h.run();
    assert_eq!(field_value(&h, "Turn X"), "0");
    assert_eq!(field_value(&h, "Turn Y"), "0");

    // How it stands can be chosen again: inches, another axis, the flip.
    assert_eq!(
        h.get_by_role_and_label(Role::ComboBox, "Units").value(),
        Some("Millimetres".to_owned())
    );
    h.get_by_role_and_label(Role::Switch, "Flip over").click();
    h.run();
    let ModelShape::Mesh(mesh) = &h.state().app().project().models[0].shape else {
        panic!("a mesh");
    };
    assert!(mesh.flipped);
    assert_eq!(h.state().app().undo_label(), Some("Flip “relief” over"));

    // Source: the example's model records no file, and can be given one.
    assert!(h.query_by_label("Source").is_some());
    assert!(h.query_by_label("No file").is_some());
    assert!(!button(&h, "Relink…").accesskit_node().is_disabled());
    assert!(
        h.query_by_role_and_label(Role::Switch, "Update automatically")
            .is_none(),
        "nothing to follow"
    );
    std::fs::remove_dir_all(&dir).ok();

    // A model read from a file beside the project: its path as recorded,
    // its state, and the file handed to the system only on a click.
    let dir = scratch("model-properties-source");
    let (dialogs, sources) = (QueuedDialogs::default(), RecordedSources::default());
    let mut h = linked(&dir, &dialogs, &sources);
    let placed = h.state().app().project().instances[0].id.clone();
    h.state_mut()
        .app_mut()
        .select(Selection::Instances(vec![placed]));
    look_twice(&mut h);
    assert!(
        h.query_by_label("tray.stl").is_some(),
        "the path, as recorded"
    );
    assert!(h.query_by_label("Up to date").is_some());
    assert!(
        h.query_all_by_role(Role::Button)
            .all(|n| n.accesskit_node().label().as_deref() != Some("Update from file…")),
        "a file that is followed is updated from itself"
    );
    sources.clear();
    button(&h, "Open").click();
    h.run();
    button(&h, "Show in folder").click();
    h.run();
    let file = std::fs::canonicalize(dir.join("tray.stl")).unwrap();
    let asked = sources.asked();
    let handed: Vec<&String> = asked.iter().filter(|a| *a != "stat tray.stl").collect();
    assert_eq!(
        handed,
        [
            &format!("open {}", file.display()),
            &format!("show {}", file.display())
        ],
        "the file, once it is found to be there, and nothing else: {asked:?}"
    );

    // Changed: the state says so, and Update is here too.
    std::fs::write(dir.join("tray.stl"), box_stl(30.0, 20.0, 12.0)).unwrap();
    look_twice(&mut h);
    assert!(h.query_by_label("Changed").is_some());
    assert_eq!(
        h.query_all_by_role(Role::Button)
            .filter(|n| n.accesskit_node().label().as_deref() == Some("Update"))
            .count(),
        2,
        "on the change line and in Properties"
    );
    // Gone: not found, nothing to open, and the model is as it was.
    std::fs::remove_file(dir.join("tray.stl")).unwrap();
    refocus(&mut h);
    assert!(h.query_by_label("Not found").is_some());
    assert!(button(&h, "Open").accesskit_node().is_disabled());
    assert!(button(&h, "Show in folder").accesskit_node().is_disabled());
    assert_eq!(field_value(&h, "Size Z"), "10");
    std::fs::remove_dir_all(&dir).ok();
}

/// Functional 131: a model's sizes are locked together until the lock
/// is opened, so the placement's own W, which a corner handle's drag
/// sets too, scales the model as a whole, keeping its Top, in one undo
/// step; with the lock open it scales the plan alone.
#[test]
fn a_width_typed_scales_a_locked_model_as_a_whole() {
    let dir = scratch("model-scale-whole");
    let mut h = relief(&dir, 1300.0);
    h.state_mut()
        .app_mut()
        .select(Selection::Instances(vec![id("i1")]));
    h.run();
    let size = |h: &H| {
        dc_job::model::placement(h.state().app().project(), &id("i1"))
            .unwrap()
            .size_mm
    };
    let before = h.state().app().project().clone();
    let steps = h.state().app().history().undo_labels().count();
    type_in(&mut h, "W", "30");
    let [x, y, z] = size(&h);
    assert!(
        (x - 30.0).abs() < 1e-6 && (y - 30.0).abs() < 1e-6 && (z - 4.0).abs() < 1e-6,
        "{x} × {y} × {z}"
    );
    assert_eq!(field_value(&h, "Size Z"), "4");
    assert_eq!(field_value(&h, "Top"), "0", "the top stays where it is");
    assert_eq!(
        h.state().app().history().undo_labels().count(),
        steps + 1,
        "one undo step"
    );
    command_key(&h, egui::Key::Z);
    h.run();
    assert_eq!(h.state().app().project(), &before);

    // The lock opened: the plan alone.
    button(&h, "Scale the model as a whole").click();
    h.run();
    type_in(&mut h, "W", "30");
    let [x, y, z] = size(&h);
    assert!(
        (x - 30.0).abs() < 1e-6 && (y - 30.0).abs() < 1e-6 && (z - 8.0).abs() < 1e-6,
        "{x} × {y} × {z}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// Capability 154, acceptance 194: with a model selected, the commands
/// that change an outline are off, each with the reason: on the tool
/// strip Edit nodes, Offset, and the Combine shapes and Corner tools
/// groups, none of whose commands can act; in the Path tools group
/// Join and Repair Outline are dimmed, while Trim, which picks on the
/// Viewport, and the Copy tools stay on (phase 6 grouped the strip's
/// modify tools); and the Shape menu's Fillet or Chamfer Corners…,
/// Offset…, Weld, Subtract, Intersect, Repair Outline and Join…. The
/// key for one says the reason in the status bar and arms nothing.
#[test]
fn shape_commands_are_off_on_a_model_with_the_reason() {
    let dir = scratch("model-shape-commands");
    let mut h = relief(&dir, 900.0);
    // A drawn shape beside the model, to have two to weld.
    let plate = dc_app::command::NewShape {
        name: "plate".into(),
        shape: None,
        profiles: vec![dc_geometry::Polyline::rect(
            dc_geometry::Point::new(2.0, 2.0),
            6.0,
            6.0,
        )],
        transform: dc_geometry::Transform::IDENTITY,
        construction: false,
        group: None,
    };
    h.state_mut()
        .app_mut()
        .run(dc_app::Command::AddShapes(vec![plate]))
        .unwrap();
    h.state_mut()
        .app_mut()
        .select(Selection::Instances(vec![id("i1"), id("i2")]));
    h.run();
    let reason = "“relief” is a model";
    let off = |h: &H, name: &str| {
        h.query_all_by_role(Role::Button)
            .find(|n| n.accesskit_node().label().as_deref() == Some(name))
            .unwrap_or_else(|| panic!("no {name} on the tool strip"))
            .accesskit_node()
            .is_disabled()
    };
    for name in ["Edit nodes", "Offset", "Combine shapes", "Corner tools"] {
        assert!(off(&h, name), "{name} is off");
    }
    for name in ["Copy tools", "Path tools"] {
        assert!(!off(&h, name), "{name} has a command a model takes");
    }
    button(&h, "Path tools").click();
    h.run();
    for name in ["Join", "Repair Outline"] {
        assert!(off(&h, name), "{name} is dimmed in the list");
    }
    assert!(!off(&h, "Trim"), "Trim picks on the Viewport");
    h.key_press(egui::Key::Escape);
    h.run();
    // The Shape menu's rows, each off.
    h.get_by_label("Shape").click();
    h.run();
    for row in [
        "Fillet or Chamfer Corners…",
        "Weld",
        "Subtract",
        "Intersect",
        "Repair Outline",
    ] {
        let item = h
            .query_all_by_role(Role::Button)
            .find(|n| n.accesskit_node().label().as_deref() == Some(row))
            .unwrap_or_else(|| panic!("no {row} in the Shape menu"));
        assert!(item.accesskit_node().is_disabled(), "{row} is off");
    }
    for row in ["Offset…", "Join…"] {
        let item = h
            .query_all_by_role(Role::Button)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|label| label.starts_with(row))
            })
            .unwrap_or_else(|| panic!("no {row} in the Shape menu"));
        assert!(item.accesskit_node().is_disabled(), "{row} is off");
    }
    h.key_press(egui::Key::Escape);
    h.run();

    // The key says why, and the tool in hand stays Select.
    h.key_press(egui::Key::N);
    h.run();
    assert_eq!(h.state().app().tool(), dc_app::Tool::Select);
    assert!(
        h.state()
            .message()
            .is_some_and(|said| said.contains(reason)),
        "{:?}",
        h.state().message()
    );
    // Without the model, they are back.
    h.state_mut()
        .app_mut()
        .select(Selection::Instances(vec![id("i2")]));
    h.run();
    assert!(!button(&h, "Edit nodes").accesskit_node().is_disabled());
    assert!(!button(&h, "Offset").accesskit_node().is_disabled());
    std::fs::remove_dir_all(&dir).ok();
}

/// Capabilities 133, 134 and 154, acceptance 194, the Alex scenario: the
/// start screen has an example with a model, which opens untitled like
/// the others, with no error, and simulates: a Profile cuts the relief
/// free of its stock. Display ▸ Layers has **Model**, a preference that
/// is kept, which shows what the model asks to stay. With the Profile
/// turned off, so that no operation is left, the step still shows the
/// model, says so, and has nothing to play.
#[test]
fn the_example_with_a_model_opens_and_simulates() {
    let dir = scratch("model-example");
    let dialogs = QueuedDialogs::default();
    let mut h = harness(options(&dir.join("config"), None, &dialogs), 1280.0, 1500.0);
    assert!(h.query_by_label("Start with a drawing").is_some());
    button(&h, "Relief").click();
    h.run();
    settle(&mut h);
    let app = h.state().app();
    assert_eq!(app.project().models.len(), 1, "the relief opened");
    assert!(app.source().is_none(), "untitled");
    assert_eq!(h.state().title(), "Untitled — DreamCarve");
    assert!(
        !app.findings().has_errors(),
        "an example opens ready to look round: {:?}",
        app.findings().errors
    );
    go_to(&mut h, "Design");
    settle_pictures(&mut h);
    assert_eq!(
        h.state().model_pictures(),
        (1, false),
        "its picture is drawn"
    );

    go_to(&mut h, "Simulate");
    settle(&mut h);
    let app = h.state().app();
    assert_eq!(app.sim_blocked(), None);
    assert_eq!(app.sim_state(), dc_app::sim::SimState::Current);
    let built = app.sim_built().expect("a simulation").clone();
    assert_eq!(built.plan.runs.len(), 1, "the cut-out");
    let grid = *built.design.grid();
    assert_eq!(built.design.kept().len(), grid.len());
    // The relief's middle is at the stock top, 8 mm; off it, nothing.
    let at = |x: f64, y: f64| {
        let (i, j) = grid.cell_at(dc_geometry::Point::new(x, y)).unwrap();
        built.design.kept_mm(i, j)
    };
    assert!(
        (at(40.0, 40.0).unwrap() - 8.0).abs() < 0.05,
        "{:?}",
        at(40.0, 40.0)
    );
    assert_eq!(at(3.0, 3.0), None);
    assert!(h.query_by_role_and_label(Role::Button, "Play").is_some());

    // The Model layer: off until chosen, and kept.
    let layer = h.get_by_role_and_label(Role::CheckBox, "Model");
    assert!(!layer.accesskit_node().is_disabled());
    assert!(!h.state().app().prefs().sim.layers.model);
    // Off, nothing is said under it.
    let hidden = "The stock hides the model where it has not been cut: lower Stock opacity to see through it";
    assert!(h.query_by_label(hidden).is_none());
    layer.click();
    h.run();
    assert!(h.state().app().prefs().sim.layers.model);
    let written = std::fs::read_to_string(dir.join("config").join("gui.toml")).unwrap();
    assert!(written.contains("model = true"), "{written}");
    // On, at 100 % Stock opacity, the uncut stock covers the model and
    // the picture does not change: the row says why, and what to do.
    assert_eq!(h.state().app().prefs().sim.stock_opacity_percent(), 100);
    assert!(
        h.query_by_label(hidden).is_some(),
        "the hint under the Model layer"
    );
    // Below 100 % the stock is a veil and the model shows: no hint.
    h.state_mut()
        .app_mut()
        .prefs_mut()
        .sim
        .stock_opacity_percent = 60;
    h.run();
    assert!(h.query_by_label(hidden).is_none(), "seen through the veil");
    h.state_mut()
        .app_mut()
        .prefs_mut()
        .sim
        .stock_opacity_percent = 100;
    h.run();
    assert!(h.query_by_label(hidden).is_some());
    h.get_by_role_and_label(Role::CheckBox, "Model").click();
    h.run();
    assert!(h.query_by_label(hidden).is_none(), "off again");

    // No operation left: the model is what there is to see.
    let cut_out = h.state().app().project().operations[0].id().clone();
    h.state_mut()
        .app_mut()
        .run(dc_app::Command::SetOperationEnabled {
            id: cut_out,
            enabled: false,
        })
        .unwrap();
    h.run();
    settle(&mut h);
    let app = h.state().app();
    assert_eq!(app.sim_blocked(), None, "a model is something to simulate");
    assert_eq!(app.sim_state(), dc_app::sim::SimState::Current);
    let built = app.sim_built().expect("a simulation");
    assert!(built.plan.runs.is_empty(), "no operation, no run");
    assert!(!built.design.kept().is_empty());
    assert!(
        h.query_by_label_contains("this is the model").is_some(),
        "the step says what it shows"
    );
    assert!(
        h.query_by_role_and_label(Role::Button, "Play").is_none(),
        "nothing to play"
    );
    // With no run the stock is only its outline and hides nothing: the
    // layer on says nothing of it.
    h.state_mut().app_mut().prefs_mut().sim.layers.model = true;
    h.run();
    assert!(h.query_by_label(hidden).is_none(), "no stock, no hint");
    std::fs::remove_dir_all(&dir).ok();
}

/// The Model layer has nothing to show in a project with no model: it
/// is off, with the reason, and the simulation is what it was.
#[test]
fn the_model_layer_is_off_without_a_model() {
    let dir = scratch("model-layer-none");
    let dialogs = QueuedDialogs::default();
    let plaque = copy_fixture("plaque.dcv", &dir);
    let mut h = harness(
        options(&dir.join("config"), Some(plaque), &dialogs),
        1280.0,
        1500.0,
    );
    settle(&mut h);
    go_to(&mut h, "Simulate");
    settle(&mut h);
    let layer = h.get_by_role_and_label(Role::CheckBox, "Model");
    assert!(layer.accesskit_node().is_disabled());
    let built = h.state().app().sim_built().expect("a simulation");
    assert!(built.design.kept().is_empty(), "no model, nothing kept");
    assert!(h.query_by_role_and_label(Role::Button, "Play").is_some());
    std::fs::remove_dir_all(&dir).ok();
}

/// A rendered frame, where this machine has a GPU: on the Design step
/// the relief's picture is drawn inside its outline, in the theme's
/// tints; on Simulate, with the Model layer on, the model is drawn in
/// the `sim.model` colour with the stock: where its highest point
/// meets the stock's top it shows, where the stock stands over it the
/// stock hides it, and through a veil of the stock it shows again.
#[test]
fn a_frame_shows_the_model_in_2d_and_in_3d() {
    let dir = scratch("model-frame");
    let project = copy_fixture("relief.dcv", &dir);
    let dialogs = QueuedDialogs::default();
    let Some(mut h) = wgpu_harness(
        "a_frame_shows_the_model_in_2d_and_in_3d",
        options(&dir.join("config"), Some(project), &dialogs),
        1280.0,
        800.0,
    ) else {
        std::fs::remove_dir_all(&dir).ok();
        return;
    };
    settle(&mut h);
    go_to(&mut h, "Design");
    settle_pictures(&mut h);
    let palette = theme::Palette::of(h.ctx.theme());
    // The relief's middle on the window, and a point of the stock beside
    // the model.
    let middle = common::on_screen(&h, dc_geometry::Point::new(40.0, 40.0));
    let beside = common::on_screen(&h, dc_geometry::Point::new(4.0, 40.0));
    let image = h.render().expect("a frame renders");
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a pixel inside the window"
    )]
    let pixel = |at: egui::Pos2| image.get_pixel(at.x as u32, at.y as u32).0;
    let near = |a: [u8; 4], b: egui::Color32, by: u8| {
        a.iter()
            .zip(b.to_array())
            .take(3)
            .all(|(a, b)| a.abs_diff(b) <= by)
    };
    let top = pixel(middle);
    assert!(
        near(top, palette.model_tint_high, 40),
        "the highest part is near the high tint: {top:?}"
    );
    let stock = pixel(beside);
    assert!(
        !near(stock, palette.model_tint_high, 40) && !near(stock, palette.model_tint_low, 40),
        "the stock beside the model is not tinted: {stock:?}"
    );

    h.state_mut().app_mut().prefs_mut().sim.layers.model = true;
    command_key(&h, egui::Key::Num5);
    h.run();
    settle(&mut h);
    h.key_press(egui::Key::Num7);
    h.run();
    let pane = h.state().layout().viewport;
    let image = h.render().expect("a frame renders");
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a pixel inside the window"
    )]
    let centre = image
        .get_pixel(pane.center().x as u32, pane.center().y as u32)
        .0;
    // Lit from above, the model's top is its own colour or a little
    // darker; never the stock's grey-blue.
    let warmth = |pixel: [u8; 4]| i16::from(pixel[0]) - i16::from(pixel[2]);
    let model = palette.sim_model.to_array();
    let want = i16::from(model[0]) - i16::from(model[2]);
    assert!(
        warmth(centre) > want / 3,
        "the model's warm surface, not the stock's: {centre:?}"
    );
    // A third of the way out the relief is lower, under stock that the
    // cut-out leaves standing: hidden at 100 %, seen through a veil.
    let lower = |h: &mut H| {
        let camera = h.state().sim_camera().expect("a camera");
        let (x, y) = camera
            .to_screen(dc_geometry::Point3::new(22.0, 22.0, 8.0))
            .expect("in front of the eye");
        let image = h.render().expect("a frame renders");
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a pixel inside the window"
        )]
        let at = (
            (f64::from(pane.min.x) + x * f64::from(pane.width()) / camera.viewport_px.0) as u32,
            (f64::from(pane.min.y) + y * f64::from(pane.height()) / camera.viewport_px.1) as u32,
        );
        image.get_pixel(at.0, at.1).0
    };
    let covered = lower(&mut h);
    assert!(
        warmth(covered) <= want / 3,
        "the stock over the model hides it: {covered:?}"
    );
    h.state_mut()
        .app_mut()
        .prefs_mut()
        .sim
        .stock_opacity_percent = 20;
    h.run();
    let veiled = lower(&mut h);
    assert!(
        warmth(veiled) > want / 3,
        "the model shows through a veil: {veiled:?}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// Capability 128: *New from model…* on the start screen asks for a
/// file and opens the sheet under its other title; its button is
/// *Create project*, which makes a project round the model, the stock
/// as thick as the model is high, with no file behind it.
#[test]
fn new_from_model_makes_a_project_round_the_model() {
    let dir = scratch("model-new-from");
    let dialogs = QueuedDialogs::default();
    let mut h = harness(options(&dir.join("config"), None, &dialogs), 1280.0, 900.0);
    dialogs.answer(&fixture("models/cube.stl"));
    button(&h, "New from model…").click();
    settle_picture(&mut h);
    let sheet = h.get_by_role(Role::Dialog);
    assert!(sheet.query_by_label("New project from model").is_some());
    let create = sheet.get_by_label("Create project");
    assert!(create.accesskit_node().is_disabled(), "units first");
    common::choose_units(&mut h, "Inches");
    h.get_by_role(Role::Dialog)
        .get_by_label("Create project")
        .click();
    h.run();
    assert!(h.query_by_role(Role::Dialog).is_none());
    let app = h.state().app();
    let project = app.project();
    assert_eq!(project.name, "cube");
    assert_eq!(project.models.len(), 1);
    assert_eq!(project.display_units, dc_project::Units::Inch);
    assert!((project.stock.thickness_mm.unwrap() - 254.0).abs() < 1e-6);
    assert!(project.operations.is_empty() && project.tools.is_empty());
    assert!(app.source().is_none(), "not saved yet");
    assert!(!app.can_undo(), "a new project has no history");
    assert!(
        h.query_by_label("Start with a drawing").is_none(),
        "the start screen goes when a model arrives"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// Deleting a model's last instance takes the model out of the project
/// with it, and one undo brings both back; a copy pasted in the same
/// project shares the model, and one pasted into another project brings
/// it along. Driven by the keys and the clipboard's events, as a user
/// does it.
#[test]
fn delete_and_paste_keep_a_models_project_whole() {
    let dir = scratch("model-delete-paste");
    let mut h = relief(&dir, 900.0);
    let valid = |h: &H| {
        dc_project::validate(h.state().app().project())
            .iter()
            .all(|problem| !problem.is_error())
    };
    h.state_mut()
        .app_mut()
        .select(Selection::Instances(vec![id("i1")]));
    h.run();
    // Copy, paste: two shapes of one model, linked copies as Linked
    // Copies is on at first (phase 6, capability 127a).
    h.event(egui::Event::Copy);
    h.run();
    h.event(egui::Event::Paste(String::new()));
    h.run();
    let project = h.state().app().project();
    assert_eq!(project.models.len(), 1, "nothing embedded twice");
    assert_eq!(project.instances.len(), 2);
    assert_eq!(
        project
            .definitions
            .values()
            .filter(|d| d.model.is_some())
            .count(),
        1,
        "a linked copy"
    );
    assert!(valid(&h));
    command_key(&h, egui::Key::Z);
    h.run();

    // Delete the one instance: the model goes too; undo restores both.
    let before = h.state().app().project().clone();
    h.state_mut()
        .app_mut()
        .select(Selection::Instances(vec![id("i1")]));
    h.run();
    h.key_press(egui::Key::Delete);
    h.run();
    let project = h.state().app().project();
    assert!(project.models.is_empty(), "no model stays embedded");
    assert!(project.definitions.values().all(|d| d.model.is_none()));
    settle_pictures(&mut h);
    assert_eq!(h.state().model_pictures().0, 0);
    command_key(&h, egui::Key::Z);
    h.run();
    assert_eq!(h.state().app().project(), &before);

    // Into another project: the model comes with the shape.
    h.state_mut()
        .app_mut()
        .select(Selection::Instances(vec![id("i1")]));
    h.run();
    h.event(egui::Event::Copy);
    h.run();
    let mut other = dc_app::App::new_project().expect("a new project");
    other.stock.thickness_mm = Some(12.0);
    h.state_mut().app_mut().reset(other);
    h.run();
    h.event(egui::Event::Paste(String::new()));
    h.run();
    let project = h.state().app().project();
    assert_eq!(project.models.len(), 1, "the model came with it");
    assert_eq!(project.instances.len(), 1);
    assert!(valid(&h), "{:?}", dc_project::validate(project));
    let pasted = project.instances[0].id.clone();
    assert_eq!(field_value(&h, "Top"), "0", "its Top, in this stock");
    let _ = pasted;
    std::fs::remove_dir_all(&dir).ok();
}

/// Security review of slice 14, capability 136: a project from a
/// stranger records a program beside itself as a model's file. *Open*
/// hands a file to the system, which runs a program, so it is offered
/// only for a model file that was read as one: here it is off, with the
/// reason, and nothing is launched. The file can be shown in its
/// folder, which opens nothing. A model's name on a file that does not
/// read as a model is not opened either.
#[test]
fn open_is_never_offered_for_a_file_that_is_no_model() {
    let dir = scratch("links-hostile");
    std::fs::write(dir.join("tray.stl"), box_stl(30.0, 20.0, 10.0)).unwrap();
    std::fs::write(dir.join("tray.command"), "#!/bin/sh\ntouch pwned\n").unwrap();
    std::fs::write(dir.join("fake.stl"), "#!/bin/sh\ntouch pwned\n").unwrap();
    let mut project = dc_app::App::new_project().expect("a new project");
    project.stock.thickness_mm = Some(20.0);
    let mut project = with_model(&project, &dir.join("tray.stl"), "tray", "tray.command");
    project = with_model(&project, &dir.join("tray.stl"), "fake", "fake.stl");
    let job = dir.join("job.dcv");
    std::fs::write(&job, dc_project::save(&project).unwrap()).unwrap();
    let (dialogs, sources) = (QueuedDialogs::default(), RecordedSources::default());
    let mut h = harness(
        options_with(&dir.join("config"), Some(job), &dialogs, &sources),
        1280.0,
        1300.0,
    );
    settle(&mut h);
    go_to(&mut h, "Design");
    for _ in 0..3 {
        look_twice(&mut h);
    }
    for (at, path) in [(0, "tray.command"), (1, "fake.stl")] {
        let placed = h.state().app().project().instances[at].id.clone();
        h.state_mut()
            .app_mut()
            .select(Selection::Instances(vec![placed]));
        h.run();
        assert!(h.query_by_label(path).is_some(), "{path}");
        let open = button(&h, "Open");
        assert!(open.accesskit_node().is_disabled(), "{path}: Open is off");
        // A click on it does nothing, as on any disabled button.
        sources.clear();
        open.click();
        h.run();
        assert!(
            sources.asked().iter().all(|a| !a.starts_with("open")),
            "{:?}",
            sources.asked()
        );
        assert!(
            !button(&h, "Show in folder").accesskit_node().is_disabled(),
            "{path}: it can be shown where it is"
        );
    }
    button(&h, "Show in folder").click();
    h.run();
    let shown = std::fs::canonicalize(dir.join("fake.stl")).unwrap();
    assert!(
        sources
            .asked()
            .contains(&format!("show {}", shown.display())),
        "{:?}",
        sources.asked()
    );
    assert!(!dir.join("pwned").exists());
    std::fs::remove_dir_all(&dir).ok();
}

// ---- Slice 14: links ----

/// A project `job.dcv` in `dir`, 100 × 100 × 20 mm, with the model
/// `tray` read from `tray.stl` beside it, a box 30 × 20 × 10; the
/// project's path.
fn linked_job(dir: &Path) -> PathBuf {
    std::fs::write(dir.join("tray.stl"), box_stl(30.0, 20.0, 10.0)).unwrap();
    let mut project = dc_app::App::new_project().expect("a new project");
    project.stock.thickness_mm = Some(20.0);
    let project = with_model(&project, &dir.join("tray.stl"), "tray", "tray.stl");
    let path = dir.join("job.dcv");
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    path
}

/// A window on [`linked_job`], on the Design step, with what it asks of
/// the file system recorded.
fn linked(dir: &Path, dialogs: &QueuedDialogs, sources: &RecordedSources) -> H {
    let job = linked_job(dir);
    let mut h = harness(
        options_with(&dir.join("config"), Some(job), dialogs, sources),
        1280.0,
        1300.0,
    );
    settle(&mut h);
    go_to(&mut h, "Design");
    h
}

/// The window loses the focus and gains it again: the user comes back
/// from the modelling program, and the files are looked at.
fn refocus(h: &mut H) {
    h.input_mut().focused = false;
    h.step();
    h.input_mut().focused = true;
    settle_sources(h);
}

/// Two looks at the files: the second agrees with the first, so a file
/// that has changed is read.
fn look_twice(h: &mut H) {
    refocus(h);
    refocus(h);
}

fn tray() -> dc_project::ModelId {
    dc_project::ModelId::new("m1")
}

/// The change line: the one status of the window that names `said`.
fn status<'h>(h: &'h H, said: &str) -> Option<egui_kittest::Node<'h>> {
    h.query_all_by_role(Role::Status).find(|node| {
        node.accesskit_node()
            .label()
            .is_some_and(|label| label.contains(said))
    })
}

fn model_height(h: &H) -> f64 {
    let instance = h.state().app().project().instances[0].id.clone();
    dc_job::model::placement(h.state().app().project(), &instance)
        .unwrap()
        .size_mm[2]
}

/// Acceptance 169 and 194, capabilities 137 and 138: the change line.
/// The file written again with the same bytes offers nothing; one that
/// does not read whole offers nothing; the changed file is offered in
/// place, at the top of the Design step's panel and on the model's row,
/// as *tray.stl has changed* with **Update** and **Ignore**, and no
/// dialog. Ignore hides the offer until the file changes again, and the
/// warning of S27 stays. Update is one undo step; the line then says
/// what changed, with **Undo**, for eight seconds.
#[test]
fn the_change_line_updates_and_ignores() {
    let dir = scratch("links-change-line");
    let (dialogs, sources) = (QueuedDialogs::default(), RecordedSources::default());
    let mut h = linked(&dir, &dialogs, &sources);
    let file = dir.join("tray.stl");
    assert!(
        sources.asked().contains(&"stat tray.stl".to_owned()),
        "the file is looked at when the project opens: {:?}",
        sources.asked()
    );
    look_twice(&mut h);
    assert!(status(&h, "has changed").is_none());
    let before = h.state().app().project().clone();

    // The same bytes, written again: read once, and nothing offered.
    sources.clear();
    std::fs::write(&file, box_stl(30.0, 20.0, 10.0)).unwrap();
    look_twice(&mut h);
    assert!(status(&h, "has changed").is_none(), "the same bytes");
    assert!(h.state().app().source_lines().is_empty());

    // Half written: an STL that says twelve triangles and holds six.
    let whole = box_stl(30.0, 24.0, 16.0);
    std::fs::write(&file, &whole[..whole.len() / 2]).unwrap();
    look_twice(&mut h);
    assert!(
        status(&h, "has changed").is_none(),
        "a file that does not read whole is not offered"
    );
    assert!(h.state().app().source_lines().is_empty());

    // Written whole.
    std::fs::write(&file, &whole).unwrap();
    refocus(&mut h);
    assert!(
        status(&h, "has changed").is_none(),
        "one look is not enough: the file may still be growing"
    );
    refocus(&mut h);
    assert!(h.query_by_role(Role::Dialog).is_none(), "never a dialog");
    let panel = h.state().layout().step_panel.expect("the step panel");
    let lines: Vec<_> = h
        .query_all_by_role(Role::Status)
        .filter(|node| node.accesskit_node().label().as_deref() == Some("tray.stl has changed"))
        .map(|node| node.rect())
        .collect();
    assert_eq!(lines.len(), 2, "the strip and the mark on the model's row");
    assert!(lines.iter().all(|rect| panel.contains_rect(*rect)));
    assert!(
        lines.iter().any(|rect| rect.width() > panel.width() / 2.0),
        "the strip spans the panel"
    );
    assert_eq!(h.state().app().project(), &before, "nothing is replaced");
    assert_eq!(h.state().app().source_lines().len(), 1, "S27");

    // Ignore: no offer, the warning stays.
    button(&h, "Ignore").click();
    h.run();
    assert!(status(&h, "has changed").is_none());
    assert_eq!(h.state().app().source_lines().len(), 1);
    assert_eq!(h.state().app().project(), &before);
    look_twice(&mut h);
    assert!(status(&h, "has changed").is_none(), "still ignored");

    // The file changes again: offered again. Update takes it.
    std::fs::write(&file, box_stl(30.0, 24.0, 16.5)).unwrap();
    look_twice(&mut h);
    assert!(status(&h, "tray.stl has changed").is_some());
    let steps = h.state().app().history().undo_labels().count();
    button(&h, "Update").click();
    settle_sources(&mut h);
    let app = h.state().app();
    assert_eq!(app.undo_label(), Some("Update model “tray”"));
    assert_eq!(app.history().undo_labels().count(), steps + 1, "one step");
    assert!((model_height(&h) - 16.5).abs() < 1e-6);
    assert!(app.source_lines().is_empty());
    assert!(status(&h, "has changed").is_none());
    assert!(
        status(&h, "tray.stl: Z 10.0 → 16.5 mm · outline changed").is_some(),
        "the line says what changed"
    );

    // Undo, from the line: the model as it was, and the offer again.
    button(&h, "Undo").click();
    h.run();
    assert_eq!(h.state().app().project(), &before);
    assert!(status(&h, "tray.stl has changed").is_some());

    // Taken again; eight seconds on, the line has gone.
    button(&h, "Update").click();
    settle_sources(&mut h);
    assert!(status(&h, "Z 10.0 → 16.5 mm").is_some());
    assert!(
        h.query_all_by_role(Role::Button)
            .any(|n| n.accesskit_node().label().as_deref() == Some("Undo"))
    );
    // A quarter of a second a frame.
    for _ in 0..34 {
        h.step();
    }
    settle_sources(&mut h);
    assert!(status(&h, "Z 10.0 → 16.5 mm").is_none(), "after 8 s");
    assert!((model_height(&h) - 16.5).abs() < 1e-6, "the update stays");

    // The file deleted: not found, and nothing else changes.
    let held = h.state().app().project().clone();
    std::fs::remove_file(&file).unwrap();
    refocus(&mut h);
    assert_eq!(
        h.state().app().links().state(&held, &tray()),
        dc_job::model::SourceState::Missing
    );
    assert_eq!(h.state().app().project(), &held);
    assert!(status(&h, "has changed").is_none());
    std::fs::remove_dir_all(&dir).ok();
}

/// Capability 137, "every 2 s while the window has the focus": with no
/// change of focus, a changed file is offered once two looks, two
/// seconds apart, have agreed on it; and a window that does not have the
/// focus looks at nothing.
#[test]
fn a_focused_window_looks_every_two_seconds() {
    let dir = scratch("links-timer");
    let (dialogs, sources) = (QueuedDialogs::default(), RecordedSources::default());
    let mut h = linked(&dir, &dialogs, &sources);
    look_twice(&mut h);
    std::fs::write(dir.join("tray.stl"), box_stl(30.0, 20.0, 12.0)).unwrap();

    // Without the focus: nothing is asked.
    h.input_mut().focused = false;
    h.step();
    sources.clear();
    for _ in 0..40 {
        h.step();
    }
    assert_eq!(sources.asked(), Vec::<String>::new());
    assert!(status(&h, "has changed").is_none());

    // With it: at once, then every two seconds (eight frames).
    h.input_mut().focused = true;
    h.step();
    assert_eq!(sources.asked(), ["stat tray.stl"]);
    for _ in 0..7 {
        h.step();
    }
    assert_eq!(sources.asked(), ["stat tray.stl"], "not before 2 s");
    for _ in 0..2 {
        h.step();
    }
    settle_sources(&mut h);
    assert_eq!(
        sources.asked().first().map(String::as_str),
        Some("stat tray.stl")
    );
    assert!(
        sources.asked().contains(&"read tray.stl".to_owned()),
        "two looks agreed, so the file is read: {:?}",
        sources.asked()
    );
    assert!(status(&h, "tray.stl has changed").is_some());
    std::fs::remove_dir_all(&dir).ok();
}

/// Design, "A recorded path is not trusted": a project that records a
/// network path, a device path and a path out of its folder causes no
/// access to the file system for them, however long it is open. Their
/// models read *not followed* with the reason, cannot be shown or
/// opened, and are never followed. *Update from file…* reads a file the
/// user names, and *Relink…* points the model at one.
#[test]
fn a_path_that_is_not_followed_is_never_touched() {
    let dir = scratch("links-not-followed");
    std::fs::write(dir.join("tray.stl"), box_stl(30.0, 20.0, 10.0)).unwrap();
    let mut project = dc_app::App::new_project().expect("a new project");
    project.stock.thickness_mm = Some(20.0);
    for (name, recorded) in [
        ("net", "//host/share/tray.stl"),
        ("unc", r"\\host\share\tray.stl"),
        ("port", r"\\.\COM1"),
        ("out", "../tray.stl"),
    ] {
        project = with_model(&project, &dir.join("tray.stl"), name, recorded);
        // Followed in the file: it is not followed all the same.
        project
            .models
            .last_mut()
            .unwrap()
            .source
            .as_mut()
            .unwrap()
            .follow = true;
    }
    let job = dir.join("job.dcv");
    std::fs::write(&job, dc_project::save(&project).unwrap()).unwrap();
    let (dialogs, sources) = (QueuedDialogs::default(), RecordedSources::default());
    let mut h = harness(
        options_with(&dir.join("config"), Some(job), &dialogs, &sources),
        1280.0,
        1300.0,
    );
    settle(&mut h);
    go_to(&mut h, "Design");
    for _ in 0..3 {
        look_twice(&mut h);
    }
    for _ in 0..40 {
        h.step();
    }
    assert_eq!(
        sources.asked(),
        Vec::<String>::new(),
        "nothing is asked of the file system for a path that is not followed"
    );
    assert!(!h.state().update_waiting());
    // Validation warns of each.
    let warned = h
        .state()
        .app()
        .warnings()
        .iter()
        .filter(|finding| finding.code.as_deref() == Some("model_source_not_followed"))
        .count();
    assert_eq!(warned, 4);

    // Properties: the path as recorded, why it is not followed, and
    // nothing to hand the system.
    let first = h.state().app().project().instances[0].id.clone();
    h.state_mut()
        .app_mut()
        .select(Selection::Instances(vec![first.clone()]));
    h.run();
    assert!(h.query_by_label("//host/share/tray.stl").is_some());
    assert!(
        h.query_by_label("Not followed: a network path is opened only when you name the file")
            .is_some()
    );
    for name in ["Show in folder", "Open"] {
        assert!(button(&h, name).accesskit_node().is_disabled(), "{name}");
    }
    assert!(
        h.get_by_role_and_label(Role::Switch, "Update automatically")
            .accesskit_node()
            .is_disabled(),
        "a file that is not followed is never followed automatically"
    );

    // Update from file…: the file the user names is read.
    let taller = dir.join("taller.stl");
    std::fs::write(&taller, box_stl(30.0, 20.0, 14.0)).unwrap();
    dialogs.answer(&taller);
    button(&h, "Update from file…").click();
    settle_sources(&mut h);
    assert_eq!(
        dialogs.asked().last().map(String::as_str),
        Some("open_model")
    );
    assert_eq!(sources.asked(), [format!("named {}", taller.display())]);
    let placed = dc_job::model::placement(h.state().app().project(), &first).unwrap();
    assert!((placed.size_mm[2] - 14.0).abs() < 1e-6, "{placed:?}");
    assert_eq!(h.state().app().undo_label(), Some("Update model “net”"));
    assert_eq!(
        h.state().app().project().models[0]
            .source
            .as_ref()
            .unwrap()
            .path,
        "//host/share/tray.stl",
        "it records the same path"
    );

    // Relink…: the model is pointed at a file on this computer, which is
    // followed from then on.
    sources.clear();
    dialogs.answer(&taller);
    button(&h, "Relink…").click();
    settle_sources(&mut h);
    assert_eq!(h.state().app().undo_label(), Some("Relink “net”"));
    assert_eq!(
        h.state().app().project().models[0]
            .source
            .as_ref()
            .unwrap()
            .path,
        "taller.stl"
    );
    look_twice(&mut h);
    assert!(sources.asked().contains(&"stat taller.stl".to_owned()));
    assert!(
        sources.asked().iter().all(|asked| !asked.contains("host")
            && !asked.contains("COM1")
            && !asked.contains("..")),
        "{:?}",
        sources.asked()
    );
    assert!(h.query_by_label("Up to date").is_some());
    assert!(!button(&h, "Open").accesskit_node().is_disabled());
    std::fs::remove_dir_all(&dir).ok();
}

/// Acceptance 172, capability 139, S27: with *Update automatically* on,
/// a changed file is taken without asking, as one undo step, and said
/// in the status bar. A change that arrives while the Export step is
/// open waits: the step says the file has changed and what is exported
/// is the project's model; once the step is left the file is taken, and
/// the Export step's mark is cleared.
#[test]
fn following_waits_for_an_export() {
    let dir = scratch("links-follow");
    let job = dir.join("plaque.dcv");
    std::fs::write(dir.join("tray.stl"), box_stl(30.0, 20.0, 4.0)).unwrap();
    let plaque = std::fs::read(
        common::repo_root()
            .join("crates/dreamcarve/tests/fixtures/holds-slug-migration/plaque.dcv"),
    )
    .unwrap();
    let plaque = dc_project::load(&plaque).unwrap().project;
    let project = with_model(&plaque, &dir.join("tray.stl"), "tray", "tray.stl");
    std::fs::write(&job, dc_project::save(&project).unwrap()).unwrap();
    let (dialogs, sources) = (QueuedDialogs::default(), RecordedSources::default());
    let mut h = harness(
        options_with(&dir.join("config"), Some(job), &dialogs, &sources),
        1280.0,
        1300.0,
    );
    settle(&mut h);
    go_to(&mut h, "Design");
    look_twice(&mut h);
    let model = h.state().app().project().models[0].id.clone();
    let instance = h
        .state()
        .app()
        .project()
        .instances
        .last()
        .unwrap()
        .id
        .clone();
    let height = |h: &H| {
        dc_job::model::placement(h.state().app().project(), &instance)
            .unwrap()
            .size_mm[2]
    };

    // The switch, in Properties.
    h.state_mut()
        .app_mut()
        .select(Selection::Instances(vec![instance.clone()]));
    h.run();
    let switch = h.get_by_role_and_label(Role::Switch, "Update automatically");
    assert_eq!(switch.accesskit_node().toggled(), Some(Toggled::False));
    switch.click();
    h.run();
    assert!(
        h.state().app().project().models[0]
            .source
            .as_ref()
            .unwrap()
            .follow
    );
    assert_eq!(
        h.state().app().undo_label(),
        Some("Set automatic update of “tray”")
    );

    // A change is taken without asking, and announced.
    std::fs::write(dir.join("tray.stl"), box_stl(30.0, 20.0, 5.0)).unwrap();
    let steps = h.state().app().history().undo_labels().count();
    look_twice(&mut h);
    settle_sources(&mut h);
    assert!((height(&h) - 5.0).abs() < 1e-6, "{}", height(&h));
    assert_eq!(h.state().app().undo_label(), Some("Update model “tray”"));
    assert_eq!(h.state().app().history().undo_labels().count(), steps + 1);
    assert_eq!(
        h.state().message(),
        Some("Updated automatically. tray.stl: Z 4.0 → 5.0 mm")
    );
    assert!(status(&h, "has changed").is_none(), "nothing was asked");

    // Export, and stay on the step.
    settle(&mut h);
    go_to(&mut h, "Export");
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, "Export G-code")
        .click();
    h.run();
    assert_eq!(
        h.state().step_states().of(dc_app::steps::Step::Export),
        dc_app::steps::State::Complete,
        "exported"
    );
    // The result is a sheet over the window: closed, the step stays.
    let sheet_open = h
        .query_all_by_role(Role::Button)
        .any(|n| n.accesskit_node().label().as_deref() == Some("Done"));
    if sheet_open {
        button(&h, "Done").click();
        h.run();
    }

    // The file changes during the export: it waits.
    std::fs::write(dir.join("tray.stl"), box_stl(30.0, 20.0, 6.0)).unwrap();
    look_twice(&mut h);
    settle_sources(&mut h);
    assert!((height(&h) - 5.0).abs() < 1e-6, "not during an export");
    assert!(h.state().update_waiting());
    assert_eq!(h.state().app().source_lines().len(), 1, "S27");
    let warned = h
        .query_all_by_role(Role::Alert)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.contains("tray.stl has changed"))
        })
        .expect("the Export step says the file has changed");
    assert!(
        warned
            .accesskit_node()
            .label()
            .unwrap()
            .contains("when you leave the Export step")
    );
    assert_eq!(
        h.state().step_states().of(dc_app::steps::Step::Export),
        dc_app::steps::State::Complete
    );

    // The step left: taken, one undo step, and the mark cleared.
    let steps = h.state().app().history().undo_labels().count();
    go_to(&mut h, "Design");
    settle_sources(&mut h);
    settle(&mut h);
    assert!((height(&h) - 6.0).abs() < 1e-6, "{}", height(&h));
    assert!(!h.state().update_waiting());
    assert_eq!(h.state().app().history().undo_labels().count(), steps + 1);
    assert_ne!(
        h.state().step_states().of(dc_app::steps::Step::Export),
        dc_app::steps::State::Complete,
        "a program on disk is not the new model's"
    );
    assert!(h.state().app().source_lines().is_empty());
    let _ = model;
    std::fs::remove_dir_all(&dir).ok();
}

/// Capability 138 and acceptance 171, in the window: a file of several
/// bodies. The body that changed is updated; the one the file has
/// gained is offered, *1 new body* with **Add**, and added only then;
/// the one it has lost is listed, its model left as it is.
#[test]
fn a_new_body_is_offered_and_a_gone_one_listed() {
    let dir = scratch("links-bodies");
    // Two boxes apart, as one STL of two bodies; then one, then three.
    let boxes = |sizes: &[(f32, f32)]| {
        let mut stl = vec![0_u8; 80];
        stl.extend_from_slice(&(12 * u32::try_from(sizes.len()).unwrap()).to_le_bytes());
        for (k, (side, height)) in sizes.iter().enumerate() {
            let one = box_stl(*side, *side, *height);
            #[allow(clippy::cast_precision_loss, reason = "a small index")]
            let shift = 40.0 * k as f32;
            for triangle in one[84..].chunks(50) {
                stl.extend_from_slice(&triangle[..12]);
                for corner in triangle[12..48].chunks(12) {
                    let x = f32::from_le_bytes(corner[..4].try_into().unwrap()) + shift;
                    stl.extend_from_slice(&x.to_le_bytes());
                    stl.extend_from_slice(&corner[4..]);
                }
                stl.extend_from_slice(&[0_u8; 2]);
            }
        }
        stl
    };
    let file = dir.join("parts.stl");
    std::fs::write(&file, boxes(&[(20.0, 8.0), (10.0, 5.0)])).unwrap();
    let mut project = dc_app::App::new_project().expect("a new project");
    project.stock.thickness_mm = Some(20.0);
    let project = with_model(&project, &file, "parts", "parts.stl");
    assert_eq!(project.models.len(), 2, "two bodies, two models");
    let job = dir.join("job.dcv");
    std::fs::write(&job, dc_project::save(&project).unwrap()).unwrap();
    let (dialogs, sources) = (QueuedDialogs::default(), RecordedSources::default());
    let mut h = harness(
        options_with(&dir.join("config"), Some(job), &dialogs, &sources),
        1280.0,
        1300.0,
    );
    settle(&mut h);
    go_to(&mut h, "Design");
    look_twice(&mut h);

    // A third body, and the second changed.
    std::fs::write(&file, boxes(&[(20.0, 8.0), (10.0, 6.0), (12.0, 3.0)])).unwrap();
    look_twice(&mut h);
    button(&h, "Update").click();
    settle_sources(&mut h);
    assert_eq!(
        h.state().app().project().models.len(),
        2,
        "not added unasked"
    );
    let line = status(&h, "parts.stl: Z 5.0 → 6.0 mm").expect("what changed");
    assert!(
        line.accesskit_node()
            .label()
            .unwrap()
            .contains("1 new body"),
        "{:?}",
        line.accesskit_node().label()
    );
    // The offer outlasts the eight seconds.
    for _ in 0..34 {
        h.step();
    }
    settle_sources(&mut h);
    assert!(status(&h, "1 new body").is_some());
    button(&h, "Add").click();
    h.run();
    assert_eq!(h.state().app().project().models.len(), 3);
    assert!(status(&h, "1 new body").is_none());

    // The file loses its last two bodies: they are listed, and left.
    std::fs::write(&file, boxes(&[(20.0, 9.0)])).unwrap();
    look_twice(&mut h);
    button(&h, "Update").click();
    settle_sources(&mut h);
    assert_eq!(h.state().app().project().models.len(), 3, "left alone");
    let line = status(&h, "parts.stl: Z 8.0 → 9.0 mm").expect("what changed");
    let said = line.accesskit_node().label().unwrap();
    assert!(said.contains("Body 2 is gone from parts.stl"), "{said}");
    assert!(said.contains("Body 3 is gone from parts.stl"), "{said}");
    assert!(
        status(&h, "has changed").is_none(),
        "what is gone is said once, not offered again"
    );
    assert_eq!(h.state().app().source_lines().len(), 1, "S27 stays");
    std::fs::remove_dir_all(&dir).ok();
}

/// Every file an export wrote into `dir`, by name: the programs, and
/// nothing of the project or the app's own.
fn programs(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut written: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e != "dcv" && e != "stl"))
        .map(|path| {
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read(&path).unwrap(),
            )
        })
        .collect();
    written.sort();
    written
}

/// Exports from the Export step and gives back what was written beside
/// the project in `dir`.
fn export(h: &mut H, dir: &Path) -> Vec<(String, Vec<u8>)> {
    go_to(h, "Export");
    settle(h);
    h.get_by_role_and_label(Role::Button, "Export G-code")
        .click();
    h.run();
    let written = programs(dir);
    assert!(!written.is_empty(), "a program is written");
    written
}

/// The Simulate step's summary line: the small line under its title.
fn sim_summary(h: &H) -> String {
    h.query_all_by_label_contains(" operation")
        .filter_map(|node| {
            let node = node.accesskit_node();
            node.label().or_else(|| node.value())
        })
        .find(|label| label.contains(" · "))
        .unwrap_or_default()
}

/// Acceptance 194, the Simulate half (capabilities 133 and 152; open
/// question 5): Result ▸ Gouges is there only with a model in the
/// project. A Pocket across the wedge is listed by its name, the step's
/// summary line counts it, and a click on its row frames its places
/// from the Top. The threshold refuses a value outside its range in
/// place, and one above the Pocket's depth leaves *No gouges.* and a
/// summary that says nothing of them. The Model layer hides neither the
/// list nor the count. A gouge is no warning: the Simulate step's mark,
/// the Warnings count and the Export step are what they were, and the
/// program exported is byte for byte the one a window that never
/// opened Simulate writes (S22).
#[test]
fn the_model_layer_and_the_gouge_list() {
    use dc_app::steps::{State, Step};

    let dir = scratch("model-gouges");
    let dialogs = QueuedDialogs::default();

    // No model: nothing is checked, and nothing is said of gouges.
    let plain = dir.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let plaque = copy_fixture("plaque.dcv", &plain);
    let mut h = harness(
        options(&plain.join("config"), Some(plaque), &dialogs),
        1280.0,
        1500.0,
    );
    settle(&mut h);
    go_to(&mut h, "Simulate");
    settle(&mut h);
    assert!(h.query_by_label("Gouges").is_none(), "no model, no list");
    assert!(h.query_by_label("No gouges.").is_none());
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Deeper than")
            .is_none()
    );
    assert!(!sim_summary(&h).contains("gouge"), "{}", sim_summary(&h));
    drop(h);

    // The wedge with a Pocket across it, exported from a window that
    // never opens Simulate.
    let never = dir.join("never");
    std::fs::create_dir_all(&never).unwrap();
    let wedge = copy_fixture("wedge-pocket.dcv", &never);
    let mut h = harness(
        options(&never.join("config"), Some(wedge), &dialogs),
        1280.0,
        1500.0,
    );
    settle(&mut h);
    assert!(h.state().app().sim_built().is_none(), "never simulated");
    let export_state = h.state().step_states().of(Step::Export);
    let warnings = dc_app::warnings::counts(h.state().app());
    let unsimulated = export(&mut h, &never);
    assert!(h.state().app().sim_built().is_none(), "never simulated");
    drop(h);

    // The same project, simulated: its gouge is found.
    let found = dir.join("found");
    std::fs::create_dir_all(&found).unwrap();
    let wedge = copy_fixture("wedge-pocket.dcv", &found);
    let mut h = harness(
        options(&found.join("config"), Some(wedge), &dialogs),
        1280.0,
        1500.0,
    );
    settle(&mut h);
    go_to(&mut h, "Simulate");
    settle(&mut h);
    let built = h.state().app().sim_built().expect("a simulation").clone();
    assert_eq!(built.comparison.gouges.len(), 1);
    assert!(h.query_by_label("Gouges").is_some(), "the list's caption");
    let row = h.get_by_label_contains(" · 1 place · ");
    assert_eq!(row.accesskit_node().role(), Role::Button);
    let said = row.accesskit_node().label().unwrap_or_default();
    assert!(said.starts_with("Across · "), "by the operation: {said}");
    assert!(said.contains(" · up to 1.48 mm"), "{said}");
    assert!(h.query_by_label("No gouges.").is_none());
    let summary = sim_summary(&h);
    assert!(
        summary.starts_with("1 operation · ") && summary.ends_with(" · 1 gouge"),
        "the summary counts it: {summary}"
    );

    // Not a warning, not a mark, not a gate (open question 5).
    assert_eq!(h.state().step_states().of(Step::Simulate), State::Complete);
    assert_eq!(h.state().step_states().of(Step::Export), export_state);
    assert_eq!(dc_app::warnings::counts(h.state().app()), warnings);
    assert!(!h.state().warnings_open());
    assert!(
        !format!("{:?}", h.state().app().findings())
            .to_lowercase()
            .contains("gouge"),
        "no finding is about a gouge"
    );

    // A click frames its places from the Top.
    let fitted = h.state().sim_camera().expect("a camera");
    h.get_by_label_contains(" · 1 place · ").click();
    h.run();
    let camera = h.state().sim_camera().unwrap();
    assert_eq!(camera.view(), Some(dc_app::sim::View3::Top), "from the Top");
    assert!(
        camera.distance_mm < fitted.distance_mm * 0.8,
        "closer, on the gouge: {} then {}",
        fitted.distance_mm,
        camera.distance_mm
    );
    // The ramp's last 5.6 mm before its wall at X = 50, across the wedge.
    assert!(
        (camera.target.x - 47.2).abs() < 1.0 && (camera.target.y - 25.0).abs() < 1.0,
        "{:?}",
        camera.target
    );

    // The Model layer draws the model with the stock; the list and
    // the count stay, and are unchanged with it off again.
    h.get_by_role_and_label(Role::CheckBox, "Model").click();
    h.run();
    assert!(h.state().app().prefs().sim.layers.model);
    assert!(h.query_by_label_contains(" · 1 place · ").is_some());
    assert!(sim_summary(&h).ends_with(" · 1 gouge"));
    h.get_by_role_and_label(Role::CheckBox, "Model").click();
    h.run();
    assert!(!h.state().app().prefs().sim.layers.model);
    assert!(h.query_by_label_contains(" · 1 place · ").is_some());

    // The threshold: 0.1 mm at first, refused in place outside 0.02 to
    // 2 mm, and part of what the simulation is made with.
    assert!((h.state().app().prefs().sim.gouges_mm - 0.1).abs() < 1e-9);
    assert_eq!(field_value(&h, "Deeper than"), "0.1");
    type_in(&mut h, "Deeper than", "5");
    assert!(
        (h.state().app().prefs().sim.gouges_mm - 0.1).abs() < 1e-9,
        "5 mm is refused"
    );
    let described = h
        .get_by_role_and_label(Role::TextInput, "Deeper than")
        .accesskit_node()
        .description()
        .unwrap_or_default();
    assert!(
        described.starts_with("error: The threshold is from 0.02 mm to 2 mm."),
        "the field says its range: {described}"
    );
    assert!(h.query_by_label_contains(" · 1 place · ").is_some());
    type_in(&mut h, "Deeper than", "nothing");
    assert!((h.state().app().prefs().sim.gouges_mm - 0.1).abs() < 1e-9);
    let described = h
        .get_by_role_and_label(Role::TextInput, "Deeper than")
        .accesskit_node()
        .description()
        .unwrap_or_default();
    assert!(
        described.starts_with("error: "),
        "not a length: {described}"
    );

    type_in(&mut h, "Deeper than", "2");
    assert!((h.state().app().prefs().sim.gouges_mm - 2.0).abs() < 1e-9);
    let described = h
        .get_by_role_and_label(Role::TextInput, "Deeper than")
        .accesskit_node()
        .description()
        .unwrap_or_default();
    assert!(!described.starts_with("error"), "taken: {described}");
    settle(&mut h);
    assert!(h.query_by_label_contains(" · 1 place · ").is_none());
    assert!(h.query_by_label("No gouges.").is_some());
    let summary = sim_summary(&h);
    assert!(
        summary.starts_with("1 operation · ") && !summary.contains("gouge"),
        "a clean job's summary says nothing of gouges: {summary}"
    );
    let written = std::fs::read_to_string(found.join("config").join("gui.toml")).unwrap();
    assert!(written.contains("gouges_mm = 2.0"), "{written}");

    // Back under its depth, in the project's units, it is found again.
    type_in(&mut h, "Deeper than", "0.5");
    settle(&mut h);
    assert!(h.query_by_label_contains(" · 1 place · ").is_some());
    assert!(sim_summary(&h).ends_with(" · 1 gouge"));

    // S22: found and shown, the program is the one never simulated.
    assert_eq!(h.state().step_states().of(Step::Export), export_state);
    let simulated = export(&mut h, &found);
    assert_eq!(simulated, unsimulated, "a gouge changes no program");
    std::fs::remove_dir_all(&dir).ok();
}

/// A rendered frame, where this machine has a GPU (design, "Gouges";
/// `status.gouge`): from the Top, a gouged cell of the stock is tinted
/// with the gouge colour; a cell that is uncut material and no gouge is
/// in the warning colour, with Uncut material on; and a cell that is
/// both shows the gouge. With the Model layer on the model stands
/// untinted, and off again the stock has its tints back.
#[test]
fn a_frame_tints_a_gouge_and_the_gouge_wins() {
    use dc_job::sim::{GOUGE_FLAG, UNCUT_FLAG};

    let dir = scratch("model-gouge-frame");
    let project = gouged_plaque(&dir);
    let dialogs = QueuedDialogs::default();
    let Some(mut h) = wgpu_harness(
        "a_frame_tints_a_gouge_and_the_gouge_wins",
        options(&dir.join("config"), Some(project), &dialogs),
        1280.0,
        1500.0,
    ) else {
        std::fs::remove_dir_all(&dir).ok();
        return;
    };
    settle(&mut h);
    h.state_mut().app_mut().prefs_mut().sim.uncut_shown = true;
    command_key(&h, egui::Key::Num5);
    h.run();
    settle(&mut h);
    // The recess's four corners, framed from the Top by their row.
    h.get_by_label_contains("Square recess · 4 places · ")
        .click();
    h.run();
    let camera = h.state().sim_camera().expect("a camera");
    assert_eq!(camera.view(), Some(dc_app::sim::View3::Top));
    let built = h.state().app().sim_built().expect("a simulation").clone();
    let grid = *built.finished.grid();
    let flags = &built.comparison.flags;
    let (nx, ny) = (grid.nx() as usize, grid.ny() as usize);
    // A cell flagged `wanted` whose neighbours `reach` cells round are
    // all flagged the same, at one height: clear of walls and of edges.
    let inside = |wanted: u8, reach: usize| -> Option<dc_geometry::Point3> {
        let heights = built.finished.heights();
        for j in reach..ny - reach {
            for i in reach..nx - reach {
                let at = j * nx + i;
                let same = (j - reach..=j + reach).all(|y| {
                    (i - reach..=i + reach).all(|x| {
                        flags[y * nx + x] == wanted
                            && (heights[y * nx + x] - heights[at]).abs() < 1e-6
                    })
                });
                if same {
                    #[allow(clippy::cast_possible_truncation, reason = "a cell of the grid")]
                    let centre = grid.centre(i as u32, j as u32);
                    return Some(dc_geometry::Point3::new(centre.x, centre.y, heights[at]));
                }
            }
        }
        None
    };
    let gouged = inside(GOUGE_FLAG, 12).expect("a gouged cell");
    let uncut = inside(UNCUT_FLAG, 1).expect("an uncut cell off the block");
    let both = inside(GOUGE_FLAG | UNCUT_FLAG, 1).expect("a cell both gouged and uncut");
    // A cell with no flag, in the frame: the recess's floor off the block.
    let plain = dc_geometry::Point3::new(92.0, 33.0, built.finished.top_z_mm() - 6.0);
    let (i, j) = grid
        .cell_at(dc_geometry::Point::new(plain.x, plain.y))
        .unwrap();
    assert_eq!(flags[j as usize * nx + i as usize], 0);

    let palette = theme::Palette::of(h.ctx.theme());
    let token = |name: &str| {
        palette
            .tokens()
            .into_iter()
            .find(|(token, _)| *token == name)
            .unwrap_or_else(|| panic!("the theme has no token {name}"))
            .1
    };
    // A tint over the stock, as the shader mixes it: in encoded colour.
    let mixed = |tint: [u8; 3], part: f32| -> [f32; 3] {
        let stock = palette.sim_stock.to_array();
        std::array::from_fn(|k| f32::from(stock[k]) * (1.0 - part) + f32::from(tint[k]) * part)
    };
    let [r, g, b, a] = token("status.gouge").to_srgba_unmultiplied();
    assert_eq!(a, 153, "60 %");
    let error = palette.status_error.stroke.to_array();
    assert!(
        [r, g, b].iter().zip(error).all(|(a, b)| a.abs_diff(b) <= 1),
        "the error colour: {:?}",
        [r, g, b]
    );
    let gouge_colour = mixed([r, g, b], 0.6);
    let warning = palette.status_warning.stroke.to_array();
    let uncut_colour = mixed([warning[0], warning[1], warning[2]], 0.6);
    let stock_colour = mixed([0, 0, 0], 0.0);

    // A pixel's colour without its light: its channels over their sum.
    let hue = |c: [f32; 3]| -> [f32; 3] {
        let sum = (c[0] + c[1] + c[2]).max(1.0);
        [c[0] / sum, c[1] / sum, c[2] / sum]
    };
    let near = |pixel: [u8; 4], want: [f32; 3]| {
        let got = hue([
            f32::from(pixel[0]),
            f32::from(pixel[1]),
            f32::from(pixel[2]),
        ]);
        got.iter().zip(hue(want)).all(|(a, b)| (a - b).abs() < 0.02)
    };
    let sample = |h: &mut H, p: dc_geometry::Point3| -> [u8; 4] {
        let pane = h.state().layout().viewport;
        let camera = h.state().sim_camera().expect("a camera");
        let (x, y) = camera.to_screen(p).expect("in front of the eye");
        let image = h.render().expect("a frame renders");
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a pixel inside the window"
        )]
        let at = (
            (f64::from(pane.min.x) + x * f64::from(pane.width()) / camera.viewport_px.0) as u32,
            (f64::from(pane.min.y) + y * f64::from(pane.height()) / camera.viewport_px.1) as u32,
        );
        image.get_pixel(at.0, at.1).0
    };

    let pixel = sample(&mut h, gouged);
    assert!(near(pixel, gouge_colour), "a gouge: {pixel:?}");
    assert!(!near(pixel, stock_colour) && !near(pixel, uncut_colour));
    let pixel = sample(&mut h, uncut);
    assert!(near(pixel, uncut_colour), "uncut material: {pixel:?}");
    let pixel = sample(&mut h, both);
    assert!(near(pixel, gouge_colour), "both: the gouge wins: {pixel:?}");
    assert!(!near(pixel, uncut_colour), "{pixel:?}");
    let pixel = sample(&mut h, plain);
    assert!(near(pixel, stock_colour), "no flag, no tint: {pixel:?}");

    // The gouge's tint needs no switch: with Uncut material off it
    // stays, and the uncut cell is the stock's colour again.
    h.state_mut().app_mut().prefs_mut().sim.uncut_shown = false;
    h.run();
    let pixel = sample(&mut h, both);
    assert!(near(pixel, gouge_colour), "{pixel:?}");
    let pixel = sample(&mut h, uncut);
    assert!(near(pixel, stock_colour), "{pixel:?}");

    // The Model layer draws the model, untinted, and it stands
    // through the stock that was cut below it; off, the stock and its
    // tint are back.
    h.state_mut().app_mut().prefs_mut().sim.layers.model = true;
    h.run();
    let top = dc_geometry::Point3::new(gouged.x, gouged.y, built.finished.top_z_mm());
    let pixel = sample(&mut h, top);
    assert!(
        !near(pixel, gouge_colour),
        "the model is not tinted: {pixel:?}"
    );
    h.state_mut().app_mut().prefs_mut().sim.layers.model = false;
    h.run();
    let pixel = sample(&mut h, gouged);
    assert!(near(pixel, gouge_colour), "the tint is back: {pixel:?}");
    std::fs::remove_dir_all(&dir).ok();
}

/// A heightmap added through the sheet on the window `h`: the gradient
/// 80 mm wide, Top 0 and Depth 12, inverted when `inverted`.
fn added_heightmap(h: &mut H, inverted: bool) {
    drop_file(h, &fixture("models/gradient.png"));
    h.get_by_role(Role::Dialog)
        .get_by_label("Add as a model instead…")
        .click();
    settle_picture(h);
    type_in(h, "Width", "80");
    type_in(h, "Depth", "12");
    if inverted {
        h.get_by_role(Role::Dialog).get_by_label("Invert").click();
        h.run();
    }
    h.get_by_role(Role::Dialog)
        .get_by_label("Add 1 model")
        .click();
    h.run();
}

/// Top and Depth as Properties show them.
fn placing_shown(h: &H) -> [String; 2] {
    ["Top", "Depth"].map(|label| field_value(h, label))
}

/// The top and the bottom of the last instance, mm.
fn placed(h: &H) -> (f64, f64) {
    let placed = h.state().app().project().instances.last().unwrap();
    (placed.z_top_mm.unwrap(), placed.z_bottom_mm.unwrap())
}

/// The maintainer's report on phase 7 (2026-12-09): a heightmap's depth
/// typed and refused went back to the old value, with only the status
/// bar saying why. A Depth of 0 (a heightmap needs some height) is
/// refused at its field: the typed 0 stays with the reason, as every
/// refused number does (capability 52), and nothing changes; Escape
/// puts the value back.
#[test]
fn a_refused_depth_stays_in_its_field_with_the_reason() {
    let dir = scratch("model-depth-refused");
    let dialogs = QueuedDialogs::default();
    let mut h = stocked(&dir, &dialogs);
    added_heightmap(&mut h, true);
    assert_eq!(placing_shown(&h), ["0", "12"]);
    type_in(&mut h, "Depth", "5");
    assert_eq!(placing_shown(&h), ["0", "5"]);
    assert_eq!(placed(&h), (20.0, 15.0));

    type_in(&mut h, "Depth", "0");
    assert_eq!(field_value(&h, "Depth"), "0", "what was typed stays");
    let depth = h.get_by_role_and_label(Role::TextInput, "Depth");
    assert!(
        depth
            .accesskit_node()
            .description()
            .is_some_and(|said| said.contains("a length above 0")),
        "{:?}",
        depth.accesskit_node().description()
    );
    assert_eq!(placed(&h), (20.0, 15.0), "nothing changed");
    h.get_by_role_and_label(Role::TextInput, "Depth").focus();
    h.run();
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(field_value(&h, "Depth"), "5");
    std::fs::remove_dir_all(&dir).ok();
}

/// The maintainer's decision of 2026-12-09: a heightmap's Properties are
/// Top, Depth and Invert. Their case: on an 18 mm stock Top 0 and Depth
/// 5 put it from 13 to 18 mm, with no warning, with a thickness and
/// without one. Passing through Top without typing writes nothing back;
/// Top moves the model keeping its Depth; Invert moves nothing.
#[test]
fn top_depth_and_invert_in_properties() {
    for thickness in [true, false] {
        let dir = scratch("model-top-depth");
        let dialogs = QueuedDialogs::default();
        let mut h = if thickness {
            let mut h = stocked(&dir, &dialogs);
            let mut stock = h.state().app().project().stock.clone();
            stock.thickness_mm = Some(18.0);
            h.state_mut()
                .app_mut()
                .run(dc_app::Command::SetStock(stock))
                .expect("a thickness");
            h.run();
            h
        } else {
            let mut h = harness(options(&dir.join("config"), None, &dialogs), 1280.0, 900.0);
            h.run();
            h
        };
        let top_mm = if thickness { 18.0 } else { 0.0 };
        added_heightmap(&mut h, false);
        assert_eq!(placing_shown(&h), ["0", "12"]);
        type_in(&mut h, "Depth", "5");
        assert_eq!(placing_shown(&h), ["0", "5"], "{thickness}");
        assert_eq!(placed(&h), (top_mm, top_mm - 5.0));
        if thickness {
            let top = h.get_by_role_and_label(Role::TextInput, "Top");
            assert!(
                top.accesskit_node()
                    .description()
                    .is_none_or(|said| !said.contains("above the stock top")),
                "{:?}",
                top.accesskit_node().description()
            );
        }

        // Depth typed, then Top clicked into and left untouched.
        h.get_by_role_and_label(Role::TextInput, "Depth").focus();
        h.run();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run();
        h.event(egui::Event::Text("4".to_owned()));
        h.run();
        h.get_by_role_and_label(Role::TextInput, "Top").focus();
        h.run();
        h.key_press(egui::Key::Tab);
        h.run();
        h.run();
        assert_eq!(placing_shown(&h), ["0", "4"]);
        assert_eq!(placed(&h), (top_mm, top_mm - 4.0));

        // Top moves the model whole.
        type_in(&mut h, "Top", "1");
        assert_eq!(placing_shown(&h), ["1", "4"]);
        assert_eq!(placed(&h), (top_mm - 1.0, top_mm - 5.0));
        // Invert moves nothing.
        h.get_by_role_and_label(Role::Switch, "Invert").click();
        h.run();
        assert_eq!(placed(&h), (top_mm - 1.0, top_mm - 5.0));
        let ModelShape::Heightmap(heightmap) = &h.state().app().project().models[0].shape else {
            panic!("a heightmap");
        };
        assert!(!heightmap.white_is_high);
        std::fs::remove_dir_all(&dir).ok();
    }
}
