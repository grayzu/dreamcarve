// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/importedMesh.ts (ImportedTriangleMesh, computeMeshBounds,
//   splitMeshByConnectedComponents, concatenateTriangleMeshes)
//   src/engine/importedMesh.test.ts (the body tests)
//   src/components/project/importModelFile.ts (MAX_IMPORT_BODIES)

//! Triangle meshes: what a model is before it is sampled or sliced
//! (`docs/specs/phase-7/design.md`, "Data model → dc-geometry").
//!
//! Positions and an index, as upstream keeps them, in `f64` here. A mesh
//! is in whatever frame its holder says: the file's own when it is
//! stored, the stock's once [`TriMesh::map`] has placed it. Nothing was
//! taken of upstream's Y negation at import or its axis swaps, so there
//! is no winding rule at import to re-derive for Y-up: the one place a
//! winding changes is [`TriMesh::map`] under a map that mirrors, which
//! upstream leaves inside out (the survey's M3).

#[cfg(any(test, feature = "test-support"))]
pub mod shapes;

use crate::GeometryError;
use crate::affine3::Affine3;
use crate::digest::Digest;
use crate::point::{Point3, Rect};
use std::collections::HashMap;

/// The most triangles a mesh may have. A larger file is refused where it
/// is read, with a word about reducing it in the program that made it.
pub const MAX_TRIANGLES: usize = 2_000_000;

/// The most bodies a mesh is split into ([`TriMesh::bodies`]); upstream's
/// `MAX_IMPORT_BODIES`. Over it the mesh stays one.
pub const MAX_BODIES: usize = 64;

/// Corners nearer than this on every axis, millimetres, are one corner
/// when bodies are told apart; upstream's `COMPONENT_WELD_TOLERANCE`. A
/// reader that gives every face its own three corners (STL) would
/// otherwise make every face a body.
const WELD_TOLERANCE_MM: f64 = 1e-5;

/// How far below the horizontal a face's normal must lean for the face
/// to look down ([`TriMesh::has_overhang`]), as the sine of the angle: a
/// twentieth of a degree. A wall whose corners were rounded to single
/// precision in its file leans a thousand times less.
const LOOKS_DOWN_MIN_LEAN: f64 = 1e-3;

/// An axis-aligned box in millimetres, `min` ≤ `max` on every axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Box3 {
    /// The corner lowest on every axis.
    pub min: Point3,
    /// The corner highest on every axis.
    pub max: Point3,
}

impl Box3 {
    /// The box's middle, millimetres.
    #[must_use]
    pub fn centre(self) -> Point3 {
        Point3::new(
            f64::midpoint(self.min.x, self.max.x),
            f64::midpoint(self.min.y, self.max.y),
            f64::midpoint(self.min.z, self.max.z),
        )
    }

    /// The box seen from above: its extent in X and Y.
    #[must_use]
    pub const fn plan(self) -> Rect {
        Rect {
            min: self.min.xy(),
            max: self.max.xy(),
        }
    }

    /// Extent along Z, millimetres.
    #[must_use]
    pub fn height_mm(self) -> f64 {
        self.max.z - self.min.z
    }
}

/// Triangles in millimetres. No normals: a face's side is its winding,
/// counter-clockwise seen from outside.
///
/// Every index names a position, every position is a finite number, and
/// there is at least one triangle and no more than [`MAX_TRIANGLES`]:
/// [`TriMesh::new`] sees to it, and the fields are private so it stays
/// so.
#[derive(Debug, Clone, PartialEq)]
pub struct TriMesh {
    positions: Vec<Point3>,
    triangles: Vec<[u32; 3]>,
    bounds: Box3,
}

