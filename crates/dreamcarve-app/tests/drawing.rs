// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Slice 9 of phase 5 (`docs/specs/phase-5/design.md`, "Test plan → The
//! window"): drawing in the window. The Draw button and its popover, the
//! tool bar, a shape drawn by clicks and by typed sizes, the tools' keys,
//! View ▸ Snapping, *Draw from scratch*, and the Properties panel's Shape
//! section (functional capabilities 81 to 85; acceptance 129 and 130).
//!
//! What a tool does with its clicks is tested with no window in
//! `dc-app` (`tests/draw.rs`, `draw_path.rs`, `draw_gear.rs`,
//! `shape.rs`); these tests hold the window to passing them on.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use common::{QueuedDialogs, click_at, copy_fixture, harness, on_screen, options, scratch};
use dc_app::{Drawing, Tool};
use dc_geometry::Point;
use dc_project::{Corner, InstanceId, Shape};
use dreamcarve_app::Shell;
use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

/// A window on the plaque, 1280 × 800, with snapping off so a point is
/// where the test puts it.
fn plaque(name: &str) -> (Harness<'static, Shell>, std::path::PathBuf) {
    let dir = scratch(name);
    let plaque = copy_fixture("plaque.dcv", &dir);
    let dialogs = QueuedDialogs::default();
    let mut h = harness(
        options(&dir.join("config"), Some(plaque), &dialogs),
        1280.0,
        800.0,
    );
    common::settle(&mut h);
    (h, dir)
}

/// A window on a new, empty project.
fn blank(name: &str) -> (Harness<'static, Shell>, std::path::PathBuf) {
    let dir = scratch(name);
    let dialogs = QueuedDialogs::default();
    let h = harness(options(&dir.join("config"), None, &dialogs), 1280.0, 800.0);
    (h, dir)
}

fn tool(h: &Harness<'_, Shell>) -> Tool {
    h.state().app().tool()
}

fn key(h: &mut Harness<'_, Shell>, key: egui::Key) {
    h.key_press(key);
    h.run();
}

/// Clicks project point `(x, y)` with snapping held off (⌘ or Ctrl).
fn click_mm(h: &mut Harness<'_, Shell>, x: f64, y: f64) {
    let at = on_screen(h, Point::new(x, y));
    click_at(h, at, egui::Modifiers::COMMAND);
}

/// Whether something on the window is labelled `text`: the tool bar's
/// prompt is also the status bar's, so there may be two.
fn says(h: &Harness<'_, Shell>, text: &str) -> bool {
    h.query_all_by_label(text).next().is_some()
}

/// Types `text` over what the field named `label` holds, and Enter.
fn type_in(h: &mut Harness<'_, Shell>, label: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, label).focus();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.event(egui::Event::Text(text.to_owned()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
}

fn labels(h: &Harness<'_, Shell>, role: Role) -> Vec<String> {
    h.query_all_by_role(role)
        .filter_map(|node| node.accesskit_node().label())
        .collect()
}

