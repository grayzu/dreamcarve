// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Boolean operations on regions via i_overlay (`docs/specs/phase-2/design.md`,
//! "Algorithms → Pocket" steps 2–3 and the coverage check). i_overlay works
//! on polygons, so arcs are flattened to chords at a tolerance first and
//! every result of [`boolean`] is polygonal: no output vertex carries a
//! bulge. [`boolean_keeping_arcs`], the drawing's Weld, Subtract and
//! Intersect (`docs/specs/phase-5/design.md`, "Booleans keep arcs,
//! 2026-11-28"), turns the chords of each source arc back into that arc
//! (`crate::boolean_arcs`). Results are canonical: outers
//! counter-clockwise, holes clockwise, each contour starting at its
//! lowest-then-leftmost vertex, holes and regions ordered by that vertex,
//! so the same shapes give the same `Vec` whatever order they were given
//! in.

use crate::boolean_arcs::ArcSources;
use crate::contour::Contour;
use crate::polyline::{Polyline, Vertex, without_spikes};
use crate::region::{Region, nest_unchecked};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::overlay::FloatOverlay;
use i_overlay::i_shape::base::data::Shapes;

/// Which area a boolean keeps. `a` is the subject and `b` the clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BooleanOp {
    /// Area in `a` or `b`.
    Union,
    /// Area in `a` and not in `b`.
    Difference,
    /// Area in both `a` and `b`.
    Intersection,
}

/// Applies `op` to the areas `a` and `b` cover and returns the result as
/// regions (outers CCW, holes CW; mm, Y-up). Arcs in the inputs are
/// flattened to chords no further than `tolerance_mm` from the arc
/// ([`crate::FLATTEN_TOLERANCE_DEFAULT_MM`] is the usual value), so the result
/// is polygonal and its area differs from the exact one by at most
/// `tolerance_mm` times the arc length. Regions within one side may
/// overlap; their union is that side's area (non-zero fill). Pieces whose
/// area rounds to zero are dropped.
#[must_use]
pub fn boolean(a: &[Region], b: &[Region], op: BooleanOp, tolerance_mm: f64) -> Vec<Region> {
    boolean_within(a, b, op, (tolerance_mm, tolerance_mm))
}

/// [`boolean`] with `a`'s arcs flattened within `tolerances.0` and `b`'s
/// within `tolerances.1` (#478: a male inlay's band and its plug).
pub(crate) fn boolean_within(
    a: &[Region],
    b: &[Region],
    op: BooleanOp,
    tolerances: (f64, f64),
) -> Vec<Region> {
    let subject = to_shapes(a, tolerances.0);
    let clip = to_shapes(b, tolerances.1);
    if subject.is_empty() && clip.is_empty() {
        return Vec::new();
    }
    // Non-zero fill: outers are CCW and holes CW on input (ADR-0001), so
    // overlapping regions on one side add up to their union.
    let shapes = FloatOverlay::<[f64; 2]>::with_subj_and_clip(&subject, &clip)
        .overlay(overlay_rule(op), FillRule::NonZero);
    from_shapes(shapes)
}

/// i_overlay's rule for `op`.
fn overlay_rule(op: BooleanOp) -> OverlayRule {
    match op {
        BooleanOp::Union => OverlayRule::Union,
        BooleanOp::Difference => OverlayRule::Difference,
        BooleanOp::Intersection => OverlayRule::Intersect,
    }
}

/// Flattens `regions` to i_overlay's shape list: per region, the outer
/// then its holes, each a closed ring of points with its winding kept.
pub(crate) fn to_shapes(regions: &[Region], tolerance_mm: f64) -> Shapes<[f64; 2]> {
    let ring = |c: &Contour| -> Vec<[f64; 2]> {
        c.polyline()
            .with_arcs_flattened(tolerance_mm)
            .vertices()
            .iter()
            .map(|v| [v.x, v.y])
            .collect()
    };
    regions
        .iter()
        .map(|r| {
            std::iter::once(ring(r.outer()))
                .chain(r.holes().iter().map(ring))
                .collect()
        })
        .collect()
}

/// Rebuilds regions from i_overlay's output. Every output ring is a simple
/// polygon once its spikes are gone ([`without_spikes`]), so the
/// self-intersection test is skipped; rings of zero area (rounding noise)
/// are dropped. Rings are made canonical and sorted before nesting, so the
/// regions, and the holes within each, come out in an order that depends
/// only on the shapes.
pub(crate) fn from_shapes(shapes: Shapes<[f64; 2]>) -> Vec<Region> {
    from_shapes_with(shapes, |_| None)
}

/// [`from_shapes`] with each ring, its spikes gone, offered to `rebuild`
/// first: the contour it gives, if any, is taken in the ring's place.
fn from_shapes_with(
    shapes: Shapes<[f64; 2]>,
    rebuild: impl Fn(&[Vertex]) -> Option<Contour>,
) -> Vec<Region> {
    let mut contours: Vec<Contour> = shapes
        .into_iter()
        .flatten()
        .filter_map(|ring| {
            let vertices = without_spikes(ring.iter().map(|p| Vertex::line(p[0], p[1])));
            let polyline = match rebuild(&vertices) {
                Some(contour) => contour.into_polyline(),
                None => Polyline::new(vertices, true),
            };
            Contour::oriented(canonical_start(polyline)).ok()
        })
        .collect();
    contours.sort_by(|a, b| {
        lowest_vertex(a).cmp(&lowest_vertex(b)).then_with(|| {
            a.signed_area_mm2()
                .abs()
                .total_cmp(&b.signed_area_mm2().abs())
        })
    });
    nest_unchecked(contours)
}

