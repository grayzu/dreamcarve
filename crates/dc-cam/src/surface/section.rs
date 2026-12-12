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
//! per-level budget of corners ([`SectionBudget`]), where a mesh is
//! refused as upstream refuses it, a heightmap is read from a grid of
//! twice the cell, and twice again, with a warning, and a contour
//! heightmap's section, exact within the budget, is thinned like a
//! mesh's.
//!
//! Strategies use sections from the top down and keep what they have
//! passed, so what is under an overhang stays protected and a mesh and
//! a heightmap of one shape describe the same thing. What a mesh has
//! between two levels that neither section shows is
//! [`Sections::undersides`]'s.
//!
//! Y-up: an outline's winding is not read from the slice. The even-odd
//! fill settles it ([`dc_geometry::resolve_fill`]: outers
//! counter-clockwise, holes clockwise, ADR-0001), where upstream
//! normalises each ring by a shoelace sign in its Y-down frame before
//! its union.

use super::boundary::{BOUNDARY_TOLERANCE_MM, Placed, Target};
use super::shadow::Undersides;
use super::slice::SliceIndex;
use crate::error::{CamError, DenseModel};
use crate::warning::Warning;
use dc_geometry::{
    FillRule, GeometryError, HeightGrid, Point, Polyline, Rect, Region, Vertex, resolve_fill, union,
};
use dc_project::OperationId;

/// How many corners the section of one level may have for a reader,
/// counted after thinning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionBudget {
    /// Up to this many, a contour heightmap's section is its regions
    /// exactly and a heightmap's grid is not made coarser; over it the
    /// first is thinned within the reader's tolerance and the second
    /// coarsened, to come within it.
    pub exact: usize,
    /// Over this many after that, the level is refused
    /// ([`CamError::SurfaceTooDense`]): a resource limit.
    pub most: usize,
}

impl SectionBudget {
    /// One number for both.
    #[must_use]
    pub const fn at_most(corners: usize) -> Self {
        Self {
            exact: corners,
            most: corners,
        }
    }
}

/// For a Surface Rough or a cleanup; upstream's
/// `DEFAULT_SURFACE_3D_SLICE_VERTEX_BUDGET`.
pub const ROUGH_SECTION_BUDGET: SectionBudget = SectionBudget::at_most(50_000);

/// For a Waterline's level. Exact up to upstream's
/// `DEFAULT_WATERLINE_SLICE_VERTEX_BUDGET`, 12,000, so a level that was
/// cut before is cut the same; refused over the rough's 50,000. Measured
/// on generated traced shores within one 120 × 90 mm map (2026-12-11):
/// a Waterline's work grows with its levels' corners mostly in offsetting
/// them, from 1.8 s and 113 MB at 2,300 corners a level to 3.1 s and
/// 117 MB at 34,000, 5.7 s and 357 MB at 68,000 and 22 s and 869 MB at
/// 134,000, the offsets' crossings growing faster than the corners.
pub const WATERLINE_SECTION_BUDGET: SectionBudget = SectionBudget {
    exact: 12_000,
    most: 50_000,
};

/// How many times a heightmap's grid is made twice as coarse to bring a
/// level within its budget before the level is refused.
const MAX_COARSENINGS: u32 = 6;

/// How far a section's outlines may be thinned for a cutter of
/// `radius_mm`, mm: a hundredth of the radius, from 0.002 to 0.02
/// (upstream's `sliceDecimationTolerance`).
#[must_use]
pub fn slice_decimation_tolerance_mm(radius_mm: f64) -> f64 {
    (radius_mm * 0.01).clamp(0.002, 0.02)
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
    /// With the boundary *To the model's edge*, the area of the models'
    /// own sections, mm², before the margin that continues at their rim
    /// was joined to `regions`: what a reader weighs against the
    /// models' outline. `None` when nothing of the meshes' rim is in
    /// `regions`, and their area is the models'.
    pub models_mm2: Option<f64>,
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
    /// The heights of what a section reads from a grid: the heightmap
    /// targets, continued beyond their rectangles, and the mesh
    /// targets' rim outside the outline when the surface continues
    /// there (`rim`). `None` when there is neither.
    pub(crate) grid: Option<HeightGrid>,
    /// Whether `grid` holds the meshes' rim.
    pub(crate) rim: bool,
    /// The cell the tool asked for, mm, for the warning.
    pub(crate) asked_cell_mm: f64,
    /// The surface's area: where a contour heightmap's Rest stands in a
    /// section when it is above the level.
    pub(crate) area: Rect,
}

