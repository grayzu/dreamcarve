// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The project's models as the 3D view draws them (phase 7 functional
//! spec, capability 133; `docs/specs/phase-7/design.md`, "Seeing a
//! model"; ADR-0003, amendment of 2026-12-06): each model's own
//! triangles, underside and overhangs with them, and where each of its
//! instances puts them.
//!
//! A model's triangles are made once for the model ([`model_surface`],
//! kept by [`dc_project::Model::key`]) in the model's own space, and an
//! instance is a map of them ([`model_place`]): its transform in plan
//! and its two heights, the map `dc_job::model::world_mesh` applies. So
//! ten copies of a model are one mesh on the GPU, and moving a model
//! sends a matrix and no triangle.
//!
//! A mesh is its file's triangles as the model stands. A heightmap has
//! no triangles of its own: it is a surface over a rectangle, and the
//! solid under it is drawn, its surface on at most
//! [`HEIGHTMAP_MESH_CELLS`] cells a side, with its four sides and its
//! flat bottom.
//!
//! This is what is *drawn*. What the operations cut, and what the
//! simulation keeps and compares (`dc_sim::Design::kept`), is still the
//! model's height seen from above. Nothing here reaches a program (S22).

use dc_geometry::{Affine3, Point, Point3, Transform, TriMesh};
use dc_project::{HeightSamples, Model, ModelShape, Project};

use super::camera::Box3;
use crate::generation::Fnv;
use crate::scene::SceneModel;

/// The most cells along a side of a heightmap's drawn surface: at most
/// about half a million triangles, whatever the picture's size.
pub const HEIGHTMAP_MESH_CELLS: u32 = 512;

/// One instance of a model, as the 3D view draws it.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnModel<'a> {
    /// The model whose triangles are drawn.
    pub model: &'a Model,
    /// [`Model::key`] of it: what its triangles are kept by.
    pub key: u64,
    /// Where the instance puts them: the model's own space to the
    /// project's, millimetres, the stock's bottom at Z 0.
    pub place: Affine3,
    /// The box round the model as placed.
    pub bounds: Box3,
}

/// The map from a model's own space to the project's for an instance
/// whose plan transform is `transform` and which stands from
/// `z_bottom_mm` to `z_top_mm`, the model being `natural_height_mm` high
/// in its own space (1 for a heightmap, whose heights are fractions):
/// the map of `dc_job::model::world_mesh`.
#[must_use]
pub fn model_place(
    transform: Transform,
    natural_height_mm: f64,
    z_top_mm: f64,
    z_bottom_mm: f64,
) -> Affine3 {
    let z_scale = if natural_height_mm > 0.0 {
        (z_top_mm - z_bottom_mm) / natural_height_mm
    } else {
        1.0
    };
    Affine3::scale(1.0, 1.0, z_scale)
        .then(Affine3::translate(0.0, 0.0, z_bottom_mm))
        .then(Affine3::from_plan(transform))
}

/// The visible instances of models in `project`, in file order, from
/// the scene's `models` (which hold each model's own box, read once): a
/// hidden instance is not drawn, as it is not kept, and one with no
/// heights (a stock with no thickness) stands nowhere.
#[must_use]
pub fn drawn_models<'a>(project: &Project, models: &'a [SceneModel]) -> Vec<DrawnModel<'a>> {
    models
        .iter()
        .filter(|placed| placed.visible)
        .filter_map(|placed| {
            let instance = project
                .instances
                .iter()
                .find(|instance| instance.id == placed.instance)?;
            let (top, bottom) = (instance.z_top_mm?, instance.z_bottom_mm?);
            let natural = placed.local.natural_height_mm;
            let place = model_place(placed.transform, natural, top, bottom);
            let plan = placed.local.plan;
            let mut corners = [plan.min.x, plan.max.x].into_iter().flat_map(|x| {
                [plan.min.y, plan.max.y].into_iter().flat_map(move |y| {
                    [0.0, natural]
                        .into_iter()
                        .map(move |z| Point3::new(x, y, z))
                })
            });
            let first = place.apply(corners.next()?);
            let mut bounds = Box3 {
                min: first,
                max: first,
            };
            for corner in corners {
                bounds = grown(bounds, place.apply(corner));
            }
            Some(DrawnModel {
                model: &placed.model,
                key: placed.key,
                place,
                bounds,
            })
        })
        .collect()
}

