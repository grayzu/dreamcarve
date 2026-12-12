// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Two-sided machining in the window's model, slice 27
//! (`docs/specs/phase-7/two-sided-design.md`, "Test plan → The window,
//! sides"; functional capabilities 155 to 157, 160 and 168; acceptance
//! 195 and 196): the Sides and the side an operation is on as commands,
//! each one undo step; the side shown; the Operations list and the Scene
//! of a side; the bottom side's toolpaths brought back to project space;
//! the camera that draws the stock turned over; and Program Details by
//! side. A project with one side is what it was throughout. What the
//! window draws of it is `dreamcarve-app`'s `tests/sides.rs`.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_app::export::{self, Options, Plan, Ready};
use dc_app::operations::{self, Kind};
use dc_app::test_support::{DATE, Harness};
use dc_app::viewport::camera::Pos;
use dc_app::{App, Command, CommandError, KeepsTwoSides, Scene, sides};
use dc_geometry::{Point, Rect};
use dc_job::EstimateConfig;
use dc_project::Depth;
use dc_project::{
    Face, Flip, InstanceId, ModelTab, Operation, OperationId, OriginXy, PlacedTab, Project, Sides,
    TabId, TabShape, Turn,
};

use common::{checked_projects, fixture, plaque, read};

const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];

fn op(id: &str) -> OperationId {
    OperationId::new(id)
}

fn two(flip: Flip) -> Command {
    Command::SetSides(Sides::Two { flip })
}

fn to_bottom(id: &str) -> Command {
    Command::MoveOperationToSide {
        id: op(id),
        side: Face::Bottom,
    }
}

/// The plaque cut from both faces: its *Square recess* Pocket (`op2`)
/// and its *Screw holes* Bore (`op3`) on the bottom side, the rest on
/// the top. The file lists `op3`, `op5`, `op1`, `op2`, `op4`.
fn two_sided_plaque(flip: Flip) -> Harness {
    let mut harness = Harness::from_project(plaque());
    harness.run(two(flip)).unwrap();
    harness.run(to_bottom("op2")).unwrap();
    harness.run(to_bottom("op3")).unwrap();
    harness
}

fn operation(project: &Project, id: &str) -> Operation {
    project
        .operations
        .iter()
        .find(|o| o.id().as_str() == id)
        .unwrap_or_else(|| panic!("no operation {id}"))
        .clone()
}

fn shown(app: &App) -> Vec<String> {
    operations::rows(app)
        .iter()
        .map(|row| row.id.as_str().to_owned())
        .collect()
}

/// Acceptance 195, first half, and capability 155: Sides is one undo
/// step each way, and a project switched to Two and back with nothing on
/// the bottom saves as it was, to the byte. The flip is a step of its
/// own, named for the flip.
#[test]
fn sides_are_one_undo_step_and_one_side_saves_what_it_saved() {
    let mut harness = Harness::from_project(plaque());
    let before = harness.save().unwrap();
    assert_eq!(harness.app.project().stock.sides, Sides::One);

    let label = harness.run(two(Flip::LeftToRight)).unwrap();
    assert_eq!(label, "Set two sides");
    assert_eq!(
        harness.app.project().stock.sides,
        Sides::Two {
            flip: Flip::LeftToRight
        }
    );
    assert_ne!(harness.save().unwrap(), before);

    let label = harness.run(two(Flip::FrontToBack)).unwrap();
    assert_eq!(label, "Turn the stock over front to back");
    assert_eq!(
        harness.app.project().stock.sides.flip(),
        Some(Flip::FrontToBack)
    );
    // The same again is no step.
    assert!(matches!(
        harness.run(two(Flip::FrontToBack)),
        Err(CommandError::NothingToDo)
    ));

    let label = harness.run(Command::SetSides(Sides::One)).unwrap();
    assert_eq!(label, "Set one side");
    assert_eq!(
        harness.save().unwrap(),
        before,
        "back to One saves as it was"
    );

    // Three steps back and three forward.
    assert_eq!(harness.app.undo().as_deref(), Some("Set one side"));
    assert_eq!(
        harness.app.project().stock.sides.flip(),
        Some(Flip::FrontToBack)
    );
    harness.app.undo().unwrap();
    assert_eq!(
        harness.app.project().stock.sides.flip(),
        Some(Flip::LeftToRight)
    );
    assert_eq!(harness.app.undo().as_deref(), Some("Set two sides"));
    assert_eq!(
        harness.save().unwrap(),
        before,
        "undone, it saves as it was"
    );
    assert_eq!(harness.app.redo().as_deref(), Some("Set two sides"));
    harness.app.redo().unwrap();
    harness.app.redo().unwrap();
    assert_eq!(harness.app.project().stock.sides, Sides::One);

    // The helpers the Stock step's rows call.
    let project = plaque();
    assert_eq!(sides::set_two(&project, false), None);
    assert_eq!(
        sides::set_two(&project, true),
        Some(two(sides::DEFAULT_FLIP))
    );
    assert_eq!(sides::set_flip(&project, Flip::FrontToBack), None);
    let turned = two(Flip::LeftToRight).apply(&project).unwrap();
    assert_eq!(sides::set_flip(&turned, Flip::LeftToRight), None);
    assert_eq!(
        sides::set_flip(&turned, Flip::FrontToBack),
        Some(two(Flip::FrontToBack))
    );
}

/// Acceptance 195, second half (as settled 2026-12-06): the switch back
/// to One is refused, with the reason, while the project has an
/// operation on the bottom side, a Profile's tab there, a tab on a
/// model, or a *Past the edge line* that is not 0; nothing is deleted,
/// and the Sides row says the reason beside *One*.
#[test]
fn one_is_refused_while_something_needs_two_sides() {
    let strings = dc_app::Strings::english();
    let base = two(Flip::LeftToRight).apply(&plaque()).unwrap();
    assert_eq!(sides::keeps_two_sides(&base), None);
    assert_eq!(sides::rows(&base, &strings).one_refused, None);

    let bottom_operation = to_bottom("op2").apply(&base).unwrap();
    let mut bottom_tab = base.clone();
    bottom_tab.tabs.push(PlacedTab {
        id: TabId::new("tab-b"),
        instance: InstanceId::new("i1"),
        profile: 0,
        x_mm: 20.0,
        y_mm: 0.0,
        width_mm: 8.0,
        height_mm: 3.0,
        shape: TabShape::Rect,
        holds_slug: None,
        face: Face::Bottom,
    });
    // The committed two-sided fixture has finishes with Past the edge
    // line 1 mm; with its bottom operations and its model tabs taken
    // away, that alone keeps it two-sided.
    let mut past_edge = common::load_dcv(
        &common::repo_root().join("crates/dc-project/tests/fixtures/dcv/v33/two-sided.dcv"),
    );
    past_edge.operations.retain(|o| o.face() == Face::Top);
    // With them at 0, its model tabs alone keep it two-sided.
    let mut model_tab = past_edge.clone();
    for op in &mut model_tab.operations {
        match op {
            dc_project::Operation::SurfaceRough(rough) => rough.past_edge_mm = 0.0,
            dc_project::Operation::SurfaceFinish(finish) => finish.past_edge_mm = 0.0,
            _ => {}
        }
    }
    past_edge.model_tabs.clear();

    let cases: [(&str, Project, KeepsTwoSides); 4] = [
        (
            "an operation on the bottom",
            bottom_operation,
            KeepsTwoSides::BottomOperation {
                name: "Square recess".into(),
            },
        ),
        ("a tab on the bottom", bottom_tab, KeepsTwoSides::BottomTab),
        ("a tab on a model", model_tab, KeepsTwoSides::ModelTab),
        (
            "a Past the edge line",
            past_edge,
            KeepsTwoSides::PastEdge {
                name: "Finish the top".into(),
            },
        ),
    ];
    for (what, project, kept) in cases {
        assert_eq!(
            sides::keeps_two_sides(&project),
            Some(kept.clone()),
            "{what}"
        );
        let refused = Command::SetSides(Sides::One).apply(&project);
        match refused {
            Err(CommandError::KeepsTwoSides(got)) => assert_eq!(got, kept, "{what}"),
            other => panic!("{what}: One was not refused: {other:?}"),
        }
        let said = sides::rows(&project, &strings)
            .one_refused
            .unwrap_or_else(|| panic!("{what}: the row gives no reason"));
        assert_eq!(said, kept.to_string(), "{what}");
        // The flip is still the user's to change.
        assert!(two(Flip::FrontToBack).apply(&project).is_ok(), "{what}");
    }
    // A drawn shape's two-sided tab does not keep it two-sided: back to
    // One it is a top Profile tab as high as it was thick
    // (twins-and-through capability 236).
    let mut drawn_tab = base.clone();
    drawn_tab.model_tabs.push(ModelTab {
        id: TabId::new("mt1"),
        instance: InstanceId::new("i1"),
        profile: 0,
        x_mm: 0.0,
        y_mm: 0.0,
        width_mm: 6.0,
        thickness_mm: 6.0,
        shape: dc_project::TabShape::Rect,
    });
    assert_eq!(sides::keeps_two_sides(&drawn_tab), None);
    let one = Command::SetSides(Sides::One).apply(&drawn_tab).unwrap();
    assert!(one.model_tabs.is_empty());
    let back = one.tabs.iter().find(|t| t.id.as_str() == "mt1").unwrap();
    assert_eq!((back.height_mm, back.face), (6.0, Face::Top));
    // A one-sided project has nothing to refuse and says nothing.
    let rows = sides::rows(&plaque(), &strings);
    assert_eq!(rows.one_refused, None);
    assert!(rows.notes.is_empty());
}