/// The height above a level a model is sectioned at, mm, for a model
/// from `min_z_mm` to `max_z_mm`: a millionth of its height, and
/// 10⁻⁶ mm at least (upstream's `sampleEpsilon`).
fn hair_mm(min_z_mm: f64, max_z_mm: f64) -> f64 {
    ((max_z_mm - min_z_mm).abs() * 1e-6).max(1e-6)
}

impl Sections<'_> {
    /// Where the models are above `z_mm`, their outlines thinned within
    /// `tolerance_mm`, for a reader that can work with `budget`'s corners
    /// a level ([`ROUGH_SECTION_BUDGET`], [`WATERLINE_SECTION_BUDGET`]).
    ///
    /// A mesh is cut a hair above the level, so a flat of the model at
    /// the level itself is not in its section: a cutter at that level
    /// touches the flat and does not cut it. A heightmap's section is
    /// the contour of its grid a hair above the level too. A contour
    /// heightmap's is its regions above the hair, exactly while the
    /// level's corners are within `budget.exact`; over it they are
    /// thinned within `tolerance_mm` as a mesh's are, and the section's
    /// deviation says by how much (2026-12-11: a traced map's fitted
    /// curves are chords a few hundredths of a millimetre long).
    ///
    /// # Errors
    ///
    /// [`CamError::SurfaceTooDense`] when the outlines have more corners
    /// than `budget.most` after thinning, or than `budget.exact` and
    /// `budget.most` after the heightmaps' grid is made as coarse as it
    /// may be, naming the kind of model that has the most of them.
    pub fn at(
        &self,
        z_mm: f64,
        tolerance_mm: f64,
        budget: SectionBudget,
    ) -> Result<Section, CamError> {
        let mut section = Section {
            regions: Vec::new(),
            deviation_mm: 0.0,
            models_mm2: None,
            open_chains: 0,
            warnings: Vec::new(),
        };
        // Each target's area in order, joined once the level is known to
        // be within the budget; and whether it is a contour heightmap's.
        let mut areas: Vec<(Vec<Region>, bool)> = Vec::with_capacity(self.targets.len());
        let (mut mesh_corners, mut contour_corners) = (0_usize, 0_usize);
        let (mut low_mm, mut high_mm) = (f64::INFINITY, f64::NEG_INFINITY);
        for target in self.targets {
            if let Placed::Contour(terraces) = &target.placed {
                // From the vectors (contour heightmap addendum, 175): the
                // parts higher than a hair above the level, united.
                let hair = hair_mm(target.z_bottom_mm, target.z_top_mm);
                let above = terraces.section_above(z_mm + hair, self.area);
                contour_corners += region_corners(&above);
                areas.push((above, true));
                continue;
            }
            let Placed::Mesh { index, .. } = &target.placed else {
                (low_mm, high_mm) = (low_mm.min(target.z_bottom_mm), high_mm.max(target.z_top_mm));
                continue;
            };
            if self.rim {
                // The grid holds this mesh's rim: contoured the same
                // hair above the level as its slice is cut.
                (low_mm, high_mm) = (low_mm.min(target.z_bottom_mm), high_mm.max(target.z_top_mm));
            }
            let rings = mesh_rings(index, z_mm, tolerance_mm);
            section.deviation_mm = section.deviation_mm.max(rings.deviation_mm);
            section.open_chains += rings.open_chains;
            let area = if rings.rings.is_empty() && rings.open_chains > 0 {
                // No usable section at this level: the whole outline
                // stands in, so the model is not cut into where its
                // skin has a hole.
                let warning = Warning::SurfaceOpenMesh {
                    op: self.op.clone(),
                };
                if !section.warnings.contains(&warning) {
                    section.warnings.push(warning);
                }
                target.outline.clone()
            } else {
                mesh_corners += rings.corners();
                filled(&rings.rings)
            };
            areas.push((area, false));
        }
        if mesh_corners + contour_corners > budget.exact && contour_corners > 0 {
            // Thinned as a mesh's slice is, each contour target's area on
            // its own, so its deviation is the reader's tolerance at most.
            contour_corners = 0;
            for (area, _) in areas.iter_mut().filter(|(_, contour)| *contour) {
                let (thinned, deviation_mm) = thinned_area(area, tolerance_mm);
                section.deviation_mm = section.deviation_mm.max(deviation_mm);
                contour_corners += region_corners(&thinned);
                *area = thinned;
            }
        }
        let corners = mesh_corners + contour_corners;
        if corners > budget.most {
            let model = if contour_corners > mesh_corners {
                DenseModel::Contour
            } else {
                DenseModel::Mesh
            };
            return Err(self.too_dense(z_mm, corners, budget.most, model));
        }
        for (area, _) in areas {
            section.regions = joined(section.regions, area);
        }
        if let Some(grid) = &self.grid {
            if self.rim {
                section.models_mm2 = Some(dc_geometry::area_mm2(&section.regions));
            }
            let level_mm = z_mm + hair_mm(low_mm, high_mm);
            let mut coarser: Option<HeightGrid> = None;
            let mut tries = 0;
            let rings = loop {
                let rings = grid_rings(coarser.as_ref().unwrap_or(grid), level_mm, tolerance_mm)?;
                let all = corners + rings.corners();
                if all <= budget.exact || (tries == MAX_COARSENINGS && all <= budget.most) {
                    break rings;
                }
                if tries == MAX_COARSENINGS {
                    let model = if rings.corners() >= mesh_corners.max(contour_corners) {
                        DenseModel::Picture
                    } else if contour_corners > mesh_corners {
                        DenseModel::Contour
                    } else {
                        DenseModel::Mesh
                    };
                    return Err(self.too_dense(z_mm, all, budget.most, model));
                }
                tries += 1;
                coarser = Some(coarsened(coarser.as_ref().unwrap_or(grid))?);
            };
            if let Some(used) = &coarser {
                section.warnings.push(Warning::SurfaceSamplingReduced {
                    op: self.op.clone(),
                    asked_mm: self.asked_cell_mm,
                    used_mm: used.cell_mm(),
                });
            }
            section.deviation_mm = section.deviation_mm.max(rings.deviation_mm);
            section.regions = joined(section.regions, filled(&rings.rings));
        }
        Ok(section)
    }

    /// The mesh targets' faces that can hold something over a place
    /// their sections do not show ([`Undersides`]): what a strategy
    /// that keeps out of everything above a level reads between two
    /// levels. A heightmap has none: it is a height over every point,
    /// with nothing under anything, and its section at a level holds
    /// its section at every level above.
    pub(crate) fn undersides(&self) -> Undersides {
        let faces: Vec<_> = self
            .targets
            .iter()
            .filter_map(|target| match &target.placed {
                Placed::Mesh { mesh, .. } => Some(mesh.corners()),
                Placed::Picture(_) | Placed::Contour(_) => None,
            })
            .flatten()
            .collect();
        Undersides::of(&faces)
    }

    /// The cell of the heightmaps' grid, mm; `None` when no target is a
    /// heightmap.
    #[must_use]
    pub fn cell_mm(&self) -> Option<f64> {
        self.grid.as_ref().map(HeightGrid::cell_mm)
    }

    /// The kind of model a level of these sections that is too dense
    /// is said to be, when what has its corners is not known (a reader's
    /// own count of what it has protected): the kind of the most
    /// targets, a mesh before a contour heightmap before a picture.
    #[must_use]
    pub fn dense_model(&self) -> DenseModel {
        let count = |kind: DenseModel| {
            self.targets
                .iter()
                .filter(|t| {
                    kind == match t.placed {
                        Placed::Mesh { .. } => DenseModel::Mesh,
                        Placed::Picture(_) => DenseModel::Picture,
                        Placed::Contour(_) => DenseModel::Contour,
                    }
                })
                .count()
        };
        [DenseModel::Mesh, DenseModel::Contour, DenseModel::Picture]
            .into_iter()
            .rev()
            .max_by_key(|&kind| count(kind))
            .unwrap_or(DenseModel::Mesh)
    }

    fn too_dense(&self, z_mm: f64, vertices: usize, budget: usize, model: DenseModel) -> CamError {
        CamError::SurfaceTooDense {
            op: self.op.clone(),
            z_mm,
            vertices,
            budget,
            model,
        }
    }
}

