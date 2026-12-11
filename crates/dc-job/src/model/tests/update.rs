// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Links (`docs/specs/phase-7/design.md`, "Test plan → Links (slices
//! 13–14)"; functional spec, capabilities 136 to 139, acceptance 169 to
//! 171, S27): a model updated from its file keeps what the user did, a
//! file of several bodies updates the model of the body that changed,
//! and a source that has changed and not been taken is a warning.

use std::path::Path;
use std::sync::Arc;

use dc_geometry::mesh::shapes;
use dc_geometry::{Point3, Transform, TriMesh, assert_approx_eq};
use dc_import::model::{MeshFile, ModelFormat, read_mesh};
use dc_project::test_support::{sample_surface_finish, sample_surface_rough, tool_ball_3_175};
use dc_project::{InstanceId, ModelId, ModelShape, Operation, Project};

use super::super::{
    HeightmapChoice, Located, ModelEdit, NotFollowed, Recorded, Reread, SizeAxis, SizeLock,
    SourceFile, SourceStamp, SourceState, add, apply_update, classify, edit, locate, place_added,
    place_heightmap, place_mesh, plain_name, relink, relinked, source_lines, source_path, update,
};
use super::{TOL_MM, body, cube_file, file_of, heights, in_mm, instance, picture, relief, stocked};
use crate::error::JobError;

/// `tests/fixtures/models/two-items-inch.3mf`: one 1 × 2 × 3 inch block
/// placed by two build items, the second a quarter turn about Z and
/// 5 inches along X.
const PAIR_3MF: &[u8] = include_bytes!("../../../../../tests/fixtures/models/two-items-inch.3mf");

/// A box from the origin, mm.
fn block(x: f64, y: f64, z: f64) -> TriMesh {
    shapes::block(Point3::new(0.0, 0.0, 0.0), Point3::new(x, y, z))
}

/// The file `name` holding `text`: what a project records of it.
fn file_named(name: &str, text: &[u8]) -> SourceFile {
    SourceFile {
        path: name.to_owned(),
        stamp: SourceStamp::of(text),
    }
}

/// A 20 mm stock with the mesh `mesh` added from `tray.stl`, then
/// worked on as a user works on it: turned a quarter turn about X, moved
/// and turned in plan, made `height_mm` tall with the lock off, and
/// named by a Surface Rough and a Surface Finish. The file's bytes are
/// `text`.
fn worked_tray(mesh: &TriMesh, text: &[u8], height_mm: f64) -> Project {
    let mut project = stocked(20.0);
    project.tools.push(tool_ball_3_175());
    let placed = place_mesh(
        &project,
        &file_of(std::slice::from_ref(mesh)),
        &in_mm("tray"),
        Some(&file_named("tray.stl", text)),
    )
    .expect("placed");
    let (model, placing) = (placed.models[0].id.clone(), placed.instances[0].id.clone());
    let mut project = add(&project, &placed).expect("added");
    project = edit(
        &project,
        &model,
        &ModelEdit::Turn {
            x_deg: 90.0,
            y_deg: 0.0,
        },
    )
    .expect("turned");
    for instance in &mut project.instances {
        if instance.id == placing {
            instance.transform = Transform::rotate(0.5).then(Transform::translate(40.0, 25.0));
        }
    }
    project = edit(
        &project,
        &model,
        &ModelEdit::Size {
            instance: placing.clone(),
            axis: SizeAxis::Z,
            size_mm: height_mm,
            lock: SizeLock::Unlocked,
        },
    )
    .expect("made shallower");
    let mut rough = sample_surface_rough();
    rough.targets = vec![placing.clone()];
    let mut finish = sample_surface_finish();
    finish.targets = vec![placing];
    project.operations.push(Operation::SurfaceRough(rough));
    project.operations.push(Operation::SurfaceFinish(finish));
    project
}

/// The mesh model `id` of `project`.
fn mesh_of<'a>(project: &'a Project, id: &str) -> &'a dc_project::MeshModel {
    let model = project
        .models
        .iter()
        .find(|m| m.id.as_str() == id)
        .expect("the model");
    match &model.shape {
        ModelShape::Mesh(mesh) => mesh,
        ModelShape::Heightmap(_) | ModelShape::Contour(_) => panic!("{id} is no mesh"),
    }
}