/// Capability 157: under **Turned over** one line says what must stay
/// put between the sides for the chosen work zero, and one that Z zero
/// is set again.
#[test]
fn the_stock_step_says_what_stays_put_for_the_work_zero() {
    let strings = dc_app::Strings::english();
    let base = two(Flip::LeftToRight).apply(&plaque()).unwrap();
    for (xy, begins) in [
        (OriginXy::Centre, "Work zero is on the flip line."),
        (
            OriginXy::BottomLeft,
            "Work zero stays at the table's bottom-left corner.",
        ),
        (
            OriginXy::TopRight,
            "Work zero stays at the table's top-right corner.",
        ),
        (
            OriginXy::Custom {
                x_mm: 3.0,
                y_mm: 4.0,
            },
            "Work zero stays at the same point of the table.",
        ),
    ] {
        let mut project = base.clone();
        project.origin.xy = xy.clone();
        let notes = sides::rows(&project, &strings).notes;
        assert_eq!(notes.len(), 2, "{xy:?}");
        assert!(notes[0].starts_with(begins), "{xy:?}: {}", notes[0]);
        assert!(
            notes[0].ends_with("o not touch X and Y zero."),
            "{}",
            notes[0]
        );
        assert_eq!(notes[1], "Set Z zero again after turning.");
    }
}

/// Acceptance 195, last sentence, and capability 160: an operation moved
/// to the other side keeps every setting but its side, as one undo step
/// named for it; it is refused in a project with one side. A Profile
/// takes the tabs it alone cuts round with it, and leaves those another
/// Profile of its side also cuts round.
#[test]
fn an_operation_moved_to_the_other_side_keeps_its_settings() {
    let mut harness = Harness::from_project(plaque());
    assert!(matches!(
        harness.run(to_bottom("op2")),
        Err(CommandError::OneSided)
    ));
    assert_eq!(sides::move_over(harness.app.project(), &op("op2")), None);
    harness.run(two(Flip::LeftToRight)).unwrap();

    for id in ["op1", "op2", "op3", "op4", "op5"] {
        let before = operation(harness.app.project(), id);
        let (command, side) = sides::move_over(harness.app.project(), &op(id)).unwrap();
        assert_eq!(side, Face::Bottom);
        let label = harness.run(command).unwrap();
        assert_eq!(
            label,
            format!("Move “{}” to the bottom side", before.name()),
            "{id}"
        );
        let after = operation(harness.app.project(), id);
        assert_eq!(after.face(), Face::Bottom);
        assert_eq!(after.clone().with_face(Face::Top), before, "{id}: settings");
        // The same side again is no step.
        assert!(matches!(
            harness.run(to_bottom(id)),
            Err(CommandError::NothingToDo)
        ));
        assert!(harness.app.undo().is_some());
        assert_eq!(operation(harness.app.project(), id), before, "{id}: undone");
        assert!(harness.app.redo().is_some());
        assert_eq!(operation(harness.app.project(), id), after, "{id}: redone");
        let (back, side) = sides::move_over(harness.app.project(), &op(id)).unwrap();
        assert_eq!(side, Face::Top);
        let label = harness.run(back).unwrap();
        assert_eq!(label, format!("Move “{}” to the top side", before.name()));
        assert_eq!(operation(harness.app.project(), id), before, "{id}: back");
    }
    assert!(matches!(
        harness.run(to_bottom("nope")),
        Err(CommandError::UnknownOperation { .. })
    ));

    // The Cut out Profile's tabs are the shape's in a two-sided project
    // (twins-and-through capability 235): placed, and the Profile moved
    // to the other side, they stay where they are, the shape's.
    harness.app.place_tabs(&op("op4")).unwrap();
    let placed = harness.app.project().model_tabs.clone();
    assert_eq!(placed.len(), 4);
    assert!(harness.app.project().tabs.is_empty());
    harness.run(to_bottom("op4")).unwrap();
    assert_eq!(harness.app.project().model_tabs, placed);
}

