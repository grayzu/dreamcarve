// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Regions: an outer contour with zero or more holes, and [`nest`], which
//! groups loose contours into regions by even-odd containment
//! (`docs/specs/phase-1/design.md`, "Data model → dc-geometry").

use crate::GeometryError;
use crate::GeometryWarning;
use crate::at;
use crate::contour::Contour;
use crate::distance::distance_to_segment;
use crate::offset::to_cavalier;
use crate::point::{EPS_MM, Point, Rect, Vec2};
use crate::polyline::Segment;
use cavalier_contours::polyline::{BooleanOp, PlineSource};
use std::f64::consts::{PI, TAU};

/// An area to machine: one counter-clockwise outer contour and zero or more
/// clockwise holes inside it (ADR-0001). Coordinates are millimetres, Y-up.
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    outer: Contour,
    /// The input position of `outer`.
    outer_index: usize,
    holes: Vec<Contour>,
    /// The input position of each hole, in step with `holes`.
    hole_indices: Vec<usize>,
    depth: usize,
    /// The bounds of the outer and of each hole in turn, arcs included,
    /// for [`Region::contains_point`]: made with the contours, by
    /// [`Region::bounded`].
    bounds: Vec<Option<Rect>>,
}

impl Region {
    /// The region with [`Region::bounds`] made for its contours.
    fn bounded(mut self) -> Self {
        self.bounds = std::iter::once(&self.outer)
            .chain(&self.holes)
            .map(|c| c.polyline().bounds())
            .collect();
        self
    }

    /// The bounds of [`Region::outer`], which hold the whole region, arcs
    /// included, mm; made once with the region. `None` for an outer with
    /// no vertex.
    #[must_use]
    pub fn bounds(&self) -> Option<Rect> {
        match self.bounds.first() {
            Some(bounds) => *bounds,
            None => self.outer.polyline().bounds(),
        }
    }

    /// The outer boundary; always counter-clockwise.
    #[must_use]
    pub fn outer(&self) -> &Contour {
        &self.outer
    }

    /// The position in [`nest`]'s input of the contour that became
    /// [`Region::outer`], so a caller can find what it came from without
    /// comparing contours (#71).
    #[must_use]
    pub fn outer_index(&self) -> usize {
        self.outer_index
    }

    /// The holes, in the input order given to [`nest`]; each is clockwise
    /// and lies inside [`Region::outer`].
    #[must_use]
    pub fn holes(&self) -> &[Contour] {
        &self.holes
    }

    /// The position in [`nest`]'s input of each of [`Region::holes`], in
    /// the same order.
    #[must_use]
    pub fn hole_indices(&self) -> &[usize] {
        &self.hole_indices
    }

    /// The region with the holes at `drop` (positions in
    /// [`Region::holes`]) filled, the rest and the input positions kept.
    pub(crate) fn without_holes(&self, drop: &[usize]) -> Self {
        let keep = |k: &usize| !drop.contains(k);
        Self {
            outer: self.outer.clone(),
            outer_index: self.outer_index,
            holes: self
                .holes
                .iter()
                .enumerate()
                .filter(|(k, _)| keep(k))
                .map(|(_, hole)| hole.clone())
                .collect(),
            hole_indices: self
                .hole_indices
                .iter()
                .enumerate()
                .filter(|(k, _)| keep(k))
                .map(|(_, &source)| source)
                .collect(),
            depth: self.depth,
            bounds: Vec::new(),
        }
        .bounded()
    }

    /// The region with its contours replaced by `contours` (the outer,
    /// then one for each hole, in [`Region::holes`] order), the input
    /// positions and depth kept. `None` when the count differs. The caller
    /// keeps the outer counter-clockwise and the holes clockwise.
    pub(crate) fn with_contours(&self, contours: Vec<Contour>) -> Option<Self> {
        let mut contours = contours.into_iter();
        let outer = contours.next()?;
        let holes: Vec<Contour> = contours.collect();
        (holes.len() == self.holes.len()).then(|| {
            Self {
                outer,
                outer_index: self.outer_index,
                holes,
                hole_indices: self.hole_indices.clone(),
                depth: self.depth,
                bounds: Vec::new(),
            }
            .bounded()
        })
    }

    /// How many input contours enclose [`Region::outer`]: 0 for a part
    /// inside nothing, 2 for an island in a hole of a depth-0 part, and so
    /// on (always even). A region that encloses another has a smaller depth.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// Material area, mm²: the outer's area less the holes'.
    #[must_use]
    pub fn area_mm2(&self) -> f64 {
        // Holes are clockwise, so their signed areas are negative.
        self.outer.signed_area_mm2() + self.holes.iter().map(Contour::signed_area_mm2).sum::<f64>()
    }

    /// True when `p` lies in the material: inside the outer and in no hole.
    /// A point within [`EPS_MM`] of the outer or a hole boundary counts as
    /// inside, so a tool centred on a wall is still "in" the region.
    #[must_use]
    pub fn contains_point(&self, p: Point) -> bool {
        // A contour out of reach of `p` neither has it on its boundary
        // nor winds about it, so it is not measured (slice 21: the
        // measuring is an arc tangent a segment, and a level of a rough
        // has many holes, of which a point is near a few).
        let reach = |k: usize| within_reach(self.bounds.get(k).copied().flatten(), p);
        let outer_near = reach(0);
        if outer_near && on_boundary(&self.outer, p) {
            return true;
        }
        let mut in_a_hole = false;
        for (k, hole) in self.holes.iter().enumerate() {
            if !reach(k + 1) {
                continue;
            }
            if on_boundary(hole, p) {
                return true;
            }
            in_a_hole = in_a_hole || winding_number(hole, p) != 0;
        }
        !in_a_hole && outer_near && winding_number(&self.outer, p) != 0
    }
}

