// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Twins in the model and through the pipeline
//! (`docs/specs/phase-7/twins-and-through.md`, capabilities 188–194,
//! 199 and 200, acceptance 220–224 and 230, S33, S34; design addendum,
//! "Test plan", slice 48): copying each kind, the refused kinds, a
//! Through cut copied to the middle, the bottom twin against the top
//! mirrored by hand, edits followed, own fields kept apart, unlink,
//! delete, delete both and link, move refused, twins writing what
//! Duplicate and Move write, and a part of drawn shapes never left loose.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_geometry::{Point, Polyline, Transform};
use dc_job::sides::{SideEditError, move_to_side};
use dc_job::twins::{
    TwinError, add_twins, changes_on_link, copy_to_other_side, delete, delete_both, follow, link,
    unlink,
};
use dc_job::{Program, ProgramSplit};
use dc_project::test_support::{
    sample_bore, sample_drill, sample_engrave, sample_pocket, sample_project,
    sample_surface_finish, sample_surface_rough, sample_v_carve,
};
use dc_project::{
    DefinitionId, Depth, Face, FeatureDefinition, FeatureInstance, Flip, InstanceId, Operation,
    OperationId, PlacedTab, PostProcessorRef, Project, Side, Sides, Stock, TabId, TabShape,
};

use common::DATE;

const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

fn op(id: &str) -> OperationId {
    OperationId::new(id)
}

/// The plaque, 100 × 60 × 18 mm, two-sided left to right: the part
/// `i1` (50 × 30 at (10, 12)), the hole `i2` (r 4 at (22, 22)), the
/// pocket `i3` (24 × 12 at (30, 26)) and an open path `i4`.
fn plaque() -> Project {
    let mut project = sample_project();
    project.stock = Stock {
        width_mm: 100.0,
        height_mm: 60.0,
        thickness_mm: Some(18.0),
        sides: Sides::Two {
            flip: Flip::LeftToRight,
        },
    };
    project.operations.clear();
    project.definitions.clear();
    project.instances.clear();
    let open = Polyline::new(
        vec![
            dc_geometry::Vertex::new(66.0, 34.0, 0.0),
            dc_geometry::Vertex::new(84.0, 44.0, 0.0),
            dc_geometry::Vertex::new(74.0, 54.0, 0.0),
        ],
        false,
    );
    for (n, profile, at) in [
        (
            "1",
            Polyline::rect(Point::new(0.0, 0.0), 50.0, 30.0),
            (10.0, 12.0),
        ),
        (
            "2",
            Polyline::circle(Point::new(0.0, 0.0), 4.0),
            (22.0, 22.0),
        ),
        (
            "3",
            Polyline::rect(Point::new(0.0, 0.0), 24.0, 12.0),
            (30.0, 26.0),
        ),
        ("4", open, (0.0, 0.0)),
    ] {
        let definition = DefinitionId::new(format!("d{n}"));
        project.definitions.insert(
            definition.clone(),
            FeatureDefinition {
                id: definition.clone(),
                name: format!("Shape {n}"),
                shape: None,
                profiles: vec![profile],
                model: None,
            },
        );
        project.instances.push(FeatureInstance {
            id: InstanceId::new(format!("i{n}")),
            definition,
            transform: Transform::translate(at.0, at.1),
            name: format!("Shape {n}"),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: None,
            z_bottom_mm: None,
        });
    }
    project
}

/// The sample's Profile as `id`, of `target`, `depth`, no tab request.
fn profile(id: &str, target: &str, depth: Depth) -> dc_project::ProfileOp {
    let Some(Operation::Profile(mut p)) = sample_project().operations.into_iter().next() else {
        panic!("the sample starts with a Profile");
    };
    p.id = op(id);
    p.name = format!("Profile {id}");
    p.targets = vec![InstanceId::new(target)];
    p.depth = Some(depth);
    p.tabs = None;
    p
}

