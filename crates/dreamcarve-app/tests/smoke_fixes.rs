// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What the maintainer's smoke test of the alpha found, each held by a
//! window test through the accessibility tree (2026-11-20): a field left
//! by any means keeps what was typed (capability 52), the Tool Library's
//! columns and size, the Inlay's Band margin and Board thickness rows,
//! help for every field, a stepover's distance, the Export step's one
//! Programs control, every tool of one program for all tools, the step's
//! button and its result sheet, and a quote in a name.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::float_cmp,
    reason = "test code reports failure by panicking"
)]

mod common;

use common::{
    QueuedDialogs, click_at, command_key, copy_fixture, go_to, harness, open_operation, options,
    scratch,
};
use dreamcarve_app::Shell;
use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

/// The plaque, open in a 1280 × 800 window, with its scratch directory.
fn plaque(name: &str) -> (Harness<'static, Shell>, std::path::PathBuf, QueuedDialogs) {
    let dir = scratch(name);
    let plaque = copy_fixture("plaque.dcv", &dir);
    let dialogs = QueuedDialogs::default();
    let h = harness(
        options(&dir.join("config"), Some(plaque), &dialogs),
        1280.0,
        800.0,
    );
    (h, dir, dialogs)
}

/// Focuses the text field named `label`, selects what it holds and types
/// `text` over it, leaving the field focused.
fn type_into(h: &mut Harness<'_, Shell>, label: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, label).focus();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.event(egui::Event::Text(text.to_owned()));
    h.run();
}

/// The centre of the node `role` named `label`, in window points.
fn centre_of(h: &Harness<'_, Shell>, role: Role, label: &str) -> egui::Pos2 {
    h.get_by_role_and_label(role, label).rect().center()
}

/// The undo steps the shell's app holds.
fn undo_steps(h: &Harness<'_, Shell>) -> usize {
    h.state().app().history().undo_labels().count()
}

/// The stock's width, mm.
fn stock_width(h: &Harness<'_, Shell>) -> f64 {
    h.state().app().project().stock.width_mm
}

/// Capability 52 and `experience.md`, section 7, "Text field with
/// trailing unit": a typed field is written when it is left, however it
/// is left. The maintainer typed a stock width, clicked off the field and
/// saw the old value come back; only Enter kept it. Each way of leaving
/// here writes the width, as one undo step: a click on the field above
/// it, on the field below it, on an empty part of the panel, on the
/// Viewport, on another step's rail button, on a menu's title, on the
/// header, and the window losing the focus. Escape alone discards.
#[test]
fn a_field_left_by_a_click_keeps_what_was_typed() {
    let (mut h, dir, _dialogs) = plaque("field-click-away");
    go_to(&mut h, "Stock");
    let mut expected = 300.0;
    let mut leave = |h: &mut Harness<'static, Shell>, how: &str, at: egui::Pos2| {
        expected += 1.0;
        let steps = undo_steps(h);
        // Height is the field typed into, so a field above it (Width) and
        // one below it (Thickness) can each be the click.
        type_into(h, "Height", &format!("{expected}"));
        assert_eq!(undo_steps(h), steps, "{how}: typing writes nothing yet");
        click_at(h, at, egui::Modifiers::NONE);
        h.run();
        assert_eq!(
            h.state().app().project().stock.height_mm,
            expected,
            "{how}: the height typed is written"
        );
        assert_eq!(undo_steps(h), steps + 1, "{how}: as one undo step");
    };
    let width = centre_of(&h, Role::TextInput, "Width");
    leave(&mut h, "a click on the field above", width);
    let thickness = centre_of(&h, Role::TextInput, "Thickness");
    leave(&mut h, "a click on the field below", thickness);
    let panel = h.state().layout().step_panel.expect("the step panel");
    leave(
        &mut h,
        "a click on the panel's empty foot",
        egui::pos2(panel.center().x, panel.bottom() - 30.0),
    );
    let viewport = h.state().layout().viewport;
    leave(&mut h, "a click on the Viewport", viewport.center());
    let label = centre_of(&h, Role::Label, "Width");
    leave(&mut h, "a click on a label", label);
    let menu = centre_of(&h, Role::Button, "Edit");
    leave(&mut h, "a click on a menu's title", menu);
    h.key_press(egui::Key::Escape);
    h.run();

    // Another step's rail button: the panel that held the field is gone
    // by the time the click lands.
    let steps = undo_steps(&h);
    type_into(&mut h, "Height", "410");
    let tools = centre_of(&h, Role::Tab, "Tools");
    click_at(&mut h, tools, egui::Modifiers::NONE);
    h.run();
    assert_eq!(h.state().step(), dc_app::steps::Step::Tools);
    assert_eq!(h.state().app().project().stock.height_mm, 410.0);
    assert_eq!(undo_steps(&h), steps + 1, "switching step by a click");

    // A step's shortcut: the field has the focus as its panel goes.
    go_to(&mut h, "Stock");
    let steps = undo_steps(&h);
    type_into(&mut h, "Height", "420");
    command_key(&h, egui::Key::Num3);
    h.run();
    assert_eq!(h.state().step(), dc_app::steps::Step::Tools);
    assert_eq!(h.state().app().project().stock.height_mm, 420.0);
    assert_eq!(undo_steps(&h), steps + 1, "switching step by its key");

    // The window losing the focus.
    go_to(&mut h, "Stock");
    let steps = undo_steps(&h);
    type_into(&mut h, "Height", "430");
    h.event(egui::Event::WindowFocused(false));
    h.run();
    assert_eq!(h.state().app().project().stock.height_mm, 430.0);
    assert_eq!(undo_steps(&h), steps + 1, "the window losing the focus");
    h.event(egui::Event::WindowFocused(true));
    h.run();

    // Tab and Shift+Tab, as before.
    for (text, modifiers) in [
        ("440", egui::Modifiers::NONE),
        ("450", egui::Modifiers::SHIFT),
    ] {
        let steps = undo_steps(&h);
        type_into(&mut h, "Height", text);
        h.key_press_modifiers(modifiers, egui::Key::Tab);
        h.run();
        assert_eq!(
            h.state().app().project().stock.height_mm,
            text.parse::<f64>().unwrap()
        );
        assert_eq!(undo_steps(&h), steps + 1, "Tab with {modifiers:?}");
    }

    // Escape is the one way out that writes nothing.
    let steps = undo_steps(&h);
    type_into(&mut h, "Height", "999");
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(h.state().app().project().stock.height_mm, 450.0);
    assert_eq!(undo_steps(&h), steps, "Escape discards");
    assert!(stock_width(&h) > 0.0);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Opens the operation editor's group `title`: its header, the rightmost
/// button of that name.
fn open_group(h: &mut Harness<'_, Shell>, title: &str) {
    for _ in 0..2 {
        let header = h
            .query_all_by_role_and_label(Role::Button, title)
            .max_by(|a, b| a.rect().min.x.total_cmp(&b.rect().min.x))
            .unwrap_or_else(|| panic!("no {title} group"));
        header.scroll_to_me();
        h.run();
    }
    h.query_all_by_role_and_label(Role::Button, title)
        .max_by(|a, b| a.rect().min.x.total_cmp(&b.rect().min.x))
        .unwrap_or_else(|| panic!("no {title} group"))
        .click();
    h.run();
}

