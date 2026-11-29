// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/arcReconstruction.ts

//! Arcs kept through a boolean: PureCutCNC's segment-preserving boolean
//! reconstruction (`buildSegmentAnnotations`,
//! `clipperContourToProfilePreserving`). i_overlay clips polygons, so the
//! inputs' arcs go in as chords ([`crate::boolean()`]); every chord vertex
//! is noted with the arc it was sampled from, keyed by the grid point
//! i_overlay snaps it to, and after the clip each run of output edges
//! that lies along one source arc's chords becomes that arc again, from
//! the run's first vertex to its last.
//!
//! Changed from upstream:
//!
//! - Upstream notes vertices and groups runs of noted vertices; an
//!   intersection point is not noted, so a short chord is left between
//!   it and the arc. Here edges are noted instead: an output edge
//!   belongs to an arc when both its ends lie on one of that arc's
//!   chords. An intersection point then starts or ends its arc itself,
//!   and no chord is left over.
//! - i_overlay crosses chords, so a crossing can be off the true curves
//!   by the tolerance, more where they cross at a shallow angle. Where
//!   a run with an arc meets the next run, the vertex is moved onto the
//!   two curves' true crossing (the next run's circle, or the line its
//!   edge lies on) when that is near and unambiguous
//!   (`ArcSources::meeting`), so the arcs keep their source centre and
//!   radius exactly. Upstream leaves the crossing where Clipper put it.
//! - Upstream keeps the source arc's centre and takes the direction from
//!   the first chord. A polyline here holds an arc as a bulge between
//!   its two ends, so the bulge is tan(θ/4) of the sweep about the source
//!   centre, θ the signed sum of the run's chord angles: positive is
//!   counter-clockwise (Y-up, ADR-0001), whichever way the output runs
//!   along the source. Upstream is Y-down and stores a clockwise flag;
//!   nothing of its sign rule is carried over.
//! - A run's ends must lie within the flatten tolerance of the source
//!   circle (upstream allows 2 % of the radius), and a rebuilt contour
//!   that touches itself ([`Contour::new`]) or whose area strays from the
//!   chords' by more than the tolerance times its length is left as
//!   chords, as the boolean gave it.
//! - Béziers are not ported: a DreamCarve polyline has none.

use crate::contour::Contour;
use crate::distance::distance_to_segment;
use crate::point::{EPS_MM, Point};
use crate::polyline::{Arc, Polyline, Segment, Vertex};
use i_overlay::i_float::adapter::FloatPointAdapter;
use i_overlay::i_shape::base::data::Shapes;
use std::collections::HashMap;

/// A flattened input contour: each vertex, and the index into
/// [`ArcSources::arcs`] of the arc whose chord starts there (`None` on a
/// line).
type Ring = Vec<(Point, Option<usize>)>;

/// How far a crossing may move onto the curves' true crossing, in flatten
/// tolerances (`ArcSources::meeting`). Dimensionless.
const MEETING_REACH: f64 = 10.0;

/// An i_overlay grid point, as the bits of its coordinates.
type GridKey = (u64, u64);

/// The source arcs of a boolean's flattened inputs, and where their
/// chords are: upstream's annotation map.
pub(crate) struct ArcSources {
    rings: Vec<Ring>,
    arcs: Vec<Arc>,
    /// For each grid point an input vertex snaps to, the ring and the
    /// position in it of every input vertex there.
    at: HashMap<GridKey, Vec<(usize, usize)>>,
    /// How far an output vertex may be from the chord it lies on, mm:
    /// i_overlay's grid step, a few times over, or [`EPS_MM`].
    on_chord_mm: f64,
    tolerance_mm: f64,
}