/// The lowest-then-leftmost vertex of `contour` as a totally ordered key
/// (Y first, then X). After [`canonical_start`] it is the first vertex.
fn lowest_vertex(contour: &Contour) -> (OrderedF64, OrderedF64) {
    contour
        .polyline()
        .vertices()
        .first()
        .map_or((OrderedF64(0.0), OrderedF64(0.0)), |v| {
            (OrderedF64(v.y), OrderedF64(v.x))
        })
}

/// An f64 ordered by [`f64::total_cmp`], for sort keys.
#[derive(Debug, Clone, Copy, PartialEq)]
struct OrderedF64(f64);

impl Eq for OrderedF64 {}

impl PartialOrd for OrderedF64 {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OrderedF64 {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// `polyline` (closed) rotated to start at its lowest-then-leftmost
/// vertex; each bulge stays with the vertex its segment starts at.
fn canonical_start(polyline: Polyline) -> Polyline {
    let closed = polyline.is_closed();
    let vertices = polyline.vertices();
    let Some(start) = vertices
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.y.total_cmp(&b.y).then_with(|| a.x.total_cmp(&b.x)))
        .map(|(i, _)| i)
    else {
        return polyline;
    };
    let mut rotated = vertices.to_vec();
    rotated.rotate_left(start);
    Polyline::new(rotated, closed)
}

/// [`boolean`] with the inputs' arcs kept: where the result follows an
/// arc of `a` or `b`, it has that arc again, on the source's centre and
/// radius, from one crossing or source vertex to the next, instead of
/// chords (PureCutCNC's segment-preserving boolean; `crate::boolean_arcs`).
/// The arcs are still clipped as chords within `tolerance_mm`, so a
/// crossing lies within that of the true one. A contour whose arcs
/// cannot be rebuilt safely is the chords [`boolean`] gives; a result of
/// lines only is exactly [`boolean`]'s. The drawing's Weld, Subtract and
/// Intersect use this; toolpath generators use [`boolean`].
#[must_use]
pub fn boolean_keeping_arcs(
    a: &[Region],
    b: &[Region],
    op: BooleanOp,
    tolerance_mm: f64,
) -> Vec<Region> {
    let (sources, [subject, clip]) = ArcSources::flatten([a, b], tolerance_mm);
    if subject.is_empty() && clip.is_empty() {
        return Vec::new();
    }
    let shapes = FloatOverlay::<[f64; 2]>::with_subj_and_clip(&subject, &clip)
        .overlay(overlay_rule(op), FillRule::NonZero);
    from_shapes_with(shapes, |ring| sources.rebuild(ring))
}

/// Area in `a` or `b`; see [`boolean`].
#[must_use]
pub fn union(a: &[Region], b: &[Region], tolerance_mm: f64) -> Vec<Region> {
    boolean(a, b, BooleanOp::Union, tolerance_mm)
}

/// Area in `a` and not in `b`; see [`boolean`].
#[must_use]
pub fn difference(a: &[Region], b: &[Region], tolerance_mm: f64) -> Vec<Region> {
    boolean(a, b, BooleanOp::Difference, tolerance_mm)
}

/// [`difference`] with `a`'s arcs flattened within `tolerance_mm` and
/// `b`'s within `b_tolerance_mm` (#478: a male inlay's band less its
/// plug, whose outline a steep V-bit wants nearer its arcs).
#[must_use]
pub fn difference_within(
    a: &[Region],
    b: &[Region],
    tolerance_mm: f64,
    b_tolerance_mm: f64,
) -> Vec<Region> {
    boolean_within(a, b, BooleanOp::Difference, (tolerance_mm, b_tolerance_mm))
}

/// Area in both `a` and `b`; see [`boolean`].
#[must_use]
pub fn intersection(a: &[Region], b: &[Region], tolerance_mm: f64) -> Vec<Region> {
    boolean(a, b, BooleanOp::Intersection, tolerance_mm)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assert_approx_eq;
    use crate::contour::Contour;
    use crate::flatten::FLATTEN_TOLERANCE_DEFAULT_MM;
    use crate::point::{EPS_MM, Point};
    use crate::polyline::Polyline;
    use crate::region::{area_mm2, nest};
    use std::f64::consts::PI;

    const TOL_MM: f64 = FLATTEN_TOLERANCE_DEFAULT_MM;

    fn region_of(polylines: Vec<Polyline>) -> Region {
        let contours = polylines
            .into_iter()
            .map(|p| Contour::new(p).unwrap())
            .collect();
        let (mut regions, warnings) = nest(contours).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(regions.len(), 1);
        regions.remove(0)
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Region {
        region_of(vec![Polyline::rect(Point::new(x, y), w, h)])
    }

    fn circle(x: f64, y: f64, r: f64) -> Region {
        region_of(vec![Polyline::circle(Point::new(x, y), r)])
    }

    fn assert_canonical_winding(regions: &[Region]) {
        for (i, region) in regions.iter().enumerate() {
            assert!(region.outer().is_ccw(), "outer {i} must be CCW");
            for (j, hole) in region.holes().iter().enumerate() {
                assert!(!hole.is_ccw(), "hole {j} of region {i} must be CW");
            }
            for contour in std::iter::once(region.outer()).chain(region.holes()) {
                assert!(
                    contour.polyline().segments().all(|s| s.is_line()),
                    "boolean output is polygonal"
                );
            }
        }
    }

    #[test]
    fn difference_of_rect_and_circle_has_one_hole() {
        let out = difference(
            &[rect(0.0, 0.0, 100.0, 50.0)],
            &[circle(50.0, 25.0, 10.0)],
            TOL_MM,
        );
        assert_eq!(out.len(), 1);
        let region = &out[0];
        assert_eq!(region.holes().len(), 1);
        assert_canonical_winding(&out);
        assert_approx_eq!(region.outer().signed_area_mm2(), 5000.0, 1e-6);
        // Chords lie inside the arc, so the flattened circle is smaller
        // than πr² by at most the tolerance times its circumference.
        let hole_mm2 = region.holes()[0].signed_area_mm2();
        assert!(hole_mm2 < 0.0, "hole area is signed negative: {hole_mm2}");
        assert_approx_eq!(-hole_mm2, PI * 100.0, TOL_MM * 2.0 * PI * 10.0 + 1e-6);
    }

    #[test]
    fn union_of_touching_rects_is_one_region() {
        let out = union(
            &[rect(0.0, 0.0, 10.0, 10.0)],
            &[rect(10.0, 0.0, 10.0, 10.0)],
            TOL_MM,
        );
        assert_eq!(out.len(), 1);
        assert!(out[0].holes().is_empty());
        assert_approx_eq!(out[0].outer().signed_area_mm2(), 200.0, 1e-6);
        let b = out[0].outer().polyline().bounds().unwrap();
        assert_approx_eq!(b.min.x, 0.0, 1e-6);
        assert_approx_eq!(b.max.x, 20.0, 1e-6);
        assert_canonical_winding(&out);
    }

    #[test]
    fn intersection_of_disjoint_is_empty() {
        let out = intersection(
            &[rect(0.0, 0.0, 10.0, 10.0)],
            &[rect(20.0, 0.0, 10.0, 10.0)],
            TOL_MM,
        );
        assert!(out.is_empty(), "got {out:?}");
    }

    #[test]
    fn intersection_of_overlapping_rects_is_their_overlap() {
        let out = intersection(
            &[rect(0.0, 0.0, 10.0, 10.0)],
            &[rect(5.0, 5.0, 10.0, 10.0)],
            TOL_MM,
        );
        assert_eq!(out.len(), 1);
        assert_approx_eq!(out[0].outer().signed_area_mm2(), 25.0, 1e-6);
        let b = out[0].outer().polyline().bounds().unwrap();
        assert_approx_eq!(b.min.x, 5.0, 1e-6);
        assert_approx_eq!(b.min.y, 5.0, 1e-6);
        assert_approx_eq!(b.max.x, 10.0, 1e-6);
        assert_approx_eq!(b.max.y, 10.0, 1e-6);
    }

    /// An island wider than the pocket splits the tool-centre region
    /// (design, "Pocket" step 2: "an island can split a pocket into
    /// several").
    #[test]
    fn difference_can_split_a_region_in_two() {
        let out = difference(
            &[rect(0.0, 0.0, 100.0, 50.0)],
            &[rect(45.0, -1.0, 10.0, 52.0)],
            TOL_MM,
        );
        assert_eq!(out.len(), 2);
        assert_canonical_winding(&out);
        for region in &out {
            assert_approx_eq!(region.outer().signed_area_mm2(), 45.0 * 50.0, 1e-6);
        }
        // Lowest-then-leftmost first.
        assert!(out[0].outer().polyline().bounds().unwrap().max.x < 50.0);
        assert!(out[1].outer().polyline().bounds().unwrap().min.x > 50.0);
    }

    #[test]
    fn results_are_ccw_outers_and_cw_holes() {
        let frame = region_of(vec![
            Polyline::rect(Point::new(0.0, 0.0), 40.0, 40.0),
            Polyline::rect(Point::new(10.0, 10.0), 20.0, 20.0).reversed(),
        ]);
        let bar = rect(-5.0, 18.0, 50.0, 4.0);
        let disc = circle(20.0, 20.0, 12.0);
        for op in [
            BooleanOp::Union,
            BooleanOp::Difference,
            BooleanOp::Intersection,
        ] {
            let out = boolean(
                &[frame.clone(), disc.clone()],
                std::slice::from_ref(&bar),
                op,
                TOL_MM,
            );
            assert!(!out.is_empty(), "{op:?} gives something");
            assert_canonical_winding(&out);
        }
        // Clockwise input is normalised like any other.
        let cw_disc = region_of(vec![Polyline::circle(Point::new(0.0, 0.0), 5.0).reversed()]);
        let out = union(&[cw_disc], &[], TOL_MM);
        assert_eq!(out.len(), 1);
        assert_canonical_winding(&out);
    }

    #[test]
    fn output_order_does_not_depend_on_input_order() {
        let a = rect(0.0, 0.0, 10.0, 10.0);
        let b = rect(30.0, 5.0, 10.0, 10.0);
        let c = rect(15.0, -20.0, 10.0, 10.0);
        let d = circle(50.0, 50.0, 4.0);
        let first = union(
            &[a.clone(), b.clone(), c.clone()],
            std::slice::from_ref(&d),
            TOL_MM,
        );
        let second = union(&[d, c, a], &[b], TOL_MM);
        assert_eq!(first.len(), 4);
        assert_eq!(first, second);
        // Lowest Y first, then lowest X: c (y = −20), a (0, 0), b (30, 5), d.
        let mins: Vec<(f64, f64)> = first
            .iter()
            .map(|r| {
                let b = r.outer().polyline().bounds().unwrap();
                (b.min.x, b.min.y)
            })
            .collect();
        assert_approx_eq!(mins[0].1, -20.0, 1e-6);
        assert_approx_eq!(mins[1].0, 0.0, 1e-6);
        assert_approx_eq!(mins[2].0, 30.0, 1e-6);
        assert_approx_eq!(mins[3].0, 46.0, 1e-6);
    }

    #[test]
    fn same_input_twice_is_identical() {
        let a = [rect(0.0, 0.0, 100.0, 50.0), circle(90.0, 40.0, 20.0)];
        let b = [circle(50.0, 25.0, 10.0), rect(-5.0, 20.0, 30.0, 5.0)];
        let first = difference(&a, &b, TOL_MM);
        let second = difference(&a, &b, TOL_MM);
        assert_eq!(first, second);
    }

    #[test]
    fn arcs_are_flattened_within_tolerance() {
        let out = union(&[circle(0.0, 0.0, 20.0)], &[], TOL_MM);
        assert_eq!(out.len(), 1);
        assert_canonical_winding(&out);
        let outer = out[0].outer().polyline();
        assert!(outer.vertices().len() > 8, "arcs become many chords");
        for seg in outer.segments() {
            let mid = seg.start + (seg.end - seg.start) * 0.5;
            // Snapping to i_overlay's grid adds far less than the tolerance.
            let slack = 1e-6;
            assert_approx_eq!(seg.start.distance_to(Point::default()), 20.0, slack);
            let sagitta = 20.0 - mid.distance_to(Point::default());
            assert!(
                (-slack..=TOL_MM + slack).contains(&sagitta),
                "chord midpoint strays {sagitta} mm from the circle"
            );
        }
        assert_approx_eq!(
            outer.signed_area_mm2(),
            PI * 400.0,
            TOL_MM * 2.0 * PI * 20.0 + 1e-6
        );
    }

    #[test]
    fn coarser_tolerance_gives_fewer_vertices() {
        let fine = union(&[circle(0.0, 0.0, 20.0)], &[], 0.001);
        let coarse = union(&[circle(0.0, 0.0, 20.0)], &[], 0.5);
        let count = |r: &[Region]| r[0].outer().polyline().vertices().len();
        assert!(count(&fine) > 2 * count(&coarse));
        assert!(count(&coarse) >= 4);
    }

    #[test]
    fn empty_sides_behave_like_empty_sets() {
        let a = [rect(0.0, 0.0, 10.0, 10.0)];
        let identity = |out: Vec<Region>| {
            assert_eq!(out.len(), 1);
            assert_approx_eq!(out[0].outer().signed_area_mm2(), 100.0, 1e-6);
        };
        identity(union(&a, &[], TOL_MM));
        identity(union(&[], &a, TOL_MM));
        identity(difference(&a, &[], TOL_MM));
        assert!(difference(&[], &a, TOL_MM).is_empty());
        assert!(intersection(&a, &[], TOL_MM).is_empty());
        assert!(intersection(&[], &a, TOL_MM).is_empty());
        assert!(union(&[], &[], TOL_MM).is_empty());
    }

    /// Overlapping regions on one side are that side's union (non-zero
    /// fill), not their symmetric difference.
    #[test]
    fn overlapping_regions_on_one_side_merge() {
        let a = [rect(0.0, 0.0, 10.0, 10.0), rect(5.0, 0.0, 10.0, 10.0)];
        let out = union(&a, &[], TOL_MM);
        assert_eq!(out.len(), 1);
        assert_approx_eq!(area_mm2(&out), 150.0, 1e-6);
    }

    /// A pocket inside an island inside a pocket: the island's region is
    /// nested two deep in the output and keeps that depth.
    #[test]
    fn nested_output_keeps_depth() {
        let outer = region_of(vec![
            Polyline::rect(Point::new(0.0, 0.0), 40.0, 40.0),
            Polyline::rect(Point::new(10.0, 10.0), 20.0, 20.0).reversed(),
        ]);
        let inner = rect(15.0, 15.0, 10.0, 10.0);
        let out = union(&[outer], &[inner], TOL_MM);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].depth(), 0);
        assert_eq!(out[0].holes().len(), 1);
        assert_eq!(out[1].depth(), 2);
        assert_approx_eq!(area_mm2(&out), 1600.0 - 400.0 + 100.0, 1e-6);
    }

