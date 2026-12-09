// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A model's Tabs in its Properties and in the Design Tree (two-sided
//! functional spec, capability 163; the maintainer's report of
//! 2026-12-09, which closes slice 34's departures "no *Add evenly*" and
//! "not in the Design Tree"): *Add evenly* and *Clear tabs*, each one
//! undo step; the tabs spaced equally by length round the model's outer
//! outline, never on a hole's edge, on the generated two-faced shapes
//! (`dc_geometry::mesh::shapes::two_faced`: lens, ball, spoon); a count
//! the outline is too short for refused with how many fit; four tabs
//! that hold the part, so the job exports; the tabs listed under their
//! model in the Design Tree; and a one-sided project, which has none of
//! it. What the window draws of it is `dreamcarve-app`'s
//! `tests/model_tabs.rs`.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_app::test_support::Harness;
use dc_app::tree::Tree;
use dc_app::{CommandError, ModelTabRefusal, Selection, Tool, model_tabs, sides};
use dc_geometry::mesh::shapes::{self, TwoFaced};
use dc_geometry::{Point, Polyline, Transform, Vertex, nearest_point};
use dc_job::Tier;
use dc_project::test_support::{relief_project, two_sided_project};
use dc_project::{
    Flip, InstanceId, MODEL_TAB_THICKNESS_MM, MODEL_TAB_WIDTH_MM, MeshData, MeshModel, ModelShape,
    Operation, Project, Sides, Stock,
};

/// How near equal two spacings round an outline must be, mm: a
/// rounding's, since each tab stands at the outline's own point.
const SPACING_TOLERANCE_MM: f64 = 1e-6;

/// The two-sided fixture with its model `shape` instead of the ball, at
/// `at` in plan on a stock of `stock_mm` (width, height, thickness),
/// standing from `z_bottom_mm`, its outline the shape's; no alignment
/// hole and no model tab. `o2` to `o5` rough and finish each side to the
/// model's edge, so nothing holds it once both sides are cut.
fn two_faced(shape: &TwoFaced, stock_mm: (f64, f64, f64), at: Point, z_bottom_mm: f64) -> Project {
    let mut project = two_sided_project();
    project.stock = Stock {
        width_mm: stock_mm.0,
        height_mm: stock_mm.1,
        thickness_mm: Some(stock_mm.2),
        sides: Sides::Two {
            flip: Flip::LeftToRight,
        },
    };
    #[allow(clippy::cast_possible_truncation, reason = "a model stores f32")]
    let positions: Vec<[f32; 3]> = shape
        .mesh()
        .positions()
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    let model = project.models.first_mut().unwrap();
    let ModelShape::Mesh(mesh) = &model.shape else {
        panic!("the fixture's model is a mesh");
    };
    model.shape = ModelShape::Mesh(MeshModel {
        data: std::sync::Arc::new(MeshData::from_buffers(&positions, shape.mesh().triangles())),
        ..mesh.clone()
    });
    let (mut low_mm, mut high_mm) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in shape.mesh().positions() {
        low_mm = low_mm.min(p.z);
        high_mm = high_mm.max(p.z);
    }
    let outline = Polyline::new(
        shape
            .outline()
            .iter()
            .map(|p| Vertex::line(p.x, p.y))
            .collect(),
        true,
    );
    project.instances.truncate(1);
    let instance = project.instances.first_mut().unwrap();
    instance.transform = Transform::translate(at.x, at.y);
    instance.z_bottom_mm = Some(z_bottom_mm);
    instance.z_top_mm = Some(z_bottom_mm + (high_mm - low_mm));
    let of = instance.definition.clone();
    project.definitions.get_mut(&of).unwrap().profiles = vec![outline];
    project.definitions.retain(|id, _| *id == of);
    project.model_tabs.clear();
    project.operations.retain(|op| op.id().as_str() != "o1");
    project
}

