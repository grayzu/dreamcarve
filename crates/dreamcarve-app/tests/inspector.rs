// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! View ▸ Inspector (`docs/specs/phase-4/experience.md`, section 2,
//! "Inspector", amended 2026-12-04; functional spec, capability 50): how
//! the Inspector shows, an A/B setting the maintainer asked for after a
//! tester found the card snapping in and resizing the drawing jarring.
//! *Opens with Selection* is the app as it was, and the default; its
//! behaviour is `kittest::inspector_shows_properties_only_with_a_selection`
//! and `kittest::inspector_lies_over_the_viewport_below_the_minimum`.
//! Here: *Always Shown* and *Floating* keep the Viewport still, and the
//! View menu switches between the three at once and remembers the choice.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::float_cmp,
    reason = "test code reports failure by panicking"
)]

mod common;

use common::{QueuedDialogs, copy_fixture, go_to, harness, open_operation, options, scratch};
use dreamcarve_shell::{GuiPrefs, Paths, gui_prefs};
use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

type H = Harness<'static, dreamcarve_app::Shell>;

/// A window on a copy of the plaque in `dir`, 1280 × 800, its `gui.toml`
/// saying `mode` and an Inspector 310 px wide; its toolpaths generated.
fn plaque_in(dir: &std::path::Path, mode: &str) -> H {
    let plaque = copy_fixture("plaque.dcv", dir);
    let config = dir.join("config");
    let mut file = GuiPrefs::default();
    file.panels.right_width = 310.0;
    file.panels.inspector = mode.to_owned();
    gui_prefs::save(&Paths::in_dir(config.clone()), &file).unwrap();
    let dialogs = QueuedDialogs::default();
    let mut h = harness(options(&config, Some(plaque), &dialogs), 1280.0, 800.0);
    common::settle(&mut h);
    h
}

/// Selects the plaque's square alone, as a click on it would.
fn select_square(h: &mut H) {
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![
            dc_project::InstanceId::new("i4"),
        ]));
    h.run();
}

/// The camera the shell holds.
fn camera(h: &H) -> dc_app::Camera {
    h.state().app().view().camera
}

/// Two cameras are the same view: no refit, no pan, no zoom.
fn assert_same_view(got: dc_app::Camera, want: dc_app::Camera, what: &str) {
    let same = (got.px_per_mm - want.px_per_mm).abs() < 1e-9
        && got.centre_mm.distance_to(want.centre_mm) < 1e-9;
    assert!(same, "{what}: {got:?}, was {want:?}");
}

/// The stock as the Viewport draws it, on the window.
fn stock_on_screen(h: &H) -> egui::Rect {
    let stock = &h.state().app().project().stock;
    egui::Rect::from_two_pos(
        common::on_screen(h, dc_geometry::Point::new(0.0, 0.0)),
        common::on_screen(h, dc_geometry::Point::new(stock.width_mm, stock.height_mm)),
    )
}

/// The Inspector's title for the selected shapes, where it shows.
fn properties_title(h: &H) -> Option<egui::Rect> {
    h.query_by_label_contains("Properties ·").map(|n| n.rect())
}

/// Whether `label` is shown inside the Inspector's card.
fn in_inspector(h: &H, label: &str) -> bool {
    let Some(card) = h.state().layout().inspector else {
        return false;
    };
    h.query_all_by_label(label)
        .any(|node| card.contains_rect(node.rect()))
}

/// Opens View ▸ Inspector.
fn open_inspector_menu(h: &mut H) {
    h.get_by_label("View").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "Inspector").hover();
    h.run();
}

