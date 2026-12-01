// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/modelSection.ts (resolveClosedModelSection,
//   sliceDecimationTolerance, the open-mesh fallback of modelPathsAtLevel)
//   src/engine/toolpaths/arcReconstruction.ts (simplifyClosedRing,
//   rdpSimplify)

//! A model's section at a level: where it is above the level, as
//! regions (`docs/specs/phase-7/design.md`, "Sections").
//!
//! A mesh's is upstream's: the slice a hair above the level
//! ([`SliceIndex::slice`] gives nothing for a face that lies in its
//! plane), its closed outlines thinned with the deviation that cost
//! measured, and joined by the even-odd rule so a hole stays a hole.
//! When a level has open chains and no closed outline the model's whole
//! outline stands in, with a warning: a mesh with holes in its skin is
//! then never cut into.
//!
//! Added: a heightmap's section, from the contour of its grid a hair
//! above the level, thinned the same way; and what happens over the
//! per-level budget of corners, where a mesh is refused as upstream
//! refuses it and a heightmap is read from a grid of twice the cell,
//! and twice again, with a warning.
//!
//! Strategies use sections from the top down and keep what they have
//! passed, so what is under an overhang stays protected and a mesh and
//! a heightmap of one shape describe the same thing.
//!
//! Y-up: an outline's winding is not read from the slice. The even-odd
//! fill settles it ([`dc_geometry::resolve_fill`]: outers
//! counter-clockwise, holes clockwise, ADR-0001), where upstream
//! normalises each ring by a shoelace sign in its Y-down frame before
//! its union.

use super::boundary::{BOUNDARY_TOLERANCE_MM, Placed, Target};
use super::slice::SliceIndex;
use crate::error::CamError;
use crate::warning::Warning;
use dc_geometry::{
    FillRule, GeometryError, HeightGrid, Point, Polyline, Rect, Region, Vertex, resolve_fill, union,
};
use dc_project::OperationId;

/// The most corners the section of one level may have for a Surface
/// Rough or a cleanup, counted after thinning; upstream's
/// `DEFAULT_SURFACE_3D_SLICE_VERTEX_BUDGET`.
pub const ROUGH_SECTION_BUDGET: usize = 50_000;

/// The most for a Waterline's level; upstream's
/// `DEFAULT_WATERLINE_SLICE_VERTEX_BUDGET`.
pub const WATERLINE_SECTION_BUDGET: usize = 12_000;

/// How many times a heightmap's grid is made twice as coarse to bring a
/// level within its budget before the level is refused.
const MAX_COARSENINGS: u32 = 6;

/// How far a section's outlines may be thinned for a cutter of
/// `radius_mm`, mm: a hundredth of the radius, from 0.002 to 0.02
/// (upstream's `sliceDecimationTolerance`).
#[must_use]
pub fn slice_decimation_tolerance_mm(radius_mm: f64) -> f64 {
    // Slice 8, tests first: not built yet.
    let _ = radius_mm;
    0.0
}

/// Where the models are above a level.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// The area, mm, project space: outers counter-clockwise and holes
    /// clockwise.
    pub regions: Vec<Region>,
    /// The farthest thinning moved any outline, mm: what a reader that
    /// must stay clear of the model adds to its clearance.
    pub deviation_mm: f64,
    /// How many chains of the meshes' slices did not close.
    pub open_chains: usize,
    /// What the user should know of how the section was made:
    /// `surface_open_mesh`, `surface_sampling_reduced`.
    pub warnings: Vec<Warning>,
}

/// The models' sections, for one cell size: the meshes' slicing indexes
/// and the heightmaps' grid. Made by [`super::Surface::sections`].
#[derive(Debug, Clone)]
pub struct Sections<'s> {
    pub(crate) op: &'s OperationId,
    pub(crate) targets: &'s [Target],
    /// The heightmap targets' heights, and nothing off them; `None`
    /// when no target is a heightmap.
    pub(crate) grid: Option<HeightGrid>,
    /// The cell the tool asked for, mm, for the warning.
    pub(crate) asked_cell_mm: f64,
}