impl ArcSources {
    /// The arcs of `regions`' contours, flattened as [`crate::boolean()`]
    /// flattens them: per region its outer, then its holes, each within
    /// `tolerance_mm`. Returns the rings as i_overlay takes them too, so
    /// the clip is run on exactly the points noted here.
    pub(crate) fn flatten(
        sides: [&[crate::region::Region]; 2],
        tolerance_mm: f64,
    ) -> (Self, [Shapes<[f64; 2]>; 2]) {
        let mut arcs: Vec<Arc> = Vec::new();
        let mut rings: Vec<Ring> = Vec::new();
        let mut shapes: [Shapes<[f64; 2]>; 2] = [Vec::new(), Vec::new()];
        for (side, out) in sides.iter().zip(shapes.iter_mut()) {
            for region in *side {
                let mut shape = Vec::new();
                for contour in std::iter::once(region.outer()).chain(region.holes()) {
                    let mut ring: Ring = Vec::new();
                    // The arc a source segment index was given, while in
                    // this contour.
                    let mut last: Option<(usize, usize)> = None;
                    for (p, source) in contour.polyline().flattened_with_sources(tolerance_mm) {
                        let id = source.map(|(segment, arc)| match last {
                            Some((s, id)) if s == segment => id,
                            _ => {
                                arcs.push(arc);
                                let id = arcs.len() - 1;
                                last = Some((segment, id));
                                id
                            }
                        });
                        ring.push((p, id));
                    }
                    shape.push(ring.iter().map(|(p, _)| [p.x, p.y]).collect());
                    rings.push(ring);
                }
                out.push(shape);
            }
        }
        // The grid i_overlay snaps to: the adapter `FloatOverlay`
        // makes from these same points (`from_subj_and_clip`).
        let [subject, clip] = &shapes;
        let adapter = FloatPointAdapter::<[f64; 2], i32>::with_iter_conservative(
            subject.iter().chain(clip).flatten().flatten(),
        );
        let mut at: HashMap<GridKey, Vec<(usize, usize)>> = HashMap::new();
        for (r, ring) in rings.iter().enumerate() {
            for (k, (p, _)) in ring.iter().enumerate() {
                if let Ok(snapped) = adapter.try_snap_to_grid(&[p.x, p.y]) {
                    at.entry(key(snapped)).or_default().push((r, k));
                }
            }
        }
        let sources = Self {
            rings,
            arcs,
            at,
            on_chord_mm: EPS_MM.max(4.0 * adapter.inv_scale()),
            tolerance_mm,
        };
        (sources, shapes)
    }

    /// `ring` (an output ring of the clip, closed, its spikes gone) with
    /// each run of edges along one source arc's chords made that arc
    /// again, as a contour; `None` when it has no such run, or the
    /// contour so rebuilt is no good (module docs), and the chords stand.
    pub(crate) fn rebuild(&self, ring: &[Vertex]) -> Option<Contour> {
        let points: Vec<Point> = ring.iter().map(|v| v.point()).collect();
        let n = points.len();
        if n < 3 {
            return None;
        }
        let mut edges: Vec<(Point, Option<usize>)> = points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .map(|(&p, &q)| (p, self.arc_along(p, q)))
            .collect();
        if edges.iter().all(|(_, arc)| arc.is_none()) {
            return None;
        }
        // Start where one run ends and the next begins, so no run is cut
        // in two by where i_overlay started the ring. A ring that is all
        // one arc's chords cannot close as an arc; it stays as chords.
        let start = (0..n).find(|&i| {
            let before = edges.get((i + n - 1) % n).map(|e| e.1);
            edges.get(i).map(|e| e.1) != before
        })?;
        edges.rotate_left(start);
        let end_of = |i: usize| edges.get((i + 1) % n).map_or(Point::default(), |e| e.0);

        // The runs, each with its vertices from first to last (the next
        // run's first) and its source arc, if any.
        let mut runs: Vec<Run> = Vec::new();
        let mut i = 0;
        for run in edges.chunk_by(|a, b| a.1 == b.1) {
            let mut points: Vec<Point> = run.iter().map(|e| e.0).collect();
            points.push(end_of(i + run.len() - 1));
            let arc = run
                .first()
                .and_then(|e| e.1)
                .and_then(|arc| self.arcs.get(arc))
                .copied();
            runs.push(Run { points, arc });
            i += run.len();
        }
        // Each crossing onto the curves it is the crossing of.
        let m = runs.len();
        for k in 0..m {
            let next = (k + 1) % m;
            let (Some(before), Some(after)) = (runs.get(k), runs.get(next)) else {
                continue;
            };
            if let Some(at) = self.meeting(before, after) {
                if let Some(last) = runs.get_mut(k).and_then(|r| r.points.last_mut()) {
                    *last = at;
                }
                if let Some(first) = runs.get_mut(next).and_then(|r| r.points.first_mut()) {
                    *first = at;
                }
            }
        }

        let mut vertices = Vec::with_capacity(n);
        for run in &runs {
            let bulge = run.arc.and_then(|arc| self.bulge_along(arc, &run.points));
            match (bulge, run.points.first()) {
                (Some(bulge), Some(p)) => vertices.push(Vertex::new(p.x, p.y, bulge)),
                _ => vertices.extend(
                    run.points
                        .iter()
                        .take(run.points.len().saturating_sub(1))
                        .map(|p| Vertex::line(p.x, p.y)),
                ),
            }
        }
        let chords = Polyline::new(ring.to_vec(), true);
        let contour = Contour::new(Polyline::new(vertices, true)).ok()?;
        let slack_mm2 = self.tolerance_mm * chords.length_mm() + EPS_MM;
        ((contour.signed_area_mm2().abs() - chords.signed_area_mm2().abs()).abs() <= slack_mm2)
            .then_some(contour)
    }

