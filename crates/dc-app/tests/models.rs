// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Slice 6 of phase 7 (`docs/specs/phase-7/design.md`, "Slices → 6";
//! functional spec, capabilities 128 to 132 and 154): models take part
//! in undo. `AddModels` and `SetModel` are `dc_job::model`'s functions
//! under an undo step with a name, a locked instance is not sized or
//! moved, and a change of the stock's thickness keeps every model's Top.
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
use dc_app::{Command, CommandError, Selection};
use dc_geometry::assert_approx_eq;
use dc_import::model::{ModelFormat, read_mesh};
use dc_job::model::{MeshChoice, ModelEdit, SizeAxis, SizeLock, place_mesh, placement};
use dc_project::test_support::relief_project;
use dc_project::{InstanceId, MeshUnits, ModelId, Stock, UpAxis};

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