/// One operation of each kind that may have a twin, on the top side.
fn every_kind() -> Vec<Operation> {
    let mut pocket = sample_pocket();
    pocket.targets = vec![InstanceId::new("i3")];
    let mut drill = sample_drill();
    drill.targets = vec![InstanceId::new("i2")];
    let mut bore = sample_bore();
    bore.targets = vec![InstanceId::new("i2")];
    vec![
        Operation::Profile(profile("o1", "i1", Depth::Mm(5.0))),
        Operation::Pocket(pocket),
        Operation::Drill(drill),
        Operation::Bore(bore),
        Operation::SurfaceRough(sample_surface_rough()).with_id(op("o6")),
        Operation::SurfaceFinish(sample_surface_finish()).with_id(op("o7")),
    ]
}

fn with(mut project: Project, operations: Vec<Operation>) -> Project {
    project.operations = operations;
    project
}

fn get<'p>(project: &'p Project, id: &str) -> &'p Operation {
    project
        .operations
        .iter()
        .find(|o| o.id().as_str() == id)
        .unwrap_or_else(|| panic!("no {id}"))
}

/// Acceptance 220: for each kind that may have one, the twin is on the
/// other side, at the end of its list, with every shared field equal
/// (`twin_differs` silent) and its own as 190 says.
#[test]
fn copy_each_kind() {
    for original in every_kind() {
        let kind = original.kind();
        let id = original.id().clone();
        let project = with(plaque(), vec![original.clone()]);
        let (next, new) = copy_to_other_side(&project, &id, true).unwrap();
        let twin = get(&next, new.as_str());
        assert_eq!(twin.face(), Face::Bottom, "{kind}");
        assert_eq!(twin.name(), original.name(), "{kind}");
        assert_eq!(twin.twin(), Some(&id), "{kind}");
        assert_eq!(get(&next, id.as_str()).twin(), Some(&new), "{kind}");
        assert_eq!(
            next.operations.last().map(Operation::id),
            Some(&new),
            "{kind}"
        );
        let codes: Vec<&str> = dc_project::validate(&next)
            .iter()
            .map(dc_project::Problem::code)
            .filter(|c| c.starts_with("twin_"))
            .collect();
        assert_eq!(codes, Vec::<&str>::new(), "{kind}");
        // Copied again: one twin each.
        assert!(matches!(
            copy_to_other_side(&next, &id, true),
            Err(TwinError::Linked { .. })
        ));
        // Unlinked, it is a plain copy.
        let (plain, copy) = copy_to_other_side(&project, &id, false).unwrap();
        assert_eq!(get(&plain, copy.as_str()).twin(), None, "{kind}");
        assert_eq!(get(&plain, id.as_str()).twin(), None, "{kind}");
    }
}

#[test]
fn copy_refused_kinds() {
    let mut engrave = sample_engrave();
    engrave.targets = vec![InstanceId::new("i4")];
    let carve = sample_v_carve();
    for refused in [Operation::Engrave(engrave), Operation::VCarve(carve)] {
        let id = refused.id().clone();
        let project = with(plaque(), vec![refused]);
        let err = copy_to_other_side(&project, &id, true).unwrap_err();
        assert!(err.to_string().contains("mirror image"), "{err}");
    }
    // One side.
    let mut one = with(plaque(), every_kind());
    one.stock.sides = Sides::One;
    assert_eq!(
        copy_to_other_side(&one, &op("o1"), true).unwrap_err(),
        TwinError::OneSided
    );
}

/// Capability 195: *Copy to the other side* of a Through Profile makes
/// both To the middle, in its one step.
#[test]
fn copy_through_makes_middle() {
    let project = with(
        plaque(),
        vec![Operation::Profile(profile("o1", "i1", Depth::Through))],
    );
    let (next, new) = copy_to_other_side(&project, &op("o1"), true).unwrap();
    for id in ["o1", new.as_str()] {
        assert_eq!(get(&next, id).depth(), Some(Depth::Middle), "{id}");
    }
}

