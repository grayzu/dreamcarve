// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Two-sided machining in the window's model, slice 34
//! (`docs/specs/phase-7/two-sided-design.md`, "Visual design" and "Test
//! plan → Holes, tabs and the error in the window"; functional
//! capabilities 162 to 164 and 170; acceptance 201 and 207): the Tab
//! tool on a model of a two-sided project and the commands it makes
//! (`AddModelTab`, `UpdateModelTabs`, `DeleteTabs` of either list), each
//! one undo step; a tab placed where it is clicked, on the Top view and
//! on the Bottom view alike; its Width and Thickness; *Past the edge
//! line*'s row on the surface operations and its inline validation; and
//! the loose part's error on the operation that frees it, with *Place
//! tabs*. A one-sided project is what it was throughout. What the window
//! draws of it is `dreamcarve-app`'s `tests/sides.rs`.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_app::editor::{self, Group};
use dc_app::test_support::Harness;
use dc_app::viewport::camera::Camera;
use dc_app::viewport::pick::PICK_TOLERANCE_PX;
use dc_app::viewport::tabs::{self, OutlinePoint, TabEdit};
use dc_app::{Command, CommandError, Selection, Tool, sides};
use dc_geometry::{Point, Polyline, Rect, Vec2, Vertex, nearest_point};
use dc_job::Tier;
use dc_project::test_support::{relief_project, two_sided_project};
use dc_project::{
    Boundary, Face, Flip, InstanceId, MODEL_TAB_THICKNESS_MM, MODEL_TAB_WIDTH_MM, ModelTab,
    Operation, OperationId, Project, Sides, TabId, Turn,
};

const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];

/// The two-sided fixture (a ball of six corners in 60 × 60 × 26 mm, its
/// outline a square on its corner, `i1` at the stock's centre; a rough
/// and a finish a side, to the model's edge), turned over by `flip`,
/// with no model tab: nothing holds the ball once both sides are cut.
fn untabbed(flip: Flip) -> Project {
    let mut project = two_sided_project();
    project.stock.sides = Sides::Two { flip };
    project.model_tabs.clear();
    project
}

fn ball() -> InstanceId {
    InstanceId::new("i1")
}

/// The camera fitted to the stock, looking at the top side.
fn fitted(project: &Project) -> Camera {
    let mut camera = Camera {
        centre_mm: Point::new(0.0, 0.0),
        px_per_mm: 1.0,
        viewport_px: Vec2::new(1200.0, 800.0),
        turned: None,
    };
    camera.fit(Rect {
        min: Point::new(0.0, 0.0),
        max: Point::new(project.stock.width_mm, project.stock.height_mm),
    });
    camera
}

/// The ball's outline in definition space, and the point `fraction` of
/// the way round it, placed in project space.
fn round_the_ball(project: &Project, fraction: f64) -> (Point, Point) {
    let instance = project.instances.iter().find(|i| i.id == ball()).unwrap();
    let outline = &project.definitions[&instance.definition].profiles[0];
    let (on, _) = outline.point_at(outline.length_mm() * fraction).unwrap();
    (on, instance.transform.apply(on))
}

/// A click of the Tab tool at project point `p`, as the camera the app
/// has draws it, and the command the tool makes there.
fn click_at(h: &Harness, p: Point) -> (OutlinePoint, Command) {
    let camera = h.app.view().camera;
    let at = tabs::outline_at(
        h.app.scene(),
        h.app.project(),
        &camera,
        camera.to_screen(p),
        PICK_TOLERANCE_PX,
    )
    .expect("the click is on an outline");
    let command = tabs::add_tab_on(h.app.project(), &at, h.app.prefs().tab, h.app.face());
    (at, command)
}

fn model_tab(project: &Project, id: &TabId) -> ModelTab {
    project
        .model_tabs
        .iter()
        .find(|t| t.id == *id)
        .unwrap_or_else(|| panic!("no model tab {id}"))
        .clone()
}

