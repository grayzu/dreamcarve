// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The Fillet or Chamfer tool (**Shape ▸ Fillet or Chamfer Corners…**;
//! functional capability 93, after the maintainer's request of
//! 2026-11-29): any corner of any shape picked on the Viewport, or every
//! corner of the selected shapes, rounded or cut off straight in one
//! undo step. The corner geometry is `dc-geometry`'s (`Path::fillet`,
//! `Path::chamfer`, `Path::is_corner`) and tested there; these tests hold
//! the tool: the picks, the bar, the preview, Done and Escape, and what
//! becomes of a shape that keeps its sizes.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_app::command::NewShape;
use dc_app::edit::{Boolean, CornerCut};
use dc_app::test_support::Harness;
use dc_app::tool::{Adjust, CornerScope, Event, Key, SizeField, ToolOption};
use dc_app::{App, Command, Pointer, Selection, Tool};
use dc_geometry::{Path, PathNode, Point, Polyline, Span, Transform, Vertex};
use dc_project::{FeatureDefinition, FeatureInstance, InstanceId, Shape};

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A rectangle that keeps its sizes, 40 × 30, its corners at (10, 10)
/// and (50, 40).
fn sized_rectangle(name: &str) -> NewShape {
    let rectangle = Shape::Rectangle {
        width_mm: 40.0,
        height_mm: 30.0,
        corner: dc_project::Corner::Square,
    };
    NewShape {
        name: name.to_owned(),
        profiles: rectangle.outline(0.01).unwrap().unwrap(),
        shape: Some(rectangle),
        transform: Transform::translate(30.0, 25.0),
        construction: false,
        group: None,
    }
}

/// A plain outline through `points`.
fn outline(name: &str, points: &[(f64, f64)], closed: bool) -> NewShape {
    NewShape {
        name: name.to_owned(),
        shape: None,
        profiles: vec![Polyline::new(
            points.iter().map(|&(x, y)| Vertex::line(x, y)).collect(),
            closed,
        )],
        transform: Transform::IDENTITY,
        construction: false,
        group: None,
    }
}

/// A blank project with `shapes`, snapping off, `selected` selected, and
/// the Fillet or Chamfer tool armed.
fn armed(shapes: Vec<NewShape>, selected: &[&str]) -> App {
    let mut app = Harness::from_project(App::new_project().unwrap()).app;
    app.prefs_mut().snap.enabled = false;
    app.run(Command::AddShapes(shapes)).unwrap();
    app.select(Selection::Instances(
        selected.iter().map(|id| InstanceId::new(*id)).collect(),
    ));
    app.arm(Tool::Adjust(Adjust::FilletCorners));
    app
}

fn click_with(app: &mut App, at: Point, shift: bool) -> dc_app::tool::Reply {
    let pointer = Pointer {
        shift,
        ..Pointer::at(at)
    };
    app.tool_event(Event::Move(pointer));
    let reply = app.tool_event(Event::Press(pointer));
    app.tool_event(Event::Release(pointer));
    reply
}

fn click(app: &mut App, at: Point) {
    click_with(app, at, false);
}

fn shift_click(app: &mut App, at: Point) {
    click_with(app, at, true);
}

fn type_size(app: &mut App, field: SizeField, text: &str) {
    app.tool_event(Event::Field {
        field,
        text: text.to_owned(),
    });
}

fn instance<'a>(app: &'a App, name: &str) -> &'a FeatureInstance {
    app.project()
        .instances
        .iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no shape {name}"))
}

fn definition<'a>(app: &'a App, name: &str) -> &'a FeatureDefinition {
    &app.project().definitions[&instance(app, name).definition]
}

/// `name`'s first outline as placed, its vertices rounded to a micron.
fn placed(app: &App, name: &str) -> Vec<(f64, f64)> {
    let instance = instance(app, name);
    definition(app, name).profiles[0]
        .vertices()
        .iter()
        .map(|v| {
            let p = instance.transform.apply(v.point());
            ((p.x * 1e3).round() / 1e3, (p.y * 1e3).round() / 1e3)
        })
        .collect()
}

fn arcs(app: &App, name: &str) -> Vec<dc_geometry::Arc> {
    definition(app, name)
        .profiles
        .iter()
        .flat_map(|p| p.segments().filter_map(|s| s.arc()).collect::<Vec<_>>())
        .collect()
}

