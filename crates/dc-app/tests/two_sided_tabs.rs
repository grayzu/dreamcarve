// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tabs on drawn shapes in a two-sided project, in the window's model
//! (`docs/specs/phase-7/twins-and-through.md`, capabilities 233–237 and
//! acceptance 260 and 263; slice 66): the Tab tool on a drawn shape from
//! either view, at one place of the stock; the tab's Width, Shape and
//! Thickness and the bridge it leaves; the shape's Tabs group with *Add
//! evenly*; no tab request on a new Profile, and none in its editor;
//! *Place them* for a request a file still holds; the loose part's
//! *Place tabs*; and the twin strip's words.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::float_cmp,
    reason = "test code reports failure by panicking"
)]

use dc_app::test_support::Harness;
use dc_app::viewport::camera::Camera;
use dc_app::viewport::pick::PICK_TOLERANCE_PX;
use dc_app::viewport::tabs::{self, TabEdit};
use dc_app::{Command, Strings, sides};
use dc_geometry::{Point, Rect, Vec2};
use dc_project::test_support::sample_project;
use dc_project::{
    Depth, Face, Flip, InstanceId, ModelTab, Operation, OperationId, Project, Sides, TabId,
    TabShape, Turn,
};

const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];

fn op(id: &str) -> OperationId {
    OperationId::new(id)
}

