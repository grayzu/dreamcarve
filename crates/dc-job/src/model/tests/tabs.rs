// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A model's tabs through an update of its file (two-sided functional
//! spec, capability 170, acceptance 206;
//! `docs/specs/phase-7/two-sided-design.md`, "Linked models and copies"
//! and "Test plan → Links and copies (slice 35)"): each keeps its
//! fraction round the outline, laid off from the new outline's point
//! nearest the old first vertex mapped box to box; one whose place
//! cannot be worked out is left for validation, never dropped.

use dc_geometry::mesh::shapes;
use dc_geometry::{Point, Point3, Polyline, Rect, TriMesh, Vertex};
use dc_project::test_support::{sample_surface_finish, sample_surface_rough, tool_ball_3_175};
use dc_project::{Face, Flip, InstanceId, ModelTab, Operation, Problem, Project, Sides, TabId};

use super::super::{
    Reread, SourceFile, SourceStamp, add, apply_update, place_mesh, reseat_model_tab, update,
};
use super::{file_of, in_mm, stocked};

/// The fractions round the outline the four tabs stand at.
const FRACTIONS: [f64; 4] = [0.1, 0.35, 0.6, 0.85];

/// A box from `min` to `max`, mm.
fn block(min: (f64, f64, f64), max: (f64, f64, f64)) -> TriMesh {
    shapes::block(
        Point3::new(min.0, min.1, min.2),
        Point3::new(max.0, max.1, max.2),
    )
}

/// The box round every profile of `profiles`.
fn box_of(profiles: &[Polyline]) -> Rect {
    profiles
        .iter()
        .filter_map(Polyline::bounds)
        .reduce(|all, b| all.including(b.min).including(b.max))
        .expect("an outline")
}

/// `p` in the box `from` taken to the same place in the box `to`.
fn box_to_box(p: Point, from: Rect, to: Rect) -> Point {
    Point::new(
        to.min.x + (p.x - from.min.x) / from.width_mm() * to.width_mm(),
        to.min.y + (p.y - from.min.y) / from.height_mm() * to.height_mm(),
    )
}

/// A two-sided project, 30 mm thick, turned over left to right, with
/// `mesh` added from `part.stl` (whose bytes were `text`), four model
/// tabs on its outline at [`FRACTIONS`] of the way round, and a Surface
/// Rough on the top and a Surface Finish on the bottom naming it.
fn tabbed(mesh: &TriMesh, text: &[u8]) -> (Project, InstanceId) {
    let mut project = stocked(30.0);
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    project.tools.push(tool_ball_3_175());
    let placed = place_mesh(
        &project,
        &file_of(std::slice::from_ref(mesh)),
        &in_mm("part"),
        Some(&SourceFile {
            path: "part.stl".to_owned(),
            stamp: SourceStamp::of(text),
        }),
    )
    .expect("placed");
    let placing = placed.instances[0].id.clone();
    let mut project = add(&project, &placed).expect("added");
    let instance = project
        .instances
        .iter()
        .find(|i| i.id == placing)
        .expect("placed")
        .clone();
    let outline = project.definitions[&instance.definition].profiles[0].clone();
    project.model_tabs = FRACTIONS
        .iter()
        .enumerate()
        .map(|(k, f)| {
            let (at, _) = outline.point_at(f * outline.length_mm()).expect("on it");
            ModelTab {
                id: TabId::new(format!("tab{}", k + 1)),
                instance: placing.clone(),
                profile: 0,
                x_mm: at.x,
                y_mm: at.y,
                width_mm: 6.0,
                thickness_mm: 4.0,
                shape: dc_project::TabShape::Rect,
            }
        })
        .collect();
    let mut rough = sample_surface_rough();
    rough.targets = vec![placing.clone()];
    let mut finish = sample_surface_finish();
    finish.targets = vec![placing.clone()];
    project.operations.push(Operation::SurfaceRough(rough));
    project
        .operations
        .push(Operation::SurfaceFinish(finish).with_face(Face::Bottom));
    (project, placing)
}

/// The outline the model of `placing` has in `project`.
fn outline_of(project: &Project, placing: &InstanceId) -> Vec<Polyline> {
    let instance = project
        .instances
        .iter()
        .find(|i| i.id == *placing)
        .expect("the instance");
    project.definitions[&instance.definition].profiles.clone()
}