impl TriMesh {
    /// A mesh of `triangles`, each three positions in `positions`,
    /// millimetres.
    ///
    /// Fails with [`GeometryError::MeshEmpty`] when there is no triangle,
    /// [`GeometryError::MeshTooLarge`] over [`MAX_TRIANGLES`],
    /// [`GeometryError::MeshNotFinite`] when a position is not a finite
    /// number, and [`GeometryError::MeshIndexOutOfRange`] when a triangle
    /// names a position that is not there.
    pub fn new(positions: Vec<Point3>, triangles: Vec<[u32; 3]>) -> Result<Self, GeometryError> {
        if triangles.is_empty() {
            return Err(GeometryError::MeshEmpty);
        }
        if triangles.len() > MAX_TRIANGLES {
            return Err(GeometryError::MeshTooLarge {
                triangles: triangles.len(),
                limit: MAX_TRIANGLES,
            });
        }
        if let Some(position) = positions.iter().position(|p| !is_finite(*p)) {
            return Err(GeometryError::MeshNotFinite { position });
        }
        for (triangle, corners) in triangles.iter().enumerate() {
            if let Some(&index) = corners.iter().find(|&&c| c as usize >= positions.len()) {
                return Err(GeometryError::MeshIndexOutOfRange {
                    triangle,
                    index,
                    positions: positions.len(),
                });
            }
        }
        // A triangle names a position, so there is one.
        Self::from_parts(positions, triangles).ok_or(GeometryError::MeshEmpty)
    }

    /// A mesh of parts already known to be sound; `None` when there is
    /// no position to take bounds of.
    fn from_parts(positions: Vec<Point3>, triangles: Vec<[u32; 3]>) -> Option<Self> {
        let bounds = bounds_of(&positions)?;
        Some(Self {
            positions,
            triangles,
            bounds,
        })
    }

    /// The meshes as one, in order: positions one after another and
    /// every index moved past the positions before it. Nothing is welded.
    /// Fails as [`TriMesh::new`] does, so for none, or for more than
    /// [`MAX_TRIANGLES`] together.
    pub fn concat(meshes: &[TriMesh]) -> Result<Self, GeometryError> {
        let count: usize = meshes.iter().map(|m| m.triangles.len()).sum();
        let too_large = GeometryError::MeshTooLarge {
            triangles: count,
            limit: MAX_TRIANGLES,
        };
        if count > MAX_TRIANGLES {
            return Err(too_large);
        }
        let mut positions = Vec::with_capacity(meshes.iter().map(|m| m.positions.len()).sum());
        let mut triangles = Vec::with_capacity(count);
        for mesh in meshes {
            // An index is 32 bits; positions past that cannot be named.
            let Ok(before) = u32::try_from(positions.len()) else {
                return Err(too_large);
            };
            for &[a, b, c] in &mesh.triangles {
                match (
                    a.checked_add(before),
                    b.checked_add(before),
                    c.checked_add(before),
                ) {
                    (Some(a), Some(b), Some(c)) => triangles.push([a, b, c]),
                    _ => return Err(too_large),
                }
            }
            positions.extend_from_slice(&mesh.positions);
        }
        Self::new(positions, triangles)
    }

    /// The positions, millimetres.
    #[must_use]
    pub fn positions(&self) -> &[Point3] {
        &self.positions
    }

