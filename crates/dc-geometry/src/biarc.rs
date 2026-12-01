// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Smooth curves as tangent arcs (biarcs), within a tolerance
//! (`docs/specs/phase-5/design.md`, "Algorithms → Shape outlines",
//! Ellipse; `docs/specs/phase-1/design.md`, "Algorithms → SVG import";
//! after the maintainer's reports of 2026-11-30 and 2026-12-01: welded
//! ovals were a run of short segments, and an oval imported from SVG or
//! DXF should be arcs as a drawn one is).
//!
//! A curve is followed between two parameters by a **biarc**: two arcs
//! that leave the first point along the curve's tangent there, meet
//! tangent to each other, and reach the second point along the curve's
//! tangent there, with equal tangent lengths. Where a biarc strays from
//! the curve by more than the tolerance, the parameter range is halved
//! and each half fitted, up to a depth. Consecutive biarcs share a point
//! and its tangent, so the arcs meet tangent all along a smooth curve: no
//! corner is made where the curve has none. A curve that is not smooth
//! is fitted piece by piece, each piece's tangents read from its own
//! side, so a corner of the source (a cusp, a kink between two Béziers)
//! stays a corner.
//!
//! Not PureCutCNC's, which flattens every curve. The biarc with equal
//! tangent lengths is the classic construction (Bolton 1975; Meek and
//! Walton, "Approximating smooth planar curves by arc splines", 1995),
//! written here from its geometry.

use crate::distance::distance_to_segment;
use crate::point::{EPS_MM, Point, Vec2};
use crate::polyline::{Segment, Vertex};

/// How far, as a fraction of the tolerance, a curve measured by sampling
/// may stray from its arcs: samples see most of the gap between two
/// smooth curves, not all of it, so the rest is held in reserve.
const SAMPLED_SAFETY: f64 = 0.9;

/// Points along a piece of the curve, twice this many intervals, where
/// it is measured against its biarc, the two ends among them.
const CURVE_SAMPLES: u32 = 16;

/// Points along each arc where it is measured against the curve.
const ARC_SAMPLES: u32 = 16;

/// Golden-section steps that bring an arc's point onto the curve: the
/// bracket shrinks to 0.618^24 of two samples' spacing, far below the
/// tolerance.
const GOLDEN_STEPS: u32 = 24;

/// Bulges smaller than this are a straight line: the arc's sagitta on a
/// 6 m chord is under a nanometre.
const STRAIGHT_BULGE: f64 = 1e-12;

/// How far along a piece its direction is read where the curve's own
/// derivative is zero (a cusp, a retracted Bézier handle), as a fraction
/// of the piece.
const SECANT_FRACTION: f64 = 1e-6;

/// A curve the fitter follows, smooth (its tangent continuous) over the
/// parameter range it is asked to fit, in millimetres.
pub trait SmoothCurve {
    /// The point at parameter `t`.
    fn point(&self, t: f64) -> Point;

    /// The direction of travel (increasing `t`) at `t`, of any length:
    /// read just ahead of `t` when `ahead`, else just behind it, which a
    /// curve smooth at `t` gives alike. `None` where the curve stops (its
    /// derivative zero); the fitter then reads the direction from a
    /// point a hair along.
    fn direction(&self, t: f64, ahead: bool) -> Option<Vec2>;

    /// How far `p`, a hair off the curve, is from it, mm, when the curve
    /// can say exactly; `None` (the default) has the fitter measure by
    /// sampling the curve and the arcs against each other.
    fn gap_mm(&self, _p: Point) -> Option<f64> {
        None
    }
}

/// How closely, and how finely at most, a curve is fitted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArcFit {
    /// The furthest an arc may stray from the curve, mm.
    pub tolerance_mm: f64,
    /// How many times a parameter range is halved at most: at most
    /// `2^max_depth` biarcs, twice as many arcs, per range.
    pub max_depth: u32,
}

/// The depth importers fit to: 2¹⁶ biarcs per Bézier or knot span at
/// most, which only a cusp hidden inside one comes near (its pieces then
/// shrink about it to well inside the tolerance).
pub const IMPORT_MAX_DEPTH: u32 = 16;