/// Acceptance 206, capability 170: a linked model updated from a file
/// whose part is 1.5 times the size, and moved in it, keeps its four
/// tabs at the same fractions round its outline: each is where its old
/// point is, taken from the old outline's box to the new one's, within
/// 10⁻⁶ mm (on a box, the same fraction of the way round is that
/// point). Every tab is still on the outline, keeps its id, width and
/// thickness, and both sides' operations are what they were.
#[test]
fn an_updated_model_keeps_its_tabs_by_fraction() {
    let (before, placing) = tabbed(&block((0.0, 0.0, 0.0), (40.0, 20.0, 10.0)), b"small");
    // 1.5 times the size, and somewhere else in its file.
    for (what, larger) in [
        ("scaled", block((0.0, 0.0, 0.0), (60.0, 30.0, 15.0))),
        (
            "scaled and moved",
            block((12.0, -7.0, 0.0), (72.0, 23.0, 15.0)),
        ),
    ] {
        let found = update(
            &before,
            "part.stl",
            &Reread::Mesh(file_of(std::slice::from_ref(&larger))),
            SourceStamp::of(b"larger"),
        )
        .expect("worked out");
        let after = apply_update(&before, &found).expect("applied");
        let (old, new) = (outline_of(&before, &placing), outline_of(&after, &placing));
        assert_ne!(old, new, "{what}: the outline changed");
        let (old_box, new_box) = (box_of(&old), box_of(&new));
        assert_eq!(after.model_tabs.len(), 4, "{what}: none dropped");
        for (was, is) in before.model_tabs.iter().zip(&after.model_tabs) {
            let want = box_to_box(Point::new(was.x_mm, was.y_mm), old_box, new_box);
            assert!(
                (is.x_mm - want.x).abs() < 1e-6 && (is.y_mm - want.y).abs() < 1e-6,
                "{what}: {} at ({}, {}), not {want:?}",
                is.id.as_str(),
                is.x_mm,
                is.y_mm
            );
            let gap_mm = dc_geometry::nearest_point(&new[is.profile], Point::new(is.x_mm, is.y_mm))
                .expect("an outline")
                .gap_mm;
            assert!(gap_mm < 1e-9, "{what}: on the outline, {gap_mm}");
            assert_eq!(
                (
                    &is.id,
                    &is.instance,
                    is.width_mm.to_bits(),
                    is.thickness_mm.to_bits()
                ),
                (
                    &was.id,
                    &was.instance,
                    was.width_mm.to_bits(),
                    was.thickness_mm.to_bits()
                )
            );
        }
        assert_eq!(
            after.operations, before.operations,
            "{what}: both sides kept"
        );
        let problems = dc_project::validate(&after);
        assert!(
            !problems
                .iter()
                .any(|p| matches!(p, Problem::ModelTabNotOnModel { .. })),
            "{what}: {problems:?}"
        );
    }
}

/// A closed `corners` outline, its first vertex the `start`th corner.
fn ring(corners: &[(f64, f64)], start: usize) -> Polyline {
    Polyline::new(
        corners
            .iter()
            .cycle()
            .skip(start)
            .take(corners.len())
            .map(|(x, y)| Vertex::line(*x, *y))
            .collect(),
        true,
    )
}

/// The design's reason for the anchor: an outline read again starts
/// wherever the outline code starts. The same outline starting at
/// another corner moves no tab; a tab on a profile the new outline has
/// not goes to its first; and one whose place cannot be worked out (no
/// such profile before, an outline of no length, none at all) is not
/// moved: `None`.
#[test]
fn a_new_first_vertex_does_not_move_a_tab() {
    let rectangle = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)];
    let polygon: Vec<(f64, f64)> = (0..64)
        .map(|k| {
            let a = f64::from(k) * std::f64::consts::TAU / 64.0;
            (25.0 + 15.0 * a.cos(), 10.0 + 9.0 * a.sin())
        })
        .collect();
    for corners in [&rectangle[..], &polygon[..]] {
        let old = [ring(corners, 0)];
        for start in 1..corners.len() {
            let new = [ring(corners, start)];
            for f in FRACTIONS {
                let (at, _) = old[0].point_at(f * old[0].length_mm()).unwrap();
                let (profile, to) = reseat_model_tab(&old, 0, at, &new).expect("re-seated");
                assert_eq!(profile, 0);
                assert!(
                    at.distance_to(to) < 1e-9,
                    "start {start}, {f}: {at:?} to {to:?}"
                );
            }
        }
    }
    let old = [ring(&rectangle, 0), ring(&polygon, 0)];
    let at = old[1].point_at(1.0).unwrap().0;
    let (profile, to) = reseat_model_tab(&old, 1, at, &old[..1]).expect("to the first");
    assert_eq!(profile, 0);
    let gap_mm = dc_geometry::nearest_point(&old[0], to).unwrap().gap_mm;
    assert!(gap_mm < 1e-9);
    let point = Point::new(1.0, 2.0);
    assert_eq!(
        reseat_model_tab(&old, 5, point, &old),
        None,
        "no such profile"
    );
    assert_eq!(reseat_model_tab(&old, 0, point, &[]), None, "no outline");
    let dot = [ring(&[(3.0, 3.0), (3.0, 3.0)], 0)];
    assert_eq!(reseat_model_tab(&old, 0, point, &dot), None, "no length");
}

/// A tab whose place on the new outline cannot be worked out is never
/// dropped and never moved by a guess: an update that left the model no
/// outline keeps every tab where it was, and validation says it is not
/// on the model (`model_tab_not_on_model`), which stops the export.
#[test]
fn a_tab_with_no_outline_to_stand_on_is_the_validation_problem() {
    let (before, placing) = tabbed(&block((0.0, 0.0, 0.0), (40.0, 20.0, 10.0)), b"small");
    let mut found = update(
        &before,
        "part.stl",
        &Reread::Mesh(file_of(&[block((0.0, 0.0, 0.0), (60.0, 30.0, 15.0))])),
        SourceStamp::of(b"larger"),
    )
    .expect("worked out");
    found.changes[0].outline.clear();
    let after = apply_update(&before, &found).expect("applied");
    assert!(outline_of(&after, &placing).is_empty());
    assert_eq!(after.model_tabs, before.model_tabs, "left where they were");
    let problems = dc_project::validate(&after);
    assert!(
        problems
            .iter()
            .any(|p| matches!(p, Problem::ModelTabNotOnModel { .. })),
        "{problems:?}"
    );
}