/// Capability 81, as the review of 2026-11-23 regrouped it: the tool
/// strip down the Viewport's left has a button for each group of drawing
/// tools. A click arms the tool the group holds and opens the group's
/// list beside it, each tool with its name and key; a row arms that tool
/// and makes it the one the group holds. Text, Trim and Measure have
/// buttons of their own, and Snapping lists what a point snaps to.
#[test]
fn the_tool_strip_groups_the_drawing_tools() {
    use dc_app::tool::ToolGroup;
    let (mut h, dir) = plaque("tool-strip");
    assert_eq!(tool(&h), Tool::Select);
    let listed = |h: &Harness<'_, Shell>, names: &[&str]| -> Vec<String> {
        labels(h, Role::Button)
            .into_iter()
            .filter(|label| names.contains(&label.as_str()))
            .collect()
    };
    let every = [
        "Line",
        "Arc",
        "Spline",
        "Rectangle",
        "Circle",
        "Ellipse",
        "Polygon",
        "Slot",
        "Gear",
    ];
    assert!(listed(&h, &every).is_empty(), "no list is open");

    // The shapes: the Rectangle first, then the one picked from the list.
    h.get_by_role_and_label(Role::Button, "Shape tools").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Draw(Drawing::Rectangle));
    assert_eq!(
        listed(&h, &every),
        ["Rectangle", "Circle", "Ellipse", "Polygon"]
    );
    h.get_by_role_and_label(Role::Button, "Ellipse").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Draw(Drawing::Ellipse));
    assert_eq!(h.state().app().held(ToolGroup::Shapes), Drawing::Ellipse);
    assert!(listed(&h, &every).is_empty(), "the list closed");

    // The lines, and the special ones.
    h.get_by_role_and_label(Role::Button, "Line tools").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Draw(Drawing::Line));
    assert_eq!(listed(&h, &every), ["Line", "Arc", "Spline"]);
    // Escape with the list showing closes the list and keeps the tool.
    key(&mut h, egui::Key::Escape);
    assert!(listed(&h, &every).is_empty());
    assert_eq!(tool(&h), Tool::Draw(Drawing::Line));
    h.get_by_role_and_label(Role::Button, "Line tools").click();
    h.run_steps(8);
    assert_eq!(listed(&h, &every), ["Line", "Arc", "Spline"]);
    // A press on the Viewport with the list showing is the tool's: the
    // list is no menu to dismiss first.
    click_mm(&mut h, 120.0, 20.0);
    assert!(listed(&h, &every).is_empty());
    let prompt = h.state().app().tool_bar().map(|bar| bar.prompt);
    assert!(
        prompt
            .as_deref()
            .is_some_and(|prompt| prompt.starts_with("Click the next point")),
        "the first point was taken: {prompt:?}"
    );
    key(&mut h, egui::Key::Escape);
    key(&mut h, egui::Key::Escape);
    h.get_by_role_and_label(Role::Button, "Slot and gear tools")
        .click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Draw(Drawing::Slot));
    assert_eq!(listed(&h, &every), ["Slot", "Gear"]);
    h.get_by_role_and_label(Role::Button, "Gear").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Draw(Drawing::Gear));
    assert_eq!(h.state().app().prefs().drawing_tool, Drawing::Gear);

    // Text and Measure each have a button.
    for (name, armed) in [
        ("Text", Tool::Draw(Drawing::Text)),
        ("Measure", Tool::Measure),
        ("Select", Tool::Select),
    ] {
        h.get_by_role_and_label(Role::Button, name).click();
        h.run_steps(8);
        assert_eq!(tool(&h), armed, "{name}");
    }

    // What changes what is drawn is grouped as the drawing tools are
    // (the maintainer's grouping, 2026-11-30): five buttons, each doing
    // the command of its group last used and listing the others, which
    // a choice from the list then holds.
    use dc_app::tool::{Adjust, Modify, ModifyGroup};
    let square = dc_project::InstanceId::new("i4");
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![square.clone()]));
    h.run_steps(8);
    let shown = |h: &Harness<'_, Shell>, name: &str| {
        h.query_by_role_and_label(Role::Button, name).is_some()
    };
    // Paths: Join, Trim, Repair Outline; Join first, which needs two.
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![
            square.clone(),
            dc_project::InstanceId::new("i2"),
        ]));
    h.run_steps(8);
    h.get_by_role_and_label(Role::Button, "Path tools").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Adjust(Adjust::Join), "the group's Join");
    for row in ["Join", "Trim", "Repair Outline"] {
        assert!(shown(&h, row), "the list has {row}");
    }
    h.get_by_role_and_label(Role::Button, "Trim").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Trim, "Trim from the list");
    assert_eq!(
        h.state().app().held_modify(ModifyGroup::Paths),
        Modify::Trim
    );
    key(&mut h, egui::Key::Escape);
    h.get_by_role_and_label(Role::Button, "Path tools").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Trim, "the button now holds Trim");
    key(&mut h, egui::Key::Escape);
    key(&mut h, egui::Key::Escape);
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![square.clone()]));
    h.run_steps(8);
    // Copies: Array, then Mirror from the list; each takes its values in
    // the tool bar.
    h.get_by_role_and_label(Role::Button, "Copy tools").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Adjust(Adjust::Array));
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Columns")
            .is_some(),
        "its values are in the tool bar"
    );
    h.get_by_role_and_label(Role::Button, "Mirror").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Adjust(Adjust::Mirror));
    key(&mut h, egui::Key::Escape);
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![square.clone()]));
    h.run_steps(8);
    // Corners: Chamfer, then Fillet; both the Fillet or Chamfer tool.
    h.get_by_role_and_label(Role::Button, "Corner tools")
        .click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Adjust(Adjust::FilletCorners));
    h.get_by_role_and_label(Role::Button, "Fillet").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Adjust(Adjust::FilletCorners));
    assert_eq!(
        h.state().app().held_modify(ModifyGroup::Corners),
        Modify::Fillet
    );
    key(&mut h, egui::Key::Escape);
    key(&mut h, egui::Key::Escape);
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![square.clone()]));
    h.run_steps(8);
    // Offset alone: a plain button.
    h.get_by_role_and_label(Role::Button, "Offset").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Adjust(Adjust::Offset));
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Distance")
            .is_some(),
        "its distance is in the tool bar"
    );
    key(&mut h, egui::Key::Escape);
    // Combine: the three act at once, so a click on the button only
    // opens the list (the maintainer's feedback, 2026-11-30); Weld from
    // the list acts, or says why not. Keep Tool Shapes is a box at the
    // list's foot, and ticking it leaves the list open.
    let both = vec![square.clone(), dc_project::InstanceId::new("i2")];
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(both));
    h.run_steps(8);
    let steps = h.state().app().undo_label().map(str::to_owned);
    let said = h.state().message().map(str::to_owned);
    h.get_by_role_and_label(Role::Button, "Combine shapes")
        .click();
    h.run_steps(8);
    assert_eq!(
        h.state().app().undo_label().map(str::to_owned),
        steps,
        "the button's click combined nothing"
    );
    assert_eq!(
        h.state().message().map(str::to_owned),
        said,
        "nor said anything"
    );
    for row in ["Weld", "Subtract", "Intersect", "Keep Tool Shapes"] {
        assert!(
            h.query_all_by_label(row).next().is_some(),
            "the list has {row}"
        );
    }
    assert!(!h.state().app().prefs().keep_tool_shapes);
    h.get_all_by_label("Keep Tool Shapes")
        .last()
        .unwrap()
        .click();
    h.run_steps(8);
    assert!(
        h.state().app().prefs().keep_tool_shapes,
        "ticked from the list"
    );
    assert!(
        h.query_by_role_and_label(Role::Button, "Weld").is_some(),
        "the list is still open"
    );
    h.get_by_role_and_label(Role::Button, "Weld").click();
    h.run_steps(8);
    let after = h.state().app().undo_label().map(str::to_owned);
    assert!(
        after != steps || h.state().message().map(str::to_owned) != said,
        "Weld from the list acted, or said why not"
    );
    assert!(
        h.query_by_role_and_label(Role::Button, "Subtract")
            .is_none(),
        "a command chosen closes the list"
    );

    // Snapping: the master switch and a tick for each kind.
    assert!(h.state().app().prefs().snap.enabled);
    let button = h.get_by_role_and_label(Role::Button, "Snapping").rect();
    h.get_by_role_and_label(Role::Button, "Snapping").click();
    h.run_steps(8);
    for kind in ["Endpoint", "Midpoint", "Center", "Grid"] {
        assert!(
            h.query_all_by_label(kind).next().is_some(),
            "the list has {kind}"
        );
    }
    // The list's own Snapping row, which is not the strip's button.
    h.query_all_by_label("Snapping")
        .find(|node| node.rect() != button)
        .expect("the list's Snapping row")
        .click();
    h.run_steps(8);
    assert!(!h.state().app().prefs().snap.enabled, "switched off there");
    assert!(
        h.query_all_by_label("Endpoint").next().is_some(),
        "the list stays open while it is set"
    );
    key(&mut h, egui::Key::Escape);
    h.run_steps(8);

    // Sketch options (the maintainer's feedback, 2026-11-30): Draw as
    // Construction and Keep Tool Shapes, set in turn with the list open.
    let construction = h.state().app().drawing_construction();
    let keep = h.state().app().prefs().keep_tool_shapes;
    h.get_by_role_and_label(Role::Button, "Sketch options")
        .click();
    h.run_steps(8);
    h.get_by_role_and_label(Role::Button, "Draw as Construction")
        .click();
    h.run_steps(8);
    assert_eq!(h.state().app().drawing_construction(), !construction);
    h.get_by_role_and_label(Role::Button, "Keep Tool Shapes")
        .click();
    h.run_steps(8);
    assert_eq!(h.state().app().prefs().keep_tool_shapes, !keep);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The menus' options are boxes that leave the menu open (the