impl Contour {
    /// True when `p` lies inside the contour, whichever way it winds, or
    /// within [`EPS_MM`] of it: what [`Region::contains_point`] says of
    /// the region [`nest`] makes of this contour alone.
    #[must_use]
    pub fn contains_point(&self, p: Point) -> bool {
        if !within_reach(self.polyline().bounds(), p) {
            return false;
        }
        // As `nest` winds an outer.
        let outer = with_ccw(self.clone(), true);
        on_boundary(&outer, p) || winding_number(&outer, p) != 0
    }
}

/// Total material area of `regions`, mm²: each outer's area less its
/// holes'. Regions are assumed not to overlap.
#[must_use]
pub fn area_mm2(regions: &[Region]) -> f64 {
    regions.iter().map(Region::area_mm2).sum()
}

/// Groups closed contours (millimetres, Y-up) into regions by even-odd
/// containment. A contour inside no other contour (depth 0) is an outer;
/// one inside exactly one (depth 1) is a hole of its innermost container;
/// depth 2 is an island and starts a new region, and so on. Outers come
/// back counter-clockwise and holes clockwise, whatever the input winding.
///
/// Regions are ordered by the input position of their outer contour, and
/// holes by their own input position, so the result depends only on the
/// input.
///
/// Every pair of contours is first compared by the area they share,
/// computed on the true curves. Contours that cross (share area, but
/// neither contains the other) fail with [`GeometryError::ContoursCross`];
/// touching is not crossing. A contour identical to an earlier one,
/// whatever its winding, is dropped with
/// [`GeometryWarning::DuplicateContourDropped`]. The rules, with figures,
/// are in the user guide chapter "Shapes, holes, and islands".
///
/// [`GeometryError::Internal`] when a pair to compare names a contour
/// that was not given: the pair was once passed over, and a crossing or a
/// duplicate in it not found.
pub fn nest(contours: Vec<Contour>) -> Result<(Vec<Region>, Vec<GeometryWarning>), GeometryError> {
    let mut keep = vec![true; contours.len()];
    let mut warnings = Vec::new();
    // Contours whose boxes are apart are `Overlap::Apart`, so only pairs
    // with touching boxes need the boolean. They come in the order a
    // comparison of every pair would visit them, so the same contour is
    // dropped and the same crossing reported.
    let boxes: Vec<Option<Rect>> = contours.iter().map(|c| c.polyline().bounds()).collect();
    for (i, j) in touching_pairs(&boxes, 0.0) {
        // The pairs are of the boxes, one a contour.
        let lacks = "a pair of contours to compare names one that was not given";
        let (first, second) = (at(&contours, i, lacks)?, at(&contours, j, lacks)?);
        // A contour dropped as a duplicate is compared with nothing more.
        let both_kept = *at(&keep, i, lacks)? && *at(&keep, j, lacks)?;
        if !both_kept {
            continue;
        }
        match overlap(first, second) {
            Overlap::Same => {
                *keep
                    .get_mut(j)
                    .ok_or(GeometryError::Internal { what: lacks })? = false;
                warnings.push(GeometryWarning::DuplicateContourDropped {
                    index: j,
                    duplicate_of: i,
                });
            }
            Overlap::Cross => {
                return Err(GeometryError::ContoursCross {
                    first: i,
                    second: j,
                });
            }
            Overlap::Apart | Overlap::Nested => {}
        }
    }
    let (kept, sources) = contours
        .into_iter()
        .zip(keep)
        .enumerate()
        .filter_map(|(index, (contour, kept))| kept.then_some((contour, index)))
        .unzip();
    Ok((nest_from(kept, sources), warnings))
}

/// Every pair `(i, j)`, `i < j`, of `boxes` whose rectangles overlap or
/// touch once each is grown by `margin_mm` on every side, in ascending
/// order of `i` then `j`. A `None` box pairs with nothing. Sweeps the
/// boxes sorted by left edge, so separate shapes cost about `n log n`
/// rather than a comparison per pair (#71). Boxes with a coordinate that is
/// not finite cannot be sorted, so then every pair of `Some` boxes is
/// returned.
pub(crate) fn touching_pairs(boxes: &[Option<Rect>], margin_mm: f64) -> Vec<(usize, usize)> {
    let mut sorted: Vec<(usize, Rect)> = boxes
        .iter()
        .enumerate()
        .filter_map(|(i, b)| b.map(|b| (i, b)))
        .collect();
    let finite = sorted.iter().all(|(_, b)| {
        [b.min.x, b.min.y, b.max.x, b.max.y]
            .iter()
            .all(|v| v.is_finite())
    });
    let mut pairs = Vec::new();
    if !finite {
        for (k, &(i, _)) in sorted.iter().enumerate() {
            pairs.extend(sorted.iter().skip(k + 1).map(|&(j, _)| (i, j)));
        }
        return pairs;
    }
    sorted.sort_by(|(i, a), (j, b)| a.min.x.total_cmp(&b.min.x).then(i.cmp(j)));
    for (k, &(i, a)) in sorted.iter().enumerate() {
        for &(j, b) in sorted.iter().skip(k + 1) {
            // Sorted by left edge: no later box reaches back to `a`.
            if b.min.x - margin_mm > a.max.x + margin_mm {
                break;
            }
            if b.min.y - margin_mm <= a.max.y + margin_mm
                && a.min.y - margin_mm <= b.max.y + margin_mm
            {
                pairs.push((i.min(j), i.max(j)));
            }
        }
    }
    pairs.sort_unstable();
    pairs
}