fn has(points: &[(f64, f64)], p: (f64, f64)) -> bool {
    points.contains(&p)
}

/// One corner of a rectangle that keeps its sizes, filleted: the click
/// picks it, Done rounds it alone with an arc of the radius typed, the
/// rectangle becomes a plain path in the same undo step (no refusal),
/// its other corners stay, and one Undo brings the rectangle back.
#[test]
fn a_corner_of_a_rectangle_is_filleted() {
    let mut app = armed(vec![sized_rectangle("Plate")], &[]);
    let bar = app.tool_bar().unwrap();
    assert_eq!(
        bar.prompt,
        "Click a corner to pick it; Shift-click to pick more"
    );
    assert!(!bar.can_finish, "nothing picked");
    assert_eq!(
        bar.choices
            .iter()
            .map(|c| c.label.as_str())
            .collect::<Vec<_>>(),
        ["Corner", "Corners"]
    );
    assert_eq!(bar.fields[0].field, SizeField::Radius);
    type_size(&mut app, SizeField::Radius, "3");

    // The pointer near a corner marks it; a click picks it.
    app.tool_event(Event::Move(Pointer::at(pt(10.2, 9.9))));
    assert_eq!(app.draft().nodes.len(), 1, "the corner under the pointer");
    assert!(!app.draft().nodes[0].selected);
    click(&mut app, pt(10.2, 9.9));
    assert_eq!(app.picked_corners().len(), 1);
    let bar = app.tool_bar().unwrap();
    assert_eq!(bar.prompt, "1 corner picked: set the size, then Done");
    assert!(bar.can_finish);
    assert_eq!(app.draft().outlines.len(), 1, "the preview");

    let reply = app.tool_event(Event::Key(Key::Enter));
    assert_eq!(reply.ran.as_deref(), Some("Fillet corner of “Plate”"));
    assert_eq!(reply.refused, None);
    assert_eq!(app.tool(), Tool::Select);
    assert_eq!(
        app.selection().instances(),
        [instance(&app, "Plate").id.clone()]
    );
    assert_eq!(definition(&app, "Plate").shape, None, "a plain path now");
    let points = placed(&app, "Plate");
    assert_eq!(points.len(), 5);
    for corner in [(50.0, 10.0), (50.0, 40.0), (10.0, 40.0)] {
        assert!(has(&points, corner), "{corner:?} stays: {points:?}");
    }
    assert!(!has(&points, (10.0, 10.0)));
    assert!(has(&points, (13.0, 10.0)) && has(&points, (10.0, 13.0)));
    let arcs = arcs(&app, "Plate");
    assert_eq!(arcs.len(), 1);
    assert!((arcs[0].radius_mm - 3.0).abs() < 1e-9);

    // One step: Undo is the rectangle again.
    assert_eq!(app.undo().as_deref(), Some("Fillet corner of “Plate”"));
    assert!(matches!(
        definition(&app, "Plate").shape,
        Some(Shape::Rectangle { .. })
    ));
}

/// The same corner chamfered: Chamfer takes a Distance, cut back that
/// far along both sides, and no arc.
#[test]
fn a_corner_of_a_rectangle_is_chamfered() {
    let mut app = armed(vec![sized_rectangle("Plate")], &[]);
    app.tool_event(Event::Option(ToolOption::CornerCut(CornerCut::Chamfer)));
    let bar = app.tool_bar().unwrap();
    assert_eq!(bar.fields[0].field, SizeField::Distance);
    assert_eq!(bar.choices[0].selected, 1, "Chamfer chosen");
    type_size(&mut app, SizeField::Distance, "4");
    click(&mut app, pt(50.0, 40.0));
    let reply = app.tool_event(Event::Done);
    assert_eq!(reply.ran.as_deref(), Some("Chamfer corner of “Plate”"));
    let points = placed(&app, "Plate");
    assert_eq!(points.len(), 5);
    assert!(has(&points, (50.0, 36.0)) && has(&points, (46.0, 40.0)));
    assert!(!has(&points, (50.0, 40.0)));
    assert!(has(&points, (10.0, 10.0)) && has(&points, (50.0, 10.0)));
    assert!(arcs(&app, "Plate").is_empty());
    assert_eq!(definition(&app, "Plate").shape, None);
    // The tool remembers the chamfer and its distance.
    app.arm(Tool::Adjust(Adjust::FilletCorners));
    let bar = app.tool_bar().unwrap();
    assert_eq!(
        (bar.fields[0].field, bar.fields[0].text.as_str()),
        (SizeField::Distance, "4")
    );
}