/// Left and Right of an open path swap, so the twin cuts the same
/// physical side of the line: the bottom twin's toolpath, seen in
/// project space, is the top one's within 1e-6 mm, as the hand-mirrored
/// drawing's would be.
#[test]
fn bottom_twin_matches_hand_mirror() {
    for side in [Side::Left, Side::Right] {
        let mut top = profile("o1", "i4", Depth::Mm(3.0));
        top.side = side;
        let project = with(plaque(), vec![Operation::Profile(top)]);
        let (next, new) = copy_to_other_side(&project, &op("o1"), true).unwrap();
        let Operation::Profile(twin) = get(&next, new.as_str()) else {
            panic!("a Profile");
        };
        assert_eq!(
            twin.side,
            if side == Side::Left {
                Side::Right
            } else {
                Side::Left
            }
        );
        // Each one generated alone, in project space.
        let made = |p: &Project, id: &str| {
            let run = dc_job::generate_operation(p, &op(id));
            assert!(run.findings.errors.is_empty(), "{:?}", run.findings.errors);
            let ops = dc_job::sides::in_project_space(p, &run.runs);
            ops.iter()
                .flat_map(|r| r.toolpath.moves.iter())
                .filter(|m| m.feed_mm_min.is_some())
                .map(|m| (m.to.x, m.to.y))
                .collect::<Vec<_>>()
        };
        let a = made(&next, "o1");
        let b = made(&next, new.as_str());
        assert!(!a.is_empty());
        // The same points of the stock are cut: every feed of one is
        // within 1e-6 mm of a feed of the other.
        for (x, y) in &b {
            assert!(
                a.iter()
                    .any(|(u, v)| (u - x).abs() <= 1e-6 && (v - y).abs() <= 1e-6),
                "{side:?}: ({x}, {y}) is not cut by the top twin"
            );
        }
    }
}

/// Capability 192, S33: an edit of a shared setting on either twin is
/// made to both by `follow`; an own setting stays apart.
#[test]
fn follow_edits_both() {
    let project = with(plaque(), every_kind());
    let mut paired = project.clone();
    for id in ["o1", "o2", "o3", "o5"] {
        paired = copy_to_other_side(&paired, &op(id), true).unwrap().0;
    }
    for id in ["o1", "o2", "o3", "o5"] {
        let twin = get(&paired, id).twin().unwrap().clone();
        // A shared setting, from either side.
        for (from, other) in [(op(id), twin.clone()), (twin.clone(), op(id))] {
            let mut after = paired.clone();
            let slot = after
                .operations
                .iter_mut()
                .find(|o| o.id() == &from)
                .unwrap();
            *slot = match slot.clone() {
                Operation::Profile(mut o) => {
                    o.safe_z_mm = 9.0;
                    Operation::Profile(o)
                }
                Operation::Pocket(mut o) => {
                    o.safe_z_mm = 9.0;
                    Operation::Pocket(o)
                }
                Operation::Drill(mut o) => {
                    o.safe_z_mm = 9.0;
                    Operation::Drill(o)
                }
                Operation::Bore(mut o) => {
                    o.safe_z_mm = 9.0;
                    Operation::Bore(o)
                }
                other => panic!("{}", other.kind()),
            };
            follow(&paired, &mut after);
            let Some(
                Operation::Profile(_)
                | Operation::Pocket(_)
                | Operation::Drill(_)
                | Operation::Bore(_),
            ) = after.operations.iter().find(|o| o.id() == &other)
            else {
                panic!("the twin");
            };
            let safe = |o: &Operation| match o {
                Operation::Profile(o) => o.safe_z_mm,
                Operation::Pocket(o) => o.safe_z_mm,
                Operation::Drill(o) => o.safe_z_mm,
                Operation::Bore(o) => o.safe_z_mm,
                _ => f64::NAN,
            };
            assert!(
                (safe(get(&after, other.as_str())) - 9.0).abs() < 1e-12,
                "{id}"
            );
        }
    }
}

