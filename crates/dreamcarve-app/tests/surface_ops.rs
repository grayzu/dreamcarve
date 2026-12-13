// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 7, slice 12 (`docs/specs/phase-7/design.md`, "Test plan → The
//! window" and "Slices → 12"; functional spec, capabilities 143 to 146,
//! 148 and 150, acceptance 194): a Surface Rough and a Surface Finish in
//! the window, driven through the accessibility tree on egui's CPU
//! harness. The Add menu's two entries; each editor's settings showing
//! and hiding by what is chosen; the tools each is offered; values
//! refused and marked where they are typed; the rough's stock-to-leave
//! offer; the boundary's shapes; models as the only targets; an edit
//! regenerating and the Simulate step following; and the Export step
//! reading as ready, with the operation's program written.
//!
//! What a frame looks like is the review pictures' (`tests/review.rs`,
//! `phase7_review`, scenes `h`).

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use std::path::PathBuf;

use common::{QueuedDialogs, copy_fixture, go_to, harness, options, scratch, settle};
use dc_app::editor::{Group, fields};
use dc_app::operations::Kind;
use dc_project::{Boundary, ClearanceStrategy, FinishStrategy, InstanceId, Operation, OperationId};
use dreamcarve_app::{Shell, theme};
use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

type H = Harness<'static, Shell>;

/// The window on [`common::surface_job`], on the Operations step.
fn window(name: &str) -> (H, PathBuf) {
    let dir = scratch(name);
    let dialogs = QueuedDialogs::default();
    let mut h = harness(
        options(
            &dir.join("config"),
            Some(common::surface_job(&dir)),
            &dialogs,
        ),
        1280.0,
        1400.0,
    );
    settle(&mut h);
    go_to(&mut h, "Operations");
    (h, dir)
}

fn button<'h>(h: &'h H, label: &str) -> egui_kittest::Node<'h> {
    h.query_all_by_role(Role::Button)
        .find(|n| n.accesskit_node().label().as_deref() == Some(label))
        .unwrap_or_else(|| panic!("no button {label}"))
}

/// *Add ▸ `kind`*, with every group of its editor open.
fn add(h: &mut H, kind: &str) -> OperationId {
    button(h, "Add").click();
    h.run();
    h.get_by_role_and_label(Role::MenuItem, kind).click();
    h.run();
    for kind in [Kind::SurfaceRough, Kind::SurfaceFinish] {
        let sections = &mut h.state_mut().app_mut().prefs_mut().sections;
        for group in Group::ALL {
            sections.insert(group.section(kind), true);
        }
    }
    h.run();
    settle(h);
    h.state()
        .app()
        .project()
        .operations
        .last()
        .expect("an operation was added")
        .id()
        .clone()
}

fn operation(h: &H, id: &OperationId) -> Operation {
    h.state()
        .app()
        .project()
        .operations
        .iter()
        .find(|op| op.id() == id)
        .expect("the operation")
        .clone()
}

/// Chooses tool `name` in the Tool row's picker.
fn pick_tool(h: &mut H, name: &str) {
    h.get_by_role_and_label(Role::ComboBox, "Tool").click();
    h.run();
    button(h, name).click();
    h.run();
    settle(h);
}

/// Types `text` over what the field `label` holds, or clears it for an
/// empty `text`, and leaves it.
fn type_in(h: &mut H, label: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, label).focus();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    if text.is_empty() {
        // Nothing typed clears the field.
        h.key_press(egui::Key::Backspace);
    } else {
        h.event(egui::Event::Text(text.to_owned()));
    }
    h.run();
    h.key_press(egui::Key::Tab);
    h.run();
    settle(h);
}

