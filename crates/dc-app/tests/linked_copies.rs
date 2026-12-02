// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Copies that carry their operations and tabs, and linked copies that
//! share them (phase 6 functional spec, capability 127a, acceptance
//! 158a; after the maintainer's request of 2026-12-01).

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::float_cmp,
    reason = "test code reports failure by panicking"
)]

use dc_app::array::{self, Array, Grid, GridSpacing};
use dc_app::command::NewShape;
use dc_app::editor::targets;
use dc_app::mirror::{self, Line};
use dc_app::properties::{self, Field};
use dc_app::test_support::Harness;
use dc_app::tree::{self, MenuItem};
use dc_app::{App, Command, CommandError, CopyLink, Selection, Strings};
use dc_geometry::{Point, Polyline, Rect, Transform};
use dc_project::test_support::{
    profile_mut, sample_inlay, sample_pocket, sample_project, sample_tab, tool_v_bit_90,
};
use dc_project::{
    DefinitionId, InstanceId, Operation, OperationId, PlacedTab, Project, TabId, TabShape,
};

fn id(s: &str) -> InstanceId {
    InstanceId::new(s)
}

fn op(s: &str) -> OperationId {
    OperationId::new(s)
}

/// The sample project's rectangle `i1` (50 × 30 at (10, 10)) cut out by
/// its Profile `o1`, with two tabs placed on it, pocketed by `o2`, and in
/// the drawn boundary of an Inlay `o7`, on a stock with room for copies.
fn cut_square() -> Project {
    let mut project = sample_project();
    project.stock.width_mm = 400.0;
    project.stock.height_mm = 400.0;
    profile_mut(&mut project).tabs = None;
    project.tabs = vec![
        sample_tab("tab1", 25.0, 0.0),
        sample_tab("tab2", 25.0, 30.0),
    ];
    project.operations.push(Operation::Pocket(sample_pocket()));
    let mut inlay = sample_inlay();
    inlay.targets = Vec::new();
    inlay.boundary = vec![id("i1")];
    project.tools.push(tool_v_bit_90());
    project.operations.push(Operation::Inlay(inlay));
    project
}

/// An app on [`cut_square`] that makes copies as `link` says.
fn app_on(project: Project, link: CopyLink) -> App {
    let mut app = Harness::from_project(project).app;
    app.prefs_mut().copy_link = link;
    app
}

fn operation<'a>(project: &'a Project, of: &str) -> &'a Operation {
    project
        .operations
        .iter()
        .find(|o| o.id().as_str() == of)
        .unwrap_or_else(|| panic!("no operation {of}"))
}

fn targets_of(project: &Project, of: &str) -> Vec<InstanceId> {
    operation(project, of).targets().to_vec()
}

fn boundary_of(project: &Project, of: &str) -> Vec<InstanceId> {
    match operation(project, of) {
        Operation::Inlay(inlay) => inlay.boundary.clone(),
        other => panic!("{of} is no Inlay: {other:?}"),
    }
}

fn definition_of(project: &Project, instance: &InstanceId) -> DefinitionId {
    project
        .instances
        .iter()
        .find(|i| i.id == *instance)
        .unwrap_or_else(|| panic!("no instance {instance}"))
        .definition
        .clone()
}

/// The tabs on `instance`, in the project's order.
fn tabs_on<'a>(project: &'a Project, instance: &InstanceId) -> Vec<&'a PlacedTab> {
    project
        .tabs
        .iter()
        .filter(|t| t.instance == *instance)
        .collect()
}

/// `a` and `b` are the same tabs but for their ids and instances: the
/// same outline, point, size and shape, in order.
#[track_caller]
fn assert_same_tabs(a: &[&PlacedTab], b: &[&PlacedTab], case: &str) {
    assert_eq!(a.len(), b.len(), "{case}: {a:?} against {b:?}");
    for (x, y) in a.iter().zip(b) {
        assert_eq!(x.profile, y.profile, "{case}: {x:?} against {y:?}");
        assert!(
            (x.x_mm - y.x_mm).abs() < 1e-9 && (x.y_mm - y.y_mm).abs() < 1e-9,
            "{case}: {x:?} against {y:?}"
        );
        assert!(
            (x.width_mm - y.width_mm).abs() < 1e-9 && (x.height_mm - y.height_mm).abs() < 1e-9,
            "{case}: {x:?} against {y:?}"
        );
        assert_eq!(x.shape, y.shape, "{case}: {x:?} against {y:?}");
    }
}

/// Where instance `instance` lies in the project.
fn bounds_of(project: &Project, instance: &InstanceId) -> Rect {
    let placed = project
        .instances
        .iter()
        .find(|i| i.id == *instance)
        .unwrap_or_else(|| panic!("no instance {instance}"));
    placed
        .transform
        .apply_polyline(&project.definitions[&placed.definition].profiles[0])
        .unwrap()
        .bounds()
        .unwrap()
}