/// maintainer's feedback, 2026-11-30): Shape ▸ Keep Tool Shapes and
/// Construction can be set in turn, and the menu closes on a command.
#[test]
fn a_menu_option_leaves_its_menu_open() {
    let (mut h, dir) = plaque("menu-options-open");
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![
            dc_project::InstanceId::new("i4"),
        ]));
    h.run_steps(8);
    h.get_by_label("Shape").click();
    h.run_steps(8);
    assert!(!h.state().app().prefs().keep_tool_shapes);
    h.get_by_role_and_label(Role::Button, "Keep Tool Shapes")
        .click();
    h.run_steps(8);
    assert!(h.state().app().prefs().keep_tool_shapes, "ticked");
    assert!(
        h.query_by_role_and_label(Role::Button, "Construction")
            .is_some(),
        "the Shape menu is still open"
    );
    h.get_by_role_and_label(Role::Button, "Construction")
        .click();
    h.run_steps(8);
    let square = h
        .state()
        .app()
        .project()
        .instances
        .iter()
        .find(|instance| instance.id.as_str() == "i4")
        .map(|instance| instance.construction);
    assert_eq!(square, Some(true), "the square is construction geometry");
    assert!(
        h.query_by_role_and_label(Role::Button, "Keep Tool Shapes")
            .is_some(),
        "and the menu is open still"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Capability 81: a modify command the selection does not suit cannot be
/// chosen. With nothing selected, Combine shapes, Copy tools and Offset
/// are off; Path tools stays on for Trim, but its click arms nothing
/// while it shows Join: it opens the list, where Join and Repair Outline
/// are dimmed and say what they need. Corner tools needs no selection.
#[test]
fn modify_commands_the_selection_does_not_suit_are_dimmed() {
    use dc_app::tool::Adjust;
    let (mut h, dir) = plaque("modify-dimmed");
    h.state_mut().app_mut().select(dc_app::Selection::Nothing);
    h.run_steps(8);
    let off = |h: &Harness<'_, Shell>, name: &str| {
        h.get_by_role_and_label(Role::Button, name)
            .accesskit_node()
            .is_disabled()
    };
    for group in ["Combine shapes", "Copy tools", "Offset"] {
        assert!(off(&h, group), "{group} is off with nothing selected");
    }
    for group in ["Corner tools", "Path tools"] {
        assert!(!off(&h, group), "{group} has a command that needs nothing");
    }
    h.get_by_role_and_label(Role::Button, "Path tools").click();
    h.run_steps(8);
    assert_eq!(
        tool(&h),
        Tool::Select,
        "Join is not armed with nothing to join"
    );
    assert!(off(&h, "Join"), "Join is dimmed in the list");
    assert!(off(&h, "Repair Outline"), "Repair Outline is dimmed");
    assert!(!off(&h, "Trim"), "Trim needs nothing selected");
    h.get_by_role_and_label(Role::Button, "Join").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Select, "a dimmed row takes no click");
    h.get_by_role_and_label(Role::Button, "Trim").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Trim);
    key(&mut h, egui::Key::Escape);
    key(&mut h, egui::Key::Escape);

    // One shape: Offset and the copies come on; combining still needs two.
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![
            dc_project::InstanceId::new("i4"),
        ]));
    h.run_steps(8);
    for group in ["Copy tools", "Offset"] {
        assert!(!off(&h, group), "{group} is on with a shape selected");
    }
    assert!(off(&h, "Combine shapes"), "combining needs two shapes");
    h.get_by_role_and_label(Role::Button, "Offset").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Adjust(Adjust::Offset));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Capability 81: while a tool is armed the tool bar floats over the
