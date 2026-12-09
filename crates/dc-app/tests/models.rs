// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Slice 6 of phase 7 (`docs/specs/phase-7/design.md`, "Slices → 6";
//! functional spec, capabilities 128 to 132 and 154): models take part
//! in undo. `AddModels` and `SetModel` are `dc_job::model`'s functions
//! under an undo step with a name, a locked instance is not sized or
//! moved, and a change of the stock's thickness keeps every model's Top.
//! Slice 13 ("Slices → 13"; capabilities 136 to 139, acceptance 170):
//! `UpdateModels` takes a changed file in one undo step that keeps the
//! work, and `RelinkModel` points a model at another file.
//! What the functions themselves do is `dc_job::model`'s tests.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_app::test_support::Harness;
use dc_app::{App, Command, CommandError, Selection};
use dc_geometry::assert_approx_eq;
use dc_import::model::{ModelFormat, read_mesh};
use std::sync::Arc;

use dc_app::generation;
use dc_job::model::{
    MeshChoice, ModelEdit, Reread, SizeAxis, SizeLock, SourceStamp, Update, place_mesh, placement,
    relinked, update,
};
use dc_project::test_support::relief_project;
use dc_project::{InstanceId, MeshUnits, ModelId, ModelShape, OperationId, Project, Stock, UpAxis};

use common::{fixture, read};

/// What two lengths may differ by and be one, mm.
const TOL_MM: f64 = 1e-9;

/// `dc_project`'s relief project, opened: a 6 mm stock with the mesh
/// `m1`, placed by `i2` from 2 to 6 mm, and the heightmap `m2`, placed
/// by `i3` from 3 to 6 mm.
fn relief() -> Harness {
    let text = dc_project::save(&relief_project()).expect("the relief saves");
    Harness::open(text.as_bytes()).expect("the relief opens")
}

fn heights(harness: &Harness, id: &str) -> (f64, f64) {
    let instance = harness
        .app
        .project()
        .instances
        .iter()
        .find(|i| i.id.as_str() == id)
        .expect("the instance");
    (instance.z_top_mm.unwrap(), instance.z_bottom_mm.unwrap())
}

/// Capabilities 128 and 154: the cube's file placed for the project is
/// one command and one undo step, named for the model; the new instance
/// is the selection; undo takes model, definition and instance away
/// again. Placed for the project before the step, it is refused after
/// it: its ids are taken.
#[test]
fn adding_a_model_is_one_undo_step() {
    let mut harness = relief();
    let before = harness.app.project().clone();
    let file = read_mesh(&read(&fixture("models/cube.stl")), ModelFormat::Stl).expect("reads");
    let choice = MeshChoice {
        name: "cube".into(),
        units: Some(MeshUnits::Mm),
        up: UpAxis::Z,
        flipped: false,
    };
    let placed = place_mesh(&before, &file, &choice, None).expect("placed");
    harness
        .run(Command::AddModels(placed.clone()))
        .expect("the model is added");
    assert_eq!(harness.app.undo_label(), Some("Add model “cube”"));
    let after = harness.app.project().clone();
    assert_eq!(after.models.len(), before.models.len() + 1);
    assert_eq!(after.instances.len(), before.instances.len() + 1);
    assert_eq!(
        harness.app.selection(),
        &Selection::Instances(vec![placed.instances[0].id.clone()])
    );
    assert!(matches!(
        harness.run(Command::AddModels(placed)),
        Err(CommandError::Job(_))
    ));
    harness.app.undo();
    assert_eq!(harness.app.project(), &before);
}

/// Capability 131: each change to a model is one undo step with a name
/// that says what changed; one that changes nothing is nothing to do;
/// and a locked instance is not sized.
#[test]
fn changing_a_model_is_one_undo_step_with_a_name() {
    let mut harness = relief();
    let before = harness.app.project().clone();
    let (mesh, instance) = (ModelId::new("m1"), InstanceId::new("i2"));
    let size = |size_mm| Command::SetModel {
        id: mesh.clone(),
        edit: ModelEdit::Size {
            instance: instance.clone(),
            axis: SizeAxis::Z,
            size_mm,
            lock: SizeLock::Unlocked,
        },
    };
    harness.run(size(2.0)).expect("made shallower");
    assert_eq!(harness.app.undo_label(), Some("Resize “Block”"));
    let (top, bottom) = heights(&harness, "i2");
    assert_approx_eq!(top, 6.0, TOL_MM);
    assert_approx_eq!(bottom, 4.0, TOL_MM);
    assert!(matches!(
        harness.run(size(2.0)),
        Err(CommandError::NothingToDo)
    ));
    harness.app.undo();
    assert_eq!(harness.app.project(), &before);

    for (edit, label) in [
        (
            ModelEdit::Top {
                instance: instance.clone(),
                top_mm: 1.0,
            },
            "Set top of “Block”",
        ),
        (ModelEdit::Up(UpAxis::Y), "Set the up axis of “Block”"),
        (ModelEdit::Flipped(true), "Flip “Block” over"),
        (
            ModelEdit::Turn {
                x_deg: 90.0,
                y_deg: 0.0,
            },
            "Turn “Block”",
        ),
        (ModelEdit::Units(MeshUnits::Inch), "Set units of “Block”"),
        (
            ModelEdit::Rename {
                name: "Slab".into(),
            },
            "Rename “Block”",
        ),
    ] {
        harness
            .run(Command::SetModel {
                id: mesh.clone(),
                edit,
            })
            .unwrap_or_else(|e| panic!("{label}: {e}"));
        assert_eq!(harness.app.undo_label(), Some(label));
        harness.app.undo();
        assert_eq!(harness.app.project(), &before, "{label} undoes");
    }

    let terrain = ModelId::new("m2");
    for (edit, label) in [
        (ModelEdit::Invert, "Invert “Terrain”"),
        (ModelEdit::Gamma(2.0), "Set curve of “Terrain”"),
        (
            ModelEdit::Smoothing { smoothing_px: 1.0 },
            "Set smoothing of “Terrain”",
        ),
        (
            ModelEdit::Depths {
                instance: InstanceId::new("i3"),
                white_at_mm: 1.0,
                black_at_mm: 2.0,
            },
            "Set depths of “Terrain”",
        ),
        (
            ModelEdit::Footprint {
                width_mm: Some(30.0),
                height_mm: None,
            },
            "Resize “Terrain”",
        ),
    ] {
        harness
            .run(Command::SetModel {
                id: terrain.clone(),
                edit,
            })
            .unwrap_or_else(|e| panic!("{label}: {e}"));
        assert_eq!(harness.app.undo_label(), Some(label));
        harness.app.undo();
        assert_eq!(harness.app.project(), &before, "{label} undoes");
    }

    harness
        .run(Command::SetInstanceFlags {
            ids: vec![instance.clone()],
            visible: None,
            locked: Some(true),
        })
        .expect("locked");
    assert!(matches!(
        harness.run(size(2.0)),
        Err(CommandError::Locked { .. })
    ));
}