fn centre(rect: Rect) -> Point {
    Point::new(
        f64::midpoint(rect.min.x, rect.max.x),
        f64::midpoint(rect.min.y, rect.max.y),
    )
}

#[track_caller]
fn assert_near(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() < 1e-6, "{what}: {got}, not {want}");
}

/// A kind of copy, as the user makes it.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Duplicate,
    AltDrag,
    Array,
    Mirror,
    Paste,
}

/// Makes copies of `i1` as `kind` does, with the app's Linked Copies
/// option; the copies, which the command leaves selected.
fn copy_as(app: &mut App, kind: Kind) -> Vec<InstanceId> {
    let link = app.prefs().copy_link;
    let source = vec![id("i1")];
    match kind {
        Kind::Duplicate => {
            app.run(Command::DuplicateInstances { ids: source, link })
                .unwrap();
        }
        Kind::AltDrag => {
            app.run(Command::CopyInstances {
                ids: source,
                placements: vec![Transform::translate(80.0, 0.0)],
                group: None,
                link,
            })
            .unwrap();
        }
        Kind::Array => {
            let grid = Array::Grid(Grid {
                columns: 3,
                rows: 1,
                x_mm: 70.0,
                y_mm: 0.0,
                spacing: GridSpacing::Pitch,
            });
            let command =
                array::command(app.project(), &Strings::english(), &source, &grid, link).unwrap();
            app.run(command).unwrap();
        }
        Kind::Mirror => {
            let line = Line::new(Point::new(70.0, 0.0), Point::new(70.0, 10.0)).unwrap();
            let arranged = mirror::mirror(app.project(), &source, 0, line, true, link).unwrap();
            app.run(arranged.command).unwrap();
        }
        Kind::Paste => {
            app.select(Selection::Instances(source));
            assert_eq!(app.copy_selection(), 1);
            app.paste(None).unwrap();
        }
    }
    let made: Vec<InstanceId> = app.selection().instances().to_vec();
    assert!(!made.is_empty(), "{kind:?} made copies");
    made
}

/// Acceptance 158a (capability 127a): Duplicate, an Alt-drag, an array,
/// a kept mirror and a paste each give copies that the Profile and the
/// Pocket cut and that the Inlay's boundary holds, with the source's two
/// tabs at the same points of their outline, in one undo step; with
/// Linked Copies on they place the source's definition, off each has one
/// of its own, equal to it.
#[test]
fn every_copy_carries_its_sources_operations_and_tabs() {
    for link in [CopyLink::Linked, CopyLink::Own] {
        for kind in [
            Kind::Duplicate,
            Kind::AltDrag,
            Kind::Array,
            Kind::Mirror,
            Kind::Paste,
        ] {
            let case = format!("{kind:?}, {link:?}");
            let mut app = app_on(cut_square(), link);
            let before = app.project().clone();
            let copies = copy_as(&mut app, kind);
            let project = app.project();
            let source_tabs = tabs_on(project, &id("i1"));
            assert_eq!(source_tabs.len(), 2, "{case}: the source keeps its tabs");
            for copy in &copies {
                for cut in ["o1", "o2"] {
                    let targets = targets_of(project, cut);
                    assert!(
                        targets.contains(copy),
                        "{case}: {cut} cuts {copy}: {targets:?}"
                    );
                    assert_eq!(
                        targets.first(),
                        Some(&id("i1")),
                        "{case}: the copies come after the targets there were"
                    );
                }
                assert!(
                    boundary_of(project, "o7").contains(copy),
                    "{case}: the Inlay's boundary holds {copy}"
                );
                assert_same_tabs(&tabs_on(project, copy), &source_tabs, &case);
                let copied = definition_of(project, copy);
                match link {
                    CopyLink::Linked => assert_eq!(
                        copied,
                        definition_of(project, &id("i1")),
                        "{case}: a linked copy"
                    ),
                    CopyLink::Own => {
                        assert_ne!(
                            copied,
                            definition_of(project, &id("i1")),
                            "{case}: a definition of its own"
                        );
                        assert_eq!(
                            project.definitions[&copied].profiles,
                            before.definitions[&DefinitionId::new("d1")].profiles,
                            "{case}: equal to its source's"
                        );
                    }
                }
            }
            let ids: Vec<&TabId> = project.tabs.iter().map(|t| &t.id).collect();
            let mut unique = ids.clone();
            unique.sort();
            unique.dedup();
            assert_eq!(unique.len(), ids.len(), "{case}: every tab has its own id");
            assert!(app.undo().is_some(), "{case}");
            assert_eq!(app.project(), &before, "{case}: one undo step");
        }
    }
}