/// Whether something is labelled `label`: a row's label and its
/// control are two nodes of the one name.
fn has(h: &H, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

/// Whether something's label holds `text`.
fn says(h: &H, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

fn has_field(h: &H, label: &str) -> bool {
    h.query_by_role_and_label(Role::TextInput, label).is_some()
}

/// What is wrong at the text field `label`, as its description says it
/// before its help; empty when nothing is.
fn said_at(h: &H, label: &str) -> String {
    let said = h
        .get_by_role_and_label(Role::TextInput, label)
        .accesskit_node()
        .description()
        .unwrap_or_default();
    if said.starts_with("error") || said.starts_with("warning") {
        said
    } else {
        String::new()
    }
}

fn undo_steps(h: &H) -> usize {
    h.state().app().history().undo_labels().count()
}

/// Acceptance 194, capability 150: the Operations step's *Add* lists
/// both surface kinds; without a model each is off, with the reason;
/// with one each is added with the settings of its capability's table,
/// its model as its target and no tool, and opens in the editor.
#[test]
fn the_add_menu_offers_both_kinds_when_there_is_a_model() {
    let dir = scratch("surface-add-none");
    let dialogs = QueuedDialogs::default();
    let plaque = copy_fixture("plaque.dcv", &dir);
    let mut h = harness(
        options(&dir.join("config"), Some(plaque), &dialogs),
        1280.0,
        900.0,
    );
    go_to(&mut h, "Operations");
    button(&h, "Add").click();
    h.run();
    for kind in ["Surface Rough", "Surface Finish"] {
        let item = h.get_by_role_and_label(Role::MenuItem, kind);
        assert!(item.accesskit_node().is_disabled(), "{kind} needs a model");
    }
    let app = h.state().app();
    let menu = dc_app::operations::add_menu(app.project(), app.strings(), &[], &[]);
    let reasons: Vec<&str> = menu
        .unavailable
        .iter()
        .filter(|(kind, _)| matches!(kind, Kind::SurfaceRough | Kind::SurfaceFinish))
        .filter_map(|(_, reason)| reason.as_deref())
        .collect();
    assert_eq!(
        reasons,
        [
            "A Surface Rough needs a model",
            "A Surface Finish needs a model"
        ]
    );
    std::fs::remove_dir_all(&dir).ok();

    let (mut h, dir) = window("surface-add");
    button(&h, "Add").click();
    h.run();
    for kind in ["Surface Rough", "Surface Finish"] {
        let item = h.get_by_role_and_label(Role::MenuItem, kind);
        assert!(!item.accesskit_node().is_disabled(), "{kind}");
    }
    h.key_press(egui::Key::Escape);
    h.run();

    let rough = add(&mut h, "Surface Rough");
    assert_eq!(h.state().app().undo_label(), Some("Add “Surface Rough 1”"));
    assert_eq!(h.state().app().editing(), Some(&rough));
    let Operation::SurfaceRough(op) = operation(&h, &rough) else {
        panic!("a Surface Rough");
    };
    assert_eq!(op.targets, [InstanceId::new("i1")], "the project's model");
    assert_eq!(op.tool.as_str(), "", "the user chooses the tool");
    assert_eq!((op.step_down_mm, op.step_over_fraction), (None, None));
    assert_eq!(op.clearance, ClearanceStrategy::Offset);
    assert_eq!(op.direction, dc_project::CutDirection::Conventional);
    assert_eq!(op.order, dc_project::SurfaceOrder::ByArea);
    assert_eq!((op.leave_radial_mm, op.leave_axial_mm), (0.0, 0.0));
    assert_eq!(op.entry, dc_project::Entry::Plunge);
    assert_eq!(op.boundary, Boundary::ToModelEdge);

    let finish = add(&mut h, "Surface Finish");
    let Operation::SurfaceFinish(op) = operation(&h, &finish) else {
        panic!("a Surface Finish");
    };
    assert_eq!(op.targets, [InstanceId::new("i1")]);
    assert_eq!(op.tool.as_str(), "");
    assert_eq!(op.strategy, FinishStrategy::Parallel);
    assert_eq!(op.scallop_height_mm, None);
    assert_eq!((op.step_over_fraction, op.step_down_mm), (None, None));
    assert_eq!(op.angle_deg, 0.0);
    assert_eq!(op.direction, dc_project::FinishDirection::Conventional);
    assert_eq!(op.leave_mm, 0.0);
    assert_eq!((op.slope_min_deg, op.slope_max_deg), (None, None));
    assert!(op.adaptive);
    assert_eq!(op.cleanup, None);
    assert_eq!(op.boundary, Boundary::ToModelEdge);

    // Each row: its name, its kind and that it has no tool yet; and an
    // undo takes the last one away again.
    let rows = dc_app::operations::rows(h.state().app());
    let details: Vec<&str> = rows.iter().map(|row| row.detail.as_str()).collect();
    assert_eq!(
        details,
        ["Surface Rough · no tool", "Surface Finish · no tool"]
    );
    assert!(
        h.query_by_role_and_label(Role::ListItem, "Surface Rough 1")
            .is_some()
    );
    common::command_key(&h, egui::Key::Z);
    h.run();
    assert_eq!(h.state().app().project().operations.len(), 1);
    std::fs::remove_dir_all(&dir).ok();
}

/// Acceptance 194 ("the two operations' settings showing and hiding"):
/// a Surface Rough's rows. The raster's angle is there for Raster alone,
/// a ramp's and a helix's values for those entries alone, the boundary's
/// lists for *Inside shapes* alone; absent otherwise, not disabled. Its
/// picker offers the end mill and the ball nose, and says why.
#[test]
fn a_surface_rough_shows_its_settings_by_choice() {
    let (mut h, dir) = window("surface-rough-rows");
    let id = add(&mut h, "Surface Rough");

    // The tools: an end mill and a ball nose.
    h.get_by_role_and_label(Role::ComboBox, "Tool").click();
    h.run();
    let offered = |h: &H, name: &str| {
        h.query_all_by_role(Role::Button)
            .any(|n| n.accesskit_node().label().as_deref() == Some(name))
    };
    assert!(offered(&h, "1/4 end mill (T1)"));
    assert!(offered(&h, "3 mm ball nose (T2)"));
    assert!(!offered(&h, "60° V-bit (T3)"), "no V-bit for a rough");
    assert!(!offered(&h, "3 mm drill (T4)"));
    assert!(
        says(&h, "A Surface Rough cuts with an end mill or a ball nose"),
        "the picker says why"
    );
    button(&h, "1/4 end mill (T1)").click();
    h.run();
    settle(&mut h);
    let Operation::SurfaceRough(op) = operation(&h, &id) else {
        panic!("a rough");
    };
    assert_eq!(op.tool.as_str(), "t1");

    // The rows every rough has; the tool's values stand in grey.
    for field in [
        "Step-down",
        "Stepover",
        "Leave across",
        "Leave down",
        "Safe Z",
    ] {
        assert!(has_field(&h, field), "{field}");
    }
    let placeholder = |h: &H, label: &str| {
        h.get_by_role_and_label(Role::TextInput, label)
            .accesskit_node()
            .placeholder()
            .unwrap_or_default()
            .to_owned()
    };
    assert_eq!(placeholder(&h, "Step-down"), "tool's: 4 mm");
    assert_eq!(placeholder(&h, "Stepover"), "tool's: 40 %");
    for row in ["Clearance", "Direction", "Order", "Entry", "Boundary"] {
        assert!(has(&h, row), "{row}");
    }

    // Offset has no angle; Raster has.
    assert!(!has_field(&h, "Raster angle"));
    h.get_by_role_and_label(Role::RadioButton, "Raster").click();
    h.run();
    assert!(has_field(&h, "Raster angle"));
    assert_eq!(
        h.state().app().undo_label(),
        Some("Set clearance of “Surface Rough 1”")
    );
    h.get_by_role_and_label(Role::RadioButton, "Offset").click();
    h.run();
    assert!(!has_field(&h, "Raster angle"));

    // A plunge has no values; a ramp and a helix have theirs.
    assert!(!has_field(&h, "Ramp angle"));
    h.get_by_role_and_label(Role::RadioButton, "Ramp").click();
    h.run();
    assert!(has_field(&h, "Ramp angle"));
    assert!(!has_field(&h, "Helix diameter"));
    h.get_by_role_and_label(Role::RadioButton, "Helix").click();
    h.run();
    assert!(has_field(&h, "Helix diameter") && has_field(&h, "Helix angle"));
    assert!(!has_field(&h, "Ramp angle"));

    // The boundary's lists are there for Inside shapes alone.
    let lists = |h: &H| {
        (
            h.query_by_role_and_label(Role::ComboBox, "Cut within")
                .is_some(),
            h.query_by_role_and_label(Role::ComboBox, "Keep out of")
                .is_some(),
        )
    };
    // The read-out of what the rough could not reach repaints while it is
    // worked out, so these wait a fixed number of frames.
    assert_eq!(lists(&h), (false, false));
    h.get_by_role_and_label(Role::ComboBox, "Boundary").click();
    h.run_steps(12);
    h.get_by_label("Inside shapes").click();
    h.run_steps(12);
    assert_eq!(lists(&h), (true, true));
    h.get_by_role_and_label(Role::ComboBox, "Boundary").click();
    h.run_steps(12);
    h.get_by_label("The whole stock").click();
    h.run_steps(12);
    assert_eq!(lists(&h), (false, false));
    let Operation::SurfaceRough(op) = operation(&h, &id) else {
        panic!("a rough");
    };
    assert_eq!(op.boundary, Boundary::WholeStock);
    std::fs::remove_dir_all(&dir).ok();
}

/// The rows a Surface Finish shows for each strategy, besides Targets,
/// Tool, Strategy, Direction, Boundary and Safe Z, which every strategy
/// has, and the rows it does not show.
const ROWS_BY_STRATEGY: [(&str, &[&str], &[&str]); 3] = [
    (
        "Parallel",
        &[
            "Stock to leave",
            "Stepover",
            "Angle",
            "Slope from",
            "Slope to",
            "After roughing",
        ],
        &["Step-down", "Adaptive"],
    ),
    (
        "Waterline",
        &[
            "Stock to leave",
            "Step-down",
            "Stepover",
            "Adaptive",
            "Slope from",
            "Slope to",
            "After roughing",
        ],
        &["Angle"],
    ),
    (
        "Constant scallop",
        &[
            "Stock to leave",
            "Stepover",
            "Slope from",
            "Slope to",
            "After roughing",
        ],
        &["Step-down", "Adaptive", "Angle"],
    ),
];

/// Acceptance 194: a Surface Finish's rows by strategy and by tool.
/// Strategy is three cards, each of which can be chosen, by a click and
/// by the model. The Direction of a Waterline and of a Constant scallop
/// is Conventional or Climb, with no Both ways.
/// Scallop height is there for a tool with a ball alone, and while it
/// is set the Stepover is not, and the spacing it comes to is read
/// back.
#[test]
fn a_surface_finish_shows_its_settings_by_strategy_and_tool() {
    let (mut h, dir) = window("surface-finish-rows");
    let id = add(&mut h, "Surface Finish");

    // The three strategies; each can be chosen.
    for name in ["Parallel", "Waterline", "Constant scallop"] {
        assert!(
            !h.get_by_role_and_label(Role::RadioButton, name)
                .accesskit_node()
                .is_disabled(),
            "{name}"
        );
        assert!(
            h.query_by_role_and_label(Role::RadioButton, &format!("{name}: not available yet"))
                .is_none(),
            "{name}"
        );
    }
    // Nor does the model write one: no path sets a strategy the
    // generator refuses.
    let op = operation(&h, &id);
    let strategy = fields::rows(&op)
        .into_iter()
        .find(|row| row.key == "strategy")
        .unwrap();
    for (index, strategy_of) in dc_app::editor::surface::STRATEGIES.iter().enumerate() {
        let chosen = dc_app::editor::choose(h.state().app().project(), &op, strategy, index);
        assert_eq!(
            chosen.is_err(),
            !dc_app::editor::surface::BUILT.strategy(*strategy_of),
            "{strategy_of:?}"
        );
    }

    // The tools: a ball nose, an end mill, a V-bit; no drill.
    h.get_by_role_and_label(Role::ComboBox, "Tool").click();
    h.run();
    let offered = |h: &H, name: &str| {
        h.query_all_by_role(Role::Button)
            .any(|n| n.accesskit_node().label().as_deref() == Some(name))
    };
    for name in ["1/4 end mill (T1)", "3 mm ball nose (T2)", "60° V-bit (T3)"] {
        assert!(offered(&h, name), "{name}");
    }
    assert!(!offered(&h, "3 mm drill (T4)"));
    button(&h, "1/4 end mill (T1)").click();
    h.run();
    settle(&mut h);

    // Each strategy's rows, the cleanup after roughing among them since
    // slice 18, and none of another strategy's.
    for (strategy, rows, absent) in ROWS_BY_STRATEGY {
        h.get_by_role_and_label(Role::RadioButton, strategy).click();
        h.run();
        for row in rows {
            // Adaptive is a switch; the rest are typed in.
            assert!(has_field(&h, row) || has(&h, row), "{strategy}: {row}");
        }
        assert!(has(&h, "Direction"), "{strategy}");
        for row in absent.iter() {
            assert!(!has(&h, row), "{strategy}: {row}");
        }
    }
    // A Constant scallop's two directions, and a Waterline's; the
    // Adaptive switch is on for a new finish.
    let Operation::SurfaceFinish(op) = operation(&h, &id) else {
        panic!("a finish");
    };
    assert_eq!(op.strategy, FinishStrategy::ConstantScallop);
    for (strategy, chosen) in [
        ("Constant scallop", FinishStrategy::ConstantScallop),
        ("Waterline", FinishStrategy::Waterline),
    ] {
        h.get_by_role_and_label(Role::RadioButton, strategy).click();
        h.run();
        // Two choices may be drawn as a pill and not a dropdown.
        if let Some(dropdown) = h.query_by_role_and_label(Role::ComboBox, "Direction") {
            dropdown.click();
            h.run();
        }
        assert!(h.query_by_label("Both ways").is_none(), "{strategy}");
        h.get_by_label("Climb").click();
        h.run();
        let Operation::SurfaceFinish(op) = operation(&h, &id) else {
            panic!("a finish");
        };
        assert_eq!(op.strategy, chosen);
        assert!(op.adaptive);
        assert_eq!(
            op.direction,
            dc_project::FinishDirection::Climb,
            "{strategy}"
        );
    }
    h.get_by_role_and_label(Role::RadioButton, "Parallel")
        .click();
    h.run();
    // The three directions.
    h.get_by_role_and_label(Role::ComboBox, "Direction").click();
    h.run();
    h.get_by_label("Both ways").click();
    h.run();
    let Operation::SurfaceFinish(op) = operation(&h, &id) else {
        panic!("a finish");
    };
    assert_eq!(op.direction, dc_project::FinishDirection::BothWays);

    // An end mill leaves no scallop: the row is absent.
    assert!(!has_field(&h, "Scallop height"));
    assert!(has_field(&h, "Stepover"));
    // A ball nose does.
    pick_tool(&mut h, "3 mm ball nose (T2)");
    assert!(has_field(&h, "Scallop height"));
    assert!(has_field(&h, "Stepover"), "until a height is set");
    assert!(has(&h, "0.3 mm between passes"), "the tool's 10 % of 3 mm");
    // Set, it sets the spacing: the Stepover is gone, and the spacing
    // is read back: 2·√(2·1.5·0.05 − 0.05²) = 0.768 mm.
    type_in(&mut h, "Scallop height", "0.05");
    let Operation::SurfaceFinish(op) = operation(&h, &id) else {
        panic!("a finish");
    };
    assert_eq!(op.scallop_height_mm, Some(0.05));
    assert!(!has_field(&h, "Stepover"));
    assert!(
        has(&h, "0.768 mm between passes"),
        "the spacing the height comes to"
    );
    // Cleared, the Stepover is back.
    type_in(&mut h, "Scallop height", "");
    assert!(has_field(&h, "Stepover"));
    std::fs::remove_dir_all(&dir).ok();
}

/// A Waterline in the window, as the book's writer found it (phase 7
/// worklog, slice 16), through the accessibility tree. Switching a
/// Parallel set to *Both ways* to Waterline leaves Direction on
/// Conventional, the documented default, so the operation is cut and
/// not refused. And while a ball nose's scallop height sets the
/// step-down, the Step-down field shows the step-down that will be used
/// and is not typed in: `2·√(2·1.5·0.05 − 0.05²)·sin 30°` = 0.3841 mm
/// for the 3 mm ball at 0.05 mm, where the tool's is grey otherwise.
#[test]
fn a_waterline_has_a_direction_and_shows_its_step_down() {
    let (mut h, dir) = window("surface-waterline");
    let id = add(&mut h, "Surface Finish");
    pick_tool(&mut h, "3 mm ball nose (T2)");
    h.get_by_role_and_label(Role::ComboBox, "Direction").click();
    h.run();
    h.get_by_label("Both ways").click();
    h.run();
    h.get_by_role_and_label(Role::RadioButton, "Waterline")
        .click();
    h.run();
    settle(&mut h);
    let Operation::SurfaceFinish(op) = operation(&h, &id) else {
        panic!("a finish");
    };
    assert_eq!(op.strategy, FinishStrategy::Waterline);
    assert_eq!(op.direction, dc_project::FinishDirection::Conventional);
    // The control says so: a pill's Conventional is the one selected, or
    // a dropdown reads Conventional.
    let conventional = h
        .query_by_role_and_label(Role::RadioButton, "Conventional")
        .map(|pill| pill.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True))
        .or_else(|| {
            h.query_by_role_and_label(Role::ComboBox, "Direction")
                .map(|dropdown| {
                    dropdown.accesskit_node().value().as_deref() == Some("Conventional")
                })
        });
    assert_eq!(conventional, Some(true), "Direction shows Conventional");

    // The tool's step-down, until a scallop height sets it.
    let step_down = |h: &H| {
        let node = h.get_by_role_and_label(Role::TextInput, "Step-down");
        let node = node.accesskit_node();
        (
            node.is_disabled(),
            node.placeholder().unwrap_or_default().to_owned(),
            node.description().unwrap_or_default(),
        )
    };
    let (disabled, placeholder, _) = step_down(&h);
    assert!(!disabled);
    assert!(placeholder.starts_with("tool's"), "{placeholder}");
    type_in(&mut h, "Scallop height", "0.05");
    let (disabled, placeholder, said) = step_down(&h);
    assert!(disabled, "the scallop height sets it");
    assert_eq!(placeholder, "scallop's: 0.3841 mm");
    assert!(said.is_empty(), "nothing is wrong: {said}");
    // Why, as its tooltip.
    h.get_by_role_and_label(Role::TextInput, "Step-down")
        .hover();
    h.run();
    assert!(
        says(&h, "Set by the Scallop height: 0.3841 mm"),
        "the tooltip says why"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// Capability 148 in place: a scallop height of zero, and one not below
/// the ball's radius; a stepover out of its range; an angle that is no
/// number; a raster angle out of its range. Each is said at its field,
/// with the range and the reason, and each edit is one undo step.
#[test]
fn surface_values_are_refused_where_they_are_typed() {
    let (mut h, dir) = window("surface-validation");
    let id = add(&mut h, "Surface Finish");
    pick_tool(&mut h, "3 mm ball nose (T2)");
    assert_eq!(said_at(&h, "Scallop height"), "");

    let steps = undo_steps(&h);
    type_in(&mut h, "Scallop height", "0");
    assert_eq!(undo_steps(&h), steps + 1, "one step an edit");
    assert!(
        said_at(&h, "Scallop height").contains("a scallop height is above 0"),
        "{}",
        said_at(&h, "Scallop height")
    );
    type_in(&mut h, "Scallop height", "1.5");
    assert!(
        said_at(&h, "Scallop height")
            .contains("above 0 and below the radius of the tool's ball, 1.5 mm"),
        "{}",
        said_at(&h, "Scallop height")
    );
    type_in(&mut h, "Scallop height", "");
    assert_eq!(said_at(&h, "Scallop height"), "");

    type_in(&mut h, "Stepover", "150");
    assert!(
        said_at(&h, "Stepover").contains("above 0 and at most 1"),
        "{}",
        said_at(&h, "Stepover")
    );
    type_in(&mut h, "Stepover", "25");
    assert_eq!(said_at(&h, "Stepover"), "");

    // An angle is a number; what is not one is refused, and nothing is
    // written.
    let steps = undo_steps(&h);
    type_in(&mut h, "Angle", "steep");
    assert_eq!(undo_steps(&h), steps);
    assert!(
        said_at(&h, "Angle").contains("is not a number"),
        "{}",
        said_at(&h, "Angle")
    );
    type_in(&mut h, "Angle", "45");
    assert_eq!(said_at(&h, "Angle"), "");
    let Operation::SurfaceFinish(op) = operation(&h, &id) else {
        panic!("a finish");
    };
    assert_eq!(op.angle_deg, 45.0);
    assert_eq!(
        h.state().app().undo_label(),
        Some("Set angle of “Surface Finish 1”")
    );

    // Lengths follow the project's units.
    h.state_mut()
        .app_mut()
        .run(dc_app::Command::SetDisplayUnits(dc_project::Units::Inch))
        .unwrap();
    h.run();
    type_in(&mut h, "Stock to leave", "0.01");
    let Operation::SurfaceFinish(op) = operation(&h, &id) else {
        panic!("a finish");
    };
    assert!((op.leave_mm - 0.254).abs() < 1e-9, "{}", op.leave_mm);
    h.state_mut()
        .app_mut()
        .run(dc_app::Command::SetDisplayUnits(dc_project::Units::Mm))
        .unwrap();
    h.run();

    let rough = add(&mut h, "Surface Rough");
    pick_tool(&mut h, "1/4 end mill (T1)");
    h.get_by_role_and_label(Role::RadioButton, "Raster").click();
    h.run();
    type_in(&mut h, "Raster angle", "200");
    assert!(
        said_at(&h, "Raster angle").contains("180"),
        "{}",
        said_at(&h, "Raster angle")
    );
    let Operation::SurfaceRough(op) = operation(&h, &rough) else {
        panic!("a rough");
    };
    assert_eq!(op.clearance, ClearanceStrategy::Raster { angle_deg: 200.0 });
    std::fs::remove_dir_all(&dir).ok();
}

/// Capabilities 144 and 148, slice 15: *Slope from* and *Slope to* are
/// two fields in degrees, empty for no limit. Each takes a number from
/// 0 to 90, with or without its sign; a range outside that, or with the
/// least above the greatest, is said at the field at fault, with the
/// rule; what is not a number is refused and nothing is written; and an
/// empty field clears its end. Each edit is one undo step.
#[test]
fn a_slope_range_is_typed_and_refused_in_place() {
    let (mut h, dir) = window("surface-slope");
    let id = add(&mut h, "Surface Finish");
    pick_tool(&mut h, "3 mm ball nose (T2)");
    let range = |h: &H| {
        let Operation::SurfaceFinish(op) = operation(h, &id) else {
            panic!("a finish");
        };
        (op.slope_min_deg, op.slope_max_deg)
    };
    // Both fields are there, empty, in degrees, each with its help.
    assert_eq!(range(&h), (None, None));
    for (label, key, help) in [
        ("Slope from", "slope_min_deg", "at least this steep"),
        ("Slope to", "slope_max_deg", "at most this steep"),
    ] {
        assert!(has_field(&h, label), "{label}");
        assert_eq!(said_at(&h, label), "", "{label}");
        let node = h.get_by_role_and_label(Role::TextInput, label);
        let said = node.accesskit_node().description().unwrap_or_default();
        assert!(
            said.contains(help) && said.contains("0 (flat) to 90 (vertical)"),
            "{label}: {said}"
        );
        let row = fields::table(Kind::SurfaceFinish)
            .iter()
            .find(|row| row.key == key)
            .expect("the slope rows are in the table");
        assert_eq!(row.group, Group::Strategy, "{label}");
        for units in [dc_project::Units::Mm, dc_project::Units::Inch] {
            assert_eq!(dc_app::editor::unit_suffix(row, units), "°", "{label}");
        }
    }

    let steps = undo_steps(&h);
    type_in(&mut h, "Slope to", "45");
    assert_eq!(undo_steps(&h), steps + 1, "one step an edit");
    assert_eq!(range(&h), (None, Some(45.0)));
    assert_eq!(said_at(&h, "Slope to"), "");
    type_in(&mut h, "Slope from", "30°");
    assert_eq!(range(&h), (Some(30.0), Some(45.0)));
    assert_eq!(said_at(&h, "Slope from"), "");
    // Equal ends are a range, and so are the two limits.
    type_in(&mut h, "Slope from", "45");
    assert_eq!(said_at(&h, "Slope from"), "");
    type_in(&mut h, "Slope from", "0");
    type_in(&mut h, "Slope to", "90");
    assert_eq!(range(&h), (Some(0.0), Some(90.0)));
    assert_eq!(said_at(&h, "Slope from"), "");
    assert_eq!(said_at(&h, "Slope to"), "");

    // Outside 0 to 90: said at the end that is.
    type_in(&mut h, "Slope to", "100");
    assert!(
        said_at(&h, "Slope to").contains("a slope is from 0 (flat) to 90 degrees"),
        "{}",
        said_at(&h, "Slope to")
    );
    assert_eq!(said_at(&h, "Slope from"), "");
    type_in(&mut h, "Slope to", "45");
    assert_eq!(said_at(&h, "Slope to"), "");
    type_in(&mut h, "Slope from", "-5");
    assert!(
        said_at(&h, "Slope from").contains("a slope is from 0 (flat) to 90 degrees"),
        "{}",
        said_at(&h, "Slope from")
    );
    // Upside down: said at the least.
    type_in(&mut h, "Slope from", "60");
    assert_eq!(range(&h), (Some(60.0), Some(45.0)));
    assert!(
        said_at(&h, "Slope from").contains("the least no greater than the greatest"),
        "{}",
        said_at(&h, "Slope from")
    );
    // What is not a number is refused, and nothing is written.
    let steps = undo_steps(&h);
    type_in(&mut h, "Slope from", "steep");
    assert_eq!(undo_steps(&h), steps);
    assert_eq!(range(&h), (Some(60.0), Some(45.0)));
    assert!(
        said_at(&h, "Slope from").contains("is not a number"),
        "{}",
        said_at(&h, "Slope from")
    );
    // Cleared, an end is no limit, and the range is sound again.
    type_in(&mut h, "Slope from", "");
    assert_eq!(range(&h), (None, Some(45.0)));
    assert_eq!(said_at(&h, "Slope from"), "");
    type_in(&mut h, "Slope to", "");
    assert_eq!(range(&h), (None, None));
    std::fs::remove_dir_all(&dir).ok();
}

/// Capability 143, and the design's "Visual design → Operations": a
/// Surface Rough whose two stocks to leave are 0 is offered a fifth of
/// the radius of the finish tool that follows it for the same model. It
/// changes nothing until taken; one click sets both, as one undo step.
/// There is no offer with no finish after it, nor once a leave is set.
#[test]
fn a_rough_is_offered_its_finishs_skin() {
    let (mut h, dir) = window("surface-leave-offer");
    let rough = add(&mut h, "Surface Rough");
    pick_tool(&mut h, "1/4 end mill (T1)");
    let offer = |h: &H| {
        h.query_all_by_role(Role::Status)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .is_some_and(|l| l.contains("A skin a fifth of its radius"))
            })
            .map(|n| n.accesskit_node().label().unwrap_or_default())
    };
    assert_eq!(offer(&h), None, "no finish follows");

    let finish = add(&mut h, "Surface Finish");
    pick_tool(&mut h, "3 mm ball nose (T2)");
    // The finish's own editor has no such offer.
    assert_eq!(offer(&h), None);
    common::open_operation(&mut h, "Surface Rough 1");
    settle(&mut h);
    assert_eq!(
        offer(&h).as_deref(),
        Some(
            "“Surface Finish 1” follows with 3 mm ball nose. A skin a fifth of its radius, 0.3 mm, gives it an even cut."
        )
    );
    // Offered, not set.
    let Operation::SurfaceRough(op) = operation(&h, &rough) else {
        panic!("a rough");
    };
    assert_eq!((op.leave_radial_mm, op.leave_axial_mm), (0.0, 0.0));

    let steps = undo_steps(&h);
    button(&h, "Leave 0.3 mm").click();
    h.run();
    settle(&mut h);
    let Operation::SurfaceRough(op) = operation(&h, &rough) else {
        panic!("a rough");
    };
    assert!((op.leave_radial_mm - 0.3).abs() < 1e-12);
    assert!((op.leave_axial_mm - 0.3).abs() < 1e-12);
    assert_eq!(undo_steps(&h), steps + 1, "one step for both");
    assert_eq!(offer(&h), None, "taken");

    common::command_key(&h, egui::Key::Z);
    h.run();
    settle(&mut h);
    let Operation::SurfaceRough(op) = operation(&h, &rough) else {
        panic!("a rough");
    };
    assert_eq!((op.leave_radial_mm, op.leave_axial_mm), (0.0, 0.0));
    assert!(offer(&h).is_some(), "offered again");

    // A leave of the user's own ends it; a finish that is taken away
    // ends it too.
    type_in(&mut h, "Leave across", "0.5");
    assert_eq!(offer(&h), None);
    type_in(&mut h, "Leave across", "0");
    assert!(offer(&h).is_some());
    h.state_mut()
        .app_mut()
        .run(dc_app::Command::DeleteOperation(finish))
        .unwrap();
    h.run();
    assert_eq!(offer(&h), None);
    std::fs::remove_dir_all(&dir).ok();
}

/// Capability 145: *Inside shapes* names closed shapes to cut within
/// and to keep out of. The lists offer the project's closed shapes, not
/// its model and not an open path; a tick is one undo step; the
/// selection is taken whole, and one with an open shape in it is
/// refused, with the reason at the row, and changes nothing.
#[test]
fn a_boundary_names_closed_shapes() {
    let (mut h, dir) = window("surface-boundary");
    let id = add(&mut h, "Surface Finish");
    pick_tool(&mut h, "3 mm ball nose (T2)");
    h.get_by_role_and_label(Role::ComboBox, "Boundary").click();
    h.run();
    h.get_by_label("Inside shapes").click();
    h.run();
    settle(&mut h);
    let boundary = |h: &H| {
        let Operation::SurfaceFinish(op) = operation(h, &id) else {
            panic!("a finish");
        };
        op.boundary
    };
    assert_eq!(
        boundary(&h),
        Boundary::Shapes {
            within: Vec::new(),
            keep_out: Vec::new()
        }
    );
    let within = h.get_by_role_and_label(Role::ComboBox, "Cut within");
    assert_eq!(within.accesskit_node().value().as_deref(), Some("None"));

    // The list: the closed shapes.
    within.click();
    h.run();
    let ticks: Vec<String> = h
        .query_all_by_role(Role::CheckBox)
        .filter_map(|n| n.accesskit_node().label())
        .filter(|label| ["frame", "island", "scratch", "relief"].contains(&label.as_str()))
        .collect();
    assert_eq!(ticks, ["frame", "island"], "no open path, no model");
    let steps = undo_steps(&h);
    h.get_by_role_and_label(Role::CheckBox, "frame").click();
    h.run();
    assert_eq!(undo_steps(&h), steps + 1);
    assert_eq!(
        boundary(&h),
        Boundary::Shapes {
            within: vec![InstanceId::new("frame")],
            keep_out: Vec::new()
        }
    );
    h.key_press(egui::Key::Escape);
    h.run();
    settle(&mut h);
    assert_eq!(
        h.get_by_role_and_label(Role::ComboBox, "Cut within")
            .accesskit_node()
            .value()
            .as_deref(),
        Some("frame")
    );

    // The selection, for what to keep out of.
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![InstanceId::new(
            "island",
        )]));
    h.run();
    h.get_by_role_and_label(Role::ComboBox, "Keep out of")
        .click();
    h.run();
    button(&h, "Use the selected shapes (1)").click();
    h.run();
    settle(&mut h);
    assert_eq!(
        boundary(&h),
        Boundary::Shapes {
            within: vec![InstanceId::new("frame")],
            keep_out: vec![InstanceId::new("island")]
        }
    );

    // An open shape is refused, at the row, and nothing changes.
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![
            InstanceId::new("island"),
            InstanceId::new("scratch"),
        ]));
    h.run();
    let steps = undo_steps(&h);
    h.get_by_role_and_label(Role::ComboBox, "Keep out of")
        .click();
    h.run();
    button(&h, "Use the selected shapes (2)").click();
    h.run();
    assert_eq!(undo_steps(&h), steps, "nothing was written");
    let said = h
        .get_by_role_and_label(Role::ComboBox, "Keep out of")
        .accesskit_node()
        .description()
        .unwrap_or_default();
    assert!(
        said.contains("“scratch” has an open path: a boundary shape is closed"),
        "{said}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// Whether something in the last frame is painted in `colour`: a
/// rectangle's fill or outline, or a line.
fn painted(h: &H, colour: egui::Color32) -> bool {
    h.output()
        .shapes
        .iter()
        .any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                rect.fill == colour || (rect.stroke.width > 0.0 && rect.stroke.color == colour)
            }
            egui::Shape::LineSegment { stroke, .. } => stroke.color == colour,
            _ => false,
        })
}