/// Acceptance 170, capability 138. A 30 × 20 × 4 tray, stood on its
/// long edge (a quarter turn about X: 20 tall), moved and turned in
/// plan, squashed to half its height (10 mm) and named by a rough and a
/// finish, is updated from a file whose tray is 28 deep, so 28 tall as
/// it stands.
///
/// - Its transform, its top, its turn, units, Up and flip, both
///   operations and every tool are what they were.
/// - It keeps its scale: half of 28 is 14, grown down from the top.
/// - It records the new file's fingerprint and holds the new payload.
/// - The project is, value for value, the one built afresh from the
///   taller file with the same work done to it.
#[test]
fn update_keeps_placement_turn_scale_and_operations() {
    let before = worked_tray(&block(30.0, 20.0, 4.0), b"low", 10.0);
    let tall = block(30.0, 28.0, 4.0);
    let stamp = SourceStamp::of(b"tall");
    let found = update(
        &before,
        "tray.stl",
        &Reread::Mesh(file_of(std::slice::from_ref(&tall))),
        stamp,
    )
    .expect("the update is worked out");
    assert_eq!(found.path, "tray.stl");
    assert_eq!(found.stamp, stamp);
    assert!(found.same.is_empty() && found.added.is_empty() && found.gone.is_empty());
    let [change] = found.changes.as_slice() else {
        panic!("one model changes: {:?}", found.changes);
    };
    assert_eq!(change.id, ModelId::new("m1"));
    assert_eq!(change.name, "tray");
    assert_approx_eq!(change.z_mm.0, 10.0, TOL_MM);
    assert_approx_eq!(change.z_mm.1, 14.0, TOL_MM);
    assert!(change.z_changed());

    let after = apply_update(&before, &found).expect("the update is made");
    let placing = InstanceId::new("i2");
    let (was, is) = (instance(&before, &placing), instance(&after, &placing));
    assert_eq!(is.transform, was.transform, "the placement in plan");
    let (top_before, bottom_before) = heights(&before, &placing);
    let (top, bottom) = heights(&after, &placing);
    assert_approx_eq!(top, top_before, 0.0);
    assert_approx_eq!(top_before - bottom_before, 10.0, TOL_MM);
    assert_approx_eq!(top - bottom, 14.0, TOL_MM);
    let (old, new) = (mesh_of(&before, "m1"), mesh_of(&after, "m1"));
    assert_approx_eq!(new.turn_x_deg, 90.0, 0.0);
    assert_approx_eq!(new.turn_y_deg, old.turn_y_deg, 0.0);
    assert_eq!(
        (new.units, new.up, new.flipped),
        (old.units, old.up, old.flipped)
    );
    assert_ne!(new.data, old.data, "the payload is the file's");
    assert_eq!(after.operations, before.operations, "both operations");
    assert_eq!(after.tools, before.tools);
    let source = after.models[0].source.as_ref().expect("a source");
    assert!(stamp.is_of(source), "{source:?}");
    assert_eq!(source.path, "tray.stl");
    assert_ne!(
        after.models[0].key(),
        before.models[0].key(),
        "what generation reads of the model has changed"
    );

    let fresh = worked_tray(&tall, b"tall", 14.0);
    assert_eq!(
        after, fresh,
        "the project built afresh from the taller file"
    );
    // The same file again changes nothing.
    let again =
        update(&after, "tray.stl", &Reread::Mesh(file_of(&[tall])), stamp).expect("worked out");
    assert!(again.changes.is_empty(), "{:?}", again.changes);
    assert_eq!(apply_update(&after, &again).expect("applied"), after);
}

/// Capability 138: *a tray made 4 mm deeper in the modeller is 4 mm
/// deeper here*. The 10 mm cube with its top at the top of a 12 mm stock
/// becomes 14 tall: its top stays at 12 and its bottom goes from 2 to
/// −2, and the line says so. A model scaled to half its height grows by
/// half. A wider box changes the outline, and a wedge in the same box
/// changes neither, which is said too.
#[test]
fn a_taller_mesh_grows_down_from_its_top() {
    let source = file_named("cube.stl", b"cube");
    let placed =
        place_mesh(&stocked(12.0), &cube_file(), &in_mm("cube"), Some(&source)).expect("placed");
    let project = add(&stocked(12.0), &placed).expect("added");
    let placing = placed.instances[0].id.clone();
    let reread = |mesh: TriMesh| Reread::Mesh(file_of(&[mesh]));
    let stamp = SourceStamp::of(b"other");

    let found = update(
        &project,
        "cube.stl",
        &reread(block(10.0, 10.0, 14.0)),
        stamp,
    )
    .expect("worked out");
    assert_eq!(found.changes[0].line(), "Z 10.000 → 14.000 mm");
    assert!(!found.changes[0].outline_changed);
    let taller = apply_update(&project, &found).expect("applied");
    let (top, bottom) = heights(&taller, &placing);
    assert_approx_eq!(top, 12.0, 0.0);
    assert_approx_eq!(bottom, -2.0, TOL_MM);

    let half = edit(
        &project,
        &placed.models[0].id,
        &ModelEdit::Size {
            instance: placing.clone(),
            axis: SizeAxis::Z,
            size_mm: 5.0,
            lock: SizeLock::Unlocked,
        },
    )
    .expect("halved");
    let found =
        update(&half, "cube.stl", &reread(block(10.0, 10.0, 14.0)), stamp).expect("worked out");
    assert_eq!(found.changes[0].line(), "Z 5.000 → 7.000 mm");
    let (top, bottom) = heights(&apply_update(&half, &found).expect("applied"), &placing);
    assert_approx_eq!(top, 12.0, 0.0);
    assert_approx_eq!(bottom, 5.0, TOL_MM);

    let found = update(
        &project,
        "cube.stl",
        &reread(block(16.0, 10.0, 14.0)),
        stamp,
    )
    .expect("worked out");
    assert_eq!(
        found.changes[0].line(),
        "Z 10.000 → 14.000 mm · outline changed"
    );
    let found = update(
        &project,
        "cube.stl",
        &reread(block(16.0, 10.0, 10.0)),
        stamp,
    )
    .expect("worked out");
    assert_eq!(found.changes[0].line(), "outline changed");
    let wedge = shapes::wedge(10.0, 10.0, 10.0).mesh().clone();
    let found = update(&project, "cube.stl", &reread(wedge), stamp).expect("worked out");
    assert_eq!(found.changes[0].line(), "surface changed");
    assert!(!found.changes[0].z_changed());
}