    #[test]
    fn area_and_contains_point_agree_with_region() {
        let region = region_of(vec![
            Polyline::rect(Point::new(0.0, 0.0), 100.0, 50.0),
            Polyline::rect(Point::new(40.0, 20.0), 20.0, 10.0).reversed(),
        ]);
        assert_approx_eq!(region.area_mm2(), 4800.0, EPS_MM);
        assert_approx_eq!(
            area_mm2(&[region.clone(), rect(200.0, 0.0, 10.0, 10.0)]),
            4900.0,
            EPS_MM
        );
        assert!(region.contains_point(Point::new(10.0, 10.0)));
        assert!(
            !region.contains_point(Point::new(50.0, 25.0)),
            "in the hole"
        );
        assert!(!region.contains_point(Point::new(200.0, 0.0)), "outside");
        assert!(
            region.contains_point(Point::new(0.0, 25.0)),
            "on the outer edge"
        );
        assert!(
            region.contains_point(Point::new(40.0, 25.0)),
            "on the hole edge"
        );
    }

    /// Pocket coverage (design, "Pocket" coverage check): the union of the
    /// footprint pieces must cover the inset region; the difference's area
    /// is the gap.
    #[test]
    fn difference_measures_uncovered_area() {
        let target = rect(0.0, 0.0, 100.0, 50.0);
        let covered = [rect(0.0, 0.0, 60.0, 50.0), rect(55.0, 0.0, 40.0, 50.0)];
        let gap = difference(&[target], &covered, TOL_MM);
        assert_eq!(gap.len(), 1);
        assert_approx_eq!(area_mm2(&gap), 5.0 * 50.0, 1e-6);
    }