/// A lens 40 mm across and 12 mm thick, its edge line at the middle of
/// a 60 × 60 × 20 mm stock.
fn lens() -> Project {
    two_faced(
        &shapes::lens(20.0, 6.0, 6.0, 48, 12),
        (60.0, 60.0, 20.0),
        Point::new(30.0, 30.0),
        4.0,
    )
}

/// The ball of 10 mm in its 60 × 60 × 26 mm block.
fn ball() -> Project {
    let (ball, stock) = shapes::ball_in_block();
    two_faced(
        &ball,
        (stock.max.x, stock.max.y, stock.max.z),
        Point::new(0.0, 0.0),
        3.0,
    )
}

/// The two-sided spoon, 250 × 60 × 22 mm, in a 270 × 80 × 28 mm stock.
fn spoon() -> Project {
    two_faced(
        &shapes::two_sided_spoon(),
        (270.0, 80.0, 28.0),
        Point::new(9.0, 41.0),
        3.5,
    )
}

fn model() -> InstanceId {
    InstanceId::new("i1")
}

/// The project with a square hole 4 mm across in the model's middle,
/// put before its outline, so the outer outline is the second.
fn with_a_hole(mut project: Project) -> Project {
    let of = project.instances[0].definition.clone();
    let definition = project.definitions.get_mut(&of).unwrap();
    let hole = Polyline::new(
        [(-2.0, -2.0), (2.0, -2.0), (2.0, 2.0), (-2.0, 2.0)]
            .iter()
            .map(|&(x, y)| Vertex::line(x, y))
            .collect(),
        true,
    );
    definition.profiles.insert(0, hole);
    assert!(definition.is_hole(0) && !definition.is_hole(1));
    project
}

/// Where each tab of the model stands round its placed outline, mm from
/// the outline's first point, in order, and the outline's length.
fn along(project: &Project) -> (Vec<f64>, f64) {
    let instance = &project.instances[0];
    let definition = &project.definitions[&instance.definition];
    let mut at: Vec<f64> = Vec::new();
    let mut length_mm = 0.0;
    for tab in &project.model_tabs {
        let outline = instance
            .transform
            .apply_polyline(&definition.profiles[tab.profile])
            .unwrap();
        length_mm = outline.length_mm();
        let p = instance.transform.apply(Point::new(tab.x_mm, tab.y_mm));
        let near = nearest_point(&outline, p).unwrap();
        assert!(near.gap_mm < 1e-9, "{} is on its outline", tab.id);
        at.push(near.along_mm);
    }
    at.sort_by(f64::total_cmp);
    (at, length_mm)
}

/// *Add evenly* and *Clear tabs* are each one undo step, undone to the
/// bytes it was and redone to the bytes it became. Add evenly replaces
/// the model's tabs, whatever they were; the model stays selected.
/// Clear with no tab, and Add evenly asking for what is there, are
/// nothing to do.
#[test]
fn add_evenly_and_clear_are_each_one_undo_step() {
    let mut h = Harness::from_project(lens());
    h.app.select(Selection::Instances(vec![model()]));
    assert!(matches!(
        model_tabs::clear(h.app.project(), &model()),
        Err(CommandError::NothingToDo)
    ));
    let steps = [
        (
            model_tabs::evenly(h.app.project(), &model(), "4").unwrap(),
            "Add 4 tabs evenly round “Ball 1”",
            4,
        ),
        (
            model_tabs::evenly(h.app.project(), &model(), " 3 ").unwrap(),
            "Add 3 tabs evenly round “Ball 1”",
            3,
        ),
    ];
    for (command, label, count) in steps {
        let before = h.save().unwrap();
        h.run(command.clone()).unwrap();
        assert_eq!(h.app.undo_label(), Some(label));
        assert_eq!(h.app.project().model_tabs.len(), count);
        assert_eq!(h.app.selection(), &Selection::Instances(vec![model()]));
        let after = h.save().unwrap();
        assert_ne!(before, after);
        h.app.undo();
        assert_eq!(h.save().unwrap(), before, "undo of {label}");
        h.app.redo();
        assert_eq!(h.save().unwrap(), after, "redo of {label}");
    }
    assert!(matches!(
        model_tabs::evenly(h.app.project(), &model(), "3"),
        Err(CommandError::NothingToDo)
    ));
    let tabs = h.app.project().model_tabs.clone();
    assert!(
        tabs.iter()
            .all(|t| (t.width_mm, t.thickness_mm) == (MODEL_TAB_WIDTH_MM, MODEL_TAB_THICKNESS_MM))
    );
    let before = h.save().unwrap();
    h.run(model_tabs::clear(h.app.project(), &model()).unwrap())
        .unwrap();
    assert_eq!(h.app.undo_label(), Some("Clear the tabs of “Ball 1”"));
    assert!(h.app.project().model_tabs.is_empty());
    let after = h.save().unwrap();
    h.app.undo();
    assert_eq!(h.save().unwrap(), before);
    assert_eq!(h.app.project().model_tabs, tabs);
    h.app.redo();
    assert_eq!(h.save().unwrap(), after);
}

