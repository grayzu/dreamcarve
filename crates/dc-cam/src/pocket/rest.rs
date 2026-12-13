// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/restRegions.ts
//   src/engine/toolpaths/finishFloorCoverage.ts

//! Rest machining (`docs/specs/phase-2/design.md`, "Algorithms → Pocket",
//! step 3): what an earlier Pocket of the same region left, and where this
//! operation's tool centre must go to clear it.
//!
//! The earlier Pocket is known only by its tool radius `R` and stock to leave
//! `A`, read from the project; its toolpath is never trusted (S14). The
//! area it reached is its tool-centre region (the region inset by `R + A`)
//! grown by `R`, as upstream `generateAreaRestRegionDrafts` builds it
//! (`buildInsetRegions` by `toolRadius + radialLeave`, then a round offset by
//! `toolRadius`). What it left is the region, less this operation's own
//! stock to leave, minus that.
//!
//! Upstream turns the leftover into draft features (corner triangles and
//! residual blobs) that a later operation pockets as regions of their own.
//! Here the leftover only selects tool centres: this operation's own
//! tool-centre region (the region inset by `r + a`) keeps the points within
//! `r` of the leftover, the positions from which the tool touches material
//! that is still there. Every cut then stays inside the operation's own
//! region whatever the reference says, and the leftover's edge against the
//! cleared area is not a wall the tool must stand off (upstream's
//! `finishFloorCoverage.ts` intersects a floor root with its coverage for
//! the same reason).
//!
//! Boolean results carry rounding and flattening slivers. A piece whose
//! area is under `tolerance × perimeter` (a strip thinner than twice the
//! tolerance) is noise, not material, and is dropped: upstream's
//! `restrictFloorRoot` noise rule, in mm.

use super::rings::inset_region;
use dc_geometry::{
    Contour, EPS_MM, Region, difference, distance_at_least_mm, intersection, nest, offset, union,
};

/// The Pocket a rest operation rests on, as far as rest machining needs it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reference {
    /// Its tool's radius, mm.
    pub radius_mm: f64,
    /// Its `stock_to_leave_mm`.
    pub stock_to_leave_mm: f64,
}

/// `region` grown by `by_mm` (≥ 0): its outer offset outward and its holes
/// shrunk, holes that vanish dropped. Polygonal, as booleans return it.
///
/// An outer shaped like a C whose mouth is narrower than `2 · by_mm` grows
/// over its mouth; the bay inside it, the points more than `by_mm` from
/// the region, is a hole of the result (#493).
#[must_use]
pub fn grow_region(region: &Region, by_mm: f64, tolerance_mm: f64) -> Vec<Region> {
    let outers = grown_outer(region.outer(), by_mm);
    // `offset` keeps a hole's clockwise winding and shrinks it for a
    // negative delta.
    let holes: Vec<Region> = region
        .holes()
        .iter()
        .flat_map(|hole| offset(hole, -by_mm))
        .filter_map(|c| single_region(c.reversed()))
        .collect();
    difference(&outers, &holes, tolerance_mm)
}

/// The area `outer` encloses grown by `by_mm`, as regions. When the outer
/// grows over a bay's mouth, `offset` gives back its outline and a loop
/// round the bay, both counter-clockwise; nested, the bay is a hole of the
/// outline's region. Before #493 each loop was a region of its own, so a
/// tool's reach took in a bay its centre never came within its radius of.
fn grown_outer(outer: &Contour, by_mm: f64) -> Vec<Region> {
    let loops = offset(outer, by_mm);
    if loops.len() > 1
        && let Ok((regions, _)) = nest(loops.clone())
    {
        return regions;
    }
    loops.into_iter().filter_map(single_region).collect()
}

/// The union of every region of `regions` grown by `by_mm`.
pub(super) fn grow_all(regions: &[Region], by_mm: f64, tolerance_mm: f64) -> Vec<Region> {
    let grown: Vec<Region> = regions
        .iter()
        .flat_map(|r| grow_region(r, by_mm, tolerance_mm))
        .collect();
    if grown.is_empty() {
        return grown;
    }
    union(&grown, &[], tolerance_mm)
}