    /// #464: a floor less what an end mill reached of it, the reach's
    /// straight sides on the floor's own, leaves the four corner pieces
    /// the end mill's radius rounds off, each a simple polygon. The floor
    /// is a rotated 5.1 × 7.9 mm rectangle (a stress test's, the 90°
    /// V-bit's floor inset 0.432 mm, `crate::floor_regions`); the reach is
    /// the floor shrunk and grown back by the 3.175 mm end mill's radius,
    /// so its sides lie on the floor's a rounding error off. Before,
    /// i_overlay's ring for one corner ran out along a whole side and
    /// straight back, a spike the V-bit's rings followed 0.15 mm past the
    /// wall. Each piece is now a contour that does not touch itself
    /// ([`Contour::new`]) of area `r²(1 − π/4)`, within the 0.03 mm² the
    /// arc's chords take off it.
    #[test]
    fn difference_along_a_shared_side_leaves_no_spike() {
        let rect = Polyline::new(
            [
                (4.425300346927401, 9.415043038727124),
                (0.0, 6.875014947617232),
                (3.9461120657884816, 0.0),
                (8.371412412715882, 2.5400280911098916),
            ]
            .iter()
            .map(|&(x, y)| Vertex::line(x, y))
            .collect(),
            true,
        );
        let floor = crate::floor_regions(&[region_of(vec![rect])], 0.4319889717051823, TOL_MM);
        assert_eq!(floor.len(), 1);
        let r = 3.175 / 2.0;
        let centre = crate::floor_regions(&floor, r, TOL_MM);
        let reach: Vec<Region> = centre
            .iter()
            .flat_map(|c| crate::offset(c.outer(), r))
            .map(|c| region_of(vec![c.into_polyline()]))
            .collect();
        let pieces = difference(&floor, &reach, TOL_MM);
        assert_eq!(pieces.len(), 4, "{pieces:?}");
        let corner_mm2 = r * r * (1.0 - PI / 4.0);
        for piece in &pieces {
            let outline = piece.outer().polyline().clone();
            assert!(
                Contour::new(outline.clone()).is_ok(),
                "a piece touches itself: {outline:?}"
            );
            assert!(
                (piece.area_mm2() - corner_mm2).abs() < 0.03,
                "{} mm², not {corner_mm2}",
                piece.area_mm2()
            );
        }
    }

