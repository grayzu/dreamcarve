// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! **Arrange ▸ Mirror…** (functional spec, phase 5, capability 98c and
//! acceptance 123a; added 2026-11-29, after the maintainer's request):
//! the selection mirrored about a line, as new linked copies or in
//! place, one undo step; and the Mirror tool that takes the line as two
//! clicks, a point and a typed angle, or a quick line through the
//! selection's origin.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_app::arrange::Disabled;
use dc_app::command::NewShape;
use dc_app::mirror::{self, Line, Quick};
use dc_app::origin::Origin;
use dc_app::test_support::Harness;
use dc_app::tool::{Adjust, Event, Key, NodeAction, SizeField, ToolOption};
use dc_app::{App, Command, Pointer, Selection, Strings, Tool};
use dc_geometry::{Point, Polyline, Rect, Transform, Vertex};
use dc_project::{Corner, InstanceId, Shape};

/// Placed points agree to this, mm.
const TOL: f64 = 1e-6;

fn id(s: &str) -> InstanceId {
    InstanceId::new(s)
}

/// A 20 × 20 square that keeps its sizes, from (10, 10) to (30, 30).
fn square() -> NewShape {
    let shape = Shape::Rectangle {
        width_mm: 20.0,
        height_mm: 20.0,
        corner: Corner::Square,
    };
    NewShape {
        name: "square".to_owned(),
        profiles: shape.outline(0.01).unwrap().unwrap(),
        shape: Some(shape),
        transform: Transform::translate(20.0, 20.0),
        construction: false,
        group: None,
    }
}

/// A D: a line from (40, 10) to (60, 10), and a half circle back.
fn d_shape() -> NewShape {
    NewShape {
        name: "d".to_owned(),
        shape: None,
        profiles: vec![Polyline::new(
            vec![Vertex::line(0.0, 0.0), Vertex::new(20.0, 0.0, 1.0)],
            true,
        )],
        transform: Transform::translate(40.0, 10.0),
        construction: false,
        group: None,
    }
}

/// An app with `shapes` drawn, the first selected.
fn app_with(shapes: Vec<NewShape>) -> App {
    let mut app = Harness::from_project(App::new_project().unwrap()).app;
    app.run(Command::AddShapes(shapes)).unwrap();
    app.select(Selection::Instances(vec![id("i1")]));
    app
}

/// Shape `instance`'s outlines as it is placed.
fn placed(app: &App, instance: &str) -> Vec<Polyline> {
    let project = app.project();
    let found = project
        .instances
        .iter()
        .find(|i| i.id.as_str() == instance)
        .unwrap();
    project.definitions[&found.definition]
        .profiles
        .iter()
        .map(|p| found.transform.apply_polyline(p).unwrap())
        .collect()
}

fn bounds_of(app: &App, instance: &str) -> Rect {
    placed(app, instance)[0].bounds().unwrap()
}

/// `mirrored` is `original` reflected about `line`: each vertex at its
/// reflection, each bulge negated.
fn assert_reflected(original: &[Polyline], mirrored: &[Polyline], line: Line) {
    assert_eq!(original.len(), mirrored.len());
    for (from, to) in original.iter().zip(mirrored) {
        assert_eq!(from.vertices().len(), to.vertices().len());
        for (v, w) in from.vertices().iter().zip(to.vertices()) {
            let want = line.reflect(v.point());
            assert!(
                (want.x - w.x).abs() < TOL && (want.y - w.y).abs() < TOL,
                "{v:?} mirrors to {want:?}, got {w:?}"
            );
            assert!((v.bulge + w.bulge).abs() < 1e-9, "{v:?} → {w:?}");
        }
    }
}

fn pointer(x: f64, y: f64) -> Pointer {
    Pointer {
        at_mm: Point::new(x, y),
        shift: false,
        alt: false,
        command: false,
    }
}