/// The fixture's two bodies placed in a 100 mm stock from `pair.3mf`,
/// and the file as it was read.
fn pair() -> (Project, MeshFile) {
    let file = read_mesh(PAIR_3MF, ModelFormat::ThreeMf).expect("the pair reads");
    assert_eq!(file.bodies.len(), 2);
    let project = stocked(100.0);
    let mut choice = in_mm("pair");
    // A 3MF states its unit.
    choice.units = None;
    let placed = place_mesh(
        &project,
        &file,
        &choice,
        Some(&file_named("pair.3mf", PAIR_3MF)),
    )
    .expect("placed");
    (add(&project, &placed).expect("added"), file)
}

/// Acceptance 171, first half: a 3MF whose second build item changed
/// updates the second model only. The first keeps its very payload (the
/// same allocation) and everything else, and records the file's new
/// fingerprint with the second, so neither is offered again.
#[test]
fn the_second_body_alone_is_updated() {
    let (before, mut file) = pair();
    file.bodies[1] = body(&shapes::block(
        Point3::new(127.0, 0.0, 0.0),
        Point3::new(160.0, 30.0, 50.0),
    ));
    let stamp = SourceStamp::of(b"second changed");
    let found = update(&before, "pair.3mf", &Reread::Mesh(file), stamp).expect("worked out");
    let changed: Vec<&str> = found.changes.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(changed, ["m2"]);
    assert_eq!(found.same, [ModelId::new("m1")]);
    assert!(found.added.is_empty() && found.gone.is_empty());
    assert!(!found.is_empty());

    let after = apply_update(&before, &found).expect("applied");
    assert!(
        Arc::ptr_eq(&mesh_of(&before, "m1").data, &mesh_of(&after, "m1").data),
        "the first model's payload is untouched"
    );
    assert_eq!(after.models[0].shape, before.models[0].shape);
    assert_ne!(after.models[1].shape, before.models[1].shape);
    for model in &after.models {
        assert!(stamp.is_of(model.source.as_ref().expect("a source")));
    }
    let first = &before.instances[before.instances.len() - 2].id;
    assert_eq!(instance(&after, first), instance(&before, first));
    let second = &before.instances[before.instances.len() - 1].id;
    let (top_before, _) = heights(&before, second);
    let (top, bottom) = heights(&after, second);
    assert_approx_eq!(top, top_before, 0.0);
    assert_approx_eq!(top - bottom, 50.0, 1e-4);
}

/// Acceptance 171, second half. A third body in the file is offered and
/// not added: the update leaves the project's models as they are, and
/// placing it is its own step, which makes a model that records the
/// body's index, stands as its file's others do and joins their group.
/// A body that has gone is listed and its model left exactly as it was,
/// the old fingerprint included, so it goes on being reported.
#[test]
fn a_new_body_is_offered_and_a_gone_one_listed() {
    let (before, file) = pair();
    let mut grown = file.clone();
    grown.bodies.push(body(&shapes::block(
        Point3::new(0.0, 100.0, 0.0),
        Point3::new(20.0, 120.0, 10.0),
    )));
    let stamp = SourceStamp::of(b"a third body");
    let found = update(&before, "pair.3mf", &Reread::Mesh(grown), stamp).expect("worked out");
    assert!(found.changes.is_empty(), "{:?}", found.changes);
    assert_eq!(found.same.len(), 2);
    let indices: Vec<u32> = found.added.iter().map(|added| added.index).collect();
    assert_eq!(indices, [2]);
    let after = apply_update(&before, &found).expect("applied");
    assert_eq!(after.models.len(), 2, "nothing is added unasked");

    let placed = place_added(&after, &found).expect("the new body is placed");
    let [model] = placed.models.as_slice() else {
        panic!("one model: {:?}", placed.models);
    };
    assert_eq!(model.id, ModelId::new("m3"));
    assert_eq!(model.name, "pair 3");
    let source = model.source.as_ref().expect("a source");
    assert_eq!((source.path.as_str(), source.body), ("pair.3mf", 2));
    assert!(stamp.is_of(source));
    let (ModelShape::Mesh(new), old) = (&model.shape, mesh_of(&after, "m1")) else {
        panic!("a mesh");
    };
    assert_eq!(
        (new.units, new.up, new.flipped),
        (old.units, old.up, old.flipped)
    );
    assert!(placed.group.is_none(), "no second group");
    let group = after.instances.last().expect("an instance").group.clone();
    assert!(group.is_some());
    assert_eq!(placed.instances[0].group, group);
    let (top, bottom) = (
        placed.instances[0].z_top_mm.expect("a top"),
        placed.instances[0].z_bottom_mm.expect("a bottom"),
    );
    assert_approx_eq!(top, 100.0, TOL_MM);
    assert_approx_eq!(top - bottom, 10.0, 1e-4);
    let with_third = add(&after, &placed).expect("added");
    assert_eq!(with_third.models.len(), 3);
    // Read again, the third body has its model: nothing more is offered.
    let mut grown = file.clone();
    grown.bodies.push(body(&shapes::block(
        Point3::new(0.0, 100.0, 0.0),
        Point3::new(20.0, 120.0, 10.0),
    )));
    let again = update(&with_third, "pair.3mf", &Reread::Mesh(grown), stamp).expect("worked out");
    assert!(again.added.is_empty() && again.changes.is_empty());

    let mut shrunk = file;
    shrunk.bodies.truncate(1);
    let stamp = SourceStamp::of(b"one body");
    let found = update(&before, "pair.3mf", &Reread::Mesh(shrunk), stamp).expect("worked out");
    assert_eq!(found.gone, [ModelId::new("m2")]);
    assert_eq!(found.same, [ModelId::new("m1")]);
    assert!(found.changes.is_empty() && found.added.is_empty());
    let after = apply_update(&before, &found).expect("applied");
    assert_eq!(
        after.models[1], before.models[1],
        "the gone body's model stays"
    );
    assert_eq!(after.instances, before.instances);
    assert!(stamp.is_of(after.models[0].source.as_ref().expect("a source")));
}