/// The sample's rectangle, `i1`, in 12 mm stock cut from two sides by
/// `flip`, cut out by twin Profiles *To the middle*, `o1` on the top
/// and its twin on the bottom, no tab request and no tab.
fn twins(flip: Flip) -> Project {
    let mut project = sample_project();
    project.stock.thickness_mm = Some(12.0);
    project.stock.sides = Sides::Two { flip };
    if let Some(Operation::Profile(p)) = project.operations.first_mut() {
        p.tabs = None;
        p.depth = Some(Depth::Middle);
        p.through_cut_allowance_mm = 0.15;
    }
    dc_job::twins::copy_to_other_side(&project, &op("o1"), true)
        .unwrap()
        .0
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

/// The Tab tool's command for a click at project point `p`, as the
/// camera the app has draws it.
fn click_at(h: &Harness, p: Point) -> Command {
    let camera = h.app.view().camera;
    let at = tabs::outline_at(
        h.app.scene(),
        h.app.project(),
        &camera,
        camera.to_screen(p),
        PICK_TOLERANCE_PX,
    )
    .expect("the click is on an outline");
    tabs::add_tab_on(h.app.project(), &at, h.app.prefs().tab, h.app.face())
}

/// The tab of `project` with id `id`.
fn tab(project: &Project, id: &TabId) -> ModelTab {
    project
        .model_tabs
        .iter()
        .find(|t| t.id == *id)
        .unwrap_or_else(|| panic!("no tab {id}"))
        .clone()
}

/// Capabilities 233 and 235, acceptance 260: the Tab tool on a drawn
/// shape places the shape's two-sided tab, the Tab tool's last width and
/// shape and the default thickness, at the place clicked; from the
/// Bottom view at the same place of the stock, the point taken back
/// through `Turn` alone. It is drawn on both views, crossed by the
/// Profiles of both sides, so not hollow.
#[test]
fn the_tab_tool_on_a_drawn_shape_places_one_tab_from_either_view() {
    for flip in FLIPS {
        let project = twins(flip);
        let turn = Turn::of(&project).unwrap();
        // The rectangle's bottom edge, a third of the way along, placed.
        let p = Point::new(10.0 + 50.0 / 3.0, 10.0);
        let mut h = Harness::from_project(project.clone());
        h.app.view_mut().camera = fitted(&project);
        let size = h.app.prefs().tab;
        let Command::AddModelTab(top) = click_at(&h, p) else {
            panic!("{flip:?}: the Tab tool makes another command");
        };
        assert_eq!(top.instance, InstanceId::new("i1"));
        assert_eq!(top.width_mm, size.width_mm);
        assert_eq!(top.shape, size.shape);
        assert_eq!(top.thickness_mm, 3.0);
        assert!(Point::new(top.x_mm, top.y_mm).distance_to(Point::new(50.0 / 3.0, 0.0)) < 1e-6);

        h.app.set_face(Face::Bottom);
        let seen = sides::read_out(h.app.scene(), p);
        let back = turn.point(seen);
        let Command::AddModelTab(bottom) = click_at(&h, back) else {
            panic!("{flip:?}: the Tab tool on the bottom makes another command");
        };
        assert!(
            Point::new(bottom.x_mm, bottom.y_mm).distance_to(Point::new(top.x_mm, top.y_mm)) < 1e-6,
            "{flip:?}: bottom {bottom:?}, top {top:?}"
        );
        h.run(Command::AddModelTab(bottom.clone())).unwrap();
        assert_eq!(h.app.undo_label(), Some("Add tab"));
        let twin = h.app.project().operations[1].id().clone();
        for face in [Face::Bottom, Face::Top] {
            h.app.set_face(face);
            let mark = h
                .app
                .scene()
                .tab(&bottom.id)
                .unwrap_or_else(|| panic!("{flip:?}: no mark on {face:?}"));
            assert!(mark.at_mm.distance_to(p) < 1e-6, "{flip:?} {face:?}");
            assert_eq!(mark.thickness_mm, Some(3.0));
            assert_eq!(mark.crossed_by, vec![op("o1"), twin.clone()], "{face:?}");
            assert!(!mark.hollow());
        }
    }
}

/// Capability 235: a two-sided tab's panel has Width, Shape and
/// Thickness, and no Height; its Shape is changed in one undo step; and
/// it says the bridge both sides leave and which Profiles leave it, or
/// that none cuts round it yet.
#[test]
fn a_two_sided_tab_has_width_shape_thickness_and_its_bridge() {
    let mut project = twins(Flip::LeftToRight);
    project.model_tabs = vec![ModelTab {
        id: TabId::new("tab1"),
        instance: InstanceId::new("i1"),
        profile: 0,
        x_mm: 25.0,
        y_mm: 0.0,
        width_mm: 8.0,
        thickness_mm: 3.0,
        shape: TabShape::Rect,
    }];
    let ids = [TabId::new("tab1")];
    let values = tabs::values(&project, &ids).unwrap();
    assert_eq!(values.width_mm, Some(8.0));
    assert_eq!(values.thickness_mm, Some(3.0));
    assert_eq!(values.shape, Some(TabShape::Rect));
    assert_eq!(values.height_mm, None);
    assert!(tabs::of_models(&project, &ids));

    let strings = Strings::english();
    assert_eq!(
        tabs::bridge_line(&project, &strings, &ids[0]).as_deref(),
        Some("Leaves a bridge of 3.00 mm: Cut out (top), Cut out (bottom).")
    );
    let mut alone = project.clone();
    alone.operations.clear();
    assert_eq!(
        tabs::bridge_line(&alone, &strings, &ids[0]).as_deref(),
        Some("No enabled Profile cuts round it yet, so it holds nothing; it is drawn hollow.")
    );

    let mut h = Harness::from_project(project.clone());
    let command = tabs::edit(&project, &ids, TabEdit::Shape(TabShape::Smooth)).unwrap();
    h.run(command).unwrap();
    assert_eq!(h.app.undo_label(), Some("Edit tab"));
    assert_eq!(tab(h.app.project(), &ids[0]).shape, TabShape::Smooth);
    h.app.undo();
    assert_eq!(tab(h.app.project(), &ids[0]).shape, TabShape::Rect);
}

/// Capability 235: a drawn shape's Properties have the model's Tabs
/// group in a two-sided project, whose *Add evenly* lays the shape's
/// tabs as `dc_job::sides::model_tabs_evenly` does, at the default width
/// and thickness, in one undo step; a one-sided project's shape has none.
#[test]
fn a_drawn_shape_has_a_tabs_group_with_add_evenly() {
    let project = twins(Flip::FrontToBack);
    let h = Harness::from_project(project.clone());
    let group = dc_app::model_tabs::group(&h.app, &InstanceId::new("i1")).expect("a group");
    assert_eq!(group.tabs, Vec::<TabId>::new());
    let Command::SetModelTabs { tabs, .. } =
        dc_app::model_tabs::evenly(&project, &InstanceId::new("i1"), "4").unwrap()
    else {
        panic!("Add evenly sets the tabs");
    };
    let want = dc_job::sides::model_tabs_evenly(
        &project,
        &InstanceId::new("i1"),
        4,
        dc_project::SHAPE_TAB_WIDTH_MM,
        3.0,
    )
    .unwrap();
    assert_eq!(tabs, want);

    let mut one = sample_project();
    one.stock.sides = Sides::One;
    let h = Harness::from_project(one);
    assert!(dc_app::model_tabs::group(&h.app, &InstanceId::new("i1")).is_none());
}

/// Capability 235: a Profile added to a two-sided project asks for no
/// tab request, and its editor shows none of a request's rows, only the
/// line that says tabs are the shape's; a request a file still holds is
/// shown, to be placed or turned off. One side is as it was.
#[test]
fn a_two_sided_profile_has_no_tab_request() {
    let strings = Strings::english();
    let two = twins(Flip::LeftToRight);
    let Some(Operation::Profile(new)) = dc_app::operations::new_operation(
        &two,
        &strings,
        dc_app::operations::Kind::Profile,
        &[InstanceId::new("i1")],
    ) else {
        panic!("a Profile");
    };
    assert_eq!(new.tabs, None);
    let request_rows = |project: &Project, op: &Operation| -> Vec<&'static str> {
        dc_app::editor::groups_shown(project, op)
            .into_iter()
            .flat_map(|(_, rows)| rows)
            .map(|row| row.key)
            .filter(|key| key.starts_with("tabs"))
            .collect()
    };
    assert_eq!(request_rows(&two, &two.operations[0]), vec!["tabs"]);

    let one = sample_project();
    let Some(Operation::Profile(new)) = dc_app::operations::new_operation(
        &one,
        &strings,
        dc_app::operations::Kind::Profile,
        &[InstanceId::new("i1")],
    ) else {
        panic!("a Profile");
    };
    assert!(new.tabs.is_some());
    assert!(request_rows(&one, &one.operations[0]).len() > 1);

    // A file's request in a two-sided project shows, with its rows.
    let mut asked = two.clone();
    asked.operations[0] = sample_project().operations[0].clone();
    assert!(request_rows(&asked, &asked.operations[0]).len() > 1);
}