/// The area of `region` the reference's tool reached: its tool-centre
/// region grown by its radius.
#[must_use]
pub fn reachable(region: &Region, reference: Reference, tolerance_mm: f64) -> Vec<Region> {
    let centre = inset_region(
        region,
        reference.radius_mm + reference.stock_to_leave_mm,
        tolerance_mm,
    );
    grow_all(&centre, reference.radius_mm, tolerance_mm)
}

/// The material of `region` the references left that this operation, at
/// `stock_to_leave_mm`, should remove: the region less the stock to leave,
/// minus what any of them reached ([`reachable`]), noise dropped. Empty when
/// they left nothing. A `rest_of` Pocket has one reference; a carve's
/// clearing pass has every pass before it (#406), and each reached what
/// it reached whether or not the passes between cut there, so the
/// leftover is the same as cutting them in turn.
#[must_use]
pub fn left_by(
    region: &Region,
    stock_to_leave_mm: f64,
    references: &[Reference],
    tolerance_mm: f64,
) -> Vec<Region> {
    let material = if stock_to_leave_mm > 0.0 {
        inset_region(region, stock_to_leave_mm, tolerance_mm)
    } else {
        vec![region.clone()]
    };
    let reached = reached_by(region, references, tolerance_mm);
    without_noise(difference(&material, &reached, tolerance_mm), tolerance_mm)
}

/// What `references` reached of `region` ([`reachable`]), every one's.
fn reached_by(region: &Region, references: &[Reference], tolerance_mm: f64) -> Vec<Region> {
    references
        .iter()
        .flat_map(|&reference| reachable(region, reference, tolerance_mm))
        .collect()
}

/// [`left_by`] at no stock to leave, as a V-bit floor cuts it (#695): no
/// part of what the references left that is at least twice `tolerance_mm`
/// wide is dropped as noise.
///
/// [`left_by`]'s noise rule weighs a whole piece: its area against the
/// tolerance times its perimeter. At each convex corner of a floor the
/// reach is round, so the end mill leaves a cusp between the corner and
/// the round, and the booleans can join the cusps into one piece by
/// hairline strips along the edges between them, where the reach meets
/// the edge. Its perimeter is then the whole run of edges, and the rule
/// dropped every cusp in it: a regular heptagon with the 3.175 mm end mill
/// kept none of its seven 0.175 mm cusps, and in line art `0x94` such a
/// cusp, 0.1 mm off the floor's trace, stood 0.8 mm under a 15° bit.
///
/// A piece the rule keeps is kept whole, as [`left_by`] keeps it. A piece
/// it drops keeps its opening: the piece inset by the tolerance and grown
/// back, within the piece. That is every part of it at least twice the
/// tolerance wide; the hairlines, thinner, are noise by the same measure
/// as before. Pieces of the opening whose area is under a quarter of the
/// tolerance times their perimeter are slivers of the booleans, not
/// cusps: a part that holds a disc of the tolerance's radius is at least
/// half the tolerance times its perimeter when it is convex.
#[must_use]
pub fn left_wide_by(region: &Region, references: &[Reference], tolerance_mm: f64) -> Vec<Region> {
    let reached = reached_by(region, references, tolerance_mm);
    let mut out = Vec::new();
    for piece in difference(std::slice::from_ref(region), &reached, tolerance_mm) {
        if !is_thin(&piece, tolerance_mm) {
            out.push(piece);
            continue;
        }
        let core = inset_region(&piece, tolerance_mm, tolerance_mm);
        if core.is_empty() {
            continue;
        }
        let opened = intersection(
            &grow_all(&core, tolerance_mm, tolerance_mm),
            std::slice::from_ref(&piece),
            tolerance_mm,
        );
        out.extend(without_noise(opened, tolerance_mm / 4.0));
    }
    out
}

/// The tool-centre region of a rest operation: the points of `own_centre`
/// (this operation's tool-centre region of the pocket) within `radius_mm`
/// of `left` (from [`left_by`]), noise dropped. Empty when the tool reaches
/// none of what is left.
#[must_use]
pub fn rest_centre(
    own_centre: &[Region],
    left: &[Region],
    radius_mm: f64,
    tolerance_mm: f64,
) -> Vec<Region> {
    if left.is_empty() || own_centre.is_empty() {
        return Vec::new();
    }
    let touching = grow_all(left, radius_mm, tolerance_mm);
    without_noise(
        intersection(own_centre, &touching, tolerance_mm),
        tolerance_mm,
    )
}