/// A copy of construction geometry is cut by nothing, as its source.
#[test]
fn a_copy_of_construction_geometry_is_cut_by_nothing() {
    let mut project = cut_square();
    project.instances[0].construction = true;
    for operation in &mut project.operations {
        if let Operation::Profile(o) = operation {
            o.targets.clear();
        }
        if let Operation::Pocket(o) = operation {
            o.targets.clear();
        }
        if let Operation::Inlay(o) = operation {
            o.boundary.clear();
        }
    }
    let mut app = app_on(project, CopyLink::Linked);
    let copies = copy_as(&mut app, Kind::Duplicate);
    let project = app.project();
    for cut in ["o1", "o2"] {
        assert!(targets_of(project, cut).is_empty(), "{cut}");
    }
    assert!(project.instances.iter().all(|i| i.construction));
    assert_eq!(copies.len(), 1);
}

/// Linked Copies is on until it is changed.
#[test]
fn copies_are_linked_until_the_option_is_changed() {
    assert_eq!(dc_app::Prefs::default().copy_link, CopyLink::Linked);
    assert_eq!(CopyLink::default(), CopyLink::Linked);
}

/// Capability 127a: Paste follows the option. Linked, what is pasted in
/// the project it was copied from places the outline it was copied
/// from; off, its own. What was cut pastes with the operations and tabs
/// it had. Pasted into another project it is a shape of its own and
/// carries no operation and no tab, though that project has an
/// operation of the same id.
#[test]
fn a_paste_follows_the_option_and_carries_nothing_into_another_project() {
    let mut app = app_on(cut_square(), CopyLink::Linked);
    let copies = copy_as(&mut app, Kind::Paste);
    assert_eq!(
        definition_of(app.project(), &copies[0]),
        definition_of(app.project(), &id("i1")),
        "linked"
    );
    app.prefs_mut().copy_link = CopyLink::Own;
    app.paste(None).unwrap();
    let own = app.selection().instances()[0].clone();
    assert_ne!(
        definition_of(app.project(), &own),
        definition_of(app.project(), &id("i1")),
        "with the option off"
    );
    assert!(targets_of(app.project(), "o1").contains(&own));

    // Cut, then pasted: back in its operations, with its tabs.
    let mut app = app_on(cut_square(), CopyLink::Linked);
    app.select(Selection::Instances(vec![id("i1")]));
    app.cut_selection().unwrap();
    assert!(targets_of(app.project(), "o1").is_empty());
    app.paste(None).unwrap();
    let pasted = app.selection().instances()[0].clone();
    for cut in ["o1", "o2"] {
        assert_eq!(
            targets_of(app.project(), cut),
            std::slice::from_ref(&pasted),
            "{cut}"
        );
    }
    assert_eq!(
        boundary_of(app.project(), "o7"),
        std::slice::from_ref(&pasted)
    );
    assert_eq!(tabs_on(app.project(), &pasted).len(), 2);

    // Another project, with an `o1` of its own cutting an `i1` of its own.
    app.select(Selection::Instances(vec![pasted]));
    assert_eq!(app.copy_selection(), 1);
    let other = dc_project::save(&sample_project()).unwrap();
    app.open(other.as_bytes(), None).unwrap();
    app.paste(None).unwrap();
    let pasted = app.selection().instances()[0].clone();
    let project = app.project();
    assert_eq!(targets_of(project, "o1"), [id("i1")], "no operation joined");
    assert!(tabs_on(project, &pasted).is_empty(), "no tab carried");
    assert_ne!(
        definition_of(project, &pasted),
        definition_of(project, &id("i1")),
        "a shape of its own in another project"
    );
}

/// Three linked copies of a 20 × 10 path rectangle: `i1` as drawn at
/// (0, 0), `i2` turned 90° and moved to (100, 0), `i3` mirrored across Y
/// and moved up 50.
fn three_linked() -> App {
    let mut app = Harness::from_project(App::new_project().unwrap()).app;
    app.run(Command::AddShapes(vec![NewShape {
        name: "bar".to_owned(),
        shape: None,
        profiles: vec![Polyline::rect(Point::new(0.0, 0.0), 20.0, 10.0)],
        transform: Transform::IDENTITY,
        construction: false,
        group: None,
    }]))
    .unwrap();
    app.run(Command::CopyInstances {
        ids: vec![id("i1")],
        placements: vec![
            Transform::rotate(std::f64::consts::FRAC_PI_2).then(Transform::translate(100.0, 0.0)),
            Transform::scale(-1.0, 1.0).then(Transform::translate(0.0, 50.0)),
        ],
        group: None,
        link: CopyLink::Linked,
    })
    .unwrap();
    app.select(Selection::Nothing);
    app
}