/// Fits arcs to `curve` from parameter `from` to `to` (`from < to`) and
/// appends them to `out`: each arc as the vertex it starts at, its bulge
/// the arc's; the point at `to` is not appended. Each arc is within
/// `fit.tolerance_mm` of the curve, but where `fit.max_depth` runs out
/// first: there a curve measured by sampling takes the closer of the
/// biarc and the chord, one that measures exactly the biarc.
/// Returns `false`, `out` then partly filled, as soon as `out` would hold
/// more than `limit` vertices.
pub fn fit_arcs<C: SmoothCurve + ?Sized>(
    curve: &C,
    from: f64,
    to: f64,
    fit: ArcFit,
    limit: usize,
    out: &mut Vec<Vertex>,
) -> bool {
    Fitter {
        curve,
        fit,
        limit,
        out,
    }
    .piece(from, to, fit.max_depth)
}

/// One fit in progress.
struct Fitter<'a, C: ?Sized> {
    curve: &'a C,
    fit: ArcFit,
    limit: usize,
    out: &'a mut Vec<Vertex>,
}

impl<C: SmoothCurve + ?Sized> Fitter<'_, C> {
    /// The direction of travel at `t`, the end of a piece reaching to
    /// `other`, as a unit vector: the curve's own, or where it stops, the
    /// way to a point a hair along the piece.
    fn tangent(&self, t: f64, other: f64) -> Option<Vec2> {
        let ahead = other > t;
        if let Some(direction) = self.curve.direction(t, ahead).and_then(unit) {
            return Some(direction);
        }
        let near = self.curve.point(t + (other - t) * SECANT_FRACTION);
        let here = self.curve.point(t);
        unit(if ahead { near - here } else { here - near })
    }

    /// Fits `t0..t1` with `depth` halvings left.
    fn piece(&mut self, t0: f64, t1: f64, depth: u32) -> bool {
        let (p0, p1) = (self.curve.point(t0), self.curve.point(t1));
        let pair = self
            .tangent(t0, t1)
            .zip(self.tangent(t1, t0))
            .and_then(|(d0, d1)| biarc(p0, d0, p1, d1));
        let tolerance = self.fit.tolerance_mm;
        let fits = pair.is_some_and(|pair| self.fits(t0, t1, &pair, tolerance));
        if fits || depth == 0 {
            if self.out.len() + 2 > self.limit {
                return false;
            }
            match pair {
                Some(pair)
                    if fits
                        || self.curve.gap_mm(p0).is_some()
                        || !self.chord_is_closer(t0, t1, &pair) =>
                {
                    for segment in pair {
                        self.out
                            .push(Vertex::new(segment.start.x, segment.start.y, segment.bulge));
                    }
                }
                _ => self.out.push(Vertex::line(p0.x, p0.y)),
            }
            return true;
        }
        let middle = f64::midpoint(t0, t1);
        self.piece(t0, middle, depth - 1) && self.piece(middle, t1, depth - 1)
    }

    /// Whether `pair`, the biarc over `t0..t1`, is within `tolerance_mm`
    /// of the curve: measured at its arcs' points against the curve where
    /// the curve says its gap, else by sampling both against each other.
    fn fits(&self, t0: f64, t1: f64, pair: &[Segment; 2], tolerance_mm: f64) -> bool {
        if self.curve.gap_mm(pair[0].start).is_none() {
            return self.sampled_gap_mm(t0, t1, pair) <= tolerance_mm * SAMPLED_SAFETY;
        }
        pair.iter().all(|segment| {
            let length = segment.length_mm();
            let strays = (1..ARC_SAMPLES)
                .filter_map(|k| {
                    let s = length * f64::from(k) / f64::from(ARC_SAMPLES);
                    segment.point_at(s).and_then(|(p, _)| self.curve.gap_mm(p))
                })
                .fold(0.0, f64::max);
            strays <= tolerance_mm
        })
    }

    /// The largest gap seen between the curve over `t0..t1` and `pair`:
    /// from the curve's points to the arcs, and from the arcs' points to
    /// the curve, each found near the nearest of the curve's points and
    /// brought onto it by a golden-section search on the parameter.
    fn sampled_gap_mm(&self, t0: f64, t1: f64, pair: &[Segment]) -> f64 {
        let steps = 2 * CURVE_SAMPLES;
        let param = |k: u32| t0 + (t1 - t0) * f64::from(k) / f64::from(steps);
        let points: Vec<(f64, Point)> = (0..=steps)
            .map(|k| (param(k), self.curve.point(param(k))))
            .collect();
        let to_arcs = |p: Point| {
            pair.iter()
                .map(|segment| distance_to_segment(*segment, p))
                .fold(f64::INFINITY, f64::min)
        };
        let mut gap: f64 = points.iter().map(|&(_, p)| to_arcs(p)).fold(0.0, f64::max);
        let step = (t1 - t0) / f64::from(steps);
        for segment in pair {
            let length = segment.length_mm();
            for k in 1..ARC_SAMPLES {
                let s = length * f64::from(k) / f64::from(ARC_SAMPLES);
                let Some((p, _)) = segment.point_at(s) else {
                    continue;
                };
                let nearest = points
                    .iter()
                    .min_by(|a, b| a.1.distance_to(p).total_cmp(&b.1.distance_to(p)))
                    .map_or(t0, |&(t, _)| t);
                let lo = (nearest - step).max(t0);
                let hi = (nearest + step).min(t1);
                gap = gap.max(self.nearest_mm(p, lo, hi));
            }
        }
        gap
    }

    /// How far `p` is from the curve over `lo..hi`, mm: a golden-section
    /// search for the nearest point, the curve being near a straight line
    /// or an arc that short.
    fn nearest_mm(&self, p: Point, lo: f64, hi: f64) -> f64 {
        const RATIO: f64 = 0.618_033_988_749_894_8;
        let distance = |t: f64| self.curve.point(t).distance_to(p);
        let (mut lo, mut hi) = (lo, hi);
        let mut best = distance(lo).min(distance(hi));
        for _ in 0..GOLDEN_STEPS {
            let a = hi - RATIO * (hi - lo);
            let b = lo + RATIO * (hi - lo);
            let (da, db) = (distance(a), distance(b));
            best = best.min(da).min(db);
            if da < db {
                hi = b;
            } else {
                lo = a;
            }
        }
        best
    }

    /// Whether the straight chord over `t0..t1` is nearer the curve than
    /// `pair`: what a piece the depth ran out on is drawn with.
    fn chord_is_closer(&self, t0: f64, t1: f64, pair: &[Segment; 2]) -> bool {
        let chord = Segment {
            start: self.curve.point(t0),
            end: self.curve.point(t1),
            bulge: 0.0,
        };
        self.sampled_gap_mm(t0, t1, &[chord]) < self.sampled_gap_mm(t0, t1, pair)
    }
}