/// Whether a tool of radius `radius_mm` whose centre runs along `ring`
/// cuts none of `left` (from [`left_by`]), so its whole swept area is
/// material the reference already removed (#167): `ring` lies outside every
/// piece of `left` and at least `radius_mm − tolerance_mm` from each. The
/// tolerance allows for the flattened edge of [`rest_centre`]'s boolean
/// result, whose chords come up to the tolerance nearer the leftover than
/// the round offset they stand for; a ring dropped for it would leave a
/// strip under the tolerance thick, noise by the rule below.
///
/// Only a ring on the edge of a rest tool-centre region can be in air,
/// where that edge is the leftover grown by `radius_mm` (the band's inner
/// edge against the cleared area): every point inside the region is nearer
/// than that to the leftover.
#[must_use]
pub fn in_air(ring: &Contour, left: &[Region], radius_mm: f64, tolerance_mm: f64) -> bool {
    let clear_mm = radius_mm - tolerance_mm;
    if clear_mm.is_nan() || clear_mm <= 0.0 {
        return false;
    }
    let Some(on_ring) = ring.polyline().vertices().first().map(|v| v.point()) else {
        return false;
    };
    let ring_bounds = ring.polyline().bounds();
    left.iter().all(|piece| {
        // A piece whose bounds are the clearance and more from the ring's
        // neither holds the ring's point nor comes near it: on a traced
        // map most pieces are so.
        if let (Some(r), Some(p)) = (ring_bounds, piece.outer().polyline().bounds()) {
            let gap_mm = clear_mm + EPS_MM;
            if p.min.x >= r.max.x + gap_mm
                || p.max.x <= r.min.x - gap_mm
                || p.min.y >= r.max.y + gap_mm
                || p.max.y <= r.min.y - gap_mm
            {
                return true;
            }
        }
        // Far from every edge of the piece, the ring is wholly inside or
        // wholly outside it; one point tells which.
        !piece.contains_point(on_ring)
            && std::iter::once(piece.outer())
                .chain(piece.holes())
                .all(|edge| distance_at_least_mm(ring.polyline(), edge.polyline(), clear_mm))
    })
}

/// `regions` without the pieces thinner than twice `tolerance_mm`: area
/// under `tolerance_mm` times the perimeter.
fn without_noise(regions: Vec<Region>, tolerance_mm: f64) -> Vec<Region> {
    regions
        .into_iter()
        .filter(|r| !is_thin(r, tolerance_mm))
        .collect()
}

/// Whether `region`'s area is at most `tolerance_mm` times its perimeter:
/// noise, by [`without_noise`]'s rule.
fn is_thin(region: &Region, tolerance_mm: f64) -> bool {
    let perimeter_mm: f64 = std::iter::once(region.outer())
        .chain(region.holes())
        .map(|c| c.polyline().length_mm())
        .sum();
    region.area_mm2() <= tolerance_mm * perimeter_mm
}