/// `bounds` grown to hold `p`.
fn grown(bounds: Box3, p: Point3) -> Box3 {
    Box3 {
        min: Point3::new(
            bounds.min.x.min(p.x),
            bounds.min.y.min(p.y),
            bounds.min.z.min(p.z),
        ),
        max: Point3::new(
            bounds.max.x.max(p.x),
            bounds.max.y.max(p.y),
            bounds.max.z.max(p.z),
        ),
    }
}

/// The box round `a` and `b`.
#[must_use]
pub fn joined(a: Box3, b: Box3) -> Box3 {
    grown(grown(a, b.min), b.max)
}

/// A number that changes when what [`drawn_models`] gives does: which
/// models, in which order, and where each stands. The same on every
/// build.
#[must_use]
pub fn drawn_key(drawn: &[DrawnModel<'_>]) -> u64 {
    let mut hash = Fnv::new();
    hash.bytes(&(drawn.len() as u64).to_le_bytes());
    for model in drawn {
        hash.bytes(&model.key.to_le_bytes());
        for weight in model.place.rows().iter().flatten() {
            hash.bytes(&weight.to_bits().to_le_bytes());
        }
    }
    hash.0
}

/// How `place` maps a surface's direction: the rows of the inverse of
/// its 3 × 3 part, transposed, times a positive number, so a face's
/// outward direction stays outward under any scale, and under a mirror
/// too. A direction through it is not one long. The identity for a map
/// that flattens.
#[must_use]
pub fn normal_map(place: Affine3) -> [[f64; 3]; 3] {
    let [[a, b, c, _], [d, e, f, _], [g, h, i, _]] = place.rows();
    let det = place.determinant();
    if !(det.is_finite() && det != 0.0) {
        return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    }
    // The cofactors are the inverse's transpose times the determinant:
    // its sign is taken out, so a mirror does not turn a face inside out.
    let s = det.signum();
    [
        [
            s * (e * i - f * h),
            s * (f * g - d * i),
            s * (d * h - e * g),
        ],
        [
            s * (c * h - b * i),
            s * (a * i - c * g),
            s * (b * g - a * h),
        ],
        [
            s * (b * f - c * e),
            s * (c * d - a * f),
            s * (a * e - b * d),
        ],
    ]
}

/// `model`'s triangles in its own space, as [`model_place`] reads them:
/// a mesh as it stands ([`Model::local_mesh`]), a heightmap as the solid
/// under its surface, its heights fractions of 0 to 1
/// ([`heights_mesh`]). `None` for a model that cannot be read:
/// validation says what is wrong with it.
///
/// It reads the whole model, so what draws keeps the result by
/// [`Model::key`].
#[must_use]
pub fn model_surface(model: &Model) -> Option<TriMesh> {
    match &model.shape {
        ModelShape::Mesh(_) => model.local_mesh().ok()?,
        ModelShape::Heightmap(_) => {
            heights_mesh(&model.local_heights().ok()??, HEIGHTMAP_MESH_CELLS)
        }
        ModelShape::Contour(contour) => {
            let terraces = model.local_terraces().ok()??;
            heights_mesh(
                &contour_samples(
                    &terraces,
                    contour.width_mm,
                    contour.height_mm,
                    HEIGHTMAP_MESH_CELLS,
                ),
                HEIGHTMAP_MESH_CELLS,
            )
        }
    }
}

/// A contour heightmap's terraces asked at the middles of at most
/// `most_cells` cells a side of its page, top row first: what
/// [`heights_mesh`] draws until the exact solid of slice 41.
fn contour_samples(
    terraces: &dc_geometry::terrace::Terraces,
    width_mm: f64,
    height_mm: f64,
    most_cells: u32,
) -> HeightSamples {
    let longest_mm = width_mm.max(height_mm).max(f64::MIN_POSITIVE);
    let side = |mm: f64| -> u32 {
        // At most `most_cells` before the cast.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to 1..=most_cells first"
        )]
        let n = (mm / longest_mm * f64::from(most_cells))
            .ceil()
            .clamp(1.0, f64::from(most_cells.max(1))) as u32;
        n
    };
    let (nx, ny) = (side(width_mm), side(height_mm));
    let mut height_fractions = Vec::with_capacity(nx as usize * ny as usize);
    for row in 0..ny {
        let y = height_mm - (f64::from(row) + 0.5) * height_mm / f64::from(ny);
        for column in 0..nx {
            let x = (f64::from(column) + 0.5) * width_mm / f64::from(nx);
            height_fractions.push(terraces.height_at(Point::new(x, y)));
        }
    }
    HeightSamples {
        width_px: nx,
        height_px: ny,
        width_mm,
        height_mm,
        height_fractions,
    }
}