/// The value at `key` in the record of operation `id` of the shell's
/// project, as JSON text.
fn value_at(h: &Harness<'_, Shell>, id: &str, key: &str) -> String {
    let op = h
        .state()
        .app()
        .project()
        .operations
        .iter()
        .find(|o| o.id().as_str() == id)
        .unwrap_or_else(|| panic!("no operation {id}"));
    let record = dc_app::editor::fields::record(op).unwrap();
    dc_app::editor::fields::get(&record, key)
        .unwrap_or_else(|| panic!("no {key} in {id}"))
        .to_string()
}

/// Types `text` into the field `label` and clicks the middle of the
/// Viewport, which is no field: one undo step more, whatever the field.
fn type_and_click_away(h: &mut Harness<'_, Shell>, label: &str, text: &str) {
    let steps = undo_steps(h);
    h.get_by_role_and_label(Role::TextInput, label)
        .scroll_to_me();
    h.run();
    type_into(h, label, text);
    assert_eq!(undo_steps(h), steps, "{label}: typing writes nothing yet");
    let viewport = h.state().layout().viewport;
    click_at(
        h,
        egui::pos2(viewport.center().x, viewport.top() + 70.0),
        egui::Modifiers::NONE,
    );
    h.run();
    assert_eq!(undo_steps(h), steps + 1, "{label}: one undo step");
}

/// Item 1 for every kind of field the window has: each is typed into and
/// left by a click on the Viewport, and what was typed is in the project
/// (or, for the fields that are not the project's, where they keep it).
/// The stock's and the origin's fields, a shape's Properties, a tool's
/// editor, each kind of row the operation editor draws (a length, a
/// tool-derived length, a percentage, an angle, a count), an operation's name, a shape's name in the Design
/// Tree, an output setting, and the export's file name.
#[test]
fn every_kind_of_field_is_written_when_clicked_away_from() {
    let (mut h, dir, _dialogs) = plaque("field-kinds");
    let project = |h: &Harness<'static, Shell>| h.state().app().project().clone();

    // The Stock step: the stock, then a custom origin's X.
    go_to(&mut h, "Stock");
    type_and_click_away(&mut h, "Thickness", "19");
    assert_eq!(project(&h).stock.thickness_mm, Some(19.0));
    h.get_by_role_and_label(Role::ComboBox, "XY zero").click();
    h.run();
    h.get_by_label("Custom").click();
    h.run();
    type_and_click_away(&mut h, "X", "12.5");
    let dc_project::OriginXy::Custom { x_mm, .. } = project(&h).origin.xy else {
        panic!("a custom origin");
    };
    assert_eq!(x_mm, 12.5);

    // Design: a shape's Properties, and its name in the tree.
    go_to(&mut h, "Design");
    h.get_by_role_and_label(Role::TreeItem, "square").click();
    h.run();
    let before = project(&h);
    type_and_click_away(&mut h, "X", "33");
    assert_ne!(project(&h).instances, before.instances, "the shape moved");

    // Tools: a tool's name and a rate.
    go_to(&mut h, "Tools");
    h.get_by_role_and_label(Role::ListItem, "1/8 end mill")
        .click();
    h.run();
    type_and_click_away(&mut h, "Feed", "777");
    type_and_click_away(&mut h, "Name", "Eighth");
    let tool = project(&h).tools[2].clone();
    assert_eq!(
        (tool.name.as_str(), tool.feed_mm_min),
        ("Eighth", Some(777.0))
    );

    // Operations: each kind of typed row.
    open_operation(&mut h, "Cut out");
    type_and_click_away(&mut h, "Depth", "9.5");
    assert_eq!(value_at(&h, "op4", "depth_mm"), "9.5", "a length");
    open_group(&mut h, "Depth");
    type_and_click_away(&mut h, "Step-down", "2");
    assert_eq!(
        value_at(&h, "op4", "step_down_mm"),
        "2.0",
        "a tool-derived length"
    );
    type_and_click_away(&mut h, "Count", "6");
    assert_eq!(value_at(&h, "op4", "tabs.placement.count"), "6", "a count");

    open_operation(&mut h, "Panel");
    open_group(&mut h, "Strategy");
    type_and_click_away(&mut h, "Stepover", "35");
    assert_eq!(
        value_at(&h, "op1", "step_over_fraction"),
        "0.35",
        "a percentage"
    );
    type_and_click_away(&mut h, "Raster angle", "45");
    assert_eq!(
        value_at(&h, "op1", "strategy.raster.angle_deg"),
        "45.0",
        "an angle"
    );

    open_operation(&mut h, "Screw holes");

    // The operation's name, in the editor's header.
    let steps = undo_steps(&h);
    h.get_by_role_and_label(Role::Button, "Screw holes").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.event(egui::Event::Text("Holes".to_owned()));
    h.run();
    let viewport = h.state().layout().viewport;
    click_at(&mut h, viewport.center(), egui::Modifiers::NONE);
    h.run();
    assert_eq!(value_at(&h, "op3", "name"), "\"Holes\"");
    assert_eq!(undo_steps(&h), steps + 1, "the name: one undo step");

    // Export: an output setting, and the file name, which is the step's.
    go_to(&mut h, "Export");
    h.get_by_role_and_label(Role::Button, "Heights").click();
    h.run();
    type_and_click_away(&mut h, "Clearance", "22");
    assert_eq!(project(&h).heights.clearance_mm, Some(22.0));
    h.get_by_role_and_label(Role::Button, "Post-processor")
        .click();
    h.run();
    type_and_click_away(&mut h, "Spin-up dwell", "2.5");
    assert_eq!(
        project(&h).post_processor.spindle_on_dwell_s,
        2.5,
        "seconds"
    );
    h.get_by_role_and_label(Role::TextInput, "File name")
        .scroll_to_me();
    h.run();
    type_into(&mut h, "File name", "sign");
    let viewport = h.state().layout().viewport;
    click_at(&mut h, viewport.center(), egui::Modifiers::NONE);
    h.run();
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, "File name")
            .value()
            .as_deref(),
        Some("sign"),
        "the file name typed stays"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The Inlay of the shell's project.
fn inlay_of(h: &Harness<'_, Shell>) -> dc_project::InlayOp {
    match h.state().app().project().operations.first() {
        Some(dc_project::Operation::Inlay(inlay)) => inlay.clone(),
        other => panic!("the pair's first operation is its Inlay: {other:?}"),
    }
}

/// The lettered inlay pair, open in a 1280 × 900 window, after `edit`.
fn pair(
    name: &str,
    edit: impl FnOnce(&mut dc_project::Project),
) -> (Harness<'static, Shell>, std::path::PathBuf) {
    let dir = scratch(name);
    let bytes = std::fs::read(common::fixture("dc.dcv")).unwrap();
    let mut project = dc_project::load(&bytes).unwrap().project;
    edit(&mut project);
    let path = dir.join("dc.dcv");
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    let dialogs = QueuedDialogs::default();
    let h = harness(
        options(&dir.join("config"), Some(path), &dialogs),
        1280.0,
        900.0,
    );
    (h, dir)
}