/// A click on the Viewport at (`x`, `y`): a move, a press, a release.
fn click(app: &mut App, x: f64, y: f64) -> dc_app::tool::Reply {
    let at = pointer(x, y);
    app.tool_event(Event::Move(at));
    app.tool_event(Event::Press(at));
    app.tool_event(Event::Release(at))
}

/// The reflection of a point about the line through (0, 0) and (10,
/// 20), worked by hand: 2·(p·u)·u − p, u = (1, 2)/√5.
#[test]
fn a_line_reflects_points_across_it() {
    let line = Line::new(Point::new(0.0, 0.0), Point::new(10.0, 20.0)).unwrap();
    let p = Point::new(5.0, 0.0);
    // p·u = 5/√5; 2·(p·u)·u = (2, 4); minus p is (−3, 4).
    let r = line.reflect(p);
    assert!(
        (r.x + 3.0).abs() < 1e-12 && (r.y - 4.0).abs() < 1e-12,
        "{r:?}"
    );
    let t = line.reflection().apply(p);
    assert!((t.x - r.x).abs() < 1e-12 && (t.y - r.y).abs() < 1e-12);
    // A point on the line stays; twice is the identity.
    let on = line.reflection().apply(Point::new(10.0, 20.0));
    assert!((on.x - 10.0).abs() < 1e-12 && (on.y - 20.0).abs() < 1e-12);
    let back = line.reflection().apply(r);
    assert!((back.x - 5.0).abs() < 1e-12 && back.y.abs() < 1e-12);
    // A line through a point at 90° is exactly vertical.
    let upright = Line::through(Point::new(7.0, 3.0), 90.0).unwrap();
    assert_eq!(
        upright.reflection(),
        Transform::from([-1.0, 0.0, 0.0, 1.0, 14.0, 0.0])
    );
    assert_eq!(upright.reflect(Point::new(10.0, 9.0)), Point::new(4.0, 9.0));
    // Two points that are one make no line.
    assert!(Line::new(Point::new(1.0, 1.0), Point::new(1.0, 1.0)).is_none());
    assert!(Line::through(Point::new(f64::NAN, 0.0), 0.0).is_none());
}

/// Acceptance 123a: a rectangle and a path with an arc, mirrored about
/// a slanted line, have every placed vertex at its reflection, the
/// arc's bulge negated; the rectangle is still a rectangle.
#[test]
fn a_rectangle_and_an_arc_mirror_about_a_slanted_line() {
    let mut app = app_with(vec![square(), d_shape()]);
    let line = Line::new(Point::new(0.0, 0.0), Point::new(10.0, 20.0)).unwrap();
    let ids = [id("i1"), id("i2")];
    let before = [placed(&app, "i1"), placed(&app, "i2")];
    let arranged =
        mirror::mirror(app.project(), &ids, 0, line, true, dc_app::CopyLink::Linked).unwrap();
    assert!(arranged.locked.is_empty());
    assert_eq!(app.run(arranged.command).unwrap(), "Mirror 2 shapes");
    assert_eq!(app.project().instances.len(), 4);
    assert_reflected(&before[0], &placed(&app, "i3"), line);
    assert_reflected(&before[1], &placed(&app, "i4"), line);
    assert!(
        placed(&app, "i4")[0].vertices()[1].bulge < 0.0,
        "the arc turns the other way"
    );
    let copy = app
        .project()
        .instances
        .iter()
        .find(|i| i.id == id("i3"))
        .unwrap();
    assert!(
        matches!(
            app.project().definitions[&copy.definition].shape,
            Some(Shape::Rectangle { .. })
        ),
        "a rectangle still"
    );
}