/// The solid under a heightmap's surface: over its footprint, from 0 up
/// to each point's height as a fraction of 0 to 1, with at most
/// `most_cells` cells along a side and no more than the picture has
/// pixels. Its faces are counter-clockwise seen from outside: the
/// surface, four sides down to 0, and the bottom. `None` for a picture
/// or a footprint of no size.
#[must_use]
pub fn heights_mesh(samples: &HeightSamples, most_cells: u32) -> Option<TriMesh> {
    let (width_mm, height_mm) = (samples.width_mm, samples.height_mm);
    let usable = |side: f64| side.is_finite() && side > 0.0;
    if !(usable(width_mm) && usable(height_mm)) || samples.width_px == 0 || samples.height_px == 0 {
        return None;
    }
    let most = most_cells.max(1);
    let (nx, ny) = (samples.width_px.min(most), samples.height_px.min(most));
    let node = |i: u32, j: u32| j * (nx + 1) + i;
    let mut positions = Vec::with_capacity((nx as usize + 1) * (ny as usize + 1));
    for j in 0..=ny {
        for i in 0..=nx {
            let (x, y) = (
                width_mm * f64::from(i) / f64::from(nx),
                height_mm * f64::from(j) / f64::from(ny),
            );
            let z = samples.at_nearest(Point::new(x, y)).unwrap_or(0.0);
            positions.push(Point3::new(x, y, z.clamp(0.0, 1.0)));
        }
    }
    let mut triangles =
        Vec::with_capacity(2 * nx as usize * ny as usize + 6 * (nx as usize + ny as usize));
    for j in 0..ny {
        for i in 0..nx {
            let (a, b, c, d) = (
                node(i, j),
                node(i + 1, j),
                node(i + 1, j + 1),
                node(i, j + 1),
            );
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
    }
    // The footprint's edge, counter-clockwise seen from above.
    let edge: Vec<u32> = (0..nx)
        .map(|i| node(i, 0))
        .chain((0..ny).map(|j| node(nx, j)))
        .chain((0..nx).map(|i| node(nx - i, ny)))
        .chain((0..ny).map(|j| node(0, ny - j)))
        .collect();
    let first_foot = u32::try_from(positions.len()).ok()?;
    for &top in &edge {
        let at = *positions.get(top as usize)?;
        positions.push(Point3::new(at.x, at.y, 0.0));
    }
    let centre = u32::try_from(positions.len()).ok()?;
    positions.push(Point3::new(width_mm / 2.0, height_mm / 2.0, 0.0));
    let count = u32::try_from(edge.len()).ok()?;
    for k in 0..count {
        let next = (k + 1) % count;
        let (top_a, top_b) = (*edge.get(k as usize)?, *edge.get(next as usize)?);
        let (foot_a, foot_b) = (first_foot + k, first_foot + next);
        triangles.push([top_a, foot_a, foot_b]);
        triangles.push([top_a, foot_b, top_b]);
        triangles.push([centre, foot_b, foot_a]);
    }
    TriMesh::new(positions, triangles).ok()
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        reason = "test code reports failure by panicking"
    )]

    use super::*;
    use crate::App;
    use crate::sim::Vec3;
    use dc_geometry::assert_approx_eq;
    use dc_project::InstanceId;
    use dc_project::test_support::relief_project;

    fn app(project: Project) -> App {
        App::new(
            project,
            crate::Strings::default(),
            crate::prefs::Prefs::default(),
        )
    }

    /// The volume inside `mesh`'s faces, positive when they are
    /// counter-clockwise seen from outside.
    fn volume(mesh: &TriMesh) -> f64 {
        mesh.corners()
            .map(|[a, b, c]| {
                let v = |p: Point3| Vec3::new(p.x, p.y, p.z);
                v(a).dot(v(b).cross(v(c))) / 6.0
            })
            .sum()
    }

    /// Capability 133: a model is drawn where the job places it. The
    /// relief's block stands from 2 to 6 mm at (10, 50), and its own
    /// triangles through [`model_place`] are `world_mesh`'s, corner for
    /// corner; its box is theirs. The heightmap beside it is drawn too,
    /// from 3 to 6 mm, and a hidden model is not.
    #[test]
    fn a_model_is_drawn_where_the_job_places_it() {
        let mut project = relief_project();
        // Turned and scaled in plan, so the map is more than a move.
        project.instances[1].transform = Transform::scale(1.5, 0.5)
            .then(Transform::rotate(0.5))
            .then(Transform::translate(40.0, 20.0));
        let app = app(project);
        let project = app.project();
        let drawn = drawn_models(project, app.scene().models());
        assert_eq!(drawn.len(), 2, "the block and the terrain");
        let block = &drawn[0];
        assert_eq!(block.key, project.models[0].key());
        let world = dc_job::model::world_mesh(project, &InstanceId::new("i2"))
            .expect("placed")
            .expect("a mesh");
        let own = model_surface(block.model).expect("its triangles");
        assert_eq!(own.triangles().len(), world.triangles().len());
        for (own, world) in own.positions().iter().zip(world.positions()) {
            let at = block.place.apply(*own);
            assert_approx_eq!(at.x, world.x, 1e-9);
            assert_approx_eq!(at.y, world.y, 1e-9);
            assert_approx_eq!(at.z, world.z, 1e-9);
        }
        let bounds = world.bounds();
        for (got, want) in [
            (block.bounds.min, bounds.min),
            (block.bounds.max, bounds.max),
        ] {
            assert_approx_eq!(got.x, want.x, 1e-9);
            assert_approx_eq!(got.y, want.y, 1e-9);
            assert_approx_eq!(got.z, want.z, 1e-9);
        }
        assert_approx_eq!(block.bounds.min.z, 2.0, 1e-9);
        assert_approx_eq!(block.bounds.max.z, 6.0, 1e-9);

        let terrain = &drawn[1];
        assert_eq!(terrain.key, project.models[1].key());
        assert_approx_eq!(terrain.bounds.min.z, 3.0, 1e-9);
        assert_approx_eq!(terrain.bounds.max.z, 6.0, 1e-9);
        assert_approx_eq!(terrain.bounds.min.x, 60.0, 1e-9);
        assert_approx_eq!(terrain.bounds.max.y, 70.0, 1e-9);

        // Moving a model changes the key of what is drawn, and its
        // triangles' key not at all; hiding it takes it out.
        let key = drawn_key(&drawn);
        let mut moved = project.clone();
        moved.instances[1].transform = Transform::translate(11.0, 50.0);
        let moved = super::tests::app(moved);
        let again = drawn_models(moved.project(), moved.scene().models());
        assert_ne!(drawn_key(&again), key);
        assert_eq!(again[0].key, block.key);
        let mut hidden = project.clone();
        hidden.instances[1].visible = false;
        let hidden = super::tests::app(hidden);
        let left = drawn_models(hidden.project(), hidden.scene().models());
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].key, terrain.key);
        assert_eq!(drawn_key(&drawn), key, "the same models, the same key");
    }

    /// The five units and the mesh display, joined (2026-12-06): what
    /// is drawn follows a model's units. The same file read in each
    /// unit is that unit's millimetres across, and its triangles are
    /// kept under a key of their own, so a change of units sends them
    /// again and never draws the old size.
    #[test]
    fn a_models_triangles_follow_its_units() {
        let project = relief_project();
        let block = &project.models[0];
        let across = |model: &Model| {
            let bounds = model_surface(model).expect("its triangles").bounds();
            bounds.max.x - bounds.min.x
        };
        assert_approx_eq!(across(block), 20.0, 1e-9);
        let mut keys = vec![];
        for units in dc_project::MeshUnits::ALL {
            let mut read = block.clone();
            let ModelShape::Mesh(mesh) = &mut read.shape else {
                panic!("the block is a mesh");
            };
            mesh.units = units;
            assert_approx_eq!(across(&read), 20.0 * units.mm_per_unit(), 1e-6);
            keys.push(read.key());
        }
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), 5, "a key a unit");
    }

    /// A mirrored instance is not inside out (acceptance 164): the
    /// direction a face looks, through [`normal_map`], is the direction
    /// the placed face looks, for a move, a turn, an uneven scale and a
    /// mirror.
    #[test]
    fn a_faces_direction_follows_its_instance() {
        let cube = dc_geometry::mesh::shapes::wedge(30.0, 20.0, 10.0);
        let mesh = cube.mesh();
        for (name, transform) in [
            ("moved", Transform::translate(5.0, -3.0)),
            ("turned", Transform::rotate(0.65)),
            ("scaled", Transform::scale(3.0, 0.25)),
            ("mirrored", Transform::scale(-1.0, 1.0)),
            (
                "all of them",
                Transform::scale(-2.0, 0.5)
                    .then(Transform::rotate(1.9))
                    .then(Transform::translate(7.0, 9.0)),
            ),
        ] {
            let place = model_place(transform, 10.0, 9.0, 4.0);
            let [a, b, c, d, _, _] = transform.coeffs();
            assert_eq!(place.mirrors(), a * d - b * c < 0.0, "{name}");
            let placed = mesh.map(&place).expect("placed");
            let map = normal_map(place);
            let direction = |[a, b, c]: [Point3; 3]| {
                Vec3::between(a, b)
                    .cross(Vec3::between(a, c))
                    .normalized()
                    .expect("a face")
            };
            // `TriMesh::map` reverses a mirrored face's winding and
            // keeps the triangles' order.
            for (own, world) in mesh.corners().zip(placed.corners()) {
                let n = direction(own);
                let through = Vec3::new(
                    map[0][0] * n.x + map[0][1] * n.y + map[0][2] * n.z,
                    map[1][0] * n.x + map[1][1] * n.y + map[1][2] * n.z,
                    map[2][0] * n.x + map[2][1] * n.y + map[2][2] * n.z,
                )
                .normalized()
                .expect("a direction");
                let want = direction(world);
                assert!(
                    through.dot(want) > 1.0 - 1e-9,
                    "{name}: {through:?} for {want:?}"
                );
            }
        }
        // A map that flattens has no direction to give: the identity.
        let flat = normal_map(Affine3::scale(1.0, 1.0, 0.0));
        assert_eq!(flat, [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
    }

    /// A heightmap is drawn as the solid under its surface: closed, its
    /// faces counter-clockwise from outside (its volume is the surface's
    /// mean height times its footprint), from 0 to its highest
    /// fraction, with no more cells than asked for or than it has
    /// pixels.
    #[test]
    fn a_heightmap_is_the_solid_under_its_surface() {
        // A ramp along X, 4 × 2 pixels: each pixel's middle at its own
        // fraction.
        let samples = HeightSamples {
            width_px: 4,
            height_px: 2,
            width_mm: 40.0,
            height_mm: 20.0,
            height_fractions: vec![0.0, 0.25, 0.75, 1.0, 0.0, 0.25, 0.75, 1.0],
        };
        let mesh = heights_mesh(&samples, 512).expect("a solid");
        // 4 × 2 cells: two triangles a cell, and three an edge of the
        // footprint (a side's two and the bottom's one).
        assert_eq!(mesh.triangles().len(), 2 * 8 + 3 * 12);
        let bounds = mesh.bounds();
        assert_approx_eq!(bounds.min.x, 0.0, 0.0);
        assert_approx_eq!(bounds.max.x, 40.0, 1e-12);
        assert_approx_eq!(bounds.max.y, 20.0, 1e-12);
        assert_approx_eq!(bounds.min.z, 0.0, 0.0);
        assert_approx_eq!(bounds.max.z, 1.0, 1e-12);
        // The surface through the nodes' heights: 0, 0.125, 0.5, 0.875,
        // 1 along X, so a mean of 0.5 over 800 mm².
        assert_approx_eq!(volume(&mesh), 0.5 * 800.0, 1e-9);
        assert!(!mesh.has_overhang(), "a surface seen whole from above");

        let coarse = heights_mesh(&samples, 2).expect("a solid");
        assert_eq!(coarse.triangles().len(), 2 * 4 + 3 * 8);
        assert!(volume(&coarse) > 0.0);
        let none = HeightSamples {
            width_mm: 0.0,
            ..samples.clone()
        };
        assert_eq!(heights_mesh(&none, 512), None);

        // The relief's terrain, through the model: its fractions under
        // `model_place` stand from 3 to 6 mm.
        let project = relief_project();
        let solid = model_surface(&project.models[1]).expect("the terrain");
        assert!(volume(&solid) > 0.0);
        assert!(solid.bounds().max.z <= 1.0 && solid.bounds().min.z >= 0.0);
        let block = model_surface(&project.models[0]).expect("the block");
        assert_eq!(block.triangles().len(), 12);
    }
}