    /// The source arc whose chord the output edge `p`→`q` lies along:
    /// one of the input edges at either end, both ends on it.
    fn arc_along(&self, p: Point, q: Point) -> Option<usize> {
        let near = |at: Point| self.at.get(&key([at.x, at.y])).into_iter().flatten();
        near(p).chain(near(q)).find_map(|&(r, k)| {
            let ring = self.rings.get(r)?;
            let len = ring.len();
            [k, (k + len - 1) % len].into_iter().find_map(|j| {
                let (start, arc) = *ring.get(j)?;
                let (end, _) = *ring.get((j + 1) % len)?;
                let chord = Segment {
                    start,
                    end,
                    bulge: 0.0,
                };
                let on = |at: Point| distance_to_segment(chord, at) <= self.on_chord_mm;
                arc.filter(|_| on(p) && on(q))
            })
        })
    }

    /// Where the curves of `before` and `after`, two runs that meet at
    /// `before`'s last vertex, truly cross: i_overlay crossed their
    /// chords, which lie within the tolerance of an arc, so the vertex
    /// can be that far off it. A run with no arc is taken as the line
    /// through its edge at the meeting. `None` when neither run is an
    /// arc, the arcs are on one circle (a source vertex between them), or
    /// no crossing lies within the tolerance of the vertex; it stays.
    fn meeting(&self, before: &Run, after: &Run) -> Option<Point> {
        let at = *before.points.last()?;
        let curve = |run: &Run, end: Point| match run.arc {
            Some(arc) => Some(Curve::Circle(arc.centre, arc.radius_mm)),
            None => Some(Curve::Line(at, end)),
        };
        let neighbour_before = *before.points.iter().rev().nth(1)?;
        let neighbour_after = *after.points.get(1)?;
        let candidates = match (
            curve(before, neighbour_before)?,
            curve(after, neighbour_after)?,
        ) {
            (Curve::Line(..), Curve::Line(..)) => return None,
            (Curve::Circle(c, r), Curve::Line(a, b)) | (Curve::Line(a, b), Curve::Circle(c, r)) => {
                circle_line(c, r, a, b)
            }
            (Curve::Circle(c1, r1), Curve::Circle(c2, r2)) => circle_circle(c1, r1, c2, r2),
        };
        // Two chords each within the tolerance of their curve cross
        // within about tolerance / sin(angle) of the curves' crossing;
        // MEETING_REACH tolerances admits curves crossing at more than
        // some 6°. Shallower, or with the curves' other crossing within
        // three reaches (nearly touching curves), the vertex stays where
        // i_overlay put it, as the flattened boolean has it.
        let reach_mm = MEETING_REACH * self.tolerance_mm + self.on_chord_mm;
        let mut near: Vec<(f64, Point)> = candidates
            .into_iter()
            .map(|p| (p.distance_to(at), p))
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        match near.as_slice() {
            [(d, p), ..] if *d <= reach_mm => {
                let unambiguous = near.get(1).is_none_or(|(d2, _)| *d2 > 3.0 * reach_mm);
                unambiguous.then_some(*p)
            }
            _ => None,
        }
    }