/// Types `text` into Properties' W or H for `ids`.
fn type_placement(
    app: &mut App,
    ids: &[InstanceId],
    field: Field,
    text: &str,
    uniform: bool,
) -> Result<String, CommandError> {
    let project = app.project().clone();
    let placement = properties::placement(&project, ids).unwrap();
    let edit = properties::parse(&placement, field, text, project.display_units, uniform)?;
    let command = properties::edit(&project, ids, edit)?;
    app.run(command)
}

/// Acceptance 158a: W typed for one of three linked copies scales all
/// three, each in its own frame about its own centre (the point the
/// typed W is made about), so each keeps its centre, its turn and its
/// mirror side; one undo step.
#[test]
fn a_width_typed_for_one_linked_copy_scales_every_copy() {
    let mut app = three_linked();
    let before = app.project().clone();
    let centres: Vec<Point> = ["i1", "i2", "i3"]
        .iter()
        .map(|i| centre(bounds_of(&before, &id(i))))
        .collect();
    // Evenly: 20 wide to 40, every copy twice the size.
    type_placement(&mut app, &[id("i1")], Field::W, "40", true).unwrap();
    let project = app.project();
    let sizes = |i: &str| {
        let b = bounds_of(project, &id(i));
        (b.width_mm(), b.height_mm())
    };
    let (w1, h1) = sizes("i1");
    assert_near(w1, 40.0, "i1 wide");
    assert_near(h1, 20.0, "i1 high");
    // Turned 90°, the copy's width is upright.
    let (w2, h2) = sizes("i2");
    assert_near(w2, 20.0, "i2 wide");
    assert_near(h2, 40.0, "i2 high");
    let (w3, h3) = sizes("i3");
    assert_near(w3, 40.0, "i3 wide");
    assert_near(h3, 20.0, "i3 high");
    for (i, was) in ["i1", "i2", "i3"].iter().zip(&centres) {
        let now = centre(bounds_of(project, &id(i)));
        assert_near(now.x, was.x, &format!("{i}'s centre x"));
        assert_near(now.y, was.y, &format!("{i}'s centre y"));
    }
    // Each keeps its turn and its mirror side.
    let turn = |p: &Project, i: &str| {
        let t = p
            .instances
            .iter()
            .find(|x| x.id == id(i))
            .unwrap()
            .transform;
        let [a, b, c, d, _, _] = t.coeffs();
        (b.atan2(a), a * d - b * c > 0.0)
    };
    for i in ["i2", "i3"] {
        let (was, was_up) = turn(&before, i);
        let (now, now_up) = turn(project, i);
        assert_near(now, was, &format!("{i}'s turn"));
        assert_eq!(now_up, was_up, "{i}'s mirror side");
    }
    assert!(app.undo().is_some());
    assert_eq!(app.project(), &before, "one undo step");

    // Unevenly: the copies stretch along their own width.
    type_placement(&mut app, &[id("i3")], Field::W, "30", false).unwrap();
    let project = app.project();
    let b2 = bounds_of(project, &id("i2"));
    assert_near(b2.width_mm(), 10.0, "i2 wide");
    assert_near(b2.height_mm(), 30.0, "i2 high: its own width");
    assert_near(bounds_of(project, &id("i1")).width_mm(), 30.0, "i1 wide");
    assert_near(bounds_of(project, &id("i1")).height_mm(), 10.0, "i1 high");
}

/// Acceptance 158a: a corner handle's drag (a scale about the opposite
/// corner) of one linked copy scales the others in their own frames,
/// each about its own counterpart of that corner.
#[test]
fn a_handle_scale_of_one_linked_copy_scales_every_copy() {
    let mut app = three_linked();
    let before = app.project().clone();
    // i1 lies from (0, 0) to (20, 10): ×1.5 about its bottom-left corner.
    let about = |at: Point, delta: Transform| {
        Transform::translate(-at.x, -at.y)
            .then(delta)
            .then(Transform::translate(at.x, at.y))
    };
    // The command's change is about the selection's centre, (10, 5); a
    // scale about (0, 0) is that and a move.
    let delta = about(Point::new(-10.0, -5.0), Transform::scale(1.5, 1.5));
    app.run(Command::TransformInstances {
        ids: vec![id("i1")],
        delta,
    })
    .unwrap();
    let project = app.project();
    let b1 = bounds_of(project, &id("i1"));
    assert_near(b1.min.x, 0.0, "i1's corner stays");
    assert_near(b1.max.x, 30.0, "i1 wide");
    // i2's counterpart of i1's (0, 0) is (100, 0), turned: it stays.
    let b2 = bounds_of(project, &id("i2"));
    assert_near(b2.max.x, 100.0, "i2's corner stays");
    assert_near(b2.min.y, 0.0, "i2's corner stays");
    assert_near(b2.height_mm(), 30.0, "i2 high");
    assert_near(b2.width_mm(), 15.0, "i2 wide");
    // i3's is (0, 50), mirrored.
    let b3 = bounds_of(project, &id("i3"));
    assert_near(b3.max.x, 0.0, "i3's corner stays");
    assert_near(b3.min.y, 50.0, "i3's corner stays");
    assert_near(b3.width_mm(), 30.0, "i3 wide");
    assert!(app.undo().is_some());
    assert_eq!(app.project(), &before);
}