/// The review's `h12`: a click refused in target editing says why in
/// the bar as an error (`experience.md`, section 7: the error state is
/// `status.error`), not in the bar's accent green, which reads as done.
/// The bar takes the error tint and rule while the refusal stands, and
/// its accent again once a click is taken.
#[test]
fn a_refusal_in_the_target_bar_is_drawn_as_an_error() {
    let (mut h, dir) = window("surface-targets-refused");
    add(&mut h, "Surface Rough");
    button(&h, "Edit targets").click();
    h.run();
    let palettes = [theme::LIGHT, theme::DARK];
    let in_error = |h: &H| {
        palettes
            .iter()
            .any(|p| painted(h, p.status_error.tint) && painted(h, p.status_error.stroke))
    };
    let in_accent = |h: &H| {
        palettes
            .iter()
            .any(|p| painted(h, p.accent_soft) && painted(h, p.accent))
    };
    assert!(!in_error(&h), "the instruction is not an error");
    h.state_mut()
        .app_mut()
        .toggle_target(&InstanceId::new("frame"));
    h.run();
    assert!(
        says(
            &h,
            "“frame” is not a model: a surface operation cuts models"
        ),
        "the bar says why"
    );
    assert!(in_error(&h), "the refusal is drawn in the error colours");
    h.state_mut()
        .app_mut()
        .toggle_target(&InstanceId::new("i1"));
    h.run();
    assert!(!in_error(&h), "a click that is taken clears it");
    assert!(in_accent(&h));
    button(&h, "Cancel").click();
    h.run();
    std::fs::remove_dir_all(&dir).ok();
}

