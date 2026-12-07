// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The models' rim: the surface outside their outline for the boundary
//! *To the model's edge* (the maintainer's decision of 2026-12-06;
//! `docs/specs/phase-7/design.md`, "The boundary, the floor and kept
//! material"). No upstream: PureCutCNC has no such boundary.
//!
//! **The rule.** Outside the outline of an operation's models the
//! surface continues at the height of their rim: a point there takes
//! the height the meshes have, seen from above, at the nearest point of
//! the outline. So a model with upright sides has its top all round it
//! and nothing is cut there; one with a rounded edge has its widest
//! line, and is cut round down to that and no lower. It is the rule a
//! heightmap already has beyond its rectangle
//! (`HeightSamples::at_nearest`, 2026-12-02), for meshes.
//!
//! **How it is read.** The outline is cut into stretches of
//! [`STRETCH_MM`] or less, and each holds one height: the highest the
//! meshes reach over it, within [`REACH_MM`] of it in plan. A stretch
//! the meshes do not reach that near (an outline is simplified to a
//! hundredth of a millimetre, and a large mesh's is a grid's) is given
//! a wider look, four times and four times again up to
//! [`WIDEST_REACH_MM`]; one they are nowhere near has no height, and
//! continues nothing (a heightmap's part of the outline, which
//! continues by its own rule). Then:
//!
//! - [`Rim::at`] is the height of the stretch nearest a point outside
//!   the outline, the higher of two as near;
//! - [`Rim::highest_over`] is, for a cell of a grid, the highest of
//!   every stretch that is nearest to some point of the cell. A point
//!   of the cell is within the cell's half diagonal `h` of its middle
//!   `c`, so its nearest stretch is within `d(c) + 2h` of `c`, and the
//!   stretches that near are all taken: never below [`Rim::at`]
//!   anywhere in the cell, and a smaller cell inside it never holds
//!   more.
//!
//! Every reader of a [`Surface`](super::Surface) has it from these two:
//! the grids a strategy drops its cutter on, the grid the sections are
//! contoured from, and `floor_at`.
//!
//! **The edge line.** A stock cut from both sides is cut round a model
//! down to the model's edge line from each, and no further
//! (`docs/specs/phase-7/two-sided-design.md`, "The edge line, from both
//! faces"). For that a stretch also holds the lowest the meshes reach
//! over it, found the same way, and its edge is [`edge_of_band`] of the
//! two and the middle of the stock's thickness: the band rule, the
//! maintainer's decision of 2026-12-07 (the design's open question 7).
//! [`Rim::edge_at`] and [`Rim::edge_over`] are to the edge what
//! [`Rim::at`] and [`Rim::highest_over`] are to the rim. The other side's
//! view holds the same mesh turned over, so it reads `T − lowest` and `T
//! − highest` at the same stretch, and the middle of the thickness is
//! the one height the turn leaves where it is
//! ([`dc_project::Turn::mid_z_mm`]), so its edge is this one's turned:
//! the two sides meet without either knowing the other. A project with
//! one side reads no lowest and no edge, and its rim is what it was.
//!
//! Y-up: an outline's rings are read by the even-odd rule and by
//! distance, so no winding is read.

use dc_geometry::{Point, Point3, Rect, Region, TriMesh};
use dc_project::{InstanceId, OperationId, Project};

use super::boundary::{Placed, target_of};

/// The edge line of the model that `instance` places, as one height, mm
/// above the stock bottom: what *Centre in thickness* puts half way up
/// a stock cut from both sides (two-sided functional spec, capability
/// 158). Each stretch of the model's outline has its band, the highest
/// and the lowest the mesh reaches there, read at the band's own middle
/// (`edge_of_band` with the middle taken from the band, so that the line
/// centred does not depend on where the model stands: centred so, a
/// band is across the stock's middle, where the band rule reads it
/// too), and this is their mean, each weighted by its length: on a
/// model whose edge is level (a ball, a lens) it is that level, and on
/// one whose edge climbs (a spoon's handle) the height it keeps on
/// average round the outline.
///
/// `None` for an instance that is not of a mesh model placed with both
/// its heights, and where no stretch has the mesh near it: a heightmap
/// has no underside, so no edge line.
#[must_use]
pub fn model_edge_line_mm(project: &Project, instance: &InstanceId) -> Option<f64> {
    // A target needs an operation only to name it in a refusal, and a
    // refusal here is said as `None`.
    let target = target_of(project, &OperationId::new(""), instance).ok()?;
    let Placed::Mesh { mesh, .. } = &target.placed else {
        return None;
    };
    // Any middle reads the lowest; each stretch is then read at its own.
    let mid_mm = dc_project::Turn::of(project).ok()?.mid_z_mm();
    Rim::of(&target.outline, mesh, Some(mid_mm))?.mean_edge_mm()
}