/// Moving, turning and flipping a linked copy stay its own: the other
/// copies do not follow.
#[test]
fn moving_and_turning_a_linked_copy_stay_its_own() {
    let mut app = three_linked();
    let before = app.project().clone();
    for command in [
        Command::TransformInstances {
            ids: vec![id("i1")],
            delta: Transform::translate(5.0, 7.0),
        },
        Command::RotateInstances {
            ids: vec![id("i1")],
            angle_deg: 30.0,
        },
        Command::FlipInstances {
            ids: vec![id("i1")],
            flip: dc_app::arrange::Flip::Horizontal,
        },
    ] {
        app.run(command.clone()).unwrap();
        for other in ["i2", "i3"] {
            assert_eq!(
                bounds_of(app.project(), &id(other)),
                bounds_of(&before, &id(other)),
                "{command:?} leaves {other}"
            );
        }
    }
}

/// A locked linked copy holds a resize back, and is named.
#[test]
fn a_locked_linked_copy_holds_back_a_resize() {
    let mut app = three_linked();
    app.run(Command::SetInstanceFlags {
        ids: vec![id("i3")],
        visible: None,
        locked: Some(true),
    })
    .unwrap();
    let before = app.project().clone();
    let refused = type_placement(&mut app, &[id("i1")], Field::W, "40", true).unwrap_err();
    assert!(
        matches!(&refused, CommandError::Locked { names } if names == &["bar (3)".to_owned()]),
        "{refused:?}"
    );
    assert_eq!(app.project(), &before);
}

/// Acceptance 158a (phase 5, capability 84, amended): a stretch of a
/// linked rectangle that keeps its sizes stretches every copy, each about
/// its own centre, in one undo step.
#[test]
fn a_stretch_of_a_linked_rectangle_stretches_every_copy() {
    let mut app = Harness::from_project(App::new_project().unwrap()).app;
    let rectangle = dc_project::Shape::Rectangle {
        width_mm: 20.0,
        height_mm: 10.0,
        corner: dc_project::Corner::Square,
    };
    let profiles = rectangle
        .outline(app.project().flatten_tolerance_mm)
        .unwrap()
        .unwrap();
    app.run(Command::AddShapes(vec![NewShape {
        name: "plate".to_owned(),
        shape: Some(rectangle),
        profiles,
        transform: Transform::translate(30.0, 30.0),
        construction: false,
        group: None,
    }]))
    .unwrap();
    app.run(Command::CopyInstances {
        ids: vec![id("i1")],
        placements: vec![
            Transform::translate(50.0, 0.0),
            Transform::translate(0.0, 50.0),
        ],
        group: None,
        link: CopyLink::Linked,
    })
    .unwrap();
    let before = app.project().clone();
    type_placement(&mut app, &[id("i2")], Field::W, "40", false).unwrap();
    let project = app.project();
    let definition = &project.definitions[&definition_of(project, &id("i1"))];
    assert_eq!(
        definition.shape,
        Some(dc_project::Shape::Rectangle {
            width_mm: 40.0,
            height_mm: 10.0,
            corner: dc_project::Corner::Square,
        }),
        "the sizes they share"
    );
    for i in ["i1", "i2", "i3"] {
        assert_eq!(definition_of(project, &id(i)), definition.id, "{i} linked");
        let (was, now) = (bounds_of(&before, &id(i)), bounds_of(project, &id(i)));
        assert_near(now.width_mm(), 40.0, &format!("{i} wide"));
        assert_near(centre(now).x, centre(was).x, &format!("{i}'s centre"));
        assert_near(centre(now).y, centre(was).y, &format!("{i}'s centre"));
    }
    assert!(app.undo().is_some());
    assert_eq!(app.project(), &before, "one undo step");
}

/// Two linked copies of the square: `i1` and its duplicate `i2`, both
/// cut by `o1` and `o2`, in `o7`'s boundary, with two tabs each.
fn linked_square() -> App {
    let mut app = app_on(cut_square(), CopyLink::Linked);
    app.run(Command::DuplicateInstances {
        ids: vec![id("i1")],
        link: CopyLink::Linked,
    })
    .unwrap();
    app.select(Selection::Nothing);
    app
}

