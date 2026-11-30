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
use dc_app::edit::CornerCut;
use dc_app::test_support::Harness;
use dc_app::tool::{Adjust, CornerScope, Event, Key, SizeField, ToolOption};
use dc_app::{App, Command, Pointer, Selection, Tool};
use dc_geometry::{Point, Polyline, Transform, Vertex};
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

/// A corner whose sides are too short for the size is left as it is and
/// counted in the status bar, the others cut; when none can take it,
/// Done is off and the bar says why.
#[test]
fn a_corner_that_does_not_fit_is_counted() {
    // A notch: the corners at its foot have 4 mm sides.
    let notched = outline(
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
    );
    let mut app = armed(vec![notched], &[]);
    type_size(&mut app, SizeField::Radius, "5");
    click(&mut app, pt(10.0, 10.0));
    shift_click(&mut app, pt(32.0, 36.0));
    let bar = app.tool_bar().unwrap();
    assert_eq!(
        bar.note.as_deref(),
        Some("1 corner not cut: the sides are too short: this corner takes less than 4")
    );
    let reply = app.tool_event(Event::Done);
    assert_eq!(reply.ran.as_deref(), Some("Fillet corner of “Notched”"));
    assert_eq!(
        reply.refused.as_deref(),
        Some("1 corner not cut: the sides are too short: this corner takes less than 4")
    );
    assert_eq!(arcs(&app, "Notched").len(), 1);

    // Only the short corner: nothing can be cut.
    app.arm(Tool::Adjust(Adjust::FilletCorners));
    click(&mut app, pt(28.0, 36.0));
    let bar = app.tool_bar().unwrap();
    assert!(!bar.can_finish);
    assert_eq!(
        bar.fields[0].problem.as_deref(),
        Some("the sides are too short: this corner takes less than 4")
    );
    let reply = app.tool_event(Event::Done);
    assert!(reply.ran.is_none() && reply.refused.is_some());
}

/// A corner of an open path is cut like a closed one's; its ends are no
/// corners, and a click on one picks nothing. A line meeting an arc at
/// an angle is a corner, and is left with the reason.
#[test]
fn an_open_path_corner_and_an_arc_corner() {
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

    // A D: a line, then a half circle back to its start.
    let d = NewShape {
        profiles: vec![Polyline::new(
            vec![Vertex::line(10.0, 10.0), Vertex::new(10.0, 50.0, 1.0)],
            true,
        )],
        ..outline("D", &[], true)
    };
    let mut app = armed(vec![d], &[]);
    click(&mut app, pt(10.0, 10.0));
    assert_eq!(
        app.picked_corners().len(),
        1,
        "the line meets the arc square on"
    );
    let reply = app.tool_event(Event::Done);
    assert_eq!(
        reply.refused.as_deref(),
        Some("a corner next to an arc or a curve cannot be rounded or chamfered")
    );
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
    app.run(Command::DuplicateInstances(vec![InstanceId::new("i1")]))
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