/// Keep makes linked copies named as Duplicate names them, selected,
/// the original where it was; Move mirrors the shape itself. Each is
/// one undo step, *Mirror “square”*.
#[test]
fn keep_original_adds_linked_copies_and_move_mirrors_in_place() {
    let mut app = app_with(vec![square()]);
    let line = Line::through(Point::new(40.0, 0.0), 90.0).unwrap();
    let arranged = mirror::mirror(
        app.project(),
        &[id("i1")],
        0,
        line,
        true,
        dc_app::CopyLink::Linked,
    )
    .unwrap();
    assert_eq!(app.run(arranged.command).unwrap(), "Mirror “square”");
    let project = app.project();
    let names: Vec<&str> = project.instances.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["square", "square (2)"]);
    assert_eq!(project.definitions.len(), 1, "a linked copy");
    assert_eq!(app.selection().instances(), [id("i2")], "the copy");
    let original = bounds_of(&app, "i1");
    assert!((original.min.x - 10.0).abs() < TOL, "{original:?}");
    let copy = bounds_of(&app, "i2");
    assert!(
        (copy.min.x - 50.0).abs() < TOL && (copy.max.x - 70.0).abs() < TOL,
        "{copy:?}"
    );
    assert!(app.undo().is_some());
    assert_eq!(app.project().instances.len(), 1, "one undo step");

    let arranged = mirror::mirror(
        app.project(),
        &[id("i1")],
        0,
        line,
        false,
        dc_app::CopyLink::Linked,
    )
    .unwrap();
    assert_eq!(app.run(arranged.command).unwrap(), "Mirror “square”");
    assert_eq!(app.project().instances.len(), 1);
    let moved = bounds_of(&app, "i1");
    assert!((moved.min.x - 50.0).abs() < TOL, "{moved:?}");
    assert!(app.undo().is_some());
    assert!((bounds_of(&app, "i1").min.x - 10.0).abs() < TOL);
}

/// A linked copy mirrored stays linked: its placement takes the
/// mirror, and the outline it shares is untouched.
#[test]
fn a_mirrored_linked_copy_stays_linked() {
    let mut app = app_with(vec![square()]);
    app.run(Command::DuplicateInstances {
        ids: vec![id("i1")],
        link: dc_app::CopyLink::Linked,
    })
    .unwrap();
    let shared = app.project().definitions.clone();
    let line = Line::new(Point::new(0.0, 0.0), Point::new(10.0, 20.0)).unwrap();
    let before = placed(&app, "i2");
    let untouched = placed(&app, "i1");
    let arranged = mirror::mirror(
        app.project(),
        &[id("i2")],
        0,
        line,
        false,
        dc_app::CopyLink::Linked,
    )
    .unwrap();
    assert_eq!(app.run(arranged.command).unwrap(), "Mirror “square (2)”");
    assert_eq!(
        app.project().definitions,
        shared,
        "the outline is shared still"
    );
    assert_reflected(&before, &placed(&app, "i2"), line);
    assert_eq!(placed(&app, "i1"), untouched);

    let arranged = mirror::mirror(
        app.project(),
        &[id("i2")],
        0,
        line,
        true,
        dc_app::CopyLink::Linked,
    )
    .unwrap();
    app.run(arranged.command).unwrap();
    assert_eq!(app.project().definitions.len(), 1, "the copy is linked too");
    // Mirrored twice about one line: where the linked copy began.
    let back = placed(&app, "i3");
    for (v, w) in before[0].vertices().iter().zip(back[0].vertices()) {
        assert!((v.x - w.x).abs() < TOL && (v.y - w.y).abs() < TOL);
    }
}