#[test]
fn own_fields_stay_apart() {
    let project = with(plaque(), every_kind());
    let (paired, twin) = copy_to_other_side(&project, &op("o1"), true).unwrap();
    let mut after = paired.clone();
    let slot = after
        .operations
        .iter_mut()
        .find(|o| o.id().as_str() == "o1")
        .unwrap();
    *slot = match slot.clone() {
        Operation::Profile(mut o) => {
            o.name = "Renamed".into();
            o.enabled = false;
            o.tabs = Some(sample_project_tabs());
            Operation::Profile(o)
        }
        other => other,
    };
    follow(&paired, &mut after);
    let Operation::Profile(t) = get(&after, twin.as_str()) else {
        panic!("a Profile");
    };
    assert_eq!(t.name, "Profile o1");
    assert!(t.enabled);
    assert_eq!(t.tabs, None);
}

fn sample_project_tabs() -> dc_project::TabSpec {
    let Some(Operation::Profile(p)) = sample_project().operations.into_iter().next() else {
        panic!("a Profile");
    };
    p.tabs.unwrap()
}

/// Acceptance 222: unlink keeps both; delete leaves the other unlinked;
/// delete both; link makes two unlinked operations twins with the
/// invoked one's settings and counts what it changes; move is refused.
#[test]
fn unlink_delete_both_link() {
    let project = with(plaque(), every_kind());
    let (paired, twin) = copy_to_other_side(&project, &op("o1"), true).unwrap();
    let apart = unlink(&paired, &op("o1")).unwrap();
    assert_eq!(get(&apart, "o1").twin(), None);
    assert_eq!(get(&apart, twin.as_str()).twin(), None);
    assert_eq!(apart.operations.len(), paired.operations.len());

    let gone = delete(&paired, &op("o1")).unwrap();
    assert_eq!(get(&gone, twin.as_str()).twin(), None);
    let both = delete_both(&paired, &twin).unwrap();
    assert_eq!(both.operations.len(), project.operations.len() - 1);

    // Link again, after changing the bottom one's step-down.
    let mut drifted = apart.clone();
    if let Some(Operation::Profile(o)) = drifted.operations.iter_mut().find(|o| o.id() == &twin) {
        o.safe_z_mm = 7.0;
        o.step_down_mm = Some(1.0);
    }
    assert_eq!(
        changes_on_link(&drifted, &op("o1"), &twin).unwrap(),
        vec!["step_down_mm".to_owned(), "safe_z_mm".to_owned()]
    );
    let linked = link(&drifted, &op("o1"), &twin).unwrap();
    assert_eq!(get(&linked, "o1").twin(), Some(&twin));
    assert_eq!(get(&linked, twin.as_str()).twin(), Some(&op("o1")));
    assert_eq!(
        changes_on_link(&apart, &op("o1"), &twin).unwrap(),
        Vec::<String>::new()
    );
    // Refusals.
    assert!(matches!(
        link(&linked, &op("o1"), &twin),
        Err(TwinError::Linked { .. })
    ));
    assert!(matches!(
        link(&apart, &op("o1"), &op("o2")),
        Err(TwinError::SameSide { .. })
    ));
    assert!(matches!(
        move_to_side(&paired, &op("o1"), Face::Bottom),
        Err(SideEditError::Twinned { .. })
    ));
}

#[test]
fn add_twins_twins_the_surfaces() {
    let project = with(plaque(), every_kind());
    let (next, made) = add_twins(&project).unwrap();
    assert_eq!(made.len(), 2);
    for id in &made {
        assert!(matches!(
            get(&next, id.as_str()),
            Operation::SurfaceRough(_) | Operation::SurfaceFinish(_)
        ));
    }
}

