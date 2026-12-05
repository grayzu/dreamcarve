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
use crate::distance::distance_to_segment;
use crate::point::{EPS_MM, Point, Vec2};
use crate::polyline::Segment;

/// How far inside a side a fillet or chamfer must end, mm: a side is
/// never cut back to nothing.
const MARGIN_MM: f64 = EPS_MM;

/// Bisection steps for the largest fillet that fits: far below a micron.
const LARGEST_STEPS: u32 = 60;

/// How far inside a side beyond where it touches a fillet may come and
/// still be taken to touch it, not cross it, mm: the arithmetic's own
/// error, far below a micron.
const CLEAR_MM: f64 = 1e-9;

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

/// One span of a side of a corner, read away from the corner.
#[derive(Debug, Clone, Copy)]
struct Piece {
    /// Its end nearer the corner.
    near: Point,
    /// It, read from `near`.
    side: Side,
    /// Its bulge as the path runs.
    bulge: f64,
    /// How far along the side it starts, mm.
    start_mm: f64,
}

impl Piece {
    /// Its length, mm.
    fn length_mm(&self) -> f64 {
        self.side.length_mm()
    }

    /// It as the segment it is, read from the corner.
    fn segment(&self) -> Segment {
        let end = self.side.point(self.near, self.length_mm());
        let bulge = match self.side {
            Side::Line { .. } => 0.0,
            Side::Arc { ccw, sweep_rad, .. } => {
                (sweep_rad / 4.0)
                    .tan()
                    .copysign(if ccw { 1.0 } else { -1.0 })
            }
        };
        Segment {
            start: self.near,
            end,
            bulge,
        }
    }
}

/// The corner at a node, its two sides read away from it. A side is the
/// span that meets the corner and every span after it up to the next
/// corner, the path going on smoothly at each node between (after the
/// maintainer's report of 2026-11-30: a welded oval's arcs meet tangent,
/// and a fillet that runs past where two meet is still one fillet).
struct Sides {
    /// The corner.
    at: Point,
    /// The node it is.
    node: usize,
    /// The side back along the arriving spans, the arriving span first.
    back: Vec<Piece>,
    /// The side on along the leaving spans, the leaving span first.
    on: Vec<Piece>,
}

impl Sides {
    /// Its sides' lengths, mm: the arriving side's, then the leaving's.
    fn lengths_mm(&self) -> [f64; 2] {
        let length = |run: &[Piece]| run.iter().map(Piece::length_mm).sum();
        [length(&self.back), length(&self.on)]
    }

    /// The first pieces' sides.
    fn first(&self) -> Option<(Side, Side)> {
        Some((self.back.first()?.side, self.on.first()?.side))
    }