/// Shift-click adds corners, on the same shape or another; a click on a
/// picked one unpicks it; a plain click picks one alone; a click on
/// nothing drops the picks. Done cuts the corners of both shapes in one
/// undo step.
#[test]
fn corners_of_two_shapes_in_one_step() {
    let mut app = armed(
        vec![
            sized_rectangle("Plate"),
            outline("Tri", &[(70.0, 10.0), (110.0, 10.0), (90.0, 40.0)], true),
        ],
        &[],
    );
    type_size(&mut app, SizeField::Radius, "2");
    click(&mut app, pt(10.0, 10.0));
    shift_click(&mut app, pt(50.0, 10.0));
    shift_click(&mut app, pt(70.0, 10.0));
    shift_click(&mut app, pt(110.0, 10.0));
    assert_eq!(app.picked_corners().len(), 4);
    // A shift-click on a picked corner unpicks it.
    shift_click(&mut app, pt(110.0, 10.0));
    assert_eq!(app.picked_corners().len(), 3);
    // So does a plain one.
    click(&mut app, pt(50.0, 10.0));
    assert_eq!(app.picked_corners().len(), 2);
    assert_eq!(
        app.draft().nodes.iter().filter(|n| n.selected).count(),
        2,
        "a mark on each picked corner"
    );
    // A plain click picks one alone; a click on nothing drops them.
    click(&mut app, pt(90.0, 40.0));
    assert_eq!(app.picked_corners().len(), 1);
    click(&mut app, pt(150.0, 150.0));
    assert!(app.picked_corners().is_empty());

    click(&mut app, pt(10.0, 10.0));
    shift_click(&mut app, pt(50.0, 40.0));
    shift_click(&mut app, pt(70.0, 10.0));
    assert_eq!(app.draft().outlines.len(), 2, "both shapes previewed");
    let reply = app.tool_event(Event::Done);
    assert_eq!(reply.ran.as_deref(), Some("Fillet corners of 2 shapes"));
    assert_eq!(arcs(&app, "Plate").len(), 2);
    assert_eq!(arcs(&app, "Tri").len(), 1);
    assert_eq!(placed(&app, "Tri").len(), 4);
    assert_eq!(app.selection().instances().len(), 2, "both cut, selected");
    // One step.
    app.undo();
    assert!(arcs(&app, "Plate").is_empty() && arcs(&app, "Tri").is_empty());
}

/// Armed with shapes selected, the tool starts on every corner of them,
/// as Fillet Corners… did; a click on a corner turns it to the picks,
/// and the bar's Corners choice turns it back.
#[test]
fn every_corner_of_the_selected_shapes() {
    let mut app = armed(
        vec![
            sized_rectangle("Plate"),
            outline(
                "Square",
                &[(70.0, 10.0), (90.0, 10.0), (90.0, 30.0), (70.0, 30.0)],
                true,
            ),
            outline("Other", &[(70.0, 50.0), (90.0, 50.0), (90.0, 70.0)], true),
        ],
        &["i1", "i2"],
    );
    let bar = app.tool_bar().unwrap();
    assert_eq!(
        bar.prompt,
        "Every corner of the selected shapes: set the size, then Done"
    );
    assert_eq!(bar.choices[1].selected, 1, "All of selected");
    assert_eq!(app.draft().nodes.len(), 8, "every corner marked");
    assert!(bar.can_finish);
    // A click picks a corner: the picks again.
    click(&mut app, pt(90.0, 70.0));
    assert_eq!(app.picked_corners().len(), 1);
    assert_eq!(app.tool_bar().unwrap().choices[1].selected, 0);
    app.tool_event(Event::Option(ToolOption::CornerScope(CornerScope::All)));
    type_size(&mut app, SizeField::Radius, "1");
    let reply = app.tool_event(Event::Done);
    assert_eq!(reply.ran.as_deref(), Some("Fillet corners of 2 shapes"));
    assert_eq!(arcs(&app, "Plate").len(), 4);
    assert_eq!(arcs(&app, "Square").len(), 4);
    assert!(arcs(&app, "Other").is_empty(), "not selected");
}