    /// #694: a shape with an arc of 200°, 270° or 350° unions, subtracts
    /// and intersects with a bar across that arc as the same shape with
    /// the arc as two halves does. Arcs are flattened here, so the two
    /// agree within the flattening tolerance, not exactly.
    #[test]
    fn arc_past_a_half_turn_unions_and_subtracts_like_its_split_halves() {
        for case in crate::big_arcs::cases() {
            let whole = region_of(vec![case.whole.clone()]);
            let split = region_of(vec![case.split.clone()]);
            // Bars across the sector's arc, and down through the lobe or
            // the notch.
            let bars = if case.name.starts_with("sector") {
                [rect(-2.0, -12.0, 4.0, 24.0), rect(-12.0, -1.0, 24.0, 2.0)]
            } else {
                [rect(17.0, 20.0, 6.0, 20.0), rect(10.0, 33.0, 20.0, 1.0)]
            };
            for bar in bars {
                for op in [
                    BooleanOp::Union,
                    BooleanOp::Difference,
                    BooleanOp::Intersection,
                ] {
                    let what = format!("{} {op:?} {:?}", case.name, bar.outer());
                    let a = boolean(
                        std::slice::from_ref(&whole),
                        std::slice::from_ref(&bar),
                        op,
                        TOL_MM,
                    );
                    let b = boolean(
                        std::slice::from_ref(&split),
                        std::slice::from_ref(&bar),
                        op,
                        TOL_MM,
                    );
                    assert_eq!(a.len(), b.len(), "{what}: {a:?} against {b:?}");
                    let area = |rs: &[Region]| rs.iter().map(Region::area_mm2).sum::<f64>();
                    let length_mm = case.whole.length_mm() + bar.outer().polyline().length_mm();
                    assert!(
                        (area(&a) - area(&b)).abs() <= TOL_MM * length_mm,
                        "{what}: area {} against {}",
                        area(&a),
                        area(&b)
                    );
                    let lines = |rs: &[Region]| -> Vec<Polyline> {
                        rs.iter()
                            .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
                            .map(|c| c.polyline().clone())
                            .collect()
                    };
                    let (la, lb) = (lines(&a), lines(&b));
                    let off_mm = crate::big_arcs::deviation_mm(
                        &la.iter().collect::<Vec<_>>(),
                        &lb.iter().collect::<Vec<_>>(),
                    );
                    assert!(off_mm <= 2.0 * TOL_MM, "{what}: {off_mm} mm apart");
                }
            }
        }
    }