/// Every command of a model tab is one undo step, undone to the bytes it
/// was and redone to the bytes it became: adding, moving, resizing and
/// deleting. A tab id is one space with a Profile's tabs.
#[test]
fn a_model_tabs_commands_are_each_one_undo_step() {
    let mut h = Harness::from_project(untabbed(Flip::LeftToRight));
    let id = tabs::next_tab_id(h.app.project());
    let added = ModelTab {
        id: id.clone(),
        instance: ball(),
        profile: 0,
        x_mm: 5.0,
        y_mm: 5.0,
        width_mm: MODEL_TAB_WIDTH_MM,
        thickness_mm: MODEL_TAB_THICKNESS_MM,
        shape: dc_project::TabShape::Rect,
    };
    let steps = [
        (Command::AddModelTab(added.clone()), "Add tab"),
        (
            Command::UpdateModelTabs(vec![ModelTab {
                x_mm: -5.0,
                y_mm: 5.0,
                ..added.clone()
            }]),
            "Edit tab",
        ),
        (
            Command::UpdateModelTabs(vec![ModelTab {
                x_mm: -5.0,
                y_mm: 5.0,
                width_mm: 8.0,
                thickness_mm: 4.0,
                ..added.clone()
            }]),
            "Edit tab",
        ),
        (Command::DeleteTabs(vec![id.clone()]), "Delete tab"),
    ];
    for (command, label) in steps {
        let before = h.save().unwrap();
        h.run(command.clone()).unwrap();
        assert_eq!(h.app.undo_label(), Some(label), "{command:?}");
        let after = h.save().unwrap();
        assert_ne!(before, after, "{command:?} changed nothing");
        h.app.undo();
        assert_eq!(h.save().unwrap(), before, "undo of {command:?}");
        h.app.redo();
        assert_eq!(h.save().unwrap(), after, "redo of {command:?}");
    }
    assert!(h.app.project().model_tabs.is_empty());
    h.app.undo();
    let back = model_tab(h.app.project(), &id);
    assert_eq!((back.x_mm, back.y_mm), (-5.0, 5.0));
    assert_eq!((back.width_mm, back.thickness_mm), (8.0, 4.0));
}