/// Acceptance 158a: adding one linked copy to an operation's targets
/// adds every copy, and removing one removes every copy, however it is
/// done: the targets row's Add selection and the Design Tree's Remove
/// from, a new operation from the selection, an Inlay's boundary, and
/// target editing, whose draft shows the copies as they are taken.
#[test]
fn adding_or_removing_one_linked_copy_as_a_target_takes_every_copy() {
    let mut app = linked_square();
    let before = app.project().clone();

    // Removed from the Pocket from the Design Tree: both go.
    let pocket = operation(app.project(), "o2").clone();
    let command = tree::target_command(app.project(), &pocket, MenuItem::RemoveFrom, &[id("i2")])
        .unwrap()
        .unwrap();
    app.run(command).unwrap();
    assert!(targets_of(app.project(), "o2").is_empty(), "both left");
    assert!(app.undo().is_some());
    assert_eq!(app.project(), &before, "one undo step");

    // Added to the Pocket again by Add selection, after it lost both.
    let mut pocket = sample_pocket();
    pocket.targets = Vec::new();
    app.run(Command::UpdateOperation(Operation::Pocket(pocket.clone())))
        .unwrap();
    assert!(targets_of(app.project(), "o2").is_empty());
    let command = targets::add(operation(app.project(), "o2"), &[id("i1")])
        .unwrap()
        .unwrap();
    app.run(command).unwrap();
    assert_eq!(targets_of(app.project(), "o2"), [id("i1"), id("i2")]);

    // A new operation made from the selection cuts both.
    let mut engrave = dc_project::test_support::sample_engrave();
    engrave.id = op("o9");
    engrave.targets = vec![id("i2")];
    app.run(Command::AddOperation(Operation::Engrave(engrave)))
        .unwrap();
    let mut new_targets = targets_of(app.project(), "o9");
    new_targets.sort();
    assert_eq!(new_targets, [id("i1"), id("i2")]);

    // Out of the Inlay's boundary: both.
    let Operation::Inlay(mut inlay) = operation(app.project(), "o7").clone() else {
        unreachable!()
    };
    inlay.boundary.retain(|b| *b != id("i1"));
    app.run(Command::UpdateOperation(Operation::Inlay(inlay)))
        .unwrap();
    assert!(boundary_of(app.project(), "o7").is_empty());

    // Target editing: a click on one takes both out, and in again.
    assert!(app.edit_targets(&op("o1")));
    app.toggle_target(&id("i1"));
    assert!(
        app.target_editing().unwrap().targets().is_empty(),
        "the draft shows both gone"
    );
    app.toggle_target(&id("i2"));
    let mut draft = app.target_editing().unwrap().targets().to_vec();
    draft.sort();
    assert_eq!(draft, [id("i1"), id("i2")], "and both back");
    app.box_targets(&[id("i1")], true);
    assert!(app.target_editing().unwrap().targets().is_empty());
    app.commit_targets().unwrap();
    assert!(targets_of(app.project(), "o1").is_empty());
}

/// Acceptance 158a: a tab placed, moved, resized and deleted on one
/// linked copy is so on every copy, at the same point of its outline.
#[test]
fn a_tab_placed_moved_and_deleted_on_one_linked_copy_is_so_on_every_copy() {
    let mut app = linked_square();
    let added = PlacedTab {
        id: TabId::new("tab9"),
        instance: id("i2"),
        ..sample_tab("tab9", 0.0, 15.0)
    };
    let before = app.project().clone();
    app.run(Command::AddTab(added.clone())).unwrap();
    let project = app.project();
    assert_eq!(tabs_on(project, &id("i1")).len(), 3);
    assert_same_tabs(
        &tabs_on(project, &id("i1")),
        &tabs_on(project, &id("i2")),
        "added",
    );
    assert!(app.undo().is_some());
    assert_eq!(app.project(), &before, "one undo step");
    app.redo().unwrap();

    app.run(Command::MoveTab {
        id: added.id.clone(),
        x_mm: 0.0,
        y_mm: 20.0,
    })
    .unwrap();
    let project = app.project();
    assert!(
        tabs_on(project, &id("i1"))
            .iter()
            .any(|t| (t.x_mm - 0.0).abs() < 1e-9 && (t.y_mm - 20.0).abs() < 1e-9),
        "moved on the other copy"
    );
    assert_same_tabs(
        &tabs_on(project, &id("i1")),
        &tabs_on(project, &id("i2")),
        "moved",
    );

    let widened = PlacedTab {
        width_mm: 9.0,
        shape: TabShape::Smooth,
        ..app
            .project()
            .tabs
            .iter()
            .find(|t| t.id == added.id)
            .unwrap()
            .clone()
    };
    app.run(Command::UpdateTab(widened)).unwrap();
    assert_same_tabs(
        &tabs_on(app.project(), &id("i1")),
        &tabs_on(app.project(), &id("i2")),
        "resized",
    );

    app.run(Command::DeleteTabs(vec![added.id.clone()]))
        .unwrap();
    let project = app.project();
    assert_eq!(tabs_on(project, &id("i1")).len(), 2, "deleted on both");
    assert_same_tabs(
        &tabs_on(project, &id("i1")),
        &tabs_on(project, &id("i2")),
        "deleted",
    );
}