/// Capabilities 156 and 160: the side shown is session state, one for
/// the whole window; the list is that side's operations in their order;
/// a new operation is on it; the editor closes on an operation of the
/// other side and opening one brings its side; reordering a side's rows
/// leaves the other side's alone. None of it is an undo step or saved.
#[test]
fn the_list_and_a_new_operation_are_the_side_shown() {
    let mut harness = two_sided_plaque(Flip::LeftToRight);
    let saved = harness.save().unwrap();
    let steps = harness.app.history().undo_labels().count();
    assert_eq!(harness.app.face(), Face::Top);
    assert_eq!(shown(&harness.app), ["op5", "op1", "op4"]);

    harness.app.edit(Some(op("op1")));
    harness.app.set_face(Face::Bottom);
    assert_eq!(harness.app.face(), Face::Bottom);
    assert_eq!(shown(&harness.app), ["op3", "op2"]);
    assert_eq!(
        harness.app.editing(),
        None,
        "the editor shows no other side"
    );
    assert_eq!(
        harness.save().unwrap(),
        saved,
        "the side shown is not saved"
    );
    assert_eq!(
        harness.app.history().undo_labels().count(),
        steps,
        "nor an undo step"
    );

    // Each row keeps the colour of its place in the whole list, and
    // offers the other side.
    let rows = operations::rows(&harness.app);
    assert_eq!(rows.iter().map(|r| r.position).collect::<Vec<_>>(), [0, 3]);
    assert_eq!(
        rows.iter().map(|r| r.colour).collect::<Vec<_>>(),
        [operations::colour_at(0), operations::colour_at(3)]
    );
    assert!(rows.iter().all(|r| r.other_side == Some(Face::Top)));

    // A new operation is on the side shown.
    let project = harness.app.project().clone();
    let strings = harness.app.strings().clone();
    let add = operations::add_on(
        &project,
        &strings,
        Kind::Pocket,
        &[InstanceId::new("i4")],
        &[],
        harness.app.face(),
    )
    .unwrap();
    harness.run(add).unwrap();
    let new = harness.app.project().operations.last().unwrap().clone();
    assert_eq!(new.face(), Face::Bottom);
    assert_eq!(harness.app.editing(), Some(new.id()));
    assert_eq!(shown(&harness.app).len(), 3);
    // `add` itself, with no side said, is the top's as it always was.
    let top = operations::add(
        &project,
        &strings,
        Kind::Pocket,
        &[InstanceId::new("i4")],
        &[],
    );
    let Some(Command::AddOperation(top)) = top else {
        panic!("a Pocket is offered")
    };
    assert_eq!(top.face(), Face::Top);

    // Reordering the bottom's rows: the new Pocket to the first row.
    let rows = operations::rows(&harness.app);
    let command = operations::reorder_shown(harness.app.project(), &rows, new.id(), 0).unwrap();
    harness.run(command).unwrap();
    assert_eq!(shown(&harness.app), [new.id().as_str(), "op3", "op2"]);
    harness.app.set_face(Face::Top);
    assert_eq!(
        shown(&harness.app),
        ["op5", "op1", "op4"],
        "the top's order"
    );

    // Opening an operation of the other side brings its side.
    harness.app.edit(Some(op("op3")));
    assert_eq!(harness.app.face(), Face::Bottom);
    assert_eq!(harness.app.editing(), Some(&op("op3")));
    // Moved to the top, it leaves the list shown and the editor.
    let (command, _) = sides::move_over(harness.app.project(), &op("op3")).unwrap();
    harness.run(command).unwrap();
    assert_eq!(harness.app.face(), Face::Bottom);
    assert_eq!(harness.app.editing(), None);
    assert!(!shown(&harness.app).contains(&"op3".to_owned()));

    // Back to one side there is only the top.
    harness.app.set_face(Face::Top);
    let mut one = Harness::from_project(plaque());
    one.app.set_face(Face::Bottom);
    assert_eq!(one.app.face(), Face::Top);
    // And undoing Sides while the bottom is shown shows the top.
    let mut undone = Harness::from_project(plaque());
    undone.run(two(Flip::LeftToRight)).unwrap();
    undone.app.set_face(Face::Bottom);
    assert_eq!(undone.app.face(), Face::Bottom);
    undone.app.undo().unwrap();
    assert_eq!(undone.app.face(), Face::Top);
    assert_eq!(undone.app.view().camera.turned, None);
    // Another project is looked at from its top, two-sided or not.
    undone.app.redo().unwrap();
    undone.app.set_face(Face::Bottom);
    let two_sided = undone.app.project().clone();
    undone.app.reset(two_sided);
    assert_eq!(undone.app.face(), Face::Top);
    assert_eq!(undone.app.view().camera.turned, None);
    assert_eq!(undone.app.scene().face(), Face::Top);
}

/// "A one-sided project's window must be unchanged": for every checked
/// project the repository has, all one-sided, the Scene of either side
/// is the Scene there always was, the list is every operation, no row
/// offers another side, no switch and no chip is shown, the camera is
/// not turned, the Stock step's summary is what it was, and the
/// programs are headed as they were (by board with an Inlay, not at all
/// without).
#[test]
fn a_one_sided_project_is_shown_as_it_was() {
    let options = Options::new(DATE, EstimateConfig::default());
    for (name, path) in checked_projects() {
        let name = &name;
        let mut harness = Harness::from_project(common::load_dcv(&path));
        let project = harness.app.project().clone();
        assert!(!project.stock.sides.is_two(), "{name} is one-sided");
        assert!(!sides::switched(&project), "{name}");
        harness.app.set_face(Face::Bottom);
        assert_eq!(harness.app.face(), Face::Top, "{name}");
        assert_eq!(sides::chip(&harness.app), None, "{name}");
        assert_eq!(harness.app.view().camera.turned, None, "{name}");
        assert_eq!(harness.app.scene().face(), Face::Top);
        assert!(harness.app.scene().turn().is_none());

        harness.generate();
        let generation = harness.app.generation();
        let top = Scene::build(&project, generation, 1);
        let bottom = Scene::build_on(&project, generation, 1, Face::Bottom);
        assert_eq!(top, bottom, "{name}: one Scene");
        for model in top.models() {
            assert_eq!(model.picture, model.model, "{name}");
            assert_eq!(model.picture_key, model.key, "{name}");
        }
        assert_eq!(
            top.operations().len(),
            project.operations.iter().filter(|o| o.enabled()).count(),
            "{name}"
        );
        assert_eq!(top.tabs().len(), project.tabs.len(), "{name}");
        let rows = operations::rows(&harness.app);
        assert_eq!(rows.len(), project.operations.len(), "{name}");
        for (at, row) in rows.iter().enumerate() {
            assert_eq!(row.position, at, "{name}");
            assert_eq!(row.other_side, None, "{name}");
        }
        let p = Point::new(12.5, 7.25);
        assert_eq!(sides::read_out(harness.app.scene(), p), p);
        assert_eq!(
            sides::origin_shown(&project, harness.app.scene()),
            project.origin.xy.point_mm(&project.stock)
        );
        assert_eq!(sides::flip_line(&project, harness.app.scene()), None);
        let session = dc_app::steps::Session::default();
        let summary = dc_app::steps::summary(&harness.app, &session, dc_app::steps::Step::Stock);
        assert!(!summary.contains("sides"), "{name}: {summary}");

        let Plan::Ready(ready) = export::plan(&harness.app, &options) else {
            continue;
        };
        assert_eq!(ready.by_setup, ready.by_board, "{name}");
        let setups = ready.setups();
        let mut board = None;
        let mut k = 0;
        for (at, (setup, summary)) in setups.iter().zip(&ready.programs).enumerate() {
            let program = &summary.program;
            assert_eq!(program.face, None, "{name}: no program names a side");
            assert_eq!(setup.turn, None, "{name}: no turn");
            let first = ready.by_board && board != Some(program.board);
            if first {
                board = Some(program.board);
                k = 0;
            }
            k += 1;
            let heading = first.then(|| dc_job::summary::board_heading(&project, program.board));
            assert_eq!(setup.heading, heading, "{name}: program {at}");
            let number = if ready.by_board { k } else { at + 1 };
            assert_eq!(setup.number, number, "{name}: program {at}");
        }
    }
}

/// The side's own frame, by the one formula.
fn turn_of(project: &Project) -> Turn {
    Turn::of(project).expect("a two-sided stock with a thickness")
}