/// Viewport with the tool's name, what the next click does and the
/// fields of the step; the status bar says the same; the selection's
/// handles are gone and a click selects nothing.
#[test]
fn arming_a_tool_shows_its_bar() {
    let (mut h, dir) = plaque("tool-bar");
    assert!(!says(&h, "Click the first corner"));
    key(&mut h, egui::Key::M);
    assert_eq!(tool(&h), Tool::Draw(Drawing::Rectangle));
    let pane = h.state().layout().viewport;
    let prompt = h
        .query_all_by_label("Click the first corner")
        .map(|node| node.rect())
        .find(|rect| pane.contains_rect(*rect))
        .expect("the tool bar's prompt is over the Viewport");
    assert!(
        prompt.top() < pane.top() + 120.0,
        "the bar floats at the Viewport's top: {prompt:?}"
    );
    assert!((prompt.center().x - pane.center().x).abs() < pane.width() / 2.0);
    // Before the first point: X and Y from the origin.
    let fields: Vec<String> = labels(&h, Role::TextInput);
    assert!(fields.contains(&"X".to_owned()) && fields.contains(&"Y".to_owned()));
    // The status bar's pointer cell says the same.
    assert!(
        h.query_all_by_label("Click the first corner").count() >= 2,
        "the bar and the status bar both say what the next click does"
    );

    // A click on a shape is the tool's first corner, not a selection.
    let before = h.state().app().selection().clone();
    click_mm(&mut h, 70.0, 33.0);
    assert_eq!(h.state().app().selection(), &before);
    assert!(says(&h, "Click the opposite corner, or type its size"));
    let fields: Vec<String> = labels(&h, Role::TextInput);
    assert!(fields.contains(&"W".to_owned()) && fields.contains(&"H".to_owned()));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Acceptance 129: with the Rectangle armed, two clicks on the Viewport
/// draw a rectangle between them, one undo step, and the tool stays
/// armed for the next.
#[test]
fn two_clicks_draw_a_rectangle() {
    let (mut h, dir) = plaque("two-clicks");
    let before = h.state().app().project().instances.len();
    key(&mut h, egui::Key::M);
    click_mm(&mut h, 10.0, 60.0);
    assert_eq!(h.state().app().project().instances.len(), before);
    // The preview follows the pointer.
    let to = on_screen(&h, Point::new(40.0, 80.0));
    h.event(egui::Event::PointerMoved(to));
    h.run();
    assert_eq!(h.state().app().draft().outlines.len(), 1);
    click_mm(&mut h, 40.0, 80.0);

    let app = h.state().app();
    let project = app.project();
    assert_eq!(project.instances.len(), before + 1);
    let drawn = project.instances.last().unwrap();
    assert_eq!(drawn.name, "Rectangle 1");
    let Some(Shape::Rectangle {
        width_mm,
        height_mm,
        corner,
    }) = project.definitions[&drawn.definition].shape.clone()
    else {
        panic!("a rectangle");
    };
    // A click lands on a pixel: within a pixel's worth of the sizes.
    let px_mm = 1.0 / app.view().camera.px_per_mm;
    assert!((width_mm - 30.0).abs() <= px_mm && (height_mm - 20.0).abs() <= px_mm);
    assert_eq!(corner, Corner::Square);
    assert_eq!(app.undo_label(), Some("Draw “Rectangle 1”"));
    assert_eq!(tool(&h), Tool::Draw(Drawing::Rectangle), "it stays armed");
    assert!(says(&h, "Click the first corner"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Capability 83: a size typed in the tool bar is pinned, and Enter in
/// the field commits the step with the fields as they read.
#[test]
fn typed_sizes_commit_on_enter() {
    let (mut h, dir) = plaque("typed-sizes");
    let before = h.state().app().project().instances.len();
    key(&mut h, egui::Key::M);
    click_mm(&mut h, 10.0, 60.0);
    let to = on_screen(&h, Point::new(30.0, 75.0));
    h.event(egui::Event::PointerMoved(to));
    h.run();

    // Tab, with nothing focused, goes to the bar's first field, its text
    // selected: typing replaces what the pointer gave.
    key(&mut h, egui::Key::Tab);
    assert!(
        h.get_by_role_and_label(Role::TextInput, "W").is_focused(),
        "Tab goes to the first field"
    );
    h.event(egui::Event::Text("42".to_owned()));
    h.run();
    // Tab leaves the field, which writes it: the width is pinned, and
    // the height has the keyboard.
    key(&mut h, egui::Key::Tab);
    let bar = h.state().app().tool_bar().unwrap();
    let w = &bar.fields[0];
    assert!(w.pinned && w.text == "42", "{w:?}");
    assert_eq!(h.state().app().project().instances.len(), before);
    assert!(h.get_by_role_and_label(Role::TextInput, "H").is_focused());
    h.event(egui::Event::Text("17.5".to_owned()));
    h.run();
    key(&mut h, egui::Key::Enter);

    let project = h.state().app().project();
    assert_eq!(project.instances.len(), before + 1);
    let drawn = project.instances.last().unwrap();
    assert_eq!(
        project.definitions[&drawn.definition].shape,
        Some(Shape::Rectangle {
            width_mm: 42.0,
            height_mm: 17.5,
            corner: Corner::Square,
        })
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Capability 81: each tool's key arms it; Escape steps out of what the
/// tool has begun, then out of the tool; `V` puts a tool down; `T` still
/// turns the Tab tool on and off.
#[test]
fn tool_keys_arm_and_escape_disarms() {
    let (mut h, dir) = plaque("tool-keys");
    for (pressed, drawing) in [
        (egui::Key::P, Drawing::Line),
        (egui::Key::A, Drawing::Arc),
        (egui::Key::S, Drawing::Spline),
        (egui::Key::M, Drawing::Rectangle),
        (egui::Key::C, Drawing::Circle),
        (egui::Key::E, Drawing::Ellipse),
        (egui::Key::G, Drawing::Polygon),
        (egui::Key::O, Drawing::Slot),
    ] {
        key(&mut h, pressed);
        assert_eq!(tool(&h), Tool::Draw(drawing), "{pressed:?}");
    }
    key(&mut h, egui::Key::V);
    assert_eq!(tool(&h), Tool::Select);
    key(&mut h, egui::Key::T);
    assert_eq!(tool(&h), Tool::Tab);
    key(&mut h, egui::Key::T);
    assert_eq!(tool(&h), Tool::Select);
    key(&mut h, egui::Key::T);
    key(&mut h, egui::Key::Escape);
    assert_eq!(tool(&h), Tool::Select, "Escape puts the Tab tool down");

    // Escape: the draft first, then the tool. Delete is the tool's too.
    let before = h.state().app().project().instances.len();
    let shape = h.state().app().project().instances[0].id.clone();
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![shape]));
    key(&mut h, egui::Key::P);
    click_mm(&mut h, 10.0, 60.0);
    click_mm(&mut h, 30.0, 60.0);
    click_mm(&mut h, 30.0, 75.0);
    key(&mut h, egui::Key::Backspace);
    assert_eq!(
        h.state().app().project().instances.len(),
        before,
        "Backspace took back a point and deleted nothing"
    );
    key(&mut h, egui::Key::Enter);
    assert_eq!(h.state().app().project().instances.len(), before + 1);
    assert_eq!(
        h.state().app().project().instances.last().unwrap().name,
        "Line 1"
    );
    click_mm(&mut h, 10.0, 60.0);
    key(&mut h, egui::Key::Escape);
    assert_eq!(tool(&h), Tool::Draw(Drawing::Line), "the draft went");
    key(&mut h, egui::Key::Escape);
    assert_eq!(tool(&h), Tool::Select);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Capability 82: View ▸ Snapping has the master switch and a tick per
/// kind; ⇧S toggles the switch; the choice is the app's, kept in
/// `gui.toml`.
#[test]
fn the_snapping_menu_toggles_a_kind() {
    let (mut h, dir) = plaque("snapping-menu");
    let snap = |h: &Harness<'_, Shell>| h.state().app().prefs().snap.clone();
    assert!(snap(&h).enabled);
    assert!(snap(&h).kinds.contains(&dc_app::SnapKind::Midpoint));
    assert!(!snap(&h).kinds.contains(&dc_app::SnapKind::Perpendicular));

    // The switch is a row of the View menu, with its key; the kinds are
    // under Snap To.
    h.get_by_role_and_label(Role::Button, "View").click();
    h.run();
    let switch = h
        .query_all_by_role(Role::Button)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.starts_with("Snapping "))
        })
        .expect("View has the Snapping switch");
    assert_eq!(
        switch.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    h.get_by_role_and_label(Role::Button, "Snap To").click();
    h.run();
    for kind in [
        "Endpoint",
        "Midpoint",
        "Center",
        "Intersection",
        "On outline",
        "Perpendicular",
        "Grid",
    ] {
        // *Grid* is also the menu beside this one.
        assert!(
            h.query_all_by_role_and_label(Role::Button, kind)
                .next()
                .is_some(),
            "{kind}"
        );
    }
    h.get_by_role_and_label(Role::Button, "Perpendicular")
        .click();
    h.run();
    assert!(snap(&h).kinds.contains(&dc_app::SnapKind::Perpendicular));
    assert!(
        h.query_by_role_and_label(Role::Button, "Endpoint")
            .is_some(),
        "the menu stays open while its options are set"
    );
    // Escape closes the menus, so the keys go to the Viewport again.
    key(&mut h, egui::Key::Escape);
    key(&mut h, egui::Key::Escape);
    h.run();

    // ⇧S: off, then on again.
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::S);
    h.run();
    assert!(!snap(&h).enabled);
    assert_eq!(tool(&h), Tool::Select, "⇧S is not the Spline's S");
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::S);
    h.run();
    assert!(snap(&h).enabled);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Acceptance 130: on a new project the start screen's *Draw from
/// scratch* arms the drawing tool on the empty stock, the Design step
/// open; a shape drawn there is the project's first.
#[test]
fn draw_from_scratch_opens_design() {
    let (mut h, dir) = blank("draw-from-scratch");
    assert!(
        h.query_by_label("Start with a drawing").is_some(),
        "the start screen"
    );
    h.get_by_role_and_label(Role::Button, "Draw from scratch")
        .click();
    h.run();
    assert_eq!(tool(&h), Tool::Draw(Drawing::Rectangle));
    assert!(
        h.query_by_label("Start with a drawing").is_none(),
        "the stock shows, to draw on"
    );
    assert!(says(&h, "Click the first corner"));
    click_mm(&mut h, 20.0, 20.0);
    click_mm(&mut h, 60.0, 50.0);
    assert_eq!(h.state().app().project().instances.len(), 1);
    // Put down, the tool leaves the drawing: the start screen stays gone.
    key(&mut h, egui::Key::V);
    assert!(h.query_by_label("Start with a drawing").is_none());
    // Deleted again, the project has nothing in it, but it is no new
    // project: the stock stays, to draw on (review, 2026-11-23).
    let drawn = h.state().app().project().instances[0].id.clone();
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![drawn]));
    h.run();
    key(&mut h, egui::Key::Delete);
    assert!(h.state().app().project().instances.is_empty());
    assert!(
        h.query_by_label("Start with a drawing").is_none(),
        "deleting every shape does not go back to the start screen"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Capability 84: the drawn shape, selected, shows its sizes in the
/// Properties panel's Shape section; a size typed there is one undo step
/// named for it, and Shape ▸ Convert to Path takes the section away.
#[test]
fn the_shape_section_edits_a_size() {
    let (mut h, dir) = plaque("shape-section");
    key(&mut h, egui::Key::M);
    click_mm(&mut h, 10.0, 60.0);
    click_mm(&mut h, 40.0, 80.0);
    key(&mut h, egui::Key::V);
    let drawn = h
        .state()
        .app()
        .project()
        .instances
        .last()
        .unwrap()
        .id
        .clone();
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![drawn]));
    h.run();

    assert!(
        h.query_by_role_and_label(Role::TextInput, "Width")
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Height")
            .is_some()
    );
    type_in(&mut h, "Width", "50");
    let app = h.state().app();
    assert_eq!(app.undo_label(), Some("Set width of “Rectangle 1”"));
    let definition =
        &app.project().definitions[&app.project().instances.last().unwrap().definition];
    let Some(Shape::Rectangle { width_mm, .. }) = definition.shape else {
        panic!("a rectangle");
    };
    assert!((width_mm - 50.0).abs() < 1e-9);

    // Rounded corners bring the corner size's row.
    h.get_by_role_and_label(Role::RadioButton, "Rounded")
        .click();
    h.run();
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Corner size")
            .is_some()
    );
    assert_eq!(
        h.state().app().undo_label(),
        Some("Set corners of “Rectangle 1”")
    );

    h.get_by_role_and_label(Role::Button, "Shape").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "Convert to Path")
        .click();
    h.run();
    assert_eq!(
        h.state().app().undo_label(),
        Some("Convert “Rectangle 1” to a path")
    );
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Width")
            .is_none()
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Capability 86 in the window, as the maintainer asked on 2026-11-30:
/// the Gear tool's sizes and choices are in the tool bar from the moment
/// it is armed, as the Polygon's sides are; Enter in one sets it and
/// takes no point, and the second click places the gear with them.
#[test]
fn the_gear_tool_shows_its_sizes() {
    let (mut h, dir) = blank("gear-tool");
    h.get_by_role_and_label(Role::Button, "Draw from scratch")
        .click();
    h.run();
    h.get_by_role_and_label(Role::Button, "Slot and gear tools")
        .click();
    h.run_steps(8);
    h.get_by_role_and_label(Role::Button, "Gear").click();
    h.run_steps(8);
    assert_eq!(tool(&h), Tool::Draw(Drawing::Gear));
    assert!(says(&h, "Click the center"));
    let fields = labels(&h, Role::TextInput);
    for field in ["Teeth", "Pressure angle", "Whole depth", "Bore diameter"] {
        assert!(fields.contains(&field.to_owned()), "{field}: {fields:?}");
    }
    assert!(
        h.query_by_role_and_label(Role::RadioButton, "Involute")
            .is_some()
    );
    // Enter in an option's field writes the option and takes no point.
    type_in(&mut h, "Teeth", "30");
    assert_eq!(h.state().app().prefs().drawing.gear.teeth, 30);
    assert!(says(&h, "Click the center"), "no centre was taken");

    click_mm(&mut h, 50.0, 50.0);
    assert!(says(
        &h,
        "Click a point on the outside circle, or type its diameter"
    ));
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Outside diameter")
            .is_some()
    );
    click_mm(&mut h, 70.0, 50.0);
    h.run_steps(8);
    let project = h.state().app().project();
    assert_eq!(project.instances.len(), 1, "{:?}", h.state().message());
    assert_eq!(project.instances[0].name, "Gear 1");
    let definition = &project.definitions[&project.instances[0].definition];
    let Some(Shape::Gear { teeth, .. }) = definition.shape else {
        panic!("a gear");
    };
    assert_eq!(teeth, 30, "the teeth set before it was placed");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The width a label `text` takes as a chosen segment draws it, in the