/// The height above a level a model is sectioned at, mm, for a model
/// from `min_z_mm` to `max_z_mm`: a millionth of its height, and
/// 10⁻⁶ mm at least (upstream's `sampleEpsilon`).
fn hair_mm(min_z_mm: f64, max_z_mm: f64) -> f64 {
    ((max_z_mm - min_z_mm).abs() * 1e-6).max(1e-6)
}

impl Sections<'_> {
    /// Where the models are above `z_mm`, their outlines thinned within
    /// `tolerance_mm`, for a reader that can work with `budget` corners
    /// a level ([`ROUGH_SECTION_BUDGET`], [`WATERLINE_SECTION_BUDGET`]).
    ///
    /// A mesh is cut a hair above the level, so a flat of the model at
    /// the level itself is not in its section: a cutter at that level
    /// touches the flat and does not cut it. A heightmap's section is
    /// the contour of its grid a hair above the level too.
    ///
    /// # Errors
    ///
    /// [`CamError::SurfaceTooDense`] when the outlines have more corners
    /// than `budget` and making the heightmaps' grid coarser does not
    /// bring them within it; a mesh's own corners can only be reduced
    /// in the program that made it.
    pub fn at(&self, z_mm: f64, tolerance_mm: f64, budget: usize) -> Result<Section, CamError> {
        // Slice 8, tests first: not built yet.
        let _ = (z_mm, tolerance_mm, budget);
        Err(CamError::internal("slice 8: sections are not built yet"))
    }

    /// The cell of the heightmaps' grid, mm; `None` when no target is a
    /// heightmap.
    #[must_use]
    pub fn cell_mm(&self) -> Option<f64> {
        self.grid.as_ref().map(HeightGrid::cell_mm)
    }

    fn too_dense(&self, z_mm: f64, vertices: usize, budget: usize) -> CamError {
        CamError::SurfaceTooDense {
            op: self.op.clone(),
            z_mm,
            vertices,
            budget,
        }
    }
}

/// Two areas as one.
fn joined(a: Vec<Region>, b: Vec<Region>) -> Vec<Region> {
    if a.is_empty() {
        b
    } else if b.is_empty() {
        a
    } else {
        union(&a, &b, BOUNDARY_TOLERANCE_MM)
    }
}

/// The closed outlines of one model at one level, thinned.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rings {
    /// The outlines, their winding not settled.
    pub rings: Vec<Vec<Point>>,
    /// The farthest thinning moved any of them, mm.
    pub deviation_mm: f64,
    /// How many chains did not close.
    pub open_chains: usize,
}

impl Rings {
    /// How many corners the outlines have together.
    pub(crate) fn corners(&self) -> usize {
        self.rings.iter().map(Vec::len).sum()
    }
}

/// A mesh's closed outlines a hair above `z_mm`, thinned within
/// `tolerance_mm` (upstream's `resolveClosedModelSection`). None when
/// the level is above the mesh's top or below its bottom.
pub(crate) fn mesh_rings(index: &SliceIndex, z_mm: f64, tolerance_mm: f64) -> Rings {
    // Slice 8, tests first: not built yet.
    let _ = (index, z_mm, tolerance_mm);
    Rings {
        rings: Vec::new(),
        deviation_mm: 0.0,
        open_chains: 0,
    }
}

/// The outlines of where `grid` is at or above `level_mm`, thinned
/// within `tolerance_mm`.
pub(crate) fn grid_rings(
    grid: &HeightGrid,
    level_mm: f64,
    tolerance_mm: f64,
) -> Result<Rings, GeometryError> {
    let mut rings = Rings {
        rings: Vec::new(),
        deviation_mm: 0.0,
        open_chains: 0,
    };
    for contour in grid.contours(level_mm)? {
        let points: Vec<Point> = contour
            .polyline()
            .vertices()
            .iter()
            .map(|v| v.point())
            .collect();
        let (thinned, deviation_mm) = simplify_closed_ring(&points, tolerance_mm);
        rings.deviation_mm = rings.deviation_mm.max(deviation_mm);
        rings.rings.push(thinned);
    }
    Ok(rings)
}

