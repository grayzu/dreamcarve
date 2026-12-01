// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/import/stl.ts
//   src/engine/toolpaths/silhouette.ts
//   src/import/stl.test.ts

//! The outline of a model: what it covers seen from above
//! (`docs/specs/phase-7/design.md`, "Algorithms → The outline";
//! functional 133, acceptance 167).

use dc_geometry::{Polyline, TriMesh};

use crate::ImportError;

/// The tolerance an outline is simplified to, millimetres.
pub const OUTLINE_TOLERANCE_MM: f64 = 0.01;

/// How many triangles are unioned at a time (upstream's `batchSize`).
pub const OUTLINE_UNION_BATCH: usize = 20_000;

/// The most triangles whose outline is their union; a larger mesh's is
/// the mask of its height grid.
pub const OUTLINE_MESH_TRIANGLES: usize = 200_000;

/// How many cells the longer side of a large mesh's grid has.
pub const OUTLINE_GRID_CELLS: f64 = 2048.0;

/// A path of an outline is kept when its area is at least this share of
/// the largest path's (upstream's `DEFAULT_MIN_RELATIVE_SILHOUETTE_AREA`).
pub const OUTLINE_MIN_RELATIVE_AREA: f64 = 1e-5;

/// The outline of `mesh` seen from above.
pub fn outline(mesh: &TriMesh, tolerance_mm: f64) -> Result<Vec<Polyline>, ImportError> {
    outline_by(
        mesh,
        tolerance_mm,
        OUTLINE_UNION_BATCH,
        OUTLINE_MESH_TRIANGLES,
    )
}

/// [`outline`] with its two sizes given.
fn outline_by(
    mesh: &TriMesh,
    tolerance_mm: f64,
    batch: usize,
    grid_over: usize,
) -> Result<Vec<Polyline>, ImportError> {
    let _ = (mesh, tolerance_mm, batch, grid_over);
    Err(ImportError::MeshNoOutline)
}

/// The outline of a heightmap: its rectangle.
#[must_use]
pub fn outline_of_rect(width_mm: f64, height_mm: f64) -> Polyline {
    let _ = (width_mm, height_mm);
    Polyline::new(Vec::new(), true)
}

#[cfg(test)]
#[allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests fail by panicking"
)]
mod tests {
    use super::*;
    use dc_geometry::mesh::shapes;
    use dc_geometry::{Point3, assert_approx_eq};
    use std::f64::consts::{PI, TAU};

    /// A mesh of `triangles`, each three corners (x, y, z), nothing shared.
    fn mesh_of(triangles: &[[[f64; 3]; 3]]) -> TriMesh {
        let positions = triangles
            .iter()
            .flatten()
            .map(|&[x, y, z]| Point3 { x, y, z })
            .collect();
        let indices = (0..triangles.len())
            .map(|k| {
                let at = u32::try_from(3 * k).unwrap();
                [at, at + 1, at + 2]
            })
            .collect();
        TriMesh::new(positions, indices).unwrap()
    }

    /// A flat rectangle at `z` as two triangles.
    fn sheet(x: f64, y: f64, width: f64, height: f64, z: f64) -> Vec<[[f64; 3]; 3]> {
        let (x1, y1) = (x + width, y + height);
        vec![
            [[x, y, z], [x1, y, z], [x1, y1, z]],
            [[x, y, z], [x1, y1, z], [x, y1, z]],
        ]
    }

    /// The area of a regular polygon of `sides` corners at `radius`.
    fn polygon_area(radius: f64, sides: u32) -> f64 {
        let sides = f64::from(sides);
        0.5 * sides * radius * radius * (TAU / sides).sin()
    }

    /// One closed counter-clockwise path whose every vertex is a corner
    /// of the regular polygon of `sides` at `radius` about the origin.
    fn assert_is_polygon(paths: &[Polyline], radius: f64, sides: u32) {
        assert_eq!(paths.len(), 1, "{paths:?}");
        let path = &paths[0];
        assert!(path.is_closed());
        assert_eq!(path.vertices().len(), sides as usize);
        for v in path.vertices() {
            assert_approx_eq!(v.x.hypot(v.y), radius, 1e-9);
            assert_approx_eq!(v.bulge, 0.0, 0.0);
        }
        // Counter-clockwise, and nothing cut off or added.
        assert_approx_eq!(path.signed_area_mm2(), polygon_area(radius, sides), 1e-6);
    }