/// Capability 235: *Place them* on a request a two-sided file holds
/// places it as the shapes' tabs, as thick as its height, and clears
/// it; one undo step.
#[test]
fn place_them_makes_a_requests_tabs_the_shapes() {
    let mut project = twins(Flip::LeftToRight);
    let Some(Operation::Profile(asked)) = sample_project().operations.into_iter().next() else {
        panic!("a Profile");
    };
    let height_mm = asked.tabs.as_ref().unwrap().height_mm;
    if let Operation::Profile(p) = &mut project.operations[0] {
        p.tabs = asked.tabs.clone();
    }
    let mut h = Harness::from_project(project.clone());
    let before = h.save().unwrap();
    h.app.place_tabs(&op("o1")).unwrap();
    let after = h.app.project();
    assert!(after.tabs.is_empty(), "{:?}", after.tabs);
    assert_eq!(after.model_tabs.len(), 4);
    assert!(after.model_tabs.iter().all(|t| t.thickness_mm == height_mm));
    let Operation::Profile(placed) = &after.operations[0] else {
        panic!("a Profile");
    };
    assert_eq!(placed.tabs, None);
    h.app.undo();
    assert_eq!(h.save().unwrap(), before);
}

/// Capability 235: the loose part's *Place tabs* on a drawn shape goes
/// to the shape, whose tabs both sides leave, not to a Profile.
#[test]
fn the_loose_shapes_place_tabs_goes_to_the_shape() {
    let mut h = Harness::from_project(twins(Flip::LeftToRight));
    h.generate();
    let twin = h.app.project().operations[1].id().clone();
    let loose = sides::loose_part(&h.app, &twin).expect("the part is loose");
    assert_eq!(loose.instance, InstanceId::new("i1"));
    assert_eq!(loose.profile, None);
    assert!(
        loose.message.contains("add tabs to it"),
        "{}",
        loose.message
    );
}

/// Capability 189, amended: a twin's strip no longer says its tabs are
/// its own: a two-sided project's tabs are the shapes'.
#[test]
fn the_twin_strip_says_nothing_of_tabs() {
    let strip = Strings::english()
        .get(dc_app::StrKey::TwinsStrip)
        .to_owned();
    assert!(!strip.contains("tabs"), "{strip}");
}