    /// The bulge of the arc about `arc`'s centre through `points`, a run
    /// of output vertices along its chords, from the first to the last;
    /// `None` when an end is off the source circle by more than the
    /// tolerance, or the run sweeps nothing or a whole turn.
    fn bulge_along(&self, arc: Arc, points: &[Point]) -> Option<f64> {
        let (first, last) = (points.first()?, points.last()?);
        let slack_mm = self.tolerance_mm + self.on_chord_mm;
        let off = |p: &Point| (p.distance_to(arc.centre) - arc.radius_mm).abs();
        if off(first) > slack_mm || off(last) > slack_mm {
            return None;
        }
        // Each chord turns less than a half turn about the centre, so
        // the sum of their signed angles is the sweep, either way round.
        let sweep_rad: f64 = points
            .windows(2)
            .filter_map(|w| match w {
                [a, b] => {
                    let (u, v) = (*a - arc.centre, *b - arc.centre);
                    Some(u.cross(v).atan2(u.dot(v)))
                }
                _ => None,
            })
            .sum();
        let whole_turn = std::f64::consts::TAU - 1e-9;
        (sweep_rad.is_finite() && sweep_rad.abs() > 0.0 && sweep_rad.abs() < whole_turn)
            .then(|| (sweep_rad / 4.0).tan())
    }
}

/// A run of an output ring's edges: its vertices, first to last, and the
/// source arc it lies along (`None`: lines, or chords not traced back).
struct Run {
    points: Vec<Point>,
    arc: Option<Arc>,
}

/// A run's curve where it meets the next: a circle (centre, radius mm),
/// or the line through two points.
#[derive(Clone, Copy)]
enum Curve {
    Circle(Point, f64),
    Line(Point, Point),
}

/// Where the circle about `c` of radius `r_mm` crosses the line through
/// `a` and `b`: none for a line of no length; where it misses the circle,
/// the point of the line nearest it (the caller keeps only points near
/// its vertex).
fn circle_line(c: Point, r_mm: f64, a: Point, b: Point) -> Vec<Point> {
    let Some(dir) = (b - a).normalized() else {
        return Vec::new();
    };
    let foot = a + dir * (c - a).dot(dir);
    let half_mm = (r_mm * r_mm - (c - foot).dot(c - foot)).max(0.0).sqrt();
    vec![foot + dir * -half_mm, foot + dir * half_mm]
}

/// Where the circles about `c1` and `c2` of radii `r1_mm` and `r2_mm`
/// cross: none for circles about one centre; where they miss, the point
/// on the line of centres between them.
fn circle_circle(c1: Point, r1_mm: f64, c2: Point, r2_mm: f64) -> Vec<Point> {
    let d_mm = c1.distance_to(c2);
    let Some(u) = (c2 - c1).normalized().filter(|_| d_mm > EPS_MM) else {
        return Vec::new();
    };
    let along_mm = (r1_mm * r1_mm - r2_mm * r2_mm + d_mm * d_mm) / (2.0 * d_mm);
    let half_mm = (r1_mm * r1_mm - along_mm * along_mm).max(0.0).sqrt();
    let base = c1 + u * along_mm;
    vec![base + u.perp() * -half_mm, base + u.perp() * half_mm]
}

/// The grid key of `p`, a point i_overlay put out or one snapped to its
/// grid: the bits of its coordinates, negative zero taken as zero.
fn key(p: [f64; 2]) -> GridKey {
    ((p[0] + 0.0).to_bits(), (p[1] + 0.0).to_bits())
}
