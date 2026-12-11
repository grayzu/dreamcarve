// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Placing (`docs/specs/phase-7/design.md`, "Test plan → Placing (slice
//! 6)"; functional spec, acceptance 162 to 165 and 169): a mesh and a
//! heightmap placed on the stock, a model sized, moved in Z and stood
//! another way, and a Profile cut round a model's outline. The files are
//! `tests/fixtures/models/`; the shapes are `dc_geometry`'s exact ones.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    reason = "test code reports failure by panicking; a shape's f64 corners are written as a file's f32"
)]

mod imported_transform;
mod tabs;
mod update;
mod view;

use dc_project::Depth;
use std::path::Path;

use dc_geometry::mesh::shapes;
use dc_geometry::{Point, Point3, Rect, Transform, TriMesh, assert_approx_eq};
use dc_import::model::{Gray16, HeightsFile, MeshBody, MeshFile, ModelFormat, RawMesh, read_mesh};
use dc_project::test_support::{profile_mut, sample_project};
use dc_project::{
    DefinitionId, FeatureInstance, GroupId, InstanceId, MeshUnits, ModelId, ModelShape, Project,
    UpAxis, validate,
};

use super::*;
use crate::ProgramSplit;

/// How high the tabs of the Profile round a model stand above the
/// stock's bottom, mm.
const TAB_TOP_MM: f64 = 3.0;

/// What two lengths may differ by and be one, mm.
const TOL_MM: f64 = 1e-9;

/// `tests/fixtures/models/cube.stl`: a 10 × 10 × 10 cube with a corner
/// at the origin, 684 bytes.
const CUBE_STL: &[u8] = include_bytes!("../../../../tests/fixtures/models/cube.stl");

/// The sample project with a stock `thickness_mm` thick.
pub(super) fn stocked(thickness_mm: f64) -> Project {
    let mut project = sample_project();
    project.stock.thickness_mm = Some(thickness_mm);
    project
}

/// The cube's file, as its reader gives it: one body, no units.
pub(super) fn cube_file() -> MeshFile {
    read_mesh(CUBE_STL, ModelFormat::Stl).expect("the cube reads")
}

/// `mesh` as one body of a file that states no units.
pub(super) fn body(mesh: &TriMesh) -> MeshBody {
    let positions = mesh
        .positions()
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    MeshBody {
        name: None,
        mesh_f32: RawMesh::new(positions, mesh.triangles().to_vec()).expect("a mesh"),
        placement: None,
    }
}

/// A file of `meshes`, one body each, stating no units.
pub(super) fn file_of(meshes: &[TriMesh]) -> MeshFile {
    MeshFile {
        bodies: meshes.iter().map(body).collect(),
        units: None,
        notes: Vec::new(),
    }
}

/// A mesh named `name`, in millimetres, Z up.
pub(super) fn in_mm(name: &str) -> MeshChoice {
    MeshChoice {
        name: name.to_owned(),
        units: Some(MeshUnits::Mm),
        up: UpAxis::Z,
        flipped: false,
    }
}

/// `project` with `file` added in millimetres as `name`, and the new
/// instances.
pub(super) fn with_mesh(
    project: &Project,
    file: &MeshFile,
    name: &str,
) -> (Project, Vec<FeatureInstance>) {
    let placed = place_mesh(project, file, &in_mm(name), None).expect("the mesh is placed");
    let next = add(project, &placed).expect("the models are added");
    (next, placed.instances)
}

/// The instance `id` of `project`.
pub(super) fn instance<'a>(project: &'a Project, id: &InstanceId) -> &'a FeatureInstance {
    project
        .instances
        .iter()
        .find(|i| i.id == *id)
        .expect("the instance")
}

/// The two heights of the instance `id`, top then bottom.
pub(super) fn heights(project: &Project, id: &InstanceId) -> (f64, f64) {
    let instance = instance(project, id);
    (
        instance.z_top_mm.expect("a top"),
        instance.z_bottom_mm.expect("a bottom"),
    )
}

/// The bounds of the outline the definition `id` holds.
pub(super) fn outline_bounds(project: &Project, id: &DefinitionId) -> Rect {
    project.definitions[id]
        .profiles
        .iter()
        .filter_map(dc_geometry::Polyline::bounds)
        .reduce(|all, one| all.including(one.min).including(one.max))
        .expect("an outline")
}

fn assert_rect(got: Rect, want: (f64, f64, f64, f64), what: &str) {
    for (g, w, side) in [
        (got.min.x, want.0, "min x"),
        (got.min.y, want.1, "min y"),
        (got.max.x, want.2, "max x"),
        (got.max.y, want.3, "max y"),
    ] {
        assert!((g - w).abs() <= 1e-6, "{what} {side}: {g}, not {w}");
    }
}