/// Design, "Data model → dc-project": `SetStock` keeps every model's
/// Top. The relief's block has its top at the stock top; a stock 4 mm
/// thicker lifts both its heights by 4, so its Top is still 0, and undo
/// puts stock and model back together. A shape's heights stay.
#[test]
fn a_thicker_stock_keeps_every_models_top() {
    let mut harness = relief();
    let before = harness.app.project().clone();
    let shape = heights(&harness, "i1");
    harness
        .run(Command::SetStock(Stock {
            thickness_mm: Some(10.0),
            ..before.stock.clone()
        }))
        .expect("the stock is set");
    let (top, bottom) = heights(&harness, "i2");
    assert_approx_eq!(top, 10.0, TOL_MM);
    assert_approx_eq!(bottom, 6.0, TOL_MM);
    let (top, bottom) = heights(&harness, "i3");
    assert_approx_eq!(top, 10.0, TOL_MM);
    assert_approx_eq!(bottom, 7.0, TOL_MM);
    let read = placement(harness.app.project(), &InstanceId::new("i2")).expect("a model");
    assert_approx_eq!(read.top_mm.unwrap(), 0.0, TOL_MM);
    let kept = heights(&harness, "i1");
    assert_approx_eq!(kept.0, shape.0, TOL_MM);
    assert_approx_eq!(kept.1, shape.1, TOL_MM);
    harness.app.undo();
    assert_eq!(harness.app.project(), &before);
}

/// The relief's block, `m1`, worked on: turned half a turn about X and
/// squashed to half its 4 mm (from 4 to 6 mm), as two undo steps.
fn worked_relief() -> Harness {
    let mut harness = relief();
    let block = ModelId::new("m1");
    harness
        .run(Command::SetModel {
            id: block.clone(),
            edit: ModelEdit::Turn {
                x_deg: 180.0,
                y_deg: 0.0,
            },
        })
        .expect("turned");
    harness
        .run(Command::SetModel {
            id: block,
            edit: ModelEdit::Size {
                instance: InstanceId::new("i2"),
                axis: SizeAxis::Z,
                size_mm: 2.0,
                lock: SizeLock::Unlocked,
            },
        })
        .expect("squashed");
    harness
}

/// What `models/block.stl` changes in `project` once it holds the 10 mm
/// cube of `models/cube.stl`: a mesh 10 tall where the block was 4.
fn taller(project: &Project) -> Update {
    let bytes = read(&fixture("models/cube.stl"));
    let file = read_mesh(&bytes, ModelFormat::Stl).expect("reads");
    update(
        project,
        "models/block.stl",
        &Reread::Mesh(file),
        SourceStamp::of(&bytes),
    )
    .expect("the update is worked out")
}

/// The payload of the mesh `m1`.
fn block_payload(project: &Project) -> &Arc<dc_project::MeshData> {
    match &project.models[0].shape {
        ModelShape::Mesh(mesh) => &mesh.data,
        ModelShape::Heightmap(_) => panic!("m1 is a mesh"),
    }
}