/// The longest stretch of outline that holds one height, mm.
pub(crate) const STRETCH_MM: f64 = 0.25;

/// How near a stretch the meshes are read, mm, at first: over the
/// rounding of an outline made from the mesh's own corners, and narrow
/// enough that a face leaning in from the rim rises little across it.
pub(crate) const REACH_MM: f64 = 0.002;

/// The widest a stretch is looked round for the meshes, mm.
pub(crate) const WIDEST_REACH_MM: f64 = 2.5;

/// Buckets along the longer side of an index, at most.
const BUCKETS: f64 = 128.0;

/// The narrowest bucket, mm.
const BUCKET_MIN_MM: f64 = 0.25;

/// Two distances nearer than this are one, mm.
const SAME_MM: f64 = 1e-9;

/// A square grid of buckets over a rectangle of the plan.
#[derive(Debug, Clone)]
struct Buckets {
    origin: Point,
    size_mm: f64,
    nx: usize,
    ny: usize,
    /// Where each bucket's ids start in `ids`; one more than buckets.
    starts: Vec<u32>,
    ids: Vec<u32>,
}

impl Buckets {
    /// Buckets over `bounds`, holding each of `boxes` (the box round one
    /// item, by its place in the list) in every bucket it reaches.
    fn of(bounds: Rect, boxes: &[Rect]) -> Self {
        let longer_mm = bounds.width_mm().max(bounds.height_mm());
        let size_mm = (longer_mm / BUCKETS).max(BUCKET_MIN_MM);
        let origin = Point::new(bounds.min.x - size_mm, bounds.min.y - size_mm);
        let count = |span_mm: f64| {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "at most the buckets of a side and two, and at least one"
            )]
            let n = (span_mm / size_mm).ceil().clamp(1.0, BUCKETS + 4.0) as usize;
            n + 2
        };
        let (nx, ny) = (count(bounds.width_mm()), count(bounds.height_mm()));
        let mut grid = Self {
            origin,
            size_mm,
            nx,
            ny,
            starts: vec![0; nx * ny + 1],
            ids: Vec::new(),
        };
        // Counted, then filled: two passes, no list a bucket.
        let mut counts = vec![0_u32; nx * ny];
        for bounds in boxes {
            let ((i0, i1), (j0, j1)) = grid.span(*bounds);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    if let Some(n) = counts.get_mut(j * nx + i) {
                        *n = n.saturating_add(1);
                    }
                }
            }
        }
        let mut total = 0_u32;
        for (k, n) in counts.iter().enumerate() {
            if let Some(start) = grid.starts.get_mut(k) {
                *start = total;
            }
            total = total.saturating_add(*n);
        }
        if let Some(end) = grid.starts.last_mut() {
            *end = total;
        }
        grid.ids = vec![0; total as usize];
        let mut filled = vec![0_u32; nx * ny];
        for (id, bounds) in boxes.iter().enumerate() {
            let Ok(id) = u32::try_from(id) else { break };
            let ((i0, i1), (j0, j1)) = grid.span(*bounds);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let k = j * nx + i;
                    let (Some(start), Some(used)) = (grid.starts.get(k), filled.get_mut(k)) else {
                        continue;
                    };
                    if let Some(slot) = grid.ids.get_mut((*start + *used) as usize) {
                        *slot = id;
                    }
                    *used += 1;
                }
            }
        }
        grid
    }

    /// The column `x` is in, held to the grid.
    fn column(&self, x: f64) -> usize {
        Self::index((x - self.origin.x) / self.size_mm, self.nx)
    }

    /// The row `y` is in, held to the grid.
    fn row(&self, y: f64) -> usize {
        Self::index((y - self.origin.y) / self.size_mm, self.ny)
    }

    fn index(at: f64, count: usize) -> usize {
        if at.is_nan() || at <= 0.0 {
            return 0;
        }
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "positive, and held to the grid below"
        )]
        let whole = at.floor().min(1e9) as usize;
        whole.min(count.saturating_sub(1))
    }

    /// The columns and the rows `bounds` reaches.
    fn span(&self, bounds: Rect) -> ((usize, usize), (usize, usize)) {
        (
            (self.column(bounds.min.x), self.column(bounds.max.x)),
            (self.row(bounds.min.y), self.row(bounds.max.y)),
        )
    }

    /// The ids in bucket (`i`, `j`).
    fn held(&self, i: usize, j: usize) -> &[u32] {
        let k = j * self.nx + i;
        let (Some(from), Some(to)) = (self.starts.get(k), self.starts.get(k + 1)) else {
            return &[];
        };
        self.ids.get(*from as usize..*to as usize).unwrap_or(&[])
    }
}