    /// The triangles: three positions each, counter-clockwise seen from
    /// outside.
    #[must_use]
    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }

    /// Each triangle's three corners, millimetres, in the triangles'
    /// order.
    pub fn corners(&self) -> impl Iterator<Item = [Point3; 3]> + '_ {
        // Every index names a position (`TriMesh::new`), so none is
        // passed over.
        self.triangles.iter().filter_map(|&[a, b, c]| {
            Some([
                *self.positions.get(a as usize)?,
                *self.positions.get(b as usize)?,
                *self.positions.get(c as usize)?,
            ])
        })
    }

    /// The box round every position, a position no triangle names
    /// included.
    #[must_use]
    pub fn bounds(&self) -> Box3 {
        self.bounds
    }

    /// How many bodies the mesh is: sets of triangles joined through
    /// shared corners, corners within 10⁻⁵ mm of each other on every
    /// axis counting as one. Two bodies that touch at a corner, along an
    /// edge or over a face are therefore one.
    #[must_use]
    pub fn body_count(&self) -> usize {
        self.body_of_each_triangle().1
    }

    /// The mesh's bodies ([`TriMesh::body_count`]), each a mesh of its
    /// own with its own positions, in the order of each one's first
    /// triangle. A mesh of one body, or of more than [`MAX_BODIES`], is
    /// returned whole, as one; the caller that must say so compares
    /// [`TriMesh::body_count`] with [`MAX_BODIES`].
    #[must_use]
    pub fn bodies(&self) -> Vec<TriMesh> {
        let (body_of, count) = self.body_of_each_triangle();
        if count <= 1 || count > MAX_BODIES {
            return vec![self.clone()];
        }
        // A position belongs to the body of the triangles that name it:
        // triangles that share a position are one body.
        let mut body_of_position: Vec<Option<usize>> = vec![None; self.positions.len()];
        for (&[a, b, c], &body) in self.triangles.iter().zip(&body_of) {
            for corner in [a, b, c] {
                if let Some(slot) = body_of_position.get_mut(corner as usize) {
                    *slot = Some(body);
                }
            }
        }
        // Each body's positions keep the order they have here, and
        // `moved` says where each went. A position no triangle names is
        // in no body.
        let mut parts: Vec<(Vec<Point3>, Vec<[u32; 3]>)> = vec![(Vec::new(), Vec::new()); count];
        let mut moved: Vec<Option<u32>> = vec![None; self.positions.len()];
        for ((p, body), slot) in self.positions.iter().zip(&body_of_position).zip(&mut moved) {
            let Some((positions, _)) = body.and_then(|b| parts.get_mut(b)) else {
                continue;
            };
            *slot = u32::try_from(positions.len()).ok();
            positions.push(*p);
        }
        for (&[a, b, c], &body) in self.triangles.iter().zip(&body_of) {
            let at = |corner: u32| moved.get(corner as usize).copied().flatten();
            if let (Some((_, triangles)), Some(a), Some(b), Some(c)) =
                (parts.get_mut(body), at(a), at(b), at(c))
            {
                triangles.push([a, b, c]);
            }
        }
        // Every body has a triangle, so every one has a position and none
        // is passed over.
        parts
            .into_iter()
            .filter_map(|(positions, triangles)| Self::from_parts(positions, triangles))
            .collect()
    }

    /// Which body each triangle is in, counted from 0 in the order of
    /// the bodies' first triangles, and how many bodies there are.
    /// Upstream's `splitMeshByConnectedComponents`: corners are told
    /// apart by the cell of a 10⁻⁵ mm lattice each rounds to (a hash, not
    /// a distance test), and a union-find joins the three corners of
    /// every triangle.
    fn body_of_each_triangle(&self) -> (Vec<usize>, usize) {
        // The lookup is private and read by key alone; ids are given in
        // the order of the positions, so nothing depends on its order.
        let mut id_of_cell: HashMap<[i64; 3], usize> = HashMap::new();
        let id_of_position: Vec<usize> = self
            .positions
            .iter()
            .map(|p| {
                let next = id_of_cell.len();
                *id_of_cell
                    .entry([weld_cell(p.x), weld_cell(p.y), weld_cell(p.z)])
                    .or_insert(next)
            })
            .collect();
        let mut sets = Sets::new(id_of_cell.len());
        let id = |corner: u32| id_of_position.get(corner as usize).copied();
        for &[a, b, c] in &self.triangles {
            if let (Some(a), Some(b), Some(c)) = (id(a), id(b), id(c)) {
                sets.join(a, b);
                sets.join(b, c);
            }
        }
        let mut body_of_root: HashMap<usize, usize> = HashMap::new();
        let body_of = self
            .triangles
            .iter()
            .map(|&[a, _, _]| {
                let root = id(a).map_or(0, |a| sets.root(a));
                let next = body_of_root.len();
                *body_of_root.entry(root).or_insert(next)
            })
            .collect();
        (body_of, body_of_root.len())
    }

    /// The mesh with every position moved by `f`. When `f` mirrors, each
    /// triangle's winding is reversed, so its faces still read
    /// counter-clockwise from outside. Fails with
    /// [`GeometryError::MeshNotFinite`] when a position leaves the range
    /// of finite numbers.
    pub fn map(&self, f: &Affine3) -> Result<TriMesh, GeometryError> {
        let positions: Vec<Point3> = self.positions.iter().map(|p| f.apply(*p)).collect();
        if let Some(position) = positions.iter().position(|p| !is_finite(*p)) {
            return Err(GeometryError::MeshNotFinite { position });
        }
        let triangles = if f.mirrors() {
            self.triangles.iter().map(|&[a, b, c]| [a, c, b]).collect()
        } else {
            self.triangles.clone()
        };
        Self::from_parts(positions, triangles).ok_or(GeometryError::MeshEmpty)
    }

    /// A number that changes when a position or a triangle does: 64-bit
    /// FNV-1a over both buffers ([`crate::Digest`]), the same on every
    /// build.
    #[must_use]
    pub fn key(&self) -> u64 {
        let mut digest = Digest::new();
        digest.u64(self.positions.len() as u64);
        for p in &self.positions {
            digest.point3(*p);
        }
        digest.u64(self.triangles.len() as u64);
        for corner in self.triangles.iter().flatten() {
            digest.u64(u64::from(*corner));
        }
        digest.finish()
    }

    /// True when part of the mesh is hidden from above other than its
    /// underside: a face that looks down and reaches above the mesh's
    /// lowest level. What is under such a face cannot be reached from
    /// above and is cut as a wall.
    ///
    /// A face looks down when its normal leans more than a twentieth of
    /// a degree below the horizontal, so a wall that a file's rounding
    /// has tipped a hair is still a wall. The lowest level is the mesh's
    /// lowest position and a millionth of its height (10⁻⁶ mm at least)
    /// above it.
    #[must_use]
    pub fn has_overhang(&self) -> bool {
        let floor_mm = self.bounds.min.z + (self.bounds.height_mm() * 1e-6).max(1e-6);
        self.corners().any(|[a, b, c]| {
            let (ux, uy, uz) = (b.x - a.x, b.y - a.y, b.z - a.z);
            let (vx, vy, vz) = (c.x - a.x, c.y - a.y, c.z - a.z);
            let (nx, ny, nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
            let length = (nx * nx + ny * ny + nz * nz).sqrt();
            nz < -LOOKS_DOWN_MIN_LEAN * length && a.z.max(b.z).max(c.z) > floor_mm
        })
    }
}

