// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Rounding and chamfering a corner with an arc on one side or both
//! (`docs/specs/phase-5/functional.md`, capability 93, amended after the
//! maintainer's testing of 2026-11-30): the corners of two welded circles,
//! of a slot meeting a line, of a D. PureCutCNC rounds and chamfers only a
//! corner between two lines (`applyLineCornerFillet`,
//! `applyLineCornerChamfer`, ported in `path::edit`); this is DreamCarve's
//! own.
//!
//! Each side of the corner is read away from it: a line, or an arc with
//! its centre, radius and the way it turns. A fillet of radius `r` has its
//! centre where the two sides, each offset by `r` into the corner, meet:
//! a line offset is a parallel line, an arc's a concentric arc `r` nearer
//! its centre or `r` further from it, as the corner's inside is. Of the
//! meetings, the one whose touching points lie on both sides, nearest the
//! corner, is taken. Each side is cut back to where the fillet touches it,
//! an arc keeping its centre and radius with a shorter sweep, and the
//! fillet joins them, turning the way the corner did. A chamfer of `d`
//! cuts each side back `d` along it, an arc's length, not its chord,
//! and joins the two points straight.

use std::f64::consts::{PI, TAU};

use super::edit::{CornerError, FLAT_CORNER_RAD};
use super::{Path, PathNode, Span};
use crate::point::{EPS_MM, Point, Vec2};
use crate::polyline::Segment;

/// How far inside a side a fillet or chamfer must end, mm: a side is
/// never cut back to nothing.
const MARGIN_MM: f64 = EPS_MM;

/// Bisection steps for the largest fillet that fits: far below a micron.
const LARGEST_STEPS: u32 = 60;

/// One side of a corner, read away from it.
#[derive(Debug, Clone, Copy)]
enum Side {
    /// A line: its direction away from the corner and its length.
    Line { dir: Vec2, length_mm: f64 },
    /// An arc: its centre and radius, whether it turns counter-clockwise
    /// as it leaves the corner, and how far it turns, radians.
    Arc {
        centre: Point,
        radius_mm: f64,
        ccw: bool,
        sweep_rad: f64,
    },
}

/// A curve a side is offset to: a line through a point, or a circle.
#[derive(Debug, Clone, Copy)]
enum Offset {
    Line { through: Point, dir: Vec2 },
    Circle { centre: Point, radius_mm: f64 },
}

impl Side {
    /// The side from the corner `at` to `end`, by a span of `bulge`
    /// (positive counter-clockwise) as it is read from the corner.
    fn new(at: Point, end: Point, bulge: f64) -> Option<Self> {
        let segment = Segment {
            start: at,
            end,
            bulge,
        };
        match segment.arc() {
            Some(arc) => Some(Self::Arc {
                centre: arc.centre,
                radius_mm: arc.radius_mm,
                ccw: arc.sweep_rad > 0.0,
                sweep_rad: arc.sweep_rad.abs(),
            }),
            None => {
                let along = end - at;
                let length_mm = along.length();
                Some(Self::Line {
                    dir: along.normalized()?,
                    length_mm,
                })
            }
        }
    }

    /// Its length, mm: an arc's along the arc.
    fn length_mm(self) -> f64 {
        match self {
            Self::Line { length_mm, .. } => length_mm,
            Self::Arc {
                radius_mm,
                sweep_rad,
                ..
            } => radius_mm * sweep_rad,
        }
    }

    /// Its direction at the corner `at`, away from it.
    fn tangent(self, at: Point) -> Option<Vec2> {
        match self {
            Self::Line { dir, .. } => Some(dir),
            Self::Arc { centre, ccw, .. } => {
                let radial = (at - centre).normalized()?.perp();
                Some(if ccw { radial } else { -radial })
            }
        }
    }

    /// The point `s_mm` along it from the corner `at`.
    fn point(self, at: Point, s_mm: f64) -> Point {
        match self {
            Self::Line { dir, .. } => at + dir * s_mm,
            Self::Arc {
                centre,
                radius_mm,
                ccw,
                ..
            } => {
                let turn = if ccw { s_mm } else { -s_mm } / radius_mm;
                let (sin, cos) = turn.sin_cos();
                let from = at - centre;
                centre + Vec2::new(from.x * cos - from.y * sin, from.x * sin + from.y * cos)
            }
        }
    }

