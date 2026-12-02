// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A surface finish's links are held to its domain all along, not only
//! where they are sampled (`docs/specs/phase-7/design.md`, "The safety
//! pass"; found by slice 21's benchmark, `surface_bench.rs`).
//!
//! The benchmark's 48 overhanging mushrooms, with a Parallel finish and
//! the walls cleanup after a rough, were refused at export: "cutter into
//! material it must keep at X 156.370 Y 80.025 Z 0.000". The move was a
//! link of the Parallel passes that stays down on the floor, from the
//! end of one pass to the start of the next, 0.85 mm long. The link was
//! tried every half grid cell (0.099 mm on that part) against the
//! domain with 0.005 mm of slack; the domain's edge there, the models'
//! outline grown, has a shallow inside corner a tenth of a millimetre
//! wide, and the link crossed it 0.0063 mm outside, between two of the
//! points tried. The safety pass, which reads every 0.03 mm, refused it.
//!
//! The smallest field found that shows it is ten of the benchmark's
//! mushrooms where they stand in it: its first row and two of its last
//! column. A field of fewer, or the same mushrooms elsewhere, puts the
//! passes' ends elsewhere along the edge, and the same link does not
//! arise; the mushrooms' outlines are those of the 160-sided caps in
//! single precision, so the edge's small corners are where they are.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test code reports failure by panicking; the counts are small"
)]

use dc_cam::surface::Surface;
use dc_geometry::{Point, Point3};
use dc_import::model::{MeshBody, MeshFile, RawMesh};
use dc_job::model::MeshChoice;
use dc_job::{ProgramSplit, project_from};
use dc_project::test_support::{sample_surface_finish, sample_surface_rough};
use dc_project::{
    Cleanup, FinishDirection, FinishStrategy, InstanceId, MeshUnits, Operation, OperationId,
    PostProcessorRef, Project, SurfaceFinishOp, SurfaceRoughOp, Tool, ToolId, ToolKind, Units,
    UpAxis,
};

/// The date the programs are written with.
const DATE: &str = "2026-12-02";

/// How far outside the domain a link that stays down may pass, mm: the
/// generator's own slack (`dc_cam::surface::parallel::DOMAIN_SLACK_MM`),
/// a thousandth inside what the safety pass gives a written point.
const LINK_SLACK_MM: f64 = 0.005;

/// The benchmark's 1/4 in end mill, `t1`.
fn end_mill() -> Tool {
    Tool {
        id: ToolId::new("t1"),
        name: "1/4 end mill".into(),
        vendor: None,
        product_id: None,
        number: Some(1),
        cutter: ToolKind::EndMill,
        diameter_mm: 6.35,
        flutes: 2,
        feed_mm_min: Some(1500.0),
        plunge_mm_min: Some(500.0),
        rpm: Some(18000),
        step_down_mm: Some(2.0),
        step_over_fraction: Some(0.4),
    }
}

/// The benchmark's 1/8 in ball nose, `t2`.
fn ball_nose() -> Tool {
    Tool {
        id: ToolId::new("t2"),
        name: "1/8 ball nose".into(),
        number: Some(2),
        cutter: ToolKind::BallNose,
        diameter_mm: 3.175,
        feed_mm_min: Some(1000.0),
        plunge_mm_min: Some(300.0),
        step_down_mm: Some(1.5),
        step_over_fraction: Some(0.1),
        ..end_mill()
    }
}