/// The area `rings` enclose by the even-odd rule: a ring inside another
/// is a hole of it, and one inside that a part again. Outers come back
/// counter-clockwise and holes clockwise.
pub(crate) fn filled(rings: &[Vec<Point>]) -> Vec<Region> {
    let outlines: Vec<Polyline> = rings
        .iter()
        .map(|ring| Polyline::new(ring.iter().map(|p| Vertex::line(p.x, p.y)).collect(), true))
        .collect();
    resolve_fill(&outlines, FillRule::EvenOdd, BOUNDARY_TOLERANCE_MM)
}

/// `grid` with cells twice the size: each the highest of the four it
/// covers, so it is never below `grid`, and an outline taken from it
/// holds every cell of `grid` that reaches the level.
pub(crate) fn coarsened(grid: &HeightGrid) -> Result<HeightGrid, GeometryError> {
    // Slice 8, tests first: not built yet.
    Ok(grid.clone())
}

/// The distance from `p` to the segment from `a` to `b`, mm.
fn segment_distance_mm(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length_sq = dx * dx + dy * dy;
    if length_sq < 1e-18 {
        return p.distance_to(a);
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / length_sq).clamp(0.0, 1.0);
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

/// `points`, an open run, without the points that lie within
/// `tolerance_mm` of the line between the points kept either side
/// (Ramer, Douglas and Peucker's thinning, without recursion), and how
/// far the farthest point dropped is from the line that replaced it: 0
/// when none was dropped. Upstream's `rdpSimplify`.
fn thinned_run(points: &[Point], tolerance_mm: f64) -> (Vec<Point>, f64) {
    let count = points.len();
    if count < 3 {
        return (points.to_vec(), 0.0);
    }
    let mut keep = vec![false; count];
    for end in [0, count - 1] {
        if let Some(flag) = keep.get_mut(end) {
            *flag = true;
        }
    }
    let mut stack = vec![(0_usize, count - 1)];
    let mut deviation_mm = 0.0_f64;
    while let Some((low, high)) = stack.pop() {
        let (Some(&from), Some(&to)) = (points.get(low), points.get(high)) else {
            continue;
        };
        let mut farthest: Option<(usize, f64)> = None;
        for (index, &p) in points.iter().enumerate().take(high).skip(low + 1) {
            let d_mm = segment_distance_mm(p, from, to);
            if farthest.is_none_or(|(_, most)| d_mm > most) && d_mm > 0.0 {
                farthest = Some((index, d_mm));
            }
        }
        match farthest {
            Some((index, d_mm)) if d_mm > tolerance_mm => {
                if let Some(flag) = keep.get_mut(index) {
                    *flag = true;
                }
                stack.push((low, index));
                stack.push((index, high));
            }
            // This stretch is done: every point still in it is dropped,
            // and the farthest of them is what that cost.
            Some((_, d_mm)) => deviation_mm = deviation_mm.max(d_mm),
            None => {}
        }
    }
    let kept = points
        .iter()
        .zip(&keep)
        .filter_map(|(p, kept)| kept.then_some(*p))
        .collect();
    (kept, deviation_mm)
}

/// Twice the area `ring` encloses, signed.
fn doubled_area(ring: &[Point]) -> f64 {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum()
}

/// `ring`, a closed outline given without its first point repeated,
/// thinned within `tolerance_mm`, and how far the farthest point
/// dropped is from the outline that replaced it, mm. Upstream's
/// `simplifyClosedRing`: the ring is cut in two at its first point and
/// at the point farthest from that, both always kept, and each half
/// thinned as a run.
///
/// The thinned outline is within the deviation of the ring, so the ring
/// grown by the deviation contains it and it grown by the deviation
/// contains the ring. A ring of fewer than four points, a tolerance
/// that is not above 0, and a ring whose thinning would enclose nothing
/// come back as they were, with a deviation of 0.
pub(crate) fn simplify_closed_ring(ring: &[Point], tolerance_mm: f64) -> (Vec<Point>, f64) {
    // Slice 8, tests first: not built yet.
    let _ = tolerance_mm;
    (ring.to_vec(), f64::NAN)
}

#[cfg(test)]
mod tests;