    /// How far along it from the corner `at` the point `p`, on its line or
    /// circle, is, mm; an arc's distance the way it turns, in `[0, 2πR)`.
    fn along_mm(self, at: Point, p: Point) -> f64 {
        match self {
            Self::Line { dir, .. } => (p - at).dot(dir),
            Self::Arc {
                centre,
                radius_mm,
                ccw,
                ..
            } => {
                let from = angle(at - centre);
                let to = angle(p - centre);
                let turned = if ccw { to - from } else { from - to };
                turned.rem_euclid(TAU) * radius_mm
            }
        }
    }

    /// The point of its line or circle nearest `q`.
    fn foot(self, at: Point, q: Point) -> Option<Point> {
        match self {
            Self::Line { dir, .. } => Some(at + dir * (q - at).dot(dir)),
            Self::Arc {
                centre, radius_mm, ..
            } => Some(centre + (q - centre).normalized()? * radius_mm),
        }
    }

    /// It moved `r_mm` towards `inward`, the normal at the corner `at`
    /// that points into the corner; `None` for an arc whose centre is
    /// nearer than that, which turns inside out.
    fn offset(self, at: Point, inward: Vec2, r_mm: f64) -> Option<Offset> {
        match self {
            Self::Line { dir, .. } => Some(Offset::Line {
                through: at + inward * r_mm,
                dir,
            }),
            Self::Arc {
                centre, radius_mm, ..
            } => {
                let towards_centre = inward.dot(centre - at) > 0.0;
                let radius = if towards_centre {
                    radius_mm - r_mm
                } else {
                    radius_mm + r_mm
                };
                (radius > EPS_MM).then_some(Offset::Circle {
                    centre,
                    radius_mm: radius,
                })
            }
        }
    }

    /// The span it is, cut back `s_mm` from the corner, as the path runs:
    /// a line stays a line; an arc keeps its centre and radius, its sweep
    /// shorter, with the sign of `bulge`, the span's own.
    fn trimmed(self, s_mm: f64, bulge: f64) -> Span {
        match self {
            Self::Line { .. } => Span::Line,
            Self::Arc {
                radius_mm,
                sweep_rad,
                ..
            } => Span::Arc {
                bulge: ((sweep_rad - s_mm / radius_mm) / 4.0).tan().copysign(bulge),
            },
        }
    }
}

/// `v`'s angle from +X, radians.
fn angle(v: Vec2) -> f64 {
    v.y.atan2(v.x)
}

/// Where two offset curves meet.
fn meet(a: Offset, b: Offset) -> Vec<Point> {
    match (a, b) {
        (Offset::Line { through: p, dir: d }, Offset::Line { through: q, dir: e }) => {
            let denominator = d.cross(e);
            if denominator.abs() < 1e-12 {
                return Vec::new();
            }
            let t = (q - p).cross(e) / denominator;
            vec![p + d * t]
        }
        (Offset::Line { through, dir }, Offset::Circle { centre, radius_mm })
        | (Offset::Circle { centre, radius_mm }, Offset::Line { through, dir }) => {
            let from = through - centre;
            let b = from.dot(dir);
            let disc = b * b - (from.dot(from) - radius_mm * radius_mm);
            if disc < -EPS_MM {
                return Vec::new();
            }
            let root = disc.max(0.0).sqrt();
            vec![through + dir * (-b - root), through + dir * (-b + root)]
        }
        (
            Offset::Circle {
                centre: c1,
                radius_mm: r1,
            },
            Offset::Circle {
                centre: c2,
                radius_mm: r2,
            },
        ) => {
            let between = c2 - c1;
            let d = between.length();
            if d < EPS_MM || d > r1 + r2 + EPS_MM || d < (r1 - r2).abs() - EPS_MM {
                return Vec::new();
            }
            let Some(e) = between.normalized() else {
                return Vec::new();
            };
            let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
            let h = (r1 * r1 - a * a).max(0.0).sqrt();
            let mid = c1 + e * a;
            vec![mid + e.perp() * h, mid + e.perp() * (-h)]
        }
    }
}

/// The corner at a node, its two sides read away from it.
struct Sides {
    /// The corner.
    at: Point,
    /// The span arriving at it: the node it leaves.
    into: usize,
    /// The arriving span's bulge, and the leaving span's, as the path
    /// runs.
    bulges: (f64, f64),
    /// The side back along the arriving span.
    back: Side,
    /// The side on along the leaving span.
    on: Side,
}

impl Sides {
    /// Its sides' lengths, mm: the arriving side's, then the leaving's.
    fn lengths_mm(&self) -> [f64; 2] {
        [self.back.length_mm(), self.on.length_mm()]
    }