/// The region `contour` alone encloses.
fn single_region(contour: Contour) -> Option<Region> {
    nest(vec![contour])
        .ok()
        .and_then(|(regions, _)| regions.into_iter().next())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_geometry::{FLATTEN_TOLERANCE_DEFAULT_MM, Point, Polyline, area_mm2, assert_approx_eq};

    const TOL: f64 = FLATTEN_TOLERANCE_DEFAULT_MM;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Region {
        single_region(Contour::new(Polyline::rect(Point::new(x, y), w, h)).unwrap()).unwrap()
    }

    /// A 20 × 10 rect grown by 1 is 22 × 12 with round corners.
    #[test]
    fn grow_region_rounds_corners() {
        let grown = grow_region(&rect(0.0, 0.0, 20.0, 10.0), 1.0, TOL);
        assert_eq!(grown.len(), 1);
        let want = 200.0 + 2.0 * (20.0 + 10.0) + std::f64::consts::PI;
        assert_approx_eq!(area_mm2(&grown), want, 0.05);
    }

    /// A ring grown by more than half its hole loses the hole.
    #[test]
    fn grow_region_closes_small_holes() {
        let hole = Contour::new(Polyline::rect(Point::new(4.0, 4.0), 2.0, 2.0))
            .unwrap()
            .reversed();
        let outer = Contour::new(Polyline::rect(Point::new(0.0, 0.0), 10.0, 10.0)).unwrap();
        let (ring, _) = nest(vec![outer, hole]).unwrap();
        let grown = grow_region(&ring[0], 1.5, TOL);
        assert_eq!(grown.len(), 1);
        assert!(grown[0].holes().is_empty());
    }

    /// A reference with no stock to leave reaches the walls of a rect: only the
    /// four corner wedges are left, `(4 − π) R²` in all.
    #[test]
    fn reference_without_stock_to_leave_leaves_corner_wedges() {
        let region = rect(0.0, 0.0, 100.0, 50.0);
        let reference = Reference {
            radius_mm: 5.0,
            stock_to_leave_mm: 0.0,
        };
        let left = left_by(&region, 0.0, &[reference], TOL);
        assert_eq!(left.len(), 4, "{left:?}");
        // Flattening each quarter arc (7.85 mm) to chords within the
        // tolerance adds up to that much area per mm of arc.
        let want = (4.0 - std::f64::consts::PI) * 25.0;
        let arcs_mm = 4.0 * std::f64::consts::FRAC_PI_2 * 5.0;
        assert_approx_eq!(area_mm2(&left), want, TOL * arcs_mm);
    }

    /// #695: a regular 12-gon, circumradius 17 mm, and a 3.175 mm end
    /// mill. The mill leaves a cusp 0.056 mm deep at each corner, between
    /// the corner and its reach's round. The booleans join the cusps by
    /// hairline strips along the edges, where the reach meets them, into
    /// four pieces each under the tolerance times its perimeter, so
    /// [`left_by`] drops them all as noise. [`left_wide_by`] keeps each
    /// cusp: the middle of each, on the corner's bisector halfway from the
    /// corner to the round, lies in one of its pieces, and every piece lies
    /// in the region and outside the reach.
    #[test]
    fn left_wide_by_keeps_cusps_joined_by_hairlines() {
        let corners: Vec<Point> = (0..12)
            .map(|k| {
                let a = 0.1 + std::f64::consts::TAU * f64::from(k) / 12.0;
                Point::new(31.3 + 17.0 * a.cos(), 64.7 + 17.0 * a.sin())
            })
            .collect();
        let vertices = corners
            .iter()
            .map(|c| dc_geometry::Vertex::line(c.x, c.y))
            .collect();
        let region = single_region(Contour::new(Polyline::new(vertices, true)).unwrap()).unwrap();
        let reference = Reference {
            radius_mm: 3.175 / 2.0,
            stock_to_leave_mm: 0.0,
        };
        assert!(
            left_by(&region, 0.0, &[reference], TOL).is_empty(),
            "the cusps are noise to left_by"
        );
        let left = left_wide_by(&region, &[reference], TOL);
        // The round is `R / sin(θ/2) − R` from the corner along the
        // bisector, θ the corner's 150°.
        let half_angle = (150.0_f64 / 2.0).to_radians();
        let depth_mm = reference.radius_mm / half_angle.sin() - reference.radius_mm;
        let centre = Point::new(31.3, 64.7);
        for c in &corners {
            let to_centre = Point::new(centre.x - c.x, centre.y - c.y);
            let n = to_centre.x.hypot(to_centre.y);
            let q = Point::new(
                c.x + to_centre.x / n * depth_mm / 2.0,
                c.y + to_centre.y / n * depth_mm / 2.0,
            );
            assert!(
                left.iter().any(|piece| piece.contains_point(q)),
                "the cusp at {c:?} is not left (its middle {q:?})"
            );
        }
        let reached = reachable(&region, reference, TOL);
        let outside = difference(&left, std::slice::from_ref(&region), TOL);
        assert!(area_mm2(&outside) < 1e-6, "{}", area_mm2(&outside));
        let over = intersection(&left, &reached, TOL);
        assert!(area_mm2(&over) < 1e-6, "{}", area_mm2(&over));
    }

    /// A ring whose tool only grazes the leftover is in air; one that
    /// reaches into it, or runs inside it, is not.
    #[test]
    fn in_air_needs_a_radius_of_clearance() {
        let left = [rect(0.0, 0.0, 10.0, 10.0)];
        let around = |gap_mm: f64| {
            Contour::new(Polyline::rect(
                Point::new(-gap_mm, -gap_mm),
                10.0 + 2.0 * gap_mm,
                10.0 + 2.0 * gap_mm,
            ))
            .unwrap()
        };
        assert!(in_air(&around(2.0), &left, 2.0, TOL));
        assert!(in_air(&around(2.0 - TOL / 2.0), &left, 2.0, TOL));
        assert!(!in_air(&around(1.5), &left, 2.0, TOL));
        let inside = Contour::new(Polyline::rect(Point::new(4.0, 4.0), 2.0, 2.0)).unwrap();
        assert!(!in_air(&inside, &left, 2.0, TOL));
        assert!(!in_air(&around(2.0), &left, TOL, TOL));
    }

    /// With a stock to leave the reference leaves a band of that width too:
    /// one ring-shaped piece.
    #[test]
    fn reference_stock_to_leave_leaves_a_band() {
        let region = rect(0.0, 0.0, 100.0, 50.0);
        let reference = Reference {
            radius_mm: 5.0,
            stock_to_leave_mm: 0.5,
        };
        let left = left_by(&region, 0.0, &[reference], TOL);
        assert_eq!(left.len(), 1, "{left:?}");
        assert_eq!(left[0].holes().len(), 1);
        // The band plus the corners beyond it.
        let band = 5000.0 - 99.0 * 49.0;
        assert!(area_mm2(&left) > band, "{}", area_mm2(&left));
        // At the same stock to leave as the reference only the corners are left.
        let left = left_by(&region, 0.5, &[reference], TOL);
        assert_eq!(left.len(), 4, "{left:?}");
    }

    /// #493: a C-shaped tool-centre region, a 20 mm square wall 4 mm thick
    /// from (10, 10) with a mouth 1 mm wide in its right side, grown by
    /// 1.5 mm closes over its mouth. The bay inside it, the 12 mm square
    /// less 1.5 mm from its walls, is a hole of the reach: a tool whose
    /// centre stays in the C never comes within its radius of the bay's
    /// middle. The reach still runs 1.5 mm into the bay from its walls.
    /// Before #493 `offset`'s loop round the bay was a region of its own,
    /// so the bay was counted reached.
    #[test]
    fn grown_reach_excludes_a_closed_bay() {
        let points = [
            (10.0, 10.0),
            (30.0, 10.0),
            (30.0, 19.5),
            (26.0, 19.5),
            (26.0, 14.0),
            (14.0, 14.0),
            (14.0, 26.0),
            (26.0, 26.0),
            (26.0, 20.5),
            (30.0, 20.5),
            (30.0, 30.0),
            (10.0, 30.0),
        ];
        let vertices = points
            .iter()
            .map(|&(x, y)| dc_geometry::Vertex::line(x, y))
            .collect();
        let c = single_region(Contour::new(Polyline::new(vertices, true)).unwrap()).unwrap();
        let grown = grow_region(&c, 1.5, TOL);
        let reached = |q: Point| grown.iter().any(|r| r.contains_point(q));
        for q in [
            Point::new(20.0, 20.0),
            Point::new(15.6, 20.0),
            Point::new(24.4, 24.4),
        ] {
            assert!(!reached(q), "the bay at {q:?} is counted reached");
        }
        for q in [Point::new(15.4, 20.0), Point::new(20.0, 24.6)] {
            assert!(reached(q), "{q:?}, 1.4 mm from the C, is not reached");
        }
        assert_eq!(grown.len(), 1, "{grown:?}");
        assert_eq!(grown[0].holes().len(), 1, "the bay is one hole");
        // The bay: the 9 mm square, its corners by the mouth notched by the
        // round joins about the mouth's corners (a sliver under 0.03 mm²).
        assert_approx_eq!(grown[0].holes()[0].signed_area_mm2().abs(), 81.0, 0.05);
    }
}