    // ── Booleans that keep arcs ──────────────────────────────────────

    /// The arcs of `contour`.
    fn arcs_of(contour: &Contour) -> Vec<crate::polyline::Arc> {
        contour
            .polyline()
            .segments()
            .filter_map(|s| s.arc())
            .collect()
    }

    /// Every contour of `regions`, outers and holes.
    fn contours_of(regions: &[Region]) -> Vec<&Contour> {
        regions
            .iter()
            .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
            .collect()
    }

    /// Asserts each arc of `regions` lies on one of `circles` (centre,
    /// radius): its centre and radius within `slack_mm` of that circle's.
    #[track_caller]
    fn assert_arcs_on(regions: &[Region], circles: &[(Point, f64)], slack_mm: f64) {
        for contour in contours_of(regions) {
            for arc in arcs_of(contour) {
                assert!(
                    circles.iter().any(|&(c, r)| {
                        arc.centre.distance_to(c) <= slack_mm
                            && (arc.radius_mm - r).abs() <= slack_mm
                    }),
                    "arc about {:?} of radius {} is on none of {circles:?}",
                    arc.centre,
                    arc.radius_mm
                );
            }
        }
    }

    /// Outers CCW and holes CW, as [`assert_canonical_winding`] has it,
    /// with arcs allowed.
    #[track_caller]
    fn assert_canonical_winding_with_arcs(regions: &[Region]) {
        for (i, region) in regions.iter().enumerate() {
            assert!(region.outer().is_ccw(), "outer {i} must be CCW");
            for (j, hole) in region.holes().iter().enumerate() {
                assert!(!hole.is_ccw(), "hole {j} of region {i} must be CW");
            }
        }
    }

    /// The exact area of the union of two circles of radius `r` whose
    /// centres are `d` apart (`d < 2r`): two discs less their lens.
    fn two_disc_union_mm2(r: f64, d: f64) -> f64 {
        let lens = 2.0 * r * r * (d / (2.0 * r)).acos() - (d / 2.0) * (4.0 * r * r - d * d).sqrt();
        2.0 * PI * r * r - lens
    }

    /// The tester's complaint against 0.6.0-alpha.1: a weld of two
    /// circles came back as ~150 chords. Kept, the outline is the two
    /// intersection points and the circles' far nodes, each joined to the
    /// next by an arc on its source circle (centre and radius to the
    /// tolerance), and its area is the exact union's, where the chords'
    /// fell short of it by up to the tolerance times the perimeter.
    #[test]
    fn welding_two_circles_keeps_their_arcs() {
        let (a, b) = (Point::new(0.0, 0.0), Point::new(12.0, 0.0));
        let out = boolean_keeping_arcs(
            &[circle(a.x, a.y, 10.0)],
            &[circle(b.x, b.y, 10.0)],
            BooleanOp::Union,
            TOL_MM,
        );
        assert_eq!(out.len(), 1);
        assert!(out[0].holes().is_empty());
        let outer = out[0].outer().polyline();
        assert_eq!(outer.vertices().len(), 4, "{outer:?}");
        assert!(
            outer.segments().all(|s| !s.is_line()),
            "every segment is an arc: {outer:?}"
        );
        assert_arcs_on(&out, &[(a, 10.0), (b, 10.0)], TOL_MM);
        let exact_mm2 = two_disc_union_mm2(10.0, 12.0);
        assert_approx_eq!(out[0].area_mm2(), exact_mm2, 1e-4);
        let flat = union(&[circle(a.x, a.y, 10.0)], &[circle(b.x, b.y, 10.0)], TOL_MM);
        assert_approx_eq!(
            out[0].area_mm2(),
            flat[0].area_mm2(),
            TOL_MM * outer.length_mm()
        );
        assert!(outer.signed_area_mm2() > 0.0, "the outer is CCW");
    }

