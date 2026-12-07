// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Two-sided machining in the window, slice 27
//! (`docs/specs/phase-7/two-sided-design.md`, "Test plan → The window,
//! sides" and "Visual design"; two-sided functional spec, capabilities
//! 155 to 157, 160 and 168; acceptance 195, 196 and 207): driven through
//! the accessibility tree on egui's CPU harness. Sides and Turned over
//! on the Stock step; One refused while the bottom side has something;
//! the side switch, one state on the Operations, Simulate and Export
//! steps and over the Viewport; the Bottom view; a shape moved on the
//! bottom; an operation moved to the other side; Program Details with
//! the turn. And a one-sided project's window, which shows none of it
//! but the Stock step's Sides row. The model under each is `dc-app`'s
//! `tests/sides.rs`.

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
    QueuedDialogs, command_key, copy_fixture, drag, go_to, harness, on_screen, options,
    run_or_settle, saved_form, scratch, settle,
};
use dc_app::Command;
use dc_geometry::Point;
use dc_project::{Face, Flip, InstanceId, OperationId, Sides, Turn};
use dreamcarve_app::Shell;
use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

type H = Harness<'static, Shell>;

/// The plaque as a two-sided project in `dir`: turned over by `flip`,
/// its *Square recess* Pocket (`op2`) and its *Screw holes* Bore (`op3`)
/// on the bottom side.
fn two_sided_plaque(dir: &Path, flip: Flip) -> PathBuf {
    let path = copy_fixture("plaque.dcv", dir);
    let mut project = dc_project::load(&std::fs::read(&path).unwrap())
        .unwrap()
        .project;
    for command in [
        Command::SetSides(Sides::Two { flip }),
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
    let dialogs = QueuedDialogs::default();
    let mut h = harness(
        options(&dir.join("config"), Some(project), &dialogs),
        1440.0,
        1000.0,
    );
    settle(&mut h);
    h
}

/// The radio buttons named `label`, as (selected, disabled).
fn radios(h: &H, label: &str) -> Vec<(bool, bool)> {
    h.query_all_by_role(Role::RadioButton)
        .filter(|n| n.accesskit_node().label().as_deref() == Some(label))
        .map(|n| {
            let node = n.accesskit_node();
            (
                node.toggled() == Some(egui::accesskit::Toggled::True),
                node.is_disabled(),
            )
        })
        .collect()
}

/// Clicks the first radio button named `label`.
fn choose(h: &mut H, label: &str) {
    h.query_all_by_role(Role::RadioButton)
        .find(|n| n.accesskit_node().label().as_deref() == Some(label))
        .unwrap_or_else(|| panic!("no option {label}"))
        .click();
    run_or_settle(h);
}

fn says(h: &H, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

fn rows(h: &H) -> Vec<String> {
    h.query_all_by_role(Role::ListItem)
        .filter_map(|n| n.accesskit_node().label())
        .collect()
}

/// The operations whose toolpaths the Scene holds to draw.
fn drawn(h: &H) -> Vec<String> {
    h.state()
        .app()
        .scene()
        .operations()
        .iter()
        .filter(|op| !op.runs.is_empty())
        .map(|op| op.id.as_str().to_owned())
        .collect()
}

fn sides_of(h: &H) -> Sides {
    h.state().app().project().stock.sides
}

/// Acceptance 207 and capability 155: the Stock step has **Sides**, *One*
/// and *Two*, under Thickness; with Two, **Turned over** with *Left to
/// right* and *Front to back*, and under it what must stay put for the
/// work zero and that Z zero is set again. Each choice is made in place
/// and is one undo step; back to One, with nothing on the bottom, the
/// project saves as it was.
#[test]
fn sides_and_turned_over_on_the_stock_step() {
    let dir = scratch("sides-stock-step");
    let path = copy_fixture("plaque.dcv", &dir);
    let before = saved_form(&path);
    let mut h = window(&dir, path);
    go_to(&mut h, "Stock");
    assert_eq!(radios(&h, "One"), [(true, false)], "one side, the default");
    assert_eq!(radios(&h, "Two"), [(false, false)]);
    // With one side there is nothing more: no flip, no note.
    assert!(radios(&h, "Left to right").is_empty());
    assert!(radios(&h, "Front to back").is_empty());
    assert!(!says(&h, "Turned over"));
    assert!(!says(&h, "Set Z zero again"));

    choose(&mut h, "Two");
    assert_eq!(
        sides_of(&h),
        Sides::Two {
            flip: Flip::LeftToRight
        }
    );
    assert_eq!(radios(&h, "Two"), [(true, false)]);
    assert_eq!(radios(&h, "Left to right"), [(true, false)]);
    assert_eq!(radios(&h, "Front to back"), [(false, false)]);
    assert!(says(&h, "Turned over"));
    assert!(says(
        &h,
        "Work zero stays at the table's bottom-left corner."
    ));
    assert!(says(&h, "Set Z zero again after turning."));
    assert_eq!(h.state().app().undo_label(), Some("Set two sides"));
    // The step's summary says so.
    assert!(says(&h, "two sides"));

    choose(&mut h, "Front to back");
    assert_eq!(sides_of(&h).flip(), Some(Flip::FrontToBack));
    assert_eq!(radios(&h, "Front to back"), [(true, false)]);
    assert_eq!(
        h.state().app().undo_label(),
        Some("Turn the stock over front to back")
    );
    command_key(&h, egui::Key::Z);
    h.run();
    assert_eq!(sides_of(&h).flip(), Some(Flip::LeftToRight), "undone");
    assert_eq!(radios(&h, "Left to right"), [(true, false)]);

    choose(&mut h, "One");
    assert_eq!(sides_of(&h), Sides::One);
    assert!(radios(&h, "Left to right").is_empty());
    assert_eq!(
        dc_project::save(h.state().app().project()).unwrap(),
        before,
        "back to One saves as it was"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Acceptance 195: while the bottom side has an operation the switch
/// back to One is refused: the control is off and the reason is said
/// under it, by the operation's name; nothing is deleted. Once the
/// operations are back on the top side, One can be chosen.
#[test]
fn one_is_refused_while_the_bottom_has_an_operation() {
    let dir = scratch("sides-one-refused");
    let path = two_sided_plaque(&dir, Flip::LeftToRight);
    let mut h = window(&dir, path);
    go_to(&mut h, "Stock");
    assert_eq!(radios(&h, "One"), [(false, true)], "One is off");
    assert_eq!(radios(&h, "Two"), [(true, true)]);
    assert!(
        says(
            &h,
            "is on the bottom side: move it to the top side, or delete it"
        ),
        "the reason is said"
    );
    // The flip is still the user's.
    assert_eq!(radios(&h, "Front to back"), [(false, false)]);
    let operations = h.state().app().project().operations.len();
    h.query_all_by_role(Role::RadioButton)
        .find(|n| n.accesskit_node().label().as_deref() == Some("One"))
        .unwrap()
        .click();
    run_or_settle(&mut h);
    assert!(sides_of(&h).is_two(), "nothing changed");
    assert_eq!(h.state().app().project().operations.len(), operations);

    for id in ["op2", "op3"] {
        h.state_mut()
            .app_mut()
            .run(Command::MoveOperationToSide {
                id: OperationId::new(id),
                side: Face::Top,
            })
            .unwrap();
    }
    h.run();
    assert_eq!(radios(&h, "One"), [(false, false)], "One can be chosen");
    assert!(!says(&h, "is on the bottom side"));
    choose(&mut h, "One");
    assert_eq!(sides_of(&h), Sides::One);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Acceptance 207 and capability 156: the side switch is in the header
/// of the Operations, Simulate and Export steps and over the Viewport,
/// and all of them are one state: set on one step, it is what the next
/// shows. It is no undo step.
#[test]
fn the_switch_is_one_state_on_three_steps() {
    let dir = scratch("sides-switch");
    let path = two_sided_plaque(&dir, Flip::LeftToRight);
    let mut h = window(&dir, path);
    let undo = h.state().app().undo_label().map(str::to_owned);

    go_to(&mut h, "Operations");
    // The header's and the Viewport's.
    assert_eq!(radios(&h, "Bottom"), [(false, false); 2]);
    assert_eq!(h.state().app().face(), Face::Top);
    assert_eq!(rows(&h), ["Border and squiggle", "Panel", "Cut out"]);
    choose(&mut h, "Bottom");
    assert_eq!(h.state().app().face(), Face::Bottom);
    assert_eq!(radios(&h, "Bottom"), [(true, false); 2], "both follow");
    assert_eq!(rows(&h), ["Screw holes", "Square recess"]);

    go_to(&mut h, "Export");
    assert!(
        radios(&h, "Bottom").iter().all(|(chosen, _)| *chosen),
        "the Export step shows the same side"
    );
    assert!(!radios(&h, "Bottom").is_empty());
    choose(&mut h, "Top");
    assert_eq!(h.state().app().face(), Face::Top);

    go_to(&mut h, "Simulate");
    settle(&mut h);
    let on_simulate = radios(&h, "Bottom");
    assert!(!on_simulate.is_empty(), "the Simulate step has the switch");
    assert!(on_simulate.iter().all(|(chosen, _)| !*chosen));
    // Until the stock has two faces the simulation of two sides is
    // refused by name, and the step says so as it says any refusal.
    assert!(
        says(&h, "two sides") || says(&h, "two-sided") || says(&h, "both sides"),
        "the Simulate step says why nothing is simulated"
    );
    choose(&mut h, "Bottom");
    assert_eq!(h.state().app().face(), Face::Bottom);

    go_to(&mut h, "Operations");
    assert_eq!(radios(&h, "Bottom"), [(true, false); 2]);
    assert_eq!(rows(&h), ["Screw holes", "Square recess"]);
    assert_eq!(
        h.state().app().undo_label().map(str::to_owned),
        undo,
        "the switch is no undo step"
    );
    // The Stock and Design steps have the Viewport's switch alone.
    go_to(&mut h, "Design");
    assert_eq!(radios(&h, "Bottom"), [(true, false)]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Acceptance 196 in the window, for both flips: with Bottom chosen the
/// Viewport draws the stock as it lies turned over (a marked point at
/// its mirror image on the pane, the stock on the same rectangle), says
/// so in its chip, lists the bottom side's operations and draws their
/// toolpaths and no other. On a machine with an adapter the frame is
/// rendered and the stock's fill is the bottom's tone where the top's
/// was.
#[test]
fn the_bottom_view_draws_the_mirror_and_says_so() {
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        let dir = scratch(&format!(
            "sides-bottom-view-{}",
            flip.describe().replace(' ', "-")
        ));
        let path = two_sided_plaque(&dir, flip);
        let mut h = window(&dir, path);
        go_to(&mut h, "Operations");
        settle(&mut h);
        let project = h.state().app().project().clone();
        let turn = Turn::of(&project).unwrap();
        let marked = Point::new(30.0, 20.0);
        let corners = [
            Point::new(0.0, 0.0),
            Point::new(project.stock.width_mm, project.stock.height_mm),
        ];
        let on_top: Vec<egui::Pos2> = corners
            .iter()
            .chain([&marked])
            .map(|p| on_screen(&h, turn.point(*p)))
            .collect();
        assert!(!says(&h, "Bottom side"));
        assert_eq!(drawn(&h).len(), 3);

        choose(&mut h, "Bottom");
        settle(&mut h);
        let words = flip.describe();
        assert!(
            says(&h, &format!("Bottom side · turned over {words}")),
            "{flip:?}: the chip says which side"
        );
        assert_eq!(h.state().app().view().camera.turned, Some(flip));
        for (p, want) in corners.iter().chain([&marked]).zip(&on_top) {
            let got = on_screen(&h, *p);
            assert!(
                (got - *want).length() < 0.01,
                "{flip:?}: {p:?} is drawn at {got:?}, its mirror image is {want:?}"
            );
        }
        // The bottom side's toolpaths, and no other.
        let drawn = drawn(&h);
        assert_eq!(drawn.len(), 2, "{drawn:?}");
        assert!(drawn.contains(&"op2".to_owned()) && drawn.contains(&"op3".to_owned()));
        assert_eq!(rows(&h), ["Screw holes", "Square recess"]);

        choose(&mut h, "Top");
        assert!(!says(&h, "Bottom side"));
        assert_eq!(h.state().app().view().camera.turned, None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// The same, rendered (skipped with no adapter): on the bottom side the
/// stock is filled in `viewport.stock.bottom`, a shape's outline is
/// drawn at its mirror image on the pane and no longer where the top
/// side draws it, and the flip line is drawn in `viewport.flip_line`.
#[test]
fn a_frame_of_the_bottom_side_is_the_mirror() {
    let dir = scratch("sides-bottom-frame");
    let path = two_sided_plaque(&dir, Flip::LeftToRight);
    let dialogs = QueuedDialogs::default();
    let Some(mut h) = common::wgpu_harness(
        "a_frame_of_the_bottom_side_is_the_mirror",
        options(&dir.join("config"), Some(path), &dialogs),
        1440.0,
        1000.0,
    ) else {
        std::fs::remove_dir_all(&dir).unwrap();
        return;
    };
    settle(&mut h);
    {
        let app = h.state_mut().app_mut();
        app.view_mut().visibility.grid = false;
        app.set_visibility(dc_app::Visibility {
            grid: false,
            ..dc_app::Visibility::default()
        });
        // No toolpath in the way of the outlines.
        let ids: Vec<OperationId> = app
            .project()
            .operations
            .iter()
            .map(|o| o.id().clone())
            .collect();
        for id in ids {
            if !app.view().hidden_ops.contains(&id) {
                app.toggle_hidden(&id);
            }
        }
    }
    h.run();
    let palette = dreamcarve_app::theme::Palette::of(h.ctx.theme());
    let project = h.state().app().project().clone();
    let turn = Turn::of(&project).unwrap();
    let stock_centre = Point::new(project.stock.width_mm / 2.0, project.stock.height_mm / 2.0);
    type Pixel<'a> = &'a dyn Fn(u32, u32) -> Option<[u8; 4]>;
    let near = |pixel: Pixel<'_>, at: egui::Pos2, colour: egui::Color32, by: u8| {
        let want = colour.to_array();
        let mut found = 0;
        for dy in -2_i32..=2 {
            for dx in -2_i32..=2 {
                #[allow(clippy::cast_possible_truncation, reason = "a pixel of the window")]
                let (x, y) = (at.x.round() as i32 + dx, at.y.round() as i32 + dy);
                let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
                    continue;
                };
                let Some(p) = pixel(x, y) else {
                    continue;
                };
                if (0..3).all(|k| p[k].abs_diff(want[k]) <= by) {
                    found += 1;
                }
            }
        }
        found
    };
    let top = h.render().expect("a frame renders");
    let top = |x: u32, y: u32| (x < top.width() && y < top.height()).then(|| top.get_pixel(x, y).0);
    // A point of an outline whose mirror image is on no outline: the
    // top side draws a line at it and none at its mirror image.
    let vertices: Vec<Point> = h
        .state()
        .app()
        .scene()
        .shapes()
        .iter()
        .flat_map(|shape| &shape.flat)
        .flat_map(|outline| outline.vertices().iter().map(|v| v.point()))
        .collect();
    let (edge, top_at, mirror_at) = vertices
        .iter()
        .map(|p| (*p, on_screen(&h, *p), on_screen(&h, turn.point(*p))))
        .find(|(_, at, mirrored)| {
            (*mirrored - *at).length() > 12.0
                && near(&top, *at, palette.viewport_shape, 40) > 0
                && near(&top, *mirrored, palette.viewport_shape, 40) == 0
        })
        .expect("the plaque has a point whose mirror image is on no outline");

    h.state_mut().app_mut().set_face(Face::Bottom);
    h.run();
    let bottom_at = on_screen(&h, edge);
    assert!(
        (bottom_at - mirror_at).length() < 0.01,
        "the point is at its mirror image on the pane"
    );
    let bottom = h.render().expect("a frame renders");
    let bottom = |x: u32, y: u32| {
        (x < bottom.width() && y < bottom.height()).then(|| bottom.get_pixel(x, y).0)
    };
    assert!(
        near(&bottom, bottom_at, palette.viewport_shape, 40) > 0,
        "the bottom side draws the outline at its mirror image {bottom_at:?}"
    );
    assert_eq!(
        near(&bottom, top_at, palette.viewport_shape, 40),
        0,
        "and not where the top side drew it"
    );
    // The fill: a point of the stock clear of every shape.
    let clear = on_screen(&h, Point::new(3.0, 3.0));
    assert!(
        near(&bottom, clear, palette.viewport_stock_bottom, 3) > 0,
        "the bottom side's stock is its own tone"
    );
    // The flip line, across the stock at its middle.
    let on_line = on_screen(&h, Point::new(stock_centre.x, 4.0));
    let line: usize = (0..40)
        .map(|k| {
            #[allow(clippy::cast_precision_loss, reason = "a few pixels")]
            let at = on_line - egui::vec2(0.0, k as f32);
            // A thin dashed line, blended into the fill at its edges.
            near(&bottom, at, palette.viewport_flip_line, 90)
        })
        .sum();
    assert!(line > 0, "the flip line is drawn");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Capability 156, "a shape or model is still one thing": a shape
/// dragged on the bottom side follows the pointer there, and is the
/// same shape, moved, on the top side: one undo step.
#[test]
fn moving_a_shape_on_the_bottom_moves_it_on_the_top() {
    let dir = scratch("sides-move-on-bottom");
    let path = two_sided_plaque(&dir, Flip::LeftToRight);
    let mut h = window(&dir, path);
    go_to(&mut h, "Design");
    choose(&mut h, "Bottom");
    let id = InstanceId::new("i4");
    let bounds = |h: &H| h.state().app().scene().shape(&id).unwrap().bounds.unwrap();
    let before = bounds(&h);
    // Selected first, so its Properties are open and the view is fitted
    // in what they leave before the drag reads the camera.
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![id.clone()]));
    h.run();
    // Press on the square's outline, a quarter of the way up its left
    // edge (clear of where a selection's handles would be), and drag
    // 40 px right and 24 px up on the screen.
    let grab = Point::new(
        before.min.x,
        before.min.y + (before.max.y - before.min.y) / 4.0,
    );
    let from = on_screen(&h, grab);
    let to = from + egui::vec2(40.0, -24.0);
    let camera = h.state().app().view().camera;
    let let_go = camera.to_world(common::in_pane(&h, to));
    drag(&mut h, from, to, egui::PointerButton::Primary);
    let after = bounds(&h);
    let scale = camera.px_per_mm;
    let (dx, dy) = (after.min.x - before.min.x, after.min.y - before.min.y);
    // Right on the bottom side's screen is towards −X of the project.
    assert!(
        (dx + 40.0 / scale).abs() < 0.5 && (dy - 24.0 / scale).abs() < 0.5,
        "moved by ({dx}, {dy}) mm at {scale} px/mm"
    );
    // It followed the pointer: the grabbed point is where it let go.
    let now = Point::new(grab.x + dx, grab.y + dy);
    assert!(now.distance_to(let_go) < 0.5, "{now:?} against {let_go:?}");
    // The same shape on the top side.
    choose(&mut h, "Top");
    assert_eq!(bounds(&h), after);
    assert!(
        h.state()
            .app()
            .undo_label()
            .is_some_and(|label| label.starts_with("Move")),
        "{:?}",
        h.state().app().undo_label()
    );
    command_key(&h, egui::Key::Z);
    h.run();
    assert_eq!(bounds(&h), before, "one undo step");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Acceptance 195 and capability 160: a row's menu has *Move to the
/// bottom side* (or *top*); the operation goes there with every setting
/// kept and leaves the list shown; *Add* adds to the side shown.
#[test]
fn an_operation_moved_to_the_other_side_keeps_its_settings() {
    let dir = scratch("sides-move-operation");
    let path = two_sided_plaque(&dir, Flip::LeftToRight);
    let mut h = window(&dir, path);
    go_to(&mut h, "Operations");
    let find = |h: &H, id: &str| {
        h.state()
            .app()
            .project()
            .operations
            .iter()
            .find(|o| o.id().as_str() == id)
            .unwrap()
            .clone()
    };
    let before = find(&h, "op1");
    assert_eq!(before.face(), Face::Top);
    h.get_by_role_and_label(Role::ListItem, "Panel")
        .click_secondary();
    h.run();
    assert!(h.query_by_label("Move to the top side").is_none());
    h.get_by_label("Move to the bottom side").click();
    run_or_settle(&mut h);
    let after = find(&h, "op1");
    assert_eq!(after.face(), Face::Bottom);
    assert_eq!(after.clone().with_face(Face::Top), before, "its settings");
    assert_eq!(
        rows(&h),
        ["Border and squiggle", "Cut out"],
        "it left the list"
    );
    assert_eq!(
        h.state().app().undo_label(),
        Some("Move “Panel” to the bottom side")
    );

    choose(&mut h, "Bottom");
    assert_eq!(rows(&h), ["Screw holes", "Panel", "Square recess"]);
    h.get_by_role_and_label(Role::ListItem, "Panel")
        .click_secondary();
    h.run();
    assert!(h.query_by_label("Move to the bottom side").is_none());
    h.get_by_label("Move to the top side").click();
    run_or_settle(&mut h);
    assert_eq!(find(&h, "op1"), before, "back as it was");

    // Add, on the bottom side, with the square selected.
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![InstanceId::new("i4")]));
    h.run();
    h.query_all_by_role(Role::Button)
        .find(|n| n.accesskit_node().label().as_deref() == Some("Add"))
        .unwrap()
        .click();
    h.run();
    h.get_by_role_and_label(Role::MenuItem, "Pocket").click();
    run_or_settle(&mut h);
    settle(&mut h);
    let new = h.state().app().project().operations.last().unwrap().clone();
    assert_eq!(
        new.face(),
        Face::Bottom,
        "a new operation is on the side shown"
    );
    assert_eq!(rows(&h).len(), 3);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Capability 168: the Export step's Program Details lists the top
/// side's programs under the top's heading, a row for the turn, then the
/// bottom side's under theirs, whichever side the switch shows.
#[test]
fn program_details_lists_the_turn() {
    let dir = scratch("sides-program-details");
    let path = two_sided_plaque(&dir, Flip::LeftToRight);
    let mut h = window(&dir, path);
    h.state_mut()
        .app_mut()
        .prefs_mut()
        .sections
        .insert("export.details".to_owned(), true);
    go_to(&mut h, "Export");
    settle(&mut h);
    let turn = "Turn the stock over, left to right, and put it back in the same place. Keep X and Y zero; set Z zero again.";
    for side in ["Top", "Bottom"] {
        choose(&mut h, side);
        settle(&mut h);
        assert!(says(&h, "Top side, the stock as set up, "), "{side}");
        assert!(says(&h, turn), "{side}: the turn is a row");
        assert!(
            says(&h, "Bottom side, the stock turned over left to right, "),
            "{side}"
        );
        assert!(says(&h, "plaque-top-1-"), "{side}");
        assert!(says(&h, "plaque-bottom-1-"), "{side}");
    }
    // In run order: the top's heading, the turn, the bottom's heading.
    let y = |text: &str| {
        h.query_all_by_label_contains(text)
            .next()
            .unwrap()
            .accesskit_node()
            .raw_bounds()
            .unwrap()
            .y0
    };
    assert!(y("Top side, the stock as set up, ") < y(turn));
    assert!(y(turn) < y("Bottom side, the stock turned over left to right, "));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// "A project with one side is what it was": on every step of the
/// one-sided plaque there is no side switch, no chip, no *Turned over*,
/// no *Move to the … side* in a row's menu, and Program Details has no
/// side's heading and no turn. Only the Stock step's Sides row is new,
/// reading *One*.
#[test]
fn a_one_sided_project_shows_no_sides() {
    let dir = scratch("sides-one-sided");
    let path = copy_fixture("plaque.dcv", &dir);
    let mut h = window(&dir, path);
    h.state_mut()
        .app_mut()
        .prefs_mut()
        .sections
        .insert("export.details".to_owned(), true);
    for step in [
        "Design",
        "Stock",
        "Tools",
        "Operations",
        "Simulate",
        "Export",
    ] {
        go_to(&mut h, step);
        settle(&mut h);
        assert!(!says(&h, "Bottom side"), "{step}: no chip");
        assert!(!says(&h, "Turned over"), "{step}");
        assert!(!says(&h, "Turn the stock over"), "{step}");
        assert!(!says(&h, "Top side"), "{step}");
        assert!(radios(&h, "Left to right").is_empty(), "{step}");
        // *Bottom* is the side switch's, but on the Stock step, where it
        // is Z zero's.
        let bottoms = radios(&h, "Bottom").len();
        assert_eq!(bottoms, usize::from(step == "Stock"), "{step}: no switch");
        assert_eq!(h.state().app().face(), Face::Top);
        assert_eq!(h.state().app().view().camera.turned, None);
    }
    go_to(&mut h, "Stock");
    assert_eq!(radios(&h, "One"), [(true, false)]);
    go_to(&mut h, "Operations");
    assert_eq!(rows(&h).len(), 5, "every operation is listed");
    h.get_by_role_and_label(Role::ListItem, "Panel")
        .click_secondary();
    h.run();
    assert!(h.query_by_label("Move to the bottom side").is_none());
    assert!(h.query_by_label("Move to the top side").is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}