/// On the lens, the ball and the spoon, *Add evenly* spaces the tabs
/// equally by length round the outline as it is placed, the first half
/// a spacing past its first point, each on the model's outline; with a
/// hole in the model, every tab is on the outer outline, none on the
/// hole's edge.
#[test]
fn add_evenly_spaces_tabs_equally_round_the_outer_outline() {
    for (name, project, count) in [
        ("lens", lens(), 4),
        ("ball", ball(), 3),
        ("spoon", spoon(), 4),
        ("spoon", spoon(), 7),
        ("lens with a hole", with_a_hole(lens()), 4),
    ] {
        let mut h = Harness::from_project(project);
        let command = model_tabs::evenly(h.app.project(), &model(), &count.to_string())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        h.run(command).unwrap();
        let project = h.app.project();
        let definition = &project.definitions[&project.instances[0].definition];
        assert_eq!(project.model_tabs.len(), count, "{name}");
        for tab in &project.model_tabs {
            assert_eq!(tab.instance, model(), "{name}");
            assert!(
                !definition.is_hole(tab.profile),
                "{name}: {} on a hole",
                tab.id
            );
        }
        let (at, length_mm) = along(project);
        let spacing_mm = length_mm / f64::from(u32::try_from(count).unwrap());
        assert!(
            (at[0] - spacing_mm / 2.0).abs() < SPACING_TOLERANCE_MM,
            "{name}: first at {} of {length_mm}",
            at[0]
        );
        for pair in at.windows(2) {
            assert!(
                (pair[1] - pair[0] - spacing_mm).abs() < SPACING_TOLERANCE_MM,
                "{name}: {at:?}, spaced {spacing_mm}"
            );
        }
        // Validation finds nothing wrong with any of them.
        assert!(
            h.warnings().iter().all(|f| !f
                .field
                .as_deref()
                .unwrap_or("")
                .starts_with("model_tabs")),
            "{name}: {:?}",
            h.warnings()
        );
    }
}

/// A count the outline is too short for, at the default width, is
/// refused with how many fit, and so is a count that is not a whole
/// number of 1 or more; the project is unchanged. The ball of 10 mm is
/// 62.7 mm round: four tabs 10 mm wide would cover more than half of
/// it, three do not.
#[test]
fn an_outline_too_short_for_the_count_is_refused_with_what_fits() {
    let project = ball();
    let refused = model_tabs::evenly(&project, &model(), "4").unwrap_err();
    let CommandError::ModelTab(why) = &refused else {
        panic!("{refused:?}");
    };
    assert_eq!(
        why,
        &ModelTabRefusal::TooShort {
            name: "Ball 1".into(),
            count: 4,
            most: 3,
        }
    );
    let said = refused.to_string();
    assert!(said.contains("too short for 4 tabs"), "{said}");
    assert!(said.contains("3 fit"), "{said}");
    assert!(model_tabs::evenly(&project, &model(), "3").is_ok());
    for typed in ["0", "", "two", "2.5", "-1"] {
        assert!(
            matches!(
                model_tabs::evenly(&project, &model(), typed),
                Err(CommandError::ModelTab(ModelTabRefusal::Count))
            ),
            "{typed:?}"
        );
    }
}