/// A notch: the corners at its foot have 4 mm sides.
fn notched() -> NewShape {
    outline(
        "Notched",
        &[
            (10.0, 10.0),
            (50.0, 10.0),
            (50.0, 40.0),
            (32.0, 40.0),
            (32.0, 36.0),
            (28.0, 36.0),
            (28.0, 40.0),
            (10.0, 40.0),
        ],
        true,
    )
}

/// After the maintainer's testing (2026-11-30): a corner the size does
/// not fit cannot be picked; the pointer over it marks it muted and the
/// prompt, which the status bar shows, says why in words. A picked
/// corner that a larger size no longer fits stays picked, muted, and the
/// bar says how many and why where Done would be; Done waits, and the
/// field has no mark, the size being a size.
#[test]
fn a_corner_the_size_does_not_fit_cannot_be_picked() {
    let mut app = armed(vec![notched()], &[]);
    type_size(&mut app, SizeField::Radius, "5");
    app.tool_event(Event::Move(Pointer::at(pt(32.0, 36.0))));
    let why = "A 5 mm fillet is too large for this corner: its sides are 4 mm and 4 mm long, \
               and it takes less than 4 mm";
    assert_eq!(app.tool_bar().unwrap().prompt, why);
    assert!(app.draft().nodes[0].blocked, "marked muted");
    click(&mut app, pt(32.0, 36.0));
    assert!(app.picked_corners().is_empty(), "not picked");
    // At 3 it fits, and is picked with another.
    type_size(&mut app, SizeField::Radius, "3");
    click(&mut app, pt(10.0, 10.0));
    shift_click(&mut app, pt(32.0, 36.0));
    assert_eq!(app.picked_corners().len(), 2);
    assert!(app.tool_bar().unwrap().can_finish);
    // At 5 again, the notch's corner no longer fits: still picked, said.
    type_size(&mut app, SizeField::Radius, "5");
    assert_eq!(app.picked_corners().len(), 2);
    let bar = app.tool_bar().unwrap();
    assert!(!bar.can_finish);
    assert_eq!(bar.fields[0].problem, None, "5 is a size");
    assert_eq!(
        bar.note.as_deref(),
        Some(format!("1 picked corner does not fit: {why}").as_str())
    );
    let blocked: Vec<bool> = app.draft().nodes.iter().map(|n| n.blocked).collect();
    assert_eq!(blocked, [false, true]);
    let reply = app.tool_event(Event::Done);
    assert!(reply.ran.is_none());
    assert_eq!(
        reply.refused.as_deref(),
        Some(format!("1 picked corner does not fit: {why}").as_str())
    );
    // A size that is no size is the field's to say.
    type_size(&mut app, SizeField::Radius, "-2");
    assert!(app.tool_bar().unwrap().fields[0].problem.is_some());
}

/// With All of selected, the corners the size does not fit are skipped:
/// the bar says how many and why before Done, and Done cuts the others
/// and says the same in the status bar.
#[test]
fn all_of_selected_skips_the_corners_that_do_not_fit() {
    let mut app = armed(vec![notched()], &["i1"]);
    type_size(&mut app, SizeField::Radius, "5");
    let bar = app.tool_bar().unwrap();
    assert!(bar.can_finish);
    let note = bar.note.unwrap();
    assert!(
        note.starts_with("4 corners skipped: A 5 mm fillet is too large for this corner"),
        "{note}"
    );
    assert_eq!(
        app.draft().nodes.iter().filter(|n| n.blocked).count(),
        4,
        "the four notch corners muted"
    );
    let reply = app.tool_event(Event::Done);
    assert_eq!(reply.ran.as_deref(), Some("Fillet 4 corners of “Notched”"));
    assert!(
        reply
            .refused
            .as_deref()
            .is_some_and(|said| said.starts_with("4 corners not cut: A 5 mm fillet")),
        "{reply:?}"
    );
    assert_eq!(arcs(&app, "Notched").len(), 4);
}

/// A corner of an open path is cut like a closed one's; its ends are no
/// corners, and a click on one picks nothing.
#[test]
fn an_open_path_corner_is_cut() {
    let mut app = armed(
        vec![outline(
            "Ell",
            &[(10.0, 10.0), (40.0, 10.0), (40.0, 40.0)],
            false,
        )],
        &[],
    );
    click(&mut app, pt(10.0, 10.0));
    assert!(app.picked_corners().is_empty(), "an open end is no corner");
    click(&mut app, pt(40.0, 10.0));
    app.tool_event(Event::Option(ToolOption::CornerCut(CornerCut::Chamfer)));
    type_size(&mut app, SizeField::Distance, "5");
    let reply = app.tool_event(Event::Done);
    assert_eq!(reply.ran.as_deref(), Some("Chamfer corner of “Ell”"));
    assert_eq!(
        placed(&app, "Ell"),
        [(10.0, 10.0), (35.0, 10.0), (40.0, 15.0), (40.0, 40.0)]
    );
    assert!(!definition(&app, "Ell").profiles[0].is_closed());
}