/// Acceptance 224's 2.5D form: a pair made by *Copy to the other side*
/// writes, on all six post-processors, the programs of the same project
/// with the bottom one made by Duplicate and Move.
#[test]
fn twins_write_as_duplicate_and_move() {
    // 10 mm from each face: they overlap by 2 mm, and the bottom's tabs,
    // 12 mm high, stand 2 mm into the top's cut.
    let mut top = profile("o1", "i1", Depth::Mm(10.0));
    top.side = Side::Outside;
    let mut base = with(plaque(), vec![Operation::Profile(top)]);
    base.tabs = tabs(Face::Bottom, 12.0);
    let (twinned, new) = copy_to_other_side(&base, &op("o1"), true).unwrap();
    // By hand: a copy under the same id, moved, no twin.
    let mut by_hand = base.clone();
    let mut copy = get(&base, "o1").clone().with_id(new.clone());
    copy = copy.with_face(Face::Bottom);
    by_hand.operations.push(copy);
    let strip = |p: &Project| {
        let mut p = p.clone();
        for o in &mut p.operations {
            *o = o.clone().with_twin(None);
        }
        p
    };
    for post in POSTS {
        let (a, b) = (programs(&strip(&twinned), post), programs(&by_hand, post));
        assert_eq!(a.len(), b.len(), "{post}");
        for (x, y) in a.iter().zip(&b) {
            assert_eq!(x.text, y.text, "{post}");
        }
        // And with the link kept, the same programs.
        for (x, y) in programs(&twinned, post).iter().zip(&a) {
            assert_eq!(x.text, y.text, "{post}");
        }
    }
}

/// Four 6 mm tabs `height_mm` high on the part's outline, on `face`.
/// A tab on the second side holds only where it stands above the
/// first side's cut, so it is as high as that cut is deep.
fn tabs(face: Face, height_mm: f64) -> Vec<PlacedTab> {
    [(25.0, 0.0), (25.0, 30.0), (0.0, 15.0), (50.0, 15.0)]
        .iter()
        .enumerate()
        .map(|(k, (x_mm, y_mm))| PlacedTab {
            id: TabId::new(format!("tab{}{k}", if face == Face::Top { 1 } else { 2 })),
            instance: InstanceId::new("i1"),
            profile: 0,
            x_mm: *x_mm,
            y_mm: *y_mm,
            width_mm: 6.0,
            height_mm,
            shape: TabShape::Rect,
            holds_slug: Some(false),
            face,
        })
        .collect()
}

fn programs(project: &Project, post: &str) -> Vec<Program> {
    let mut project = project.clone();
    project.post_processor = PostProcessorRef::latest(post).expect("bundled");
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        !built.findings.has_errors(),
        "{post}: {:?}",
        built.findings.errors
    );
    built.programs
}

/// The errors `build` finds for `project`.
fn build_errors(project: &Project) -> Vec<String> {
    let built = dc_job::build(project, ProgramSplit::ProjectDefault, DATE);
    built
        .findings
        .errors
        .iter()
        .map(|f| f.message.clone())
        .collect()
}

/// Capability 200, S34, acceptance 230: a two-sided cut-out of a drawn
/// rectangle, an Outside Profile and its twin both To the middle, with
/// no tab, is refused on every export path; with tabs on either twin it
/// exports, its deepest Z the resolved depth.
#[test]
fn tabless_two_sided_cut_out_refused_on_every_path() {
    let top = profile("o1", "i1", Depth::Middle);
    let base = with(plaque(), vec![Operation::Profile(top)]);
    let (pair, _) = copy_to_other_side(&base, &op("o1"), true).unwrap();
    // The build the window and `dreamcarve export` both call.
    let errors = build_errors(&pair);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("would leave `Shape 1` loose")),
        "{errors:?}"
    );
    // The emitter called directly, whatever the caller checked.
    let generated: Vec<dc_job::EmitOp> = pair
        .operations
        .iter()
        .flat_map(|o| dc_job::generate_operation(&pair, o.id()).runs)
        .collect();
    let emitted = dc_gcode::emit_programs(&pair, &generated, ProgramSplit::ProjectDefault, DATE);
    assert!(
        matches!(emitted, Err(dc_gcode::ExportError::ShapeLoose { .. })),
        "{emitted:?}"
    );
    // With tabs on the bottom twin, it is held.
    let mut held = pair.clone();
    held.tabs = tabs(Face::Bottom, 12.0);
    assert_eq!(build_errors(&held), Vec::<String>::new());
}