/// The sample's rectangle `i1` of [`twins`] with a two-sided tab in the
/// middle of each side, `tab1` to `tab4`.
fn tabbed_twins() -> Project {
    let mut project = twins(Flip::LeftToRight);
    project.model_tabs = [(25.0, 0.0), (50.0, 15.0), (25.0, 30.0), (0.0, 15.0)]
        .iter()
        .enumerate()
        .map(|(k, &(x_mm, y_mm))| ModelTab {
            id: TabId::new(format!("tab{}", k + 1)),
            instance: InstanceId::new("i1"),
            profile: 0,
            x_mm,
            y_mm,
            width_mm: 8.0,
            thickness_mm: 3.0,
            shape: TabShape::Rect,
        })
        .collect();
    project
}

/// A plain 60 × 30 mm rectangle named `name`, placed where the sample's
/// rectangle is.
fn wider(name: &str) -> dc_app::command::NewShape {
    dc_app::command::NewShape {
        name: name.to_owned(),
        shape: None,
        profiles: vec![dc_geometry::Polyline::rect(
            Point::new(0.0, 0.0),
            60.0,
            30.0,
        )],
        transform: dc_geometry::Transform::translate(10.0, 10.0),
        construction: false,
        group: None,
    }
}

/// A drawn shape replaced by a join or a boolean (`ReplaceShapes`) takes
/// its two-sided tabs with it, as its placed tabs: to the new shape that
/// inherits it, each re-seated on that shape's outline with its id, width,
/// thickness and shape; and where no new shape inherits it, they go with
/// it. Either way in the one step, and the project is left with no tab on
/// a shape that is gone.
#[test]
fn a_replaced_shapes_two_sided_tabs_go_with_it() {
    use dc_app::command::Edit;
    let before = tabbed_twins();
    assert!(!dc_job::validation(&before).has_errors());
    let joined = Command::ReplaceShapes {
        from: vec![InstanceId::new("i1")],
        keep: false,
        add: vec![wider("Wider 1")],
        inherit: vec![(InstanceId::new("i1"), 0)],
        what: Edit::JoinEnds,
    }
    .apply(&before)
    .unwrap();
    let heir = joined
        .instances
        .iter()
        .find(|i| i.name == "Wider 1")
        .expect("the new shape")
        .clone();
    let outline = &joined.definitions[&heir.definition].profiles[0];
    assert_eq!(joined.model_tabs.len(), 4, "{:?}", joined.model_tabs);
    for (tab, was) in joined.model_tabs.iter().zip(&before.model_tabs) {
        assert_eq!(tab.id, was.id);
        assert_eq!(tab.instance, heir.id, "{tab:?}");
        assert_eq!(
            (tab.width_mm, tab.thickness_mm, tab.shape),
            (was.width_mm, was.thickness_mm, was.shape)
        );
        let on = dc_geometry::nearest_point(outline, Point::new(tab.x_mm, tab.y_mm)).unwrap();
        assert!(on.gap_mm < 1e-9, "{tab:?} is on the new outline");
    }
    // The right side's tab is carried to the wider shape's right side.
    assert_eq!(
        (joined.model_tabs[1].x_mm, joined.model_tabs[1].y_mm),
        (60.0, 15.0)
    );
    let validation = dc_job::validation(&joined);
    assert!(!validation.has_errors(), "{:?}", validation.errors);

    let split = Command::ReplaceShapes {
        from: vec![InstanceId::new("i1")],
        keep: false,
        add: vec![wider("Piece 1"), wider("Piece 2")],
        inherit: Vec::new(),
        what: Edit::Break,
    }
    .apply(&before)
    .unwrap();
    assert!(split.model_tabs.is_empty(), "{:?}", split.model_tabs);
    let validation = dc_job::validation(&split);
    assert!(
        !validation.errors.iter().any(|e| e.message.contains("tab")),
        "{:?}",
        validation.errors
    );

    // Kept, the shape and its tabs stay as they were.
    let kept = Command::ReplaceShapes {
        from: vec![InstanceId::new("i1")],
        keep: true,
        add: vec![wider("Beside 1")],
        inherit: Vec::new(),
        what: Edit::Offset,
    }
    .apply(&before)
    .unwrap();
    assert_eq!(kept.model_tabs, before.model_tabs);
}