/// Two circles of radius 10, centres 12 apart, welded: an outline of two
/// arcs meeting at (36, 38) and (36, 22).
fn welded_circles() -> App {
    let circle = |name: &str, x: f64| {
        let shape = Shape::Circle { diameter_mm: 20.0 };
        NewShape {
            name: name.to_owned(),
            profiles: shape.outline(0.01).unwrap().unwrap(),
            shape: Some(shape),
            transform: Transform::translate(x, 30.0),
            construction: false,
            group: None,
        }
    };
    let mut app = armed(vec![circle("A", 30.0), circle("B", 42.0)], &[]);
    app.arm(Tool::Select);
    let ids = [InstanceId::new("i1"), InstanceId::new("i2")];
    let weld =
        dc_app::edit::boolean(app.project(), app.strings(), &ids, Boolean::Weld, false).unwrap();
    app.run(weld).unwrap();
    app.select(Selection::Instances(Vec::new()));
    app.arm(Tool::Adjust(Adjust::FilletCorners));
    app
}

/// The outline of `name` is one valid contour of arcs and lines.
fn assert_valid(app: &App, name: &str) {
    let profiles = &definition(app, name).profiles;
    assert_eq!(profiles.len(), 1);
    assert!(dc_geometry::Contour::new(profiles[0].clone()).is_ok());
}

/// After the maintainer's testing (2026-11-30): the two corners where
/// two welded circles cross, each between two arcs, are filleted, then
/// chamfered, each in one undo step; the circles stay arcs of their own
/// radius and the outline stays a contour.
#[test]
fn a_two_circle_welds_corners_are_filleted_and_chamfered() {
    let mut app = welded_circles();
    // The weld keeps the circles' own nodes where they are left: count
    // from what it made.
    let arcs_before = arcs(&app, "A weld").len();
    let nodes_before = definition(&app, "A weld").profiles[0].vertices().len();
    assert!(
        arcs(&app, "A weld")
            .iter()
            .all(|arc| (arc.radius_mm - 10.0).abs() < 1e-6)
    );
    type_size(&mut app, SizeField::Radius, "2");
    click(&mut app, pt(36.0, 38.0));
    shift_click(&mut app, pt(36.0, 22.0));
    assert_eq!(app.picked_corners().len(), 2);
    assert!(app.draft().nodes.iter().all(|n| !n.blocked));
    let reply = app.tool_event(Event::Done);
    assert_eq!(reply.ran.as_deref(), Some("Fillet 2 corners of “A weld”"));
    assert_eq!(reply.refused, None);
    let arcs_now = arcs(&app, "A weld");
    assert_eq!(
        arcs_now.len(),
        arcs_before + 2,
        "the circles' arcs and two fillets"
    );
    let near = |arc: &dc_geometry::Arc, r: f64| (arc.radius_mm - r).abs() < 1e-6;
    assert_eq!(
        arcs_now.iter().filter(|arc| near(arc, 10.0)).count(),
        arcs_before
    );
    assert_eq!(arcs_now.iter().filter(|arc| near(arc, 2.0)).count(), 2);
    assert_valid(&app, "A weld");
    // One step.
    app.undo();
    assert_eq!(arcs(&app, "A weld").len(), arcs_before);

    app.arm(Tool::Adjust(Adjust::FilletCorners));
    app.tool_event(Event::Option(ToolOption::CornerCut(CornerCut::Chamfer)));
    type_size(&mut app, SizeField::Distance, "2");
    click(&mut app, pt(36.0, 38.0));
    shift_click(&mut app, pt(36.0, 22.0));
    let reply = app.tool_event(Event::Done);
    assert_eq!(reply.ran.as_deref(), Some("Chamfer 2 corners of “A weld”"));
    let arcs_now = arcs(&app, "A weld");
    assert_eq!(
        arcs_now.len(),
        arcs_before,
        "the circles' arcs; the chamfers straight"
    );
    assert!(
        arcs_now
            .iter()
            .all(|arc| (arc.radius_mm - 10.0).abs() < 1e-6)
    );
    assert_eq!(
        definition(&app, "A weld").profiles[0].vertices().len(),
        nodes_before + 2
    );
    assert_valid(&app, "A weld");
}