/// Acceptance 170, capability 138. The relief's block, placed at
/// (10, 50), turned, squashed to half its height and cut by the Surface
/// Rough and the Surface Finish, is updated from a mesh 10 mm tall.
///
/// - One undo step, *Update model “Block”*.
/// - Its placement, its top, its turn and both operations are equal
///   before and after; its height follows the file at the scale it had
///   (half of 10); it records the file's fingerprint.
/// - Both operations are generated again: their digests change. The
///   Profile, which cuts no model, is not.
/// - One undo restores the old model exactly, the very payload
///   included, and the digests; redo takes the file again.
/// - Worked out for the project before a later change to the model, it
///   is refused; worked out again for a project that already holds the
///   file, it is nothing to do.
#[test]
fn updating_a_model_is_one_undo_step_that_keeps_the_work() {
    let mut harness = worked_relief();
    let before = harness.app.project().clone();
    let found = taller(&before);
    let (rough, finish, profile) = (
        OperationId::new("o2"),
        OperationId::new("o3"),
        OperationId::new("o1"),
    );
    let steps = harness.app.history().undo_labels().count();
    harness
        .run(Command::UpdateModels(found.clone()))
        .expect("the file is taken");
    assert_eq!(harness.app.undo_label(), Some("Update model “Block”"));
    assert_eq!(
        harness.app.history().undo_labels().count(),
        steps + 1,
        "one undo step"
    );
    let after = harness.app.project().clone();

    let placing = |project: &Project| {
        project
            .instances
            .iter()
            .find(|i| i.id.as_str() == "i2")
            .expect("the instance")
            .clone()
    };
    let (was, is) = (placing(&before), placing(&after));
    assert_eq!(is.transform, was.transform);
    assert_approx_eq!(is.z_top_mm.unwrap(), was.z_top_mm.unwrap(), 0.0);
    assert_approx_eq!(
        was.z_top_mm.unwrap() - was.z_bottom_mm.unwrap(),
        2.0,
        TOL_MM
    );
    assert_approx_eq!(is.z_top_mm.unwrap() - is.z_bottom_mm.unwrap(), 5.0, TOL_MM);
    let (ModelShape::Mesh(old), ModelShape::Mesh(new)) =
        (&before.models[0].shape, &after.models[0].shape)
    else {
        panic!("meshes");
    };
    assert_approx_eq!(new.turn_x_deg, 180.0, 0.0);
    assert_eq!(
        (new.units, new.up, new.flipped),
        (old.units, old.up, old.flipped)
    );
    assert_eq!(after.operations, before.operations);
    assert_eq!(after.tools, before.tools);
    assert_eq!(
        after.models[1], before.models[1],
        "the heightmap is not the file's"
    );
    assert!(found.stamp.is_of(after.models[0].source.as_ref().unwrap()));
    for op in [&rough, &finish] {
        assert_ne!(
            generation::digest(&after, op),
            generation::digest(&before, op),
            "{op} is generated again"
        );
    }
    assert_eq!(
        generation::digest(&after, &profile),
        generation::digest(&before, &profile)
    );

    // Worked out again for what the project now holds: nothing to do.
    assert!(matches!(
        harness.run(Command::UpdateModels(taller(&after))),
        Err(CommandError::NothingToDo)
    ));

    harness.app.undo();
    assert_eq!(harness.app.project(), &before);
    assert!(
        Arc::ptr_eq(block_payload(harness.app.project()), block_payload(&before)),
        "undo restores the very payload"
    );
    assert_eq!(
        generation::digest(harness.app.project(), &rough),
        generation::digest(&before, &rough)
    );
    harness.app.redo();
    assert_eq!(harness.app.project(), &after);
    harness.app.undo();

    // The model changes; the update worked out before is refused.
    harness
        .run(Command::SetModel {
            id: ModelId::new("m1"),
            edit: ModelEdit::Flipped(true),
        })
        .expect("flipped");
    assert!(matches!(
        harness.run(Command::UpdateModels(found)),
        Err(CommandError::Job(_))
    ));
}

/// Acceptance 170, the toolpaths: after the update they are those of a
/// project built afresh with the new mesh, and one undo restores the
/// old ones.
#[test]
fn updated_toolpaths_are_a_fresh_projects() {
    let mut harness = worked_relief();
    harness.generate();
    let old: Vec<String> = harness
        .programs()
        .iter()
        .map(|p| p.program.text.clone())
        .collect();
    assert!(!old.is_empty(), "the relief generates");
    let found = taller(harness.app.project());
    harness.run(Command::UpdateModels(found)).expect("taken");
    harness.generate();
    let new: Vec<String> = harness
        .programs()
        .iter()
        .map(|p| p.program.text.clone())
        .collect();
    assert_ne!(new, old, "the taller model is cut otherwise");

    let mut fresh = Harness::from_project(harness.app.project().clone());
    fresh.generate();
    let afresh: Vec<String> = fresh
        .programs()
        .iter()
        .map(|p| p.program.text.clone())
        .collect();
    assert_eq!(new, afresh);

    harness.app.undo();
    harness.generate();
    let back: Vec<String> = harness
        .programs()
        .iter()
        .map(|p| p.program.text.clone())
        .collect();
    assert_eq!(back, old);
}

/// Capabilities 136 and 139: pointing a model at another file, and at
/// none, is each one undo step named for it, and changes nothing but
/// what the model records; the same again is nothing to do. Update
/// automatically is a step too, and a model with no file has no switch.
#[test]
fn relinking_and_following_are_undo_steps() {
    let mut harness = relief();
    let before = harness.app.project().clone();
    let block = ModelId::new("m1");
    let source = relinked(
        &before.models[0],
        "v2/block.stl".into(),
        SourceStamp::of(b"another"),
    );
    let relink = Command::RelinkModel {
        id: block.clone(),
        source: Some(source.clone()),
    };
    harness.run(relink.clone()).expect("relinked");
    assert_eq!(harness.app.undo_label(), Some("Relink “Block”"));
    let after = harness.app.project().clone();
    assert_eq!(after.models[0].source, Some(source));
    assert_eq!(after.models[0].shape, before.models[0].shape);
    assert_eq!(after.instances, before.instances);
    assert!(matches!(
        harness.run(relink),
        Err(CommandError::NothingToDo)
    ));

    harness
        .run(Command::RelinkModel {
            id: block.clone(),
            source: None,
        })
        .expect("unlinked");
    assert_eq!(harness.app.undo_label(), Some("Unlink “Block”"));
    assert_eq!(harness.app.project().models[0].source, None);
    assert!(matches!(
        harness.run(Command::SetModel {
            id: block.clone(),
            edit: ModelEdit::Follow(true),
        }),
        Err(CommandError::Job(_))
    ));
    harness.app.undo();
    harness.app.undo();
    assert_eq!(harness.app.project(), &before);

    harness
        .run(Command::SetModel {
            id: block,
            edit: ModelEdit::Follow(true),
        })
        .expect("switched on");
    assert_eq!(
        harness.app.undo_label(),
        Some("Set automatic update of “Block”")
    );
    assert!(
        harness.app.project().models[0]
            .source
            .as_ref()
            .unwrap()
            .follow
    );
    assert!(matches!(
        harness.run(Command::RelinkModel {
            id: ModelId::new("m9"),
            source: None,
        }),
        Err(CommandError::Job(_))
    ));
}