/// A skin left by one side holds it all round; the same Leave from both
/// faces cuts it through, which the check sees.
#[test]
fn leave_holds_it() {
    let top = profile("o1", "i1", Depth::Leave { leave_mm: 0.5 });
    let mut pocket = sample_pocket();
    pocket.targets = vec![InstanceId::new("i3")];
    pocket.face = Face::Bottom;
    let project = with(
        plaque(),
        vec![Operation::Profile(top), Operation::Pocket(pocket)],
    );
    assert_eq!(build_errors(&project), Vec::<String>::new());
    let (both, _) = copy_to_other_side(&project, &op("o1"), false).unwrap();
    let errors = build_errors(&both);
    assert!(errors.iter().any(|e| e.contains("loose")), "{errors:?}");
}

/// A Through Profile on the top and a Pocket on the bottom: the top
/// frees the part before the turn.
#[test]
fn through_from_the_top_frees_it_before_the_turn() {
    let top = profile("o1", "i1", Depth::Through);
    let mut pocket = sample_pocket();
    pocket.targets = vec![InstanceId::new("i3")];
    pocket.face = Face::Bottom;
    let project = with(
        plaque(),
        vec![Operation::Profile(top), Operation::Pocket(pocket)],
    );
    let errors = build_errors(&project);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("`o1`") && e.contains("loose")),
        "{errors:?}"
    );
}

/// An island a Pocket clears round, from both faces, is a part too.
#[test]
fn pocket_island_is_a_part() {
    let mut project = plaque();
    // A ring: the part's outline with the pocket's rectangle as its hole.
    let ring = DefinitionId::new("d9");
    project.definitions.insert(
        ring.clone(),
        FeatureDefinition {
            id: ring.clone(),
            name: "Ring".into(),
            shape: None,
            profiles: vec![
                Polyline::rect(Point::new(0.0, 0.0), 50.0, 30.0),
                Polyline::rect(Point::new(13.0, 9.0), 24.0, 12.0),
            ],
            model: None,
        },
    );
    project.instances.push(FeatureInstance {
        id: InstanceId::new("i9"),
        definition: ring,
        transform: Transform::translate(10.0, 12.0),
        name: "Ring".into(),
        visible: true,
        locked: false,
        construction: false,
        group: None,
        z_top_mm: None,
        z_bottom_mm: None,
    });
    let mut pocket = sample_pocket();
    pocket.targets = vec![InstanceId::new("i9")];
    pocket.depth = Some(Depth::Middle);
    let project = with(project, vec![Operation::Pocket(pocket)]);
    let (pair, _) = copy_to_other_side(&project, &op("o2"), true).unwrap();
    let errors = build_errors(&pair);
    assert!(errors.iter().any(|e| e.contains("loose")), "{errors:?}");
}

/// One-sided, the same through Profile with no tabs exports as it did.
#[test]
fn one_sided_unchanged() {
    let mut project = with(
        plaque(),
        vec![Operation::Profile(profile("o1", "i1", Depth::Through))],
    );
    project.stock.sides = Sides::One;
    assert_eq!(build_errors(&project), Vec::<String>::new());
}

/// The named sabotage test of capability 200: drawn parts are asked by
/// `holding`. A change that leaves them out of the check, or asks only
/// models, fails here by name.
#[test]
fn drawn_parts_are_asked() {
    let top = profile("o1", "i1", Depth::Middle);
    let base = with(plaque(), vec![Operation::Profile(top)]);
    let (pair, twin) = copy_to_other_side(&base, &op("o1"), true).unwrap();
    let all = dc_cam::surface::holding(&pair).unwrap();
    let part = all
        .iter()
        .find(|h| h.instance.as_str() == "i1")
        .expect("the drawn rectangle is asked");
    assert_eq!(part.verdict, dc_cam::surface::Held::Loose);
    assert_eq!(part.freed_by.as_ref(), Some(&twin));
    assert_eq!(
        part.part,
        dc_cam::surface::Part::Shape {
            profile: Some(op("o1"))
        }
    );
    assert!(matches!(
        part.loose(&pair),
        Some(dc_cam::CamError::ShapeLoose { .. })
    ));
}