/// Acceptance 158a: Construction set on one linked copy marks every copy,
/// which leaves every operation, as one marked alone does.
#[test]
fn construction_on_one_linked_copy_marks_every_copy() {
    let mut app = linked_square();
    app.run(Command::SetConstruction {
        ids: vec![id("i2")],
        construction: true,
    })
    .unwrap();
    let project = app.project();
    assert!(project.instances.iter().all(|i| i.construction));
    for cut in ["o1", "o2"] {
        assert!(targets_of(project, cut).is_empty(), "{cut}");
    }
    assert!(boundary_of(project, "o7").is_empty());
    app.run(Command::SetConstruction {
        ids: vec![id("i1")],
        construction: false,
    })
    .unwrap();
    assert!(app.project().instances.iter().all(|i| !i.construction));
}

/// Acceptance 158a: Make Unique keeps the copy's operations and tabs;
/// from then on a change to the others leaves it.
#[test]
fn make_unique_keeps_its_cuts_and_then_changes_alone() {
    let mut app = linked_square();
    app.run(Command::MakeUnique(vec![id("i2")])).unwrap();
    let project = app.project();
    for cut in ["o1", "o2"] {
        assert!(targets_of(project, cut).contains(&id("i2")), "{cut}");
    }
    assert!(boundary_of(project, "o7").contains(&id("i2")));
    assert_eq!(tabs_on(project, &id("i2")).len(), 2);
    let kept = project.clone();
    // A tab on the other, and the other out of the Pocket: it stays.
    app.run(Command::AddTab(PlacedTab {
        instance: id("i1"),
        ..sample_tab("tab9", 0.0, 15.0)
    }))
    .unwrap();
    let command = targets::remove(operation(app.project(), "o2"), &[id("i1")])
        .unwrap()
        .unwrap();
    app.run(command).unwrap();
    let project = app.project();
    assert_eq!(tabs_on(project, &id("i2")), tabs_on(&kept, &id("i2")));
    assert_eq!(targets_of(project, "o2"), [id("i2")]);
}

/// Capability 127a: linked copies that already differ (one cut by the
/// Pocket, the other not; a tab on one only) open unchanged, and stay so
/// through a change of another kind; the next change to what cuts one
/// gives the other that one's operations, and the next tab change its
/// tabs.
#[test]
fn linked_copies_that_differ_open_unchanged_until_one_is_changed() {
    let mut project = cut_square();
    let mut copy = project.instances[0].clone();
    copy.id = id("i2");
    copy.name = "Rectangle 2".to_owned();
    copy.transform = Transform::translate(100.0, 10.0);
    project.instances.push(copy);
    // i1 alone is cut by the Pocket, i2 alone by the Profile; i1 alone
    // has tabs.
    for operation in &mut project.operations {
        if let Operation::Profile(o) = operation {
            o.targets = vec![id("i2")];
        }
    }
    let bytes = dc_project::save(&project).unwrap();
    let harness = Harness::open(bytes.as_bytes()).unwrap();
    let mut app = harness.app;
    let opened = app.project().clone();
    assert_eq!(targets_of(&opened, "o1"), [id("i2")]);
    assert_eq!(targets_of(&opened, "o2"), [id("i1")]);
    assert_eq!(tabs_on(&opened, &id("i2")).len(), 0);

    // A move is no change to what cuts them.
    app.run(Command::TransformInstances {
        ids: vec![id("i1")],
        delta: Transform::translate(0.0, 5.0),
    })
    .unwrap();
    assert_eq!(targets_of(app.project(), "o1"), [id("i2")]);
    assert_eq!(targets_of(app.project(), "o2"), [id("i1")]);

    // i1 into the Engrave: i2 takes i1's operations, all of them.
    let mut engrave = dc_project::test_support::sample_engrave();
    engrave.id = op("o9");
    engrave.targets = Vec::new();
    app.run(Command::AddOperation(Operation::Engrave(engrave)))
        .unwrap();
    let command = targets::add(operation(app.project(), "o9"), &[id("i1")])
        .unwrap()
        .unwrap();
    app.run(command).unwrap();
    let project = app.project();
    let mut o9 = targets_of(project, "o9");
    o9.sort();
    assert_eq!(o9, [id("i1"), id("i2")]);
    assert_eq!(targets_of(project, "o2"), [id("i1"), id("i2")]);
    assert!(
        !targets_of(project, "o1").contains(&id("i2")),
        "i1 was not cut by the Profile, so neither is i2: {:?}",
        targets_of(project, "o1")
    );
    assert_eq!(tabs_on(project, &id("i2")).len(), 0, "tabs not yet");

    // A tab moved on i1: i2 takes i1's tabs.
    app.run(Command::MoveTab {
        id: TabId::new("tab1"),
        x_mm: 20.0,
        y_mm: 0.0,
    })
    .unwrap();
    assert_same_tabs(
        &tabs_on(app.project(), &id("i1")),
        &tabs_on(app.project(), &id("i2")),
        "aligned",
    );
}