/// How two closed contours relate, judged by the area they share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Overlap {
    /// No shared area: separate, or touching from outside.
    Apart,
    /// One lies wholly inside the other (edges may touch).
    Nested,
    /// The same shape, whatever the winding.
    Same,
    /// They share some area but neither contains the other.
    Cross,
}

/// Compares the area `a` and `b` share with each one's own area. Exact for
/// arcs, since the intersection is computed on the curves themselves. The
/// tolerance is a strip [`EPS_MM`] wide along both boundaries, so shapes
/// that only touch count as apart or nested, not crossing.
fn overlap(a: &Contour, b: &Contour) -> Overlap {
    let (Some(box_a), Some(box_b)) = (a.polyline().bounds(), b.polyline().bounds()) else {
        return Overlap::Apart;
    };
    if box_a.max.x < box_b.min.x
        || box_b.max.x < box_a.min.x
        || box_a.max.y < box_b.min.y
        || box_b.max.y < box_a.min.y
    {
        return Overlap::Apart;
    }
    let tolerance_mm2 = EPS_MM * (a.polyline().length_mm() + b.polyline().length_mm());
    let shared_mm2 = shared_area_mm2(a, b);
    if shared_mm2 <= tolerance_mm2 {
        return Overlap::Apart;
    }
    let all_of = |c: &Contour| (c.signed_area_mm2().abs() - shared_mm2).abs() <= tolerance_mm2;
    match (all_of(a), all_of(b)) {
        (true, true) => Overlap::Same,
        (true, false) | (false, true) => Overlap::Nested,
        (false, false) => Overlap::Cross,
    }
}

/// Whether [`nest`] would refuse `a` beside `b` as crossing.
pub(crate) fn contours_cross(a: &Contour, b: &Contour) -> bool {
    overlap(a, b) == Overlap::Cross
}

/// Area of the intersection of `a` and `b`, mm².
fn shared_area_mm2(a: &Contour, b: &Contour) -> f64 {
    let ccw = |c: &Contour| to_cavalier(with_ccw(c.clone(), true).polyline());
    let result = ccw(a).boolean(&ccw(b), BooleanOp::And);
    let filled: f64 = result.pos_plines.iter().map(|p| p.pline.area().abs()).sum();
    let cut_out: f64 = result.neg_plines.iter().map(|p| p.pline.area().abs()).sum();
    (filled - cut_out).max(0.0)
}

/// Nesting proper, for contours already known not to cross or repeat.
/// The regions' indices are positions in `contours`.
pub(crate) fn nest_unchecked(contours: Vec<Contour>) -> Vec<Region> {
    let sources = (0..contours.len()).collect();
    nest_from(contours, sources)
}

/// [`nest_unchecked`] where `sources[k]` is the input position the
/// regions report for `contours[k]`.
fn nest_from(contours: Vec<Contour>, sources: Vec<usize>) -> Vec<Region> {
    let areas_mm2: Vec<f64> = contours.iter().map(|c| c.signed_area_mm2().abs()).collect();
    let sized: Vec<(&Contour, f64)> = contours.iter().zip(areas_mm2.iter().copied()).collect();

    // For every contour, the indices of the contours that enclose it. A
    // contour encloses another only if a point of the other lies inside
    // it, more than `EPS_MM` from its boundary, so only pairs whose boxes
    // grown by `EPS_MM` touch are tested (#71).
    let boxes: Vec<Option<Rect>> = contours.iter().map(|c| c.polyline().bounds()).collect();
    let mut containers: Vec<Vec<usize>> = vec![Vec::new(); contours.len()];
    for (i, j) in touching_pairs(&boxes, EPS_MM) {
        let (Some(&a), Some(&b)) = (sized.get(i), sized.get(j)) else {
            continue;
        };
        if encloses(a, b)
            && let Some(enclosing) = containers.get_mut(j)
        {
            enclosing.push(i);
        }
        if encloses(b, a)
            && let Some(enclosing) = containers.get_mut(i)
        {
            enclosing.push(j);
        }
    }
    let depths: Vec<usize> = containers.iter().map(Vec::len).collect();
    let is_outer = |j: usize| depths.get(j).is_some_and(|d| d % 2 == 0);

    let roles: Vec<Role> = containers
        .iter()
        .zip(&depths)
        .map(|(enclosing, depth)| {
            if depth % 2 == 0 {
                return Role::Outer;
            }
            // A hole belongs to the innermost enclosing outer: the one with
            // the least area, lowest input index on a tie.
            enclosing
                .iter()
                .copied()
                .filter(|&j| is_outer(j))
                .min_by(|&a, &b| {
                    let area = |k: usize| areas_mm2.get(k).copied().unwrap_or(f64::INFINITY);
                    area(a).total_cmp(&area(b)).then(a.cmp(&b))
                })
                .map_or(Role::Outer, Role::HoleOf)
        })
        .collect();

    let mut regions: Vec<(usize, Region)> = Vec::new();
    let mut holes: Vec<(usize, Contour, usize)> = Vec::new();
    for (((index, contour), role), source) in
        contours.into_iter().enumerate().zip(roles).zip(sources)
    {
        match role {
            Role::Outer => regions.push((
                index,
                Region {
                    outer: with_ccw(contour, true),
                    outer_index: source,
                    holes: Vec::new(),
                    hole_indices: Vec::new(),
                    depth: depths.get(index).copied().unwrap_or(0),
                    bounds: Vec::new(),
                },
            )),
            Role::HoleOf(parent) => holes.push((parent, with_ccw(contour, false), source)),
        }
    }
    // `regions` is in input order, so sorted by index.
    for (parent, hole, source) in holes {
        if let Ok(k) = regions.binary_search_by_key(&parent, |(index, _)| *index)
            && let Some((_, region)) = regions.get_mut(k)
        {
            region.holes.push(hole);
            region.hole_indices.push(source);
        }
    }
    regions
        .into_iter()
        .map(|(_, region)| region.bounded())
        .collect()
}