/// Two ellipses 30 × 16, centres 20 apart on y = 30, welded (after the
/// maintainer's report of 2026-11-30: "ovals that are merged become a
/// bunch of small segments"): they cross at (40, 30 ± 8·√(5/9)).
fn welded_ellipses() -> App {
    let ellipse = |name: &str, x: f64| {
        let shape = Shape::Ellipse {
            width_mm: 30.0,
            height_mm: 16.0,
        };
        NewShape {
            name: name.to_owned(),
            profiles: shape.outline(0.01).unwrap().unwrap(),
            shape: Some(shape),
            transform: Transform::translate(x, 30.0),
            construction: false,
            group: None,
        }
    };
    let mut app = armed(vec![ellipse("A", 30.0), ellipse("B", 50.0)], &[]);
    app.arm(Tool::Select);
    let ids = [InstanceId::new("i1"), InstanceId::new("i2")];
    let weld =
        dc_app::edit::boolean(app.project(), app.strings(), &ids, Boolean::Weld, false).unwrap();
    app.run(weld).unwrap();
    app.select(Selection::Instances(Vec::new()));
    app.arm(Tool::Adjust(Adjust::FilletCorners));
    app
}

/// Where the two welded ellipses cross, above and below.
fn ellipse_crossings() -> [Point; 2] {
    let h = 8.0 * (5.0f64 / 9.0).sqrt();
    [pt(40.0, 30.0 + h), pt(40.0, 30.0 - h)]
}

/// After the maintainer's report (2026-11-30): two welded ellipses come
/// back as arcs, not a run of short segments, so the weld has two
/// corners, where the ellipses cross, and no others to pick.
#[test]
fn a_two_ellipse_weld_is_arcs_with_two_corners() {
    let app = welded_ellipses();
    let profile = &definition(&app, "A weld").profiles[0];
    assert!(
        profile.segments().all(|s| s.arc().is_some()),
        "every side an arc: {:?}",
        profile.vertices()
    );
    assert!(
        profile.vertices().len() < 60,
        "{} sides",
        profile.vertices().len()
    );
    let id = instance(&app, "A weld").id.clone();
    let corners = dc_app::edit::corners_of(app.project(), &id).unwrap();
    assert_eq!(corners.len(), 2, "{corners:?}");
    let placed = placed(&app, "A weld");
    for crossing in ellipse_crossings() {
        let near = |p: &(f64, f64)| pt(p.0, p.1).distance_to(crossing) < 0.05;
        assert!(placed.iter().any(near), "{crossing:?} is a node");
    }
}

/// The two corners of two welded ellipses take a 5 mm fillet, which
/// runs past the arcs that meet at the crossing onto those beyond:
/// picked, Done rounds both in one undo step, the outline stays a
/// contour, and no corner is left.
#[test]
fn a_two_ellipse_welds_corners_are_filleted() {
    let mut app = welded_ellipses();
    type_size(&mut app, SizeField::Radius, "5");
    let [top, bottom] = ellipse_crossings();
    app.tool_event(Event::Move(Pointer::at(top)));
    assert_eq!(app.draft().nodes.len(), 1, "the crossing is marked");
    assert!(
        !app.draft().nodes[0].blocked,
        "{}",
        app.tool_bar().unwrap().prompt
    );
    click(&mut app, top);
    shift_click(&mut app, bottom);
    assert_eq!(app.picked_corners().len(), 2);
    let reply = app.tool_event(Event::Done);
    assert_eq!(reply.ran.as_deref(), Some("Fillet 2 corners of “A weld”"));
    assert_eq!(reply.refused, None);
    let fillets = arcs(&app, "A weld")
        .into_iter()
        .filter(|arc| (arc.radius_mm - 5.0).abs() < 1e-6)
        .count();
    assert_eq!(fillets, 2);
    assert_valid(&app, "A weld");
    let id = instance(&app, "A weld").id.clone();
    assert!(
        dc_app::edit::corners_of(app.project(), &id)
            .unwrap()
            .is_empty(),
        "the fillets are tangent: no corner left"
    );
    app.undo();
    assert_eq!(
        dc_app::edit::corners_of(app.project(), &id).unwrap().len(),
        2
    );

    // Chamfered 3 mm along each side, the same.
    app.arm(Tool::Adjust(Adjust::FilletCorners));
    app.tool_event(Event::Option(ToolOption::CornerCut(CornerCut::Chamfer)));
    type_size(&mut app, SizeField::Distance, "3");
    click(&mut app, top);
    shift_click(&mut app, bottom);
    let reply = app.tool_event(Event::Done);
    assert_eq!(reply.ran.as_deref(), Some("Chamfer 2 corners of “A weld”"));
    let profile = &definition(&app, "A weld").profiles[0];
    assert_eq!(profile.segments().filter(|s| s.is_line()).count(), 2);
    assert_valid(&app, "A weld");
}