/// True when every coordinate of `p` is a finite number.
fn is_finite(p: Point3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

/// The box round `positions`; `None` for none.
fn bounds_of(positions: &[Point3]) -> Option<Box3> {
    let (&first, rest) = positions.split_first()?;
    Some(rest.iter().fold(
        Box3 {
            min: first,
            max: first,
        },
        |b, p| Box3 {
            min: Point3::new(b.min.x.min(p.x), b.min.y.min(p.y), b.min.z.min(p.z)),
            max: Point3::new(b.max.x.max(p.x), b.max.y.max(p.y), b.max.z.max(p.z)),
        },
    ))
}

/// Which cell of the weld's lattice a coordinate rounds to. Upstream
/// rounds with JavaScript's `Math.round`, which takes a half towards +∞
/// where this takes it away from zero: the two differ only for a
/// negative coordinate exactly half way between two cells.
#[allow(
    clippy::cast_possible_truncation,
    reason = "Rust's float-to-int `as` saturates, and a coordinate that far out welds to nothing nearer"
)]
fn weld_cell(v_mm: f64) -> i64 {
    (v_mm * (1.0 / WELD_TOLERANCE_MM)).round() as i64
}

/// Disjoint sets of the numbers `0..len`, by union-find with path
/// compression, as upstream's.
struct Sets {
    parent: Vec<usize>,
}

impl Sets {
    fn new(len: usize) -> Self {
        Self {
            parent: (0..len).collect(),
        }
    }

    /// The number that stands for `x`'s set.
    fn root(&mut self, x: usize) -> usize {
        let mut root = x;
        while let Some(&up) = self.parent.get(root) {
            if up == root {
                break;
            }
            root = up;
        }
        // Point everything on the way at the root.
        let mut cursor = x;
        while let Some(slot) = self.parent.get_mut(cursor) {
            if *slot == root {
                break;
            }
            cursor = std::mem::replace(slot, root);
        }
        root
    }