/// theme's Medium face: the wider of the two faces a segment uses.
fn label_px(h: &Harness<'_, Shell>, text: &str) -> f32 {
    let font = egui::TextStyle::Name(dreamcarve_app::theme::MEDIUM_STYLE.into())
        .resolve(&h.ctx.global_style());
    h.ctx.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
            .size()
            .x
    })
}

/// Capabilities 85 and 85b in the window: the Rectangle's corners and
/// the Polygon's sides and measure are set in the tool bar, before the
/// shape is drawn. The Polygon's measure reads **Inscribed** and
/// **Circumscribed** (the maintainer's request of 2026-11-30), each
/// segment wide enough for its whole label.
#[test]
fn the_tool_bar_sets_a_tools_options() {
    let (mut h, dir) = plaque("tool-options");
    key(&mut h, egui::Key::M);
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Corner size")
            .is_none(),
        "square corners have no size"
    );
    h.get_by_role_and_label(Role::RadioButton, "Rounded")
        .click();
    h.run_steps(8);
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Corner size")
            .is_some()
    );
    click_mm(&mut h, 10.0, 60.0);
    click_mm(&mut h, 40.0, 80.0);
    let project = h.state().app().project();
    let drawn = project.instances.last().unwrap();
    let Some(Shape::Rectangle { corner, .. }) = project.definitions[&drawn.definition].shape else {
        panic!("a rectangle");
    };
    assert_eq!(corner, Corner::Rounded { radius_mm: 5.0 });

    key(&mut h, egui::Key::G);
    h.run_steps(8);
    // Each of the measure's labels fits its segment, with room to spare,
    // in the window's default size.
    for label in ["Inscribed", "Circumscribed"] {
        let segment = h.get_by_role_and_label(Role::RadioButton, label).rect();
        let text = label_px(&h, label);
        assert!(
            segment.width() >= text + 8.0,
            "{label} is {text} px wide in a segment of {} px",
            segment.width()
        );
    }
    let inscribed = h
        .get_by_role_and_label(Role::RadioButton, "Inscribed")
        .rect();
    let circumscribed = h
        .get_by_role_and_label(Role::RadioButton, "Circumscribed")
        .rect();
    assert!(
        inscribed.right() <= circumscribed.left() + 0.5,
        "the segments do not overlap: {inscribed:?} {circumscribed:?}"
    );
    h.get_by_role_and_label(Role::RadioButton, "Circumscribed")
        .click();
    h.run_steps(8);
    assert_eq!(
        h.state().app().prefs().drawing.polygon_measured,
        dc_project::Measured::Flats
    );
    assert!(says(&h, "Click the center"));
    h.get_by_role_and_label(Role::RadioButton, "Inscribed")
        .click();
    h.run_steps(8);
    // Enter in an option's field writes the option and takes no point.
    type_in(&mut h, "Sides", "8");
    assert_eq!(h.state().app().prefs().drawing.polygon_sides, 8);
    assert!(says(&h, "Click the center"), "no centre was taken");
    click_mm(&mut h, 20.0, 70.0);
    click_mm(&mut h, 28.0, 70.0);
    assert_eq!(
        h.state().app().project().instances.last().unwrap().name,
        "Octagon 1"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// From the testers of 0.6.0-alpha.1: Enter in a field goes on to the
/// next field not yet typed in, as VCarve users type X, Enter, Y, Enter;
/// only from the last such field does it commit the step. The first
/// corner of a rectangle is placed at the X and Y typed, not at the Y
/// the pointer happened to give.
#[test]
fn enter_goes_on_to_the_next_field_before_it_commits() {
    let (mut h, dir) = plaque("enter-next-field");
    key(&mut h, egui::Key::M);
    let away = on_screen(&h, Point::new(120.0, 90.0));
    h.event(egui::Event::PointerMoved(away));
    h.run();
    key(&mut h, egui::Key::Tab);
    assert!(h.get_by_role_and_label(Role::TextInput, "X").is_focused());
    h.event(egui::Event::Text("20".to_owned()));
    h.run();
    key(&mut h, egui::Key::Enter);
    let bar = h.state().app().tool_bar().unwrap();
    let names: Vec<&str> = bar.fields.iter().map(|f| f.label.as_str()).collect();
    assert_eq!(names, ["X", "Y"], "still the first corner");
    assert!(bar.fields[0].pinned && !bar.fields[1].pinned);
    assert!(
        h.get_by_role_and_label(Role::TextInput, "Y").is_focused(),
        "Enter went on to Y"
    );
    h.event(egui::Event::Text("30".to_owned()));
    h.run();
    key(&mut h, egui::Key::Enter);
    let bar = h.state().app().tool_bar().unwrap();
    let names: Vec<&str> = bar.fields.iter().map(|f| f.label.as_str()).collect();
    assert_eq!(names, ["W", "H"], "the corner is placed");
    // The opposite corner typed the same way: W, Enter, H, Enter.
    h.event(egui::Event::PointerMoved(on_screen(
        &h,
        Point::new(150.0, 110.0),
    )));
    h.run();
    key(&mut h, egui::Key::Tab);
    h.event(egui::Event::Text("40".to_owned()));
    h.run();
    key(&mut h, egui::Key::Enter);
    let before = h.state().app().project().instances.len();
    h.event(egui::Event::Text("25".to_owned()));
    h.run();
    key(&mut h, egui::Key::Enter);
    let project = h.state().app().project();
    assert_eq!(project.instances.len(), before + 1);
    let drawn = project.instances.last().unwrap();
    let bounds = dc_app::properties::placement(project, std::slice::from_ref(&drawn.id))
        .unwrap()
        .bounds;
    assert!(
        (bounds.min.x - 20.0).abs() < 1e-9 && (bounds.min.y - 30.0).abs() < 1e-9,
        "{bounds:?}"
    );
    assert!((bounds.width_mm() - 40.0).abs() < 1e-9 && (bounds.height_mm() - 25.0).abs() < 1e-9);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The plaque with one shape of every kind added beside it, saved to
/// `dir`: each name with its instance's id.
fn every_kind(dir: &std::path::Path) -> (std::path::PathBuf, Vec<(&'static str, InstanceId)>) {
    use dc_geometry::shapes::gear::Gear;
    use dc_geometry::{Path, PathNode, Span, Transform};
    use dc_project::{Align, DefinitionId, FeatureDefinition, FontRef, Measured};
    let bytes = std::fs::read(common::fixture("plaque.dcv")).unwrap();
    let mut project = dc_project::load(&bytes).unwrap().project;
    let tolerance_mm = project.flatten_tolerance_mm;
    let arc = |x: f64, y: f64| PathNode {
        span: Span::Arc { bulge: 0.5 },
        ..PathNode::line(x, y)
    };
    let curve = |x: f64, y: f64| PathNode {
        span: Span::Cubic {
            handle_out: Point::new(x + 5.0, y + 8.0),
            handle_in: Point::new(x + 15.0, y + 8.0),
        },
        ..PathNode::line(x, y)
    };
    let open = |nodes: Vec<PathNode>| Path::new(nodes, false);
    let path = |path: Path| {
        let profiles = vec![path.to_polyline(tolerance_mm)];
        let shape = path.has_curves().then(|| Shape::Path { paths: vec![path] });
        (shape, profiles)
    };
    let parametric = |shape: Shape| {
        let profiles = shape.outline(tolerance_mm).unwrap().unwrap();
        (Some(shape), profiles)
    };
    let text_outline = parametric(Shape::Rectangle {
        width_mm: 10.0,
        height_mm: 10.0,
        corner: Corner::Square,
    })
    .1;
    let kinds = [
        (
            "Line",
            path(open(vec![
                PathNode::line(0.0, 0.0),
                PathNode::line(30.0, 0.0),
            ])),
        ),
        (
            "Arc",
            path(open(vec![arc(0.0, 0.0), PathNode::line(30.0, 0.0)])),
        ),
        (
            "Spline",
            path(open(vec![
                curve(0.0, 0.0),
                curve(20.0, 0.0),
                PathNode::line(40.0, 0.0),
            ])),
        ),
        (
            "Path",
            path(open(vec![
                PathNode::line(0.0, 0.0),
                arc(20.0, 0.0),
                PathNode::line(40.0, 0.0),
            ])),
        ),
        (
            "Rectangle",
            parametric(Shape::Rectangle {
                width_mm: 30.0,
                height_mm: 20.0,
                corner: Corner::Square,
            }),
        ),
        ("Circle", parametric(Shape::Circle { diameter_mm: 20.0 })),
        (
            "Ellipse",
            parametric(Shape::Ellipse {
                width_mm: 30.0,
                height_mm: 20.0,
            }),
        ),
        (
            "Hexagon",
            parametric(Shape::Polygon {
                sides: 6,
                radius_mm: 10.0,
                measured: Measured::Corners,
            }),
        ),
        (
            "Slot",
            parametric(Shape::Slot {
                length_mm: 30.0,
                width_mm: 10.0,
            }),
        ),
        (
            "Gear",
            parametric(Shape::from_gear(&Gear::with_defaults(15.0))),
        ),
        (
            "Text",
            (
                Some(Shape::Text {
                    text: "HI".into(),
                    font: FontRef {
                        family: "Inter".into(),
                        style: "Regular".into(),
                    },
                    height_mm: 10.0,
                    letter_spacing_fraction: 0.0,
                    line_spacing_fraction: 1.0,
                    align: Align::Centre,
                }),
                text_outline,
            ),
        ),
    ];
    let template = project.instances[0].clone();
    let mut ids = Vec::new();
    for (at, (kind, (shape, profiles))) in kinds.into_iter().enumerate() {
        let definition = DefinitionId::new(format!("d_kind{at}"));
        project.definitions.insert(
            definition.clone(),
            FeatureDefinition {
                id: definition.clone(),
                name: format!("{kind} drawn"),
                shape,
                profiles,
                model: None,
            },
        );
        let id = InstanceId::new(format!("i_kind{at}"));
        #[allow(clippy::cast_precision_loss, reason = "eleven kinds")]
        let x_mm = 10.0 + 10.0 * at as f64;
        project.instances.push(dc_project::FeatureInstance {
            id: id.clone(),
            definition,
            transform: Transform::translate(x_mm, 10.0),
            name: format!("{kind} drawn"),
            group: None,
            locked: false,
            construction: false,
            ..template.clone()
        });
        ids.push((kind, id));
    }
    let path = dir.join("every-kind.dcv");
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    (path, ids)
}

/// The maintainer's testing of 2026-11-30: "The properties pane is not
/// consistently titled. Most of the closed shapes show the type of shape
/// it is but the open shapes (line, arc, spline, path, etc.) do not. All
/// should show this info." With one shape selected, the Inspector's
/// Properties open with a heading saying what it is, whatever kind it
/// is, under the title with its name (functional 58); several shapes
/// say the kind they share, or *Mixed shapes*.
#[test]
fn properties_say_what_every_shape_is() {
    let dir = scratch("every-kind");
    let (path, ids) = every_kind(&dir);
    let dialogs = QueuedDialogs::default();
    let mut h = harness(
        options(&dir.join("config"), Some(path), &dialogs),
        1280.0,
        800.0,
    );
    common::settle(&mut h);
    let heading = |h: &Harness<'_, Shell>, kind: &str| {
        h.query_by_role_and_label(Role::Heading, kind).is_some()
    };
    let select = |h: &mut Harness<'_, Shell>, ids: Vec<InstanceId>| {
        h.state_mut()
            .app_mut()
            .select(dc_app::Selection::Instances(ids));
        h.run_steps(4);
    };
    for (kind, id) in &ids {
        select(&mut h, vec![id.clone()]);
        assert!(
            h.query_by_label(&format!("Properties · {kind} drawn"))
                .is_some(),
            "{kind}: the title names the shape"
        );
        assert!(heading(&h, kind), "{kind}: the heading says what it is");
        // No other kind's heading shows.
        for (other, _) in ids.iter().filter(|(other, _)| other != kind) {
            assert!(!heading(&h, other), "{kind} is not headed {other}");
        }
    }
    let id_of = |kind: &str| {
        ids.iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, id)| id.clone())
            .unwrap()
    };
    select(&mut h, vec![id_of("Line"), id_of("Arc"), id_of("Spline")]);
    assert!(h.query_by_label("Properties · 3 shapes").is_some());
    assert!(heading(&h, "Paths"));
    select(&mut h, vec![id_of("Rectangle"), id_of("Line")]);
    assert!(heading(&h, "Mixed shapes"));
    std::fs::remove_dir_all(&dir).ok();
}