/// The smoke test's item 4 (capability 68a): with a shape chosen as the
/// Boundary, the Band margin row is disabled and says *Set by the
/// boundary* where its value was, the Outline rounding with it, and the
/// file holds no margin; the closed Depth group's summary names the
/// boundary and no margin. Choosing *None* enables both again, with the
/// values they had before the boundary was chosen (the leftover, G5):
/// the window keeps them for the session, never the file.
#[test]
fn band_margin_is_disabled_while_a_boundary_is_chosen() {
    let (mut h, dir) = pair("inlay-margin", |_| {});
    open_operation(&mut h, "DC");
    open_group(&mut h, "Depth");
    let margin = |h: &Harness<'_, Shell>| {
        let node = h.get_by_role_and_label(Role::TextInput, "Band margin");
        (
            node.accesskit_node().is_disabled(),
            node.value().unwrap_or_default(),
            node.accesskit_node().placeholder().map(str::to_owned),
        )
    };
    assert!(!margin(&h).0, "enabled with no boundary");
    assert_eq!(margin(&h).1, "8");
    assert_eq!(inlay_of(&h).margin_mm, Some(8.0));

    let steps = undo_steps(&h);
    h.get_by_role_and_label(Role::ComboBox, "Boundary").click();
    h.run();
    h.get_by_label("frame").click();
    h.run();
    assert_eq!(undo_steps(&h), steps + 1, "one undo step");
    assert_eq!(h.state().app().undo_label(), Some("Set boundary of “DC”"));
    assert_eq!(
        margin(&h),
        (true, String::new(), Some("Set by the boundary".to_owned())),
        "disabled, saying why in the value's place"
    );
    let inlay = inlay_of(&h);
    assert_eq!(inlay.margin_mm, None, "no margin is written");
    assert_eq!(inlay.outline_rounding_mm, None);
    let rounding = h.get_by_role_and_label(Role::TextInput, "Outline rounding");
    assert!(rounding.accesskit_node().is_disabled());
    // Typing reaches nothing: the row is not a field while it is off.
    assert!(
        h.query_by_label_contains("does nothing").is_none(),
        "and validation has nothing to say of it"
    );

    // Closed, the group says what draws the band.
    open_group(&mut h, "Depth");
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Band margin")
            .is_none(),
        "closed"
    );
    let header = h
        .query_all_by_role_and_label(Role::Button, "Depth")
        .max_by(|a, b| a.rect().min.x.total_cmp(&b.rect().min.x))
        .unwrap();
    let summary = header.value().unwrap_or_default();
    assert!(summary.starts_with("Boundary frame"), "{summary}");
    assert!(!summary.to_lowercase().contains("margin"), "{summary}");
    open_group(&mut h, "Depth");

    // None: the margin is the band's again, as it was before the
    // boundary, in the one step that takes the boundary away.
    let steps = undo_steps(&h);
    h.get_by_role_and_label(Role::ComboBox, "Boundary").click();
    h.run();
    h.get_by_label("None (use the band margin)").click();
    h.run();
    assert_eq!(undo_steps(&h), steps + 1, "one undo step");
    assert_eq!(
        margin(&h),
        (false, "8".to_owned(), None),
        "enabled again, with the 8 mm it had"
    );
    assert_eq!(inlay_of(&h).margin_mm, Some(8.0));
    assert!(inlay_of(&h).boundary.is_empty());
    // A margin typed after that is the one kept for the next boundary.
    type_into(&mut h, "Band margin", "6");
    h.key_press(egui::Key::Tab);
    h.run();
    for choice in ["frame", "None (use the band margin)"] {
        h.get_by_role_and_label(Role::ComboBox, "Boundary").click();
        h.run();
        h.get_by_label(choice).click();
        h.run();
    }
    assert_eq!(inlay_of(&h).margin_mm, Some(6.0), "the newer margin");
    type_into(&mut h, "Band margin", "7");
    h.key_press(egui::Key::Tab);
    h.run();
    assert_eq!(inlay_of(&h).margin_mm, Some(7.0));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The smoke test's item 5 (capabilities 66a, 66b and 68a): the male
/// board's thickness is the first row of the Male board group, not a
/// Setup row. The group is closed until opened; while the thickness is
/// unset it opens by itself, and the field shows the required look, so
/// the value the male needs is in view the moment the Inlay is.
#[test]
fn board_thickness_is_the_male_boards_first_row() {
    // Set: Setup has no thickness, and the group is closed.
    let (mut h, dir) = pair("inlay-thickness-set", |_| {});
    open_operation(&mut h, "DC");
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Board thickness")
            .is_none(),
        "not in Setup, and the Male board group starts closed"
    );
    open_group(&mut h, "Male board");
    let top = |h: &Harness<'_, Shell>, label: &str| {
        h.get_by_role_and_label(Role::TextInput, label).rect().top()
    };
    assert!(top(&h, "Board thickness") < top(&h, "Board width"));
    assert!(top(&h, "Board width") < top(&h, "Board height"));
    assert!(top(&h, "Plug depth") < top(&h, "Board thickness"));
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();

    // Unset: the group opens by itself, and the field says Required.
    let (mut h, dir) = pair("inlay-thickness-unset", |project| {
        let Some(dc_project::Operation::Inlay(inlay)) = project.operations.first_mut() else {
            panic!("the pair's Inlay");
        };
        inlay.male_board.thickness_mm = None;
    });
    open_operation(&mut h, "DC");
    // The warning is the generator's: it is there once the toolpaths are.
    common::settle(&mut h);
    let thickness = h.get_by_role_and_label(Role::TextInput, "Board thickness");
    assert_eq!(
        thickness.accesskit_node().placeholder(),
        Some("Required"),
        "the group opened for its unset thickness"
    );
    type_into(&mut h, "Board thickness", "12");
    h.key_press(egui::Key::Tab);
    h.run();
    assert_eq!(inlay_of(&h).male_board.thickness_mm, Some(12.0));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The help line at the foot of a panel: the node whose name starts with
/// `label` and a colon, when it shows.
fn help_line(h: &Harness<'_, Shell>, label: &str) -> Option<(String, egui::Rect)> {
    let start = format!("{label}: ");
    h.query_all_by_role(Role::Label)
        .filter_map(|node| {
            let node_ak = node.accesskit_node();
            let name = node_ak.label().or_else(|| node_ak.value())?;
            name.starts_with(&start).then(|| (name, node.rect()))
        })
        .next()
}

