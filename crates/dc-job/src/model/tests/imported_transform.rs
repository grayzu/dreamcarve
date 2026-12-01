// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/importedModelTransform.test.ts

//! The imported-model transform regressions, for the one mesh DreamCarve
//! builds of a placed model ([`super::super::world_mesh`]) where upstream
//! checks its preview, its CSG solid and its transformed geometry.
//!
//! Changed for Y-up (ADR-0001): upstream's matrices are Y-down. A
//! matrix `{a, b, c, d, e, f}` there is `{a, −b, −c, d, e, −f}` here
//! (the same map between two frames whose Y is turned over), so the
//! rotation is the same turn on the screen and the mirror the same
//! mirror. Upstream's definition carries a scale of 0.5, which makes its
//! 2 × 1 box a 1 × 0.5 footprint; a DreamCarve model has no scale of its
//! own (the instance's transform is all there is), so the box is 2 × 1
//! in plan and the expected bounds are those of its own rectangle.
//! Beyond upstream: the mirrored and the scaled cases are also held to
//! be mirror images and not models turned inside out (functional spec,
//! acceptance 164), by the sign of the mesh's volume and by where a
//! marked corner lands.

use dc_geometry::mesh::shapes;
use dc_geometry::{Point, Point3, Transform, TriMesh};
use dc_project::{InstanceId, Project};

use super::super::world_mesh;
use super::{file_of, stocked, with_mesh};

/// Upstream's `approx` epsilon. The box's corners are whole numbers, so
/// nothing is lost to the file's single precision.
const EPSILON: f64 = 1e-6;

/// Upstream's five transforms, in Y-up: identity, translated (7, −3
/// there; 7, 3 here), a quarter turn, a mirror in X, and a skewed scale.
fn transforms() -> [(&'static str, Transform); 5] {
    [
        ("identity", [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
        ("translated", [1.0, 0.0, 0.0, 1.0, 7.0, 3.0]),
        ("rotated", [0.0, -1.0, 1.0, 0.0, 4.0, -2.0]),
        ("mirrored", [-1.0, 0.0, 0.0, 1.0, 5.0, 1.0]),
        ("scaled", [2.0, -0.25, -0.5, 1.5, -2.0, -3.0]),
    ]
    .map(|(name, coeffs)| (name, Transform::from(coeffs)))
}

/// Upstream's `makeProject`: its 2 × 1 × 3 box as a model, its instance
/// under `transform` with `z_top` 4 and `z_bottom` 1.
fn project_with(transform: Transform) -> (Project, InstanceId) {
    let file = file_of(&[shapes::block(
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(2.0, 1.0, 3.0),
    )]);
    let (mut project, placed) = with_mesh(&stocked(12.0), &file, "Model");
    let id = placed[0].id.clone();
    for instance in &mut project.instances {
        if instance.id == id {
            instance.transform = transform;
            instance.z_top_mm = Some(4.0);
            instance.z_bottom_mm = Some(1.0);
        }
    }
    (project, id)
}

/// Six times the volume the faces enclose: above 0 when they are wound
/// counter-clockwise seen from outside.
fn signed_volume(mesh: &TriMesh) -> f64 {
    mesh.corners()
        .map(|[a, b, c]| {
            a.x * (b.y * c.z - b.z * c.y) - a.y * (b.x * c.z - b.z * c.x)
                + a.z * (b.x * c.y - b.y * c.x)
        })
        .sum()
}

/// Upstream's loop, on the placed mesh: under each transform the model's
/// bounds in plan are the bounds of its rectangle's four corners under
/// that transform, and its heights still fill `z_bottom` to `z_top`.
/// DreamCarve's own: a mirrored instance is the mirror image. Its faces
/// still look outwards (the volume stays above 0, where a mesh mapped by
/// a mirror without its triangles turned would enclose a negative one),
/// and the corner the file has at (2, 1, 3) is where the mirror puts it,
/// at the top.
#[test]
fn a_mirrored_instance_is_the_mirror_image() {
    for (name, transform) in transforms() {
        let (project, id) = project_with(transform);
        let mesh = world_mesh(&project, &id)
            .expect("the model reads")
            .expect("a mesh");
        let bounds = mesh.bounds();

        let corners = [(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (0.0, 1.0)]
            .map(|(x, y)| transform.apply(Point::new(x, y)));
        let low = |pick: fn(&Point) -> f64| corners.iter().map(pick).fold(f64::INFINITY, f64::min);
        let high =
            |pick: fn(&Point) -> f64| corners.iter().map(pick).fold(f64::NEG_INFINITY, f64::max);
        for (got, want, bound) in [
            (bounds.min.x, low(|p| p.x), "minX"),
            (bounds.max.x, high(|p| p.x), "maxX"),
            (bounds.min.y, low(|p| p.y), "minY"),
            (bounds.max.y, high(|p| p.y), "maxY"),
        ] {
            assert!(
                (got - want).abs() <= EPSILON,
                "{name} {bound}: expected {want}, got {got}"
            );
        }
        assert!(
            (bounds.min.z - 1.0).abs() <= EPSILON && (bounds.max.z - 4.0).abs() <= EPSILON,
            "{name} should retain Z fit: {} to {}",
            bounds.min.z,
            bounds.max.z
        );

        let volume = signed_volume(&mesh);
        assert!(volume > 0.0, "{name} is turned inside out: {volume}");
        let marked = transform.apply(Point::new(2.0, 1.0));
        assert!(
            mesh.positions().iter().any(|p| {
                (p.x - marked.x).abs() <= EPSILON
                    && (p.y - marked.y).abs() <= EPSILON
                    && (p.z - 4.0).abs() <= EPSILON
            }),
            "{name}: the marked corner is not at ({}, {}, 4)",
            marked.x,
            marked.y
        );
    }
}