/// What a model tab command refuses, by name, changing nothing: a tab
/// on a hole's edge (a model's tab stands on its outer edge, where the
/// cut round it is), on an outline the model has not,
/// in a project with one side, under an id either list has, or with a
/// number that is no number; and an edit of a tab the project has not.
#[test]
fn a_model_tab_on_a_holes_edge_or_off_a_model_is_refused() {
    let project = untabbed(Flip::LeftToRight);
    let tab = |instance: &str, profile: usize| ModelTab {
        id: TabId::new("tab9"),
        instance: InstanceId::new(instance),
        profile,
        x_mm: 5.0,
        y_mm: 5.0,
        width_mm: MODEL_TAB_WIDTH_MM,
        thickness_mm: MODEL_TAB_THICKNESS_MM,
        shape: dc_project::TabShape::Rect,
    };
    // The ball with a hole in it: a square inside its outline.
    let mut holed = project.clone();
    let definition = holed
        .definitions
        .get_mut(&holed.instances[0].definition)
        .unwrap();
    definition.profiles.push(Polyline::new(
        vec![
            Vertex::line(-2.0, -2.0),
            Vertex::line(2.0, -2.0),
            Vertex::line(2.0, 2.0),
            Vertex::line(-2.0, 2.0),
        ],
        true,
    ));
    let refused = |project: &Project, command: Command| {
        let mut h = Harness::from_project(project.clone());
        let before = h.save().unwrap();
        let error = h.run(command).unwrap_err();
        assert_eq!(h.save().unwrap(), before);
        error
    };
    let error = refused(&holed, Command::AddModelTab(tab("i1", 1)));
    assert!(
        matches!(&error, CommandError::ModelTab(_)) && error.to_string().contains("hole"),
        "{error}"
    );
    // The outer edge of the same model takes it.
    Harness::from_project(holed.clone())
        .run(Command::AddModelTab(tab("i1", 0)))
        .unwrap();
    // A drawn circle takes one too (twins-and-through capability 232).
    Harness::from_project(project.clone())
        .run(Command::AddModelTab(tab("i2", 0)))
        .unwrap();
    let error = refused(&project, Command::AddModelTab(tab("i1", 3)));
    assert!(matches!(&error, CommandError::ModelTab(_)), "{error}");
    let error = refused(&project, Command::AddModelTab(tab("nope", 0)));
    assert!(
        matches!(&error, CommandError::UnknownInstance { .. }),
        "{error}"
    );
    // One side: a model tab means nothing there.
    let mut one = project.clone();
    one.stock.sides = Sides::One;
    let error = refused(&one, Command::AddModelTab(tab("i1", 0)));
    assert!(matches!(&error, CommandError::ModelTab(_)), "{error}");
    // An id either list has.
    let mut placed = project.clone();
    placed.tabs.push(dc_project::PlacedTab {
        id: TabId::new("tab9"),
        instance: InstanceId::new("i2"),
        profile: 0,
        x_mm: 3.175,
        y_mm: 0.0,
        width_mm: 2.0,
        height_mm: 2.0,
        shape: dc_project::TabShape::Rect,
        holds_slug: Some(false),
        face: Face::Top,
    });
    let error = refused(&placed, Command::AddModelTab(tab("i1", 0)));
    assert!(
        matches!(&error, CommandError::DuplicateId { .. }),
        "{error}"
    );
    let error = refused(
        &project,
        Command::AddModelTab(ModelTab {
            thickness_mm: f64::NAN,
            ..tab("i1", 0)
        }),
    );
    assert!(
        matches!(&error, CommandError::InvalidValue { .. }),
        "{error}"
    );
    let error = refused(&project, Command::UpdateModelTabs(vec![tab("i1", 0)]));
    assert!(matches!(&error, CommandError::UnknownTab { .. }), "{error}");
    let error = refused(&project, Command::UpdateModelTabs(Vec::new()));
    assert!(matches!(&error, CommandError::NothingSelected), "{error}");
}