/// The benchmark's mushroom (`surface_bench.rs`, `add_mushroom`): a
/// stem of radius 2 mm to 5 mm, a flat underside out to its cap's 7 mm
/// and a domed cap to 9 mm, about `(cx, cy)`, 160 segments round and 60
/// up the dome, closed and wound counter-clockwise from outside.
fn add_mushroom(
    positions: &mut Vec<[f32; 3]>,
    triangles: &mut Vec<[u32; 3]>,
    (cx, cy): (f32, f32),
) {
    let (segments, cap_points) = (160_u32, 60_u32);
    let mut profile: Vec<(f32, f32)> = vec![(0.0, 0.0), (2.0, 0.0), (2.0, 5.0), (7.0, 5.0)];
    for k in 0..=cap_points {
        let a = std::f32::consts::FRAC_PI_2 * k as f32 / cap_points as f32;
        profile.push((7.0 * a.cos(), 5.0 + 4.0 * a.sin()));
    }
    let rings = &profile[1..profile.len() - 1];
    let bottom = u32::try_from(positions.len()).unwrap();
    positions.push([cx, cy, profile[0].1]);
    let first = bottom + 1;
    for &(r, z) in rings {
        for s in 0..segments {
            let a = std::f32::consts::TAU * s as f32 / segments as f32;
            positions.push([cx + r * a.cos(), cy + r * a.sin(), z]);
        }
    }
    let top = u32::try_from(positions.len()).unwrap();
    positions.push([cx, cy, profile[profile.len() - 1].1]);
    let ring = |i: u32, s: u32| first + i * segments + (s % segments);
    let n = u32::try_from(rings.len()).unwrap();
    for s in 0..segments {
        triangles.push([bottom, ring(0, s + 1), ring(0, s)]);
        for i in 0..n - 1 {
            let (a, b, c, d) = (
                ring(i, s),
                ring(i, s + 1),
                ring(i + 1, s + 1),
                ring(i + 1, s),
            );
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
        triangles.push([ring(n - 1, s), ring(n - 1, s + 1), top]);
    }
}

/// Ten of the benchmark's 48 mushrooms, where they stand in its 8 × 6
/// field: the first row, and the last column's last two.
fn ten_mushrooms() -> RawMesh {
    let at = |i: u32, j: u32| (9.0 + 18.75 * i as f32, 8.5 + 16.6 * j as f32);
    let mut positions = Vec::new();
    let mut triangles = Vec::new();
    for c in (0..8).map(|i| at(i, 0)).chain([at(7, 4), at(7, 5)]) {
        add_mushroom(&mut positions, &mut triangles, c);
    }
    RawMesh::new(positions, triangles).expect("a mesh")
}

/// The ten mushrooms as `dreamcarve init` makes a project of them, with
/// the benchmark's rough and its Parallel finish with the walls cleanup.
fn project() -> Project {
    let file = MeshFile {
        bodies: vec![MeshBody {
            name: None,
            mesh_f32: ten_mushrooms(),
            placement: None,
        }],
        units: None,
        notes: Vec::new(),
    };
    let choice = MeshChoice {
        name: "mushrooms".into(),
        units: Some(MeshUnits::Mm),
        up: UpAxis::Z,
        flipped: false,
    };
    let mut project = project_from::mesh(
        &file,
        &choice,
        None,
        PostProcessorRef::latest("grblhal").expect("a bundled post"),
        Units::Mm,
    )
    .expect("a project");
    let targets: Vec<InstanceId> = project.instances.iter().map(|i| i.id.clone()).collect();
    project.tools = vec![end_mill(), ball_nose()];
    project.operations = vec![
        Operation::SurfaceRough(SurfaceRoughOp {
            id: OperationId::new("rough"),
            name: "Rough".into(),
            targets: targets.clone(),
            tool: ToolId::new("t1"),
            step_down_mm: None,
            leave_radial_mm: 0.3,
            leave_axial_mm: 0.3,
            safe_z_mm: 5.0,
            ..sample_surface_rough()
        }),
        Operation::SurfaceFinish(SurfaceFinishOp {
            id: OperationId::new("finish"),
            name: "Finish".into(),
            targets,
            tool: ToolId::new("t2"),
            strategy: FinishStrategy::Parallel,
            scallop_height_mm: Some(0.05),
            direction: FinishDirection::BothWays,
            safe_z_mm: 5.0,
            cleanup: Some(Cleanup {
                walls: true,
                floors: false,
            }),
            ..sample_surface_finish()
        }),
    ];
    project
}

/// The reduced case exports: no move of the finish is refused by the
/// safety pass.
#[test]
fn the_mushrooms_cleaned_finish_exports() {
    let built = dc_job::build(&project(), ProgramSplit::ProjectDefault, DATE);
    assert!(
        built.findings.errors.is_empty(),
        "{:?}",
        built
            .findings
            .errors
            .iter()
            .map(|e| &e.message)
            .collect::<Vec<_>>()
    );
    assert!(!built.programs.is_empty());
}

/// Every point of every cutting move of the finish, every 0.002 mm and
/// not only where the generator or the safety pass reads it, is in the
/// finish's domain or within the link's slack of it, and clear of what
/// is kept.
#[test]
fn every_point_of_the_mushrooms_finish_is_in_its_domain() {
    let project = project();
    let Some(Operation::SurfaceFinish(op)) = project.operations.last() else {
        panic!("a finish");
    };
    let surface = Surface::of_finish(&project, op).expect("a surface");
    let generated = dc_job::generate_operation(&project, &op.id);
    assert!(generated.findings.errors.is_empty());
    let moves: Vec<_> = generated
        .runs
        .iter()
        .flat_map(|r| r.toolpath.moves.iter().copied())
        .collect();
    assert!(moves.len() > 1000, "{}", moves.len());
    let mut outside = Vec::new();
    for pair in moves.windows(2) {
        if !pair[1].is_cut() {
            continue;
        }
        let (a, b) = (pair[0].to, pair[1].to);
        let steps = (a.xy().distance_to(b.xy()) / 0.002).ceil().max(1.0) as u32;
        for k in 0..=steps {
            let t = f64::from(k) / f64::from(steps);
            let at = Point3::new(
                a.x + (b.x - a.x) * t,
                a.y + (b.y - a.y) * t,
                a.z + (b.z - a.z) * t,
            );
            assert!(surface.kept().clear_at(at), "{at:?} in kept material");
            if !surface.domain_holds(Point::new(at.x, at.y), LINK_SLACK_MM) {
                outside.push((a, b));
                break;
            }
        }
    }
    assert!(outside.is_empty(), "moves leave the domain: {outside:?}");
}