/// The two arcs from `p0` to `p1` that leave `p0` along unit `t0` and
/// reach `p1` along unit `t1`, with equal tangent lengths `d`: the first
/// ends at the middle of `p0 + d·t0` and `p1 − d·t1`, where the two meet
/// tangent. `None` when they do not exist (the ends together, or the
/// tangents turned back on the chord).
#[must_use]
pub fn biarc(p0: Point, t0: Vec2, p1: Point, t1: Vec2) -> Option<[Segment; 2]> {
    let v = p1 - p0;
    let along = v.dot(t0) + v.dot(t1);
    let opening = 1.0 - t0.dot(t1);
    // `2(1 − t0·t1)d² + 2(v·(t0 + t1))d − v·v = 0`, so that the two
    // tangent points are `2d` apart; the root above 0, written so that
    // tangents nearly in line do not divide by nearly nothing.
    let denominator = along + (along * along + 2.0 * opening * v.dot(v)).sqrt();
    if denominator.is_nan() || denominator <= 0.0 {
        return None;
    }
    let d = v.dot(v) / denominator;
    let (q0, q1) = (p0 + t0 * d, p1 + t1 * -d);
    let join = Point::new(f64::midpoint(q0.x, q1.x), f64::midpoint(q0.y, q1.y));
    // An arc's bulge is tan(θ/4) of its sweep θ, twice the turn from its
    // tangent at either end to its chord.
    let to_join = join - p0;
    let first = (t0.cross(to_join).atan2(t0.dot(to_join)) / 2.0).tan();
    let from_join = p1 - join;
    let second = (from_join.cross(t1).atan2(from_join.dot(t1)) / 2.0).tan();
    Some([
        Segment {
            start: p0,
            end: join,
            bulge: first,
        },
        Segment {
            start: join,
            end: p1,
            bulge: second,
        },
    ])
}