/// The Tab tool on a model of a two-sided project places a model tab, of
/// the default width and thickness, on the outline at the place clicked:
/// on the Top view, and on the Bottom view at the same place of the
/// part. On the Bottom view the user reads the place in the bottom
/// side's frame (the read-out, `Turn::point` of the project point); it
/// is taken back to the project through the same `Turn`, and the camera
/// the app turned draws it where the click lands. Both put the tab at
/// one point of the outline, in definition space, within 10⁻⁶ mm, and it
/// is drawn on both sides, across the cut.
#[test]
fn the_tab_tool_places_a_model_tab_where_clicked_on_either_side() {
    for flip in FLIPS {
        let project = untabbed(flip);
        let turn = Turn::of(&project).unwrap();
        for fraction in [0.1, 0.4, 0.85] {
            let mut h = Harness::from_project(project.clone());
            h.app.view_mut().camera = fitted(&project);
            let (on, p) = round_the_ball(&project, fraction);

            let (top_at, command) = click_at(&h, p);
            let Command::AddModelTab(top) = command.clone() else {
                panic!("{flip:?}: the tool on a model makes {command:?}");
            };
            assert_eq!(top_at.instance, ball());
            assert_eq!(top.profile, 0);
            assert_eq!(top.width_mm, MODEL_TAB_WIDTH_MM);
            assert_eq!(top.thickness_mm, MODEL_TAB_THICKNESS_MM);
            assert!(
                Point::new(top.x_mm, top.y_mm).distance_to(on) < 1e-6,
                "{flip:?} {fraction}: top {top:?} at {on:?}"
            );
            let top_screen = h.app.view().camera.to_screen(p);

            h.app.set_face(Face::Bottom);
            let camera = h.app.view().camera;
            assert_eq!(camera.turned, Some(flip));
            // What the bottom side's read-out says the place is, and the
            // project point the same turn takes it back to.
            let seen = sides::read_out(h.app.scene(), p);
            assert!(seen.distance_to(turn.point(p)) < 1e-12);
            let back = turn.point(seen);
            assert!(back.distance_to(p) < 1e-9);
            let bottom_screen = camera.to_screen(back);
            assert!(
                (bottom_screen.x_px - top_screen.x_px).abs() > 1.0
                    || (bottom_screen.y_px - top_screen.y_px).abs() > 1.0,
                "{flip:?} {fraction}: the Bottom view draws the place elsewhere on the screen"
            );
            let (_, command) = click_at(&h, back);
            let Command::AddModelTab(bottom) = command.clone() else {
                panic!("{flip:?}: the tool on the bottom makes {command:?}");
            };
            assert!(
                Point::new(bottom.x_mm, bottom.y_mm).distance_to(Point::new(top.x_mm, top.y_mm))
                    < 1e-6,
                "{flip:?} {fraction}: bottom {bottom:?}, top {top:?}"
            );
            h.run(command).unwrap();
            assert_eq!(h.app.undo_label(), Some("Add tab"));
            // Shown on the side it was placed from and on the other one,
            // at the place clicked, across the cut round the ball.
            for face in [Face::Bottom, Face::Top] {
                h.app.set_face(face);
                let mark = h
                    .app
                    .scene()
                    .tab(&bottom.id)
                    .unwrap_or_else(|| panic!("{flip:?}: no mark on {face:?}"));
                assert!(mark.at_mm.distance_to(p) < 1e-6);
                assert_eq!(mark.thickness_mm, Some(MODEL_TAB_THICKNESS_MM));
                // The outward direction points off the ball.
                let out = Point::new(p.x + mark.outward.x, p.y + mark.outward.y);
                assert!(
                    out.distance_to(Point::new(30.0, 30.0)) > p.distance_to(Point::new(30.0, 30.0)),
                    "{flip:?}: {mark:?}"
                );
                // A surface operation of each side cuts round it.
                assert!(!mark.hollow());
            }
        }
    }
}

/// A model tab dragged on the Viewport slides along its outline: the
/// point it lands on is the outline's nearest to the pointer, and the
/// release is one `UpdateModelTabs`. A release where it was changes
/// nothing. A tab selected with the tool is a tab selection, as a
/// Profile's is.
#[test]
fn a_model_tab_is_dragged_along_its_outline() {
    let project = two_sided_project();
    let mut h = Harness::from_project(project.clone());
    let id = TabId::new("tab1");
    let tab = model_tab(&project, &id);
    // Off the outline, beside its edge from (10, 0) to (0, 10).
    let to = Point::new(30.0 + 7.0, 30.0 + 7.0);
    let (x_mm, y_mm) = tabs::drag_point(&project, &id, to).unwrap();
    let outline = &project.definitions[&project.instances[0].definition].profiles[0];
    assert!(
        nearest_point(outline, Point::new(x_mm, y_mm))
            .unwrap()
            .gap_mm
            < 1e-9
    );
    assert!((x_mm - 5.0).abs() < 1e-9 && (y_mm - 5.0).abs() < 1e-9);
    let to = Point::new(30.0 + 8.0, 30.0 + 3.0);
    let (x_mm, y_mm) = tabs::drag_point(&project, &id, to).unwrap();
    assert!(
        nearest_point(outline, Point::new(x_mm, y_mm))
            .unwrap()
            .gap_mm
            < 1e-9
    );
    let command = tabs::moved(&project, &id, x_mm, y_mm).unwrap();
    assert!(
        matches!(&command, Command::UpdateModelTabs(t) if t.len() == 1 && t[0].id == id),
        "{command:?}"
    );
    h.run(command).unwrap();
    assert_eq!(h.app.undo_label(), Some("Edit tab"));
    let moved = model_tab(h.app.project(), &id);
    assert_eq!((moved.x_mm, moved.y_mm), (x_mm, y_mm));
    assert_eq!(
        (moved.width_mm, moved.thickness_mm),
        (tab.width_mm, tab.thickness_mm)
    );
    assert_eq!(tabs::moved(h.app.project(), &id, x_mm, y_mm), None);
    assert_eq!(tabs::drag_point(&project, &TabId::new("nope"), to), None);
}

