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
//! functional 133, acceptance 167). A definition that names a model
//! keeps this as its profiles, so a Profile or a Pocket can run round it.
//!
//! [`outline`] is upstream's triangle-projection silhouette
//! (`extractTriangleProjectionSilhouette` in `stl.ts`): every triangle
//! dropped to the XY plane, the ones with no area there left out, and
//! the rest unioned a batch at a time; then `significantSilhouettePaths`
//! (`silhouette.ts`), which drops the paths under a hundred-thousandth of
//! the largest. Upstream's first choice, a solid-modelling library's
//! projection, and its second, a stack of sections, are not taken: the
//! union needs neither a closed mesh nor a slicer.
//!
//! What differs from upstream:
//!
//! - **Holes are filled.** An outline is what a cut round the model
//!   follows; an opening through the model is the surface operations'
//!   to find, from the heights.
//! - **Each path is simplified** (Douglas-Peucker) to the caller's
//!   tolerance, since a fine mesh's rim has a vertex for every triangle,
//!   after the vertices a union leaves along a straight edge are dropped.
//! - **A mesh over [`OUTLINE_MESH_TRIANGLES`] triangles** takes its
//!   outline from its height grid instead: the cells the mesh is over,
//!   grown by half a cell. Upstream unions however many there are.
//! - **Numbers stay `f64` millimetres.** Upstream rounds to its
//!   clipper's integer grid first; `dc_geometry::union` does its own.
//!
//! Nothing was re-derived for Y-up beyond the winding: upstream winds
//! each projected triangle by the sign of its cross product in its own
//! frame, and here [`Contour::new`] makes each counter-clockwise in
//! ours, whichever way the face looks. Areas are compared by size, which
//! no flip changes.

use dc_geometry::simplify::simplify;
use dc_geometry::{
    Contour, EPS_MM, GeometryError, HeightGrid, Point, Polyline, Region, Segment, TriMesh, Vertex,
    nest, offset, point_segment_distance_mm, union,
};

use crate::ImportError;

/// The tolerance an outline is simplified to, millimetres, where the
/// caller has no reason for another: a hundredth of a millimetre, far
/// inside what a cut round a model shows.
pub const OUTLINE_TOLERANCE_MM: f64 = 0.01;

/// How many triangles are unioned at a time (upstream's `batchSize`):
/// enough that few unions are made, few enough that none is slow.
pub const OUTLINE_UNION_BATCH: usize = 20_000;

/// The most triangles whose outline is their union; a larger mesh's is
/// the mask of its height grid.
pub const OUTLINE_MESH_TRIANGLES: usize = 200_000;

/// How many cells the longer side of a large mesh's grid has, so a cell
/// is 1/2048 of that side.
pub const OUTLINE_GRID_CELLS: f64 = 2048.0;

/// A path of an outline is kept when its area is at least this share of
/// the largest path's (upstream's `DEFAULT_MIN_RELATIVE_SILHOUETTE_AREA`).
pub const OUTLINE_MIN_RELATIVE_AREA: f64 = 1e-5;

/// The outline of `mesh` seen from above: closed paths in the mesh's own
/// X and Y (millimetres when the mesh is; Y-up), each counter-clockwise
/// and of straight segments, the largest area first. Separate pieces are
/// separate paths; none lies inside another, because holes are filled;
/// a path under [`OUTLINE_MIN_RELATIVE_AREA`] of the largest is left out.
/// Each path is simplified to within `tolerance_mm` of the true outline
/// ([`OUTLINE_TOLERANCE_MM`] is the usual value); a tolerance that is not
/// a positive finite number drops only vertices on a straight line.
///
/// The outline of a mesh of up to [`OUTLINE_MESH_TRIANGLES`] triangles is
/// the union of its triangles, exact but for the tolerance. A larger
/// mesh's comes from its height grid, in cells 1/[`OUTLINE_GRID_CELLS`]
/// of its longer side, grown by half a cell: it contains the mesh and
/// runs up to two cells outside it.
///
/// # Errors
///
/// [`ImportError::MeshNoOutline`] when the mesh covers no area from
/// above (every triangle stands on edge), and
/// [`ImportError::MeshGeometry`] for a defect in the geometry beneath,
/// which is not expected.
pub fn outline(mesh: &TriMesh, tolerance_mm: f64) -> Result<Vec<Polyline>, ImportError> {
    outline_by(
        mesh,
        tolerance_mm,
        OUTLINE_UNION_BATCH,
        OUTLINE_MESH_TRIANGLES,
    )
}