    /// Acceptance 167: the outline of a cone is its base circle within
    /// the tolerance. The mesh's base is a polygon of 64 sides, whose
    /// corners are 0.048 mm from the chord past them, so the 0.01 mm
    /// tolerance drops none: the outline is that polygon exactly.
    #[test]
    fn a_cones_outline_is_its_base() {
        let cone = shapes::cone(10.0, 20.0, 64);
        let paths = outline(cone.mesh(), OUTLINE_TOLERANCE_MM).unwrap();
        assert_is_polygon(&paths, 10.0, 64);
        // On its point the outline is the same.
        let turned = cone
            .mesh()
            .map(&dc_geometry::Affine3::rotate_x(180.0))
            .unwrap();
        assert_is_polygon(&outline(&turned, OUTLINE_TOLERANCE_MM).unwrap(), 10.0, 64);
        // A finer cone's corners are within the tolerance of the circle,
        // and so is what the simplification leaves.
        let fine = shapes::cone(10.0, 20.0, 720);
        let paths = outline(fine.mesh(), OUTLINE_TOLERANCE_MM).unwrap();
        assert_eq!(paths.len(), 1);
        assert!(paths[0].vertices().len() < 720);
        assert_approx_eq!(paths[0].signed_area_mm2(), PI * 100.0, TAU * 10.0 * 0.011);
    }

    /// Acceptance 167: a mushroom (an overhang) is flagged, and its
    /// outline is the cap's, not the stem's.
    #[test]
    fn a_mushrooms_outline_is_its_cap() {
        let mushroom = shapes::mushroom(3.0, 8.0, 10.0, 2.0, 3.0, 48);
        assert!(mushroom.mesh().has_overhang());
        let paths = outline(mushroom.mesh(), OUTLINE_TOLERANCE_MM).unwrap();
        assert_is_polygon(&paths, 10.0, 48);
    }

    /// Port of `testSilhouetteArtifactsAreFiltered` (`stl.test.ts`): a
    /// 20 × 10 sheet and a triangle 0.002 mm across give one path.
    /// Upstream's speck is over the sheet; here one beside it is tried
    /// too, which only the area rule can drop (a path under 1e-5 of the
    /// largest). Nothing changes for Y-up: areas are compared by size.
    #[test]
    fn specks_are_dropped() {
        let speck = |x: f64, y: f64| {
            [
                [x, y, 1.0],
                [x + 0.002, y, 1.0],
                [x + 0.002, y + 0.002, 1.0],
            ]
        };
        for at in [(10.0, 5.0), (30.0, 5.0)] {
            let mut triangles = sheet(0.0, 0.0, 20.0, 10.0, 0.0);
            triangles.push(speck(at.0, at.1));
            let paths = outline(&mesh_of(&triangles), OUTLINE_TOLERANCE_MM).unwrap();
            assert_eq!(paths.len(), 1, "speck at {at:?}: {paths:?}");
            assert_eq!(paths[0].vertices().len(), 4);
            assert_approx_eq!(paths[0].signed_area_mm2(), 200.0, 1e-9);
        }
        // A second piece that is no speck is kept, the largest first.
        let mut triangles = sheet(30.0, 0.0, 2.0, 2.0, 0.0);
        triangles.extend(sheet(0.0, 0.0, 20.0, 10.0, 0.0));
        let paths = outline(&mesh_of(&triangles), OUTLINE_TOLERANCE_MM).unwrap();
        assert_eq!(paths.len(), 2);
        assert_approx_eq!(paths[0].signed_area_mm2(), 200.0, 1e-9);
        assert_approx_eq!(paths[1].signed_area_mm2(), 4.0, 1e-9);
    }

    /// Holes are filled: a frame's outline is its outside alone, and so
    /// is that of a frame with a piece in its opening.
    #[test]
    fn holes_are_filled() {
        let mut frame = sheet(0.0, 0.0, 30.0, 5.0, 0.0);
        frame.extend(sheet(0.0, 25.0, 30.0, 5.0, 0.0));
        frame.extend(sheet(0.0, 5.0, 5.0, 20.0, 0.0));
        frame.extend(sheet(25.0, 5.0, 5.0, 20.0, 0.0));
        let paths = outline(&mesh_of(&frame), OUTLINE_TOLERANCE_MM).unwrap();
        assert_eq!(paths.len(), 1, "{paths:?}");
        assert_eq!(paths[0].vertices().len(), 4);
        assert_approx_eq!(paths[0].signed_area_mm2(), 900.0, 1e-9);

        frame.extend(sheet(10.0, 10.0, 10.0, 10.0, 3.0));
        let paths = outline(&mesh_of(&frame), OUTLINE_TOLERANCE_MM).unwrap();
        assert_eq!(paths.len(), 1, "{paths:?}");
        assert_approx_eq!(paths[0].signed_area_mm2(), 900.0, 1e-9);
    }