/// A stretch of the outline and the height the meshes have at it.
#[derive(Debug, Clone, Copy)]
struct Stretch {
    a: Point,
    b: Point,
    /// The rim's height here, mm above the stock bottom; `None` where
    /// no mesh is near.
    z_mm: Option<f64>,
    /// The lowest the meshes reach here, mm above the stock bottom:
    /// read for a stock cut from both sides alone, and `None` otherwise
    /// and where no mesh is near.
    low_mm: Option<f64>,
}

/// The edge line's height at a stretch of the outline where the meshes
/// reach from `lowest_mm` to `highest_mm`, in a stock whose thickness
/// has its middle at `mid_mm`, mm.
///
/// On a model with a rounded edge the two are one height but for the
/// lean of the facets beside the outline, and that is the line where
/// the model is widest. On a model with an upright wall at its outline
/// they are the wall's foot and its top, and "the line where the model
/// is widest" (functional capability 162) is a band of heights, not a
/// line.
///
/// **The band rule**, the maintainer's decision of 2026-12-07 (the
/// two-sided design addendum's open question 7, the functional spec's
/// open question 11): the edge line is the middle of the stock's
/// thickness wherever the band crosses it, and where the band lies
/// wholly above or below the middle, the end of it nearest the middle:
/// `clamp(mid, lowest, highest)`. The deeper of the two sides' cuts
/// round the model is then as shallow as it can be. Where there is no
/// band (the two are one height) the line is that height. This function
/// is the one place the rule is made: every reader of the edge line has
/// it from here, through [`Rim::edge_at`] and [`Rim::edge_over`]. A
/// project with one side never asks, and keeps its rim.
///
/// The other face's view reads `T − highest`, `T − lowest` and the same
/// middle, `T − mid` being `mid` to the bit, so its edge line is `T −`
/// this one: one plane of the stock. A middle that is not a number is
/// held to the band's top, never read as no edge.
pub(crate) fn edge_of_band(highest_mm: f64, lowest_mm: f64, mid_mm: f64) -> f64 {
    // `f64::min` and `max` pass over a NaN, and never panic as `clamp`
    // does on a band read upside down: that is held to its lowest.
    mid_mm.min(highest_mm).max(lowest_mm)
}

impl Stretch {
    fn distance_mm(&self, p: Point) -> f64 {
        let (dx, dy) = (self.b.x - self.a.x, self.b.y - self.a.y);
        let length_sq = dx * dx + dy * dy;
        let t = if length_sq > 0.0 {
            (((p.x - self.a.x) * dx + (p.y - self.a.y) * dy) / length_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p.x - (self.a.x + t * dx)).hypot(p.y - (self.a.y + t * dy))
    }

    fn bounds(&self) -> Rect {
        Rect::from_point(self.a).including(self.b)
    }

    /// The edge line's height here in a stock whose middle is at
    /// `mid_mm` ([`edge_of_band`]); `None` where no mesh is near, and for
    /// a rim that read no lowest.
    fn edge_mm(&self, mid_mm: Option<f64>) -> Option<f64> {
        Some(edge_of_band(self.z_mm?, self.low_mm?, mid_mm?))
    }
}

/// Where a bucket of the outline's index is, when no stretch is in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    /// A stretch is in it: either side.
    Edge,
    Inside,
    Outside,
}