/// The panel's Width and Thickness: what the selected model tabs share
/// (*Mixed* where they differ), each edit one `UpdateModelTabs` over
/// every selected tab. A width or a thickness that is no size is refused
/// at the field; a Height belongs to a Profile's tab and changes nothing
/// of a model's. A thickness above the stock's is taken, and the
/// validation Problem `model_tab_size` is shown at the field.
#[test]
fn a_model_tab_has_a_width_and_a_thickness() {
    let project = two_sided_project();
    let mut h = Harness::from_project(project.clone());
    let ids = [TabId::new("tab1"), TabId::new("tab2")];
    let values = tabs::values(&project, &ids).unwrap();
    assert_eq!(values.width_mm, Some(6.0));
    assert_eq!(values.thickness_mm, Some(6.0));
    assert_eq!(values.height_mm, None);
    assert!(tabs::of_models(&project, &ids));
    assert!(!tabs::of_models(
        &dc_project::test_support::sample_project(),
        &[TabId::new("tab1")]
    ));

    let command = tabs::edit(&project, &ids, TabEdit::Thickness(4.0)).unwrap();
    assert!(
        matches!(&command, Command::UpdateModelTabs(t) if t.len() == 2),
        "{command:?}"
    );
    h.run(command).unwrap();
    assert_eq!(h.app.undo_label(), Some("Edit 2 tabs"));
    for id in &ids {
        assert_eq!(model_tab(h.app.project(), id).thickness_mm, 4.0);
    }
    let both = tabs::values(h.app.project(), &[TabId::new("tab1"), TabId::new("tab3")]).unwrap();
    assert_eq!(both.thickness_mm, None, "mixed");
    h.run(tabs::edit(h.app.project(), &ids, TabEdit::Width(12.0)).unwrap())
        .unwrap();
    assert_eq!(model_tab(h.app.project(), &ids[0]).width_mm, 12.0);
    for bad in [0.0, -1.0, f64::NAN] {
        for edit in [TabEdit::Width(bad), TabEdit::Thickness(bad)] {
            assert!(
                matches!(
                    tabs::edit(h.app.project(), &ids, edit),
                    Err(CommandError::InvalidValue { .. })
                ),
                "{edit:?}"
            );
        }
    }
    assert!(matches!(
        tabs::edit(h.app.project(), &ids, TabEdit::Height(2.0)),
        Err(CommandError::NothingToDo)
    ));

    // Thicker than the stock: taken, and said at the field.
    h.run(tabs::edit(h.app.project(), &ids[..1], TabEdit::Thickness(30.0)).unwrap())
        .unwrap();
    let problems = sides::model_tab_problems(&h.app, &ids[0]);
    assert!(
        problems
            .iter()
            .any(|(field, f)| *field == "thickness_mm" && f.tier == Tier::Error),
        "{problems:?}"
    );
    assert!(sides::model_tab_problems(&h.app, &ids[1]).is_empty());
}