    /// The normals at the corner pointing into it, each side's, and the
    /// way the path turns there: positive to the left.
    fn inward(&self) -> Option<(Vec2, Vec2, f64)> {
        let t1 = self.back.tangent(self.at)?;
        let t2 = self.on.tangent(self.at)?;
        let n1 = if t1.perp().dot(t2) >= 0.0 {
            t1.perp()
        } else {
            -t1.perp()
        };
        let n2 = if t2.perp().dot(t1) >= 0.0 {
            t2.perp()
        } else {
            -t2.perp()
        };
        Some((n1, n2, (-t1).cross(t2)))
    }
}

/// The corner at `node` of `path`, which must have an arc on a side:
/// checked as `Path::fillet` checks one, a curve, an end or a flat corner
/// refused.
fn sides(path: &Path, node: usize) -> Result<Sides, CornerError> {
    let (Some(into), Some(out_of)) = (path.span_into(node), path.span_out_of(node)) else {
        return Err(CornerError::End);
    };
    let (Some(before), Some(at), Some(after)) = (
        path.nodes.get(into),
        path.nodes.get(node),
        path.span_end(out_of),
    ) else {
        return Err(CornerError::End);
    };
    let bulge = |span: Span| match span {
        Span::Line => Ok(0.0),
        Span::Arc { bulge } => Ok(bulge),
        Span::Cubic { .. } => Err(CornerError::OnCurve),
    };
    let (bulge_in, bulge_out) = (bulge(before.span)?, bulge(at.span)?);
    let corner = at.point();
    // Read from the corner, the arriving span runs backwards: its bulge
    // turns the other way.
    let (Some(back), Some(on)) = (
        Side::new(corner, before.point(), -bulge_in),
        Side::new(corner, after.point(), bulge_out),
    ) else {
        return Err(CornerError::Flat);
    };
    let (Some(t1), Some(t2)) = (back.tangent(corner), on.tangent(corner)) else {
        return Err(CornerError::Flat);
    };
    let interior_rad = t1.dot(t2).clamp(-1.0, 1.0).acos();
    if !interior_rad.is_finite()
        || interior_rad <= FLAT_CORNER_RAD
        || (PI - interior_rad).abs() <= FLAT_CORNER_RAD
    {
        return Err(CornerError::Flat);
    }
    Ok(Sides {
        at: corner,
        into,
        bulges: (bulge_in, bulge_out),
        back,
        on,
    })
}

/// Where a fillet of `r_mm` touches each side, and how far along it from
/// the corner, and its centre; `None` when no fillet of that radius
/// touches both within them.
fn touching(sides: &Sides, r_mm: f64) -> Option<(Point, f64, Point, f64, Point)> {
    let (n1, n2, _) = sides.inward()?;
    let at = sides.at;
    let first = sides.back.offset(at, n1, r_mm)?;
    let second = sides.on.offset(at, n2, r_mm)?;
    let [len1, len2] = sides.lengths_mm();
    let within = |s: f64, len: f64| s > MARGIN_MM && s < len - MARGIN_MM;
    meet(first, second)
        .into_iter()
        .filter_map(|centre| {
            let f1 = sides.back.foot(at, centre)?;
            let f2 = sides.on.foot(at, centre)?;
            let s1 = sides.back.along_mm(at, f1);
            let s2 = sides.on.along_mm(at, f2);
            (within(s1, len1) && within(s2, len2)).then_some((f1, s1, f2, s2, centre))
        })
        .min_by(|a, b| (a.1 + a.3).total_cmp(&(b.1 + b.3)))
}