/// S27 on the Export step, capability 137: what the session has seen of
/// the files is the app's, the warning of a changed source is `check`'s
/// line, taking the file ends it, and another project starts with
/// nothing seen.
#[test]
fn a_changed_source_is_the_export_steps_warning_until_it_is_taken() {
    let mut harness = relief();
    assert!(harness.app.source_lines().is_empty());
    let found = taller(harness.app.project());
    let stat = Some(dc_app::links::FileStat {
        bytes: found.stamp.bytes,
        modified: None,
    });
    for _ in 0..2 {
        harness
            .app
            .links_mut()
            .seen("models/block.stl", stat, || Ok(found.stamp));
    }
    let lines = harness.app.source_lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with("warning: model_source_changed: models/block.stl has changed"),
        "{lines:?}"
    );
    harness.run(Command::UpdateModels(found)).expect("taken");
    assert!(harness.app.source_lines().is_empty());
    harness.app.undo();
    assert_eq!(harness.app.source_lines().len(), 1);
    harness.app.reset(relief_project());
    assert!(harness.app.source_lines().is_empty());
}

/// Functional 131: a model's sizes are locked together by default, so a
/// scale in plan (a corner handle, the W and H fields) scales it as a
/// whole: its height with its plan, from its top, in the one undo step.
/// A model whose height was set alone has its lock open, and is scaled
/// in plan only; `TransformSized` says the lock for each instance, as
/// the window shows it. A heightmap's depth is its White at and Black
/// at, which no scale in plan changes.
#[test]
fn a_scale_in_plan_scales_a_locked_model_as_a_whole() {
    let mut harness = relief();
    let before = harness.app.project().clone();
    let block = InstanceId::new("i2");
    let halve = dc_geometry::Transform::scale(0.5, 0.5);
    let steps = harness.app.history().undo_labels().count();
    harness
        .run(Command::TransformInstances {
            ids: vec![block.clone()],
            delta: halve,
        })
        .expect("scaled");
    assert_eq!(harness.app.history().undo_labels().count(), steps + 1);
    let placed = placement(harness.app.project(), &block).expect("placed");
    assert_approx_eq!(placed.size_mm[0], 10.0, TOL_MM);
    assert_approx_eq!(placed.size_mm[1], 5.0, TOL_MM);
    assert_approx_eq!(placed.size_mm[2], 2.0, TOL_MM);
    assert!(placed.is_even(), "still scaled as a whole");
    let (top, bottom) = heights(&harness, "i2");
    assert_approx_eq!(top, 6.0, TOL_MM);
    assert_approx_eq!(bottom, 4.0, TOL_MM);
    harness.app.undo();
    assert_eq!(harness.app.project(), &before, "one undo restores it");

    // The lock open: the plan alone.
    harness
        .run(Command::TransformSized {
            ids: vec![block.clone()],
            delta: halve,
            whole: Vec::new(),
        })
        .expect("scaled in plan");
    let placed = placement(harness.app.project(), &block).expect("placed");
    assert_approx_eq!(placed.size_mm[0], 10.0, TOL_MM);
    assert_approx_eq!(placed.size_mm[2], 4.0, TOL_MM);
    assert_eq!(heights(&harness, "i2"), (6.0, 2.0));
    // No longer scaled as a whole, so its lock starts open: a plain
    // scale leaves its height, and one that says the lock is closed
    // scales it.
    harness
        .run(Command::TransformInstances {
            ids: vec![block.clone()],
            delta: halve,
        })
        .expect("scaled in plan");
    assert_eq!(heights(&harness, "i2"), (6.0, 2.0));
    harness
        .run(Command::TransformSized {
            ids: vec![block.clone()],
            delta: halve,
            whole: vec![block.clone()],
        })
        .expect("scaled as a whole");
    let (top, bottom) = heights(&harness, "i2");
    assert_approx_eq!(top, 6.0, TOL_MM);
    assert_approx_eq!(bottom, 4.0, TOL_MM);

    // A move and a turn scale nothing.
    let mut harness = relief();
    for delta in [
        dc_geometry::Transform::translate(3.0, 1.0),
        dc_geometry::Transform::rotate(0.5),
    ] {
        harness
            .run(Command::TransformInstances {
                ids: vec![block.clone()],
                delta,
            })
            .expect("placed");
        assert_eq!(heights(&harness, "i2"), (6.0, 2.0));
    }
    // A heightmap keeps its depths.
    harness
        .run(Command::TransformInstances {
            ids: vec![InstanceId::new("i3")],
            delta: halve,
        })
        .expect("scaled");
    assert_eq!(heights(&harness, "i3"), (6.0, 3.0));
}

/// Whether nothing in `project` is an error to validation.
fn no_errors(project: &Project) -> bool {
    dc_project::validate(project)
        .iter()
        .all(|problem| !problem.is_error())
}