/// Capability 148: a surface operation cuts models. The Targets row
/// counts models; taking a selection with a drawn shape in it is
/// refused at the row; and in target editing a click on a drawn shape
/// changes nothing and the bar says why, while a click on the model
/// takes it.
#[test]
fn a_surface_operation_targets_models_alone() {
    let (mut h, dir) = window("surface-targets");
    let id = add(&mut h, "Surface Rough");
    let app = h.state().app();
    let summary = dc_app::editor::targets::row_summary(app, &operation(&h, &id));
    assert_eq!(summary.text, "relief");

    // The selection, with a shape that is no model.
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![InstanceId::new("frame")]));
    h.run();
    let steps = undo_steps(&h);
    button(&h, "Target actions").click();
    h.run();
    h.get_by_label("Use selection").click();
    h.run();
    assert_eq!(undo_steps(&h), steps);
    assert_eq!(operation(&h, &id).targets(), [InstanceId::new("i1")]);
    assert!(
        h.query_all(egui_kittest::kittest::by().predicate(|n| {
            n.description()
                .is_some_and(|d| d.contains("“frame” is not a model: a surface operation"))
        }))
        .next()
        .is_some(),
        "the row says why"
    );

    // Target editing: the model can be clicked out and in; a shape
    // cannot be clicked in.
    button(&h, "Edit targets").click();
    h.run();
    let frame = InstanceId::new("frame");
    h.state_mut().app_mut().toggle_target(&frame);
    h.run();
    let editing = h.state().app().target_editing().expect("target editing");
    assert_eq!(editing.targets(), [InstanceId::new("i1")]);
    assert!(
        says(
            &h,
            "“frame” is not a model: a surface operation cuts models"
        ),
        "the bar says why"
    );
    h.state_mut()
        .app_mut()
        .toggle_target(&InstanceId::new("i1"));
    h.run();
    let editing = h.state().app().target_editing().expect("target editing");
    assert!(editing.targets().is_empty());
    assert_eq!(editing.refused(), None, "a click that is taken clears it");
    // A marquee over the model and the shapes round it takes the model.
    h.state_mut()
        .app_mut()
        .box_targets(&[InstanceId::new("frame"), InstanceId::new("i1")], false);
    h.run();
    let editing = h.state().app().target_editing().expect("target editing");
    assert_eq!(editing.targets(), [InstanceId::new("i1")]);
    button(&h, "Cancel").click();
    h.run();

    // With no model named, the row says so in its own words.
    let mut none = operation(&h, &id);
    if let Operation::SurfaceRough(op) = &mut none {
        op.targets.clear();
    }
    h.state_mut()
        .app_mut()
        .run(dc_app::Command::UpdateOperation(none.clone()))
        .unwrap();
    h.run();
    let summary = dc_app::editor::targets::row_summary(h.state().app(), &none);
    assert_eq!(summary.text, "No models");
    std::fs::remove_dir_all(&dir).ok();
}

