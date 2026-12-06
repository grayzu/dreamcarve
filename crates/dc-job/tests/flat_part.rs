// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A flat part as thick as its stock, through the whole pipeline (the
//! maintainer's `linear_ratchet.3mf`, 2026-12-06): a bar with shallow
//! teeth, 66 × 12 × 6 mm in 6 mm stock, with the default surface
//! operations, to the model's edge. Its valleys are narrower than the
//! roughing end mill at every level, so the rough has nothing to cut,
//! which must not stop the export; and the finish, which meets the
//! stock no rough took, is told how deep it really cuts: the valleys,
//! 3 mm, and not the stock's whole thickness.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use std::sync::Arc;

use dc_geometry::mesh::shapes;
use dc_geometry::{Point, Polyline, Transform};
use dc_job::ProgramSplit;
use dc_project::test_support::{relief_project, sample_surface_finish, sample_surface_rough};
use dc_project::{
    Boundary, DefinitionId, FeatureDefinition, FeatureInstance, InstanceId, MeshData, MeshModel,
    MeshUnits, Model, ModelId, ModelShape, Operation, OperationId, PostProcessorRef, Project,
    SurfaceFinishOp, SurfaceRoughOp, UpAxis,
};

use common::DATE;

/// Where the bar's corner is on the stock.
const BAR_AT: (f64, f64) = (17.0, 24.0);

/// The toothed bar (`dc_geometry::mesh::shapes::toothed_bar`) on the
/// bottom of 100 × 60 × 6 mm stock, with the relief's tools: a Surface
/// Rough `o2` with the 6.35 mm end mill and a Surface Finish `o3` with
/// the 3.175 mm ball nose, both to the model's edge.
fn toothed_project() -> Project {
    let mut project = relief_project();
    project.operations.clear();
    project.instances.clear();
    project.definitions.clear();
    project.tabs.clear();
    project.stock.width_mm = 100.0;
    project.stock.height_mm = 60.0;
    project.stock.thickness_mm = Some(6.0);
    let bar = shapes::toothed_bar(5, 12.0, 12.0, 3.0, 3.0, 6.0);
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a file holds single precision"
    )]
    let positions: Vec<[f32; 3]> = bar
        .mesh()
        .positions()
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    project.models = vec![Model {
        id: ModelId::new("m1"),
        name: "bar".into(),
        source: None,
        shape: ModelShape::Mesh(MeshModel {
            units: MeshUnits::Mm,
            up: UpAxis::Z,
            flipped: false,
            turn_x_deg: 0.0,
            turn_y_deg: 0.0,
            data: Arc::new(MeshData::from_buffers(&positions, bar.mesh().triangles())),
        }),
    }];
    let definition = FeatureDefinition {
        id: DefinitionId::new("d-bar"),
        name: "bar".into(),
        shape: None,
        profiles: vec![Polyline::rect(Point::new(0.0, 0.0), 66.0, 12.0)],
        model: Some(ModelId::new("m1")),
    };
    project.instances.push(FeatureInstance {
        id: InstanceId::new("bar"),
        definition: definition.id.clone(),
        transform: Transform::translate(BAR_AT.0, BAR_AT.1),
        name: "bar".into(),
        visible: true,
        locked: false,
        construction: false,
        group: None,
        z_top_mm: Some(6.0),
        z_bottom_mm: Some(0.0),
    });
    project
        .definitions
        .insert(definition.id.clone(), definition);
    project.operations = vec![
        Operation::SurfaceRough(SurfaceRoughOp {
            targets: vec![InstanceId::new("bar")],
            step_down_mm: Some(2.0),
            leave_radial_mm: 0.3,
            leave_axial_mm: 0.3,
            boundary: Boundary::ToModelEdge,
            ..sample_surface_rough()
        }),
        Operation::SurfaceFinish(SurfaceFinishOp {
            targets: vec![InstanceId::new("bar")],
            boundary: Boundary::ToModelEdge,
            ..sample_surface_finish()
        }),
    ];
    project
}