/// Capability 156 and slice 26's note for this slice: on the bottom side
/// the Scene holds the bottom side's operations alone, and each of their
/// runs where it cuts in the stock as the project draws it: every move
/// of the generated toolpath, made in the bottom side's frame, at its
/// `dc_job::sides::to_project` in plan, with the Z it is cut at; the
/// marks read from that. On the top side it holds the top's, as
/// generated. For both flips.
#[test]
fn the_bottom_sides_toolpaths_are_drawn_where_they_cut() {
    for flip in FLIPS {
        let mut harness = two_sided_plaque(flip);
        harness.generate();
        assert!(
            harness
                .warnings()
                .iter()
                .all(|f| f.tier != dc_job::Tier::Error),
            "{flip:?}: {:?}",
            harness.warnings()
        );
        let project = harness.app.project().clone();
        let turn = turn_of(&project);
        let ids = |scene: &Scene| -> Vec<String> {
            scene
                .operations()
                .iter()
                .map(|o| o.id.as_str().to_owned())
                .collect()
        };
        assert_eq!(ids(harness.app.scene()), ["op5", "op1", "op4"]);
        for shown in harness.app.scene().operations() {
            let stored = harness.app.generation().result(&shown.id).unwrap();
            assert!(!stored.runs.is_empty());
            for (drawn, run) in shown.runs.iter().zip(&stored.runs) {
                assert_eq!(&drawn.run, run, "{flip:?}: the top's runs as generated");
            }
        }

        harness.app.set_face(Face::Bottom);
        let scene = harness.app.scene();
        assert_eq!(scene.face(), Face::Bottom);
        assert_eq!(scene.turn(), Some(&turn));
        assert_eq!(ids(scene), ["op3", "op2"]);
        for shown in scene.operations() {
            assert_eq!(
                shown.colour,
                operations::colour(&project, &shown.id).unwrap(),
                "its row's colour"
            );
            let stored = harness.app.generation().result(&shown.id).unwrap();
            assert_eq!(shown.runs.len(), stored.runs.len());
            assert!(!stored.runs.is_empty(), "{flip:?}: {} generated", shown.id);
            for (drawn, run) in shown.runs.iter().zip(&stored.runs) {
                assert_eq!(run.face, Face::Bottom);
                let back = dc_job::sides::to_project(&turn, &run.toolpath);
                assert_eq!(drawn.run.toolpath.moves.len(), run.toolpath.moves.len());
                let mut moved = false;
                for ((shown, back), cut) in drawn
                    .run
                    .toolpath
                    .moves
                    .iter()
                    .zip(&back.moves)
                    .zip(&run.toolpath.moves)
                {
                    assert_eq!(shown.kind, back.kind, "arcs swap their sense");
                    assert_eq!((shown.to.x, shown.to.y), (back.to.x, back.to.y));
                    assert_eq!(shown.to.z, cut.to.z, "Z as it is cut");
                    let at = turn.point(Point::new(cut.to.x, cut.to.y));
                    assert_eq!((shown.to.x, shown.to.y), (at.x, at.y));
                    moved |= (shown.to.x, shown.to.y) != (cut.to.x, cut.to.y);
                }
                assert!(moved, "{flip:?}: the mirror moved something");
                assert_eq!(
                    drawn.marks,
                    dc_job::preview::marks(&dc_job::preview::Run::from(&drawn.run)),
                    "the marks are the drawn run's"
                );
            }
        }
        // The Pocket's cuts lie inside its square as the project has it:
        // under the part (acceptance 205's picture).
        let square = scene
            .shape(&InstanceId::new("i4"))
            .and_then(|s| s.bounds)
            .unwrap();
        let pocket = scene.operation(&op("op2")).unwrap();
        let inside = |p: Point, r: Rect| {
            p.x >= r.min.x && p.x <= r.max.x && p.y >= r.min.y && p.y <= r.max.y
        };
        let mut cuts = 0;
        for run in pocket.runs.iter() {
            for mv in run
                .run
                .toolpath
                .moves
                .iter()
                .filter(|m| m.feed_mm_min.is_some())
            {
                assert!(
                    inside(Point::new(mv.to.x, mv.to.y), square),
                    "{flip:?}: a cut at {:?} outside {square:?}",
                    mv.to
                );
                cuts += 1;
            }
        }
        assert!(cuts > 0);
        // A click picks the cut where it is drawn.
        assert!(!pocket.cuts.is_empty());

        // The shapes are the project's own on either side: one thing.
        let top = Scene::build(&project, harness.app.generation(), 1);
        assert_eq!(scene.shapes(), top.shapes());
        assert_eq!(scene.bitmaps(), top.bitmaps());
    }
}

/// A drawn shape's tabs in a two-sided project are the shape's
/// (twins-and-through capability 235, amending 155): the Scene of either
/// side holds them, crossed by the Profiles of both sides that cut the
/// outline, where the project has them.
#[test]
fn a_sides_tabs_are_shown_on_their_side() {
    let mut harness = Harness::from_project(plaque());
    harness.run(two(Flip::LeftToRight)).unwrap();
    harness.app.place_tabs(&op("op4")).unwrap();
    assert_eq!(harness.app.scene().tabs().len(), 4);
    assert!(harness.app.scene().tabs().iter().all(|t| !t.hollow()));
    harness.app.set_face(Face::Bottom);
    assert_eq!(harness.app.scene().tabs().len(), 4);
    harness.run(to_bottom("op4")).unwrap();
    for face in [Face::Bottom, Face::Top] {
        harness.app.set_face(face);
        let tabs = harness.app.scene().tabs();
        assert_eq!(tabs.len(), 4);
        for tab in tabs {
            assert_eq!(tab.crossed_by, vec![op("op4")], "{face:?}");
        }
        // Where the project has them: tabs are in definition space.
        let project = harness.app.project();
        for (mark, tab) in tabs.iter().zip(&project.model_tabs) {
            let instance = common::instance_of(project, tab.instance.as_str());
            let want = instance.transform.apply(Point::new(tab.x_mm, tab.y_mm));
            common::assert_near(mark.at_mm, want, 1e-9, "a tab's place");
        }
    }
}

/// Acceptance 196 on the screen, for both flips and for work zero at
/// the centre and at each corner: on the bottom side a marked point of
/// the project is drawn where the stock turned over has it, the stock
/// lies on the same rectangle of the pane, the pointer reads back the
/// point it is over, a drag pans the way it is dragged, Fit frames the
/// same rectangle, the read-out is the machine's for that side, and the
/// origin mark stays at its corner of the screen.
#[test]
fn the_bottom_side_is_drawn_as_the_stock_lies_turned_over() {
    let origins = [
        OriginXy::Centre,
        OriginXy::BottomLeft,
        OriginXy::BottomRight,
        OriginXy::TopLeft,
        OriginXy::TopRight,
    ];
    for flip in FLIPS {
        for xy in &origins {
            let what = format!("{flip:?}, {xy:?}");
            let mut project = two(flip).apply(&plaque()).unwrap();
            project.origin.xy = xy.clone();
            let turn = turn_of(&project);
            let mut harness = Harness::from_project(project.clone());
            {
                let camera = &mut harness.app.view_mut().camera;
                camera.centre_mm = Point::new(61.0, 47.0);
                camera.px_per_mm = 4.0;
            }
            let top = harness.app.view().camera;
            assert_eq!(top.turned, None);
            let marked = Point::new(30.0, 20.0);
            let corners = [
                Point::new(0.0, 0.0),
                Point::new(project.stock.width_mm, project.stock.height_mm),
            ];
            let zero_on_top = top.to_screen(sides::origin_shown(&project, harness.app.scene()));

            harness.app.set_face(Face::Bottom);
            let bottom = harness.app.view().camera;
            assert_eq!(bottom.turned, Some(flip), "{what}");
            assert_eq!(bottom.px_per_mm, top.px_per_mm);
            let near = |a: Pos, b: Pos, what: &str| {
                assert!(a.distance_to(b) < 1e-9, "{what}: {a:?} against {b:?}");
            };
            // The marked point is drawn at its mirror image: where the
            // top side's camera would draw the turned point.
            near(
                bottom.to_screen(marked),
                top.to_screen(turn.point(marked)),
                &what,
            );
            assert!(bottom.to_screen(marked).distance_to(top.to_screen(marked)) > 1.0);
            // The stock is the same rectangle of the pane, its corners
            // changed places.
            near(
                bottom.to_screen(corners[0]),
                top.to_screen(turn.point(corners[0])),
                &what,
            );
            near(
                bottom.to_screen(corners[1]),
                top.to_screen(turn.point(corners[1])),
                &what,
            );
            // The pointer reads back what it is over.
            let s = Pos::new(123.0, 456.0);
            common::assert_near(
                bottom.to_world(bottom.to_screen(marked)),
                marked,
                1e-9,
                &what,
            );
            near(bottom.to_screen(bottom.to_world(s)), s, &what);
            // The read-out is the machine's for the side shown.
            let scene = harness.app.scene();
            assert_eq!(sides::read_out(scene, marked), turn.point(marked), "{what}");
            // Work zero is the same point of the table, so of the pane.
            let zero_on_bottom = bottom.to_screen(sides::origin_shown(&project, scene));
            near(
                zero_on_bottom,
                zero_on_top,
                &format!("{what}: the origin mark"),
            );
            // The flip line runs through the stock's centre.
            let (a, b) = sides::flip_line(&project, scene).unwrap();
            let middle = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            common::assert_near(turn.point(middle), middle, 1e-9, "the flip line is fixed");
            common::assert_near(turn.point(a), a, 1e-9, "the flip line is fixed");

            // A drag carries what is under the pointer with it.
            let mut panned = bottom;
            let under = panned.to_world(s);
            panned.pan(40.0, -25.0);
            near(
                panned.to_screen(under),
                Pos::new(s.x_px + 40.0, s.y_px - 25.0),
                &what,
            );
            // A zoom keeps the point under the pointer there.
            let mut zoomed = bottom;
            zoomed.zoom_about(s, 1.7);
            near(zoomed.to_screen(under), s, &what);
            // Fit, with room kept at the left, frames the stock in the
            // same rectangle of the pane on either side.
            let stock = Rect {
                min: corners[0],
                max: corners[1],
            };
            let insets = dc_app::viewport::camera::Insets {
                left_px: 200.0,
                top_px: 30.0,
                right_px: 10.0,
                bottom_px: 60.0,
            };
            let (mut fit_top, mut fit_bottom) = (top, bottom);
            fit_top.fit_inside(stock, insets);
            fit_bottom.fit_inside(stock, insets);
            assert_eq!(fit_top.px_per_mm, fit_bottom.px_per_mm);
            near(
                fit_bottom.to_screen(corners[0]),
                fit_top.to_screen(turn.point(corners[0])),
                &format!("{what}: fit"),
            );

            // Back to the top the camera is where it was.
            harness.app.set_face(Face::Top);
            let again = harness.app.view().camera;
            assert_eq!(again.turned, None);
            common::assert_near(again.centre_mm, top.centre_mm, 1e-9, &what);
        }
    }
}