/// `vertices`, the pieces of an open run ending at `end`, with each run
/// of straight pieces in line made one line and pieces shorter than
/// [`EPS_MM`] dropped: a straight Bézier fits as two lines in line, one
/// line drawn.
#[must_use]
pub fn merged_lines(vertices: Vec<Vertex>, end: Point) -> Vec<Vertex> {
    let mut out: Vec<Vertex> = Vec::with_capacity(vertices.len());
    let ends: Vec<Point> = vertices
        .iter()
        .skip(1)
        .map(|v| v.point())
        .chain(std::iter::once(end))
        .collect();
    for (vertex, next) in vertices.into_iter().zip(ends) {
        let mut vertex = vertex;
        if vertex.bulge.abs() < STRAIGHT_BULGE {
            vertex.bulge = 0.0;
        }
        if vertex.point().distance_to(next) <= EPS_MM {
            continue;
        }
        if let Some(last) = out.last()
            && last.bulge == 0.0
            && vertex.bulge == 0.0
            && in_line(last.point(), vertex.point(), next)
        {
            continue;
        }
        out.push(vertex);
    }
    out
}

/// `v` of length 1, or `None` for no direction.
fn unit(v: Vec2) -> Option<Vec2> {
    let length = v.length();
    (length > 0.0 && length.is_finite()).then(|| Vec2::new(v.x / length, v.y / length))
}

/// Whether `b` lies on the way from `a` to `c`, in line within a
/// nanometre.
fn in_line(a: Point, b: Point, c: Point) -> bool {
    let (ab, bc) = (b - a, c - b);
    let length = (c - a).length();
    length > 0.0 && (ab.cross(bc) / length).abs() <= 1e-9 && ab.dot(bc) > 0.0
}

/// A cubic Bézier in millimetres.
#[derive(Debug, Clone, Copy)]
struct Cubic {
    p0: Point,
    c1: Point,
    c2: Point,
    p3: Point,
}

impl Cubic {
    /// The derivative's coefficients, `B'(t)/3 = a·t² + b·t + c`.
    fn derivative_coefficients(&self) -> (Vec2, Vec2, Vec2) {
        let (p0, c1, c2, p3) = (self.p0, self.c1, self.c2, self.p3);
        let a = Vec2::new(
            -p0.x + 3.0 * c1.x - 3.0 * c2.x + p3.x,
            -p0.y + 3.0 * c1.y - 3.0 * c2.y + p3.y,
        );
        let b = Vec2::new(
            2.0 * (p0.x - 2.0 * c1.x + c2.x),
            2.0 * (p0.y - 2.0 * c1.y + c2.y),
        );
        (a, b, c1 - p0)
    }

    /// The parameters in (0, 1) where the curve stops, its derivative
    /// zero: a cusp, a real corner.
    fn cusps(&self) -> Vec<f64> {
        let (a, b, c) = self.derivative_coefficients();
        let scale = [self.c1 - self.p0, self.c2 - self.c1, self.p3 - self.c2]
            .iter()
            .map(|v| v.length())
            .fold(0.0, f64::max);
        let mut out = Vec::new();
        for t in quadratic_roots(a.x, b.x, c.x)
            .into_iter()
            .chain(quadratic_roots(a.y, b.y, c.y))
        {
            let d = a * (t * t) + b * t + c;
            if t > 1e-9 && t < 1.0 - 1e-9 && d.length() <= 1e-9 * scale.max(EPS_MM) {
                out.push(t);
            }
        }
        out
    }
}

/// The real roots of `a·t² + b·t + c` (a line where `a` is nothing).
fn quadratic_roots(a: f64, b: f64, c: f64) -> Vec<f64> {
    let scale = a.abs().max(b.abs()).max(c.abs());
    if scale <= 0.0 {
        return Vec::new();
    }
    if a.abs() <= 1e-12 * scale {
        return if b.abs() <= 1e-12 * scale {
            Vec::new()
        } else {
            vec![-c / b]
        };
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return Vec::new();
    }
    // The root of larger size first, then the other from the product, so
    // neither loses its digits to cancellation.
    let q = -0.5 * (b + disc.sqrt().copysign(b));
    let mut roots = vec![q / a];
    if q.abs() > 0.0 {
        roots.push(c / q);
    }
    roots
}

impl SmoothCurve for Cubic {
    fn point(&self, t: f64) -> Point {
        let u = 1.0 - t;
        let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        Point::new(
            w0 * self.p0.x + w1 * self.c1.x + w2 * self.c2.x + w3 * self.p3.x,
            w0 * self.p0.y + w1 * self.c1.y + w2 * self.c2.y + w3 * self.p3.y,
        )
    }

    fn direction(&self, t: f64, _ahead: bool) -> Option<Vec2> {
        let (a, b, c) = self.derivative_coefficients();
        let d = a * (t * t) + b * t + c;
        let scale = (self.p3 - self.p0)
            .length()
            .max((self.c1 - self.p0).length())
            .max((self.c2 - self.p3).length());
        (d.length() > 1e-12 * scale.max(EPS_MM)).then_some(d)
    }
}