/// Capability 127a, amended 2026-12-02 (the maintainer: "Doing an
/// alt-copy should ignore the linked copies global setting and create a
/// linked copy"): the copy an Alt-drag leaves is a linked copy with
/// Linked Copies off, cut as its source is, with its tabs.
#[test]
fn an_alt_drag_makes_a_linked_copy_whatever_the_option() {
    let mut app = app_on(cut_square(), CopyLink::Own);
    app.run(Command::drag_copy(
        vec![id("i1")],
        Transform::translate(80.0, 0.0),
    ))
    .unwrap();
    let copy = app.selection().instances()[0].clone();
    let project = app.project();
    assert_eq!(
        definition_of(project, &copy),
        definition_of(project, &id("i1")),
        "linked"
    );
    assert!(targets_of(project, "o1").contains(&copy));
    assert_eq!(tabs_on(project, &copy).len(), 2);
    assert_eq!(app.prefs().copy_link, CopyLink::Own, "the option is left");
}

/// The bar's Linked Copies choice of `app`'s tool: whether it says
/// Linked.
fn bar_says_linked(app: &App) -> bool {
    let bar = app.tool_bar().expect("a tool bar");
    let choice = bar
        .choices
        .iter()
        .find(|c| c.label == "Linked Copies")
        .expect("the bar has Linked Copies");
    choice.options[choice.selected].label == "Linked"
}

/// Capability 127a, amended 2026-12-02 (the maintainer: "expose
/// linked-copy in the mirror and array properties so a user can disable
/// globally but can easily enable for an individual task"): the Array
/// and Mirror bars' choice starts at the option each time the tool is
/// armed, is for that array or mirror alone, and leaves the option as it
/// was.
#[test]
fn the_bars_linked_copies_choice_is_for_one_array_or_mirror() {
    use dc_app::tool::{Adjust, Event, NodeAction, ToolOption};
    use dc_app::{Tool, mirror::Quick};
    for tool in [Adjust::Array, Adjust::Mirror] {
        let mut app = app_on(cut_square(), CopyLink::Own);
        app.select(Selection::Instances(vec![id("i1")]));
        app.arm(Tool::Adjust(tool));
        assert!(
            !bar_says_linked(&app),
            "{tool:?}: starts at the option, off"
        );
        app.tool_event(Event::Option(ToolOption::LinkedCopies(true)));
        assert!(bar_says_linked(&app), "{tool:?}: Linked for this task");
        assert_eq!(
            app.prefs().copy_link,
            CopyLink::Own,
            "{tool:?}: the option is left"
        );
        let reply = match tool {
            Adjust::Array => app.tool_event(Event::Done),
            _ => app.tool_event(Event::Node(NodeAction::Mirror(Quick::Vertical))),
        };
        assert!(reply.ran.is_some(), "{tool:?}: {reply:?}");
        let made: Vec<InstanceId> = app
            .project()
            .instances
            .iter()
            .filter(|i| i.id != id("i1"))
            .map(|i| i.id.clone())
            .collect();
        assert!(!made.is_empty(), "{tool:?}");
        for copy in &made {
            assert_eq!(
                definition_of(app.project(), copy),
                definition_of(app.project(), &id("i1")),
                "{tool:?}: {copy} is linked"
            );
        }
        assert_eq!(app.prefs().copy_link, CopyLink::Own, "{tool:?}");
        // Armed again: the option's value.
        app.select(Selection::Instances(vec![id("i1")]));
        app.arm(Tool::Adjust(tool));
        assert!(!bar_says_linked(&app), "{tool:?}: back to the option");

        // And the other way: the option on, Independent for one task.
        let mut app = app_on(cut_square(), CopyLink::Linked);
        app.select(Selection::Instances(vec![id("i1")]));
        app.arm(Tool::Adjust(tool));
        assert!(bar_says_linked(&app), "{tool:?}: starts at the option, on");
        app.tool_event(Event::Option(ToolOption::LinkedCopies(false)));
        assert_eq!(app.prefs().copy_link, CopyLink::Linked, "{tool:?}");
        app.arm(Tool::Select);
        app.arm(Tool::Adjust(tool));
        assert!(bar_says_linked(&app), "{tool:?}: armed again, on");
    }
}