/// `moving_a_shape_on_the_bottom_moves_it_on_the_top` (capability 156:
/// "a shape or model is still one thing"): a drag on the bottom side,
/// from one pane point to another, moves the shape under the pointer by
/// what the pointer moved, as the stock lies; back on the top side the
/// shape is where the turn puts that, and the command is the top's own.
#[test]
fn moving_a_shape_on_the_bottom_moves_it_on_the_top() {
    for flip in FLIPS {
        let mut harness = two_sided_plaque(flip);
        let project = harness.app.project().clone();
        let turn = turn_of(&project);
        let id = InstanceId::new("i4");
        let before = harness.app.scene().shape(&id).unwrap().bounds.unwrap();
        let centre = Point::new(
            (before.min.x + before.max.x) / 2.0,
            (before.min.y + before.max.y) / 2.0,
        );
        harness.app.set_face(Face::Bottom);
        let camera = harness.app.view().camera;
        let from = camera.to_screen(centre);
        let to = Pos::new(from.x_px + 36.0, from.y_px - 20.0);
        // What a drag makes of two pane points: a translation in
        // project space.
        let (a, b) = (camera.to_world(from), camera.to_world(to));
        let delta = dc_geometry::Transform::translate(b.x - a.x, b.y - a.y);
        harness
            .run(Command::TransformInstances {
                ids: vec![id.clone()],
                delta,
            })
            .unwrap();
        let moved = harness.app.scene().shape(&id).unwrap().bounds.unwrap();
        let moved_centre = Point::new(
            (moved.min.x + moved.max.x) / 2.0,
            (moved.min.y + moved.max.y) / 2.0,
        );
        // It followed the pointer on the bottom side's screen.
        let on_screen = camera.to_screen(moved_centre);
        assert!(on_screen.distance_to(to) < 1e-6, "{flip:?}: {on_screen:?}");
        // In the machine's frame for the bottom it moved as dragged:
        // 9 mm to the right and 5 mm up at 4 px/mm.
        let scale = camera.px_per_mm;
        let (was, is) = (turn.point(centre), turn.point(moved_centre));
        assert!((is.x - was.x - 36.0 / scale).abs() < 1e-9, "{flip:?}");
        assert!((is.y - was.y - 20.0 / scale).abs() < 1e-9, "{flip:?}");
        // On the top side it is the same shape, moved the mirrored way
        // along the flipped axis.
        harness.app.set_face(Face::Top);
        let top = harness.app.scene().shape(&id).unwrap().bounds.unwrap();
        assert_eq!(top, moved, "one shape on both sides");
        let (dx, dy) = (moved_centre.x - centre.x, moved_centre.y - centre.y);
        match flip {
            Flip::LeftToRight => assert!(dx < 0.0 && dy > 0.0, "{dx} {dy}"),
            Flip::FrontToBack => assert!(dx > 0.0 && dy < 0.0, "{dx} {dy}"),
        }
        // One undo step, as on the top.
        harness.app.undo().unwrap();
        assert_eq!(
            harness.app.scene().shape(&id).unwrap().bounds.unwrap(),
            before
        );
    }
}

fn ready(harness: &Harness) -> Ready {
    match export::plan(&harness.app, &Options::new(DATE, EstimateConfig::default())) {
        Plan::Ready(ready) => *ready,
        Plan::Waiting => panic!("the plan waits after generation finished"),
    }
}

/// `program_details_lists_the_turn` (capability 168): Program Details
/// lists the top side's programs under the top's heading, then the turn,
/// then the bottom's under theirs, each side counted from 1, whichever
/// side is shown; the export result's Files say the same, and every
/// line of the CLI's report is still in one part.
#[test]
fn program_details_lists_the_turn() {
    for flip in FLIPS {
        let mut harness = two_sided_plaque(flip);
        harness.generate();
        let ready = ready(&harness);
        assert!(ready.blocked().is_none(), "{:?}", ready.blocked());
        assert!(ready.by_setup && !ready.by_board);
        let project = harness.app.project().clone();
        let words = flip.describe();
        let turn = format!(
            "Turn the stock over, {words}, and put it back in the same place. Keep X and Y zero; set Z zero again."
        );
        let setups = ready.setups();
        assert_eq!(setups.len(), ready.programs.len());
        let faces: Vec<Option<Face>> = ready.programs.iter().map(|p| p.program.face).collect();
        let tops = faces.iter().filter(|f| **f == Some(Face::Top)).count();
        let bottoms = faces.iter().filter(|f| **f == Some(Face::Bottom)).count();
        assert!(tops > 0 && bottoms > 0, "{faces:?}");
        assert_eq!(tops + bottoms, faces.len());
        assert!(
            faces[..tops].iter().all(|f| *f == Some(Face::Top)),
            "top first"
        );

        let top = &setups[0];
        assert_eq!(top.turn, None);
        let heading = top.heading.as_deref().unwrap();
        assert!(
            heading.starts_with("Top side, the stock as set up, "),
            "{heading}"
        );
        let bottom = &setups[tops];
        assert_eq!(bottom.turn.as_deref(), Some(turn.as_str()));
        let heading = bottom.heading.as_deref().unwrap();
        assert!(
            heading.starts_with(&format!("Bottom side, the stock turned over {words}, ")),
            "{heading}"
        );
        for (at, setup) in setups.iter().enumerate() {
            let number = if at < tops { at + 1 } else { at - tops + 1 };
            assert_eq!(setup.number, number, "counted within its side");
            if at != 0 && at != tops {
                assert_eq!((setup.turn.as_ref(), setup.heading.as_ref()), (None, None));
            }
        }
        // The names are the sides'.
        let names = ready.names("plaque");
        assert!(names[0].starts_with("plaque-top-1-"), "{names:?}");
        assert!(names[tops].starts_with("plaque-bottom-1-"), "{names:?}");
        // Whichever side is shown.
        harness.app.set_face(Face::Bottom);
        assert_eq!(self::ready(&harness).setups(), setups);

        // The result's Files: the same headings, the turn its own text.
        let strings = harness.app.strings().clone();
        let result = ready.result(&names, std::path::Path::new("out"), &strings);
        let rows = &result.files.rows;
        assert_eq!(rows[0].board, setups[0].heading);
        assert_eq!(rows[0].turn, None);
        assert_eq!(rows[tops].board, setups[tops].heading);
        assert_eq!(rows[tops].turn.as_deref(), Some(turn.as_str()));
        assert_eq!(rows[tops].number, 1);
        // Each line of the CLI's report is in one part, once.
        let programs: Vec<dc_job::Program> =
            ready.programs.iter().map(|p| p.program.clone()).collect();
        let estimates =
            dc_job::summary::Estimates::new(&project, &programs, EstimateConfig::default());
        let generated: Vec<dc_job::EmitOp> = harness
            .app
            .generation()
            .current_runs()
            .expect("every operation is generated");
        let written = dc_job::report::Written {
            programs: &programs,
            outputs: &names,
            split: ready.options.split,
            generated: &generated,
            preview: None,
            switched: &[],
        };
        let lines = dc_job::report::export_report_lines(&project, &written, &estimates);
        let parts = result.parts();
        let all: Vec<&String> = parts.iter().flat_map(|(_, texts)| texts).collect();
        for line in &lines {
            let text = line.text.trim();
            assert!(
                all.iter().any(|t| t.as_str() == text),
                "the report's line is in no part: {text}"
            );
        }
        assert_eq!(
            all.iter().filter(|t| t.as_str() == turn).count(),
            1,
            "the turn is said once"
        );
    }
}