/// The largest size that `fits` up to `from_mm`, which does not.
fn largest(from_mm: f64, fits: impl Fn(f64) -> bool) -> f64 {
    let (mut lo, mut hi) = (0.0, from_mm);
    for _ in 0..LARGEST_STEPS {
        let mid = f64::midpoint(lo, hi);
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// `path` with the corner at `node` replaced by two nodes, `first` and
/// `second`, joined by `join`; the arriving span is `arriving` and the
/// leaving one `leaving`, as the path runs.
fn replaced(
    path: &Path,
    node: usize,
    sides: &Sides,
    (first, arriving): (Point, Span),
    join: Span,
    (second, leaving): (Point, Span),
) -> Path {
    let mut nodes = path.nodes.clone();
    if let Some(before) = nodes.get_mut(sides.into) {
        before.span = arriving;
    }
    let replacement = [
        PathNode {
            x: first.x,
            y: first.y,
            span: join,
            smooth: false,
        },
        PathNode {
            x: second.x,
            y: second.y,
            span: leaving,
            smooth: false,
        },
    ];
    nodes.splice(node..=node, replacement);
    Path::new(nodes, path.closed)
}

/// [`Path::fillet`] at a corner with an arc on a side.
pub(super) fn fillet(path: &Path, node: usize, r_mm: f64) -> Result<Path, CornerError> {
    let sides = sides(path, node)?;
    let Some((f1, s1, f2, s2, centre)) = touching(&sides, r_mm) else {
        return Err(CornerError::TooLarge {
            max_mm: largest(r_mm, |r| touching(&sides, r).is_some()),
            sides_mm: sides.lengths_mm(),
        });
    };
    let (_, _, turn) = sides.inward().ok_or(CornerError::Flat)?;
    // The fillet turns the way the path does at the corner.
    let ccw = turn > 0.0;
    let (from, to) = (angle(f1 - centre), angle(f2 - centre));
    let sweep = if ccw { to - from } else { from - to }.rem_euclid(TAU);
    let bulge = (sweep / 4.0).tan().copysign(turn);
    Ok(replaced(
        path,
        node,
        &sides,
        (f1, sides.back.trimmed(s1, sides.bulges.0)),
        Span::Arc { bulge },
        (f2, sides.on.trimmed(s2, sides.bulges.1)),
    ))
}

/// [`Path::chamfer`] at a corner with an arc on a side: each side cut
/// back `d_mm` along it, an arc's length.
pub(super) fn chamfer(path: &Path, node: usize, d_mm: f64) -> Result<Path, CornerError> {
    let sides = sides(path, node)?;
    let lengths = sides.lengths_mm();
    let [len1, len2] = lengths;
    if d_mm >= len1 - MARGIN_MM || d_mm >= len2 - MARGIN_MM {
        return Err(CornerError::TooLarge {
            max_mm: len1.min(len2),
            sides_mm: lengths,
        });
    }
    let first = sides.back.point(sides.at, d_mm);
    let second = sides.on.point(sides.at, d_mm);
    Ok(replaced(
        path,
        node,
        &sides,
        (first, sides.back.trimmed(d_mm, sides.bulges.0)),
        Span::Line,
        (second, sides.on.trimmed(d_mm, sides.bulges.1)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assert_approx_eq;
    use crate::polyline::Segment;

    const TOL: f64 = 1e-9;

    /// The arc of span `span` of `path`: its centre and radius.
    fn arc_of(path: &Path, span: usize) -> crate::polyline::Arc {
        let (start, end) = path.span_ends(span).unwrap();
        let Some(Span::Arc { bulge }) = path.nodes().get(span).map(|n| n.span) else {
            panic!("span {span} is no arc: {:?}", path.nodes());
        };
        Segment { start, end, bulge }.arc().unwrap()
    }

    /// The direction of travel at the end of span `span`.
    fn end_tangent(path: &Path, span: usize) -> Vec2 {
        let (start, end) = path.span_ends(span).unwrap();
        match path.nodes()[span].span {
            Span::Line => (end - start).normalized().unwrap(),
            Span::Arc { bulge } => {
                let arc = Segment { start, end, bulge }.arc().unwrap();
                let r = (end - arc.centre).normalized().unwrap().perp();
                if arc.sweep_rad > 0.0 { r } else { -r }
            }
            Span::Cubic { .. } => unreachable!(),
        }
    }

    /// The direction of travel at the start of span `span`.
    fn start_tangent(path: &Path, span: usize) -> Vec2 {
        let (start, end) = path.span_ends(span).unwrap();
        match path.nodes()[span].span {
            Span::Line => (end - start).normalized().unwrap(),
            Span::Arc { bulge } => {
                let arc = Segment { start, end, bulge }.arc().unwrap();
                let r = (start - arc.centre).normalized().unwrap().perp();
                if arc.sweep_rad > 0.0 { r } else { -r }
            }
            Span::Cubic { .. } => unreachable!(),
        }
    }

    /// Every join of `path` but the ends of an open one is smooth or a
    /// corner as it was: here, each of the fillet's two ends is smooth.
    fn assert_smooth_at(path: &Path, node: usize) {
        let count = path.nodes().len();
        let into = (node + count - 1) % count;
        let a = end_tangent(path, into);
        let b = start_tangent(path, node);
        assert!(
            a.cross(b).abs() < 1e-7 && a.dot(b) > 0.0,
            "{a:?} {b:?} at {node}"
        );
    }

    /// A line along +X to the corner at (10, 0), then a quarter circle of
    /// radius 10 about the origin, counter-clockwise up to (0, 10), open:
    /// the path turns left by 90° there, the circle's centre inside the
    /// corner.
    fn line_then_arc() -> Path {
        Path::new(
            vec![
                PathNode::line(0.0, 0.0),
                PathNode {
                    x: 10.0,
                    y: 0.0,
                    span: Span::Arc {
                        bulge: (PI / 8.0).tan(),
                    },
                    smooth: false,
                },
                PathNode::line(0.0, 10.0),
            ],
            false,
        )
    }

    /// Two circles of radius 10, centres 12 apart, welded: the outline is
    /// two arcs meeting at the circles' two crossings, each a concave
    /// corner.
    fn two_circles() -> (Path, Point, Point) {
        let (a, b) = (Point::new(0.0, 0.0), Point::new(12.0, 0.0));
        let h = (100.0f64 - 36.0).sqrt();
        let top = Point::new(6.0, h);
        let bottom = Point::new(6.0, -h);
        // Counter-clockwise round the union: from the bottom crossing
        // round the right circle to the top, then round the left one
        // back down.
        let sweep = |c: Point, from: Point, to: Point| {
            let s = (angle(to - c) - angle(from - c)).rem_euclid(TAU);
            (s / 4.0).tan()
        };
        let path = Path::new(
            vec![
                PathNode {
                    x: bottom.x,
                    y: bottom.y,
                    span: Span::Arc {
                        bulge: sweep(b, bottom, top),
                    },
                    smooth: false,
                },
                PathNode {
                    x: top.x,
                    y: top.y,
                    span: Span::Arc {
                        bulge: sweep(a, top, bottom),
                    },
                    smooth: false,
                },
            ],
            true,
        );
        (path, a, b)
    }

    /// A line–arc fillet: the fillet is tangent to the line and to the
    /// arc, its centre `r` from each; the arc keeps its centre and radius;
    /// the line ends where the fillet starts.
    #[test]
    fn a_line_arc_corner_is_filleted() {
        let path = line_then_arc();
        assert!(path.is_corner(1));
        let made = path.fillet(1, 2.0).unwrap();
        assert_eq!(made.nodes().len(), 4);
        let fillet = arc_of(&made, 1);
        assert_approx_eq!(fillet.radius_mm, 2.0, TOL);
        // Its centre is 2 above the line and 2 inside the circle.
        assert_approx_eq!(fillet.centre.y, 2.0, TOL);
        assert_approx_eq!(fillet.centre.distance_to(Point::new(0.0, 0.0)), 8.0, TOL);
        // The trimmed arc keeps its centre and radius, and still ends at
        // (0, 10).
        let kept = arc_of(&made, 2);
        assert_approx_eq!(kept.centre.x, 0.0, TOL);
        assert_approx_eq!(kept.centre.y, 0.0, TOL);
        assert_approx_eq!(kept.radius_mm, 10.0, TOL);
        assert_approx_eq!(made.nodes()[3].x, 0.0, TOL);
        assert_approx_eq!(made.nodes()[3].y, 10.0, TOL);
        assert_approx_eq!(made.nodes()[1].y, 0.0, TOL);
        assert_smooth_at(&made, 1);
        assert_smooth_at(&made, 2);
        // The fillet turns left, as the corner does.
        assert!(fillet.sweep_rad > 0.0);
    }

    /// The same corner chamfered: the cut ends `d` along the line and an
    /// arc length of `d` along the arc, and the arc keeps its circle.
    #[test]
    fn a_line_arc_corner_is_chamfered() {
        let path = line_then_arc();
        let made = path.chamfer(1, 3.0).unwrap();
        assert_eq!(made.nodes().len(), 4);
        assert_approx_eq!(made.nodes()[1].x, 7.0, TOL);
        assert_approx_eq!(made.nodes()[1].y, 0.0, TOL);
        assert_eq!(made.nodes()[1].span, Span::Line);
        let kept = arc_of(&made, 2);
        assert_approx_eq!(kept.radius_mm, 10.0, TOL);
        assert_approx_eq!(kept.centre.x, 0.0, TOL);
        // 3 mm round a circle of 10 from where it left the corner.
        let p = made.nodes()[2].point();
        let turned = (angle(Point::new(10.0, 0.0) - kept.centre) - angle(p - kept.centre)).abs();
        assert_approx_eq!(turned * 10.0, 3.0, 1e-9);
        assert_approx_eq!(kept.sweep_rad.abs() * 10.0, 10.0 * PI / 2.0 - 3.0, 1e-9);
    }

    /// The two crossings of two welded circles, concave corners between
    /// two arcs: each fillet sits outside both circles, `r` from each
    /// (its centre `R + r` from both centres), tangent to both; the
    /// circles' arcs keep their centres and radii.
    #[test]
    fn arc_arc_corners_are_filleted() {
        let (path, a, b) = two_circles();
        assert!(path.is_corner(0) && path.is_corner(1));
        let once = path.fillet(1, 2.0).unwrap();
        let both = once.fillet(0, 2.0).unwrap();
        assert_eq!(both.nodes().len(), 4);
        // Each crossing is two nodes now: a fillet leaves the first of
        // each pair, a circle's arc the second.
        for span in [1, 3] {
            let kept = arc_of(&both, span);
            assert_approx_eq!(kept.radius_mm, 10.0, TOL);
            let centre = if span == 1 { b } else { a };
            assert_approx_eq!(kept.centre.distance_to(centre), 0.0, 1e-9);
        }
        for span in [0, 2] {
            let fillet = arc_of(&both, span);
            assert_approx_eq!(fillet.radius_mm, 2.0, TOL);
            assert_approx_eq!(fillet.centre.distance_to(a), 12.0, 1e-9);
            assert_approx_eq!(fillet.centre.distance_to(b), 12.0, 1e-9);
            // A concave corner of a counter-clockwise outline turns right.
            assert!(fillet.sweep_rad < 0.0);
        }
        for node in 0..4 {
            assert_smooth_at(&both, node);
        }
        assert!(both.to_polyline(0.01).is_closed());
    }

    /// The crossings chamfered: the cut ends an arc length `d` round each
    /// circle from the crossing.
    #[test]
    fn arc_arc_corners_are_chamfered() {
        let (path, a, b) = two_circles();
        let made = path.chamfer(1, 2.0).unwrap();
        let top = path.nodes()[1].point();
        let on_right = made.nodes()[1].point();
        let on_left = made.nodes()[2].point();
        let round = |c: Point, p: Point| (angle(p - c) - angle(top - c)).abs() * 10.0;
        assert_approx_eq!(on_right.distance_to(b), 10.0, 1e-9);
        assert_approx_eq!(on_left.distance_to(a), 10.0, 1e-9);
        assert_approx_eq!(round(b, on_right), 2.0, 1e-9);
        assert_approx_eq!(round(a, on_left), 2.0, 1e-9);
        assert_eq!(made.nodes()[1].span, Span::Line);
        assert_approx_eq!(arc_of(&made, 0).radius_mm, 10.0, TOL);
        assert_approx_eq!(arc_of(&made, 2).radius_mm, 10.0, TOL);
    }

    /// A convex corner between two arcs, a lens: two circles' overlap.
    /// The fillet is inside both circles, its centre `R − r` from each.
    #[test]
    fn a_convex_arc_arc_corner_is_filleted() {
        let (a, b) = (Point::new(0.0, 0.0), Point::new(12.0, 0.0));
        let h = 8.0;
        let (top, bottom) = (Point::new(6.0, h), Point::new(6.0, -h));
        let sweep = |c: Point, from: Point, to: Point| {
            ((angle(to - c) - angle(from - c)).rem_euclid(TAU) / 4.0).tan()
        };
        // Counter-clockwise round the lens: up the left circle's right
        // side (about a), then down the right circle's left side (about
        // b).
        let lens = Path::new(
            vec![
                PathNode {
                    x: bottom.x,
                    y: bottom.y,
                    span: Span::Arc {
                        bulge: sweep(a, bottom, top),
                    },
                    smooth: false,
                },
                PathNode {
                    x: top.x,
                    y: top.y,
                    span: Span::Arc {
                        bulge: sweep(b, top, bottom),
                    },
                    smooth: false,
                },
            ],
            true,
        );
        let made = lens.fillet(1, 1.0).unwrap();
        let fillet = arc_of(&made, 1);
        assert_approx_eq!(fillet.centre.distance_to(a), 9.0, 1e-9);
        assert_approx_eq!(fillet.centre.distance_to(b), 9.0, 1e-9);
        assert!(fillet.sweep_rad > 0.0, "a convex corner turns left");
        assert_smooth_at(&made, 1);
        assert_smooth_at(&made, 2);
    }

    /// A radius the sides cannot take is refused with the largest that
    /// fits and the two sides' lengths; so is a chamfer longer than a
    /// side, and a radius past an arc's own on its inside.
    #[test]
    fn a_corner_too_small_for_the_size_says_so() {
        let path = line_then_arc();
        let Err(CornerError::TooLarge { max_mm, sides_mm }) = path.fillet(1, 50.0) else {
            panic!("a 50 mm fillet on a 10 mm line");
        };
        assert_approx_eq!(sides_mm[0], 10.0, TOL);
        assert_approx_eq!(sides_mm[1], 10.0 * PI / 2.0, 1e-9);
        assert!(max_mm > 1.0 && max_mm < 50.0, "{max_mm}");
        assert!(path.fillet(1, max_mm * 0.999).is_ok());
        let Err(CornerError::TooLarge { max_mm, .. }) = path.chamfer(1, 11.0) else {
            panic!("a chamfer longer than the line");
        };
        assert_approx_eq!(max_mm, 10.0, TOL);
        // A chamfer longer than either circle's arc.
        let (two, _, _) = two_circles();
        assert!(matches!(
            two.chamfer(1, 100.0),
            Err(CornerError::TooLarge { .. })
        ));
    }

    /// The arc about `centre` from `from` round `sweep_rad` (positive
    /// counter-clockwise) in `pieces` equal arcs, as nodes: each piece's
    /// start, with its bulge. The end is the caller's next node.
    fn pieces(centre: Point, from: Point, sweep_rad: f64, pieces: u32) -> Vec<PathNode> {
        let step = sweep_rad / f64::from(pieces);
        let start = angle(from - centre);
        let radius = from.distance_to(centre);
        (0..pieces)
            .map(|k| {
                let at = start + step * f64::from(k);
                PathNode {
                    x: centre.x + radius * at.cos(),
                    y: centre.y + radius * at.sin(),
                    span: Span::Arc {
                        bulge: (step / 4.0).tan(),
                    },
                    smooth: false,
                }
            })
            .collect()
    }

    /// After the maintainer's report of 2026-11-30 (welded ovals): a side
    /// runs on past a node where the path goes on smoothly, so a fillet
    /// is not held to the span that meets the corner. `line_then_arc`'s
    /// quarter circle in eight pieces takes the same 2 mm fillet as the
    /// whole arc, which touches the circle 2.53 mm along it, past the
    /// first piece's 1.96 mm: the pieces it passes are gone, the one it
    /// touches is cut back on its circle.
    #[test]
    fn a_fillet_runs_on_past_smooth_nodes() {
        let mut nodes = vec![PathNode::line(0.0, 0.0)];
        nodes.extend(pieces(
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            PI / 2.0,
            8,
        ));
        nodes.push(PathNode::line(0.0, 10.0));
        let path = Path::new(nodes, false);
        assert!(path.is_corner(1));
        assert!((2..9).all(|node| !path.is_corner(node)));
        let whole = line_then_arc().fillet(1, 2.0).unwrap();
        let made = path.fillet(1, 2.0).unwrap();
        // The line, the fillet, what is left of the second piece, six
        // more pieces, the end.
        assert_eq!(made.nodes().len(), 10);
        let fillet = arc_of(&made, 1);
        let same = arc_of(&whole, 1);
        assert_approx_eq!(fillet.radius_mm, 2.0, TOL);
        assert_approx_eq!(fillet.centre.distance_to(same.centre), 0.0, 1e-9);
        assert_approx_eq!(made.nodes()[1].x, whole.nodes()[1].x, 1e-9);
        assert_approx_eq!(made.nodes()[2].x, whole.nodes()[2].x, 1e-9);
        assert_approx_eq!(made.nodes()[2].y, whole.nodes()[2].y, 1e-9);
        let kept = arc_of(&made, 2);
        assert_approx_eq!(kept.radius_mm, 10.0, TOL);
        assert_approx_eq!(kept.centre.distance_to(Point::new(0.0, 0.0)), 0.0, 1e-9);
        assert_smooth_at(&made, 1);
        assert_smooth_at(&made, 2);
        assert_smooth_at(&made, 3);
        // A chamfer of 3 mm ends 3 mm round the circle, in the second
        // piece too.
        let made = path.chamfer(1, 3.0).unwrap();
        let p = made.nodes()[2].point();
        assert_approx_eq!(p.distance_to(Point::new(0.0, 0.0)), 10.0, 1e-9);
        assert_approx_eq!(angle(p - Point::new(0.0, 0.0)) * 10.0, 3.0, 1e-9);
        assert_eq!(made.nodes()[1].span, Span::Line);
        assert_eq!(made.nodes().len(), 10);
    }

    /// A side between two lines runs on past a node in line too, and a
    /// side stops at the next corner: there the size is held to the run,
    /// its length said.
    #[test]
    fn a_side_runs_to_the_next_corner() {
        // An L whose foot has a node in line at (5, 0); its corner at
        // (10, 0), up to (10, 10).
        let path = Path::new(
            vec![
                PathNode::line(0.0, 0.0),
                PathNode::line(5.0, 0.0),
                PathNode::line(10.0, 0.0),
                PathNode::line(10.0, 10.0),
                PathNode::line(0.0, 10.0),
            ],
            true,
        );
        assert!(!path.is_corner(1));
        // 7 mm fits (each side cut back 7 mm), past the node in line.
        let made = path.fillet(2, 7.0).unwrap();
        assert_eq!(made.nodes().len(), 5);
        assert_approx_eq!(made.nodes()[1].x, 3.0, TOL);
        assert_approx_eq!(made.nodes()[1].y, 0.0, TOL);
        assert_approx_eq!(made.nodes()[2].x, 10.0, TOL);
        assert_approx_eq!(made.nodes()[2].y, 7.0, TOL);
        assert_approx_eq!(arc_of(&made, 1).radius_mm, 7.0, TOL);
        // 11 does not: the run is 10 long each way, up to the corners at
        // (0, 0) and (10, 10).
        let Err(CornerError::TooLarge { max_mm, sides_mm }) = path.fillet(2, 11.0) else {
            panic!("an 11 mm fillet on 10 mm sides");
        };
        assert_approx_eq!(sides_mm[0], 10.0, TOL);
        assert_approx_eq!(sides_mm[1], 10.0, TOL);
        assert_approx_eq!(max_mm, 10.0, 1e-6);
    }

    /// Two circles of radius 10 welded, as [`two_circles`], each circle's
    /// arc in sixteen pieces, the top crossing the last node: its side
    /// runs on across the path's start. A 10 mm fillet there touches each
    /// circle 3.38 mm round, past a piece's 2.77 mm, sits 20 from both
    /// centres, and the outline stays closed and smooth at its ends.
    #[test]
    fn a_fillet_runs_on_across_the_start_of_a_closed_path() {
        let (whole, a, b) = two_circles();
        let bottom = whole.nodes()[0].point();
        let top = whole.nodes()[1].point();
        let sweep =
            |c: Point, from: Point, to: Point| (angle(to - c) - angle(from - c)).rem_euclid(TAU);
        // From the bottom crossing round the right circle, then the top
        // crossing round the left one, the top crossing last.
        let mut nodes = pieces(b, bottom, sweep(b, bottom, top), 16);
        let mut left = pieces(a, top, sweep(a, top, bottom), 16);
        let top_node = left.remove(0);
        // The left circle's pieces from the second on, then the top.
        nodes.splice(0..0, left);
        nodes.push(top_node);
        let path = Path::new(nodes, true);
        let last = path.nodes().len() - 1;
        assert!(path.is_corner(last), "the top crossing");
        assert_eq!(
            (0..path.nodes().len())
                .filter(|&n| path.is_corner(n))
                .count(),
            2
        );
        let made = path.fillet(last, 10.0).unwrap();
        assert_eq!(made.nodes().len(), path.nodes().len() - 1);
        let fillet = (0..made.nodes().len())
            .filter_map(|span| match made.nodes()[span].span {
                Span::Arc { bulge } => {
                    let (start, end) = made.span_ends(span)?;
                    Segment { start, end, bulge }.arc()
                }
                _ => None,
            })
            .find(|arc| (arc.radius_mm - 10.0).abs() < 1e-9 && arc.centre.distance_to(a) > 15.0)
            .expect("a fillet of 10");
        assert_approx_eq!(fillet.centre.distance_to(a), 20.0, 1e-9);
        assert_approx_eq!(fillet.centre.distance_to(b), 20.0, 1e-9);
        for node in 0..made.nodes().len() {
            let corner = made.is_corner(node);
            let bottom_node = made.nodes()[node].point().distance_to(bottom) < 1e-9;
            assert_eq!(
                corner, bottom_node,
                "node {node}: only the bottom crossing is left"
            );
        }
        assert!(crate::Contour::new(made.to_polyline(0.01)).is_ok());
    }

    /// A corner beside a curve is still refused, with its own reason.
    #[test]
    fn a_curve_corner_is_refused() {
        let path = Path::new(
            vec![
                PathNode::line(0.0, 0.0),
                PathNode {
                    x: 10.0,
                    y: 0.0,
                    span: Span::Cubic {
                        handle_out: Point::new(12.0, 3.0),
                        handle_in: Point::new(14.0, 8.0),
                    },
                    smooth: false,
                },
                PathNode::line(10.0, 10.0),
            ],
            false,
        );
        assert!(path.is_corner(1));
        assert_eq!(path.fillet(1, 1.0), Err(CornerError::OnCurve));
        assert_eq!(path.chamfer(1, 1.0), Err(CornerError::OnCurve));
    }
}