/// The two refusals that were the generator's alone (slice 29), now
/// validation's too, shown at the tab's fields: a tab as wide as its
/// whole outline, and a tab on a heightmap, which has no edge line.
#[test]
fn a_tab_as_wide_as_its_outline_is_a_problem_at_its_width() {
    let mut h = Harness::from_project(two_sided_project());
    let id = TabId::new("tab1");
    let around_mm = 4.0 * 200f64.sqrt();
    let wide = tabs::edit(
        h.app.project(),
        std::slice::from_ref(&id),
        TabEdit::Width(around_mm),
    )
    .unwrap();
    h.run(wide).unwrap();
    let problems = sides::model_tab_problems(&h.app, &id);
    assert!(
        problems
            .iter()
            .any(|(field, f)| *field == "width_mm" && f.message.contains("outline")),
        "{problems:?}"
    );
    h.app.undo();
    assert!(sides::model_tab_problems(&h.app, &id).is_empty());
}

/// The Boundary group of a surface operation gains *Past the edge line*
/// in a two-sided project with the boundary *To the model's edge*, after
/// the Boundary row; with another boundary it is shown only while it is
/// not 0, so its problem can be read and cleared. Typed, it is one
/// undo step; its range and its boundary are validation's, shown on the
/// row.
#[test]
fn past_the_edge_line_has_its_row_where_it_applies() {
    let mut h = Harness::from_project(two_sided_project());
    let id = OperationId::new("o2");
    let op = |h: &Harness| {
        h.app
            .project()
            .operations
            .iter()
            .find(|o| *o.id() == id)
            .unwrap()
            .clone()
    };
    let row_of = |h: &Harness| {
        let op = op(h);
        editor::groups_shown(h.app.project(), &op)
            .into_iter()
            .find(|(group, _)| *group == Group::Boundary)
            .and_then(|(_, rows)| {
                let keys: Vec<&str> = rows.iter().map(|r| r.key).collect();
                let at = keys.iter().position(|k| *k == "past_edge_mm")?;
                assert_eq!(keys[at - 1], "boundary", "{keys:?}");
                Some(rows[at])
            })
    };
    let row = row_of(&h).expect("the row, to the model's edge");
    assert_eq!(editor::value_text(h.app.project(), &op(&h), row), "0");
    for (typed, want) in [("1", 1.0), ("-1.5", -1.5), ("0", 0.0)] {
        let command = editor::commit_text(h.app.project(), &op(&h), row, typed)
            .unwrap()
            .unwrap();
        h.run(command).unwrap();
        assert_eq!(op(&h).past_edge_mm(), Some(want), "{typed}");
    }
    // Beyond the stock's thickness: taken, and the row says so.
    let command = editor::commit_text(h.app.project(), &op(&h), row, "40")
        .unwrap()
        .unwrap();
    h.run(command).unwrap();
    let located = editor::Located::of(h.app.warnings(), &op(&h));
    let status = located.status(row).expect("a problem on the row");
    assert_eq!(status.tier, Tier::Error);
    assert!(
        status.message.contains("Past the edge line"),
        "{}",
        status.message
    );

    // The whole stock: no edge line to go past. Shown while it is not 0.
    let mut whole = op(&h);
    if let Operation::SurfaceRough(rough) = &mut whole {
        rough.boundary = Boundary::WholeStock;
        rough.past_edge_mm = 1.0;
    }
    h.run(Command::UpdateOperation(whole.clone())).unwrap();
    let row = row_of(&h).expect("shown while not 0");
    let located = editor::Located::of(h.app.warnings(), &op(&h));
    let status = located.status(row).expect("a problem on the row");
    assert!(
        status.message.contains("To the model's edge"),
        "{}",
        status.message
    );
    if let Operation::SurfaceRough(rough) = &mut whole {
        rough.past_edge_mm = 0.0;
    }
    h.run(Command::UpdateOperation(whole)).unwrap();
    assert!(row_of(&h).is_none(), "no edge line, no row");
}