/// Deleting a model's last instance takes its definition and the model
/// itself out of the project, in the one undo step; a model another
/// instance still places stays. The operations that named the instance
/// stay, without it, as they do for a shape.
#[test]
fn deleting_a_models_last_instance_removes_the_model() {
    let mut harness = relief();
    let block = InstanceId::new("i2");
    harness
        .run(Command::DuplicateInstances {
            ids: vec![block.clone()],
            link: dc_app::CopyLink::Linked,
        })
        .expect("a linked copy");
    let copy = harness.app.project().instances.last().unwrap().id.clone();
    harness
        .run(Command::DeleteInstances(vec![block.clone()]))
        .expect("deleted");
    let project = harness.app.project();
    assert_eq!(project.models.len(), 2, "its copy still places the model");
    assert!(
        project
            .definitions
            .values()
            .any(|d| d.model == Some(ModelId::new("m1")))
    );

    let before = harness.app.project().clone();
    harness
        .run(Command::DeleteInstances(vec![copy.clone()]))
        .expect("deleted");
    let project = harness.app.project();
    assert_eq!(
        project
            .models
            .iter()
            .map(|m| m.id.as_str())
            .collect::<Vec<_>>(),
        ["m2"],
        "the block's model went with its last instance"
    );
    assert!(
        !project
            .definitions
            .values()
            .any(|d| d.model == Some(ModelId::new("m1"))),
        "and its definition"
    );
    assert!(project.instances.iter().all(|i| i.id != copy));
    assert_eq!(project.operations.len(), before.operations.len());
    harness.app.undo();
    assert_eq!(
        harness.app.project(),
        &before,
        "one undo restores the instance, the definition and the model"
    );
    assert!(Arc::ptr_eq(
        block_payload(harness.app.project()),
        block_payload(&before)
    ));
}

/// Copy and paste of a model. In its own project the pasted instance
/// is a linked copy, as Linked Copies says (phase 6, capability 127a),
/// or, with the option off, has a definition of its own that names the
/// same model: either way nothing is embedded twice. Cut takes the model out with its last instance, and
/// a paste brings it back. In another project the model comes with the
/// shape, its payload the very one copied, under an id that project has
/// free; its Top is kept against that project's stock, also one with no
/// thickness yet. Every project with a thickness is valid.
#[test]
fn a_pasted_model_shares_its_model_here_and_brings_it_elsewhere() {
    let mut app = relief().app;
    let payload = Arc::clone(block_payload(app.project()));
    app.select(Selection::Instances(vec![InstanceId::new("i2")]));
    assert_eq!(app.copy_selection(), 1);
    app.paste(None).expect("pasted");
    let linked = app.project().instances.last().unwrap();
    assert_eq!(linked.definition.as_str(), "d2", "a linked copy");
    assert_eq!(app.project().models.len(), 2);
    app.undo();
    app.prefs_mut().copy_link = dc_app::CopyLink::Own;
    app.paste(None).expect("pasted");
    let project = app.project();
    assert_eq!(project.models.len(), 2, "no second copy of the model");
    let pasted = project.instances.last().unwrap();
    let definition = &project.definitions[&pasted.definition];
    assert_eq!(definition.model, Some(ModelId::new("m1")));
    assert_ne!(pasted.definition.as_str(), "d2", "a shape of its own");
    assert_eq!(
        (pasted.z_top_mm, pasted.z_bottom_mm),
        (Some(6.0), Some(2.0))
    );
    assert!(no_errors(project));

    // Cut both: the model goes. Paste: it is back, the same payload.
    let both = vec![InstanceId::new("i2"), pasted.id.clone()];
    app.select(Selection::Instances(both));
    app.cut_selection().expect("cut");
    assert_eq!(app.project().models.len(), 1);
    app.paste(None).expect("pasted");
    let project = app.project();
    assert_eq!(project.models.len(), 2, "one model for the two shapes");
    let back = project
        .models
        .iter()
        .find(|m| m.name == "Block")
        .expect("the block");
    let ModelShape::Mesh(mesh) = &back.shape else {
        panic!("a mesh");
    };
    assert!(Arc::ptr_eq(&mesh.data, &payload));
    assert_eq!(
        project
            .definitions
            .values()
            .filter(|d| d.model == Some(back.id.clone()))
            .count(),
        2
    );
    assert!(no_errors(project));

    // Another project, 10 mm thick, that has an `m1` of its own.
    let mut other = relief_project();
    other.stock.thickness_mm = Some(10.0);
    other.models[0].name = "Slab".into();
    let other = dc_project::save(&other).expect("saves");
    app.open(other.as_bytes(), None).expect("opens");
    app.paste(None).expect("pasted into another project");
    let project = app.project();
    assert_eq!(project.models.len(), 3);
    let brought = project.models.last().unwrap();
    assert_eq!(brought.name, "Block");
    assert!(
        !["m1", "m2"].contains(&brought.id.as_str()),
        "a fresh id where its own is taken: {}",
        brought.id
    );
    let ModelShape::Mesh(mesh) = &brought.shape else {
        panic!("a mesh");
    };
    assert!(Arc::ptr_eq(&mesh.data, &payload), "the payload is shared");
    let placed: Vec<_> = project
        .instances
        .iter()
        .filter(|i| project.definitions[&i.definition].model == Some(brought.id.clone()))
        .collect();
    assert_eq!(placed.len(), 2);
    for instance in placed {
        // Top 0 in a 6 mm stock is Top 0 in a 10 mm one.
        assert_eq!(
            (instance.z_top_mm, instance.z_bottom_mm),
            (Some(10.0), Some(6.0))
        );
    }
    assert!(no_errors(project));
    let before = project.clone();
    app.undo();
    assert_eq!(app.project().models.len(), 2, "one undo takes it all back");
    app.redo();
    assert_eq!(app.project(), &before);

    // No thickness yet: pasted all the same, with its Top kept against
    // the stock top, which stands at the stock's bottom until the
    // thickness is set (the maintainer's report on phase 7).
    let mut flat = App::new_project().expect("a new project");
    flat.stock.thickness_mm = None;
    let flat = dc_project::save(&flat).expect("saves");
    app.open(flat.as_bytes(), None).expect("opens");
    app.paste(None).expect("pasted with no thickness");
    let project = app.project();
    assert_eq!(project.models.len(), 1);
    for instance in &project.instances {
        // Top 0 in a 6 mm stock is a top at 0 with no thickness.
        assert_eq!(
            (instance.z_top_mm, instance.z_bottom_mm),
            (Some(0.0), Some(-4.0))
        );
    }
}