    /// Makes one set of `a`'s and `b`'s.
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        if a != b
            && let Some(slot) = self.parent.get_mut(a)
        {
            *slot = b;
        }
    }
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

    use super::shapes::{block, cone, cube, mushroom};
    use super::*;
    use crate::assert_approx_eq;

    /// Upstream's `makeCubeMesh`: a cube of `side_mm` with its lowest
    /// corner at (`x_mm`, `y_mm`, `z_mm`), eight positions.
    fn cube_at(x_mm: f64, y_mm: f64, z_mm: f64, side_mm: f64) -> TriMesh {
        block(
            Point3::new(x_mm, y_mm, z_mm),
            Point3::new(x_mm + side_mm, y_mm + side_mm, z_mm + side_mm),
        )
    }

    /// Upstream's `makeUnweldedCubeMesh`: the same cube with three
    /// positions of its own for every face, 36 in all, as an STL reader
    /// gives it.
    fn unwelded_cube_at(x_mm: f64, y_mm: f64, z_mm: f64, side_mm: f64) -> TriMesh {
        let welded = cube_at(x_mm, y_mm, z_mm, side_mm);
        let positions: Vec<Point3> = welded.corners().flatten().collect();
        let triangles = (0..12u32).map(|t| [3 * t, 3 * t + 1, 3 * t + 2]).collect();
        TriMesh::new(positions, triangles).unwrap()
    }

    fn triangle() -> (Vec<Point3>, Vec<[u32; 3]>) {
        (
            vec![
                Point3::new(0.0, 0.0, 0.0),
                Point3::new(2.0, 0.0, 0.0),
                Point3::new(0.0, 3.0, 4.0),
            ],
            vec![[0, 1, 2]],
        )
    }

    #[test]
    fn bounds_follow_the_vertices() {
        let (positions, triangles) = triangle();
        let mesh = TriMesh::new(positions, triangles).unwrap();
        assert_eq!(
            mesh.bounds(),
            Box3 {
                min: Point3::new(0.0, 0.0, 0.0),
                max: Point3::new(2.0, 3.0, 4.0),
            }
        );
        let moved = mesh.map(&Affine3::translate(-5.0, 1.0, 2.0)).unwrap();
        assert_eq!(
            moved.bounds(),
            Box3 {
                min: Point3::new(-5.0, 1.0, 2.0),
                max: Point3::new(-3.0, 4.0, 6.0),
            }
        );
        assert_eq!(moved.bounds().plan().width_mm().to_bits(), 2f64.to_bits());
        assert_approx_eq!(moved.bounds().height_mm(), 4.0, 0.0);
        assert_eq!(moved.bounds().centre(), Point3::new(-4.0, 2.5, 4.0));
    }

    #[test]
    fn an_index_out_of_range_is_refused() {
        let (positions, _) = triangle();
        assert_eq!(
            TriMesh::new(positions, vec![[0, 1, 2], [0, 3, 1]]),
            Err(GeometryError::MeshIndexOutOfRange {
                triangle: 1,
                index: 3,
                positions: 3,
            })
        );
    }

    /// The boundary rule (`docs/rust-guidelines.md`, "Floating point"):
    /// no number that is not finite gets past the constructor.
    #[test]
    fn a_position_that_is_not_a_number_is_refused() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let (mut positions, triangles) = triangle();
            positions[1].y = bad;
            assert_eq!(
                TriMesh::new(positions, triangles),
                Err(GeometryError::MeshNotFinite { position: 1 }),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_mesh_with_no_triangle_is_refused() {
        let (positions, _) = triangle();
        assert_eq!(
            TriMesh::new(positions, Vec::new()),
            Err(GeometryError::MeshEmpty)
        );
        assert_eq!(TriMesh::concat(&[]), Err(GeometryError::MeshEmpty));
    }

    #[test]
    fn a_mesh_over_the_triangle_limit_is_refused() {
        let (positions, _) = triangle();
        assert_eq!(
            TriMesh::new(positions, vec![[0, 1, 2]; MAX_TRIANGLES + 1]),
            Err(GeometryError::MeshTooLarge {
                triangles: MAX_TRIANGLES + 1,
                limit: MAX_TRIANGLES,
            })
        );
    }

    /// Ports `testSplitSingleBody`, `testSplitTwoDisjointCubes` and
    /// `testSplitThreeDisjointCubes` of `importedMesh.test.ts`
    /// (acceptance 163). Each body holds its own positions and no other's,
    /// and they come in the order of their first triangles, which
    /// upstream's test does not need and sorts by X to do without.
    #[test]
    fn one_two_and_three_cubes_are_that_many_bodies() {
        let one = cube_at(0.0, 0.0, 0.0, 5.0);
        assert_eq!(one.body_count(), 1);
        assert_eq!(one.bodies(), vec![one.clone()]);

        let two = TriMesh::concat(&[cube_at(0.0, 0.0, 0.0, 10.0), cube_at(20.0, 0.0, 0.0, 10.0)])
            .unwrap();
        let bodies = two.bodies();
        assert_eq!(bodies.len(), 2);
        assert_eq!(bodies[0], cube_at(0.0, 0.0, 0.0, 10.0));
        assert_eq!(bodies[1], cube_at(20.0, 0.0, 0.0, 10.0));
        let positions: usize = bodies.iter().map(|b| b.positions().len()).sum();
        let triangles: usize = bodies.iter().map(|b| b.triangles().len()).sum();
        assert_eq!(positions, two.positions().len());
        assert_eq!(triangles, two.triangles().len());

        let three = TriMesh::concat(&[
            cube_at(0.0, 0.0, 0.0, 5.0),
            cube_at(20.0, 0.0, 0.0, 5.0),
            cube_at(0.0, 20.0, 0.0, 5.0),
        ])
        .unwrap();
        assert_eq!(three.body_count(), 3);
        assert_eq!(three.bodies().len(), 3);
    }

    /// Ports `testSplitPositionWeldRecognizesSingleBody` and
    /// `testSplitPositionWeldTwoUnweldedCubes`: bodies are told apart by
    /// where corners are, not by which index names them, or an STL's cube
    /// would be twelve.
    #[test]
    fn a_cube_with_its_own_corners_for_every_face_is_one_body() {
        let cube = unwelded_cube_at(0.0, 0.0, 0.0, 5.0);
        assert_eq!(cube.positions().len(), 36);
        assert_eq!(cube.body_count(), 1);
        assert_approx_eq!(cube.bodies()[0].bounds().max.x, 5.0, 1e-12);

        let two = TriMesh::concat(&[
            unwelded_cube_at(0.0, 0.0, 0.0, 10.0),
            unwelded_cube_at(20.0, 0.0, 0.0, 10.0),
        ])
        .unwrap();
        let bodies = two.bodies();
        assert_eq!(bodies.len(), 2);
        assert_approx_eq!(bodies[0].bounds().max.x, 10.0, 1e-12);
        assert_approx_eq!(bodies[1].bounds().min.x, 20.0, 1e-12);
    }

    /// Ports `testSplitSharedVertexTreatedAsOne`, on the edge the design
    /// names: two cubes side by side along Y, offset in X and Z so that
    /// they share one edge's worth of positions and nothing else, are
    /// one body. So are two that meet at a single corner, and two whose
    /// corners are a hundredth of the weld apart.
    #[test]
    fn cubes_sharing_an_edge_are_one_body() {
        let edge =
            TriMesh::concat(&[cube_at(0.0, 0.0, 0.0, 5.0), cube_at(5.0, 0.0, 5.0, 5.0)]).unwrap();
        assert_eq!(edge.body_count(), 1);
        assert_eq!(edge.bodies(), vec![edge.clone()]);

        let corner =
            TriMesh::concat(&[cube_at(0.0, 0.0, 0.0, 5.0), cube_at(5.0, 5.0, 5.0, 5.0)]).unwrap();
        assert_eq!(corner.body_count(), 1);

        let near = TriMesh::concat(&[
            cube_at(0.0, 0.0, 0.0, 5.0),
            cube_at(5.0 + 1e-7, 5.0, 5.0, 5.0),
        ])
        .unwrap();
        assert_eq!(near.body_count(), 1);

        let apart =
            TriMesh::concat(&[cube_at(0.0, 0.0, 0.0, 5.0), cube_at(5.001, 5.0, 5.0, 5.0)]).unwrap();
        assert_eq!(apart.body_count(), 2);
    }

    /// Upstream's `MAX_IMPORT_BODIES` (`importModelFile.ts`; acceptance
    /// 163): 64 bodies are 64 models, 65 are one, and the count is still
    /// there for the note that says so.
    #[test]
    fn sixty_five_bodies_stay_one() {
        let row = |count: u32| {
            let cubes: Vec<TriMesh> = (0..count)
                .map(|k| cube_at(f64::from(k) * 3.0, 0.0, 0.0, 1.0))
                .collect();
            TriMesh::concat(&cubes).unwrap()
        };
        let most = row(64);
        assert_eq!(most.body_count(), 64);
        assert_eq!(most.bodies().len(), 64);
        let over = row(65);
        assert_eq!(over.body_count(), 65);
        assert_eq!(over.bodies(), vec![over.clone()]);
    }

    /// The survey's M3, decided: a mirrored mesh is still wound
    /// counter-clockwise from outside. The triangle faces +Z; turned
    /// half way about X it faces −Z with its index untouched, and
    /// mirrored in Z it faces −Z with its second and third corners
    /// exchanged.
    #[test]
    fn a_mirror_reverses_winding_and_a_turn_does_not() {
        let mesh = TriMesh::new(
            vec![
                Point3::new(0.0, 0.0, 1.0),
                Point3::new(1.0, 0.0, 1.0),
                Point3::new(0.0, 1.0, 1.0),
            ],
            vec![[0, 1, 2]],
        )
        .unwrap();
        let normal_z = |m: &TriMesh| {
            let [a, b, c] = m.corners().next().unwrap();
            (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
        };
        assert!(normal_z(&mesh) > 0.0);

        let turned = mesh.map(&Affine3::rotate_x(180.0)).unwrap();
        assert_eq!(turned.triangles(), &[[0, 1, 2]]);
        assert!(normal_z(&turned) < 0.0);

        let mirrored = mesh.map(&Affine3::scale(1.0, 1.0, -1.0)).unwrap();
        assert_eq!(mirrored.triangles(), &[[0, 2, 1]]);
        // Its outside went from above to below with it, and the winding
        // followed: left as it was, the face would still read as facing up.
        assert!(normal_z(&mirrored) < 0.0, "the face reads inside out");
        assert_approx_eq!(mirrored.bounds().min.z, -1.0, 0.0);

        // A cube mirrored in plan still encloses a positive volume.
        let cube = cube_at(1.0, 2.0, 3.0, 4.0);
        let flipped = cube.map(&Affine3::scale(-1.0, 1.0, 1.0)).unwrap();
        let six_volumes: f64 = flipped
            .corners()
            .map(|[a, b, c]| {
                a.x * (b.y * c.z - b.z * c.y) - a.y * (b.x * c.z - b.z * c.x)
                    + a.z * (b.x * c.y - b.y * c.x)
            })
            .sum();
        assert_approx_eq!(six_volumes, 6.0 * 64.0, 1e-9);
    }

    #[test]
    fn a_map_out_of_the_finite_range_is_refused() {
        let cube = cube_at(1.0, 2.0, 3.0, 4.0);
        assert!(matches!(
            cube.map(&Affine3::scale(f64::MAX, 1.0, 1.0)),
            Err(GeometryError::MeshNotFinite { .. })
        ));
    }

    /// Acceptance 167 and capability 134: a mushroom's cap hides its
    /// stem from above; a cone, a cube and a dome hide nothing but their
    /// undersides. A cone stood on its point is all overhang.
    #[test]
    fn a_mushroom_has_an_overhang_and_a_cone_has_none() {
        assert!(
            mushroom(5.0, 10.0, 14.0, 3.0, 4.0, 32)
                .mesh()
                .has_overhang()
        );
        let cone = cone(15.0, 20.0, 48);
        assert!(!cone.mesh().has_overhang());
        assert!(!cube(20.0).mesh().has_overhang());
        for shape in shapes::all() {
            assert_eq!(
                shape.mesh().has_overhang(),
                shape.name() == "mushroom",
                "{}",
                shape.name()
            );
        }
        let on_its_point = cone
            .mesh()
            .map(&Affine3::rotate_x(180.0).then(Affine3::translate(0.0, 0.0, 20.0)))
            .unwrap();
        assert!(on_its_point.has_overhang());
        // Lifted off the floor, a cube's underside is still its underside.
        let lifted = cube_at(0.0, 0.0, 7.0, 5.0);
        assert!(!lifted.has_overhang());
    }

    /// The key is of the buffers: the same mesh has the same key, and a
    /// position, an index or their order changes it.
    #[test]
    fn the_key_changes_with_a_position_or_an_index() {
        let (positions, triangles) = triangle();
        let mesh = TriMesh::new(positions.clone(), triangles.clone()).unwrap();
        assert_eq!(mesh.key(), mesh.clone().key());
        let mut moved = positions.clone();
        moved[2].z = 4.5;
        let rewound = vec![[0, 2, 1]];
        let mut keys = vec![mesh.key()];
        for (name, other) in [
            (
                "a position",
                TriMesh::new(moved, triangles.clone()).unwrap(),
            ),
            (
                "an index",
                TriMesh::new(positions.clone(), rewound).unwrap(),
            ),
            (
                "a second triangle",
                TriMesh::new(positions, vec![[0, 1, 2], [0, 1, 2]]).unwrap(),
            ),
        ] {
            let key = other.key();
            assert!(!keys.contains(&key), "{name} left the key as another's");
            keys.push(key);
        }
    }
}