/// *Always Shown*: the Inspector is docked on Design, Tools and
/// Operations whether or not anything is selected, so the Viewport's
/// card and its view are the same before and after a selection, and
/// after the close button deselects. With nothing selected the card
/// shows its title and one sentence saying what to select, and no close
/// button; a selection fills it as before. Its width is the remembered
/// one. Stock, which has no Inspector, has none.
#[test]
fn always_shown_keeps_the_viewport_still_and_shows_an_empty_state() {
    let dir = scratch("inspector-always");
    let mut h = plaque_in(&dir, "always");
    go_to(&mut h, "Design");
    assert!(h.state().app().selection().is_empty());
    let layout = h.state().layout();
    let card = layout
        .inspector
        .expect("the Inspector, with nothing selected");
    assert!(
        (card.width() - 310.0).abs() < 0.5,
        "its width is the preference's: {card:?}"
    );
    assert!(
        (card.left() - layout.viewport.right() - 8.0).abs() < 0.5,
        "docked beside the Viewport: {layout:?}"
    );
    let viewport = layout.viewport;
    let view = camera(&h);
    assert!(
        in_inspector(&h, "Select a shape to see its properties."),
        "the empty state says what to select"
    );
    assert!(in_inspector(&h, "Properties"), "the empty state's title");
    assert!(
        h.query_by_label("Close the Inspector").is_none(),
        "nothing to close with nothing selected"
    );

    select_square(&mut h);
    assert_eq!(h.state().layout().viewport, viewport, "selecting");
    assert_same_view(camera(&h), view, "selecting");
    let card = h.state().layout().inspector.expect("the Inspector");
    let title = properties_title(&h).expect("the square's Properties");
    assert!(card.contains_rect(title));
    assert!(!in_inspector(&h, "Select a shape to see its properties."));

    // The close button deselects, and the card stays, empty.
    h.get_by_label("Close the Inspector").click();
    h.run();
    assert!(h.state().app().selection().is_empty());
    assert_eq!(h.state().layout().viewport, viewport, "deselecting");
    assert_same_view(camera(&h), view, "deselecting");
    assert!(in_inspector(&h, "Select a shape to see its properties."));

    // Tools and Operations have theirs, the same width; opening an
    // operation fills it without moving the Viewport.
    go_to(&mut h, "Tools");
    assert!(in_inspector(&h, "Select a tool to see its settings."));
    go_to(&mut h, "Operations");
    assert!(in_inspector(&h, "Select an operation to edit it."));
    let viewport = h.state().layout().viewport;
    let view = camera(&h);
    open_operation(&mut h, "Panel");
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Depth")
            .is_some()
    );
    assert_eq!(
        h.state().layout().viewport,
        viewport,
        "opening an operation"
    );
    assert_same_view(camera(&h), view, "opening an operation");

    // Stock has no Inspector.
    go_to(&mut h, "Stock");
    assert_eq!(h.state().layout().inspector, None);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// *Floating*: the Inspector comes with the selection as a card over the