/// Two circles of radius 10, centres (30, 30) and (42, 30), welded, each
/// circle's arc in sixteen pieces that meet tangent, the top crossing,
/// (36, 38), the last node and the bottom one, (36, 22), the sixteenth.
fn lobes() -> NewShape {
    let (a, b) = (pt(30.0, 30.0), pt(42.0, 30.0));
    let (top, bottom) = (pt(36.0, 38.0), pt(36.0, 22.0));
    let angle = |c: Point, p: Point| (p.y - c.y).atan2(p.x - c.x);
    let pieces = |c: Point, from: Point, to: Point| -> Vec<Vertex> {
        let sweep = (angle(c, to) - angle(c, from)).rem_euclid(std::f64::consts::TAU);
        let step = sweep / 16.0;
        (0..16)
            .map(|k| {
                let at = angle(c, from) + step * f64::from(k);
                Vertex::new(
                    c.x + 10.0 * at.cos(),
                    c.y + 10.0 * at.sin(),
                    (step / 4.0).tan(),
                )
            })
            .collect()
    };
    let mut left = pieces(a, top, bottom);
    let top_vertex = left.remove(0);
    let mut vertices = left;
    vertices.extend(pieces(b, bottom, top));
    vertices.push(top_vertex);
    NewShape {
        name: "Lobes".to_owned(),
        shape: None,
        profiles: vec![Polyline::new(vertices, true)],
        transform: Transform::IDENTITY,
        construction: false,
        group: None,
    }
}

/// Both corners of an outline whose sides run on past smooth nodes are
/// cut in one step, though the top one's side runs on across the
/// outline's start and drops a node before the other: a 10 mm fillet
/// touches each circle 3.38 mm round, past a piece's 2.77 mm.
#[test]
fn corners_are_cut_when_a_side_runs_across_the_start() {
    let mut app = armed(vec![lobes()], &[]);
    type_size(&mut app, SizeField::Radius, "10");
    click(&mut app, pt(36.0, 38.0));
    shift_click(&mut app, pt(36.0, 22.0));
    assert_eq!(app.picked_corners().len(), 2);
    let reply = app.tool_event(Event::Done);
    assert_eq!(reply.ran.as_deref(), Some("Fillet 2 corners of “Lobes”"));
    assert_eq!(reply.refused, None);
    let fillets: Vec<_> = arcs(&app, "Lobes")
        .into_iter()
        .filter(|arc| arc.centre.distance_to(pt(36.0, 30.0)) > 15.0)
        .collect();
    assert_eq!(fillets.len(), 2, "{fillets:?}");
    for fillet in fillets {
        assert!((fillet.radius_mm - 10.0).abs() < 1e-9);
        assert!((fillet.centre.distance_to(pt(30.0, 30.0)) - 20.0).abs() < 1e-9);
        assert!((fillet.centre.distance_to(pt(42.0, 30.0)) - 20.0).abs() < 1e-9);
    }
    assert_valid(&app, "Lobes");
}

/// An ellipse is smooth all round: it offers no corner to pick.
#[test]
fn an_ellipse_has_no_corners() {
    let shape = Shape::Ellipse {
        width_mm: 30.0,
        height_mm: 16.0,
    };
    let oval = NewShape {
        name: "Oval".to_owned(),
        profiles: shape.outline(0.01).unwrap().unwrap(),
        shape: Some(shape),
        transform: Transform::translate(30.0, 30.0),
        construction: false,
        group: None,
    };
    let mut app = armed(vec![oval], &["i1"]);
    assert!(
        dc_app::edit::corners_of(app.project(), &InstanceId::new("i1"))
            .unwrap()
            .is_empty()
    );
    app.tool_event(Event::Move(Pointer::at(pt(45.0, 30.0))));
    assert!(app.draft().nodes.is_empty(), "{:?}", app.draft().nodes);
}

