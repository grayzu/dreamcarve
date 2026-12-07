// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! *Centre in thickness* (two-sided functional spec, capability 158;
//! `docs/specs/phase-7/two-sided-design.md`, "Linked models and
//! copies"): a model moved in Z, keeping its height, so that as much
//! stock is left above it as below it: its overall height, its bottom to
//! its top, centred in the stock's thickness (the maintainer's decision
//! of 2026-12-07). It always succeeds when the model is no taller than
//! the stock, and is refused by name when it is taller. Held on the three
//! generated two-faced shapes and on a heightmap.

use dc_geometry::Point;
use dc_geometry::mesh::shapes::{self, TwoFaced};
use dc_job::JobError;
use dc_job::model::{ModelEdit, edit};
use dc_project::test_support::relief_project;
use dc_project::{Flip, InstanceId, ModelId, Project, SideError, Sides};

use crate::common::{SPOON_AT, two_faced_project};

/// How equal the stock above and below the centred model is, and how
/// near its old height its height stays, mm.
const EQUAL_MM: f64 = 1e-9;

/// A case: its name, the shape, the stock's size and where in plan.
type Case = (&'static str, TwoFaced, (f64, f64, f64), Point);

fn cases() -> Vec<Case> {
    let (ball, _) = shapes::ball_in_block();
    vec![
        (
            "lens",
            shapes::lens(14.0, 6.0, 3.0, 48, 8),
            (40.0, 40.0, 15.0),
            Point::new(20.0, 20.0),
        ),
        ("ball", ball, (60.0, 60.0, 26.0), Point::new(0.0, 0.0)),
        (
            "spoon",
            shapes::two_sided_spoon(),
            (270.0, 80.0, 25.0),
            Point::new(SPOON_AT.0, SPOON_AT.1),
        ),
    ]
}

/// The project of a case, turned over by `flip`, its model's lowest
/// point `low_mm` above the bed.
fn placed(shape: &TwoFaced, stock: (f64, f64, f64), at: Point, low_mm: f64, flip: Flip) -> Project {
    two_faced_project(shape, stock, at, low_mm, flip, 0.0)
}

/// The relief's heightmap (`Terrain 1`, 3 mm high) in a two-sided stock
/// 12 mm thick, from `low_mm` above the bed.
fn heightmap(flip: Flip, low_mm: f64) -> (Project, ModelId, InstanceId) {
    let mut project = relief_project();
    project.stock.thickness_mm = Some(12.0);
    project.stock.sides = Sides::Two { flip };
    let instance = InstanceId::new("i3");
    let model = project.models[1].id.clone();
    let terrain = project
        .instances
        .iter_mut()
        .find(|i| i.id == instance)
        .expect("the terrain");
    terrain.z_bottom_mm = Some(low_mm);
    terrain.z_top_mm = Some(low_mm + 3.0);
    (project, model, instance)
}

fn centre(project: &Project, model: &ModelId, instance: &InstanceId) -> Result<Project, JobError> {
    edit(
        project,
        model,
        &ModelEdit::CentreInThickness {
            instance: instance.clone(),
        },
    )
}

fn centred(project: &Project) -> Result<Project, JobError> {
    centre(project, &project.models[0].id, &project.instances[0].id)
}

/// Holds one centring of instance `id` of `before` that gave `after`:
/// as much stock above the model as below it, its height kept, nothing
/// else moved, and a second centring changes nothing.
fn assert_centred(case: &str, before: &Project, after: &Project, model: &ModelId, id: &InstanceId) {
    let thickness_mm = after.stock.thickness_mm.unwrap();
    let height = |p: &Project| {
        let i = p.instances.iter().find(|i| i.id == *id).unwrap();
        (i.z_top_mm.unwrap(), i.z_bottom_mm.unwrap())
    };
    let ((top, bottom), (was_top, was_bottom)) = (height(after), height(before));
    let (above_mm, below_mm) = (thickness_mm - top, bottom);
    println!("measured: {case}: {above_mm:.9} above, {below_mm:.9} below");
    assert!(
        (above_mm - below_mm).abs() <= EQUAL_MM,
        "{case}: {above_mm} above, {below_mm} below"
    );
    assert!(
        ((top - bottom) - (was_top - was_bottom)).abs() <= EQUAL_MM,
        "{case}: the height is kept: {} for {}",
        top - bottom,
        was_top - was_bottom
    );
    assert!(top <= thickness_mm && bottom >= 0.0, "{case}: in the stock");
    let mut same = after.clone();
    let at = same.instances.iter().position(|i| i.id == *id).unwrap();
    same.instances[at] = before.instances[at].clone();
    assert_eq!(&same, before, "{case}: only the heights change");
    assert_eq!(
        &centre(after, model, id).unwrap(),
        after,
        "{case}: idempotent"
    );
}

/// Capability 158, as the maintainer decided on 2026-12-07: after
/// *Centre in thickness* the stock above the model and below it are
/// equal within 10⁻⁹ mm, the model keeps its height within 10⁻⁹ mm,
/// nothing else moves, and a second centring changes nothing. The lens,
/// the ball, the spoon (in 25 mm stock, 1.5 mm each way) and a
/// heightmap; from low in the stock and from high in it; both flips.
#[test]
fn centring_leaves_as_much_stock_above_the_model_as_below_it() {
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        for (what, shape, stock, at) in cases() {
            for low_mm in [0.25, 2.0] {
                let mut project = placed(&shape, stock, at, low_mm, flip);
                let height_mm = {
                    let i = &project.instances[0];
                    i.z_top_mm.unwrap() - i.z_bottom_mm.unwrap()
                };
                if low_mm > 1.0 {
                    let top = stock.2 - 0.25;
                    project.instances[0].z_top_mm = Some(top);
                    project.instances[0].z_bottom_mm = Some(top - height_mm);
                }
                let case = format!("{what}, {flip:?}, from {low_mm}");
                let after = centred(&project).unwrap_or_else(|e| panic!("{case}: {e}"));
                let (model, id) = (
                    project.models[0].id.clone(),
                    project.instances[0].id.clone(),
                );
                assert_centred(&case, &project, &after, &model, &id);
            }
        }
        for low_mm in [0.0, 8.5] {
            let (project, model, id) = heightmap(flip, low_mm);
            let case = format!("heightmap, {flip:?}, from {low_mm}");
            let after = centre(&project, &model, &id).unwrap_or_else(|e| panic!("{case}: {e}"));
            assert_centred(&case, &project, &after, &model, &id);
            let i = after.instances.iter().find(|i| i.id == id).unwrap();
            assert_eq!(
                (i.z_bottom_mm, i.z_top_mm),
                (Some(4.5), Some(7.5)),
                "{case}"
            );
        }
    }
}