/// The fixture is a project a user could have.
#[test]
fn the_toothed_bar_is_a_valid_project() {
    let project = toothed_project();
    let errors: Vec<_> = dc_project::validate(&project)
        .into_iter()
        .filter(dc_project::Problem::is_error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}

/// A Surface Rough with nothing to cut is a warning on the rough, as a
/// Pocket with no room is, and not an error: the finish is still
/// exported, on every bundled post-processor, and the rough writes no
/// motion.
#[test]
fn a_rough_with_nothing_to_cut_does_not_stop_the_export() {
    for post in ["grblhal", "grbl", "linuxcnc", "mach3", "uccnc", "generic"] {
        let mut project = toothed_project();
        project.post_processor = PostProcessorRef::latest(post).expect("a bundled post");
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert!(
            built.findings.errors.is_empty(),
            "{post}: {:?}",
            built.findings.errors
        );
        let said: Vec<_> = built
            .findings
            .warnings
            .iter()
            .filter(|w| w.code.as_deref() == Some("surface_no_room"))
            .collect();
        assert_eq!(said.len(), 1, "{post}: {:?}", built.findings.warnings);
        assert_eq!(said[0].op, Some(OperationId::new("o2")), "{post}");
        assert!(!built.programs.is_empty(), "{post}: the finish is exported");
        let cuts = built
            .programs
            .iter()
            .flat_map(|p| p.text.lines())
            .filter(|l| l.starts_with("G1"))
            .count();
        assert!(cuts > 100, "{post}: {cuts} cutting lines");
        let runs = built.generated.expect("every operation generates");
        let rough = runs
            .iter()
            .filter(|run| run.op.id() == &OperationId::new("o2"))
            .map(|run| run.toolpath.moves.len())
            .sum::<usize>();
        assert_eq!(rough, 0, "{post}: the rough moves nowhere");
    }
}

/// `surface_finish_outside_rough` says how deep the stock the finish
/// meets is, from the surface the finish is cut on: the deepest its
/// tool goes there. On the bar that is in the valleys, where the ball
/// rests against a tooth's wall and the next one's slope, 2.55 mm
/// under the stock top by the ball's geometry, and not the 6 mm from
/// the stock top to the model's bottom, which nothing here is cut to.
#[test]
fn a_finish_is_told_how_deep_it_really_cuts() {
    let mut project = toothed_project();
    project
        .operations
        .retain(|op| matches!(op, Operation::SurfaceFinish(_)));
    let [found] = &dc_job::finish_outside_rough(&project)[..] else {
        panic!("{:?}", dc_job::finish_outside_rough(&project));
    };
    // The ball of radius r against an upright wall and a 1 in 4 slope:
    // its tip is r (√17 − 3) / 4 above the valley's foot.
    let radius_mm = 3.175 / 2.0;
    let resting_mm = 3.0 - radius_mm * (17.0_f64.sqrt() - 3.0) / 4.0;
    assert!(
        found.depth_mm <= resting_mm + 1e-6 && found.depth_mm > resting_mm - 0.1,
        "{} mm, where the ball rests {resting_mm} mm down",
        found.depth_mm
    );
    // And it is what the finish cuts: its own deepest move.
    let Operation::SurfaceFinish(finish) = &project.operations[0] else {
        unreachable!()
    };
    let (toolpath, _) = dc_cam::generate_surface_finish(&project, finish).unwrap();
    let lowest = toolpath
        .moves
        .iter()
        .filter(|mv| mv.feed_mm_min.is_some())
        .map(|mv| mv.to.z)
        .fold(f64::INFINITY, f64::min);
    assert!(
        (found.depth_mm - (6.0 - lowest)).abs() < 0.05,
        "told {} mm, cuts {} mm",
        found.depth_mm,
        6.0 - lowest
    );
    let text = found.to_string();
    assert!(text.contains("up to 2.5"), "{text}");
}