/// Capabilities 148 and 150: both kinds generate, and their rows, the
/// Warnings drawer and the Simulate step follow each edit. A finish with
/// no rough before it carries `surface_finish_outside_rough` on its row
/// and in the drawer; a rough above it clears the warning; an edit of
/// the rough regenerates its toolpath alone; and the simulation is of
/// both.
#[test]
fn an_edit_regenerates_and_the_simulation_follows() {
    let (mut h, dir) = window("surface-regenerates");
    let finish = add(&mut h, "Surface Finish");
    pick_tool(&mut h, "3 mm ball nose (T2)");
    type_in(&mut h, "Stepover", "40");
    settle(&mut h);
    let moves = |h: &H, id: &OperationId| {
        h.state()
            .app()
            .generation()
            .result(id)
            .map(|result| {
                result
                    .runs
                    .iter()
                    .map(|run| run.toolpath.moves.len())
                    .sum::<usize>()
            })
            .unwrap_or(0)
    };
    assert!(moves(&h, &finish) > 0, "the finish generated");

    // The finish alone: warned of, on its row and in the drawer.
    let rows = dc_app::operations::rows(h.state().app());
    assert_eq!(rows[0].status, dc_app::operations::Status::Warnings(1));
    assert!(
        rows[0].messages[0].contains("no Surface Rough before it cuts its models"),
        "{:?}",
        rows[0].messages
    );
    let drawer: Vec<dc_app::warnings::Row> = dc_app::warnings::panel(h.state().app())
        .into_iter()
        .flat_map(|group| group.rows)
        .collect();
    let row = drawer
        .iter()
        .find(|row| row.code.as_deref() == Some("surface_finish_outside_rough"))
        .expect("the drawer lists it");
    assert_eq!(row.op.as_ref(), Some(&finish));
    assert!(
        row.shown.starts_with("operation `Surface Finish 1` (`"),
        "{}",
        row.shown
    );

    // A rough, moved above it, clears the warning.
    let rough = add(&mut h, "Surface Rough");
    pick_tool(&mut h, "1/4 end mill (T1)");
    h.state_mut()
        .app_mut()
        .run(dc_app::Command::ReorderOperation {
            id: rough.clone(),
            to: 0,
        })
        .unwrap();
    h.run();
    settle(&mut h);
    assert!(moves(&h, &rough) > 0, "the rough generated");
    let codes: Vec<String> = h
        .state()
        .app()
        .warnings()
        .iter()
        .filter_map(|f| f.code.clone())
        .collect();
    assert!(
        !codes.iter().any(|c| c == "surface_finish_outside_rough"),
        "{codes:?}"
    );

    // An edit of the rough regenerates it, and not the finish.
    let (before_rough, before_finish) = (moves(&h, &rough), moves(&h, &finish));
    type_in(&mut h, "Stepover", "80");
    settle(&mut h);
    assert_ne!(moves(&h, &rough), before_rough, "wider passes, fewer moves");
    assert_eq!(moves(&h, &finish), before_finish);

    // The simulation is of both, and current.
    go_to(&mut h, "Simulate");
    settle(&mut h);
    let app = h.state().app();
    assert_eq!(app.sim_blocked(), None);
    assert_eq!(app.sim_state(), dc_app::sim::SimState::Current);
    assert_eq!(app.sim_built().expect("a simulation").plan.runs.len(), 2);

    // And it follows an edit made from here.
    let mut wider = operation(&h, &rough);
    if let Operation::SurfaceRough(op) = &mut wider {
        op.leave_axial_mm = 1.0;
        op.leave_radial_mm = 1.0;
    }
    h.state_mut()
        .app_mut()
        .run(dc_app::Command::UpdateOperation(wider))
        .unwrap();
    h.run();
    settle(&mut h);
    let app = h.state().app();
    assert_eq!(app.sim_state(), dc_app::sim::SimState::Current);
    assert_eq!(app.sim_built().expect("a simulation").plan.runs.len(), 2);
    std::fs::remove_dir_all(&dir).ok();
}