/// It always succeeds when the model is no taller than the stock: the
/// lens, 9 mm high, in stock 9 mm thick (nothing left either way) and
/// 10 mm thick (half a millimetre each way). Refused by name, with
/// nothing changed, only when the model is taller (in 8 mm), with one
/// side (the command is not offered there) and for an instance that is
/// not the model's.
#[test]
fn centring_succeeds_whenever_the_model_fits_and_refuses_one_taller() {
    let lens = shapes::lens(14.0, 6.0, 3.0, 48, 8);
    let in_stock = |thickness_mm: f64| {
        placed(
            &lens,
            (40.0, 40.0, thickness_mm),
            Point::new(20.0, 20.0),
            0.0,
            Flip::LeftToRight,
        )
    };
    let height_mm = {
        let i = &in_stock(15.0).instances[0];
        i.z_top_mm.unwrap() - i.z_bottom_mm.unwrap()
    };
    assert!((height_mm - 9.0).abs() < 1e-3, "{height_mm}");
    for (thickness_mm, each_mm) in [(height_mm, 0.0), (10.0, (10.0 - height_mm) / 2.0)] {
        let project = in_stock(thickness_mm);
        let after = centred(&project).unwrap_or_else(|e| panic!("{thickness_mm}: {e}"));
        let i = &after.instances[0];
        assert!(
            (i.z_bottom_mm.unwrap() - each_mm).abs() <= EQUAL_MM,
            "{i:?}"
        );
        assert!(
            (thickness_mm - i.z_top_mm.unwrap() - each_mm).abs() <= EQUAL_MM,
            "{i:?}"
        );
    }

    let thin = in_stock(8.0);
    let refused = centred(&thin).unwrap_err();
    let JobError::ModelTallerThanStock {
        name,
        height_mm: tall_mm,
        thickness_mm,
    } = &refused
    else {
        panic!("{refused:?}");
    };
    assert!((tall_mm - height_mm).abs() < 1e-9 && (*thickness_mm - 8.0).abs() < 1e-12);
    assert_eq!(
        refused.to_string(),
        format!(
            "model `{name}` is {tall_mm:.3} mm tall, taller than the stock's 8.000 mm: make the \
             stock thicker, or the model smaller"
        )
    );

    let mut one_sided = in_stock(15.0);
    one_sided.stock.sides = Sides::One;
    assert!(matches!(
        centred(&one_sided),
        Err(JobError::Side(SideError::OneSided))
    ));

    let project = in_stock(15.0);
    let other = centre(&project, &project.models[0].id, &InstanceId::new("nowhere"));
    assert!(
        matches!(other, Err(JobError::NotAnInstanceOf { .. })),
        "{other:?}"
    );
}