/// The rim of an operation's models (module docs).
#[derive(Debug, Clone)]
pub(crate) struct Rim {
    stretches: Vec<Stretch>,
    index: Buckets,
    /// How many buckets from each bucket the nearest one holding a
    /// stretch is, as a king moves: 0 for one that holds one.
    rings: Vec<u32>,
    /// Which side of the outline each bucket with no stretch is.
    sides: Vec<Side>,
    /// The middle of the stock's thickness, mm above the stock bottom,
    /// for the edge line ([`edge_of_band`]); `None` for a rim made
    /// without the edge.
    mid_mm: Option<f64>,
}

impl Rim {
    /// The rim of the meshes `mesh`, placed, along `outline`, the
    /// models' outline; `None` when the outline has no stretch. With the
    /// middle of the stock's thickness `edge_mid_mm`, each stretch also
    /// holds the lowest the meshes reach over it, for the edge line of a
    /// stock cut from both sides (module docs); without, the rim alone,
    /// as a project with one side reads it.
    pub(crate) fn of(outline: &[Region], mesh: &TriMesh, edge_mid_mm: Option<f64>) -> Option<Self> {
        let edge = edge_mid_mm.is_some();
        let mut stretches = Vec::new();
        for contour in outline
            .iter()
            .flat_map(|region| std::iter::once(region.outer()).chain(region.holes()))
        {
            for segment in contour.polyline().segments() {
                let length_mm = segment.length_mm();
                if !(length_mm.is_finite() && length_mm > 0.0) {
                    continue;
                }
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a whole number from 1 to a million"
                )]
                let pieces = (length_mm / STRETCH_MM).ceil().clamp(1.0, 1e6) as u32;
                let point = |k: u32| {
                    if k == 0 {
                        Some(segment.start)
                    } else if k == pieces {
                        Some(segment.end)
                    } else {
                        segment
                            .point_at(length_mm * f64::from(k) / f64::from(pieces))
                            .map(|(p, _)| p)
                    }
                };
                for k in 0..pieces {
                    if let (Some(a), Some(b)) = (point(k), point(k + 1)) {
                        stretches.push(Stretch {
                            a,
                            b,
                            z_mm: None,
                            low_mm: None,
                        });
                    }
                }
            }
        }
        let bounds = stretches
            .iter()
            .map(Stretch::bounds)
            .reduce(|all, r| all.including(r.min).including(r.max))?;
        let faces = Faces::of(mesh);
        for stretch in &mut stretches {
            if edge {
                let span = faces.span_along(stretch.a, stretch.b, true);
                stretch.z_mm = span.map(|(_, highest_mm)| highest_mm);
                stretch.low_mm = span.map(|(lowest_mm, _)| lowest_mm);
            } else {
                stretch.z_mm = faces.highest_along(stretch.a, stretch.b);
            }
        }
        let boxes: Vec<Rect> = stretches.iter().map(Stretch::bounds).collect();
        let index = Buckets::of(bounds, &boxes);
        let mut rim = Self {
            stretches,
            rings: Vec::new(),
            sides: Vec::new(),
            index,
            mid_mm: edge_mid_mm,
        };
        rim.rings = rim.ring_distances();
        rim.sides = (0..rim.index.nx * rim.index.ny)
            .map(|k| {
                if rim.rings.get(k).copied().unwrap_or(0) == 0 {
                    return Side::Edge;
                }
                let (i, j) = (k % rim.index.nx, k / rim.index.nx);
                #[allow(clippy::cast_precision_loss, reason = "a bucket's place")]
                let middle = Point::new(
                    rim.index.origin.x + (i as f64 + 0.5) * rim.index.size_mm,
                    rim.index.origin.y + (j as f64 + 0.5) * rim.index.size_mm,
                );
                if rim.cast(middle) {
                    Side::Inside
                } else {
                    Side::Outside
                }
            })
            .collect();
        Some(rim)
    }

    /// The edge line round the whole outline as one height: each
    /// stretch's edge weighted by its length, mm ([`model_edge_line_mm`]).
    /// `None` for a rim made without the edge, or with no stretch the
    /// meshes reach.
    fn mean_edge_mm(&self) -> Option<f64> {
        let (mut sum_mm2, mut length_mm) = (0.0, 0.0);
        for stretch in &self.stretches {
            let own_middle = stretch
                .z_mm
                .zip(stretch.low_mm)
                .map(|(high_mm, low_mm)| f64::midpoint(high_mm, low_mm));
            if let Some(edge_mm) = stretch.edge_mm(own_middle) {
                let long_mm = stretch.a.distance_to(stretch.b);
                sum_mm2 += edge_mm * long_mm;
                length_mm += long_mm;
            }
        }
        (length_mm > 0.0).then(|| sum_mm2 / length_mm)
    }

    /// For every bucket, how many buckets away the nearest one holding
    /// a stretch is, as a king moves: two sweeps of a chamfer, which is
    /// exact for that distance.
    fn ring_distances(&self) -> Vec<u32> {
        let (nx, ny) = (self.index.nx, self.index.ny);
        let far = u32::MAX / 2;
        let mut rings: Vec<u32> = (0..nx * ny)
            .map(|k| {
                if self.index.held(k % nx, k / nx).is_empty() {
                    far
                } else {
                    0
                }
            })
            .collect();
        let at = |rings: &[u32], i: usize, j: usize| rings.get(j * nx + i).copied().unwrap_or(far);
        for j in 0..ny {
            for i in 0..nx {
                let mut least = at(&rings, i, j);
                if i > 0 {
                    least = least.min(at(&rings, i - 1, j) + 1);
                }
                if j > 0 {
                    least = least.min(at(&rings, i, j - 1) + 1);
                    if i > 0 {
                        least = least.min(at(&rings, i - 1, j - 1) + 1);
                    }
                    if i + 1 < nx {
                        least = least.min(at(&rings, i + 1, j - 1) + 1);
                    }
                }
                if let Some(slot) = rings.get_mut(j * nx + i) {
                    *slot = least;
                }
            }
        }
        for j in (0..ny).rev() {
            for i in (0..nx).rev() {
                let mut least = at(&rings, i, j);
                if i + 1 < nx {
                    least = least.min(at(&rings, i + 1, j) + 1);
                }
                if j + 1 < ny {
                    least = least.min(at(&rings, i, j + 1) + 1);
                    if i + 1 < nx {
                        least = least.min(at(&rings, i + 1, j + 1) + 1);
                    }
                    if i > 0 {
                        least = least.min(at(&rings, i - 1, j + 1) + 1);
                    }
                }
                if let Some(slot) = rings.get_mut(j * nx + i) {
                    *slot = least;
                }
            }
        }
        rings
    }

    /// True when `p` is inside the outline, by the even-odd rule along
    /// a ray towards +X: a stretch is counted where it crosses the
    /// ray, in the bucket the crossing is in, so once.
    fn cast(&self, p: Point) -> bool {
        let index = &self.index;
        #[allow(clippy::cast_precision_loss, reason = "a bucket's place")]
        let top_mm = index.origin.y + index.ny as f64 * index.size_mm;
        if !(p.y >= index.origin.y && p.y < top_mm) {
            return false;
        }
        let j = index.row(p.y);
        let mut crossings = 0_u32;
        for i in index.column(p.x)..index.nx {
            for &id in index.held(i, j) {
                let Some(s) = self.stretches.get(id as usize) else {
                    continue;
                };
                if (s.a.y > p.y) == (s.b.y > p.y) {
                    continue;
                }
                let x = s.a.x + (p.y - s.a.y) / (s.b.y - s.a.y) * (s.b.x - s.a.x);
                if x > p.x && index.column(x) == i {
                    crossings += 1;
                }
            }
        }
        crossings % 2 == 1
    }

    /// The bucket `p` is in, held to the index, and the side of the
    /// outline all of that bucket is on when no stretch is in it and
    /// `p` is truly in it.
    fn bucket(&self, p: Point) -> (usize, usize, Side) {
        let index = &self.index;
        let (i, j) = (index.column(p.x), index.row(p.y));
        #[allow(clippy::cast_precision_loss, reason = "a bucket's place")]
        let on = p.x >= index.origin.x
            && p.y >= index.origin.y
            && p.x < index.origin.x + index.nx as f64 * index.size_mm
            && p.y < index.origin.y + index.ny as f64 * index.size_mm;
        let side = if on {
            self.sides
                .get(j * index.nx + i)
                .copied()
                .unwrap_or(Side::Edge)
        } else {
            // The index covers the outline and a bucket round it.
            Side::Outside
        };
        (i, j, side)
    }

    /// True when `p` is inside the outline.
    fn inside(&self, p: Point) -> bool {
        match self.bucket(p).2 {
            Side::Inside => true,
            Side::Outside => false,
            Side::Edge => self.cast(p),
        }
    }

    /// How far the nearest stretch is from `p`, mm; infinite for none.
    fn nearest_mm(&self, p: Point) -> f64 {
        let index = &self.index;
        let (i, j, _) = self.bucket(p);
        let first = self
            .rings
            .get(j * index.nx + i)
            .copied()
            .unwrap_or(0)
            .min(u32::try_from(index.nx.max(index.ny)).unwrap_or(u32::MAX))
            as usize;
        let mut best_mm = f64::INFINITY;
        let most = index.nx.max(index.ny);
        for ring in first..=most {
            // Every bucket nearer than this ring has been read: what is
            // left is at least `ring − 1` buckets away.
            #[allow(clippy::cast_precision_loss, reason = "a count of buckets")]
            if best_mm <= (ring as f64 - 1.0) * index.size_mm {
                break;
            }
            let (i0, i1) = (i.saturating_sub(ring), (i + ring).min(index.nx - 1));
            let (j0, j1) = (j.saturating_sub(ring), (j + ring).min(index.ny - 1));
            for b in j0..=j1 {
                for a in i0..=i1 {
                    // Only the ring itself: the buckets inside it are read.
                    if a.abs_diff(i).max(b.abs_diff(j)) != ring {
                        continue;
                    }
                    for &id in index.held(a, b) {
                        if let Some(s) = self.stretches.get(id as usize) {
                            best_mm = best_mm.min(s.distance_mm(p));
                        }
                    }
                }
            }
        }
        best_mm
    }

    /// The highest of the stretches within `within_mm` of `p` that hold
    /// a height; `None` when none does.
    fn highest_within(&self, p: Point, within_mm: f64) -> Option<f64> {
        let index = &self.index;
        let ((i0, i1), (j0, j1)) = index.span(Rect {
            min: Point::new(p.x - within_mm, p.y - within_mm),
            max: Point::new(p.x + within_mm, p.y + within_mm),
        });
        let mut highest: Option<f64> = None;
        for j in j0..=j1 {
            for i in i0..=i1 {
                for &id in index.held(i, j) {
                    let Some(s) = self.stretches.get(id as usize) else {
                        continue;
                    };
                    if let Some(z_mm) = s.z_mm
                        && highest.is_none_or(|h| z_mm > h)
                        && s.distance_mm(p) <= within_mm
                    {
                        highest = Some(z_mm);
                    }
                }
            }
        }
        highest
    }

    /// The lowest and the highest edge line of the stretches within
    /// `within_mm` of `p` that hold one, in that order; `None` when
    /// none does.
    fn edges_within(&self, p: Point, within_mm: f64) -> Option<(f64, f64)> {
        let index = &self.index;
        let ((i0, i1), (j0, j1)) = index.span(Rect {
            min: Point::new(p.x - within_mm, p.y - within_mm),
            max: Point::new(p.x + within_mm, p.y + within_mm),
        });
        let mut found: Option<(f64, f64)> = None;
        for j in j0..=j1 {
            for i in i0..=i1 {
                for &id in index.held(i, j) {
                    let Some(s) = self.stretches.get(id as usize) else {
                        continue;
                    };
                    if let Some(edge_mm) = s.edge_mm(self.mid_mm)
                        && found.is_none_or(|(low, high)| edge_mm < low || edge_mm > high)
                        && s.distance_mm(p) <= within_mm
                    {
                        found = Some(found.map_or((edge_mm, edge_mm), |(low, high)| {
                            (low.min(edge_mm), high.max(edge_mm))
                        }));
                    }
                }
            }
        }
        found
    }

    /// The edge line's height beside the models at `p`, mm above the
    /// stock bottom: at the nearest point of the outline. `None` inside
    /// the outline, where the nearest of the outline has no mesh at it,
    /// and for a rim made without the edge.
    ///
    /// Where two stretches are as near (off a corner of the outline, to
    /// every point of the wedge outside it) the line is the middle of
    /// theirs, not the higher as [`Rim::at`] has it: the other side's
    /// view reads each stretch at `T −` this one's, so it finds the
    /// same two and the same middle, turned, and the two sides agree
    /// where a higher of two would have each stop short of the other.
    pub(crate) fn edge_at(&self, p: Point) -> Option<f64> {
        if self.inside(p) {
            return None;
        }
        let nearest_mm = self.nearest_mm(p);
        if !nearest_mm.is_finite() {
            return None;
        }
        self.edges_within(p, nearest_mm + SAME_MM)
            .map(|(low_mm, high_mm)| f64::midpoint(low_mm, high_mm))
    }

    /// The continued surface's height at `p`, mm above the stock
    /// bottom: the rim at the nearest point of the outline. `None`
    /// inside the outline, where the models themselves are, and where
    /// the nearest of the outline has no mesh at it.
    pub(crate) fn at(&self, p: Point) -> Option<f64> {
        if self.inside(p) {
            return None;
        }
        let nearest_mm = self.nearest_mm(p);
        if !nearest_mm.is_finite() {
            return None;
        }
        self.highest_within(p, nearest_mm + SAME_MM)
    }

    /// The highest the continued surface reaches over `cell`, mm: never
    /// below [`Rim::at`] at any point of it (module docs). `None` for a
    /// cell wholly inside the outline.
    pub(crate) fn highest_over(&self, cell: Rect) -> Option<f64> {
        let (middle, within_mm) = self.gathered_over(cell)?;
        self.highest_within(middle, within_mm)
    }

    /// The highest the edge line is beside `cell`, mm: never below
    /// [`Rim::edge_at`] at any point of it, by the stretches
    /// [`Rim::highest_over`] gathers. `None` for a cell wholly inside
    /// the outline, and for a rim made without the edge.
    pub(crate) fn edge_over(&self, cell: Rect) -> Option<f64> {
        let (middle, within_mm) = self.gathered_over(cell)?;
        self.edges_within(middle, within_mm)
            .map(|(_, high_mm)| high_mm)
    }

    /// The middle of `cell` and how near it every stretch is that is
    /// nearest to some point of the cell (module docs); `None` for a
    /// cell wholly inside the outline.
    fn gathered_over(&self, cell: Rect) -> Option<(Point, f64)> {
        let middle = Point::new(
            f64::midpoint(cell.min.x, cell.max.x),
            f64::midpoint(cell.min.y, cell.max.y),
        );
        let half_mm = cell.width_mm().hypot(cell.height_mm()) / 2.0;
        let (i, j, side) = self.bucket(middle);
        if side == Side::Inside {
            // Every stretch is at least a bucket less than its rings away.
            let rings = self.rings.get(j * self.index.nx + i).copied().unwrap_or(0);
            if (f64::from(rings) - 1.0) * self.index.size_mm > half_mm {
                return None;
            }
        }
        let nearest_mm = self.nearest_mm(middle);
        if !nearest_mm.is_finite() {
            return None;
        }
        if nearest_mm > half_mm && self.inside(middle) {
            return None;
        }
        Some((middle, nearest_mm + 2.0 * half_mm + SAME_MM))
    }
}