    /// A circle bites into a rectangle's top edge, its nodes (left and
    /// right of its centre) outside the rectangle: the result is the
    /// rectangle's four corners, the two points where the circle crosses
    /// the top edge, and one clockwise arc between them on the circle.
    #[test]
    fn subtracting_a_circle_from_a_rectangle_bites_one_arc() {
        let centre = Point::new(20.0, 22.0);
        let out = boolean_keeping_arcs(
            &[rect(0.0, 0.0, 40.0, 20.0)],
            &[circle(centre.x, centre.y, 5.0)],
            BooleanOp::Difference,
            TOL_MM,
        );
        assert_eq!(out.len(), 1);
        assert!(out[0].holes().is_empty());
        let outer = out[0].outer().polyline();
        assert_eq!(outer.vertices().len(), 6, "{outer:?}");
        let arcs = arcs_of(out[0].outer());
        assert_eq!(arcs.len(), 1, "one arc: {outer:?}");
        assert!(arcs[0].sweep_rad < 0.0, "the bite turns clockwise");
        assert_arcs_on(&out, &[(centre, 5.0)], TOL_MM);
        // The straight edges are the rectangle's own; the outline starts
        // at its lowest-then-leftmost vertex.
        let half_chord = (25.0f64 - 4.0).sqrt();
        let want = [
            (0.0, 0.0),
            (40.0, 0.0),
            (40.0, 20.0),
            (20.0 + half_chord, 20.0),
            (20.0 - half_chord, 20.0),
            (0.0, 20.0),
        ];
        for (v, (x, y)) in outer.vertices().iter().zip(want) {
            assert_approx_eq!(v.x, x, 1e-6);
            assert_approx_eq!(v.y, y, 1e-6);
        }
        // The rectangle less the circular segment below y = 20: the
        // sector of half-angle asin(half_chord / 5) less its triangle.
        let half_angle = (half_chord / 5.0).asin();
        let segment_mm2 = 25.0 * half_angle - half_chord * 2.0;
        assert_approx_eq!(out[0].area_mm2(), 800.0 - segment_mm2, 1e-4);
    }

    /// Shapes of straight lines only have no arc to keep: the result is
    /// the one [`boolean`] gives, vertex for vertex.
    #[test]
    fn straight_lines_only_come_back_as_before() {
        let frame = region_of(vec![
            Polyline::rect(Point::new(0.0, 0.0), 40.0, 40.0),
            Polyline::rect(Point::new(10.0, 10.0), 20.0, 20.0).reversed(),
        ]);
        let tilted = region_of(vec![Polyline::new(
            vec![
                Vertex::line(-5.0, 18.0),
                Vertex::line(45.0, 15.0),
                Vertex::line(46.0, 22.0),
                Vertex::line(-4.0, 25.0),
            ],
            true,
        )]);
        let sides = [
            (vec![frame.clone()], vec![tilted.clone()]),
            (
                vec![rect(0.0, 0.0, 10.0, 10.0)],
                vec![rect(5.0, 5.0, 10.0, 10.0)],
            ),
            (
                vec![rect(0.0, 0.0, 100.0, 50.0)],
                vec![rect(45.0, -1.0, 10.0, 52.0)],
            ),
            (vec![tilted, frame], vec![]),
        ];
        for (a, b) in &sides {
            for op in [
                BooleanOp::Union,
                BooleanOp::Difference,
                BooleanOp::Intersection,
            ] {
                assert_eq!(
                    boolean_keeping_arcs(a, b, op, TOL_MM),
                    boolean(a, b, op, TOL_MM),
                    "{op:?} of {a:?} and {b:?}"
                );
            }
        }
    }