/// [`outline`] with its two sizes given: triangles are unioned `batch`
/// at a time, and a mesh of more than `grid_over` triangles takes its
/// outline from its grid.
fn outline_by(
    mesh: &TriMesh,
    tolerance_mm: f64,
    batch: usize,
    grid_over: usize,
) -> Result<Vec<Polyline>, ImportError> {
    let covered = if mesh.triangles().len() > grid_over {
        covered_by_grid(mesh, tolerance_mm)?
    } else {
        covered_by_triangles(mesh, tolerance_mm, batch.max(1))?
    };
    // Holes filled: an outer that lies inside nothing, and no hole.
    let outers: Vec<&Contour> = covered
        .iter()
        .filter(|region| region.depth() == 0)
        .map(Region::outer)
        .collect();
    let largest_mm2 = outers
        .iter()
        .map(|outer| outer.signed_area_mm2())
        .fold(0.0, f64::max);
    let least_mm2 = largest_mm2 * OUTLINE_MIN_RELATIVE_AREA;
    let mut kept: Vec<Contour> = outers
        .into_iter()
        .filter(|outer| outer.signed_area_mm2() >= least_mm2)
        .map(|outer| simplify(&without_straight_vertices(outer), tolerance_mm))
        .collect();
    if kept.is_empty() {
        return Err(ImportError::MeshNoOutline);
    }
    // Largest first; the sort is stable and the union's order canonical,
    // so equal areas keep the order the shapes give.
    kept.sort_by(|a, b| b.signed_area_mm2().total_cmp(&a.signed_area_mm2()));
    Ok(kept.into_iter().map(Contour::into_polyline).collect())
}

/// `contour` without the vertices that lie on the straight line between
/// their neighbours, within [`EPS_MM`]. A union leaves one wherever the
/// edge of a triangle inside the outline ends on it, and which it leaves
/// depends on the batches. The simplification would keep some of them: it
/// keeps the vertex farthest from a chord, and a vertex on an edge that
/// runs beside the chord is as far from it as the edge's ends.
///
/// No two neighbours are dropped in one pass, so a pass moves the outline
/// by [`EPS_MM`] at most, and passes repeat until none drops a vertex:
/// each at least halves the run of vertices on one line, so there are
/// few. Three vertices are always left.
fn without_straight_vertices(contour: &Contour) -> Contour {
    let mut points: Vec<Point> = contour
        .polyline()
        .vertices()
        .iter()
        .map(|v| v.point())
        .collect();
    loop {
        let n = points.len();
        let mut keep = vec![true; n];
        let mut left = n;
        for k in 0..n {
            let before = (k + n - 1) % n;
            let after = (k + 1) % n;
            let neighbour_dropped = [before, after]
                .iter()
                .any(|&j| !keep.get(j).copied().unwrap_or(true));
            let (Some(&a), Some(&p), Some(&b)) =
                (points.get(before), points.get(k), points.get(after))
            else {
                continue;
            };
            let chord = Segment {
                start: a,
                end: b,
                bulge: 0.0,
            };
            let on_line = point_segment_distance_mm(chord, p) <= EPS_MM;
            if left > 3
                && !neighbour_dropped
                && on_line
                && let Some(flag) = keep.get_mut(k)
            {
                *flag = false;
                left -= 1;
            }
        }
        if left == n {
            break;
        }
        points = points
            .iter()
            .zip(&keep)
            .filter(|&(_, &kept)| kept)
            .map(|(p, _)| *p)
            .collect();
    }
    let vertices = points.iter().map(|p| Vertex::line(p.x, p.y)).collect();
    Contour::new(Polyline::new(vertices, true)).unwrap_or_else(|_| contour.clone())
}

