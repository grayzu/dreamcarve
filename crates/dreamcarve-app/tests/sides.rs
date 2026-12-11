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
//!
//! And slice 32, the Simulate step of a two-sided project ("Test plan →
//! The window, simulate"; capability 166, acceptance 203 and 207): the
//! turn's marker, which stops the playing once; the Bottom view; a frame
//! with an opening, the tabs across it and the bottom side's cuts seen
//! from below; gouges listed by side; and the side switch and the
//! timeline, which agree. The model under these is `dc-app`'s
//! `tests/sim_sides.rs`.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_project::Depth;
use std::path::{Path, PathBuf};

use common::{
    QueuedDialogs, command_key, copy_fixture, drag, go_to, gouged_plaque, harness, on_screen,
    options, run_or_settle, saved_form, scratch, settle, wgpu_harness,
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
    // Both sides are simulated (slice 32): nothing is refused.
    assert!(!says(&h, "could not be made"));
    assert!(
        h.state()
            .app()
            .sim_built()
            .is_some_and(|b| b.bottom.is_some())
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

/// Program Details says which operation is in no program because it
/// cuts nothing (slice 24's line, `Ready::left_out`, which had no test in
/// the window): a top-side Pocket of a screw hole narrower than its
/// 6.35 mm end mill, first in the list and so a tool run of its own,
/// cuts nothing and has no program; under the programs the line reads
/// *op9 `Too small` cuts nothing and is left out*, below the bottom
/// side's programs. Without that Pocket the line is not there.
#[test]
fn program_details_says_what_is_left_out() {
    let dir = scratch("sides-left-out");
    let path = two_sided_plaque(&dir, Flip::LeftToRight);
    let mut project = dc_project::load(&std::fs::read(&path).unwrap())
        .unwrap()
        .project;
    let mut too_small = project
        .operations
        .iter()
        .find_map(|op| match op {
            dc_project::Operation::Pocket(pocket) if pocket.id.as_str() == "op1" => {
                Some(pocket.clone())
            }
            _ => None,
        })
        .expect("the Panel");
    too_small.id = OperationId::new("op9");
    too_small.name = "Too small".into();
    too_small.targets = vec![InstanceId::new("i5")];
    too_small.depth = Some(Depth::Mm(2.0));
    // First in the list, a tool run of its own before the Engrave's.
    project
        .operations
        .insert(0, dc_project::Operation::Pocket(too_small));
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    let left_out = "op9 `Too small` cuts nothing and is left out";

    let mut h = window(&dir, path);
    h.state_mut()
        .app_mut()
        .prefs_mut()
        .sections
        .insert("export.details".to_owned(), true);
    go_to(&mut h, "Export");
    settle(&mut h);
    assert!(says(&h, left_out), "Program Details lists it");
    let y = |text: &str| {
        h.query_all_by_label_contains(text)
            .next()
            .unwrap()
            .accesskit_node()
            .raw_bounds()
            .unwrap()
            .y0
    };
    assert!(
        y("plaque-bottom-1-") < y(left_out),
        "the line is under the programs"
    );
    assert!(
        says(&h, "plaque-top-1-"),
        "the top side still has its programs"
    );
    std::fs::remove_dir_all(&dir).unwrap();

    // The plaque as it was says nothing of the kind.
    let dir = scratch("sides-left-out-none");
    let path = two_sided_plaque(&dir, Flip::LeftToRight);
    let mut h = window(&dir, path);
    h.state_mut()
        .app_mut()
        .prefs_mut()
        .sections
        .insert("export.details".to_owned(), true);
    go_to(&mut h, "Export");
    settle(&mut h);
    assert!(says(&h, "plaque-top-1-"));
    assert!(!says(&h, "left out"), "nothing is left out");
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
        // Nor the Simulate step's Bottom view.
        assert!(
            h.query_by_role_and_label(Role::Button, "Bottom").is_none(),
            "{step}: no Bottom view"
        );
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

/// The two-sided plaque open on the Simulate step, simulated, playing
/// at the fastest speed.
fn simulating(dir: &Path, flip: Flip) -> H {
    let path = two_sided_plaque(dir, flip);
    let mut h = window(dir, path);
    go_to(&mut h, "Simulate");
    settle(&mut h);
    for _ in 0..4 {
        h.key_press(egui::Key::Equals);
        h.run();
    }
    assert_eq!(h.state().sim_speed(), Some(dc_app::sim::Speed::X500));
    h
}

/// Steps the window until the playback stops, and returns the frames
/// it took.
fn until_it_stops(h: &mut H) -> usize {
    let mut frames = 0;
    loop {
        h.step();
        frames += 1;
        assert!(frames < 20_000, "the playback stops");
        if !h.state().sim_playing() {
            return frames;
        }
    }
}

/// Capability 166 and acceptance 203 in the window: the scrubber has a
/// mark at the turn, *Turn the stock over*, and the panel lists the top
/// side's operations, the turn with the programs' own instruction, then
/// the bottom side's. Play runs the top side and stops once, on the
/// marker: the clock at the turn, the top's rows cut and the bottom's
/// dimmed. Play goes on through the bottom side to the job's end
/// without another stop.
#[test]
fn the_turn_marker_stops_playback_once() {
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        let dir = scratch("sides-sim-turn");
        let mut h = simulating(&dir, flip);
        let (_, total_s) = h.state().sim_time_s();
        let turn_s = h.state().sim_turn_s().expect("a two-sided job has a turn");
        assert!(
            turn_s > 1.0 && turn_s < total_s - 1.0,
            "{turn_s} of {total_s}"
        );
        assert!(
            h.query_by_role_and_label(Role::Label, "Turn the stock over")
                .is_some(),
            "the marker is named"
        );
        let instruction = dc_job::summary::turn_instruction(h.state().app().project()).unwrap();
        assert!(
            says(&h, &instruction),
            "the panel has the turn: {instruction}"
        );
        assert_eq!(
            rows(&h),
            [
                "Border and squiggle",
                "Panel",
                "Cut out",
                "Screw holes",
                "Square recess"
            ],
            "both sides, in cut order"
        );

        h.get_by_role_and_label(Role::Button, "Play").click();
        until_it_stops(&mut h);
        let (at_s, _) = h.state().sim_time_s();
        assert_eq!(
            at_s.to_bits(),
            turn_s.to_bits(),
            "{flip:?}: it stops at the turn"
        );
        assert!(h.state().sim_at_turn());
        let reached: Vec<bool> = h
            .query_all_by_role(Role::ListItem)
            .map(|n| n.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True))
            .collect();
        assert_eq!(reached.iter().filter(|on| **on).count(), 3, "{reached:?}");
        // Held there until Play.
        for _ in 0..5 {
            h.step();
        }
        assert_eq!(h.state().sim_time_s().0.to_bits(), turn_s.to_bits());

        h.get_by_role_and_label(Role::Button, "Play").click();
        until_it_stops(&mut h);
        let (at_s, _) = h.state().sim_time_s();
        assert!(
            (at_s - total_s).abs() < 1e-6,
            "{flip:?}: on to the end, {at_s}"
        );
        assert!(!h.state().sim_at_turn());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// Acceptance 207: the view presets gain **Bottom** in a two-sided
/// project. It looks straight up at the underside, the screen laid out
/// as the stock lies turned over by the project's flip, and is the
/// pressed one of the presets until the view is turned.
#[test]
fn the_bottom_view_is_a_preset() {
    for (flip, x_right, y_down) in [
        (Flip::LeftToRight, false, false),
        (Flip::FrontToBack, true, true),
    ] {
        let dir = scratch("sides-sim-bottom-view");
        let path = two_sided_plaque(&dir, flip);
        let mut h = window(&dir, path);
        go_to(&mut h, "Simulate");
        settle(&mut h);
        assert_eq!(
            h.state().sim_camera().unwrap().view(),
            Some(dc_app::sim::View3::Home)
        );
        h.get_by_role_and_label(Role::Button, "Bottom").click();
        h.run();
        let camera = h.state().sim_camera().unwrap();
        assert_eq!(camera.view(), Some(dc_app::sim::View3::Bottom(flip)));
        assert!(camera.eye().z < 0.0, "{flip:?}: the eye is under the bed");
        let px = |x: f64, y: f64| {
            camera
                .to_screen(dc_geometry::Point3::new(x, y, 0.0))
                .unwrap()
        };
        let (origin, along_x, along_y) = (px(10.0, 10.0), px(60.0, 10.0), px(10.0, 40.0));
        assert_eq!(along_x.0 > origin.0, x_right, "{flip:?}: +X");
        assert_eq!(along_y.1 > origin.1, y_down, "{flip:?}: +Y");
        // The view stays under the bed through further frames: nothing
        // brings the eye back above a two-sided stock.
        for _ in 0..3 {
            h.step();
        }
        assert!(h.state().sim_camera().unwrap().eye().z < 0.0);
        // And the Top view is still a click away.
        h.get_by_role_and_label(Role::Button, "Top").click();
        h.run();
        assert_eq!(
            h.state().sim_camera().unwrap().view(),
            Some(dc_app::sim::View3::Top)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// The side switch and the timeline agree on the Simulate step. The
/// timeline drives: as the playback passes the turn the switch goes to
/// Bottom, and a place asked for in the top side's part puts it back to
/// Top. A press of the switch is a seek: Top shows the stock as the top
/// side leaves it (the turn), Bottom as the bottom side leaves it (the
/// end). The job's end and the turn are both sides' moments, so
/// opening the step moves neither.
#[test]
fn the_side_switch_and_the_timeline_agree() {
    let dir = scratch("sides-sim-switch");
    let mut h = simulating(&dir, Flip::LeftToRight);
    let (at_s, total_s) = h.state().sim_time_s();
    let turn_s = h.state().sim_turn_s().unwrap();
    assert!((at_s - total_s).abs() < 1e-6, "the step opens at the end");
    assert_eq!(h.state().app().face(), Face::Top, "and moves no switch");

    // Played from the start: the top, then, past the turn, the bottom.
    h.get_by_role_and_label(Role::Button, "Play").click();
    until_it_stops(&mut h);
    assert!(h.state().sim_at_turn());
    assert_eq!(h.state().app().face(), Face::Top);
    // Slower, so that a few frames are inside the bottom side's part.
    for _ in 0..2 {
        h.key_press(egui::Key::Minus);
        h.run();
    }
    h.get_by_role_and_label(Role::Button, "Play").click();
    for _ in 0..3 {
        h.step();
    }
    assert!(h.state().sim_time_s().0 > turn_s);
    assert_eq!(
        h.state().app().face(),
        Face::Bottom,
        "the clock is in the bottom"
    );
    assert!(radios(&h, "Bottom").iter().all(|(chosen, _)| *chosen));
    until_it_stops(&mut h);
    assert_eq!(h.state().app().face(), Face::Bottom);

    // Top, pressed at the end: the stock as the top side leaves it.
    choose(&mut h, "Top");
    settle(&mut h);
    assert_eq!(h.state().app().face(), Face::Top);
    assert!(h.state().sim_at_turn());
    // Bottom, pressed at the turn: both sides' moment, nothing moves.
    choose(&mut h, "Bottom");
    settle(&mut h);
    assert_eq!(h.state().app().face(), Face::Bottom);
    assert!(h.state().sim_at_turn());
    // A row of the top side: the clock is in the top's part, and the
    // switch follows it.
    h.get_by_role_and_label(Role::ListItem, "Border and squiggle")
        .click();
    settle(&mut h);
    assert!(h.state().sim_time_s().0 < turn_s);
    assert_eq!(h.state().app().face(), Face::Top);
    // Bottom, pressed there: the end.
    choose(&mut h, "Bottom");
    settle(&mut h);
    assert!((h.state().sim_time_s().0 - total_s).abs() < 1e-6);
    assert_eq!(h.state().app().face(), Face::Bottom);
    // A row of the bottom side, then Top: back to the turn.
    h.get_by_role_and_label(Role::ListItem, "Screw holes")
        .click();
    settle(&mut h);
    assert!(h.state().sim_time_s().0 > turn_s);
    assert_eq!(h.state().app().face(), Face::Bottom);
    choose(&mut h, "Top");
    settle(&mut h);
    assert!(h.state().sim_at_turn());
    assert_eq!(h.state().app().face(), Face::Top);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Acceptance 203 in the window: Result lists what each side cut, its
/// gouges and its uncut material under *Top side* and *Bottom side*,
/// then what only both sides say, *Open* and *Thinnest*. The plaque
/// with a block through it: the top's recess cuts into the block, and
/// the *Skim*, moved to the bottom side, cuts into its underside. Each
/// gouge is under its own side's heading, and a click on the bottom's
/// frames it from below.
#[test]
fn gouges_are_listed_by_side() {
    let dir = scratch("sides-sim-gouges");
    let path = gouged_plaque(&dir);
    let mut project = dc_project::load(&std::fs::read(&path).unwrap())
        .unwrap()
        .project;
    for command in [
        Command::SetSides(Sides::Two {
            flip: Flip::LeftToRight,
        }),
        Command::MoveOperationToSide {
            id: OperationId::new("skim"),
            side: Face::Bottom,
        },
    ] {
        project = command.apply(&project).unwrap();
    }
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    let dialogs = QueuedDialogs::default();
    // Tall, so the whole Result is in view.
    let mut h = harness(
        options(&dir.join("config"), Some(path), &dialogs),
        1440.0,
        2400.0,
    );
    settle(&mut h);
    go_to(&mut h, "Simulate");
    settle(&mut h);
    let built = h.state().app().sim_built().expect("simulated").clone();
    let under = built.bottom.as_ref().expect("two faces");
    assert!(!built.comparison.gouges.is_empty(), "the top has a gouge");
    assert!(!under.comparison.gouges.is_empty(), "the bottom has one");

    // The headings, top to bottom: Top side, Bottom side, and for the
    // gouges and the uncut material again.
    let y_of = |h: &H, text: &str| -> Vec<f32> {
        let mut ys: Vec<f32> = h.query_all_by_label(text).map(|n| n.rect().min.y).collect();
        ys.sort_by(f32::total_cmp);
        ys
    };
    let (tops, bottoms) = (y_of(&h, "Top side"), y_of(&h, "Bottom side"));
    assert!(
        tops.len() >= 2 && tops.len() == bottoms.len(),
        "{tops:?} {bottoms:?}"
    );
    for (top, bottom) in tops.iter().zip(&bottoms) {
        assert!(top < bottom, "the top's part is first");
    }
    assert!(says(&h, "Both sides together:"));
    assert!(says(&h, "Open through the stock: "), "the facts gain Open");
    assert!(says(&h, "Thinnest left between the two sides: "));

    // Each side's gouge row is under its own heading.
    let strings = h.state().app().strings();
    let project = h.state().app().project().clone();
    let above = dc_app::sim::gouge_rows_on(&project, strings, &built, Face::Top);
    let below = dc_app::sim::gouge_rows_on(&project, strings, &built, Face::Bottom);
    assert!(
        below.iter().any(|row| row.text.starts_with("Skim · ")),
        "{below:?}"
    );
    assert!(
        above.iter().all(|row| !row.text.starts_with("Skim · ")),
        "{above:?}"
    );
    let row_y = |h: &H, text: &str| {
        h.query_all_by_role(Role::Button)
            .find(|n| n.accesskit_node().label().as_deref() == Some(text))
            .unwrap_or_else(|| panic!("no row {text}"))
            .rect()
            .min
            .y
    };
    // The Gouges' own pair of headings is the one just above the rows.
    let heading_above =
        |ys: &[f32], y: f32| ys.iter().copied().filter(|h| *h < y).fold(0.0, f32::max);
    let top_row = row_y(&h, &above[0].text);
    let skim = below
        .iter()
        .find(|row| row.text.starts_with("Skim · "))
        .unwrap();
    let bottom_row = row_y(&h, &skim.text);
    assert!(top_row < bottom_row);
    assert!(heading_above(&tops, top_row) > heading_above(&bottoms, top_row));
    assert!(heading_above(&bottoms, bottom_row) > heading_above(&tops, bottom_row));
    assert!(
        says(&h, "· 2 gouges") || says(&h, "gouges"),
        "the summary counts both sides"
    );

    // A click on the bottom's row looks at its places from below.
    h.query_all_by_role(Role::Button)
        .find(|n| n.accesskit_node().label().as_deref() == Some(skim.text.as_str()))
        .unwrap()
        .click();
    h.run();
    let camera = h.state().sim_camera().unwrap();
    assert_eq!(
        camera.view(),
        Some(dc_app::sim::View3::Bottom(Flip::LeftToRight))
    );
    // And one on the top's from the top.
    h.query_all_by_role(Role::Button)
        .find(|n| n.accesskit_node().label().as_deref() == Some(above[0].text.as_str()))
        .unwrap()
        .click();
    h.run();
    assert_eq!(
        h.state().sim_camera().unwrap().view(),
        Some(dc_app::sim::View3::Top)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A frame of the two-sided plaque, rendered (skipped with no adapter).
/// The cut-out goes through the stock from the top, with tabs across
/// its trench; the square recess is cut from the bottom, here through
/// the whole thickness, so the bottom side alone opens the stock there.
///
/// - From the Top: through the recess the bed shows, though the top
///   side never cut there; and a tab stands in the trench.
/// - From the Bottom: through the recess nothing shows but the card's
///   own colour (the bed is not drawn from below), so an open cell is
///   open from both views; the underside is drawn, and a tab spans the
///   trench.
/// - At the turn, where the bottom side has cut nothing yet, the
///   recess is closed again: the underside there is uncut stock.
#[test]
fn a_frame_shows_an_opening_and_the_tabs() {
    use dc_job::sim::Solid;

    let dir = scratch("sides-sim-frame");
    let path = two_sided_plaque(&dir, Flip::LeftToRight);
    let mut project = dc_project::load(&std::fs::read(&path).unwrap())
        .unwrap()
        .project;
    let through = project.stock.thickness_mm;
    for op in &mut project.operations {
        if let dc_project::Operation::Pocket(pocket) = op
            && pocket.id.as_str() == "op2"
        {
            pocket.depth = through.map(Depth::Mm);
        }
    }
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    let dialogs = QueuedDialogs::default();
    let Some(mut h) = wgpu_harness(
        "a_frame_shows_an_opening_and_the_tabs",
        options(&dir.join("config"), Some(path), &dialogs),
        1280.0,
        800.0,
    ) else {
        std::fs::remove_dir_all(&dir).ok();
        return;
    };
    settle(&mut h);
    go_to(&mut h, "Simulate");
    settle(&mut h);
    h.query_all_by_role_and_label(Role::RadioButton, "By operation")
        .next()
        .expect("Colour's choices")
        .click();
    h.run();
    let built = h.state().app().sim_built().expect("simulated").clone();
    let under = built.bottom.as_ref().expect("two faces");
    let thickness_mm = built.finished.top_z_mm();
    let grid = *built.finished.grid();
    let solid = Solid::new(&built.finished, &under.finished, &under.turn).unwrap();
    // A cell with every cell within `reach` of it like it.
    let middle_of = |reach: u32, like: &dyn Fn(u32, u32) -> bool| -> dc_geometry::Point {
        for j in reach..grid.ny() - reach {
            for i in reach..grid.nx() - reach {
                let all =
                    (j - reach..=j + reach).all(|v| (i - reach..=i + reach).all(|u| like(u, v)));
                if all {
                    return grid.centre(i, j);
                }
            }
        }
        panic!("no such place on the stock");
    };
    // The recess, opened by the bottom side alone: wider than the
    // trench, so the eye sees through it from either end.
    let open = middle_of(30, &|i, j| solid.is_open(i, j));
    let (oi, oj) = grid.cell_at(open).unwrap();
    assert!(
        (built.finished.z_mm(oi, oj).unwrap() - thickness_mm).abs() <= 0.0,
        "the top side cut nothing over the recess"
    );
    // A tab: in the trench's depth, standing from the bed, not open.
    let tab = middle_of(3, &|i, j| {
        let z = built.finished.z_mm(i, j).unwrap();
        z > 0.5 && z < thickness_mm * 0.5 && !solid.is_open(i, j)
    });
    let tab_top_mm = {
        let (i, j) = grid.cell_at(tab).unwrap();
        built.finished.z_mm(i, j).unwrap()
    };
    // Uncut on both faces.
    let plain = middle_of(3, &|i, j| solid.span_mm(i, j) == Some((thickness_mm, 0.0)));

    let pane = h.state().layout().viewport;
    let palette = dreamcarve_app::theme::Palette::of(h.ctx.theme());
    let (background, bed) = (palette.viewport_bg.to_array(), palette.sim_bed.to_array());
    let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).take(3).all(|(a, b)| a.abs_diff(b) <= 6);
    let shot = |h: &mut H, at: dc_geometry::Point, z_mm: f64| -> [u8; 4] {
        let camera = h.state().sim_camera().unwrap();
        let (x, y) = camera
            .to_screen(dc_geometry::Point3::new(at.x, at.y, z_mm))
            .expect("in front of the eye");
        let image = h.render().expect("a frame renders");
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a pixel inside a 1280 × 800 image"
        )]
        let (px, py) = (
            (f64::from(pane.left()) + x).round() as u32,
            (f64::from(pane.top()) + y).round() as u32,
        );
        image.get_pixel(px, py).0
    };

    let half_mm = thickness_mm / 2.0;
    h.get_by_role_and_label(Role::Button, "Top").click();
    h.run();
    let through = shot(&mut h, open, half_mm);
    assert!(
        near(through, bed),
        "from the top the bed shows through: {through:?}, the bed {bed:?}"
    );
    let at_tab = shot(&mut h, tab, tab_top_mm);
    assert!(
        !near(at_tab, bed) && !near(at_tab, background),
        "a tab stands: {at_tab:?}"
    );
    let top_face = shot(&mut h, plain, thickness_mm);
    assert!(!near(top_face, bed) && !near(top_face, background));

    h.get_by_role_and_label(Role::Button, "Bottom").click();
    h.run();
    let through = shot(&mut h, open, half_mm);
    assert!(
        near(through, background),
        "from below the opening is open: {through:?}, the card {background:?}"
    );
    let at_tab = shot(&mut h, tab, 0.0);
    assert!(
        !near(at_tab, background),
        "a tab spans the trench from below: {at_tab:?}"
    );
    let underside = shot(&mut h, plain, 0.0);
    assert!(
        !near(underside, background),
        "the underside is drawn: {underside:?}"
    );

    // At the turn, which a click on its label shows, the bottom has
    // cut nothing: the recess is closed.
    h.get_by_role_and_label(Role::Label, "Turn the stock over")
        .click();
    h.run();
    settle(&mut h);
    assert!(h.state().sim_at_turn());
    let before = shot(&mut h, open, 0.0);
    assert!(
        near(before, underside),
        "at the turn the underside is uncut: {before:?} and {underside:?}"
    );
    h.get_by_role_and_label(Role::Button, "Top").click();
    h.run();
    let closed = shot(&mut h, open, thickness_mm);
    assert!(
        near(closed, top_face),
        "and from the top the stock is whole there: {closed:?} and {top_face:?}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// The committed two-sided fixture in `dir` without its alignment holes
/// and their Drill: the ball, its four model tabs, a rough and a finish
/// a side.
fn ball_without_holes(dir: &Path) -> PathBuf {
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
    let path = dir.join("two-sided.dcv");
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    path
}

/// Slice 33, capability 159 and acceptance 207: the Stock step of a
/// two-sided project has **Add alignment holes** with its Diameter
/// beside it, under Turned over, and the hint while no pair is drilled.
/// The button is one undo step: the holes, their group and their Drill
/// come and go together. A project with one side has none of it.
#[test]
fn add_alignment_holes_is_one_undo_step() {
    let dir = scratch("sides-holes");
    let path = ball_without_holes(&dir);
    let mut h = window(&dir, path);
    go_to(&mut h, "Stock");
    let hint = "No pair of holes is drilled from the top side";
    assert!(says(&h, hint), "the hint, while there is no pair");
    assert!(h.query_all_by_label("Hole diameter").next().is_some());
    let before = h.state().app().project().clone();
    h.get_by_role_and_label(Role::Button, "Add alignment holes")
        .click();
    run_or_settle(&mut h);
    assert_eq!(h.state().app().undo_label(), Some("Add alignment holes"));
    let after = h.state().app().project().clone();
    let holes: Vec<&str> = after
        .instances
        .iter()
        .map(|i| i.name.as_str())
        .filter(|name| name.starts_with("Alignment hole"))
        .collect();
    assert_eq!(holes.len(), 4, "{holes:?}");
    assert!(after.groups.iter().any(|g| g.name == "Alignment holes"));
    assert_eq!(after.operations.len(), before.operations.len() + 1);
    assert!(!says(&h, hint), "a pair is drilled now");

    command_key(&h, egui::Key::Z);
    h.run();
    assert_eq!(*h.state().app().project(), before, "one step undoes it all");
    assert!(says(&h, hint));
    std::fs::remove_dir_all(&dir).unwrap();

    // One side: no button, no field, no hint.
    let dir = scratch("sides-holes-one");
    let mut h = window(&dir, copy_fixture("plaque.dcv", &dir));
    go_to(&mut h, "Stock");
    assert!(h.query_all_by_label("Add alignment holes").next().is_none());
    assert!(h.query_all_by_label("Hole diameter").next().is_none());
    assert!(!says(&h, hint));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Slice 33, capability 158: a model's Properties in a two-sided project
/// have *Centre in thickness*, with the stock above and below the model
/// read back; pressed, the model moves in Z as one undo step. With one
/// side the row is not there.
#[test]
fn centre_in_thickness_is_in_a_models_properties() {
    let dir = scratch("sides-centre");
    let path = ball_without_holes(&dir);
    let mut h = window(&dir, path);
    let ball = InstanceId::new("i1");
    // The ball raised by a millimetre first.
    h.state_mut()
        .app_mut()
        .run(Command::SetModel {
            id: dc_project::ModelId::new("m1"),
            edit: dc_job::model::ModelEdit::Top {
                instance: ball.clone(),
                top_mm: 2.0,
            },
        })
        .unwrap();
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![ball.clone()]));
    go_to(&mut h, "Design");
    settle(&mut h);
    assert!(
        says(&h, "2.00 mm of stock above the model"),
        "the read-back"
    );
    h.get_by_role_and_label(Role::Button, "Centre in thickness")
        .click();
    run_or_settle(&mut h);
    assert_eq!(
        h.state().app().undo_label(),
        Some("Centre “Ball” in the thickness")
    );
    assert!(says(
        &h,
        "3.00 mm of stock above the model, 3.00 mm below it"
    ));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The maintainer's decisions of 2026-12-07 on the Simulate step, in the
/// window: Bottom on the side switch takes the 3D view to the Bottom
/// view, Top brings back the view it had; the playback going into the
/// bottom side's part does the same while the view is not one the user
/// chose by hand; and 9 is the Bottom view's key, listed in the
/// Simulation menu with the other views.
#[test]
fn the_side_switch_moves_the_3d_view() {
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        let dir = scratch("sides-sim-view");
        let mut h = simulating(&dir, flip);
        let view = |h: &H| h.state().sim_camera().and_then(|c| c.view());
        assert_eq!(view(&h), Some(dc_app::sim::View3::Home));
        let home = h.state().sim_camera().unwrap();

        choose(&mut h, "Bottom");
        settle(&mut h);
        assert_eq!(view(&h), Some(dc_app::sim::View3::Bottom(flip)), "{flip:?}");
        choose(&mut h, "Top");
        settle(&mut h);
        assert_eq!(view(&h), Some(dc_app::sim::View3::Home), "{flip:?}");
        assert_eq!(h.state().sim_camera().unwrap().yaw_rad, home.yaw_rad);

        // Top pressed at the end is the turn. The playback from there
        // goes into the bottom side's part: the view goes under with it.
        assert!(h.state().sim_at_turn());
        for _ in 0..2 {
            h.key_press(egui::Key::Minus);
            h.run();
        }
        h.get_by_role_and_label(Role::Button, "Play").click();
        for _ in 0..3 {
            h.step();
        }
        assert_eq!(h.state().app().face(), Face::Bottom);
        assert_eq!(view(&h), Some(dc_app::sim::View3::Bottom(flip)), "{flip:?}");
        until_it_stops(&mut h);

        // A view chosen by hand: the playback leaves it.
        h.get_by_role_and_label(Role::Button, "Front").click();
        h.run();
        h.get_by_role_and_label(Role::ListItem, "Border and squiggle")
            .click();
        settle(&mut h);
        assert_eq!(h.state().app().face(), Face::Top, "the switch follows");
        assert_eq!(view(&h), Some(dc_app::sim::View3::Front), "the view stays");

        // 9: the Bottom view.
        h.key_press(egui::Key::Num9);
        h.run();
        assert_eq!(
            view(&h),
            Some(dc_app::sim::View3::Bottom(flip)),
            "{flip:?}: 9"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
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

/// What the text field named `label` shows.
fn field(h: &H, label: &str) -> String {
    h.get_by_role_and_label(Role::TextInput, label)
        .value()
        .unwrap_or_default()
}

/// The two-sided fixture's ball, with no alignment hole and, `tabbed`
/// or not, its four model tabs.
fn ball_in(dir: &Path, tabbed: bool) -> PathBuf {
    let path = ball_without_holes(dir);
    if !tabbed {
        let mut project = dc_project::load(&std::fs::read(&path).unwrap())
            .unwrap()
            .project;
        project.model_tabs.clear();
        std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    }
    path
}

/// Slice 34, capability 163 and acceptance 207: a model's tab selected
/// on the Viewport has Width and Thickness in its Properties, and no
/// Height, which is a Profile's tab's; each typed value is one undo
/// step, and a thickness above the stock's is said at the field. The
/// Tab tool on the model's outline adds a model tab of the default size
/// there; Delete deletes it.
#[test]
fn a_model_tab_has_a_thickness() {
    let dir = scratch("sides-model-tab");
    let mut h = window(&dir, ball_in(&dir, true));
    go_to(&mut h, "Design");
    settle(&mut h);
    // `tab1`, at the middle of the outline's edge from (40, 30) to (30, 40).
    let at_screen = on_screen(&h, Point::new(35.0, 35.0));
    common::click_at(&mut h, at_screen, egui::Modifiers::NONE);
    assert!(h.query_by_label("Properties · tab1").is_some());
    assert_eq!(["Width", "Thickness"].map(|l| field(&h, l)), ["6", "6"]);
    assert!(h.query_all_by_label("Height").next().is_none());
    type_in(&mut h, "Thickness", "4");
    assert_eq!(h.state().app().undo_label(), Some("Edit tab"));
    let thickness = |h: &H| h.state().app().project().model_tabs[0].thickness_mm;
    assert_eq!(thickness(&h), 4.0);
    type_in(&mut h, "Thickness", "30");
    settle(&mut h);
    assert_eq!(thickness(&h), 30.0);
    assert!(
        says(&h, "at most the stock's thickness"),
        "the problem at the field"
    );
    command_key(&h, egui::Key::Z);
    h.run();
    assert_eq!(thickness(&h), 4.0);
    h.get_by_role_and_label(Role::Button, "Delete").click();
    run_or_settle(&mut h);
    assert_eq!(h.state().app().project().model_tabs.len(), 3);
    assert_eq!(h.state().app().undo_label(), Some("Delete tab"));

    // The Tab tool on the ball's outline: a model tab where clicked.
    h.state_mut().app_mut().arm(dc_app::Tool::Tab);
    h.run();
    let at_screen = on_screen(&h, Point::new(37.5, 32.5));
    common::click_at(&mut h, at_screen, egui::Modifiers::NONE);
    assert_eq!(h.state().app().undo_label(), Some("Add tab"));
    let added = h.state().app().project().model_tabs.last().unwrap().clone();
    assert_eq!(added.instance, InstanceId::new("i1"));
    assert!((added.x_mm - 7.5).abs() < 0.05 && (added.y_mm - 2.5).abs() < 0.05);
    assert_eq!((added.width_mm, added.thickness_mm), (10.0, 6.0));
    assert!(h.state().app().project().tabs.is_empty(), "no Profile tab");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Slice 34, capability 164 and acceptance 201 and 207: with no tab and
/// no skin, the operation that frees the ball has the error, in place in
/// its editor, naming the ball, with *Place tabs*, which arms the Tab
/// tool with the ball selected on the Design step. Four tabs placed with
/// the tool end it.
#[test]
fn the_loose_error_is_on_its_operation() {
    let dir = scratch("sides-loose");
    let mut h = window(&dir, ball_in(&dir, false));
    settle(&mut h);
    let project = h.state().app().project().clone();
    let freed: Vec<&dc_project::Operation> = project
        .operations
        .iter()
        .filter(|op| dc_app::sides::loose_part(h.state().app(), op.id()).is_some())
        .collect();
    let [freed] = freed.as_slice() else {
        panic!("one operation frees the ball: {freed:?}");
    };
    go_to(&mut h, "Operations");
    if freed.face() == Face::Bottom {
        choose(&mut h, "Bottom");
    }
    common::open_operation(&mut h, freed.name());
    settle(&mut h);
    assert!(
        says(&h, "would leave “Ball 1” loose"),
        "the error in place, naming the model"
    );
    assert!(says(&h, "add tabs round it, or leave a skin"));
    h.get_by_role_and_label(Role::Button, "Place tabs").click();
    run_or_settle(&mut h);
    assert_eq!(h.state().app().tool(), dc_app::Tool::Tab);
    assert_eq!(
        h.state().app().selection().instances(),
        [InstanceId::new("i1")]
    );
    for at in [(35.0, 35.0), (25.0, 35.0), (25.0, 25.0), (35.0, 25.0)] {
        let at_screen = on_screen(&h, Point::new(at.0, at.1));
        common::click_at(&mut h, at_screen, egui::Modifiers::NONE);
    }
    assert_eq!(h.state().app().project().model_tabs.len(), 4);
    settle(&mut h);
    assert!(
        project
            .operations
            .iter()
            .all(|op| dc_app::sides::loose_part(h.state().app(), op.id()).is_none())
    );
    assert!(!says(&h, "loose"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Slice 34, capability 162: a surface operation's Boundary group has
/// **Past the edge line** under *To the model's edge*, in a two-sided
/// project, with its help; typed, it is one undo step, and a value past
/// the stock is said at the field. A one-sided project's surface
/// operation has no such row.
#[test]
fn past_the_edge_line_is_in_the_boundary_group() {
    let dir = scratch("sides-past-edge");
    let mut h = window(&dir, ball_in(&dir, true));
    let sections = &mut h.state_mut().app_mut().prefs_mut().sections;
    sections.insert(
        dc_app::editor::Group::Boundary.section(dc_app::operations::Kind::SurfaceRough),
        true,
    );
    common::open_operation(&mut h, "Rough the top");
    settle(&mut h);
    assert_eq!(field(&h, "Past the edge line"), "0");
    type_in(&mut h, "Past the edge line", "1");
    let past = |h: &H| {
        h.state()
            .app()
            .project()
            .operations
            .iter()
            .find(|o| o.id().as_str() == "o2")
            .and_then(dc_project::Operation::past_edge_mm)
    };
    assert_eq!(past(&h), Some(1.0));
    type_in(&mut h, "Past the edge line", "40");
    settle(&mut h);
    assert!(says(&h, "it must be from -26 to"), "the range at the field");
    std::fs::remove_dir_all(&dir).unwrap();

    let dir = scratch("sides-past-edge-one");
    // The ball turned back to one side: its tabs and bottom-side
    // operations go with the second side.
    let path = ball_in(&dir, false);
    let mut project = dc_project::load(&std::fs::read(&path).unwrap())
        .unwrap()
        .project;
    project.operations.retain(|op| op.face() == Face::Top);
    project.stock.sides = Sides::One;
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    let mut h = window(&dir, path);
    go_to(&mut h, "Operations");
    let surface = h
        .state()
        .app()
        .project()
        .operations
        .iter()
        .find(|o| o.past_edge_mm().is_some())
        .map(|o| o.name().to_owned())
        .expect("a surface operation");
    let sections = &mut h.state_mut().app_mut().prefs_mut().sections;
    for kind in [
        dc_app::operations::Kind::SurfaceRough,
        dc_app::operations::Kind::SurfaceFinish,
    ] {
        sections.insert(dc_app::editor::Group::Boundary.section(kind), true);
    }
    common::open_operation(&mut h, &surface);
    assert!(
        h.query_all_by_label("Boundary").next().is_some(),
        "the Boundary group is open"
    );
    assert!(h.query_all_by_label("Past the edge line").next().is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}