    /// A circle that nothing touches comes back as it went in: its two
    /// half-circle arcs; one subtracted from a rectangle around it is a
    /// hole of the same two arcs, clockwise.
    #[test]
    fn a_whole_circle_comes_back_as_its_two_halves() {
        let out = boolean_keeping_arcs(&[circle(5.0, 5.0, 3.0)], &[], BooleanOp::Union, TOL_MM);
        assert_eq!(out.len(), 1);
        let outer = out[0].outer().polyline();
        assert_eq!(outer.vertices().len(), 2, "{outer:?}");
        for v in outer.vertices() {
            assert_approx_eq!(v.bulge, 1.0, 1e-9);
        }
        assert_approx_eq!(out[0].area_mm2(), PI * 9.0, 1e-6);

        let out = boolean_keeping_arcs(
            &[rect(0.0, 0.0, 10.0, 10.0)],
            &[circle(5.0, 5.0, 3.0)],
            BooleanOp::Difference,
            TOL_MM,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].holes().len(), 1);
        let hole = out[0].holes()[0].polyline();
        assert_eq!(hole.vertices().len(), 2, "{hole:?}");
        for v in hole.vertices() {
            assert_approx_eq!(v.bulge, -1.0, 1e-9);
        }
        assert_approx_eq!(out[0].area_mm2(), 100.0 - PI * 9.0, 1e-6);
        assert_arcs_on(&out, &[(Point::new(5.0, 5.0), 3.0)], 1e-6);
    }

    /// Whatever the shapes and the operation, the result with arcs kept is
    /// the flattened result with its runs of chords turned back into
    /// arcs: as many regions, outers CCW and holes CW, each contour one
    /// that does not touch itself ([`Contour::new`]), the areas within the
    /// tolerance times the length, and fewer vertices; and the outline is
    /// within the tolerance of the true one (crossings moved onto the
    /// curves can be farther than that from the chords' crossings). The cases cross arcs with arcs
    /// and with lines, at a slant, and include #694's arcs past a half
    /// turn.
    #[test]
    fn arcs_kept_agree_with_the_flattened_result() {
        let slanted = region_of(vec![Polyline::new(
            vec![
                Vertex::line(-3.0, -14.0),
                Vertex::new(9.0, -1.0, 0.4),
                Vertex::line(1.0, 13.0),
                Vertex::new(-11.0, 2.0, -0.3),
            ],
            true,
        )]);
        let mut cases: Vec<(String, Region, Region)> = vec![
            (
                "two circles".into(),
                circle(0.0, 0.0, 10.0),
                circle(7.0, 3.0, 6.0),
            ),
            (
                "circle and bar".into(),
                circle(0.0, 0.0, 10.0),
                rect(-2.0, -12.0, 4.0, 30.0),
            ),
            (
                "slanted and circle".into(),
                slanted.clone(),
                circle(4.0, 4.0, 5.0),
            ),
            (
                "slanted and bar".into(),
                slanted,
                rect(-20.0, -1.0, 40.0, 2.0),
            ),
            (
                "small and large".into(),
                circle(0.0, 0.0, 2.0),
                circle(0.0, 30.0, 30.5),
            ),
        ];
        for case in crate::big_arcs::cases() {
            let bar = if case.name.starts_with("sector") {
                rect(-2.0, -12.0, 4.0, 24.0)
            } else {
                rect(17.0, 20.0, 6.0, 20.0)
            };
            cases.push((case.name.clone(), region_of(vec![case.whole]), bar));
        }
        for (name, a, b) in &cases {
            for op in [
                BooleanOp::Union,
                BooleanOp::Difference,
                BooleanOp::Intersection,
            ] {
                let what = format!("{name} {op:?}");
                let (a, b) = (std::slice::from_ref(a), std::slice::from_ref(b));
                let kept = boolean_keeping_arcs(a, b, op, TOL_MM);
                let flat = boolean(a, b, op, TOL_MM);
                assert_eq!(kept.len(), flat.len(), "{what}: {kept:?} against {flat:?}");
                assert_canonical_winding_with_arcs(&kept);
                let mut length_mm = 0.0;
                for contour in contours_of(&kept) {
                    length_mm += contour.polyline().length_mm();
                    assert!(
                        Contour::new(contour.polyline().clone()).is_ok(),
                        "{what}: a contour touches itself: {contour:?}"
                    );
                }
                assert!(
                    (area_mm2(&kept) - area_mm2(&flat)).abs() <= TOL_MM * length_mm + 1e-6,
                    "{what}: area {} against {}",
                    area_mm2(&kept),
                    area_mm2(&flat)
                );
                let lines = |rs: &[Region]| -> Vec<Polyline> {
                    contours_of(rs)
                        .into_iter()
                        .map(|c| c.polyline().clone())
                        .collect()
                };
                // Against the same boolean flattened a hundred times
                // finer, which is within 0.0001 mm of the true outline.
                let fine = boolean(a, b, op, TOL_MM / 100.0);
                let (lk, lf) = (lines(&kept), lines(&fine));
                let off_mm = crate::big_arcs::deviation_mm(
                    &lk.iter().collect::<Vec<_>>(),
                    &lf.iter().collect::<Vec<_>>(),
                );
                assert!(off_mm <= TOL_MM, "{what}: {off_mm} mm off the true outline");
                let vertices = |rs: &[Region]| -> usize {
                    contours_of(rs)
                        .iter()
                        .map(|c| c.polyline().vertices().len())
                        .sum()
                };
                assert!(
                    vertices(&kept) < vertices(&flat),
                    "{what}: {} vertices kept against {} flattened",
                    vertices(&kept),
                    vertices(&flat)
                );
            }
        }
    }

    #[test]
    fn keeping_arcs_gives_the_same_result_twice() {
        let a = [rect(0.0, 0.0, 100.0, 50.0), circle(90.0, 40.0, 20.0)];
        let b = [circle(50.0, 25.0, 10.0), rect(-5.0, 20.0, 30.0, 5.0)];
        let first = boolean_keeping_arcs(&a, &b, BooleanOp::Difference, TOL_MM);
        let second = boolean_keeping_arcs(&a, &b, BooleanOp::Difference, TOL_MM);
        assert_eq!(first, second);
    }
}