/// The safety pass knows a surface operation's material (S23 to S25,
/// `dc_gcode`'s `Material::Surface`), so a Surface Rough is exported
/// like any operation: the Export step reads as ready, with no error,
/// and the program is there. (Until the two halves of slice 12 were
/// joined the step said that surface operations were not exported.)
#[test]
fn the_export_step_says_a_surface_operation_is_ready() {
    let (mut h, dir) = window("surface-export");
    let rough = add(&mut h, "Surface Rough");
    pick_tool(&mut h, "1/4 end mill (T1)");
    settle(&mut h);
    go_to(&mut h, "Export");
    settle(&mut h);

    let blocking = dc_app::warnings::blocking(h.state().app());
    assert!(blocking.is_empty(), "{blocking:?}");
    assert!(!says(&h, "1 error"), "nothing stops the export");
    assert!(
        !says(&h, "cannot export surface operations"),
        "the build exports them"
    );
    assert!(
        !says(&h, "outside the material it may cut"),
        "the safety pass holds the rough to its own surface"
    );
    let rows = dc_app::operations::rows(h.state().app());
    assert_ne!(rows[0].status, dc_app::operations::Status::Error);
    assert!(h.state().app().generation().result(&rough).is_some());
    // The program is written, and cuts.
    let finished = h.state().app().generation().finished();
    let programs = finished.map(|f| f.programs.as_slice()).unwrap_or_default();
    assert!(!programs.is_empty(), "a program");
    assert!(
        programs.iter().any(|p| p
            .program
            .text
            .lines()
            .filter(|l| l.starts_with("G1"))
            .count()
            > 20),
        "the rough's cutting moves"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// Capability 146 and acceptance 194, slice 18: *After roughing* is a
/// switch of every strategy, off for a new finish. Switched on, it asks
/// for both passes and shows its Walls and Floors switches, each of
/// which clears its pass; switched off, the cleanup is gone and its
/// switches with it. Each change is one undo step.
#[test]
fn the_cleanup_is_switched_on_after_roughing() {
    let (mut h, dir) = window("surface-cleanup");
    let id = add(&mut h, "Surface Finish");
    let cleanup = |h: &H| {
        let Operation::SurfaceFinish(op) = operation(h, &id) else {
            panic!("a finish");
        };
        op.cleanup
    };
    let switch = |h: &H, label: &str| {
        h.query_all_by_label(label)
            .find(|n| matches!(n.accesskit_node().role(), Role::Switch | Role::CheckBox))
            .is_some()
    };
    let click = |h: &mut H, label: &str| {
        h.query_all_by_label(label)
            .find(|n| matches!(n.accesskit_node().role(), Role::Switch | Role::CheckBox))
            .unwrap_or_else(|| panic!("no switch {label}"))
            .click();
        h.run();
        settle(h);
    };
    for strategy in ["Parallel", "Waterline", "Constant scallop"] {
        h.get_by_role_and_label(Role::RadioButton, strategy).click();
        h.run();
        assert!(switch(&h, "After roughing"), "{strategy}");
    }
    assert_eq!(cleanup(&h), None, "off by default");
    assert!(!switch(&h, "Walls") && !switch(&h, "Floors"));

    let steps = undo_steps(&h);
    click(&mut h, "After roughing");
    assert_eq!(undo_steps(&h), steps + 1, "one step");
    assert_eq!(
        cleanup(&h),
        Some(dc_project::Cleanup {
            walls: true,
            floors: true
        })
    );
    assert!(switch(&h, "Walls") && switch(&h, "Floors"));
    click(&mut h, "Floors");
    assert_eq!(undo_steps(&h), steps + 2, "one step");
    assert_eq!(
        cleanup(&h),
        Some(dc_project::Cleanup {
            walls: true,
            floors: false
        })
    );
    click(&mut h, "After roughing");
    assert_eq!(cleanup(&h), None);
    assert!(!switch(&h, "Walls") && !switch(&h, "Floors"));
    std::fs::remove_dir_all(&dir).ok();
}

/// Capability 146: a ball nose cleans walls only (a ball's floor pass
/// leaves scallops; the generator refuses it, `surface_cleanup_cutter`),
/// so with a ball nose the panel does not offer Floors: *After roughing*
/// switched on asks for the walls alone, and Floors is absent, as a
/// field a tool does not use is (`experience.md`; the design's "absent,
/// not disabled"). Choosing a ball nose while Floors is on turns Floors
/// off in the same undo step. The finish is not refused.
#[test]
fn a_ball_nose_is_not_offered_the_floors() {
    let (mut h, dir) = window("surface-cleanup-ball");
    let id = add(&mut h, "Surface Finish");
    let cleanup = |h: &H| {
        let Operation::SurfaceFinish(op) = operation(h, &id) else {
            panic!("a finish");
        };
        op.cleanup
    };
    let switch = |h: &H, label: &str| {
        h.query_all_by_label(label)
            .find(|n| matches!(n.accesskit_node().role(), Role::Switch | Role::CheckBox))
            .is_some()
    };
    let click = |h: &mut H, label: &str| {
        h.query_all_by_label(label)
            .find(|n| matches!(n.accesskit_node().role(), Role::Switch | Role::CheckBox))
            .unwrap_or_else(|| panic!("no switch {label}"))
            .click();
        h.run();
        settle(h);
    };
    let walls_only = Some(dc_project::Cleanup {
        walls: true,
        floors: false,
    });

    pick_tool(&mut h, "3 mm ball nose (T2)");
    let steps = undo_steps(&h);
    click(&mut h, "After roughing");
    assert_eq!(undo_steps(&h), steps + 1, "one step");
    assert_eq!(cleanup(&h), walls_only, "a ball nose asks for the walls");
    assert!(switch(&h, "Walls"));
    assert!(!switch(&h, "Floors"), "Floors is not offered a ball nose");
    assert!(!has(&h, "Floors"));

    // An end mill cleans both: Floors is there, and can be asked for.
    pick_tool(&mut h, "1/4 end mill (T1)");
    assert!(switch(&h, "Floors"));
    click(&mut h, "Floors");
    assert_eq!(
        cleanup(&h),
        Some(dc_project::Cleanup {
            walls: true,
            floors: true
        })
    );
    // Back to the ball nose: Floors goes off with the tool, one step.
    let steps = undo_steps(&h);
    pick_tool(&mut h, "3 mm ball nose (T2)");
    assert_eq!(undo_steps(&h), steps + 1, "one step");
    assert_eq!(cleanup(&h), walls_only);
    assert!(!switch(&h, "Floors"));
    std::fs::remove_dir_all(&dir).ok();
}

/// The maintainer's report on phase 7: "0," typed into a Surface
/// Rough's *Leave across* is refused, and the field keeps showing "0,"
/// with the reason, which says to use a dot, where it showed the last
/// value under the error. A value it takes clears the error and updates
/// the operation, one undo step.
#[test]
fn a_refused_leave_stays_in_its_field_with_the_reason() {
    let (mut h, dir) = window("surface-leave-refused");
    let rough = add(&mut h, "Surface Rough");
    pick_tool(&mut h, "1/4 end mill (T1)");
    let shown = |h: &H| {
        h.get_by_role_and_label(Role::TextInput, "Leave across")
            .accesskit_node()
            .value()
            .unwrap_or_default()
    };
    let leave = |h: &H| {
        let Operation::SurfaceRough(op) = operation(h, &rough) else {
            panic!("a rough");
        };
        op.leave_radial_mm
    };
    assert_eq!(shown(&h), "0");
    let steps = undo_steps(&h);

    type_in(&mut h, "Leave across", "0,");
    assert_eq!(shown(&h), "0,", "what was typed stays in the field");
    assert!(
        said_at(&h, "Leave across").contains("use a dot for decimals"),
        "{}",
        said_at(&h, "Leave across")
    );
    assert_eq!(leave(&h), 0.0);
    assert_eq!(undo_steps(&h), steps, "nothing written");

    type_in(&mut h, "Leave across", "0.25");
    assert_eq!(shown(&h), "0.25");
    assert_eq!(said_at(&h, "Leave across"), "");
    assert!((leave(&h) - 0.25).abs() < 1e-12);
    assert_eq!(undo_steps(&h), steps + 1, "one step");
    std::fs::remove_dir_all(&dir).ok();
}