/// A corner beside a curve cannot be picked: the pointer over it marks
/// it muted, the prompt says why, and a click picks nothing.
#[test]
fn a_curve_corner_is_not_pickable() {
    let path = Path::new(
        vec![
            PathNode::line(10.0, 10.0),
            PathNode {
                x: 40.0,
                y: 10.0,
                span: Span::Cubic {
                    handle_out: Point::new(45.0, 20.0),
                    handle_in: Point::new(45.0, 30.0),
                },
                smooth: false,
            },
            PathNode::line(40.0, 40.0),
        ],
        true,
    );
    let curved = NewShape {
        name: "Curved".to_owned(),
        profiles: vec![path.to_polyline(0.01)],
        shape: Some(Shape::Path { paths: vec![path] }),
        transform: Transform::IDENTITY,
        construction: false,
        group: None,
    };
    let mut app = armed(vec![curved], &[]);
    app.tool_event(Event::Move(Pointer::at(pt(40.0, 10.0))));
    assert_eq!(
        app.tool_bar().unwrap().prompt,
        "This corner is on a curve: corners on curves cannot be filleted or chamfered yet"
    );
    assert!(app.draft().nodes.iter().all(|n| n.blocked && !n.selected));
    click(&mut app, pt(40.0, 10.0));
    assert!(app.picked_corners().is_empty());
    // Its corner between two lines is picked as any.
    click(&mut app, pt(10.0, 10.0));
    assert_eq!(app.picked_corners().len(), 1);
}

/// A linked copy follows a corner cut through either copy, the edit
/// being its definition's, and the same corner picked on both copies is
/// one corner. A locked shape's corners are not offered.
#[test]
fn linked_copies_follow_and_locked_shapes_are_left() {
    let mut app = armed(
        vec![outline(
            "Square",
            &[(10.0, 10.0), (30.0, 10.0), (30.0, 30.0), (10.0, 30.0)],
            true,
        )],
        &["i1"],
    );
    app.arm(Tool::Select);
    // The copy is 10 mm up and to the right: its first corner at (20, 20).
    app.run(Command::DuplicateInstances {
        ids: vec![InstanceId::new("i1")],
        link: dc_app::CopyLink::Linked,
    })
    .unwrap();
    let copy = app.project().instances[1].clone();
    assert_eq!(copy.definition, app.project().instances[0].definition);
    app.select(Selection::Instances(Vec::new()));
    app.arm(Tool::Adjust(Adjust::FilletCorners));
    type_size(&mut app, SizeField::Radius, "2");
    click(&mut app, pt(10.0, 10.0));
    shift_click(&mut app, pt(20.0, 20.0));
    assert_eq!(app.picked_corners().len(), 2);
    let reply = app.tool_event(Event::Done);
    assert_eq!(reply.ran.as_deref(), Some("Fillet corner of “Square”"));
    let definition = &app.project().definitions[&copy.definition];
    assert_eq!(
        definition.profiles[0]
            .segments()
            .filter_map(|s| s.arc())
            .count(),
        1
    );

    // Locked: no corner of it is offered.
    let mut app = armed(vec![sized_rectangle("Plate")], &[]);
    app.arm(Tool::Select);
    app.run(Command::SetInstanceFlags {
        ids: vec![InstanceId::new("i1")],
        visible: None,
        locked: Some(true),
    })
    .unwrap();
    app.arm(Tool::Adjust(Adjust::FilletCorners));
    click(&mut app, pt(10.0, 10.0));
    assert!(app.picked_corners().is_empty());
}

/// Escape drops the picks, then puts the tool down; nothing changes.
#[test]
fn escape_drops_the_picks_then_leaves() {
    let mut app = armed(vec![sized_rectangle("Plate")], &[]);
    let before = app.project().clone();
    click(&mut app, pt(10.0, 10.0));
    app.tool_event(Event::Key(Key::Escape));
    assert!(app.picked_corners().is_empty());
    assert_eq!(app.tool(), Tool::Adjust(Adjust::FilletCorners));
    app.tool_event(Event::Key(Key::Escape));
    assert_eq!(app.tool(), Tool::Select);
    assert_eq!(app.project(), &before);
}