/// Capability 138: *a heightmap updates the same way and keeps its
/// width, depths, curve and smoothing*. A 2 × 2 picture 20 mm wide with
/// a curve and a smoothing set is updated from a 4 × 4 one: the
/// footprint, the two heights, which end is high, the curve and the
/// smoothing are what they were, and the picture is the file's. From a
/// picture of other proportions (4 × 2) the width stays and the height
/// follows. The same picture again is no change.
#[test]
fn a_heightmap_keeps_its_depths() {
    let project = stocked(12.0);
    let source = file_named("relief.png", b"small");
    let small = picture(2, 2, &[0, 65_535, 20_000, 40_000]);
    let placed = place_heightmap(&project, &small, &relief(), Some(&source)).expect("placed");
    let (model, placing) = (placed.models[0].id.clone(), placed.instances[0].id.clone());
    let mut before = add(&project, &placed).expect("added");
    before = edit(&before, &model, &ModelEdit::Gamma(2.0)).expect("curved");
    before = edit(&before, &model, &ModelEdit::Smoothing { smoothing_px: 1.0 }).expect("smoothed");
    before = edit(&before, &model, &ModelEdit::Invert).expect("inverted");
    let shape_of = |project: &Project| match &project.models[0].shape {
        ModelShape::Heightmap(heightmap) => heightmap.clone(),
        ModelShape::Mesh(_) | ModelShape::Contour(_) => panic!("a heightmap"),
    };

    let large: Vec<u16> = (0..16_u16).map(|k| k * 4000).collect();
    let stamp = SourceStamp::of(b"large");
    let found = update(
        &before,
        "relief.png",
        &Reread::Heights(picture(4, 4, &large)),
        stamp,
    )
    .expect("worked out");
    assert_eq!(found.changes.len(), 1);
    assert_eq!(found.changes[0].line(), "surface changed");
    let after = apply_update(&before, &found).expect("applied");
    let (was, is) = (shape_of(&before), shape_of(&after));
    assert_ne!(is.picture, was.picture, "the picture is the file's");
    assert_eq!(is.picture.header().expect("a header").width_px, 4);
    assert_approx_eq!(is.width_mm, 20.0, 0.0);
    assert_approx_eq!(is.height_mm, 20.0, 0.0);
    assert_approx_eq!(is.gamma, 2.0, 0.0);
    assert_approx_eq!(is.smoothing_px, 1.0, 0.0);
    assert_eq!(is.white_is_high, was.white_is_high);
    assert_eq!(instance(&after, &placing), instance(&before, &placing));
    assert_eq!(after.definitions, before.definitions);
    assert!(stamp.is_of(after.models[0].source.as_ref().expect("a source")));

    let wide: Vec<u16> = (0..8_u16).map(|k| k * 8000).collect();
    let found = update(
        &before,
        "relief.png",
        &Reread::Heights(picture(4, 2, &wide)),
        stamp,
    )
    .expect("worked out");
    assert_eq!(found.changes[0].line(), "outline changed");
    let after = apply_update(&before, &found).expect("applied");
    let is = shape_of(&after);
    assert_approx_eq!(is.width_mm, 20.0, 0.0);
    assert_approx_eq!(is.height_mm, 10.0, TOL_MM);
    assert_eq!(heights(&after, &placing), heights(&before, &placing));

    let found = update(&before, "relief.png", &Reread::Heights(small), stamp).expect("worked out");
    assert!(found.changes.is_empty());
    assert_eq!(found.same, [model]);
}