/// The meshes' triangles, filed by where they are in plan.
struct Faces {
    corners: Vec<[Point3; 3]>,
    index: Option<Buckets>,
}

impl Faces {
    fn of(mesh: &TriMesh) -> Self {
        let corners: Vec<[Point3; 3]> = mesh.corners().collect();
        let boxes: Vec<Rect> = corners
            .iter()
            .map(|[a, b, c]| Rect::from_point(a.xy()).including(b.xy()).including(c.xy()))
            .collect();
        let index = boxes
            .iter()
            .copied()
            .reduce(|all, r| all.including(r.min).including(r.max))
            .map(|bounds| Buckets::of(bounds, &boxes));
        Self { corners, index }
    }

    /// The highest the meshes reach over the stretch from `a` to `b`
    /// and within [`REACH_MM`] of it in plan; with none there, within
    /// four times that, and so on up to [`WIDEST_REACH_MM`].
    fn highest_along(&self, a: Point, b: Point) -> Option<f64> {
        self.span_along(a, b, false)
            .map(|(_, highest_mm)| highest_mm)
    }

    /// The lowest and the highest the meshes reach over the stretch
    /// from `a` to `b`, in that order, as [`Faces::highest_along`]
    /// looks for the highest: both within the reach that first finds
    /// any. The lowest is looked for only with `lowest_too`; without,
    /// what stands for it is not to be read.
    fn span_along(&self, a: Point, b: Point, lowest_too: bool) -> Option<(f64, f64)> {
        let index = self.index.as_ref()?;
        let length_mm = a.distance_to(b);
        if !(length_mm.is_finite() && length_mm > 0.0) {
            return None;
        }
        let (ux, uy) = ((b.x - a.x) / length_mm, (b.y - a.y) / length_mm);
        let mut reach_mm = REACH_MM;
        let mut polygon: Vec<Point3> = Vec::with_capacity(8);
        let mut scratch: Vec<Point3> = Vec::with_capacity(8);
        while reach_mm <= WIDEST_REACH_MM {
            let around = Rect::from_point(a).including(b);
            let ((i0, i1), (j0, j1)) = index.span(Rect {
                min: Point::new(around.min.x - reach_mm, around.min.y - reach_mm),
                max: Point::new(around.max.x + reach_mm, around.max.y + reach_mm),
            });
            let mut highest: Option<f64> = None;
            let mut lowest: Option<f64> = None;
            for j in j0..=j1 {
                for i in i0..=i1 {
                    for &id in index.held(i, j) {
                        let Some(corners) = self.corners.get(id as usize) else {
                            continue;
                        };
                        // A face wholly below what is found adds nothing
                        // to the highest, and one wholly above nothing
                        // to the lowest.
                        let top_mm = corners
                            .iter()
                            .map(|p| p.z)
                            .fold(f64::NEG_INFINITY, f64::max);
                        let adds_low = lowest_too && {
                            let bottom_mm =
                                corners.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
                            lowest.is_none_or(|l| bottom_mm < l)
                        };
                        if highest.is_some_and(|h| top_mm <= h) && !adds_low {
                            continue;
                        }
                        polygon.clear();
                        polygon.extend_from_slice(corners);
                        // Along the stretch and across it, the reach
                        // past each end and to each side.
                        let along = |p: Point3| (p.x - a.x) * ux + (p.y - a.y) * uy;
                        let across = |p: Point3| (p.y - a.y) * ux - (p.x - a.x) * uy;
                        clip(&mut polygon, &mut scratch, |p| -reach_mm - along(p));
                        clip(&mut polygon, &mut scratch, |p| {
                            along(p) - length_mm - reach_mm
                        });
                        clip(&mut polygon, &mut scratch, |p| -reach_mm - across(p));
                        clip(&mut polygon, &mut scratch, |p| across(p) - reach_mm);
                        for p in &polygon {
                            if p.z.is_finite() && highest.is_none_or(|h| p.z > h) {
                                highest = Some(p.z);
                            }
                            if lowest_too && p.z.is_finite() && lowest.is_none_or(|l| p.z < l) {
                                lowest = Some(p.z);
                            }
                        }
                    }
                }
            }
            if let Some(highest_mm) = highest {
                return Some((lowest.unwrap_or(highest_mm), highest_mm));
            }
            reach_mm *= 4.0;
        }
        None
    }
}

/// Keeps of the flat polygon `polygon` the part where `over` is 0 or
/// less (Sutherland and Hodgman's clipping, against one plane that
/// stands upright on the plan), with `scratch` as room to work in.
fn clip(polygon: &mut Vec<Point3>, scratch: &mut Vec<Point3>, over: impl Fn(Point3) -> f64) {
    scratch.clear();
    let Some(&last) = polygon.last() else {
        return;
    };
    let mut before = last;
    let mut before_over = over(before);
    for &p in polygon.iter() {
        let p_over = over(p);
        if (before_over <= 0.0) != (p_over <= 0.0) {
            // On opposite sides, so the two differ there.
            let t = before_over / (before_over - p_over);
            scratch.push(Point3::new(
                before.x + (p.x - before.x) * t,
                before.y + (p.y - before.y) * t,
                before.z + (p.z - before.z) * t,
            ));
        }
        if p_over <= 0.0 {
            scratch.push(p);
        }
        (before, before_over) = (p, p_over);
    }
    std::mem::swap(polygon, scratch);
}

#[cfg(test)]
mod tests;