/// The smoke test's item 6 (capability 66; `experience.md`, section 7,
/// "Help affordance"): the field that has the keyboard shows its help on
/// one line at the foot of the panel that holds it, the step panel's,
/// the Inspector's or a sheet's, and the line goes when the field is
/// left. A control that is not a text field has it too.
#[test]
fn the_focused_field_shows_its_help_at_the_foot_of_its_panel() {
    let (mut h, dir, _dialogs) = plaque("field-help");
    let strings = dc_app::Strings::english();

    // The Stock step: nothing until a field has the keyboard.
    go_to(&mut h, "Stock");
    assert!(help_line(&h, "Thickness").is_none());
    h.get_by_role_and_label(Role::TextInput, "Thickness")
        .focus();
    h.run();
    let (text, at) = help_line(&h, "Thickness").expect("the stock thickness's help");
    assert!(
        text.ends_with(strings.get(dc_app::StrKey::ProjectStockThicknessHelp)),
        "{text}"
    );
    let panel = h.state().layout().step_panel.expect("the step panel");
    assert!(
        panel.contains_rect(at) && at.bottom() > panel.bottom() - 12.0,
        "at the foot of the step panel: {at:?} in {panel:?}"
    );
    let field = h.get_by_role_and_label(Role::TextInput, "Thickness").rect();
    assert!(field.bottom() < at.top(), "clear of the field it is about");
    // Another field: its help takes the line.
    h.get_by_role_and_label(Role::TextInput, "Width").focus();
    h.run();
    assert!(help_line(&h, "Thickness").is_none());
    assert!(help_line(&h, "Width").is_some());
    // A control that is not typed into.
    h.get_by_role_and_label(Role::ComboBox, "XY zero").focus();
    h.run();
    let (text, _) = help_line(&h, "XY zero").expect("the origin's help");
    assert!(text.contains("X0 Y0"), "{text}");
    // Left: the line goes.
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(help_line(&h, "XY zero").is_none());

    // The Inspector: a tool's field, then an operation's.
    go_to(&mut h, "Tools");
    h.get_by_role_and_label(Role::ListItem, "1/4 end mill")
        .click();
    h.run();
    h.get_by_role_and_label(Role::TextInput, "Stepover").focus();
    h.run();
    let (text, at) = help_line(&h, "Stepover").expect("a tool's stepover has help");
    assert!(text.contains("above 0 and at most 100 %"), "{text}");
    let inspector = h.state().layout().inspector.expect("the Inspector");
    assert!(
        inspector.contains_rect(at),
        "at the foot of the Inspector: {at:?} in {inspector:?}"
    );
    open_operation(&mut h, "Cut out");
    h.get_by_role_and_label(Role::TextInput, "Depth").focus();
    h.run();
    let (text, at) = help_line(&h, "Depth").expect("an operation's depth has help");
    assert!(text.contains("How deep the cut goes"), "{text}");
    assert!(h.state().layout().inspector.unwrap().contains_rect(at));

    std::fs::remove_dir_all(&dir).unwrap();
}