/// Slice 26's note for this slice: the headings of a two-sided project
/// with an Inlay. The Inlay's female is cut from a side and headed as
/// that side's female board; its male board has no side and is headed
/// as the male board, after both sides, with no turn before it.
#[test]
fn program_details_heads_an_inlay_by_side_and_board() {
    let mut harness = Harness::open(&read(&fixture("dc.dcv"))).unwrap();
    harness.run(two(Flip::LeftToRight)).unwrap();
    let inlay = harness
        .app
        .project()
        .operations
        .iter()
        .find(|o| matches!(o, Operation::Inlay(_)))
        .expect("the fixture has an Inlay")
        .id()
        .clone();
    // Top: the Inlay on the top side.
    harness.generate();
    let top = ready(&harness);
    assert!(top.blocked().is_none(), "{:?}", top.blocked());
    assert!(top.by_setup && top.by_board);
    let headings = |ready: &Ready| -> Vec<(Option<Face>, dc_project::Board, String, bool)> {
        ready
            .setups()
            .into_iter()
            .zip(&ready.programs)
            .filter_map(|(setup, summary)| {
                let turn = setup.turn.is_some();
                setup
                    .heading
                    .map(|h| (summary.program.face, summary.program.board, h, turn))
            })
            .collect()
    };
    let on_top = headings(&top);
    assert_eq!(on_top.len(), 2, "{on_top:?}");
    assert_eq!(on_top[0].0, Some(Face::Top));
    assert!(
        on_top[0]
            .2
            .starts_with("Top side, female board, the stock as set up, "),
        "{}",
        on_top[0].2
    );
    assert!(!on_top[0].3);
    assert_eq!((on_top[1].0, on_top[1].1), (None, dc_project::Board::Male));
    assert!(on_top[1].2.starts_with("Male board"), "{}", on_top[1].2);
    assert!(!on_top[1].3, "no turn before the male board");

    // Bottom: the Inlay moved to the bottom side.
    harness
        .run(Command::MoveOperationToSide {
            id: inlay,
            side: Face::Bottom,
        })
        .unwrap();
    harness.generate();
    let bottom = ready(&harness);
    assert!(bottom.blocked().is_none(), "{:?}", bottom.blocked());
    let on_bottom = headings(&bottom);
    assert_eq!(on_bottom.len(), 2, "{on_bottom:?}");
    assert_eq!(on_bottom[0].0, Some(Face::Bottom));
    assert!(
        on_bottom[0]
            .2
            .starts_with("Bottom side, female board, the stock turned over left to right, "),
        "{}",
        on_bottom[0].2
    );
    assert!(on_bottom[0].3, "the turn is before the bottom side");
    assert_eq!(on_bottom[1].0, None);
    assert!(
        on_bottom[1].2.starts_with("Male board"),
        "{}",
        on_bottom[1].2
    );
    assert!(!on_bottom[1].3);
    // Each setup counts from 1.
    for setup in bottom.setups().iter().filter(|s| s.heading.is_some()) {
        assert_eq!(setup.number, 1);
    }
    // The male board is drawn to the right of the stock on the bottom
    // side too: through the camera that mirrors the stock, its frame is
    // where the top side's camera draws it.
    let project = harness.app.project().clone();
    let turn = turn_of(&project);
    let top_scene = Scene::build(
        &{
            let mut p = project.clone();
            p.operations = p
                .operations
                .into_iter()
                .map(|o| o.with_face(Face::Top))
                .collect();
            p
        },
        harness.app.generation(),
        1,
    );
    harness.app.set_face(Face::Bottom);
    let scene = harness.app.scene();
    let (shown, as_set_up) = (scene.male_board().unwrap(), top_scene.male_board().unwrap());
    for (got, want) in [
        (shown.frame.min, as_set_up.frame.min),
        (shown.frame.max, as_set_up.frame.max),
    ] {
        // One of the two corners is the mirror of the other's.
        let mirrored = [
            turn.point(as_set_up.frame.min),
            turn.point(as_set_up.frame.max),
        ];
        assert!(
            mirrored
                .iter()
                .any(|m| (m.x - got.x).abs() < 1e-9 || (m.y - got.y).abs() < 1e-9),
            "{got:?} against {want:?}"
        );
    }
    let camera = harness.app.view().camera;
    let stock_right = camera.to_screen(turn.point(Point::new(project.stock.width_mm, 0.0)));
    let board_left = camera
        .to_screen(shown.frame.min)
        .x_px
        .min(camera.to_screen(shown.frame.max).x_px);
    assert!(
        board_left > stock_right.x_px,
        "the male board is drawn right of the stock: {board_left} against {}",
        stock_right.x_px
    );
    common::assert_near(
        turn.point(shown.origin_mm),
        as_set_up.origin_mm,
        1e-9,
        "the board's origin mark",
    );
    // Its runs, moved by the board's offset, lie on the board's frame.
    let male = scene
        .runs_on(dc_project::Board::Male)
        .next()
        .expect("the male is cut");
    let offset = scene.board_offset(dc_project::Board::Male).unwrap();
    for mv in male
        .toolpath
        .moves
        .iter()
        .filter(|m| m.feed_mm_min.is_some())
    {
        let at = Point::new(mv.to.x + offset.x, mv.to.y + offset.y);
        assert!(
            at.x >= shown.frame.min.x - 1e-6
                && at.x <= shown.frame.max.x + 1e-6
                && at.y >= shown.frame.min.y - 1e-6
                && at.y <= shown.frame.max.y + 1e-6,
            "a male cut at {at:?} off its board {:?}",
            shown.frame
        );
    }
}

/// Capability 167 on the 2D Viewport: on the bottom side a model's
/// picture is of the model seen from below, kept by its own key, and
/// what Properties and the 3D view read of the model is the project's
/// own on either side.
#[test]
fn a_model_is_pictured_from_the_side_shown() {
    let project = common::load_dcv(
        &common::repo_root().join("crates/dc-project/tests/fixtures/dcv/v33/two-sided.dcv"),
    );
    let mut harness = Harness::from_project(project.clone());
    let top = harness.app.scene().models().to_vec();
    assert!(!top.is_empty());
    for model in &top {
        assert_eq!(model.picture, model.model);
        assert_eq!(model.picture_key, model.key);
    }
    harness.app.set_face(Face::Bottom);
    let view = project.on_side(Face::Bottom).unwrap();
    let bottom = harness.app.scene().models();
    assert_eq!(bottom.len(), top.len());
    for (below, above) in bottom.iter().zip(&top) {
        assert_eq!(below.model, above.model, "the project's model");
        assert_eq!(below.key, above.key);
        assert_eq!(below.transform, above.transform);
        assert_eq!(below.placement, above.placement);
        let turned = view.models.iter().find(|m| m.id == below.model.id).unwrap();
        assert_eq!(&below.picture, turned, "the view's model, seen from below");
        assert_eq!(below.picture_key, turned.key());
        assert_ne!(below.picture_key, below.key);
    }
}