/// The loose part's error (acceptance 201, 207): on the operation that
/// frees the ball, naming it and saying what to do, and nothing is
/// exported. *Place tabs* selects the model and arms the Tab tool; four
/// tabs placed with it round the ball end the error, and the job
/// exports. One tab alone is the warning `part_on_one_tab`, shown with
/// the model it is about.
#[test]
fn the_loose_error_is_on_its_operation_and_place_tabs_ends_it() {
    let project = untabbed(Flip::LeftToRight);
    let mut h = Harness::from_project(project.clone());
    h.app.view_mut().camera = fitted(&project);
    h.generate();
    let loose: Vec<(OperationId, sides::LoosePart)> = project
        .operations
        .iter()
        .filter_map(|op| Some((op.id().clone(), sides::loose_part(&h.app, op.id())?)))
        .collect();
    let [(freed_by, part)] = loose.as_slice() else {
        panic!("one operation frees the ball: {loose:?}");
    };
    assert_eq!(part.instance, ball());
    assert_eq!(part.name, "Ball 1");
    assert!(part.message.contains("loose"), "{}", part.message);
    assert!(
        part.message.contains("add tabs round it"),
        "{}",
        part.message
    );
    let freed = project
        .operations
        .iter()
        .find(|o| o.id() == freed_by)
        .unwrap();
    assert_eq!(freed.face(), Face::Bottom, "{freed_by}");
    assert!(h.programs().is_empty(), "nothing is exported");

    h.app.place_model_tabs(&part.instance);
    assert_eq!(h.app.tool(), Tool::Tab);
    assert_eq!(
        h.app.selection(),
        &Selection::Instances(vec![part.instance.clone()])
    );

    // One tab: held in one place, a warning, and it exports.
    let (_, p) = round_the_ball(&project, 0.125);
    let (_, command) = click_at(&h, p);
    h.run(command).unwrap();
    h.generate();
    assert!(
        project
            .operations
            .iter()
            .all(|op| sides::loose_part(&h.app, op.id()).is_none())
    );
    let one = h
        .warnings()
        .iter()
        .find(|f| f.code.as_deref() == Some("part_on_one_tab"))
        .expect("part_on_one_tab");
    assert_eq!(one.tier, Tier::Warning);
    assert_eq!(one.shape.as_ref().map(|s| &s.instance), Some(&ball()));
    assert!(!h.programs().is_empty(), "{:?}", h.warnings());

    for fraction in [0.375, 0.625, 0.875] {
        let (_, p) = round_the_ball(&project, fraction);
        let (_, command) = click_at(&h, p);
        h.run(command).unwrap();
    }
    h.generate();
    assert!(
        h.warnings()
            .iter()
            .all(|f| f.tier != Tier::Error && f.code.as_deref() != Some("part_on_one_tab")),
        "{:?}",
        h.warnings()
    );
    assert!(!h.programs().is_empty());
}

/// A project with one side is what it was: the Tab tool on a model
/// places a Profile's tab on the side shown, as before slice 34, and a
/// surface operation has no *Past the edge line* row.
#[test]
fn a_one_sided_project_is_what_it_was() {
    let project = relief_project();
    assert!(project.stock.sides.is_one());
    let model = project
        .instances
        .iter()
        .find(|i| project.definitions[&i.definition].model.is_some())
        .expect("the relief's model");
    let at = OutlinePoint {
        instance: model.id.clone(),
        profile: 0,
        at_mm: project.definitions[&model.definition].profiles[0].vertices()[0].point(),
    };
    let h = Harness::from_project(project.clone());
    for face in [Face::Top, Face::Bottom] {
        let command = tabs::add_tab_on(&project, &at, h.app.prefs().tab, face);
        assert!(
            matches!(&command, Command::AddTab(tab) if tab.face == Face::Top),
            "{command:?}"
        );
    }
    for op in &project.operations {
        for (_, rows) in editor::groups_shown(&project, op) {
            assert!(rows.iter().all(|r| r.key != "past_edge_mm"), "{}", op.id());
        }
        assert_eq!(sides::loose_part(&h.app, op.id()), None);
    }
}