/// A locked shape stays and is named, as by the flips; with every one
/// locked, or a picture among them, nothing mirrors and the reason is
/// the flips'.
#[test]
fn locked_shapes_stay_and_pictures_refuse() {
    let mut app = app_with(vec![square(), d_shape()]);
    app.run(Command::SetInstanceFlags {
        ids: vec![id("i2")],
        visible: None,
        locked: Some(true),
    })
    .unwrap();
    let line = Line::through(Point::new(0.0, 0.0), 0.0).unwrap();
    let ids = [id("i1"), id("i2")];
    let d = placed(&app, "i2");
    let arranged = mirror::mirror(
        app.project(),
        &ids,
        0,
        line,
        false,
        dc_app::CopyLink::Linked,
    )
    .unwrap();
    assert_eq!(arranged.locked, ["d"]);
    assert_eq!(app.run(arranged.command).unwrap(), "Mirror “square”");
    assert_eq!(placed(&app, "i2"), d, "the locked shape stayed");
    assert!((bounds_of(&app, "i1").max.y + 10.0).abs() < TOL);
    let strings = Strings::english();
    assert_eq!(
        mirror::locked_message(&strings, &arranged.locked).as_deref(),
        Some("“d” is locked, so it was not mirrored")
    );
    assert_eq!(mirror::locked_message(&strings, &[]), None);

    assert_eq!(
        mirror::mirror(
            app.project(),
            &[id("i2")],
            0,
            line,
            true,
            dc_app::CopyLink::Linked
        )
        .unwrap_err(),
        Disabled::AllLocked
    );
    assert_eq!(
        mirror::mirror(
            app.project(),
            &[id("i1")],
            1,
            line,
            true,
            dc_app::CopyLink::Linked
        )
        .unwrap_err(),
        Disabled::WithPictures
    );
    assert_eq!(
        mirror::mirror(app.project(), &[], 1, line, true, dc_app::CopyLink::Linked).unwrap_err(),
        Disabled::OnlyPictures
    );
    assert_eq!(
        mirror::mirror(app.project(), &[], 0, line, true, dc_app::CopyLink::Linked).unwrap_err(),
        Disabled::NothingSelected
    );
}

/// Vertical and Horizontal are the lines through the selection's
/// origin: with the origin on the right side, Vertical lays the
/// mirrored half beside the selection.
#[test]
fn quick_lines_run_through_the_origin() {
    let app = app_with(vec![square()]);
    let ids = [id("i1")];
    let vertical = mirror::quick_line(app.project(), &ids, Origin::Right, Quick::Vertical).unwrap();
    assert_eq!(
        (vertical.from_mm(), vertical.to_mm()),
        (Point::new(30.0, 20.0), Point::new(30.0, 21.0))
    );
    let horizontal =
        mirror::quick_line(app.project(), &ids, Origin::Centre, Quick::Horizontal).unwrap();
    assert_eq!(
        (horizontal.from_mm(), horizontal.to_mm()),
        (Point::new(20.0, 20.0), Point::new(21.0, 20.0))
    );
    assert!(mirror::quick_line(app.project(), &[], Origin::Centre, Quick::Vertical).is_none());

    // From the bar: one click of Vertical, the origin on the right.
    let mut app = app;
    app.prefs_mut().origin = Origin::Right;
    app.arm(Tool::Adjust(Adjust::Mirror));
    let bar = app.tool_bar().unwrap();
    let buttons: Vec<(&str, NodeAction)> = bar
        .actions
        .iter()
        .map(|a| (a.label.as_str(), a.action))
        .collect();
    assert_eq!(
        buttons,
        [
            ("Vertical", NodeAction::Mirror(Quick::Vertical)),
            ("Horizontal", NodeAction::Mirror(Quick::Horizontal)),
        ]
    );
    let reply = app.tool_event(Event::Node(NodeAction::Mirror(Quick::Vertical)));
    assert_eq!(reply.ran.as_deref(), Some("Mirror “square”"));
    assert_eq!(app.tool(), Tool::Select);
    let copy = bounds_of(&app, "i2");
    assert!(
        (copy.min.x - 30.0).abs() < TOL && (copy.max.x - 50.0).abs() < TOL,
        "{copy:?}"
    );
}