/// Until slice 28 a surface operation of a two-sided project is refused
/// by name, and the window says so where it says any error: on the
/// operation, in the Warnings, and as what blocks the export. Nothing
/// is hidden.
#[test]
fn what_is_not_built_yet_is_said_on_its_operation() {
    let project = common::load_dcv(
        &common::repo_root().join("crates/dc-project/tests/fixtures/dcv/v33/two-sided.dcv"),
    );
    let mut harness = Harness::from_project(project);
    harness.generate();
    let errors: Vec<_> = harness
        .warnings()
        .iter()
        .filter(|f| f.tier == dc_job::Tier::Error)
        .collect();
    if errors.is_empty() {
        // Slice 28 is in: the fixture cuts, and there is nothing to say.
        return;
    }
    assert!(
        errors.iter().all(|f| f.op.is_some()),
        "each refusal names its operation: {errors:?}"
    );
    for side in [Face::Top, Face::Bottom] {
        harness.app.set_face(side);
        let rows = operations::rows(&harness.app);
        let refused: Vec<_> = rows
            .iter()
            .filter(|r| r.status == operations::Status::Error)
            .collect();
        assert!(!refused.is_empty(), "{side:?}: a row has the error");
        assert!(refused.iter().all(|r| !r.messages.is_empty()));
    }
    assert!(ready(&harness).blocked().is_some());
}

/// The two-sided fixture without its own alignment holes and their
/// Drill: the ball alone, in a stock 60 × 60 × 26 mm, turned over by
/// `flip`.
fn bare_ball(flip: Flip) -> Project {
    let mut project = dc_project::test_support::two_sided_project();
    project.stock.sides = Sides::Two { flip };
    project.instances.truncate(1);
    project.operations.retain(|op| op.id().as_str() != "o1");
    project.model_tabs.clear();
    project
}

/// Slice 33, capability 159: **Add alignment holes** is one undo step.
/// It adds the circles where `dc_job::sides::alignment_holes` puts them,
/// of the diameter typed, in a group *Alignment holes*, each *Alignment
/// hole n*; and one Drill on the top side naming them, through the
/// stock (its depth the thickness), with the tool a new Drill has. The
/// hint is gone once they are there. Undone, the project is what it
/// was, to the byte; redone, what it was after.
#[test]
fn add_alignment_holes_is_one_undo_step() {
    for flip in FLIPS {
        let project = bare_ball(flip);
        let mut harness = Harness::from_project(project.clone());
        let before = harness.save().unwrap();
        let strings = harness.app.strings().clone();
        assert!(sides::alignment_hint(harness.app.project(), &strings).is_some());
        let command = sides::add_alignment_holes(harness.app.project(), &strings, "6.35").unwrap();
        let label = harness.run(command).unwrap();
        assert_eq!(label, "Add alignment holes");
        let after = harness.app.project().clone();
        let expected = dc_job::sides::alignment_holes(&project, 6.35).unwrap();
        let group = after
            .groups
            .iter()
            .find(|g| g.name == "Alignment holes")
            .expect("the group");
        let holes: Vec<_> = after
            .instances
            .iter()
            .filter(|i| i.group.as_ref() == Some(&group.id))
            .collect();
        assert_eq!(holes.len(), expected.centres().len(), "{flip:?}");
        for (k, (hole, centre)) in holes.iter().zip(expected.centres()).enumerate() {
            assert_eq!(hole.name, format!("Alignment hole {}", k + 1));
            let placed = hole
                .transform
                .apply_polyline(&after.definitions[&hole.definition].profiles[0])
                .unwrap();
            let (at, radius_mm) = dc_geometry::as_circle(&placed, 1e-6).expect("a circle");
            assert!(at.distance_to(centre) < 1e-9, "{flip:?}: {at:?} {centre:?}");
            assert!((radius_mm - 6.35 / 2.0).abs() < 1e-9);
        }
        let drills: Vec<_> = after
            .operations
            .iter()
            .filter_map(|op| match op {
                Operation::Drill(drill)
                    if !project.operations.iter().any(|o| o.id() == &drill.id) =>
                {
                    Some(drill)
                }
                _ => None,
            })
            .collect();
        let [drill] = drills.as_slice() else {
            panic!("{flip:?}: one new Drill, {drills:?}");
        };
        assert_eq!(drill.face, Face::Top);
        assert!(drill.enabled);
        assert_eq!(
            drill.depth.and_then(Depth::mm),
            Some(26.0),
            "through the stock"
        );
        assert_eq!(
            drill.targets,
            holes.iter().map(|h| h.id.clone()).collect::<Vec<_>>()
        );
        let made = operations::new_operation(&project, &strings, Kind::Drill, &[]).unwrap();
        let Operation::Drill(made) = made else {
            panic!("a Drill");
        };
        assert_eq!(drill.tool, made.tool, "the Add menu's tool");
        assert_eq!(
            drill.through_cut_allowance_mm, made.through_cut_allowance_mm,
            "the Add menu's allowance, and no more"
        );
        assert!(dc_job::sides::has_alignment_pair(&after));
        assert_eq!(sides::alignment_hint(&after, &strings), None);

        assert_eq!(harness.app.undo().as_deref(), Some("Add alignment holes"));
        assert_eq!(harness.save().unwrap(), before, "{flip:?}: undone");
        assert_eq!(harness.app.redo().as_deref(), Some("Add alignment holes"));
        assert_eq!(*harness.app.project(), after, "{flip:?}: redone");
    }
}

/// What **Add alignment holes** refuses, said at its field, with
/// nothing changed: no room (with the diameter), a diameter that is not
/// a length, and a project with one side, which does not offer it.
#[test]
fn alignment_holes_are_refused_with_the_reason() {
    let project = bare_ball(Flip::LeftToRight);
    let strings = dc_app::Strings::english();
    let no_room = sides::add_alignment_holes(&project, &strings, "20").unwrap_err();
    assert!(no_room.at_field().contains("20"), "{}", no_room.at_field());
    assert!(
        no_room.at_field().contains("no room"),
        "{}",
        no_room.at_field()
    );
    assert!(matches!(
        sides::add_alignment_holes(&project, &strings, "wide"),
        Err(CommandError::NotAQuantity { .. })
    ));
    let mut one_sided = project.clone();
    one_sided.stock.sides = Sides::One;
    assert!(sides::add_alignment_holes(&one_sided, &strings, "6").is_err());
    assert_eq!(sides::alignment_hint(&one_sided, &strings), None);
    // The command itself refuses it too, whatever made it.
    let command = sides::add_alignment_holes(&project, &strings, "6").unwrap();
    assert!(command.apply(&one_sided).is_err());
}