/// What [`nest`] makes of one input contour.
#[derive(Debug, Clone, Copy)]
enum Role {
    /// Starts a region.
    Outer,
    /// A hole of the region whose outer has this input index.
    HoleOf(usize),
}

/// `contour` wound counter-clockwise when `ccw`, else clockwise.
fn with_ccw(contour: Contour, ccw: bool) -> Contour {
    if contour.is_ccw() == ccw {
        contour
    } else {
        contour.reversed()
    }
}

/// True when `outer` (contour, |area| mm²) encloses `inner`. Assumes the two
/// do not cross: `inner` must be smaller, and its first segment midpoint
/// that is off `outer`'s boundary must lie inside `outer`.
fn encloses(outer: (&Contour, f64), inner: (&Contour, f64)) -> bool {
    let ((outer, outer_mm2), (inner, inner_mm2)) = (outer, inner);
    inner_mm2 < outer_mm2 && lies_inside(inner, outer)
}

/// True when `inner` lies inside `outer`, the two not crossing: its first
/// segment midpoint that is off `outer`'s boundary is inside `outer`.
pub(crate) fn lies_inside(inner: &Contour, outer: &Contour) -> bool {
    inner
        .polyline()
        .segments()
        .filter_map(|seg| seg.point_at(seg.length_mm() / 2.0).map(|(p, _)| p))
        .find(|&p| !on_boundary(outer, p))
        .is_some_and(|p| winding_number(outer, p) != 0)
}

/// True when `p` is within [`EPS_MM`] of any segment of `contour`.
/// Whether `p` is within [`REACH_MM`] of `bounds`, a contour's, arcs
/// included; `None`, a contour with no vertex, is always in reach. A
/// point farther off is farther than [`EPS_MM`] from every segment, so
/// not on the boundary, and the contour does not wind about it: its
/// winding number is 0, and the angles it would be summed from add up
/// to within rounding of 0, far from the half turn that would round to
/// another number.
fn within_reach(bounds: Option<Rect>, p: Point) -> bool {
    bounds.is_none_or(|b| {
        p.x >= b.min.x - REACH_MM
            && p.x <= b.max.x + REACH_MM
            && p.y >= b.min.y - REACH_MM
            && p.y <= b.max.y + REACH_MM
    })
}

/// How far outside a contour's bounds a point is still measured against
/// it, mm: twice [`EPS_MM`], the distance that counts as on the
/// boundary, so the rounding of the bounds cannot leave out a point
/// [`on_boundary`] would find.
const REACH_MM: f64 = 2.0 * EPS_MM;

fn on_boundary(contour: &Contour, p: Point) -> bool {
    contour
        .polyline()
        .segments()
        .any(|seg| distance_to_segment(seg, p) <= EPS_MM)
}

/// The winding number of `contour` about `p`: +1 inside a counter-clockwise
/// contour, −1 inside a clockwise one, 0 outside. Arc segments count by
/// their true curve, not their chord. Undefined for `p` on the boundary.
#[allow(
    clippy::cast_possible_truncation,
    reason = "a whole number of turns, bounded by the segment count"
)]
fn winding_number(contour: &Contour, p: Point) -> i32 {
    let total_rad: f64 = contour
        .polyline()
        .segments()
        .map(|seg| subtended_angle_rad(seg, p))
        .sum();
    (total_rad / TAU).round() as i32
}