/// The Mirror tool: the first click is the line's first point, the
/// preview follows the pointer, the second click mirrors; Keep makes
/// the copy and selects it. Move, chosen in the bar, is remembered.
#[test]
fn two_clicks_mirror_the_selection() {
    let mut app = app_with(vec![square()]);
    app.prefs_mut().snap.enabled = false;
    assert!(app.prefs().adjust.mirror_keep_original, "Keep at first");
    app.arm(Tool::Adjust(Adjust::Mirror));
    let bar = app.tool_bar().unwrap();
    assert_eq!(
        bar.prompt,
        "Click the first point of the mirror line, or choose Vertical or Horizontal"
    );
    let options: Vec<&str> = bar.choices[0]
        .options
        .iter()
        .map(|o| o.label.as_str())
        .collect();
    assert_eq!(
        (
            bar.choices[0].label.as_str(),
            options,
            bar.choices[0].selected
        ),
        ("Original", vec!["Keep", "Move"], 0)
    );
    let fields: Vec<SizeField> = bar.fields.iter().map(|f| f.field).collect();
    assert_eq!(fields, [SizeField::X, SizeField::Y, SizeField::Angle]);
    assert!(!bar.can_finish);

    assert_eq!(click(&mut app, 40.0, 0.0), dc_app::tool::Reply::default());
    assert_eq!(app.tool(), Tool::Adjust(Adjust::Mirror));
    app.tool_event(Event::Move(pointer(40.0, 50.0)));
    let bar = app.tool_bar().unwrap();
    assert_eq!(bar.prompt, "Click the second point of the mirror line");
    let texts: Vec<&str> = bar.fields.iter().map(|f| f.text.as_str()).collect();
    assert_eq!(texts, ["40", "0", "90"]);
    assert!(bar.can_finish);
    let draft = app.draft();
    assert_eq!(draft.outlines.len(), 1, "the mirrored square, previewed");
    let preview = draft.outlines[0].bounds().unwrap();
    assert!((preview.min.x - 50.0).abs() < TOL, "{preview:?}");
    assert_eq!(draft.dashed.len(), 1, "the line");

    let reply = click(&mut app, 40.0, 50.0);
    assert_eq!(reply.ran.as_deref(), Some("Mirror “square”"));
    assert_eq!(app.tool(), Tool::Select);
    assert_eq!(app.project().instances.len(), 2);
    assert_eq!(app.selection().instances(), [id("i2")]);
    let copy = bounds_of(&app, "i2");
    assert!((copy.min.x - 50.0).abs() < TOL, "{copy:?}");

    // Move, from the bar: the copy itself goes back over the line.
    app.arm(Tool::Adjust(Adjust::Mirror));
    app.tool_event(Event::Option(ToolOption::KeepOriginal(false)));
    assert!(!app.prefs().adjust.mirror_keep_original);
    click(&mut app, 40.0, 0.0);
    let reply = click(&mut app, 40.0, 50.0);
    assert_eq!(reply.ran.as_deref(), Some("Mirror “square (2)”"));
    assert_eq!(app.project().instances.len(), 2);
    assert!((bounds_of(&app, "i2").min.x - 10.0).abs() < TOL);
    app.arm(Tool::Adjust(Adjust::Mirror));
    assert_eq!(app.tool_bar().unwrap().choices[0].selected, 1, "remembered");
}