/// Slice 33, capability 158: *Centre in thickness* in a model's
/// Properties, in a two-sided project only. It reads back the stock
/// above the model and below it, is one undo step named for the model,
/// is refused on a locked instance, and pressed again is nothing to do.
#[test]
fn centre_in_thickness_is_one_undo_step() {
    let mut project = bare_ball(Flip::LeftToRight);
    // The ball high in the stock: 1 mm under its top.
    project.instances[0].z_top_mm = Some(25.0);
    project.instances[0].z_bottom_mm = Some(5.0);
    let ball = project.instances[0].id.clone();
    let mut harness = Harness::from_project(project.clone());
    let section = dc_app::models::section(&harness.app, &ball).expect("a model");
    let row = section.centre.clone().expect("two sides: the row is there");
    assert!(row.enabled);
    assert_eq!(
        row.read_back,
        "1.00 mm of stock above the model, 5.00 mm below it"
    );
    let label = harness.run(dc_app::models::centre(&section)).unwrap();
    assert_eq!(label, "Center “Ball” in the thickness");
    let placed = &harness.app.project().instances[0];
    // The six-cornered ball is widest half way up: 3 mm each way.
    assert_eq!(placed.z_top_mm, Some(23.0));
    assert_eq!(placed.z_bottom_mm, Some(3.0));
    let section = dc_app::models::section(&harness.app, &ball).unwrap();
    assert_eq!(
        section.centre.as_ref().unwrap().read_back,
        "3.00 mm of stock above the model, 3.00 mm below it"
    );
    assert!(matches!(
        harness.run(dc_app::models::centre(&section)),
        Err(CommandError::NothingToDo)
    ));
    assert_eq!(
        harness.app.undo().as_deref(),
        Some("Center “Ball” in the thickness")
    );
    assert_eq!(*harness.app.project(), project);
    harness.app.redo().unwrap();
    assert_eq!(harness.app.project().instances[0].z_bottom_mm, Some(3.0));

    // Locked, it is shown and refused.
    let mut locked = project.clone();
    locked.instances[0].locked = true;
    let mut harness = Harness::from_project(locked);
    let section = dc_app::models::section(&harness.app, &ball).unwrap();
    assert!(!section.centre.as_ref().unwrap().enabled);
    assert!(harness.run(dc_app::models::centre(&section)).is_err());

    // One side: no row.
    let mut one_sided = project;
    one_sided.stock.sides = Sides::One;
    let harness = Harness::from_project(one_sided);
    let section = dc_app::models::section(&harness.app, &ball).unwrap();
    assert_eq!(section.centre, None);
}

/// Slice 35, capability 170: a copy of a model carries its tabs and its
/// operations on both sides. Linked or with an outline of its own, the
/// copy is named by every operation of either side that names its
/// source, and has a copy of each of its source's model tabs under new
/// ids, at the same points of the outline (definition space, so they
/// follow the copy), the same width and thickness. One undo step; a
/// paste into a project with one side leaves the tabs behind.
#[test]
fn a_copy_carries_its_tabs_and_both_sides() {
    let project = dc_project::test_support::two_sided_project();
    let ball = InstanceId::new("i1");
    let sources: Vec<ModelTab> = project
        .model_tabs
        .iter()
        .filter(|t| t.instance == ball)
        .cloned()
        .collect();
    assert_eq!(sources.len(), 4);
    for link in [dc_app::CopyLink::Linked, dc_app::CopyLink::Own] {
        let mut harness = Harness::from_project(project.clone());
        harness
            .run(Command::DuplicateInstances {
                ids: vec![ball.clone()],
                link,
            })
            .unwrap();
        let after = harness.app.project().clone();
        let copy = after.instances.last().unwrap().id.clone();
        assert_ne!(copy, ball);
        for side in [Face::Top, Face::Bottom] {
            let naming: Vec<_> = after
                .operations
                .iter()
                .filter(|op| op.face() == side && op.targets().contains(&ball))
                .collect();
            assert!(!naming.is_empty(), "{link:?}: {side:?} cuts the ball");
            assert!(
                naming.iter().all(|op| op.targets().contains(&copy)),
                "{link:?}: {side:?}'s operations cut the copy"
            );
        }
        let carried: Vec<&ModelTab> = after
            .model_tabs
            .iter()
            .filter(|t| t.instance == copy)
            .collect();
        assert_eq!(carried.len(), sources.len(), "{link:?}");
        for (tab, source) in carried.iter().zip(&sources) {
            assert!(!project.tab_ids().any(|id| id == &tab.id), "a new id");
            assert_eq!(
                ModelTab {
                    id: source.id.clone(),
                    instance: ball.clone(),
                    ..(*tab).clone()
                },
                *source,
                "{link:?}: the same place and size"
            );
        }
        let ids: Vec<&TabId> = after.tab_ids().collect();
        let mut unique = ids.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "{link:?}: one id space");
        let problems = dc_project::validate(&after);
        assert!(
            !problems.iter().any(|p| matches!(
                p,
                dc_project::Problem::DuplicateTabId { .. }
                    | dc_project::Problem::ModelTabNotOnModel { .. }
            )),
            "{link:?}: {problems:?}"
        );
        harness.app.undo().unwrap();
        assert_eq!(*harness.app.project(), project, "{link:?}: undone");
        harness.app.redo().unwrap();
        assert_eq!(*harness.app.project(), after, "{link:?}: redone");
    }

    // Pasted into a project with one side: the model comes, its tabs do
    // not, since one side has none.
    let definition = project.definitions[&project.instances[0].definition].clone();
    let clip = dc_app::clipboard::Clip {
        definition,
        instance: project.instances[0].clone(),
        model: Some(dc_app::clipboard::ClipModel {
            model: project.models[0].clone(),
            thickness_mm: project.stock.thickness_mm,
        }),
        operations: Vec::new(),
        boundaries: Vec::new(),
        tabs: Vec::new(),
        model_tabs: sources.clone(),
    };
    let mut one_sided = project.clone();
    one_sided.stock.sides = Sides::One;
    one_sided.model_tabs.clear();
    one_sided.operations.retain(|op| op.face() == Face::Top);
    for op in &mut one_sided.operations {
        if let Operation::SurfaceRough(rough) = op {
            rough.past_edge_mm = 0.0;
        }
        if let Operation::SurfaceFinish(finish) = op {
            finish.past_edge_mm = 0.0;
        }
    }
    let pasted = Command::PasteShapes {
        clips: vec![clip.clone()],
        link: dc_app::CopyLink::Own,
    }
    .apply(&one_sided)
    .unwrap();
    assert_eq!(pasted.instances.len(), one_sided.instances.len() + 1);
    assert!(pasted.model_tabs.is_empty(), "left behind");
    // And into a two-sided one, carried.
    let pasted = Command::PasteShapes {
        clips: vec![clip],
        link: dc_app::CopyLink::Own,
    }
    .apply(&project)
    .unwrap();
    assert_eq!(pasted.model_tabs.len(), project.model_tabs.len() + 4);
}

/// Twins-and-through capability 223, acceptance 248: a part of drawn
/// shapes cut round from both faces with no tab is the loose part's
/// error on the operation that frees it, and its *Place tabs* goes to
/// the shape, whose own tabs hold it (capability 235, amended
/// 2026-12-13).
#[test]
fn a_loose_drawn_part_places_its_profiles_tabs() {
    let mut project = dc_project::test_support::sample_project();
    project.stock.thickness_mm = Some(18.0);
    project.stock.sides = dc_project::Sides::Two {
        flip: dc_project::Flip::LeftToRight,
    };
    if let dc_project::Operation::Profile(p) = &mut project.operations[0] {
        p.depth = Some(Depth::Middle);
        p.tabs = None;
    }
    let (project, twin) =
        dc_job::twins::copy_to_other_side(&project, &dc_project::OperationId::new("o1"), true)
            .unwrap();
    let mut h = Harness::from_project(project.clone());
    h.generate();
    let part = sides::loose_part(&h.app, &twin).expect("the bottom twin frees the rectangle");
    assert_eq!(part.instance.as_str(), "i1");
    // Since twins-and-through capability 235 the shape's own tabs hold
    // it: *Place tabs* goes to the shape, not to a Profile.
    assert_eq!(part.profile, None);
    assert!(part.message.contains("add tabs to"), "{}", part.message);
    assert!(sides::loose_part(&h.app, &dc_project::OperationId::new("o1")).is_none());
}