/// Four tabs added evenly round the lens hold it: before, the cut that
/// frees it is the error and nothing exports; after, nothing is loose,
/// no part is on one tab, and the job exports on its post-processor.
#[test]
fn four_tabs_added_evenly_hold_the_part_and_it_exports() {
    let mut h = Harness::from_project(lens());
    h.generate();
    let loose = |h: &Harness| {
        h.app
            .project()
            .operations
            .iter()
            .filter(|op| sides::loose_part(&h.app, op.id()).is_some())
            .count()
    };
    assert_eq!(loose(&h), 1, "nothing holds the lens");
    assert!(h.programs().is_empty());
    h.run(model_tabs::evenly(h.app.project(), &model(), "4").unwrap())
        .unwrap();
    h.generate();
    assert_eq!(loose(&h), 0);
    assert!(
        h.warnings()
            .iter()
            .all(|f| f.tier != Tier::Error && f.code.as_deref() != Some("part_on_one_tab")),
        "{:?}",
        h.warnings()
    );
    assert!(!h.programs().is_empty(), "{:?}", h.warnings());
}

/// The model's tabs are in the Design Tree under its name, on the row of
/// the outline they stand on, as a Profile's tabs are; the Tabs group
/// counts them, and *Place tabs* selects the model and arms the Tab
/// tool.
#[test]
fn a_models_tabs_are_in_the_tree_and_its_tabs_group() {
    let mut h = Harness::from_project(lens());
    let group = model_tabs::group(&h.app, &model()).expect("the Tabs group");
    assert_eq!(
        group.count,
        "No tabs yet: nothing holds the model once both sides are cut, unless a skin does."
    );
    assert_eq!(group.place.0, "Place tabs");
    assert_eq!(group.evenly.0, "Add evenly");
    assert_eq!(group.clear.0, "Clear tabs");
    assert!(Tree::build(h.app.project()).tabs.is_empty());
    h.run(model_tabs::evenly(h.app.project(), &model(), "4").unwrap())
        .unwrap();
    let ids: Vec<_> = h
        .app
        .project()
        .model_tabs
        .iter()
        .map(|t| t.id.clone())
        .collect();
    let tree = Tree::build(h.app.project());
    let [row] = tree.tabs.as_slice() else {
        panic!("one row of tabs: {:?}", tree.tabs);
    };
    assert_eq!(row.instance, model());
    assert_eq!(row.name, "Ball 1");
    assert_eq!(row.tabs, ids);
    let group = model_tabs::group(&h.app, &model()).unwrap();
    assert_eq!(group.count, "4 tabs");
    assert_eq!(group.tabs, ids);

    h.app.place_model_tabs(&model());
    assert_eq!(h.app.tool(), Tool::Tab);
    assert_eq!(h.app.selection(), &Selection::Instances(vec![model()]));
}

/// A one-sided project has none of it: no Tabs group on its model,
/// *Add evenly* refused, and its tree as it was.
#[test]
fn a_one_sided_project_has_no_model_tabs() {
    let project = relief_project();
    assert!(project.stock.sides.is_one());
    let relief = project
        .instances
        .iter()
        .find(|i| project.definitions[&i.definition].model.is_some())
        .unwrap()
        .id
        .clone();
    let h = Harness::from_project(project.clone());
    assert_eq!(model_tabs::group(&h.app, &relief), None);
    assert!(matches!(
        model_tabs::evenly(&project, &relief, "4"),
        Err(CommandError::ModelTab(ModelTabRefusal::OneSided))
    ));
    assert!(
        project
            .operations
            .iter()
            .all(|op| !matches!(op, Operation::SurfaceRough(_))
                || sides::loose_part(&h.app, op.id()).is_none())
    );
}