/// Tells the links the file `models/block.stl` now holds what `found`
/// was read from: two polls that agree, then the read.
fn file_changed(harness: &mut Harness, found: &Update) -> dc_app::links::FileStat {
    let stat = dc_app::links::FileStat {
        bytes: found.stamp.bytes,
        modified: None,
    };
    let links = harness.app.links_mut();
    assert!(!links.wants_read("models/block.stl", stat), "seen once");
    links.seen("models/block.stl", Some(stat), || {
        panic!("the first poll reads nothing")
    });
    assert!(
        links.wants_read("models/block.stl", stat),
        "two polls agree"
    );
    links.seen("models/block.stl", Some(stat), || Ok(found.stamp));
    assert!(!links.wants_read("models/block.stl", stat), "settled");
    stat
}

/// Slice 14, capabilities 137 and 138: what the window says of a file
/// that has changed. The offer names the file and its models, and is
/// the mark on the model's row; ignored, it is no offer, and S27's
/// warning stays, as a row of the Warnings drawer that `check` prints
/// too. Applied, the line says what changed, in the project's units.
#[test]
fn a_changed_file_is_offered_and_said_in_the_apps_words() {
    use dc_app::links::{applied, change_text, offered_line, offers};
    let mut harness = relief();
    harness.app.mark_saved(b"", Some("job/relief.dcv".into()));
    assert!(offers(&harness.app).is_empty());
    let found = taller(harness.app.project());
    file_changed(&mut harness, &found);

    let offered = offers(&harness.app);
    assert_eq!(offered.len(), 1);
    assert_eq!(offered[0].path, "models/block.stl");
    assert_eq!(offered[0].line, "block.stl has changed");
    assert_eq!(offered[0].models, [ModelId::new("m1")]);
    assert_eq!(
        offered_line(&harness.app, &ModelId::new("m1")).as_deref(),
        Some("block.stl has changed")
    );
    assert_eq!(offered_line(&harness.app, &ModelId::new("m2")), None);

    // The drawer's row, and the line `check` prints.
    let rows: Vec<_> = dc_app::warnings::panel(&harness.app)
        .into_iter()
        .flat_map(|group| group.rows)
        .filter(|row| row.code.as_deref() == Some("model_source_changed"))
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].level, dc_app::warnings::Level::Warning);
    assert!(
        rows[0].shown.starts_with("models/block.stl has changed"),
        "{}",
        rows[0].shown
    );
    assert_eq!(rows[0].line, harness.app.source_lines()[0]);
    let warnings = dc_app::warnings::counts(&harness.app).warnings;

    // What the update would say.
    let strings = harness.app.strings().clone();
    let project = harness.app.project().clone();
    assert_eq!(
        change_text(&strings, dc_project::Units::Mm, &found.changes[0]),
        "Z 4.0 → 10.0 mm · outline changed"
    );
    assert_eq!(
        change_text(&strings, dc_project::Units::Inch, &found.changes[0]),
        "Z 0.157 → 0.394 in · outline changed"
    );
    let said = applied(&strings, &project, &found);
    assert_eq!(said.title, "block.stl: Z 4.0 → 10.0 mm · outline changed");
    assert!(said.lines.is_empty());
    assert_eq!(said.added, None);

    // Ignored: no offer, the warning stays.
    let project = harness.app.project().clone();
    harness
        .app
        .links_mut()
        .ignore(&project, &ModelId::new("m1"));
    assert!(offers(&harness.app).is_empty());
    assert_eq!(offered_line(&harness.app, &ModelId::new("m1")), None);
    assert_eq!(dc_app::warnings::counts(&harness.app).warnings, warnings);

    // Taken: nothing is offered and nothing warned of.
    harness.run(Command::UpdateModels(found)).expect("taken");
    assert!(offers(&harness.app).is_empty());
    assert!(
        dc_app::warnings::panel(&harness.app)
            .into_iter()
            .flat_map(|group| group.rows)
            .all(|row| row.code.as_deref() != Some("model_source_changed"))
    );
}