/// Functional 128 and 129, acceptance 162: an STL says nothing of its
/// units, so it is refused until the user does; then the cube is one
/// model, with the definition that holds its outline (a 10 mm square,
/// counter-clockwise) and one instance: the file's origin at the stock's
/// bottom-left corner, its top at the stock top (12) and its bottom its
/// own height below (2). The project it is added to is valid. In inches
/// the same file is 254 mm a side.
#[test]
fn a_mesh_lands_at_the_corner_with_its_top_at_the_stock_top() {
    let project = stocked(12.0);
    let file = cube_file();
    let unsaid = MeshChoice {
        units: None,
        ..in_mm("cube")
    };
    assert!(
        matches!(
            place_mesh(&project, &file, &unsaid, None),
            Err(JobError::ModelUnits)
        ),
        "an STL without units is refused"
    );

    let placed = place_mesh(&project, &file, &in_mm("cube"), None).expect("placed");
    let [model] = placed.models.as_slice() else {
        panic!("one model, not {:?}", placed.models);
    };
    let [definition] = placed.definitions.as_slice() else {
        panic!("one definition");
    };
    let [instance] = placed.instances.as_slice() else {
        panic!("one instance");
    };
    assert!(placed.group.is_none(), "one body is not a group");
    // The sample project holds `d1` and `i1`.
    assert_eq!(model.id, ModelId::new("m1"));
    assert_eq!(definition.id, DefinitionId::new("d2"));
    assert_eq!(instance.id, InstanceId::new("i2"));
    assert_eq!(model.name, "cube");
    assert_eq!(model.source, None);
    assert_eq!(definition.model, Some(model.id.clone()));
    assert_eq!(definition.shape, None);
    assert_eq!(instance.definition, definition.id);
    assert_eq!(instance.transform, Transform::IDENTITY);
    assert_approx_eq!(instance.z_top_mm.unwrap(), 12.0, TOL_MM);
    assert_approx_eq!(instance.z_bottom_mm.unwrap(), 2.0, TOL_MM);
    let [outline] = definition.profiles.as_slice() else {
        panic!("one outline, not {:?}", definition.profiles);
    };
    assert!(outline.is_closed());
    assert_approx_eq!(outline.signed_area_mm2(), 100.0, 1e-6);
    assert_rect(outline.bounds().unwrap(), (0.0, 0.0, 10.0, 10.0), "outline");

    let next = add(&project, &placed).expect("added");
    let errors: Vec<_> = validate(&next)
        .into_iter()
        .filter(dc_project::Problem::is_error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    // The ids are taken now: the same placement is not added twice.
    assert!(matches!(
        add(&next, &placed),
        Err(JobError::ModelIdTaken { .. })
    ));

    let inches = MeshChoice {
        units: Some(MeshUnits::Inch),
        ..in_mm("cube")
    };
    let placed = place_mesh(&project, &file, &inches, None).expect("placed in inches");
    assert_rect(
        placed.definitions[0].profiles[0].bounds().unwrap(),
        (0.0, 0.0, 254.0, 254.0),
        "outline in inches",
    );
    assert_approx_eq!(placed.instances[0].z_bottom_mm.unwrap(), 12.0 - 254.0, 1e-6);

    // 300 inches is past the 6 m a coordinate may be.
    let huge = file_of(&[shapes::block(
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(300.0, 10.0, 10.0),
    )]);
    assert!(matches!(
        place_mesh(&project, &huge, &inches, None),
        Err(JobError::ModelOutOfRange { .. })
    ));

    // No thickness yet: the model is placed all the same, its top at
    // the stock top, which stands at the stock's bottom until the
    // thickness is set (the maintainer's report on phase 7).
    let mut bare = project;
    bare.stock.thickness_mm = None;
    let placed = place_mesh(&bare, &file, &in_mm("cube"), None).expect("placed with no thickness");
    assert_approx_eq!(placed.instances[0].z_top_mm.unwrap(), 0.0, TOL_MM);
    assert_approx_eq!(placed.instances[0].z_bottom_mm.unwrap(), -10.0, TOL_MM);
}

/// The maintainer's report on phase 7: a model is added before the
/// stock has a thickness, or with a thickness of 0, as a drawing is.
/// Its Top (how far its highest point is below the stock top) is what
/// is kept: with no thickness the stock top is taken at the stock's
/// bottom, so a new model's top is at 0, and setting the thickness then
/// lifts it with the stock top, as a change of thickness does. A Top set
/// by hand before the thickness is kept too, for a mesh and for a
/// heightmap's Top and Depth, and taking the thickness away
/// again puts every model back where it was.
#[test]
fn a_model_added_before_the_thickness_follows_it() {
    for thickness_mm in [None, Some(0.0)] {
        let mut project = sample_project();
        project.stock.thickness_mm = thickness_mm;
        let (with_cube, placed) = with_mesh(&project, &cube_file(), "cube");
        let (cube, cube_id) = (ModelId::new("m1"), placed[0].id.clone());
        let read = placement(&with_cube, &cube_id).expect("a placement");
        assert_approx_eq!(read.top_mm.expect("a Top"), 0.0, TOL_MM);
        assert_approx_eq!(read.bottom_mm.expect("a bottom"), 10.0, TOL_MM);

        let placed = place_heightmap(
            &with_cube,
            &picture(2, 2, &[0, 65_535, 0, 65_535]),
            &relief(),
            None,
        )
        .expect("a heightmap with no thickness");
        let map_id = placed.instances[0].id.clone();
        let both = add(&with_cube, &placed).expect("added");
        assert_eq!(depth(&both, &map_id).unwrap(), Some(4.0));
        let read = placement(&both, &map_id).unwrap();
        assert_approx_eq!(read.top_mm.unwrap(), 1.0, TOL_MM);

        // The cube lowered by hand, 2 mm under the stock top.
        let top = ModelEdit::Top {
            instance: cube_id.clone(),
            top_mm: 2.0,
        };
        let lowered = edit(&both, &cube, &top).expect("a Top with no thickness");
        assert_eq!(heights(&lowered, &cube_id), (-2.0, -12.0));
        // Below 0 while there is no thickness is not below the stock:
        // the stock's own problem says what is missing.
        if thickness_mm.is_none() {
            let problems = dc_project::validate(&lowered);
            assert!(
                problems
                    .iter()
                    .all(|p| !matches!(p, dc_project::Problem::ModelBelowStock { .. })),
                "{problems:?}"
            );
            assert!(problems.contains(&dc_project::Problem::StockThicknessUnset));
        }

        // The thickness set: both keep their Top and lift with the top.
        let mut thick = lowered.clone();
        thick.stock.thickness_mm = Some(20.0);
        let thick = keep_tops(&thick, lowered.stock.thickness_mm);
        assert_eq!(heights(&thick, &cube_id), (18.0, 8.0));
        assert_approx_eq!(
            placement(&thick, &cube_id).unwrap().top_mm.unwrap(),
            2.0,
            TOL_MM
        );
        assert_eq!(heights(&thick, &map_id), (19.0, 15.0));
        assert_eq!(depth(&thick, &map_id).unwrap(), Some(4.0));
        let read = placement(&thick, &map_id).unwrap();
        assert_approx_eq!(read.top_mm.unwrap(), 1.0, TOL_MM);
        let errors: Vec<_> = dc_project::validate(&thick)
            .into_iter()
            .filter(dc_project::Problem::is_error)
            .collect();
        assert!(errors.is_empty(), "{errors:?}");

        // Taken away again: back where they were.
        let mut bare = thick.clone();
        bare.stock.thickness_mm = thickness_mm;
        assert_eq!(keep_tops(&bare, thick.stock.thickness_mm), lowered);
    }
}

/// Functional 130, acceptance 163: a file of two bodies is a group named
/// after the file with one model a body, each where the file puts it:
/// the second, 20 mm along X and 6 mm lower at its top, is 20 mm along
/// and 6 mm lower in the stock. Each records its body's index.
#[test]
fn several_bodies_make_a_group() {
    let project = stocked(12.0);
    let file = file_of(&[
        shapes::block(Point3::new(0.0, 0.0, 0.0), Point3::new(10.0, 10.0, 10.0)),
        shapes::block(Point3::new(20.0, 0.0, 0.0), Point3::new(25.0, 5.0, 4.0)),
    ]);
    let source = SourceFile {
        path: "pair.stl".into(),
        stamp: SourceStamp::of(b"pair"),
    };
    let placed = place_mesh(&project, &file, &in_mm("pair"), Some(&source)).expect("placed");
    let group = placed.group.as_ref().expect("a group");
    assert_eq!(group.id, GroupId::new("g1"));
    assert_eq!(group.name, "pair");
    let names: Vec<&str> = placed.models.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["pair 1", "pair 2"]);
    let bodies: Vec<u32> = placed
        .models
        .iter()
        .map(|m| m.source.as_ref().expect("a source").body)
        .collect();
    assert_eq!(bodies, [0, 1]);
    for instance in &placed.instances {
        assert_eq!(instance.group, Some(group.id.clone()), "{}", instance.name);
        assert_eq!(instance.transform, Transform::IDENTITY, "{}", instance.name);
    }
    let next = add(&project, &placed).expect("added");
    assert_rect(
        outline_bounds(&next, &placed.definitions[1].id),
        (20.0, 0.0, 25.0, 5.0),
        "the second body",
    );
    let (top, bottom) = heights(&next, &placed.instances[0].id);
    assert_approx_eq!(top, 12.0, TOL_MM);
    assert_approx_eq!(bottom, 2.0, TOL_MM);
    let (top, bottom) = heights(&next, &placed.instances[1].id);
    assert_approx_eq!(top, 6.0, TOL_MM);
    assert_approx_eq!(bottom, 2.0, TOL_MM);
    let errors: Vec<_> = validate(&next)
        .into_iter()
        .filter(dc_project::Problem::is_error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}

/// Functional 131, acceptance 164: with the lock on, a size typed for
/// one axis scales all three, about the middle of the model in plan and
/// from its top in Z; with it off, Z is set alone, and X sets the plan
/// alone (never stretched).
#[test]
fn size_locked_scales_three_and_unlocked_one() {
    let (project, placed) = with_mesh(&stocked(12.0), &cube_file(), "cube");
    let (model, id) = (ModelId::new("m1"), placed[0].id.clone());
    assert!(placement(&project, &id).unwrap().is_even());

    let size = |axis, size_mm, lock| ModelEdit::Size {
        instance: id.clone(),
        axis,
        size_mm,
        lock,
    };
    let doubled = edit(&project, &model, &size(SizeAxis::X, 20.0, SizeLock::Locked)).unwrap();
    let placed = placement(&doubled, &id).unwrap();
    for (got, axis) in placed.size_mm.into_iter().zip(["x", "y", "z"]) {
        assert!((got - 20.0).abs() <= TOL_MM, "{axis} is {got}");
    }
    assert!(placed.is_even());
    let (top, bottom) = heights(&doubled, &id);
    assert_approx_eq!(top, 12.0, TOL_MM);
    assert_approx_eq!(bottom, -8.0, TOL_MM);
    // About the cube's middle, (5, 5): the corner goes to (−5, −5).
    let corner = instance(&doubled, &id)
        .transform
        .apply(Point::new(0.0, 0.0));
    assert_approx_eq!(corner.x, -5.0, TOL_MM);
    assert_approx_eq!(corner.y, -5.0, TOL_MM);

    let shallow = edit(
        &doubled,
        &model,
        &size(SizeAxis::Z, 5.0, SizeLock::Unlocked),
    )
    .unwrap();
    let placed = placement(&shallow, &id).unwrap();
    assert_approx_eq!(placed.size_mm[0], 20.0, TOL_MM);
    assert_approx_eq!(placed.size_mm[1], 20.0, TOL_MM);
    assert_approx_eq!(placed.size_mm[2], 5.0, TOL_MM);
    assert!(!placed.is_even());
    let (top, bottom) = heights(&shallow, &id);
    assert_approx_eq!(top, 12.0, TOL_MM);
    assert_approx_eq!(bottom, 7.0, TOL_MM);
    assert_eq!(
        instance(&shallow, &id).transform,
        instance(&doubled, &id).transform,
        "Z alone leaves the plan"
    );

    let narrow = edit(
        &shallow,
        &model,
        &size(SizeAxis::Y, 10.0, SizeLock::Unlocked),
    )
    .unwrap();
    let placed = placement(&narrow, &id).unwrap();
    assert_approx_eq!(placed.size_mm[0], 10.0, TOL_MM);
    assert_approx_eq!(placed.size_mm[1], 10.0, TOL_MM);
    assert_approx_eq!(placed.size_mm[2], 5.0, TOL_MM);

    for bad in [0.0, -3.0, f64::NAN] {
        assert!(
            matches!(
                edit(&project, &model, &size(SizeAxis::X, bad, SizeLock::Locked)),
                Err(JobError::ModelSetting { .. })
            ),
            "a size of {bad}"
        );
    }
    // A shape's instance is no instance of the model.
    let other = ModelEdit::Size {
        instance: InstanceId::new("i1"),
        axis: SizeAxis::X,
        size_mm: 20.0,
        lock: SizeLock::Locked,
    };
    assert!(edit(&project, &model, &other).is_err());
}

/// Functional 131, acceptance 164: Top 2 mm puts the highest point 2 mm
/// under the stock top and keeps the model's height; a thicker stock
/// then lifts the model with its top, so its Top is still 2.
#[test]
fn top_is_measured_from_the_stock_top_and_follows_the_thickness() {
    let (project, placed) = with_mesh(&stocked(12.0), &cube_file(), "cube");
    let (model, id) = (ModelId::new("m1"), placed[0].id.clone());
    let read = placement(&project, &id).unwrap();
    assert_approx_eq!(read.top_mm.unwrap(), 0.0, TOL_MM);
    assert_approx_eq!(read.bottom_mm.unwrap(), 10.0, TOL_MM);

    let top = ModelEdit::Top {
        instance: id.clone(),
        top_mm: 2.0,
    };
    let lowered = edit(&project, &model, &top).unwrap();
    let (z_top, z_bottom) = heights(&lowered, &id);
    assert_approx_eq!(z_top, 10.0, TOL_MM);
    assert_approx_eq!(z_bottom, 0.0, TOL_MM);
    let read = placement(&lowered, &id).unwrap();
    assert_approx_eq!(read.top_mm.unwrap(), 2.0, TOL_MM);
    assert_approx_eq!(read.size_mm[2], 10.0, TOL_MM);

    let mut thicker = lowered.clone();
    thicker.stock.thickness_mm = Some(20.0);
    let thicker = keep_tops(&thicker, lowered.stock.thickness_mm);
    let (z_top, z_bottom) = heights(&thicker, &id);
    assert_approx_eq!(z_top, 18.0, TOL_MM);
    assert_approx_eq!(z_bottom, 8.0, TOL_MM);
    assert_approx_eq!(
        placement(&thicker, &id).unwrap().top_mm.unwrap(),
        2.0,
        TOL_MM
    );
    // The sample's rectangle is a shape: its heights are its own.
    let (shape_top, shape_bottom) = heights(&thicker, &InstanceId::new("i1"));
    assert_approx_eq!(shape_top, 6.0, TOL_MM);
    assert_approx_eq!(shape_bottom, 0.0, TOL_MM);
}

/// Functional 129 and 131, acceptance 162 and 164: a 10 × 20 × 30 block
/// stood with its Y up is 10 × 30 in plan and 20 tall; its outline is
/// made again, both linked copies follow, and each keeps its transform,
/// its top and its Z scale (the second copy, at half height, stays at
/// half). Four quarter turns about X bring the outline back.
#[test]
fn standing_a_mesh_another_way_remakes_the_outline_and_keeps_the_top() {
    let file = file_of(&[shapes::block(
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(10.0, 20.0, 30.0),
    )]);
    let (mut project, placed) = with_mesh(&stocked(40.0), &file, "block");
    let model = ModelId::new("m1");
    let first = placed[0].id.clone();
    // A linked copy, moved, at half the model's height.
    let mut copy = placed[0].clone();
    copy.id = InstanceId::new("i9");
    copy.transform = Transform::translate(50.0, 0.0);
    copy.z_bottom_mm = Some(40.0 - 15.0);
    let second = copy.id.clone();
    project.instances.push(copy);

    let stood = edit(&project, &model, &ModelEdit::Up(UpAxis::Y)).unwrap();
    let definition = &placed[0].definition;
    // (x, y, z) → (x, −z, y): 10 wide, from −30 to 0 in Y.
    assert_rect(
        outline_bounds(&stood, definition),
        (0.0, -30.0, 10.0, 0.0),
        "Y up",
    );
    let (top, bottom) = heights(&stood, &first);
    assert_approx_eq!(top, 40.0, TOL_MM);
    assert_approx_eq!(bottom, 20.0, TOL_MM);
    let (top, bottom) = heights(&stood, &second);
    assert_approx_eq!(top, 40.0, TOL_MM);
    assert_approx_eq!(bottom, 30.0, TOL_MM);
    assert_eq!(
        instance(&stood, &second).transform,
        Transform::translate(50.0, 0.0)
    );

    let flipped = edit(&project, &model, &ModelEdit::Flipped(true)).unwrap();
    // (x, −y, −z): the plan is mirrored in Y, the height the same.
    assert_rect(
        outline_bounds(&flipped, definition),
        (0.0, -20.0, 10.0, 0.0),
        "flipped",
    );
    assert_approx_eq!(heights(&flipped, &first).1, 10.0, TOL_MM);

    let inches = edit(&project, &model, &ModelEdit::Units(MeshUnits::Inch)).unwrap();
    assert_rect(
        outline_bounds(&inches, definition),
        (0.0, 0.0, 254.0, 508.0),
        "inches",
    );
    assert_approx_eq!(heights(&inches, &first).1, 40.0 - 762.0, 1e-6);

    let mut turned = project.clone();
    for quarter in 1..=4 {
        let turn = ModelEdit::Turn {
            x_deg: 90.0 * f64::from(quarter),
            y_deg: 0.0,
        };
        turned = edit(&turned, &model, &turn).unwrap();
        if quarter == 1 {
            // About the box's middle: 30 deep in Y now, 20 tall.
            let bounds = outline_bounds(&turned, definition);
            assert_approx_eq!(bounds.height_mm(), 30.0, 1e-6);
            assert_approx_eq!(heights(&turned, &first).1, 20.0, 1e-6);
        }
    }
    assert_rect(
        outline_bounds(&turned, definition),
        (0.0, 0.0, 10.0, 20.0),
        "four quarter turns",
    );
    assert_approx_eq!(heights(&turned, &first).1, 10.0, 1e-6);

    // A heightmap's settings are not a mesh's.
    assert!(matches!(
        edit(&project, &model, &ModelEdit::Invert),
        Err(JobError::ModelKind { .. })
    ));
}

/// A picture of `samples`, top row first.
pub(super) fn picture(width_px: u32, height_px: u32, samples: &[u16]) -> HeightsFile {
    HeightsFile {
        picture: Gray16 {
            width_px,
            height_px,
            samples: samples.to_vec(),
        },
        value_range: None,
        notes: Vec::new(),
    }
}

/// A heightmap named `relief`, 20 mm wide, its top 1 mm below the stock
/// top and 4 mm deep, white the top, linear and not smoothed.
pub(super) fn relief() -> HeightmapChoice {
    HeightmapChoice {
        name: "relief".into(),
        width_mm: 20.0,
        height_mm: None,
        top_mm: 1.0,
        depth_mm: 4.0,
        inverted: false,
        gamma: 1.0,
        smoothing_px: 0.0,
    }
}

/// The maintainer's case (2026-12-09): on an 18 mm stock a heightmap
/// with Top 0 and Depth 5 spans 13 to 18 mm, and nothing is said of it.
#[test]
fn top_0_and_depth_5_on_an_18_mm_stock() {
    let project = stocked(18.0);
    let choice = HeightmapChoice {
        top_mm: 0.0,
        depth_mm: 5.0,
        ..relief()
    };
    let file = picture(2, 2, &[0, 65_535, 21_845, 43_690]);
    let placed = place_heightmap(&project, &file, &choice, None).expect("placed");
    let id = placed.instances[0].id.clone();
    let next = add(&project, &placed).expect("added");
    assert_eq!(heights(&next, &id), (18.0, 13.0));
    let read = placement(&next, &id).unwrap();
    assert_approx_eq!(read.top_mm.unwrap(), 0.0, TOL_MM);
    assert_approx_eq!(read.bottom_mm.unwrap(), 5.0, TOL_MM);
    let said: Vec<_> = validate(&next)
        .into_iter()
        .filter(|problem| {
            matches!(
                problem,
                dc_project::Problem::ModelAboveStock { .. }
                    | dc_project::Problem::ModelBelowStock { .. }
            )
        })
        .collect();
    assert!(said.is_empty(), "{said:?}");
}

/// Functional 132, acceptance 165, on a 2 × 2 picture under a 12 mm
/// stock: Top 1 and Depth 4 are the instance's two heights, 11 and 7,
/// and white is the top; Invert makes white the low end and moves
/// neither height; Top moves the model keeping its Depth, and Depth
/// moves the bottom keeping the Top (the maintainer's decision of
/// 2026-12-09); a Depth of 0 or less is refused. The stored picture
/// keeps its 16-bit levels, width alone keeps the proportions, and the
/// outline is the footprint's rectangle.
#[test]
fn top_depth_and_invert_place_a_heightmap() {
    let project = stocked(12.0);
    // Black, white; a third, two thirds.
    let file = picture(2, 2, &[0, 65_535, 21_845, 43_690]);
    let placed = place_heightmap(&project, &file, &relief(), None).expect("placed");
    let (model, id) = (placed.models[0].id.clone(), placed.instances[0].id.clone());
    let ModelShape::Heightmap(heightmap) = &placed.models[0].shape else {
        panic!("a heightmap");
    };
    assert!(heightmap.white_is_high);
    assert_approx_eq!(heightmap.width_mm, 20.0, TOL_MM);
    assert_approx_eq!(heightmap.height_mm, 20.0, TOL_MM);
    assert_eq!(heightmap.picture.header().expect("a PNG").bit_depth, 16);
    let levels = placed.models[0]
        .local_heights()
        .expect("readable")
        .expect("heights");
    assert_approx_eq!(levels.sample(0, 1).unwrap(), 21_845.0 / 65_535.0, 1e-12);
    assert_rect(
        placed.definitions[0].profiles[0].bounds().unwrap(),
        (0.0, 0.0, 20.0, 20.0),
        "the footprint",
    );
    assert_eq!(placed.instances[0].transform, Transform::IDENTITY);

    let next = add(&project, &placed).expect("added");
    assert_eq!(heights(&next, &id), (11.0, 7.0));
    assert_eq!(depth(&next, &id).unwrap(), Some(4.0));
    // The white pixel (column 1 of the top row) is at the top.
    let (top, bottom) = heights(&next, &id);
    let white_mm = bottom + levels.sample(1, 0).unwrap() * (top - bottom);
    assert_approx_eq!(white_mm, 11.0, TOL_MM);
    let errors: Vec<_> = validate(&next)
        .into_iter()
        .filter(dc_project::Problem::is_error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");

    // Invert: white the low end, the model where it was.
    let inverted = edit(&next, &model, &ModelEdit::Invert).unwrap();
    let ModelShape::Heightmap(heightmap) = &inverted.models[0].shape else {
        panic!("a heightmap");
    };
    assert!(!heightmap.white_is_high);
    assert_eq!(heights(&inverted, &id), heights(&next, &id));
    let placed_inverted = place_heightmap(
        &project,
        &file,
        &HeightmapChoice {
            inverted: true,
            ..relief()
        },
        None,
    )
    .expect("placed inverted");
    assert_eq!(placed_inverted.models[0].shape, inverted.models[0].shape);

    // Top moves the model whole; Depth keeps the top.
    let lowered = ModelEdit::Top {
        instance: id.clone(),
        top_mm: 3.0,
    };
    let lowered = edit(&next, &model, &lowered).unwrap();
    assert_eq!(heights(&lowered, &id), (9.0, 5.0));
    assert_eq!(depth(&lowered, &id).unwrap(), Some(4.0));
    let deeper = ModelEdit::Depth {
        instance: id.clone(),
        depth_mm: 6.5,
    };
    let deeper = edit(&lowered, &model, &deeper).unwrap();
    assert_eq!(heights(&deeper, &id), (9.0, 2.5));
    assert_approx_eq!(
        placement(&deeper, &id).unwrap().top_mm.unwrap(),
        3.0,
        TOL_MM
    );

    // No height is refused, typed or placed.
    for depth_mm in [0.0, -5.0, f64::NAN] {
        let flat = ModelEdit::Depth {
            instance: id.clone(),
            depth_mm,
        };
        assert!(
            matches!(
                edit(&next, &model, &flat),
                Err(JobError::ModelSetting {
                    field: "depth_mm",
                    ..
                })
            ),
            "{depth_mm}"
        );
        let level = HeightmapChoice {
            depth_mm,
            ..relief()
        };
        assert!(matches!(
            place_heightmap(&project, &file, &level, None),
            Err(JobError::ModelSetting {
                field: "depth_mm",
                ..
            })
        ));
    }
    // A Depth on a mesh is refused.
    let (with_cube, cubes) = with_mesh(&project, &cube_file(), "cube");
    let cube_depth = ModelEdit::Depth {
        instance: cubes[0].id.clone(),
        depth_mm: 2.0,
    };
    assert!(edit(&with_cube, &ModelId::new("m1"), &cube_depth).is_err());

    // Width alone keeps a 4 × 2 picture's proportions; so does a new
    // width typed later, and the outline follows.
    let wide = picture(4, 2, &[0, 1, 2, 3, 4, 5, 6, 7]);
    let placed = place_heightmap(&project, &wide, &relief(), None).expect("placed");
    let next = add(&project, &placed).expect("added");
    assert_rect(
        outline_bounds(&next, &placed.definitions[0].id),
        (0.0, 0.0, 20.0, 10.0),
        "by proportion",
    );
    let wider = ModelEdit::Footprint {
        width_mm: Some(30.0),
        height_mm: None,
    };
    let wider = edit(&next, &placed.models[0].id, &wider).unwrap();
    assert_rect(
        outline_bounds(&wider, &placed.definitions[0].id),
        (0.0, 0.0, 30.0, 15.0),
        "retyped",
    );

    // The curve and the smoothing are held to their ranges, and change
    // the heights, not the stored picture.
    let model = placed.models[0].id.clone();
    assert!(edit(&next, &model, &ModelEdit::Gamma(0.0)).is_err());
    assert!(edit(&next, &model, &ModelEdit::Smoothing { smoothing_px: 51.0 }).is_err());
    let curved = edit(&next, &model, &ModelEdit::Gamma(2.0)).unwrap();
    let smoothed = edit(&curved, &model, &ModelEdit::Smoothing { smoothing_px: 1.0 }).unwrap();
    let (ModelShape::Heightmap(before), ModelShape::Heightmap(after)) =
        (&next.models[0].shape, &smoothed.models[0].shape)
    else {
        panic!("heightmaps");
    };
    assert_eq!(before.picture, after.picture);
    assert_approx_eq!(after.gamma, 2.0, TOL_MM);
    assert_approx_eq!(after.smoothing_px, 1.0, TOL_MM);
}

/// Functional 136, acceptance 169: a model records its file relative to
/// the project, with `/`, when the file is beside or below it, and as it
/// is given otherwise; and with it the file's length and the FNV-1a hash
/// of its bytes (the published test vectors: the empty input and `a`),
/// the body's index, and Update automatically off.
#[test]
fn a_model_records_its_source_relative_to_the_project() {
    let job = Path::new("work").join("job");
    let project_file = job.join("plaque.dcv");
    assert_eq!(
        source_path(&project_file, &job.join("relief.stl")),
        "relief.stl"
    );
    assert_eq!(
        source_path(&project_file, &job.join("models").join("relief.stl")),
        "models/relief.stl"
    );
    let elsewhere = Path::new("work").join("library").join("relief.stl");
    assert_eq!(
        source_path(&project_file, &elsewhere),
        elsewhere.to_string_lossy()
    );
    // A project named with no folder is in the working directory.
    assert_eq!(
        source_path(Path::new("plaque.dcv"), Path::new("relief.stl")),
        "relief.stl"
    );

    assert_eq!(SourceStamp::of(b"").hex(), "cbf29ce484222325");
    assert_eq!(SourceStamp::of(b"a").hex(), "af63dc4c8601ec8c");
    let stamp = SourceStamp::of(CUBE_STL);
    assert_eq!(stamp.bytes, 684);

    let source = SourceFile {
        path: source_path(&project_file, &job.join("models").join("cube.stl")),
        stamp,
    };
    let placed =
        place_mesh(&stocked(12.0), &cube_file(), &in_mm("cube"), Some(&source)).expect("placed");
    let recorded = placed.models[0].source.as_ref().expect("a source");
    assert_eq!(recorded.path, "models/cube.stl");
    assert_eq!(recorded.bytes, 684);
    assert_eq!(recorded.fnv1a_64, stamp.hex());
    assert_eq!(recorded.fnv1a_64.len(), 16);
    assert_eq!(recorded.body, 0);
    assert!(!recorded.follow);
}

/// Functional 134: a Profile names a model's outline as it names a
/// shape. The sample project's outside Profile, with its request for
/// four tabs, is pointed at the cube placed at (30, 30) in a 12 mm
/// stock: it builds without an error, the toolpath is safe, every cut in
/// the material is a tool radius outside the cube's 10 mm square, the
/// last pass reaches the stock's bottom, and it rises over tabs 3 mm
/// tall, which the same Profile without its request does not.
#[test]
fn a_profile_cuts_round_a_models_outline_with_tabs() {
    let (mut project, placed) = with_mesh(&stocked(12.0), &cube_file(), "cube");
    let id = placed[0].id.clone();
    for instance in &mut project.instances {
        if instance.id == id {
            instance.transform = Transform::translate(30.0, 30.0);
        }
    }
    let radius_mm = project.tools[0].diameter_mm / 2.0;
    {
        let profile = profile_mut(&mut project);
        profile.targets = vec![id];
        profile.depth = Some(Depth::Mm(12.0));
        // Between two of the 2 mm passes, so that only a tab puts the
        // tool there.
        profile.tabs.as_mut().expect("a tab request").height_mm = TAB_TOP_MM;
    }

    let cut = |project: &Project| {
        let built = crate::build(project, ProgramSplit::ProjectDefault, "2026-12-01");
        assert!(
            built.findings.errors.is_empty(),
            "{:?}",
            built.findings.errors
        );
        assert_eq!(built.programs.len(), 1);
        let [run] = built
            .generated
            .expect("generated")
            .try_into()
            .expect("one run");
        run
    };
    let run = cut(&project);
    dc_cam::test_support::assert_safe(&run.toolpath, &project, &run.op);

    let square = Rect {
        min: Point::new(30.0, 30.0),
        max: Point::new(40.0, 40.0),
    };
    let outside_mm = |p: Point3| {
        let dx = (square.min.x - p.x).max(p.x - square.max.x);
        let dy = (square.min.y - p.y).max(p.y - square.max.y);
        if dx > 0.0 && dy > 0.0 {
            dx.hypot(dy)
        } else {
            dx.max(dy)
        }
    };
    // A toolpath's Z is above the stock's bottom: 12 is the top.
    let mut lowest_mm = 12.0_f64;
    for (k, mv) in run.toolpath.moves.iter().enumerate() {
        if mv.to.z < 12.0 {
            assert!(
                (outside_mm(mv.to) - radius_mm).abs() <= 1e-6,
                "move {k} is not a tool radius outside the model: {mv:?}"
            );
        }
        lowest_mm = lowest_mm.min(mv.to.z);
    }
    assert_approx_eq!(lowest_mm, 0.0, 1e-9);

    // Moves that end on a tab's top: no pass is at that height.
    let over_tabs = |moves: &[crate::Move]| {
        moves
            .iter()
            .filter(|mv| (mv.to.z - TAB_TOP_MM).abs() <= 1e-9)
            .count()
    };
    assert!(
        over_tabs(&run.toolpath.moves) >= 4,
        "{} moves over tabs",
        over_tabs(&run.toolpath.moves)
    );
    profile_mut(&mut project).tabs = None;
    let free = cut(&project);
    assert_eq!(over_tabs(&free.toolpath.moves), 0);
}