/// Signed angle, radians, that `seg` sweeps as seen from `p` (positive is
/// counter-clockwise). For an arc this is the chord's angle plus a full
/// turn when `p` lies in the circular segment between chord and arc, since
/// arc-then-chord-back is a loop around exactly that area.
fn subtended_angle_rad(seg: Segment, p: Point) -> f64 {
    let a = seg.start - p;
    let b = seg.end - p;
    let chord_rad = a.cross(b).atan2(a.dot(b));
    let Some(arc) = seg.arc() else {
        return chord_rad;
    };
    let chord = seg.end - seg.start;
    let chord_len = chord.length();
    let side = chord.cross(p - seg.start) / chord_len;
    if side.abs() <= EPS_MM {
        // On the chord's line. Between the ends, the arc passes round `p`
        // by half a turn in its own direction; beyond them `p` is outside
        // the disc and the chord angle (0) stands.
        let along = (p - seg.start).dot(chord);
        return if along > 0.0 && along < chord_len * chord_len {
            PI.copysign(arc.sweep_rad)
        } else {
            chord_rad
        };
    }
    let mid_rad = arc.start_angle_rad + arc.sweep_rad / 2.0;
    let mid = arc.centre + Vec2::new(mid_rad.cos(), mid_rad.sin()) * arc.radius_mm;
    let mid_side = chord.cross(mid - seg.start);
    let in_bow = p.distance_to(arc.centre) < arc.radius_mm && side * mid_side > 0.0;
    if in_bow {
        chord_rad + TAU.copysign(arc.sweep_rad)
    } else {
        chord_rad
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assert_approx_eq;
    use crate::polyline::Polyline;

    fn circle(x: f64, y: f64, r: f64) -> Contour {
        Contour::new(Polyline::circle(Point::new(x, y), r)).unwrap()
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Contour {
        Contour::new(Polyline::rect(Point::new(x, y), w, h)).unwrap()
    }

    /// `nest` on input expected to succeed without warnings.
    fn nest_ok(contours: Vec<Contour>) -> Vec<Region> {
        let (regions, warnings) = nest(contours).unwrap();
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        regions
    }

    fn area(c: &Contour) -> f64 {
        c.signed_area_mm2()
    }

    #[test]
    fn circle_in_circle_becomes_hole() {
        let regions = nest_ok(vec![circle(0.0, 0.0, 10.0), circle(0.0, 0.0, 5.0)]);
        assert_eq!(regions.len(), 1);
        let region = &regions[0];
        assert!(region.outer().is_ccw());
        assert_approx_eq!(area(region.outer()), PI * 100.0, 1e-9);
        assert_eq!(region.holes().len(), 1);
        assert!(!region.holes()[0].is_ccw(), "hole must be clockwise");
        assert_approx_eq!(area(&region.holes()[0]), -PI * 25.0, 1e-9);
    }

    #[test]
    fn disjoint_shapes_are_separate_regions() {
        let regions = nest_ok(vec![rect(0.0, 0.0, 10.0, 10.0), rect(20.0, 0.0, 10.0, 5.0)]);
        assert_eq!(regions.len(), 2);
        assert!(regions.iter().all(|r| r.holes().is_empty()));
        assert!(regions.iter().all(|r| r.outer().is_ccw()));
        assert_approx_eq!(area(regions[0].outer()), 100.0, EPS_MM);
        assert_approx_eq!(area(regions[1].outer()), 50.0, EPS_MM);
    }

    #[test]
    fn island_in_hole_becomes_its_own_region() {
        let regions = nest_ok(vec![
            circle(0.0, 0.0, 10.0),
            circle(0.0, 0.0, 7.0),
            circle(0.0, 0.0, 3.0),
        ]);
        assert_eq!(regions.len(), 2);
        assert_approx_eq!(area(regions[0].outer()), PI * 100.0, 1e-9);
        assert_eq!(regions[0].holes().len(), 1);
        assert_approx_eq!(area(&regions[0].holes()[0]), -PI * 49.0, 1e-9);
        assert_approx_eq!(area(regions[1].outer()), PI * 9.0, 1e-9);
        assert!(regions[1].outer().is_ccw());
        assert!(regions[1].holes().is_empty());
        assert_eq!(regions[0].depth(), 0);
        assert_eq!(regions[1].depth(), 2, "an island is at depth 2");
    }

    #[test]
    fn region_depth_counts_every_enclosing_contour() {
        // Drawn innermost first, beside an unrelated part.
        let regions = nest_ok(vec![
            rect(15.0, 15.0, 10.0, 10.0),
            rect(100.0, 0.0, 10.0, 10.0),
            rect(10.0, 10.0, 20.0, 20.0),
            rect(5.0, 5.0, 30.0, 30.0),
            rect(0.0, 0.0, 40.0, 40.0),
        ]);
        let depths: Vec<usize> = regions.iter().map(Region::depth).collect();
        assert_eq!(depths, [0, 2, 0], "apart, island, outer, in input order");
    }

    #[test]
    fn four_levels_alternate_outer_and_hole() {
        let regions = nest_ok(vec![
            rect(0.0, 0.0, 40.0, 40.0),
            rect(5.0, 5.0, 30.0, 30.0),
            rect(10.0, 10.0, 20.0, 20.0),
            rect(15.0, 15.0, 10.0, 10.0),
        ]);
        assert_eq!(regions.len(), 2);
        assert_approx_eq!(area(regions[0].outer()), 1600.0, EPS_MM);
        assert_approx_eq!(area(&regions[0].holes()[0]), -900.0, EPS_MM);
        assert_approx_eq!(area(regions[1].outer()), 400.0, EPS_MM);
        assert_approx_eq!(area(&regions[1].holes()[0]), -100.0, EPS_MM);
    }

    #[test]
    fn circle_inside_arc_bulge_is_hole() {
        // The outer circle is two half-circle arcs whose chords coincide on
        // the X axis; a chord-only test would see no area at all. The inner
        // circle sits wholly in the upper bulge.
        let regions = nest_ok(vec![circle(0.0, 0.0, 10.0), circle(0.0, 6.0, 2.0)]);
        assert_eq!(regions.len(), 1);
        assert_eq!(regions[0].holes().len(), 1);
    }

    #[test]
    fn circle_outside_arc_bulge_is_separate() {
        // Inside the outer circle's bounding box but outside the curve.
        let regions = nest_ok(vec![circle(0.0, 0.0, 10.0), circle(9.0, 9.0, 1.0)]);
        assert_eq!(regions.len(), 2);
        assert!(regions.iter().all(|r| r.holes().is_empty()));
    }

    #[test]
    fn several_holes_in_one_outer_keep_input_order() {
        let regions = nest_ok(vec![
            rect(0.0, 0.0, 100.0, 50.0),
            circle(20.0, 25.0, 5.0),
            circle(50.0, 25.0, 3.0),
            circle(80.0, 25.0, 4.0),
        ]);
        assert_eq!(regions.len(), 1);
        let holes = regions[0].holes();
        assert_eq!(holes.len(), 3);
        assert!(holes.iter().all(|h| !h.is_ccw()));
        assert_approx_eq!(area(&holes[0]), -PI * 25.0, 1e-9);
        assert_approx_eq!(area(&holes[1]), -PI * 9.0, 1e-9);
        assert_approx_eq!(area(&holes[2]), -PI * 16.0, 1e-9);
    }

    #[test]
    fn containment_does_not_depend_on_input_order() {
        let a = circle(0.0, 0.0, 10.0);
        let b = circle(0.0, 0.0, 7.0);
        let c = circle(0.0, 0.0, 3.0);
        let d = rect(30.0, 0.0, 5.0, 5.0);
        let orders = [
            vec![a.clone(), b.clone(), c.clone(), d.clone()],
            vec![c.clone(), b.clone(), a.clone(), d.clone()],
            vec![d.clone(), c.clone(), a.clone(), b.clone()],
            vec![b.clone(), d.clone(), c.clone(), a.clone()],
        ];
        for input in orders {
            // Areas rounded to whole mm², as strings so they compare exactly.
            let mut summary: Vec<String> = nest_ok(input)
                .iter()
                .map(|r| {
                    let holes: Vec<String> = r
                        .holes()
                        .iter()
                        .map(|h| format!("{:.0}", area(h)))
                        .collect();
                    format!("{:.0}[{}]", area(r.outer()), holes.join(","))
                })
                .collect();
            summary.sort();
            assert_eq!(summary, vec!["25[]", "28[]", "314[-154]"]);
        }
    }

    #[test]
    fn regions_follow_input_order_of_outers() {
        // The hole comes first in the input; region order follows the outers.
        let regions = nest_ok(vec![
            circle(50.0, 0.0, 2.0),
            rect(100.0, 0.0, 5.0, 5.0),
            circle(50.0, 0.0, 8.0),
        ]);
        assert_eq!(regions.len(), 2);
        assert_approx_eq!(area(regions[0].outer()), 25.0, EPS_MM);
        assert!(regions[0].holes().is_empty());
        assert_approx_eq!(area(regions[1].outer()), PI * 64.0, 1e-9);
        assert_eq!(regions[1].holes().len(), 1);
    }

    #[test]
    fn lone_contour_is_one_region_without_holes() {
        let regions = nest_ok(vec![circle(3.0, 4.0, 2.0)]);
        assert_eq!(regions.len(), 1);
        assert!(regions[0].outer().is_ccw());
        assert!(regions[0].holes().is_empty());
    }

    #[test]
    fn hole_touching_outer_edge_is_still_a_hole() {
        // The inner rect shares part of the outer's left edge.
        let regions = nest_ok(vec![rect(0.0, 0.0, 10.0, 10.0), rect(0.0, 2.0, 5.0, 2.0)]);
        assert_eq!(regions.len(), 1);
        assert_eq!(regions[0].holes().len(), 1);
    }

    #[test]
    fn no_contours_give_no_regions() {
        assert!(nest_ok(Vec::new()).is_empty());
    }

    #[test]
    fn clockwise_input_is_normalised() {
        let regions = nest_ok(vec![
            rect(0.0, 0.0, 10.0, 10.0).reversed(),
            rect(2.0, 2.0, 2.0, 2.0),
        ]);
        assert_eq!(regions.len(), 1);
        assert!(regions[0].outer().is_ccw());
        assert!(!regions[0].holes()[0].is_ccw());
    }

    #[test]
    fn winding_counts_arc_bulge_not_chord() {
        let c = circle(0.0, 0.0, 5.0);
        assert_eq!(winding_number(&c, Point::new(0.0, 4.0)), 1);
        assert_eq!(winding_number(&c, Point::new(0.0, -4.0)), 1);
        assert_eq!(winding_number(&c, Point::new(0.0, 0.5)), 1);
        // On both half-circle chords at once (the diameter).
        assert_eq!(winding_number(&c, Point::new(0.0, 0.0)), 1);
        assert_eq!(winding_number(&c, Point::new(-2.0, 0.0)), 1);
        assert_eq!(winding_number(&c, Point::new(7.0, 0.0)), 0);
        assert_eq!(winding_number(&c, Point::new(4.0, 4.0)), 0);
        assert_eq!(winding_number(&c, Point::new(-20.0, 0.0)), 0);
        assert_eq!(winding_number(&c.reversed(), Point::new(0.0, 4.0)), -1);
    }

    #[test]
    fn winding_of_rect_is_one_inside_zero_outside() {
        let r = rect(0.0, 0.0, 10.0, 10.0);
        assert_eq!(winding_number(&r, Point::new(5.0, 5.0)), 1);
        assert_eq!(winding_number(&r, Point::new(15.0, 5.0)), 0);
        assert_eq!(winding_number(&r, Point::new(5.0, -1.0)), 0);
    }

    #[test]
    fn several_parts_each_get_their_own_hole() {
        // Holes listed before and after their parts, interleaved.
        let regions = nest_ok(vec![
            rect(0.0, 0.0, 30.0, 30.0),
            circle(55.0, 15.0, 8.0),
            rect(40.0, 0.0, 30.0, 30.0),
            circle(15.0, 15.0, 8.0),
        ]);
        assert_eq!(regions.len(), 2);
        for (region, centre_x) in regions.iter().zip([15.0, 55.0]) {
            assert_eq!(region.holes().len(), 1);
            let b = region.holes()[0].polyline().bounds().unwrap();
            assert_approx_eq!((b.min.x + b.max.x) / 2.0, centre_x, 1e-9);
            let o = region.outer().polyline().bounds().unwrap();
            assert!(
                o.min.x < b.min.x && b.max.x < o.max.x,
                "hole lies in its own part"
            );
        }
    }

    #[test]
    fn crossing_circles_are_an_error() {
        let result = nest(vec![circle(0.0, 0.0, 10.0), circle(8.0, 0.0, 5.0)]);
        assert_eq!(
            result,
            Err(GeometryError::ContoursCross {
                first: 0,
                second: 1
            })
        );
    }

    #[test]
    fn crossing_rects_are_an_error_whatever_the_order() {
        // The small rect's first edge midpoint lies inside the large one,
        // which fooled the sample-point containment test.
        let big = rect(0.0, 0.0, 30.0, 20.0);
        let small = rect(10.0, 5.0, 30.0, 10.0);
        let separate = rect(100.0, 0.0, 5.0, 5.0);
        assert_eq!(
            nest(vec![separate.clone(), big.clone(), small.clone()]),
            Err(GeometryError::ContoursCross {
                first: 1,
                second: 2
            })
        );
        assert_eq!(
            nest(vec![small, separate, big]),
            Err(GeometryError::ContoursCross {
                first: 0,
                second: 2
            })
        );
    }

    #[test]
    fn shapes_touching_from_outside_do_not_cross() {
        let regions = nest_ok(vec![
            rect(0.0, 0.0, 10.0, 10.0),
            rect(10.0, 0.0, 10.0, 10.0),
        ]);
        assert_eq!(regions.len(), 2);
    }

    #[test]
    fn identical_shapes_keep_the_first_and_warn() {
        let (regions, warnings) = nest(vec![
            rect(0.0, 0.0, 20.0, 10.0),
            circle(50.0, 0.0, 3.0),
            rect(0.0, 0.0, 20.0, 10.0),
        ])
        .unwrap();
        assert_eq!(regions.len(), 2);
        assert_eq!(
            warnings,
            vec![GeometryWarning::DuplicateContourDropped {
                index: 2,
                duplicate_of: 0
            }]
        );
    }

    #[test]
    fn duplicate_drawn_the_other_way_is_still_a_duplicate() {
        let (regions, warnings) = nest(vec![
            circle(0.0, 0.0, 5.0),
            circle(0.0, 0.0, 5.0).reversed(),
        ])
        .unwrap();
        assert_eq!(regions.len(), 1);
        assert_eq!(warnings.len(), 1);
    }

    /// #71: a region names the input positions of its contours, counting
    /// a dropped duplicate, so a caller can map it back to its shapes.
    #[test]
    fn regions_carry_input_indices() {
        let (regions, warnings) = nest(vec![
            circle(50.0, 0.0, 3.0),
            circle(0.0, 0.0, 4.0),
            circle(0.0, 0.0, 4.0),
            circle(0.0, 0.0, 10.0),
            circle(0.0, 0.0, 2.0),
            circle(0.0, 6.0, 1.0),
        ])
        .unwrap();
        assert_eq!(warnings.len(), 1);
        let indices: Vec<(usize, &[usize])> = regions
            .iter()
            .map(|r| (r.outer_index(), r.hole_indices()))
            .collect();
        assert_eq!(indices, [(0, &[][..]), (3, &[1, 5][..]), (4, &[][..])]);
    }

    #[test]
    fn duplicate_hole_is_dropped_and_part_keeps_one_hole() {
        let (regions, warnings) = nest(vec![
            circle(0.0, 0.0, 10.0),
            circle(0.0, 0.0, 4.0),
            circle(0.0, 0.0, 4.0),
        ])
        .unwrap();
        assert_eq!(regions.len(), 1);
        assert_eq!(regions[0].holes().len(), 1);
        assert_eq!(
            warnings,
            vec![GeometryWarning::DuplicateContourDropped {
                index: 2,
                duplicate_of: 1
            }]
        );
    }

    /// #71: nesting 2000 contours, a page of text's worth (1000 letters
    /// with one counter each), takes under 500 ms. Comparing every pair
    /// took 2.1 s for 2000 circles. Timing means nothing in a debug build,
    /// so this runs with `cargo test --release` only.
    #[test]
    #[cfg_attr(debug_assertions, ignore = "timing holds in release builds only (#71)")]
    fn nest_2000_shapes_under_500ms() {
        // Flattened, as imported text is: dozens of vertices per contour.
        let flat = |c: Contour| Contour::new(c.polyline().with_arcs_flattened(0.01)).unwrap();
        let mut contours = Vec::with_capacity(2000);
        for k in 0..1000_u32 {
            let (x, y) = (f64::from(k % 40) * 10.0, f64::from(k / 40) * 12.0);
            contours.push(flat(circle(x, y, 4.0)));
            contours.push(flat(circle(x, y, 2.0)));
        }
        let start = std::time::Instant::now();
        let regions = nest_ok(contours);
        let elapsed = start.elapsed();
        assert_eq!(regions.len(), 1000);
        assert!(regions.iter().all(|r| r.holes().len() == 1));
        assert!(
            elapsed < std::time::Duration::from_millis(500),
            "nest took {elapsed:?}"
        );
    }

    /// #694: the area a shape with an arc of 200°, 270° or 350° shares
    /// with another, found by a cavalier_contours boolean, is the area the
    /// same shape with that arc as two halves shares with it. That holds
    /// for the shape itself, a bar across the arc, and the other drawing.
    #[test]
    fn arc_past_a_half_turn_shares_area_like_its_split_halves() {
        for case in crate::big_arcs::cases() {
            let whole = Contour::new(case.whole.clone()).unwrap();
            let split = Contour::new(case.split.clone()).unwrap();
            let bars = if case.name.starts_with("sector") {
                [rect(-2.0, -12.0, 4.0, 24.0), rect(-12.0, -1.0, 24.0, 2.0)]
            } else {
                [rect(17.0, 20.0, 6.0, 20.0), rect(10.0, 33.0, 20.0, 1.0)]
            };
            let others = [whole.clone(), split.clone()].into_iter().chain(bars);
            for other in others {
                let a = shared_area_mm2(&whole, &other);
                let b = shared_area_mm2(&split, &other);
                assert!(
                    (a - b).abs() <= 1e-6 * (1.0 + b),
                    "{} with {:?}: {a} mm² against {b}",
                    case.name,
                    other.polyline()
                );
            }
            let full_mm2 = split.signed_area_mm2().abs();
            assert_approx_eq!(shared_area_mm2(&whole, &whole), full_mm2, 1e-6 * full_mm2);
        }
    }

    /// A contour holds a point exactly when the region `nest` makes of it
    /// alone does, whichever way the contour winds.
    #[test]
    fn contour_contains_what_its_own_region_does() {
        let square = Polyline::rect(Point::new(0.0, 0.0), 10.0, 10.0);
        let circle = Polyline::circle(Point::new(20.0, 0.0), 5.0);
        let probes = [
            Point::new(5.0, 5.0),
            Point::new(10.0, 5.0),
            Point::new(10.0 + EPS_MM / 2.0, 5.0),
            Point::new(10.1, 5.0),
            Point::new(-1.0, -1.0),
            Point::new(20.0, 0.0),
            Point::new(24.0, 3.0),
            Point::new(24.0, 3.1),
            Point::new(25.0, 0.0),
        ];
        for outline in [square, circle] {
            for polyline in [outline.clone(), outline.reversed()] {
                let contour = Contour::new(polyline).expect("a contour");
                let (regions, _) = nest(vec![contour.clone()]).expect("nests");
                for p in probes {
                    assert_eq!(
                        contour.contains_point(p),
                        regions[0].contains_point(p),
                        "{p:?}"
                    );
                }
            }
        }
    }

    /// [`Region::contains_point`] as it was before slice 21, measuring
    /// every contour wherever the point is.
    fn contains_point_measuring_all(region: &Region, p: Point) -> bool {
        if on_boundary(&region.outer, p) || region.holes.iter().any(|h| on_boundary(h, p)) {
            return true;
        }
        winding_number(&region.outer, p) != 0
            && region.holes.iter().all(|h| winding_number(h, p) == 0)
    }

    /// A rough's level as the slice 21 benchmark has it: a plate with
    /// many round holes and a few square ones, so arcs and lines.
    fn plate_with_holes() -> Region {
        let mut contours = vec![rect(0.0, 0.0, 100.0, 60.0)];
        for j in 0..3 {
            for i in 0..5 {
                let (x, y) = (10.0 + 20.0 * f64::from(i), 10.0 + 20.0 * f64::from(j));
                if (i + j) % 3 == 0 {
                    contours.push(rect(x - 4.0, y - 3.0, 8.0, 6.0));
                } else {
                    contours.push(circle(x, y, 5.0 + 0.5 * f64::from(i)));
                }
            }
        }
        let regions = nest_ok(contours);
        assert_eq!(regions.len(), 1);
        regions.into_iter().next().unwrap()
    }

    /// Slice 21, the same answer: leaving out the contours a point is
    /// out of reach of changes nothing, near a boundary (within and
    /// just past [`EPS_MM`]) or anywhere.
    #[test]
    fn leaving_out_contours_out_of_reach_changes_no_answer() {
        let region = plate_with_holes();
        let contours: Vec<&Contour> = std::iter::once(region.outer())
            .chain(region.holes())
            .collect();
        let mut probes = Vec::new();
        for j in -40..=340 {
            for i in -40..=540 {
                probes.push(Point::new(
                    f64::from(i) * 0.2 + 0.01,
                    f64::from(j) * 0.2 - 0.013,
                ));
            }
        }
        // Round every vertex, at and about the distance that counts as
        // on the boundary.
        for contour in &contours {
            for v in contour.polyline().vertices() {
                for k in [-3.0, -2.0, -1.5, -1.0, -0.5, 0.0, 0.5, 1.0, 1.5, 2.0, 3.0] {
                    let d = k * EPS_MM;
                    let p = v.point();
                    probes.extend([
                        Point::new(p.x + d, p.y),
                        Point::new(p.x, p.y + d),
                        Point::new(p.x + d, p.y - d),
                    ]);
                }
            }
            let b = contour.polyline().bounds().unwrap();
            for k in [-3.0, -2.5, -2.0, -1.0, 0.0, 1.0, 2.0, 2.5, 3.0] {
                let d = k * EPS_MM;
                let (mx, my) = ((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0);
                probes.extend([
                    Point::new(b.min.x - d, my),
                    Point::new(b.max.x + d, my),
                    Point::new(mx, b.min.y - d),
                    Point::new(mx, b.max.y + d),
                ]);
            }
        }
        let mut inside = 0;
        for p in probes {
            let measured = contains_point_measuring_all(&region, p);
            assert_eq!(region.contains_point(p), measured, "{p:?}");
            inside += usize::from(measured);
        }
        assert!(inside > 50_000, "{inside}");
    }

    /// A lookup that cannot miss returns the item, and the defect when it
    /// does miss, never a default.
    #[test]
    fn at_is_the_item_or_the_internal_defect() {
        let items = [1, 2];
        assert_eq!(at(&items, 1, "an item"), Ok(&2));
        assert_eq!(
            at(&items, 2, "an item"),
            Err(GeometryError::Internal { what: "an item" })
        );
    }
}