/// One contour as a region of its own.
fn region_of(contour: Contour) -> Result<Vec<Region>, GeometryError> {
    nest(vec![contour]).map(|(regions, _)| regions)
}

/// The area the mesh's triangles cover seen from above: each dropped to
/// XY and wound counter-clockwise, the ones with no area there left out,
/// unioned `batch` at a time and each batch into what came before.
fn covered_by_triangles(
    mesh: &TriMesh,
    tolerance_mm: f64,
    batch: usize,
) -> Result<Vec<Region>, GeometryError> {
    let mut covered: Vec<Region> = Vec::new();
    let mut pending: Vec<Region> = Vec::with_capacity(batch.min(mesh.triangles().len()));
    let mut join = |pending: &mut Vec<Region>| {
        if pending.is_empty() {
            return;
        }
        let joined = union(pending, &[], tolerance_mm);
        covered = if covered.is_empty() {
            joined
        } else {
            union(&covered, &joined, tolerance_mm)
        };
        pending.clear();
    };
    for corners in mesh.corners() {
        let vertices = corners.iter().map(|p| Vertex::line(p.x, p.y)).collect();
        // A triangle on edge, or one too thin to have an area, is no
        // contour and covers nothing.
        let Ok(triangle) = Contour::new(Polyline::new(vertices, true)) else {
            continue;
        };
        pending.extend(region_of(triangle)?);
        if pending.len() >= batch {
            join(&mut pending);
        }
    }
    join(&mut pending);
    Ok(covered)
}

/// The area a large mesh covers seen from above, from its height grid:
/// the cells the mesh is over, their holes filled, each outline grown by
/// half a cell and the grown outlines unioned, since two that were a
/// cell apart now meet.
fn covered_by_grid(mesh: &TriMesh, tolerance_mm: f64) -> Result<Vec<Region>, ImportError> {
    let plan = mesh.bounds().plan();
    let (width_mm, height_mm) = (plan.max.x - plan.min.x, plan.max.y - plan.min.y);
    let cell_mm = width_mm.max(height_mm) / OUTLINE_GRID_CELLS;
    // A mesh on edge has a plan with no width or no height, and a grid
    // over it would have no cells.
    if !(width_mm > 0.0 && height_mm > 0.0 && cell_mm > 0.0) {
        return Err(ImportError::MeshNoOutline);
    }
    let grid = HeightGrid::of_mesh(mesh, plan, cell_mm)?;
    let mut grown = Vec::new();
    for region in grid.mask()?.iter().filter(|region| region.depth() == 0) {
        for contour in offset(region.outer(), cell_mm / 2.0) {
            grown.extend(region_of(contour)?);
        }
    }
    Ok(union(&grown, &[], tolerance_mm))
}

/// The outline of a heightmap, which is its rectangle: `width_mm` by
/// `height_mm` from the origin of the model's own frame, closed and
/// counter-clockwise (Y-up).
#[must_use]
pub fn outline_of_rect(width_mm: f64, height_mm: f64) -> Polyline {
    Polyline::rect(Point::new(0.0, 0.0), width_mm, height_mm)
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
            // The union works on its own grid, some 1e-8 mm fine.
            assert_approx_eq!(v.x.hypot(v.y), radius, dc_geometry::EPS_MM);
            assert_approx_eq!(v.bulge, 0.0, 0.0);
        }
        // Counter-clockwise, and nothing cut off or added.
        assert_approx_eq!(path.signed_area_mm2(), polygon_area(radius, sides), 1e-5);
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