/// Slice 14, capabilities 136, 137 and 139: a model's Source in
/// Properties. The path is the one recorded; the state follows the
/// links; only a file that is there, at a path that is followed, can be
/// shown or opened; and a path that is never followed says why, with
/// validation's warning at it.
#[test]
fn a_models_source_reads_its_path_and_its_state() {
    use dc_app::models::{SourceShown, section};
    let mut harness = relief();
    let block = InstanceId::new("i2");
    let source = |harness: &Harness, id: &InstanceId| section(&harness.app, id).unwrap().source;

    // Not saved yet: a path below the project's folder is nowhere.
    let shown = source(&harness, &block);
    assert_eq!(shown.path, "models/block.stl");
    assert_eq!(shown.shown, SourceShown::NotFollowed);
    assert_eq!(shown.state, "Not followed until the project is saved");
    assert!(!shown.on_disk && !shown.follow);

    harness.app.mark_saved(b"", Some("job/relief.dcv".into()));
    let shown = source(&harness, &block);
    assert_eq!(
        (shown.shown, shown.state.as_str()),
        (SourceShown::Same, "Up to date")
    );
    assert!(!shown.on_disk, "not looked at yet");

    let found = taller(harness.app.project());
    let stat = file_changed(&mut harness, &found);
    let shown = source(&harness, &block);
    assert_eq!(
        (shown.shown, shown.state.as_str()),
        (SourceShown::Changed, "Changed")
    );
    assert!(shown.on_disk);
    assert!(shown.can_open, "a model's name, read as a model");

    harness
        .app
        .links_mut()
        .seen("models/block.stl", None, || panic!("nothing to read"));
    let shown = source(&harness, &block);
    assert_eq!(
        (shown.shown, shown.state.as_str()),
        (SourceShown::Missing, "Not found")
    );
    assert!(!shown.on_disk);

    let later = dc_app::links::FileStat {
        bytes: stat.bytes + 1,
        modified: None,
    };
    for _ in 0..2 {
        harness
            .app
            .links_mut()
            .seen("models/block.stl", Some(later), || {
                Err("it ends early".into())
            });
    }
    let shown = source(&harness, &block);
    assert_eq!(shown.shown, SourceShown::Unreadable);
    assert_eq!(shown.state, "Cannot be read: it ends early");
    assert!(shown.on_disk, "it is there, to be shown in its folder");
    assert!(
        !shown.can_open,
        "a model's name on a file that did not read as one is not opened"
    );

    // A project can record any name. One that is no model's is never
    // handed to the system to open, even once it has been read: the
    // system runs a `.command`.
    for hostile in [
        "tray.command",
        "tray.app",
        "tray.exe",
        "tray.lnk",
        "tray.desktop",
    ] {
        let model = harness.app.project().models[0].clone();
        harness
            .run(Command::RelinkModel {
                id: model.id.clone(),
                source: Some(dc_project::ModelSource {
                    path: hostile.into(),
                    ..model.source.clone().unwrap()
                }),
            })
            .expect("relinked");
        for _ in 0..2 {
            harness
                .app
                .links_mut()
                .seen(hostile, Some(later), || Ok(found.stamp));
        }
        let shown = source(&harness, &block);
        assert!(shown.on_disk, "{hostile} is there");
        assert!(!shown.can_open, "{hostile} is not opened");
    }
    let model = harness.app.project().models[0].clone();
    harness
        .run(Command::RelinkModel {
            id: model.id.clone(),
            source: Some(dc_project::ModelSource {
                path: "tray.STL".into(),
                ..model.source.clone().unwrap()
            }),
        })
        .expect("relinked");
    for _ in 0..2 {
        harness
            .app
            .links_mut()
            .seen("tray.STL", Some(later), || Ok(found.stamp));
    }
    assert!(source(&harness, &block).can_open, "whatever its case");

    // The switch.
    harness
        .run(Command::SetModel {
            id: ModelId::new("m1"),
            edit: ModelEdit::Follow(true),
        })
        .expect("followed");
    assert!(source(&harness, &block).follow);

    // A network path: not followed, with the reason and the warning.
    let model = harness.app.project().models[0].clone();
    let network = dc_project::ModelSource {
        path: r"\\host\share\block.stl".into(),
        ..model.source.clone().unwrap()
    };
    harness
        .run(Command::RelinkModel {
            id: model.id.clone(),
            source: Some(network),
        })
        .expect("relinked");
    let shown = source(&harness, &block);
    assert_eq!(shown.path, r"\\host\share\block.stl");
    assert_eq!(shown.shown, SourceShown::NotFollowed);
    assert_eq!(
        shown.state,
        "Not followed: a network path is opened only when you name the file"
    );
    assert!(!shown.on_disk);
    assert!(
        shown.problems.text().contains("a network path"),
        "{}",
        shown.problems.text()
    );

    // No file at all.
    harness
        .run(Command::RelinkModel {
            id: model.id,
            source: None,
        })
        .expect("unlinked");
    let shown = source(&harness, &block);
    assert_eq!(
        (shown.shown, shown.path.as_str()),
        (SourceShown::None, "No file")
    );
    // The heightmap never had one.
    assert_eq!(
        source(&harness, &InstanceId::new("i3")).shown,
        SourceShown::None
    );
}

/// The ids of the instances operation `op` of `project` cuts.
fn cut_by(project: &Project, op: &str) -> Vec<InstanceId> {
    project
        .operations
        .iter()
        .find(|o| o.id().as_str() == op)
        .expect("the operation")
        .targets()
        .to_vec()
}

/// The definition instance `id` of `project` places.
fn definition_of(project: &Project, id: &InstanceId) -> dc_project::DefinitionId {
    project
        .instances
        .iter()
        .find(|i| i.id == *id)
        .expect("the instance")
        .definition
        .clone()
}