/// How many corners `regions`' outlines have.
fn region_corners(regions: &[Region]) -> usize {
    regions
        .iter()
        .map(|r| {
            r.outer().polyline().vertices().len()
                + r.holes()
                    .iter()
                    .map(|h| h.polyline().vertices().len())
                    .sum::<usize>()
        })
        .sum()
}

/// `area`'s outlines each thinned within `tolerance_mm`
/// ([`simplify_closed_ring`]) and filled again by the even-odd rule, as
/// a mesh's slice is, and the farthest any moved, mm. An outline with an
/// arc is left as it is: a contour heightmap's have none.
fn thinned_area(area: &[Region], tolerance_mm: f64) -> (Vec<Region>, f64) {
    let mut deviation_mm = 0.0_f64;
    let mut rings: Vec<Vec<Point>> = Vec::new();
    let mut curved: Vec<Polyline> = Vec::new();
    for contour in area
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
    {
        let polyline = contour.polyline();
        if polyline.vertices().iter().any(|v| v.bulge.abs() > 1e-12) {
            curved.push(polyline.clone());
            continue;
        }
        let points: Vec<Point> = polyline.vertices().iter().map(|v| v.point()).collect();
        let (thinned, moved_mm) = simplify_closed_ring(&points, tolerance_mm);
        deviation_mm = deviation_mm.max(moved_mm);
        rings.push(thinned);
    }
    let mut outlines: Vec<Polyline> = rings
        .iter()
        .map(|ring| Polyline::new(ring.iter().map(|p| Vertex::line(p.x, p.y)).collect(), true))
        .collect();
    outlines.extend(curved);
    (
        resolve_fill(&outlines, FillRule::EvenOdd, BOUNDARY_TOLERANCE_MM),
        deviation_mm,
    )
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
    let (min_mm, max_mm) = (index.min_z_mm(), index.max_z_mm());
    let hair_mm = hair_mm(min_mm, max_mm);
    let mut rings = Rings {
        rings: Vec::new(),
        deviation_mm: 0.0,
        open_chains: 0,
    };
    if !(z_mm <= max_mm - hair_mm && z_mm >= min_mm - hair_mm) {
        return rings;
    }
    let slice = index.slice((z_mm + hair_mm).max(min_mm + hair_mm).min(max_mm - hair_mm));
    rings.open_chains = slice.open_chains;
    for polygon in slice.polygons.iter().filter(|p| p.len() >= 3) {
        let (thinned, deviation_mm) = simplify_closed_ring(polygon, tolerance_mm);
        rings.deviation_mm = rings.deviation_mm.max(deviation_mm);
        rings.rings.push(thinned);
    }
    rings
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
    let (origin, cell_mm) = (grid.origin(), grid.cell_mm());
    let (nx, ny) = (grid.nx().div_ceil(2), grid.ny().div_ceil(2));
    let area = Rect {
        min: origin,
        max: Point::new(
            origin.x + f64::from(nx) * 2.0 * cell_mm,
            origin.y + f64::from(ny) * 2.0 * cell_mm,
        ),
    };
    HeightGrid::from_fn(area, cell_mm * 2.0, |rect| {
        // The four cells' middles are a quarter and three quarters of
        // the way across the new cell.
        let (width_mm, height_mm) = (rect.width_mm(), rect.height_mm());
        [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)]
            .into_iter()
            .filter_map(|(across, up)| {
                let middle =
                    Point::new(rect.min.x + width_mm * across, rect.min.y + height_mm * up);
                let (i, j) = grid.cell_at(middle)?;
                grid.z_mm(i, j)
            })
            .reduce(f64::max)
    })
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
    let unchanged = || (ring.to_vec(), 0.0);
    // A tolerance that is not a number thins nothing either.
    if tolerance_mm.is_nan() || tolerance_mm <= 0.0 || ring.len() < 4 {
        return unchanged();
    }
    let Some(&first) = ring.first() else {
        return unchanged();
    };
    let mut split = 0;
    let mut farthest_mm = 0.0;
    for (index, p) in ring.iter().enumerate().skip(1) {
        let d_mm = p.distance_to(first);
        if d_mm > farthest_mm {
            (farthest_mm, split) = (d_mm, index);
        }
    }
    if split < 2 || split > ring.len() - 2 {
        return unchanged();
    }
    let (Some(out), Some(back)) = (ring.get(..=split), ring.get(split..)) else {
        return unchanged();
    };
    let (out, out_deviation_mm) = thinned_run(out, tolerance_mm);
    let mut back = back.to_vec();
    back.push(first);
    let (back, back_deviation_mm) = thinned_run(&back, tolerance_mm);
    // The way back starts on the split point and ends on the first,
    // both of which the way out already holds.
    let mut thinned = out;
    thinned.extend(back.iter().take(back.len().saturating_sub(1)).skip(1));
    // Exactly 0: a ring that folded flat encloses nothing.
    if thinned.len() < 3 || doubled_area(&thinned).abs() <= 0.0 {
        return unchanged();
    }
    (thinned, out_deviation_mm.max(back_deviation_mm))
}

#[cfg(test)]
mod tests;