/// With an Angle typed, one click gives the point the line runs
/// through and mirrors; a typed X and Y with the angle mirror on Enter.
#[test]
fn a_typed_angle_mirrors_with_one_click() {
    let mut app = app_with(vec![square()]);
    app.prefs_mut().snap.enabled = false;
    app.arm(Tool::Adjust(Adjust::Mirror));
    app.tool_event(Event::Field {
        field: SizeField::Angle,
        text: "0".to_owned(),
    });
    let bar = app.tool_bar().unwrap();
    assert_eq!(
        bar.prompt,
        "Click a point the line runs through, or type it, then Done"
    );
    assert!(bar.fields[2].pinned);
    let reply = click(&mut app, 0.0, 40.0);
    assert_eq!(reply.ran.as_deref(), Some("Mirror “square”"));
    let copy = bounds_of(&app, "i2");
    assert!(
        (copy.min.y - 50.0).abs() < TOL && (copy.max.y - 70.0).abs() < TOL,
        "{copy:?}"
    );

    // Typed: through (0, 0) at 45°, the square at (10..30, 10..30) lies
    // on the line and mirrors onto itself.
    app.select(Selection::Instances(vec![id("i1")]));
    app.arm(Tool::Adjust(Adjust::Mirror));
    for (field, text) in [
        (SizeField::X, "0"),
        (SizeField::Y, "0"),
        (SizeField::Angle, "45"),
    ] {
        app.tool_event(Event::Field {
            field,
            text: text.to_owned(),
        });
    }
    let bar = app.tool_bar().unwrap();
    assert!(bar.can_finish && bar.fields.iter().all(|f| f.pinned));
    assert_eq!(bar.prompt, "Done mirrors the selection about the line");
    let reply = app.tool_event(Event::Key(Key::Enter));
    assert_eq!(reply.ran.as_deref(), Some("Mirror “square”"));
    let copy = bounds_of(&app, "i3");
    assert!(
        (copy.min.x - 10.0).abs() < TOL && (copy.max.y - 30.0).abs() < TOL,
        "{copy:?}"
    );
}

/// Escape takes back the first point, then leaves the tool with
/// nothing made; with nothing selected the bar says to select first.
#[test]
fn escape_takes_back_the_first_point() {
    let mut app = app_with(vec![square()]);
    app.prefs_mut().snap.enabled = false;
    app.arm(Tool::Adjust(Adjust::Mirror));
    click(&mut app, 40.0, 0.0);
    app.tool_event(Event::Key(Key::Escape));
    assert_eq!(app.tool(), Tool::Adjust(Adjust::Mirror));
    assert_eq!(
        app.tool_bar().unwrap().prompt,
        "Click the first point of the mirror line, or choose Vertical or Horizontal"
    );
    assert!(app.draft().outlines.is_empty());
    app.tool_event(Event::Key(Key::Escape));
    assert_eq!(app.tool(), Tool::Select);
    assert_eq!(app.project().instances.len(), 1);

    app.select(Selection::Nothing);
    app.arm(Tool::Adjust(Adjust::Mirror));
    let bar = app.tool_bar().unwrap();
    assert_eq!(
        bar.prompt,
        "Select the shapes first, then choose this again"
    );
    assert!(bar.actions.iter().all(|a| !a.enabled));
    click(&mut app, 40.0, 0.0);
    let reply = click(&mut app, 40.0, 50.0);
    assert_eq!(
        reply.refused.as_deref(),
        Some("Select shapes to rotate, flip or centre them")
    );
    assert_eq!(app.project().instances.len(), 1);
}

/// Discoverability (capability 81): Mirror armed from the Arrange menu
/// is held by the strip's Copy tools button, as a drawing tool armed by
/// its key is held by its group's; the corner tool holds the command of
/// the cut chosen in its tool bar.
#[test]
fn a_modify_tool_armed_from_a_menu_is_held_by_its_group() {
    use dc_app::edit::CornerCut;
    use dc_app::tool::{Modify, ModifyGroup};
    let mut app = Harness::from_project(App::new_project().unwrap()).app;
    assert_eq!(app.held_modify(ModifyGroup::Copies), Modify::Array);
    app.arm(Tool::Adjust(Adjust::Mirror));
    assert_eq!(app.held_modify(ModifyGroup::Copies), Modify::Mirror);
    app.arm(Tool::Trim);
    assert_eq!(app.held_modify(ModifyGroup::Paths), Modify::Trim);
    app.arm(Tool::Adjust(Adjust::FilletCorners));
    app.tool_event(Event::Option(ToolOption::CornerCut(CornerCut::Chamfer)));
    assert_eq!(app.held_modify(ModifyGroup::Corners), Modify::Chamfer);
    app.tool_event(Event::Option(ToolOption::CornerCut(CornerCut::Fillet)));
    assert_eq!(app.held_modify(ModifyGroup::Corners), Modify::Fillet);
}