/// Viewport's right side, 8 px in from its top, right and bottom, and
/// the Viewport keeps its card and its view: nothing resizes, refits or
/// pans. The top-right pill moves clear of the card. A click and the
/// wheel on the card are the card's: the square stays selected and the
/// view does not zoom. Fit frames the stock in the room the card leaves.
/// Deselecting takes the card away and leaves the view as it was.
#[test]
fn floating_inspector_lies_over_the_viewport_and_keeps_it_still() {
    let dir = scratch("inspector-floating");
    let mut h = plaque_in(&dir, "floating");
    go_to(&mut h, "Design");
    assert_eq!(h.state().layout().inspector, None, "nothing selected");
    let viewport = h.state().layout().viewport;
    let view = camera(&h);

    select_square(&mut h);
    let layout = h.state().layout();
    assert_eq!(layout.viewport, viewport, "the Viewport keeps its card");
    assert_same_view(camera(&h), view, "selecting");
    let card = layout.inspector.expect("the floating Inspector");
    assert!(viewport.contains_rect(card), "{card:?} over {viewport:?}");
    for (edge, gap) in [
        ("top", card.top() - viewport.top()),
        ("right", viewport.right() - card.right()),
        ("bottom", viewport.bottom() - card.bottom()),
    ] {
        assert!((gap - 8.0).abs() < 0.5, "8 px in at the {edge}: {gap}");
    }
    assert!(
        (card.width() - 310.0).abs() < 0.5,
        "the remembered width: {card:?}"
    );
    assert!(card.contains_rect(properties_title(&h).expect("its Properties")));

    // The top-right pill stands clear of the card, on the Viewport.
    for (role, label) in [
        (Role::Button, "Layers"),
        (Role::RadioButton, "By operation"),
        (Role::RadioButton, "By depth"),
    ] {
        let at = h.get_by_role_and_label(role, label).rect();
        assert!(
            viewport.contains_rect(at) && !at.intersects(card),
            "{label} {at:?} is clear of the card {card:?}"
        );
    }

    // A click on the card's empty foot, over the drawing, is the card's:
    // on the drawing it would have deselected.
    let foot = egui::pos2(card.center().x, card.bottom() - 4.0);
    common::click_at(&mut h, foot, egui::Modifiers::NONE);
    assert!(
        !h.state().app().selection().is_empty(),
        "the click did not reach the drawing"
    );
    h.event(egui::Event::PointerMoved(foot));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 1.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    h.run();
    assert_same_view(camera(&h), view, "the wheel over the card");

    // Fit frames the stock clear of the card.
    let pane_point = egui::pos2(viewport.left() + 120.0, viewport.center().y);
    h.event(egui::Event::PointerMoved(pane_point));
    h.key_press(egui::Key::F);
    h.run();
    let stock = stock_on_screen(&h);
    assert!(
        stock.right() <= card.left(),
        "the stock {stock:?} is clear of the card {card:?}"
    );
    let fitted = camera(&h);

    // Deselecting takes the card away; the view stays.
    h.state_mut().app_mut().select(dc_app::Selection::Nothing);
    h.run();
    assert_eq!(h.state().layout().inspector, None);
    assert_eq!(h.state().layout().viewport, viewport);
    assert_same_view(camera(&h), fitted, "deselecting");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// View ▸ Inspector is a choice of three with the current one checked,
/// *Opens with Selection* by default; a choice takes effect in the same
/// frame and is written to `gui.toml`, so a new window starts with it.
#[test]
fn view_menu_switches_the_inspector_at_once_and_remembers_it() {
    let dir = scratch("inspector-menu");
    let plaque = copy_fixture("plaque.dcv", &dir);
    let config = dir.join("config");
    let dialogs = QueuedDialogs::default();
    let mut h = harness(
        options(&config, Some(plaque.clone()), &dialogs),
        1280.0,
        800.0,
    );
    assert_eq!(
        h.state().app().prefs().panels.inspector,
        dc_app::InspectorMode::WithSelection
    );
    go_to(&mut h, "Design");
    let wide = h.state().layout().viewport;
    select_square(&mut h);
    let docked = h.state().layout();
    assert!(docked.viewport.width() < wide.width(), "today's: docked");

    open_inspector_menu(&mut h);
    let checked = |h: &H, label: &str| {
        h.get_by_role_and_label(Role::Button, label)
            .accesskit_node()
            .toggled()
            == Some(egui::accesskit::Toggled::True)
    };
    assert!(checked(&h, "Opens with Selection"));
    assert!(!checked(&h, "Always Shown") && !checked(&h, "Floating"));
    h.get_by_label("Floating").click();
    h.run();
    assert_eq!(
        h.state().app().prefs().panels.inspector,
        dc_app::InspectorMode::Floating
    );
    let layout = h.state().layout();
    let card = layout.inspector.expect("the Inspector floats");
    assert_eq!(
        layout.viewport.width(),
        wide.width(),
        "the Viewport's room back"
    );
    assert!(layout.viewport.contains_rect(card), "{layout:?}");
    let saved = gui_prefs::load(&Paths::in_dir(config.clone())).prefs;
    assert_eq!(saved.panels.inspector, "floating");

    open_inspector_menu(&mut h);
    assert!(checked(&h, "Floating"));
    h.get_by_label("Always Shown").click();
    h.run();
    h.state_mut().app_mut().select(dc_app::Selection::Nothing);
    h.run();
    let layout = h.state().layout();
    assert!(layout.inspector.is_some(), "docked with nothing selected");
    assert_eq!(layout.viewport, docked.viewport, "beside the Viewport");
    drop(h);

    let saved = gui_prefs::load(&Paths::in_dir(config.clone())).prefs;
    assert_eq!(saved.panels.inspector, "always");
    let h = harness(options(&config, Some(plaque), &dialogs), 1280.0, 800.0);
    assert_eq!(
        h.state().app().prefs().panels.inspector,
        dc_app::InspectorMode::Always
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