/// Phase 6's copies that carry their operations (capability 127a) and
/// phase 7's clip that carries its model, together: a copied model is
/// pasted with its model and joins the Surface Rough and Surface Finish
/// that cut it, as a pasted shape joins its Profile. With Linked Copies
/// on it shares its source's definition, and so its model; off, its
/// definition is its own and names the same model. Cut and pasted, the
/// model comes back and the surface operations take the pasted shape
/// again. In another project the model comes with it and no operation
/// there takes it, though that project has an `o2` and an `o3` of its
/// own.
#[test]
fn a_pasted_model_joins_the_surface_operations_that_cut_it() {
    let block = InstanceId::new("i2");
    for link in [dc_app::CopyLink::Linked, dc_app::CopyLink::Own] {
        let mut app = relief().app;
        app.prefs_mut().copy_link = link;
        app.select(Selection::Instances(vec![block.clone()]));
        assert_eq!(app.copy_selection(), 1);
        app.paste(None).expect("pasted");
        let pasted = app.selection().instances()[0].clone();
        let project = app.project();
        for op in ["o2", "o3"] {
            assert_eq!(
                cut_by(project, op),
                [block.clone(), InstanceId::new("i3"), pasted.clone()],
                "{op}, {link:?}"
            );
        }
        assert_eq!(project.models.len(), 2, "{link:?}: one model");
        let shared = definition_of(project, &pasted) == definition_of(project, &block);
        assert_eq!(shared, link == dc_app::CopyLink::Linked, "{link:?}");
        assert_eq!(
            project.definitions[&definition_of(project, &pasted)].model,
            Some(ModelId::new("m1"))
        );
        assert!(no_errors(project), "{link:?}");

        // Cut with its copy: the model goes, and so do the targets.
        app.select(Selection::Instances(vec![block.clone(), pasted]));
        app.cut_selection().expect("cut");
        let project = app.project();
        assert_eq!(project.models.len(), 1, "{link:?}");
        assert_eq!(cut_by(project, "o2"), [InstanceId::new("i3")]);
        app.paste(None).expect("pasted back");
        let back = app.selection().instances().to_vec();
        let project = app.project();
        assert_eq!(project.models.len(), 2, "{link:?}: the model is back");
        for op in ["o2", "o3"] {
            let mut want = vec![InstanceId::new("i3")];
            want.extend(back.iter().cloned());
            assert_eq!(cut_by(project, op), want, "{op}, {link:?}");
        }
        assert!(no_errors(project), "{link:?}");

        // Another project: the model, and no operation.
        let mut other = relief_project();
        other.models[0].name = "Slab".into();
        let other = dc_project::save(&other).expect("saves");
        app.open(other.as_bytes(), None).expect("opens");
        app.paste(None).expect("pasted into another project");
        let project = app.project();
        assert_eq!(project.models.len(), 3, "{link:?}: the block came too");
        for op in ["o2", "o3"] {
            assert_eq!(
                cut_by(project, op),
                [InstanceId::new("i2"), InstanceId::new("i3")],
                "{op}, {link:?}: nothing joined"
            );
        }
        assert!(no_errors(project), "{link:?}");
    }
}

/// An Alt-drag of a model is a linked copy whatever the option (phase
/// 6): it shares the definition, so the model, and is cut by the same
/// surface operations. A Top set on one linked copy is the other's too,
/// as linked copies share their top and bottom.
#[test]
fn an_alt_drag_of_a_model_is_a_linked_copy_cut_as_it_is() {
    let block = InstanceId::new("i2");
    let mut harness = relief();
    harness.app.prefs_mut().copy_link = dc_app::CopyLink::Own;
    harness
        .run(Command::drag_copy(
            vec![block.clone()],
            dc_geometry::Transform::translate(0.0, -40.0),
        ))
        .expect("an Alt-drag copy");
    let copy = harness.app.selection().instances()[0].clone();
    let project = harness.app.project();
    assert_eq!(
        definition_of(project, &copy),
        definition_of(project, &block)
    );
    assert_eq!(project.models.len(), 2);
    for op in ["o2", "o3"] {
        assert!(cut_by(project, op).contains(&copy), "{op}");
    }
    assert_eq!(heights(&harness, copy.as_str()), (6.0, 2.0));
    assert!(no_errors(project));

    harness
        .run(Command::SetModel {
            id: ModelId::new("m1"),
            edit: ModelEdit::Top {
                instance: copy.clone(),
                top_mm: 1.0,
            },
        })
        .expect("a new Top");
    assert_eq!(heights(&harness, copy.as_str()), (5.0, 1.0));
    assert_eq!(
        heights(&harness, "i2"),
        (5.0, 1.0),
        "the linked copy follows"
    );
}

/// Deleting copies of a model: the model stays while any copy, linked
/// or with a definition of its own, still places it, and the surface
/// operations keep the copies that are left; with the last one the
/// model goes, and the operations stay, without it.
#[test]
fn a_models_last_copy_takes_the_model_with_it() {
    let block = InstanceId::new("i2");
    for link in [dc_app::CopyLink::Linked, dc_app::CopyLink::Own] {
        let mut harness = relief();
        let operations = harness.app.project().operations.len();
        harness
            .run(Command::DuplicateInstances {
                ids: vec![block.clone()],
                link,
            })
            .expect("a copy");
        let copy = harness.app.project().instances.last().unwrap().id.clone();
        harness
            .run(Command::DeleteInstances(vec![block.clone()]))
            .expect("deleted");
        let project = harness.app.project();
        assert_eq!(project.models.len(), 2, "{link:?}: the copy keeps it");
        assert_eq!(
            cut_by(project, "o2"),
            [InstanceId::new("i3"), copy.clone()],
            "{link:?}"
        );
        assert!(no_errors(project), "{link:?}");
        harness
            .run(Command::DeleteInstances(vec![copy]))
            .expect("deleted");
        let project = harness.app.project();
        assert_eq!(project.models.len(), 1, "{link:?}: gone with the last");
        assert_eq!(project.operations.len(), operations, "{link:?}");
        for op in ["o2", "o3"] {
            assert_eq!(cut_by(project, op), [InstanceId::new("i3")], "{link:?}");
        }
    }
}

/// Properties head a selection with what it is (phase 6): a model is a
/// *Model*, not the *Path* its outline would be read as; two are
/// *Models*, and a model with a drawn shape is *Mixed shapes*.
#[test]
fn a_models_properties_are_headed_model() {
    let project = relief_project();
    let strings = dc_app::Strings::english();
    let kind = |ids: &[&str]| {
        let ids: Vec<InstanceId> = ids.iter().map(|id| InstanceId::new(*id)).collect();
        dc_app::shape::kind(&project, &strings, &ids)
    };
    assert_eq!(kind(&["i2"]).as_deref(), Some("Model"));
    assert_eq!(kind(&["i2", "i3"]).as_deref(), Some("Models"));
    assert_eq!(kind(&["i1", "i2"]).as_deref(), Some("Mixed shapes"));
}