    /// The winding of a triangle does not matter, and overlapping ones
    /// are one area: a sheet seen from below, under a larger one.
    #[test]
    fn faces_that_look_down_count_too() {
        let mut triangles: Vec<[[f64; 3]; 3]> = sheet(0.0, 0.0, 10.0, 10.0, 0.0)
            .into_iter()
            .map(|[a, b, c]| [a, c, b])
            .collect();
        let paths = outline(&mesh_of(&triangles), OUTLINE_TOLERANCE_MM).unwrap();
        assert_eq!(paths.len(), 1);
        assert_approx_eq!(paths[0].signed_area_mm2(), 100.0, 1e-9);
        triangles.extend(sheet(5.0, 5.0, 10.0, 10.0, 4.0));
        let paths = outline(&mesh_of(&triangles), OUTLINE_TOLERANCE_MM).unwrap();
        assert_eq!(paths.len(), 1);
        assert_approx_eq!(paths[0].signed_area_mm2(), 175.0, 1e-9);
    }

    /// Triangles are unioned a batch at a time; the outline is the same
    /// whatever the batch.
    #[test]
    fn the_batch_size_does_not_change_the_outline() {
        let mushroom = shapes::mushroom(3.0, 8.0, 10.0, 2.0, 3.0, 48);
        let whole = outline(mushroom.mesh(), OUTLINE_TOLERANCE_MM).unwrap();
        for batch in [1, 7, 100] {
            let paths =
                outline_by(mushroom.mesh(), OUTLINE_TOLERANCE_MM, batch, usize::MAX).unwrap();
            assert_is_polygon(&paths, 10.0, 48);
            assert_eq!(paths.len(), whole.len());
        }
    }

    /// A mesh over the triangle limit takes its outline from its height
    /// grid: the cells the mesh is over, grown by half a cell. It
    /// contains the base and is nowhere more than two cells outside it.
    #[test]
    fn a_large_meshs_outline_is_its_grids() {
        let cone = shapes::cone(10.0, 20.0, 64);
        let paths = outline_by(cone.mesh(), OUTLINE_TOLERANCE_MM, OUTLINE_UNION_BATCH, 0).unwrap();
        assert_eq!(paths.len(), 1, "{} paths", paths.len());
        let cell_mm = 20.0 / OUTLINE_GRID_CELLS;
        let path = &paths[0];
        assert!(path.is_closed());
        let area = path.with_arcs_flattened(0.001).signed_area_mm2();
        assert!(
            area >= polygon_area(10.0, 64) && area <= PI * (10.0 + 2.0 * cell_mm).powi(2),
            "area {area}"
        );
        for v in path.vertices() {
            let radius = v.x.hypot(v.y);
            // Inside the 64-sided base's corners by its sagitta at most.
            assert!(
                (10.0 - 0.02..=10.0 + 2.0 * cell_mm).contains(&radius),
                "a vertex at radius {radius}"
            );
        }
    }

    /// A mesh that stands on edge covers nothing from above.
    #[test]
    fn a_mesh_on_edge_has_no_outline() {
        let wall = mesh_of(&[[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 0.0, 5.0]]]);
        for grid_over in [0, usize::MAX] {
            assert!(
                matches!(
                    outline_by(&wall, OUTLINE_TOLERANCE_MM, 10, grid_over),
                    Err(ImportError::MeshNoOutline)
                ),
                "grid over {grid_over}"
            );
        }
        let post = mesh_of(&[[[1.0, 1.0, 0.0], [1.0, 1.0, 5.0], [1.0, 1.0, 9.0]]]);
        assert!(matches!(
            outline_by(&post, OUTLINE_TOLERANCE_MM, 10, 0),
            Err(ImportError::MeshNoOutline)
        ));
    }

    /// Acceptance 167: a heightmap's outline is its rectangle, from the
    /// origin, counter-clockwise.
    #[test]
    fn a_heightmaps_outline_is_its_rectangle() {
        let path = outline_of_rect(120.0, 80.0);
        assert!(path.is_closed());
        let corners: Vec<(f64, f64)> = path.vertices().iter().map(|v| (v.x, v.y)).collect();
        assert_eq!(
            corners,
            [(0.0, 0.0), (120.0, 0.0), (120.0, 80.0), (0.0, 80.0)]
        );
        assert_approx_eq!(path.signed_area_mm2(), 9600.0, 1e-9);
    }
}