    /// The normals at the corner pointing into it, each side's, and the
    /// way the path turns there: positive to the left.
    fn inward(&self) -> Option<(Vec2, Vec2, f64)> {
        let (back, on) = self.first()?;
        let t1 = back.tangent(self.at)?;
        let t2 = on.tangent(self.at)?;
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

/// The side of `piece`'s normal that is the corner's inside: the side
/// the first piece's `inward` is on, which a side going on smoothly
/// keeps.
fn inward_of(piece: &Piece, sign: f64) -> Option<Vec2> {
    Some(piece.side.tangent(piece.near)?.perp() * sign)
}

/// Which way of a side's tangent's perpendicular `inward` is.
fn sign_of(first: &Piece, inward: Vec2) -> Option<f64> {
    let perp = first.side.tangent(first.near)?.perp();
    Some(if perp.dot(inward) >= 0.0 { 1.0 } else { -1.0 })
}

/// The span at `span` of `path` as a piece of a side read away from the
/// corner from `near` to `far`, `reversed` when the path runs towards
/// the corner along it; `None` for a curve or a span of no length.
fn piece(path: &Path, span: usize, reversed: bool, start_mm: f64) -> Option<Piece> {
    let (start, end) = path.span_ends(span)?;
    let bulge = match path.nodes.get(span)?.span {
        Span::Line => 0.0,
        Span::Arc { bulge } => bulge,
        Span::Cubic { .. } => return None,
    };
    let (near, far, read) = if reversed {
        (end, start, -bulge)
    } else {
        (start, end, bulge)
    };
    Some(Piece {
        near,
        side: Side::new(near, far, read)?,
        bulge,
        start_mm,
    })
}

/// The corner at `node` of `path`, which must have an arc on a side or a
/// side that goes on past a smooth node: checked as `Path::fillet`
/// checks one, a curve, an end or a flat corner refused.
fn sides(path: &Path, node: usize) -> Result<Sides, CornerError> {
    let (Some(into), Some(out_of)) = (path.span_into(node), path.span_out_of(node)) else {
        return Err(CornerError::End);
    };
    let (Some(before), Some(at)) = (path.nodes.get(into), path.nodes.get(node)) else {
        return Err(CornerError::End);
    };
    if before.span.is_cubic() || at.span.is_cubic() {
        return Err(CornerError::OnCurve);
    }
    let corner = at.point();
    let (Some(back), Some(on)) = (
        piece(path, into, true, 0.0),
        piece(path, out_of, false, 0.0),
    ) else {
        return Err(CornerError::Flat);
    };
    let (Some(t1), Some(t2)) = (back.side.tangent(corner), on.side.tangent(corner)) else {
        return Err(CornerError::Flat);
    };
    let interior_rad = t1.dot(t2).clamp(-1.0, 1.0).acos();
    if !interior_rad.is_finite()
        || interior_rad <= FLAT_CORNER_RAD
        || (PI - interior_rad).abs() <= FLAT_CORNER_RAD
    {
        return Err(CornerError::Flat);
    }
    // Each side runs on through the nodes where the path goes on
    // smoothly; the two never share a span, so a closed path whose every
    // other node is smooth is shared between them.
    let spans = path.span_count();
    let mut back = vec![back];
    let mut on = vec![on];
    let mut far_back = into;
    let mut far_on = out_of;
    let mut grow_back = true;
    let mut grow_on = true;
    while (grow_back || grow_on) && back.len() + on.len() < spans {
        if grow_back {
            grow_back = match path.span_into(far_back) {
                Some(span) if path.is_smooth(far_back) => {
                    let start_mm = back.iter().map(Piece::length_mm).sum();
                    match piece(path, span, true, start_mm) {
                        Some(next) => {
                            back.push(next);
                            far_back = span;
                            true
                        }
                        None => false,
                    }
                }
                _ => false,
            };
        }
        if grow_on && back.len() + on.len() < spans {
            let far_node = (far_on + 1) % path.nodes.len().max(1);
            grow_on = match path.span_out_of(far_node) {
                Some(span) if path.is_smooth(far_node) => {
                    let start_mm = on.iter().map(Piece::length_mm).sum();
                    match piece(path, span, false, start_mm) {
                        Some(next) => {
                            on.push(next);
                            far_on = span;
                            true
                        }
                        None => false,
                    }
                }
                _ => false,
            };
        }
    }
    Ok(Sides {
        at: corner,
        node,
        back,
        on,
    })
}

/// Where a fillet touches a side: the piece, the point, and how far
/// along the piece from its near end, mm.
#[derive(Debug, Clone, Copy)]
struct Touch {
    piece: usize,
    point: Point,
    s_mm: f64,
}

/// Where a fillet of `r_mm` touches each side, and its centre; `None`
/// when no fillet of that radius touches both within them, or one would
/// cross a side beyond where it touches.
fn touching(sides: &Sides, r_mm: f64) -> Option<(Touch, Touch, Point)> {
    let (n1, n2, _) = sides.inward()?;
    let sign_back = sign_of(sides.back.first()?, n1)?;
    let sign_on = sign_of(sides.on.first()?, n2)?;
    let last_back = sides.back.len() - 1;
    let last_on = sides.on.len() - 1;
    // A side is never cut back to nothing: the fillet ends inside the
    // span at the corner and short of the next corner.
    let within = |s: f64, index: usize, last: usize, length: f64| {
        let low = if index == 0 { MARGIN_MM } else { 0.0 };
        let high = if index == last {
            length - MARGIN_MM
        } else {
            length
        };
        s >= low && s < high && s > 0.0
    };
    let mut best: Option<(f64, Touch, Touch, Point)> = None;
    for (i, p1) in sides.back.iter().enumerate() {
        let Some(first) = inward_of(p1, sign_back).and_then(|n| p1.side.offset(p1.near, n, r_mm))
        else {
            continue;
        };
        for (j, p2) in sides.on.iter().enumerate() {
            let Some(second) =
                inward_of(p2, sign_on).and_then(|n| p2.side.offset(p2.near, n, r_mm))
            else {
                continue;
            };
            for centre in meet(first, second) {
                let (Some(f1), Some(f2)) =
                    (p1.side.foot(p1.near, centre), p2.side.foot(p2.near, centre))
                else {
                    continue;
                };
                let s1 = p1.side.along_mm(p1.near, f1);
                let s2 = p2.side.along_mm(p2.near, f2);
                if !within(s1, i, last_back, p1.length_mm())
                    || !within(s2, j, last_on, p2.length_mm())
                {
                    continue;
                }
                let along = p1.start_mm + s1 + p2.start_mm + s2;
                if best.as_ref().is_some_and(|(b, ..)| *b <= along) {
                    continue;
                }
                // The sides beyond the pieces touched stay: the fillet
                // must not cross them.
                let clear = |run: &[Piece], from: usize| {
                    run.iter().skip(from + 1).all(|piece| {
                        distance_to_segment(piece.segment(), centre) >= r_mm - CLEAR_MM
                    })
                };
                if !clear(&sides.back, i) || !clear(&sides.on, j) {
                    continue;
                }
                let touch = |piece, point, s_mm| Touch { piece, point, s_mm };
                best = Some((along, touch(i, f1, s1), touch(j, f2, s2), centre));
            }
        }
    }
    best.map(|(_, t1, t2, centre)| (t1, t2, centre))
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

/// `path` with the corner and the spans between it and `first` and
/// `second` replaced: two nodes, `first`'s point and `second`'s, joined
/// by `join`. The piece each touches is cut back to it, the rest of its
/// side as it was; the nodes between are gone. The path keeps its other
/// nodes in their order, so a closed path's start stays where it was
/// unless it is one of the nodes gone.
fn replaced(path: &Path, sides: &Sides, first: Touch, join: Span, second: Touch) -> Option<Path> {
    let count = path.nodes.len();
    let back = sides.back.get(first.piece)?;
    let on = sides.on.get(second.piece)?;
    // The node the touched back piece leaves, as the path runs, keeps its
    // place and takes the cut-back span.
    let kept_back = (sides.node + count - 1 - first.piece) % count;
    let gone: Vec<usize> = (1..=first.piece)
        .map(|k| (sides.node + count - k) % count)
        .chain((1..=second.piece).map(|k| (sides.node + k) % count))
        .collect();
    let mut nodes = Vec::with_capacity(count + 1);
    for (index, node) in path.nodes.iter().enumerate() {
        if index == sides.node {
            nodes.push(PathNode {
                x: first.point.x,
                y: first.point.y,
                span: join,
                smooth: false,
            });
            nodes.push(PathNode {
                x: second.point.x,
                y: second.point.y,
                span: on.side.trimmed(second.s_mm, on.bulge),
                smooth: false,
            });
        } else if !gone.contains(&index) {
            let mut node = *node;
            if index == kept_back {
                node.span = back.side.trimmed(first.s_mm, back.bulge);
            }
            nodes.push(node);
        }
    }
    Some(Path::new(nodes, path.closed))
}

/// [`Path::fillet`] at a corner with an arc on a side, or a side that
/// goes on past a smooth node.
pub(super) fn fillet(path: &Path, node: usize, r_mm: f64) -> Result<Path, CornerError> {
    let sides = sides(path, node)?;
    let too_large = || CornerError::TooLarge {
        max_mm: largest(r_mm, |r| touching(&sides, r).is_some()),
        sides_mm: sides.lengths_mm(),
    };
    let Some((first, second, centre)) = touching(&sides, r_mm) else {
        return Err(too_large());
    };
    let (_, _, turn) = sides.inward().ok_or(CornerError::Flat)?;
    // The fillet turns the way the path does at the corner.
    let ccw = turn > 0.0;
    let (from, to) = (angle(first.point - centre), angle(second.point - centre));
    let sweep = if ccw { to - from } else { from - to }.rem_euclid(TAU);
    let bulge = (sweep / 4.0).tan().copysign(turn);
    replaced(path, &sides, first, Span::Arc { bulge }, second).ok_or_else(too_large)
}

/// Where `d_mm` along `run` from the corner is: the piece, the point and
/// how far along the piece; `None` past the run's end, less a margin.
fn along_run(run: &[Piece], d_mm: f64) -> Option<Touch> {
    let total: f64 = run.iter().map(Piece::length_mm).sum();
    if d_mm >= total - MARGIN_MM {
        return None;
    }
    let (index, piece) = run
        .iter()
        .enumerate()
        .find(|(_, piece)| d_mm < piece.start_mm + piece.length_mm())
        .or_else(|| run.iter().enumerate().next_back())?;
    let s_mm = d_mm - piece.start_mm;
    Some(Touch {
        piece: index,
        point: piece.side.point(piece.near, s_mm),
        s_mm,
    })
}

/// [`Path::chamfer`] at a corner with an arc on a side, or a side that
/// goes on past a smooth node: each side cut back `d_mm` along it, an
/// arc's length.
pub(super) fn chamfer(path: &Path, node: usize, d_mm: f64) -> Result<Path, CornerError> {
    let sides = sides(path, node)?;
    let lengths = sides.lengths_mm();
    let too_large = || CornerError::TooLarge {
        max_mm: lengths[0].min(lengths[1]),
        sides_mm: lengths,
    };
    let (Some(first), Some(second)) = (along_run(&sides.back, d_mm), along_run(&sides.on, d_mm))
    else {
        return Err(too_large());
    };
    replaced(path, &sides, first, Span::Line, second).ok_or_else(too_large)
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
        // Less the margin a side keeps.
        assert_approx_eq!(max_mm, 10.0, 1e-5);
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