/// The smoke test's item 7: beside a stepover percentage the distance
/// between passes it comes to, following what is typed. The plaque's
/// 1/4 end mill at 40 % says 2.54 mm; `8` typed says 0.508 mm and `0.08`
/// says 0.005 mm before the field is left, so the slip is seen while it
/// is made. A Pocket's own Stepover says its distance too, the tool's
/// while it is empty.
#[test]
fn a_stepover_field_says_its_distance_as_it_is_typed() {
    let (mut h, dir, _dialogs) = plaque("stepover-note");
    go_to(&mut h, "Tools");
    h.get_by_role_and_label(Role::ListItem, "1/4 end mill")
        .click();
    h.run();
    let field = h.get_by_role_and_label(Role::TextInput, "Stepover").rect();
    let note = h.get_by_label("2.54 mm between passes").rect();
    assert!(
        note.top() >= field.bottom() - 1.0 && note.left() >= field.left() - 12.0,
        "the note is under its field: {note:?}, {field:?}"
    );
    let steps = undo_steps(&h);
    type_into(&mut h, "Stepover", "8");
    assert!(h.query_by_label("0.508 mm between passes").is_some());
    assert!(h.query_by_label("2.54 mm between passes").is_none());
    type_into(&mut h, "Stepover", "0.08");
    assert!(
        h.query_by_label("0.005 mm between passes").is_some(),
        "0.08 % of 6.35 mm, as it is typed"
    );
    assert_eq!(undo_steps(&h), steps, "nothing is written while typing");
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(h.query_by_label("2.54 mm between passes").is_some());

    // A Pocket's own stepover: empty takes the tool's, and says so.
    open_operation(&mut h, "Panel");
    open_group(&mut h, "Strategy");
    let field = h.get_by_role_and_label(Role::TextInput, "Stepover");
    let empty = field.value().unwrap_or_default().is_empty();
    let shown = if empty { "2.54 mm between passes" } else { "" };
    if empty {
        assert!(h.query_by_label(shown).is_some(), "the tool's 40 %");
    }
    type_into(&mut h, "Stepover", "50");
    assert!(h.query_by_label("3.175 mm between passes").is_some());
    h.key_press(egui::Key::Escape);
    h.run();
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The smoke test's item 7, second half: a finding located at a tool's
/// field marks that field in the tool editor, as an operation's row is
/// marked. A plunge rate typed above the feed is `plunge_above_feed`, a
/// warning at the plunge: its glyph is inside the Plunge field, named
/// with the finding, and no line under the field carries the message
/// (the maintainer's review, 2026-11-20; "Field problem").
#[test]
fn a_tool_field_shows_the_warning_located_at_it() {
    let (mut h, dir, _dialogs) = plaque("tool-warning");
    go_to(&mut h, "Tools");
    h.get_by_role_and_label(Role::ListItem, "1/4 end mill")
        .click();
    h.run();
    assert!(h.query_by_label_contains("plunges at").is_none());
    let feed: f64 = h
        .get_by_role_and_label(Role::TextInput, "Feed")
        .value()
        .unwrap_or_default()
        .parse()
        .expect("the plaque's end mill has a feed");
    type_into(&mut h, "Plunge", &format!("{}", feed + 500.0));
    h.key_press(egui::Key::Tab);
    h.run();
    common::settle(&mut h);
    let glyph = h.get_by_label_contains("plunges at").rect();
    let field = h.get_by_role_and_label(Role::TextInput, "Plunge");
    assert!(
        // The field's node is its text; its frame runs on to the unit.
        field.rect().y_range().contains(glyph.center().y)
            && glyph.center().x > field.rect().center().x
            && glyph.center().x < field.rect().right() + 32.0,
        "the warning's glyph is inside the Plunge field: {glyph:?} in {:?}",
        field.rect()
    );
    assert!(
        field.accesskit_node().description().is_some_and(|d| d
            .starts_with("warning: plunge_above_feed: ")
            && d.contains("plunges at")),
        "and the field is described with it"
    );
    assert!(
        h.query_all_by_label_contains("plunges at").count() == 1,
        "no line under the field repeats it"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The smoke test's item 8 (capabilities 62 and 77): how several tools
/// are written is one control, **Programs** on the Export step, with two
/// plainly named choices. It is the project's own setting: choosing *One
/// program for all tools* writes `tool_change_mode`, one undo step, and
/// there is no "as the project says", no "this export only" and no second
/// row for it in the Post-processor group. No label names a G-code word.
#[test]
fn programs_is_one_control_that_sets_the_project() {
    let (mut h, dir, _dialogs) = plaque("programs-control");
    common::settle(&mut h);
    go_to(&mut h, "Export");
    common::settle(&mut h);
    let mode = |h: &Harness<'_, Shell>| h.state().app().project().post_processor.tool_change_mode;
    assert_eq!(mode(&h), dc_project::ToolChangeMode::SeparatePrograms);
    assert_eq!(
        h.query_all_by_role_and_label(Role::ComboBox, "Programs")
            .count(),
        1
    );
    let shown = h
        .get_by_role_and_label(Role::ComboBox, "Programs")
        .value()
        .unwrap_or_default();
    assert_eq!(shown, "One program per tool");
    for gone in ["As the project says", "this export only", "M6"] {
        assert!(h.query_by_label_contains(gone).is_none(), "no `{gone}`");
    }

    let steps = undo_steps(&h);
    h.get_by_role_and_label(Role::ComboBox, "Programs").click();
    h.run();
    for choice in ["One program per tool", "One program for all tools"] {
        assert!(
            h.query_all_by_label(choice).next().is_some(),
            "{choice} is a choice"
        );
    }
    assert!(h.query_by_label_contains("M6").is_none(), "no G-code word");
    h.query_all_by_label("One program for all tools")
        .last()
        .expect("the choice")
        .click();
    h.run();
    assert_eq!(
        mode(&h),
        dc_project::ToolChangeMode::M6,
        "the project's setting"
    );
    assert_eq!(undo_steps(&h), steps + 1, "one undo step");
    assert!(
        h.state().app().is_dirty(),
        "a project change, to save or not"
    );
    command_key(&h, egui::Key::Z);
    h.run();
    assert_eq!(mode(&h), dc_project::ToolChangeMode::SeparatePrograms);

    // The Post-processor group has no row for it.
    h.get_by_role_and_label(Role::Button, "Post-processor")
        .click();
    h.run();
    assert!(
        h.query_by_role_and_label(Role::ComboBox, "Tool change")
            .is_none()
    );
    assert_eq!(
        h.query_all_by_role_and_label(Role::ComboBox, "Programs")
            .count(),
        1,
        "one place only"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The label `label` whose rectangle is inside `within`, in window points.
fn label_in(h: &Harness<'_, Shell>, within: egui::Rect, label: &str) -> egui::Rect {
    let found: Vec<egui::Rect> = h
        .query_all_by_label(label)
        .map(|node| node.rect())
        .filter(|rect| within.contains_rect(*rect))
        .collect();
    assert_eq!(found.len(), 1, "one `{label}` in {within:?}: {found:?}");
    found[0]
}

/// The maintainer's follow-up to the smoke test (capabilities 77, 77a and
/// 77b): with **Programs** set to *One program for all tools* the
/// plaque's one file was listed with its first tool, `T2 1/8 end mill`,
/// so a two-tool job looked like a one-tool job. *Program Details* now
/// says *2 tools, 1 tool change* on the file's entry and lists each tool
/// under it, in the order they run, indented, with what it cuts and its
/// time; the times stand under the file's own and add up to it. The
/// result sheet's table does the same under the file's row, its run
/// instructions name the tool the program stops for, and the setup sheet
/// it saves lists both tools.
#[test]
fn one_program_lists_every_tool_under_its_file() {
    let (mut h, dir, dialogs) = plaque("one-program-runs");
    common::settle(&mut h);
    go_to(&mut h, "Export");
    common::settle(&mut h);
    h.get_by_role_and_label(Role::ComboBox, "Programs").click();
    h.run();
    h.query_all_by_label("One program for all tools")
        .last()
        .expect("the choice")
        .click();
    h.run();
    common::settle(&mut h);
    h.get_by_label("Program Details").click();
    h.run();

    // The plaque numbers its tools in cut order (a new project's default,
    // format 32), with each one's own number beside it.
    const TOOLS: [(&str, &str, &str); 2] = [
        (
            "T1 1/8 end mill, numbered 2",
            "Screw holes, Border and squiggle",
            "45 s",
        ),
        (
            "T2 1/4 end mill, numbered 1",
            "Panel, Square recess, Cut out",
            "2 min 54 s",
        ),
    ];
    const TOTAL: &str = "3 min 39 s";
    const COUNT: &str = "2 tools, 1 tool change";

    // Program Details: the file, how many tools, then each tool run.
    let panel = h.state().layout().step_panel.expect("the step panel");
    let file = label_in(&h, panel, "plaque.nc");
    let count = label_in(&h, panel, COUNT);
    assert!(count.top() >= file.bottom() - 1.0, "under the file's line");
    // The file's own time is on its line; the readiness card shows the
    // same number, higher up.
    let total = h
        .query_all_by_label(TOTAL)
        .map(|node| node.rect())
        .find(|rect| (rect.center().y - file.center().y).abs() < 4.0)
        .expect("the program's time on the file's line");
    let mut above = count.bottom();
    for (tool, operations, time) in TOOLS {
        let tool_at = label_in(&h, panel, tool);
        let cuts = label_in(&h, panel, operations);
        let time_at = label_in(&h, panel, time);
        assert!(tool_at.top() >= above - 1.0, "{tool}: in run order");
        assert!(
            tool_at.left() > count.left() + 4.0,
            "{tool}: indented under the file's entry"
        );
        assert!(
            (time_at.center().y - tool_at.center().y).abs() < 2.0,
            "{tool}: its time is on its line"
        );
        assert!(
            (time_at.right() - total.right()).abs() < 0.5,
            "{tool}: its time stands under the file's: {time_at:?} under {total:?}"
        );
        assert!(
            cuts.top() >= tool_at.bottom() - 1.0 && (cuts.left() - tool_at.left()).abs() < 0.5,
            "{tool}: what it cuts is under it"
        );
        above = cuts.bottom();
    }
    let before = h
        .query_all_by_label_contains("Before: fit T1 1/8 end mill, numbered 2")
        .map(|node| node.rect())
        .find(|rect| panel.contains_rect(*rect))
        .expect("the step before the program");
    assert!(before.top() >= above - 1.0, "after the tool runs");
    assert!(
        h.query_by_label_contains("T1 1/8 end mill, numbered 2 · ")
            .is_none(),
        "the file is not listed with its first tool alone"
    );

    // One program per tool: a file has one tool run, so no line under it.
    command_key(&h, egui::Key::Z);
    h.run();
    common::settle(&mut h);
    assert!(h.query_by_label_contains("tool change").is_none());
    // A program per tool writes no T word, so each names its bit by the
    // bit's own number, whatever the numbering.
    let own = ["T2 1/8 end mill", "T1 1/4 end mill"];
    for ((tool, operations, _), own) in TOOLS.into_iter().zip(own) {
        let line = format!("{own} · {operations}");
        label_in(&h, panel, &line);
        assert!(h.query_by_label(tool).is_none(), "{tool}: no run line");
    }
    h.key_press_modifiers(
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::Z,
    );
    h.run();
    common::settle(&mut h);
    label_in(&h, panel, COUNT);

    // The result sheet's table: the tools under the file, each on a
    // line of its own with what it cuts and its time in the Time column.
    h.get_by_role_and_label(Role::Button, "Export G-code")
        .click();
    h.run();
    let sheet = h.get_by_role(Role::Dialog);
    let rect_of = |label: &str| {
        let found: Vec<egui::Rect> = sheet
            .query_all_by_label(label)
            .map(|node| node.rect())
            .collect();
        assert_eq!(found.len(), 1, "one `{label}` in the sheet: {found:?}");
        found[0]
    };
    assert!(sheet.query_by_label("1 program written").is_some());
    let file = rect_of("plaque.nc");
    let count = rect_of(COUNT);
    let total = rect_of(TOTAL);
    assert!((count.center().y - file.center().y).abs() < 2.0);
    let mut above = file.bottom();
    let mut tool_lefts = Vec::new();
    for (tool, operations, time) in TOOLS {
        let tool_at = rect_of(tool);
        let cuts = rect_of(operations);
        let time_at = rect_of(time);
        assert!(tool_at.top() >= above - 1.0, "{tool}: in run order");
        assert!(
            tool_at.left() > file.left() + 4.0 && tool_at.left() < count.left(),
            "{tool}: indented under the file's name"
        );
        assert!(
            (time_at.right() - total.right()).abs() < 0.5
                && (time_at.center().y - tool_at.center().y).abs() < 2.0,
            "{tool}: its time in the Time column, on its line"
        );
        assert!(
            cuts.left() >= tool_at.right()
                && cuts.right() <= time_at.left()
                && (cuts.center().y - tool_at.center().y).abs() < 2.0,
            "{tool}: what it cuts, between its name and its time"
        );
        tool_lefts.push((tool_at.left(), cuts.left()));
        above = tool_at.bottom();
    }
    assert!(
        (tool_lefts[0].0 - tool_lefts[1].0).abs() < 0.5
            && (tool_lefts[0].1 - tool_lefts[1].1).abs() < 0.5,
        "the runs' tools in one column and what they cut in another: {tool_lefts:?}"
    );
    // The run instructions name the tool the program stops for.
    h.get_by_label("Run instructions").click();
    h.run();
    let sheet = h.get_by_role(Role::Dialog);
    assert!(
        sheet
            .query_by_label_contains("Before you start: fit T1 1/8 end mill, numbered 2")
            .is_some()
    );
    assert!(
        sheet
            .query_by_label_contains("Fit T2 1/4 end mill, numbered 1. Set Z zero, then resume.")
            .is_some(),
        "the tool change, with its line"
    );
    // The setup sheet it saves lists both tools, with their times.
    let saved = dir.join("plaque-setup.html");
    dialogs.answer(&saved);
    h.get_by_label("Save setup sheet…").scroll_to_me();
    h.run();
    h.get_by_label("Save setup sheet…").click();
    h.run();
    let page = std::fs::read_to_string(&saved).expect("the setup sheet is written");
    for (tool, _, time) in TOOLS {
        assert!(page.contains(&format!("<td>{tool}</td>")), "{tool}");
        assert!(page.contains(&format!("<td>{time}</td>")), "{tool}: {time}");
    }
    assert!(dir.join("plaque.nc").is_file());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The smoke test's items 9 and 10 (capabilities 77 and 77a): **Export
/// G-code** is at the foot of the Export step's panel, pinned under its
/// scrolling settings, and the header shows no primary button on that
/// step. While something blocks the export the button is off, with the
/// reason beside it. A successful export shows its result as a sheet;
/// *Done* closes it, and the step then says what was written and opens
/// the result again.
#[test]
fn export_button_is_at_the_foot_of_the_step_and_the_result_is_a_sheet() {
    let (mut h, dir, _dialogs) = plaque("export-foot");
    common::settle(&mut h);
    // Another step: the header's primary is Continue.
    go_to(&mut h, "Stock");
    let header_bottom = h.state().layout().viewport.top();
    let continue_button = h.get_by_role_and_label(Role::Button, "Continue").rect();
    assert!(continue_button.bottom() <= header_bottom);
    assert!(
        h.query_by_role_and_label(Role::Button, "Export G-code")
            .is_none()
    );

    // ⌘E opens the Export step; its button is in the panel, at its foot.
    command_key(&h, egui::Key::E);
    h.run();
    common::settle(&mut h);
    assert_eq!(h.state().step(), dc_app::steps::Step::Export);
    assert!(
        h.query_by_role_and_label(Role::Button, "Continue")
            .is_none(),
        "no primary button in the header on the Export step"
    );
    let foot = |h: &Harness<'_, Shell>| {
        let panel = h.state().layout().step_panel.expect("the step panel");
        let button = h
            .get_by_role_and_label(Role::Button, "Export G-code")
            .rect();
        assert!(panel.contains_rect(button), "{button:?} in {panel:?}");
        assert!(
            button.bottom() > panel.bottom() - 28.0,
            "at the foot: {button:?} in {panel:?}"
        );
        button
    };
    let at = foot(&h);
    let ready = h.get_by_label("Ready to write 2 programs.").rect();
    assert!(
        ready.right() <= at.left() && ready.center().y > at.top() - 8.0,
        "what it will write is beside it"
    );
    // Every group open: the settings scroll, the button stays.
    for group in ["Post-processor", "Heights", "Tolerances"] {
        h.get_by_role_and_label(Role::Button, group).click();
        h.run();
    }
    assert_eq!(foot(&h), at, "pinned");
    assert!(
        !h.get_by_role_and_label(Role::Button, "Export G-code")
            .accesskit_node()
            .is_disabled()
    );

    // The export: a sheet with what was written.
    h.get_by_role_and_label(Role::Button, "Export G-code")
        .click();
    h.run();
    let sheet = h.get_by_role(Role::Dialog);
    for part in [
        "2 programs written",
        "Show in folder",
        "Save setup sheet…",
        "Copy path",
        "Run instructions",
        "Done",
    ] {
        assert!(sheet.query_by_label(part).is_some(), "the sheet has {part}");
    }
    assert!(dir.join("plaque-1-T2.nc").is_file() && dir.join("plaque-2-T1.nc").is_file());
    h.get_by_role_and_label(Role::Button, "Done").click();
    h.run();
    assert!(h.query_by_role(Role::Dialog).is_none(), "Done closes it");
    assert!(
        h.query_by_label_contains("2 programs written.").is_some(),
        "the step says what was written"
    );
    assert!(
        h.query_by_label("Exported. Nothing has changed since.")
            .is_some()
    );
    h.get_by_role_and_label(Role::Button, "Show result").click();
    h.run();
    assert!(h.query_by_role(Role::Dialog).is_some(), "the result again");
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(h.query_by_role(Role::Dialog).is_none());

    // Blocked: the button is off, and the reason is beside it.
    let project = h.state().app().project();
    let used = project.operations[0].tool().clone();
    let mut tool = project.tools.iter().find(|t| t.id == used).unwrap().clone();
    tool.feed_mm_min = None;
    h.state_mut()
        .app_mut()
        .run(dc_app::Command::UpdateTool(tool))
        .unwrap();
    h.run();
    common::settle(&mut h);
    let button = foot(&h);
    assert!(
        h.get_by_role_and_label(Role::Button, "Export G-code")
            .accesskit_node()
            .is_disabled()
    );
    let beside = h
        .query_all_by_label("1 error blocks export")
        .map(|node| node.rect())
        .find(|rect| rect.center().y > button.top() - 8.0)
        .expect("the reason is beside the button");
    assert!(beside.right() <= button.left());
    assert!(
        h.query_by_label("Show result").is_none(),
        "the result goes when the project changes"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The smoke test's item 11, a check: the maintainer's hand-made tools
/// read `IDC Woodcraft 1/4\" Fine Detail Tapered Ball Nose`, with a
/// backslash before the quote. A name with a double quote typed into the
/// app is kept and shown as typed, with no backslash, through every way
/// a name travels: a tool's name, *Duplicate*, *Save to library* (the
/// library file read back), the Tool Library's own name field and its
/// table, *Add to project*, an operation's name and a shape's, the
/// project saved and read again, and every label on screen along the
/// way. So the app does not make that name: it is one that was typed, or
/// pasted, with the backslash in it.
#[test]
fn a_quote_in_a_name_is_kept_and_shown_as_typed() {
    const NAME: &str = "IDC 1/4\" Fine Detail";
    let (mut h, dir, dialogs) = plaque("quote-in-name");
    common::settle(&mut h);
    let escaped = |h: &Harness<'_, Shell>| h.query_all_by_label_contains("\\\"").count();
    let tool_names = |h: &Harness<'_, Shell>| -> Vec<String> {
        let tools = &h.state().app().project().tools;
        tools.iter().map(|t| t.name.clone()).collect()
    };

    // A tool's name, and its row in the list.
    go_to(&mut h, "Tools");
    h.get_by_role_and_label(Role::ListItem, "1/4 end mill")
        .click();
    h.run();
    type_into(&mut h, "Name", NAME);
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(tool_names(&h)[1], NAME);
    assert!(h.query_by_role_and_label(Role::ListItem, NAME).is_some());
    assert_eq!(escaped(&h), 0, "no label shows an escaped quote");

    // Duplicate, then Save to library: the library file holds the name.
    h.get_by_role_and_label(Role::Button, "Duplicate").click();
    h.run();
    assert_eq!(
        tool_names(&h).last().map(String::as_str),
        Some("IDC 1/4\" Fine Detail (2)")
    );
    h.get_by_role_and_label(Role::ListItem, NAME).click();
    h.run();
    h.get_by_role_and_label(Role::Button, "Save to library")
        .click();
    h.run();
    let library_file = dir.join("config").join("tools.json");
    let library = dc_library::load(&std::fs::read(&library_file).unwrap()).unwrap();
    assert_eq!(library.tools.len(), 1);
    assert_eq!(library.tools[0].tool.name, NAME);
    assert_eq!(escaped(&h), 0, "the status bar's message among them");

    // The Tool Library: its table, its name field, and Add to project.
    h.get_by_role_and_label(Role::Button, "Tool Library…")
        .click();
    h.run();
    let sheet = h.get_by_role(Role::Dialog);
    assert!(
        sheet
            .query_by_role_and_label(Role::ListItem, NAME)
            .is_some()
    );
    assert_eq!(
        sheet
            .get_by_role_and_label(Role::TextInput, "Name")
            .value()
            .as_deref(),
        Some(NAME)
    );
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::TextInput, "Name")
        .focus();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.event(egui::Event::Text("3/8\" \"Whiteside\"".to_owned()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    let library = dc_library::load(&std::fs::read(&library_file).unwrap()).unwrap();
    assert_eq!(library.tools[0].tool.name, "3/8\" \"Whiteside\"");
    assert_eq!(escaped(&h), 0, "the library's table and pane");
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::CheckBox, "3/8\" \"Whiteside\"")
        .click();
    h.run();
    h.get_by_role(Role::Dialog)
        .get_by_label("Add 1 tool to project")
        .click();
    h.run();
    assert_eq!(
        tool_names(&h).last().map(String::as_str),
        Some("3/8\" \"Whiteside\"")
    );
    assert_eq!(escaped(&h), 0);

    // An operation's name, in its header, its row and the undo label.
    open_operation(&mut h, "Cut out");
    h.get_by_role_and_label(Role::Button, "Cut out").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.event(egui::Event::Text("Cut \"out\"".to_owned()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    let op = h.state().app().project().operations[4].name().to_owned();
    assert_eq!(op, "Cut \"out\"");
    assert!(
        h.query_by_role_and_label(Role::ListItem, "Cut \"out\"")
            .is_some(),
        "its row in the list"
    );
    // The next step names it in the Edit menu.
    type_into(&mut h, "Depth", "9");
    h.key_press(egui::Key::Tab);
    h.run();
    assert_eq!(
        h.state().app().undo_label(),
        Some("Set depth of “Cut \"out\"”")
    );
    assert_eq!(escaped(&h), 0);

    // A shape's name, in the Design Tree.
    go_to(&mut h, "Design");
    h.get_by_role_and_label(Role::TreeItem, "square").click();
    h.run();
    h.key_press(egui::Key::F2);
    h.run();
    h.event(egui::Event::Text("2\" square".to_owned()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert!(
        h.state()
            .app()
            .project()
            .instances
            .iter()
            .any(|i| i.name == "2\" square")
    );
    assert!(
        h.query_by_role_and_label(Role::TreeItem, "2\" square")
            .is_some()
    );
    assert_eq!(
        escaped(&h),
        0,
        "the tree, the Properties' title, the status bar"
    );

    // Saved and read again: the names are the ones typed.
    let saved = dir.join("quoted.dcv");
    dialogs.answer(&saved);
    common::shift_command_key(&h, egui::Key::S);
    h.run();
    let read = dc_project::load(&std::fs::read(&saved).unwrap())
        .unwrap()
        .project;
    assert_eq!(&read, h.state().app().project());
    assert_eq!(read.tools[1].name, NAME);
    // In the file a quote is JSON's `\"`, which is the only place a
    // backslash stands before it.
    let text = std::fs::read_to_string(&saved).unwrap();
    assert!(text.contains("IDC 1/4\\\" Fine Detail"));
    assert!(!text.contains("\\\\\""), "never a literal backslash");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A file dropped on the window: a path on disk.
#[derive(Debug)]
struct Dropped(std::path::PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

/// The smoke test's leftover (G5; capability 55): the Import drawing
/// sheet resizes as the Tool Library does, by its corner grip and its
/// edges, and its size is kept in `gui.toml`. Until it is dragged it is
/// 560 px wide and as tall as its content; the grip dragged 40 px out
/// and 30 px down makes it 80 px wider and 60 px taller, since the sheet
/// is centred; it reopens at that size, and the preview is drawn larger
/// in the wider sheet.
#[test]
fn import_sheet_resizes_and_keeps_its_size() {
    use dreamcarve_shell::{Paths, gui_prefs};

    let (mut h, dir, _dialogs) = plaque("import-resize");
    go_to(&mut h, "Design");
    let drop = |h: &mut Harness<'_, Shell>| {
        h.input_mut()
            .dropped_files
            .push(std::sync::Arc::new(Dropped(common::fixture(
                "dxf/layers.dxf",
            ))));
        h.run();
    };
    let grip = |h: &Harness<'_, Shell>| {
        h.get_by_role_and_label(Role::Splitter, "Resize the sheet")
            .rect()
    };
    let kept = |h: &Harness<'_, Shell>| {
        let sizes = &h.state().app().prefs().sizes;
        (
            sizes.get("import.width").copied(),
            sizes.get("import.height").copied(),
        )
    };
    // The sheet is centred in the 1280 × 800 window: its size is twice
    // the grip's corner from the centre.
    let size = |h: &Harness<'_, Shell>| (grip(h).max - egui::pos2(640.0, 400.0)) * 2.0;
    drop(&mut h);
    assert_eq!(kept(&h), (None, None), "its own size until it is dragged");
    let before = size(&h);
    assert!((before.x - 560.0).abs() <= 1.0, "560 px wide: {before:?}");
    let preview = |h: &Harness<'_, Shell>| {
        // The footer's button is under the preview: where it stands
        // says how tall the content above it is.
        h.get_by_role(Role::Dialog)
            .query_all_by_role(Role::Button)
            .find(|node| {
                node.accesskit_node()
                    .label()
                    .is_some_and(|name| name.starts_with("Add ") && name.contains("shape"))
            })
            .expect("the sheet's button")
            .rect()
            .top()
    };
    let footer = preview(&h);

    let at = grip(&h).center();
    common::drag(
        &mut h,
        at,
        at + egui::vec2(40.0, 30.0),
        egui::PointerButton::Primary,
    );
    let (Some(width), Some(height)) = kept(&h) else {
        panic!("the size is kept: {:?}", kept(&h));
    };
    assert!(
        (width - 640.0).abs() <= 2.0 && (height - f64::from(before.y) - 60.0).abs() <= 2.0,
        "{width} × {height} from {before:?}"
    );
    assert!(
        (grip(&h).center() - (at + egui::vec2(40.0, 30.0))).length() <= 2.0,
        "the grip followed the pointer"
    );
    assert!(preview(&h) > footer + 20.0, "the footer is at the new foot");

    // Under its minimum: held there.
    let at = grip(&h).center();
    common::drag(
        &mut h,
        at,
        egui::pos2(650.0, 410.0),
        egui::PointerButton::Primary,
    );
    assert_eq!(kept(&h), (Some(440.0), Some(320.0)));

    // Closed and opened again: the size it was left at, and in the file.
    let at = grip(&h).center();
    common::drag(
        &mut h,
        at,
        at + egui::vec2(100.0, 120.0),
        egui::PointerButton::Primary,
    );
    let left = kept(&h);
    assert_eq!(left, (Some(640.0), Some(560.0)));
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(h.query_by_role(Role::Dialog).is_none());
    drop(&mut h);
    let again = size(&h);
    assert!(
        (again.x - 640.0).abs() <= 1.0 && (again.y - 560.0).abs() <= 1.0,
        "it reopens at the size it was left at: {again:?}"
    );
    let file = gui_prefs::load(&Paths::in_dir(dir.join("config"))).prefs;
    assert_eq!(file.sizes.get("import.width"), Some(&640.0));
    assert_eq!(file.sizes.get("import.height"), Some(&560.0));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The smoke test's leftover (G5; capability 66, "Help is universal"): a
/// control that is not typed into shows its row's help itself, not only
/// its label. Each of the Export step's Boards ticks and the Import
/// drawing sheet's Units dropdown is described with the help, and shows
/// it on the help line of its panel while it has the keyboard.
#[test]
fn boards_ticks_and_the_sheets_units_show_their_help() {
    let strings = dc_app::Strings::english();
    let dir = scratch("choice-help");
    let inlay = copy_fixture("dc.dcv", &dir);
    let dialogs = QueuedDialogs::default();
    let mut h = harness(
        options(&dir.join("config"), Some(inlay), &dialogs),
        1280.0,
        800.0,
    );
    common::settle(&mut h);
    go_to(&mut h, "Export");
    common::settle(&mut h);
    let help = strings.get(dc_app::StrKey::ExportBoardsHelp);
    for board in ["Female board", "Male board"] {
        let tick = h.get_by_role_and_label(Role::CheckBox, board);
        assert_eq!(
            tick.accesskit_node().description().as_deref(),
            Some(help),
            "{board} is described with the Boards help"
        );
        h.get_by_role_and_label(Role::CheckBox, board).focus();
        h.run();
        let (text, _) = help_line(&h, "Boards").expect("the Boards help line");
        assert!(text.ends_with(help), "{text}");
    }

    // The Import drawing sheet's Units dropdown.
    go_to(&mut h, "Design");
    h.input_mut()
        .dropped_files
        .push(std::sync::Arc::new(Dropped(common::fixture(
            "dxf/layers.dxf",
        ))));
    h.run();
    let help = strings.get(dc_app::StrKey::AppImportUnitsHelp);
    let units = h.get_by_role_and_label(Role::ComboBox, "Units");
    assert_eq!(
        units.accesskit_node().description().as_deref(),
        Some(help),
        "Units is described with its help"
    );
    h.get_by_role_and_label(Role::ComboBox, "Units").focus();
    h.run();
    let (text, _) = help_line(&h, "Units").expect("the Units help line");
    assert!(text.ends_with(help), "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// An angle's field says the same angle the other way, as it is typed
/// (the maintainer's test cuts, 2026-11-21: a bit sold as 6.7° was 6.7°
/// included, 3.35° per side, and the plug would not enter the pocket). A
/// tapered ball nose's Taper per side shows its included angle under the
/// field.
#[test]
fn a_taper_field_says_its_included_angle_as_it_is_typed() {
    let dir = scratch("angle-note");
    let part = copy_fixture("dc-tbn.dcv", &dir);
    let dialogs = QueuedDialogs::default();
    let mut h = harness(
        options(&dir.join("config"), Some(part), &dialogs),
        1280.0,
        800.0,
    );
    go_to(&mut h, "Tools");
    h.get_by_role_and_label(Role::ListItem, "2.286 mm tip tapered ball nose")
        .click();
    h.run();
    let field = h
        .get_by_role_and_label(Role::TextInput, "Taper per side")
        .rect();
    let note = h.get_by_label("13.4° included").rect();
    assert!(
        note.top() >= field.bottom() - 1.0 && note.left() >= field.left() - 12.0,
        "the note is under its field: {note:?}, {field:?}"
    );
    let steps = undo_steps(&h);
    type_into(&mut h, "Taper per side", "3.35");
    assert!(h.query_by_label("6.7° included").is_some());
    assert!(h.query_by_label("13.4° included").is_none());
    assert_eq!(undo_steps(&h), steps, "nothing is written while typing");
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(h.query_by_label("13.4° included").is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}