/// Capability 138 and its refusals. A file whose kind has changed (a
/// mesh's is now a picture, a heightmap's a mesh) is refused by name and
/// nothing is worked out; so is a file no model was read from. An update
/// worked out for a model that has since been stood another way, or
/// copied, is refused when it is applied: its heights were worked out
/// for the model as it was.
#[test]
fn an_update_is_refused_for_another_kind_and_for_a_model_changed_since() {
    let source = file_named("cube.stl", b"cube");
    let placed =
        place_mesh(&stocked(12.0), &cube_file(), &in_mm("cube"), Some(&source)).expect("placed");
    let project = add(&stocked(12.0), &placed).expect("added");
    let stamp = SourceStamp::of(b"other");
    let as_picture = Reread::Heights(picture(2, 2, &[0, 1, 2, 3]));
    match update(&project, "cube.stl", &as_picture, stamp) {
        Err(JobError::ModelKindChanged { path, name, .. }) => {
            assert_eq!((path.as_str(), name.as_str()), ("cube.stl", "cube"));
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    let taller = Reread::Mesh(file_of(&[block(10.0, 10.0, 14.0)]));
    assert!(matches!(
        update(&project, "other.stl", &taller, stamp),
        Err(JobError::NoModelFrom { .. })
    ));
    let on_its_side = edit(
        &project,
        &placed.models[0].id,
        &ModelEdit::Turn {
            x_deg: 30.0,
            y_deg: 0.0,
        },
    )
    .expect("turned");
    let found = update(&project, "cube.stl", &taller, stamp).expect("worked out");
    assert!(matches!(
        apply_update(&on_its_side, &found),
        Err(JobError::ModelChangedSince { .. })
    ));
    let mut moved = project.clone();
    for instance in &mut moved.instances {
        if instance.id == placed.instances[0].id {
            instance.z_top_mm = Some(11.0);
            instance.z_bottom_mm = Some(1.0);
        }
    }
    assert!(matches!(
        apply_update(&moved, &found),
        Err(JobError::ModelChangedSince { .. })
    ));
    let relinked_elsewhere = relink(&project, &placed.models[0].id, None).expect("unlinked");
    assert!(matches!(
        apply_update(&relinked_elsewhere, &found),
        Err(JobError::ModelChangedSince { .. })
    ));
    assert!(apply_update(&project, &found).is_ok());

    let heightmap = place_heightmap(
        &stocked(12.0),
        &picture(2, 2, &[0, 1, 2, 3]),
        &HeightmapChoice {
            name: "relief".into(),
            ..relief()
        },
        Some(&file_named("relief.png", b"p")),
    )
    .expect("placed");
    let project = add(&stocked(12.0), &heightmap).expect("added");
    assert!(matches!(
        update(&project, "relief.png", &taller, stamp),
        Err(JobError::ModelKindChanged { .. })
    ));
}

/// S27, capability 137, acceptance 169: a source that has changed and
/// not been taken is one warning a file, naming the file and its models
/// and saying what the program is made from; a source that is the same,
/// missing or unreadable is none. Updating clears it: the state of the
/// updated model against the file's fingerprint is `Same`.
#[test]
fn a_changed_source_is_a_warning_and_a_missing_one_is_not() {
    let (project, file) = pair();
    let cube = place_mesh(
        &project,
        &cube_file(),
        &in_mm("cube"),
        Some(&file_named("cube.stl", b"cube")),
    )
    .expect("placed");
    let project = add(&project, &cube).expect("added");
    let ids: Vec<ModelId> = project.models.iter().map(|m| m.id.clone()).collect();
    let stamp = SourceStamp::of(b"changed");
    let all = |state: &SourceState| -> Vec<(ModelId, SourceState)> {
        ids.iter().map(|id| (id.clone(), state.clone())).collect()
    };
    assert!(source_lines(&project, &all(&SourceState::Same)).is_empty());
    assert!(source_lines(&project, &all(&SourceState::Missing)).is_empty());
    assert!(source_lines(&project, &all(&SourceState::Unreadable("denied".into()))).is_empty());
    assert_eq!(
        source_lines(&project, &all(&SourceState::Changed(stamp))),
        [
            "warning: model_source_changed: pair.3mf has changed since `block` and `block` \
             were read from it. The program is made from the models in the project, not from \
             the file: run `dreamcarve model update` to take the file's.",
            "warning: model_source_changed: cube.stl has changed since `cube` was read from it. \
             The program is made from the model in the project, not from the file: run \
             `dreamcarve model update` to take the file's.",
        ]
    );
    let one = [(ids[2].clone(), SourceState::Changed(stamp))];
    assert_eq!(source_lines(&project, &one).len(), 1);

    let source = project.models[0].source.as_ref().expect("a source");
    assert_eq!(
        SourceState::of(source, SourceStamp::of(PAIR_3MF)),
        SourceState::Same
    );
    assert_eq!(SourceState::of(source, stamp), SourceState::Changed(stamp));
    let found = update(&project, "pair.3mf", &Reread::Mesh(file), stamp).expect("worked out");
    let after = apply_update(&project, &found).expect("applied");
    let source = after.models[0].source.as_ref().expect("a source");
    assert_eq!(SourceState::of(source, stamp), SourceState::Same);
}

/// Capabilities 136 and 139. A recorded path is found again from the
/// project's folder when it is relative, and is itself when it is
/// absolute; a project with no file has no folder to look in. Relinking
/// keeps the fingerprint of what the model was made from, its body and
/// its switch, so a file that holds something else is offered; a model
/// that had no file takes the file's fingerprint. Update automatically
/// is a switch on the source, and a model with no file has none.
#[test]
fn a_model_is_pointed_at_another_file_and_told_to_follow_it() {
    let folder = Path::new("work").join("job");
    assert_eq!(
        locate(Some(&folder), "models/cube.stl"),
        Located::File(folder.join("models").join("cube.stl"))
    );
    assert_eq!(locate(None, "models/cube.stl"), Located::NoFolder);
    let absolute = std::path::absolute(Path::new("cube.stl")).expect("a working directory");
    let recorded = absolute.to_string_lossy().into_owned();
    assert_eq!(
        locate(Some(&folder), &recorded),
        Located::File(absolute.clone())
    );
    assert_eq!(locate(None, &recorded), Located::File(absolute));

    let source = file_named("cube.stl", b"cube");
    let placed =
        place_mesh(&stocked(12.0), &cube_file(), &in_mm("cube"), Some(&source)).expect("placed");
    let project = add(&stocked(12.0), &placed).expect("added");
    let id = placed.models[0].id.clone();

    let following = edit(&project, &id, &ModelEdit::Follow(true)).expect("switched on");
    assert!(
        following.models[0]
            .source
            .as_ref()
            .expect("a source")
            .follow
    );
    let other = SourceStamp::of(b"another file");
    let moved = relinked(&following.models[0], "v2/cube.stl".into(), other);
    assert_eq!(moved.path, "v2/cube.stl");
    assert!(source.stamp.is_of(&moved), "the fingerprint is the model's");
    assert!(moved.follow);
    let pointed = relink(&following, &id, Some(&moved)).expect("relinked");
    assert_eq!(pointed.models[0].source, Some(moved));
    assert_eq!(pointed.models[0].shape, project.models[0].shape);

    let unlinked = relink(&project, &id, None).expect("unlinked");
    assert_eq!(unlinked.models[0].source, None);
    assert!(matches!(
        edit(&unlinked, &id, &ModelEdit::Follow(true)),
        Err(JobError::ModelWithoutSource { .. })
    ));
    let taken = relinked(&unlinked.models[0], "cube.stl".into(), other);
    assert!(other.is_of(&taken));
    assert_eq!((taken.body, taken.follow), (0, false));
    assert!(matches!(
        relink(&project, &ModelId::new("m9"), None),
        Err(JobError::UnknownModel { .. })
    ));
}

/// Capabilities 136 and 137, the security rule of "Algorithms → Links":
/// a project file can come from anyone, and what it records is read
/// without the user asking. Decided from the text alone, on every
/// system, with or without a folder:
///
/// - a network path and a device path are never followed;
/// - a relative path stays inside the project's folder: no `..`, with
///   either separator, no leading separator, no drive letter;
/// - none of them is a changed source, so none is a warning.
#[test]
fn a_network_a_device_and_an_escaping_path_are_not_followed() {
    let folder = Path::new("work").join("job");
    for (recorded, why) in [
        (r"\\fileserver\share\tray.stl", NotFollowed::Network),
        ("//fileserver/share/tray.stl", NotFollowed::Network),
        (r"\\?\C:\models\tray.stl", NotFollowed::Device),
        (r"\\.\COM1", NotFollowed::Device),
        (r"\\?\UNC\fileserver\share\tray.stl", NotFollowed::Device),
        ("//./pipe/tray", NotFollowed::Device),
        ("//?/C:/tray.stl", NotFollowed::Device),
        ("../tray.stl", NotFollowed::Outside),
        ("models/../../tray.stl", NotFollowed::Outside),
        (r"models\..\..\tray.stl", NotFollowed::Outside),
        (r"..\tray.stl", NotFollowed::Outside),
        ("..", NotFollowed::Outside),
        ("", NotFollowed::Outside),
    ] {
        for dir in [Some(folder.as_path()), None] {
            assert_eq!(
                locate(dir, recorded),
                Located::NotFollowed(why),
                "{recorded:?}"
            );
        }
    }
    // A drive letter with a root is an absolute local path on Windows,
    // followed there as any local file. Elsewhere it only looks
    // relative, as a bare drive and a lone leading backslash do on
    // every system, and none is joined to the folder.
    #[cfg(not(windows))]
    for recorded in [r"C:\models\tray.stl", "C:tray.stl", r"\models\tray.stl"] {
        assert_eq!(
            locate(Some(&folder), recorded),
            Located::NotFollowed(NotFollowed::Outside),
            "{recorded:?}"
        );
    }
    // Names that only contain dots are names.
    assert_eq!(
        locate(Some(&folder), "v1..2/tray.final.stl"),
        Located::File(folder.join("v1..2").join("tray.final.stl"))
    );
    assert_eq!(NotFollowed::Network.reason(), "network path, not followed");

    let source = file_named("//fileserver/share/cube.stl", b"cube");
    let placed =
        place_mesh(&stocked(12.0), &cube_file(), &in_mm("cube"), Some(&source)).expect("placed");
    let project = add(&stocked(12.0), &placed).expect("added");
    let state = SourceState::NotFollowed(NotFollowed::Network);
    assert!(source_lines(&project, &[(placed.models[0].id.clone(), state)]).is_empty());
}

/// The classifier of recorded paths, on every system the same (the
/// security rule of "Algorithms → Links"). A relative path is plain
/// names split at either separator: no empty part, no `.` or `..`, no
/// colon (a drive, an alternate stream), no control character, no
/// Windows device name with or without an extension, nothing ending in
/// a dot or a space. Pushing a part that is itself rooted would replace
/// the folder on Windows; no such part gets as far as being pushed.
#[test]
fn a_recorded_path_is_classified_from_its_text() {
    use NotFollowed::{Device, Network, Outside};
    for (recorded, why) in [
        ("../x.stl", Outside),
        ("a/../../x.stl", Outside),
        (r"..\x.stl", Outside),
        (r"a\..\..\x.stl", Outside),
        (r"a/C:\x.stl", Outside),
        ("C:x.stl", Outside),
        ("a/b:stream", Outside),
        ("a//b.stl", Outside),
        ("a/./b.stl", Outside),
        ("./b.stl", Outside),
        ("a/", Outside),
        (r"\models\x.stl", Outside),
        (r"\\host\share\x.stl", Network),
        ("//host/share/x.stl", Network),
        (r"/\host\share\x.stl", Network),
        (r"a/\\host\share\x.stl", Outside),
        (r"x/\\?\UNC\host\share", Outside),
        (r"\\?\C:\x.stl", Device),
        (r"\\.\COM1", Device),
        ("sub/NUL", Outside),
        ("sub/nul.stl", Outside),
        ("sub/com1.stl", Outside),
        ("LPT9", Outside),
        ("con", Outside),
        ("aux.tar.gz", Outside),
        ("PRN .txt", Outside),
        ("sub/tray\u{1}.stl", Outside),
        ("sub/tray\0.stl", Outside),
        ("sub/tray\u{7f}.stl", Outside),
        ("tray.stl.", Outside),
        ("tray.stl ", Outside),
        ("models /tray.stl", Outside),
        ("", Outside),
    ] {
        assert_eq!(
            classify(recorded),
            Recorded::NotFollowed(why),
            "{recorded:?}"
        );
        assert!(
            matches!(locate(Some(Path::new("job")), recorded), Located::NotFollowed(w) if w == why),
            "{recorded:?}"
        );
    }
    for (recorded, parts) in [
        ("tray.3mf", vec!["tray.3mf"]),
        ("models/tray.3mf", vec!["models", "tray.3mf"]),
        ("a/b/c.stl", vec!["a", "b", "c.stl"]),
        (r"a\b\c.stl", vec!["a", "b", "c.stl"]),
        ("v1..2/tray.final.stl", vec!["v1..2", "tray.final.stl"]),
        (
            "console/communal/null.stl",
            vec!["console", "communal", "null.stl"],
        ),
        ("com10.stl", vec!["com10.stl"]),
        ("été/plateau n°2.stl", vec!["été", "plateau n°2.stl"]),
    ] {
        assert_eq!(
            classify(recorded),
            Recorded::InsideProject(parts),
            "{recorded:?}"
        );
    }
    // Absolute by the text, on every system: a leading separator, and a
    // drive with a root. Followed only where the system calls it
    // absolute; elsewhere it is no path of this computer.
    for recorded in [
        "/home/jo/tray.stl",
        r"C:\models\tray.stl",
        "c:/models/tray.stl",
    ] {
        assert_eq!(
            classify(recorded),
            Recorded::LocalAbsolute(Path::new(recorded).to_path_buf()),
            "{recorded:?}"
        );
        let located = locate(Some(Path::new("job")), recorded);
        if Path::new(recorded).is_absolute() {
            assert_eq!(located, Located::File(Path::new(recorded).to_path_buf()));
        } else {
            assert_eq!(located, Located::NotFollowed(Outside), "{recorded:?}");
        }
    }
}

/// For any text at all, a path the classifier puts inside the project
/// is inside it: the file built from it starts with the folder and has
/// only plain names after it, as many as the parts. The texts are every
/// string of up to five pieces from an alphabet of what could matter:
/// names, dots, both separators, a colon, a drive, a device name, a
/// space and a control character.
#[test]
fn whatever_is_inside_the_project_stays_inside_it() {
    use std::path::Component;
    const PIECES: [&str; 14] = [
        "a", "b.stl", ".", "..", "/", "\\", ":", "C:", "NUL", "com1", " ", "\u{1}", "?", "host",
    ];
    let folder = Path::new("work").join("job");
    let depth = folder.components().count();
    let (mut inside, mut tried) = (0_u32, 0_u32);
    let mut indices = vec![0_usize];
    loop {
        let recorded: String = indices
            .iter()
            .map(|&i| PIECES.get(i).copied().unwrap_or_default())
            .collect();
        tried += 1;
        match (classify(&recorded), locate(Some(&folder), &recorded)) {
            (Recorded::InsideProject(parts), Located::File(file)) => {
                inside += 1;
                assert!(file.starts_with(&folder), "{recorded:?} → {file:?}");
                let below: Vec<Component<'_>> = file.components().skip(depth).collect();
                assert_eq!(below.len(), parts.len(), "{recorded:?} → {file:?}");
                for (component, part) in below.iter().zip(&parts) {
                    assert_eq!(
                        *component,
                        Component::Normal(part.as_ref()),
                        "{recorded:?} → {file:?}"
                    );
                    assert!(plain_name(part), "{recorded:?}: {part:?}");
                }
            }
            (Recorded::InsideProject(_), other) => {
                panic!("{recorded:?} is inside the project and located as {other:?}")
            }
            (Recorded::NotFollowed(why), located) => {
                assert_eq!(located, Located::NotFollowed(why), "{recorded:?}");
            }
            (Recorded::LocalAbsolute(_), located) => {
                assert!(
                    !matches!(&located, Located::File(file) if file.starts_with(&folder)),
                    "{recorded:?}"
                );
            }
        }
        // The next string: count up in base 14, then grow.
        let mut at = 0;
        loop {
            match indices.get_mut(at) {
                Some(index) if *index + 1 < PIECES.len() => {
                    *index += 1;
                    break;
                }
                Some(index) => {
                    *index = 0;
                    at += 1;
                }
                None => {
                    indices.push(0);
                    break;
                }
            }
        }
        if indices.len() > 5 {
            break;
        }
    }
    assert!(tried > 500_000, "{tried}");
    assert!(inside > 100, "{inside} of {tried} were inside");
}

/// What is recorded is what will be followed (capability 136): a file
/// below the project is recorded relative, with `/`, only when every
/// part of the way is a plain name. One that is not (a name with a
/// colon or a backslash, which some systems allow) is recorded as it
/// was given, absolute, so nothing recorded here is refused later.
#[test]
fn a_path_is_recorded_relative_only_when_it_will_be_followed() {
    let job = Path::new("work").join("job");
    let project_file = job.join("plaque.dcv");
    for name in ["tray.stl", "plateau n°2.stl"] {
        let recorded = source_path(&project_file, &job.join("models").join(name));
        assert_eq!(recorded, format!("models/{name}"));
        assert!(matches!(classify(&recorded), Recorded::InsideProject(_)));
    }
    for name in ["tray:v2.stl", "NUL.stl", "tray.stl.", r"a\b.stl"] {
        let file = job.join("models").join(name);
        assert_eq!(
            source_path(&project_file, &file),
            file.to_string_lossy(),
            "{name:?} is recorded as given"
        );
    }
}

/// Capability 136, security review of slice 14: *Open* hands a file to
/// the program the system opens it with, and the system runs a file
/// that is a program. So it is offered only for a recorded path that
/// is followed, whose name ends in a model format's extension (the
/// last one, whatever its case), and that this session has read as a
/// model. A project from a stranger that records `tray.command` beside
/// itself gets no Open.
#[test]
fn open_is_offered_only_for_a_model_file_that_was_read() {
    use crate::model::{is_model_name, may_open};
    for hostile in [
        "tray.command",
        "tray.app",
        "tray.exe",
        "tray.lnk",
        "tray.desktop",
        "tray.scpt",
        "tray.stl.command",
        "tray.stl.",
        "tray.stl ",
        "tray",
        ".stl/tray.sh",
        "stl",
        "",
    ] {
        assert!(!is_model_name(hostile), "{hostile:?}");
        assert!(!may_open(hostile, true), "{hostile:?}");
    }
    for model in [
        "tray.stl",
        "tray.STL",
        "models/tray.Obj",
        "a.b.3mf",
        "relief.png",
        "relief.JPG",
        "relief.jpeg",
        "dem.tif",
        "dem.TIFF",
        "/home/jo/tray.stl",
        r"C:\work\tray.stl",
    ] {
        assert!(is_model_name(model), "{model}");
    }
    assert!(may_open("tray.STL", true));
    assert!(
        !may_open("tray.stl", false),
        "a model's name on a file that did not read as one"
    );
    // A path that is never followed is never opened, whatever it names.
    for refused in [
        "//host/share/tray.stl",
        r"\\host\share\tray.stl",
        "../tray.stl",
        "models/NUL.stl",
    ] {
        assert!(!may_open(refused, true), "{refused}");
    }
}