/// A cubic Bézier `p0`, `c1`, `c2`, `p3` (mm) as arcs within
/// `tolerance_mm` that meet tangent where the curve is smooth: split
/// first where it stops (a cusp, kept as a corner) and where it changes
/// the way it turns (an inflection, so an S-bend is two arcs turning
/// opposite ways or more), then fitted ([`fit_arcs`], to
/// [`IMPORT_MAX_DEPTH`]). A straight Bézier is one line. The vertices
/// run from `p0`; `p3` is not among them. `None` past `limit` vertices.
#[must_use]
pub fn cubic_arcs(
    p0: Point,
    c1: Point,
    c2: Point,
    p3: Point,
    tolerance_mm: f64,
    limit: usize,
) -> Option<Vec<Vertex>> {
    let cubic = Cubic { p0, c1, c2, p3 };
    let kurbo_cubic = kurbo::CubicBez::new((p0.x, p0.y), (c1.x, c1.y), (c2.x, c2.y), (p3.x, p3.y));
    let mut splits: Vec<f64> = cubic.cusps();
    splits.extend(
        kurbo_cubic
            .inflections()
            .into_iter()
            .filter(|t| *t > 1e-9 && *t < 1.0 - 1e-9),
    );
    splits.push(0.0);
    splits.push(1.0);
    splits.sort_by(f64::total_cmp);
    splits.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
    let fit = ArcFit {
        tolerance_mm,
        max_depth: IMPORT_MAX_DEPTH,
    };
    let mut out = Vec::new();
    for pair in splits.windows(2) {
        if let [from, to] = pair
            && !fit_arcs(&cubic, *from, *to, fit, limit, &mut out)
        {
            return None;
        }
    }
    Some(merged_lines(out, p3))
}

/// An elliptic arc `P(θ) = centre + u·cos θ + v·sin θ`: any ellipse, and
/// any affine image of one, which is one too.
#[derive(Debug, Clone, Copy)]
struct Elliptic {
    centre: Point,
    u: Vec2,
    v: Vec2,
}

impl SmoothCurve for Elliptic {
    fn point(&self, t: f64) -> Point {
        let (sin, cos) = t.sin_cos();
        self.centre + self.u * cos + self.v * sin
    }

    fn direction(&self, t: f64, _ahead: bool) -> Option<Vec2> {
        let (sin, cos) = t.sin_cos();
        let d = self.u * -sin + self.v * cos;
        (d.length() > 0.0).then_some(d)
    }
}

/// The elliptic arc `centre + u·cos θ + v·sin θ` (mm) for θ from
/// `start_rad` round `sweep_rad` (either sign), as arcs within
/// `tolerance_mm` meeting tangent: an ellipse with `u` and `v` its
/// semi-axes, or any affine image of one (a circle under a stretch,
/// an ellipse under an INSERT's scale), whose `u` and `v` are then
/// conjugate semi-diameters. The sweep is fitted in quarter turns or
/// less. The vertices run from the start; the end is not among them.
/// `None` past `limit` vertices, or for an arc of no size.
#[must_use]
pub fn elliptic_arcs(
    centre: Point,
    u: Vec2,
    v: Vec2,
    start_rad: f64,
    sweep_rad: f64,
    tolerance_mm: f64,
    limit: usize,
) -> Option<Vec<Vertex>> {
    if u.cross(v).abs() <= EPS_MM * EPS_MM || !sweep_rad.is_finite() {
        return None;
    }
    // Run the parameter forwards: a sweep backwards is the same arc with
    // `v` turned round.
    let (v, start, sweep) = if sweep_rad < 0.0 {
        (-v, -start_rad, -sweep_rad)
    } else {
        (v, start_rad, sweep_rad)
    };
    let curve = Elliptic { centre, u, v };
    let quarters = (sweep / std::f64::consts::FRAC_PI_2)
        .ceil()
        .clamp(1.0, 64.0);
    let fit = ArcFit {
        tolerance_mm,
        max_depth: IMPORT_MAX_DEPTH,
    };
    let mut out = Vec::new();
    let mut from = start;
    let mut k = 1.0;
    while k <= quarters {
        let to = start + sweep * k / quarters;
        if !fit_arcs(&curve, from, to, fit, limit, &mut out) {
            return None;
        }
        from = to;
        k += 1.0;
    }
    Some(out)
}

#[cfg(test)]
mod tests;
