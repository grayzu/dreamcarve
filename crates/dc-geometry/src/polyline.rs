// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Polylines of line and arc segments with DXF-style bulges, and the
//! measurements on them: length, signed area, bounds, and point at distance
//! (`docs/specs/phase-1/design.md`, "Data model → dc-geometry").

use crate::point::{EPS_MM, Point, Rect, Vec2};
use serde::{Deserialize, Serialize};

/// Bulges smaller than this are straight segments. Dimensionless: a bulge
/// of 1e-9 on a 1 m chord bows the arc by 0.5 nm.
pub(crate) const BULGE_EPS: f64 = 1e-9;

/// How far past 1 a bulge may be and still be a half circle with
/// rounding in it: computed half turns come out a few ulps over (#694).
/// Held to 1, the arc's middle moves by the chord times this over two,
/// under a nanometre for any chord within the coordinate limit.
const HALF_TURN_BULGE_NOISE: f64 = 1e-12;

/// A polyline vertex in millimetres, Y-up. `bulge` is tan(θ/4) of the arc
/// from this vertex to the next, where θ is the signed sweep: positive is
/// counter-clockwise, 0 is a straight segment. Same convention as
/// cavalier_contours and DXF.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vertex {
    /// X, millimetres.
    pub x: f64,
    /// Y, millimetres.
    pub y: f64,
    /// tan(θ/4) of the segment that starts here; dimensionless.
    pub bulge: f64,
}

impl Vertex {
    /// A vertex at (`x`, `y`) mm whose outgoing segment has `bulge`.
    #[must_use]
    pub const fn new(x: f64, y: f64, bulge: f64) -> Self {
        Self { x, y, bulge }
    }

    /// A vertex whose outgoing segment is straight.
    #[must_use]
    pub const fn line(x: f64, y: f64) -> Self {
        Self::new(x, y, 0.0)
    }

    /// The vertex position.
    #[must_use]
    pub const fn point(self) -> Point {
        Point::new(self.x, self.y)
    }
}

/// One segment of a polyline: a line when `bulge` is 0, else a circular arc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    /// Start point, mm.
    pub start: Point,
    /// End point, mm.
    pub end: Point,
    /// tan(θ/4) of the signed sweep; positive is counter-clockwise.
    pub bulge: f64,
}

/// Centre, radius, start angle, and signed sweep of an arc segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arc {
    /// Arc centre, mm.
    pub centre: Point,
    /// Radius, mm.
    pub radius_mm: f64,
    /// Angle of the start point about the centre, radians from +X.
    pub start_angle_rad: f64,
    /// Signed sweep, radians; positive is counter-clockwise.
    pub sweep_rad: f64,
}

impl Arc {
    /// The arc about `centre` from `start` to `end`, counter-clockwise if
    /// `ccw`, as a G2/G3 move describes it: the radius is `start`'s
    /// distance from `centre`, and the sweep is less than a full turn, so a
    /// move that ends where it starts sweeps nothing.
    #[must_use]
    pub fn from_ends(start: Point, end: Point, centre: Point, ccw: bool) -> Self {
        let tau = std::f64::consts::TAU;
        let start_angle_rad = (start.y - centre.y).atan2(start.x - centre.x);
        let end_angle_rad = (end.y - centre.y).atan2(end.x - centre.x);
        let sweep_rad = if ccw {
            (end_angle_rad - start_angle_rad).rem_euclid(tau)
        } else {
            -(start_angle_rad - end_angle_rad).rem_euclid(tau)
        };
        Self {
            centre,
            radius_mm: start.distance_to(centre),
            start_angle_rad,
            sweep_rad,
        }
    }

    /// The points where the arc reaches its extreme X or Y, among the four
    /// axis directions from the centre that fall inside the sweep. With
    /// the arc's two end points they bound it.
    pub fn axis_extremes(self) -> impl Iterator<Item = Point> {
        let tau = std::f64::consts::TAU;
        (0..4u8).filter_map(move |k| {
            let angle = f64::from(k) * tau / 4.0;
            let from_start = if self.sweep_rad > 0.0 {
                (angle - self.start_angle_rad).rem_euclid(tau)
            } else {
                (self.start_angle_rad - angle).rem_euclid(tau)
            };
            (from_start <= self.sweep_rad.abs())
                .then(|| self.centre + Vec2::new(angle.cos(), angle.sin()) * self.radius_mm)
        })
    }
}

impl Segment {
    /// True when the segment is a straight line.
    #[must_use]
    pub fn is_line(&self) -> bool {
        self.bulge.abs() < BULGE_EPS
    }

    /// The arc geometry, or `None` for a straight or zero-length segment.
    #[must_use]
    pub fn arc(&self) -> Option<Arc> {
        if self.is_line() {
            return None;
        }
        let chord = self.end - self.start;
        let chord_len = chord.length();
        if chord_len <= EPS_MM {
            return None;
        }
        let b = self.bulge;
        // The centre lies on the chord's perpendicular bisector, left of
        // travel for a CCW arc under a half turn, at (c/2)·(1 − b²)/(2b).
        let mid = self.start + chord * 0.5;
        let offset = chord_len * 0.5 * (1.0 - b * b) / (2.0 * b);
        let centre = mid + chord.perp() * (offset / chord_len);
        let radius_mm = chord_len * (1.0 + b * b) / (4.0 * b.abs());
        let to_start = self.start - centre;
        Some(Arc {
            centre,
            radius_mm,
            start_angle_rad: to_start.y.atan2(to_start.x),
            sweep_rad: 4.0 * b.atan(),
        })
    }

    /// Length along the segment, mm.
    #[must_use]
    pub fn length_mm(&self) -> f64 {
        match self.arc() {
            Some(arc) => arc.radius_mm * arc.sweep_rad.abs(),
            None => self.start.distance_to(self.end),
        }
    }

    /// Position and unit tangent (direction of travel) at `distance_mm`
    /// from the start, clamped to the segment. `None` for a zero-length
    /// segment.
    #[must_use]
    pub fn point_at(&self, distance_mm: f64) -> Option<(Point, Vec2)> {
        let length = self.length_mm();
        let s = clamp_nan_safe(distance_mm, length);
        match self.arc() {
            Some(arc) => {
                let dir = arc.sweep_rad.signum();
                let angle = arc.start_angle_rad + dir * s / arc.radius_mm;
                let radial = Vec2::new(angle.cos(), angle.sin());
                Some((arc.centre + radial * arc.radius_mm, radial.perp() * dir))
            }
            None => {
                let tangent = (self.end - self.start).normalized()?;
                Some((self.start + tangent * s, tangent))
            }
        }
    }

    /// The pieces of the segment that lie outside every disc of
    /// `radius_mm` about one of `centres`, mm, in order along it and
    /// running the same way; an arc's pieces are arcs of the same circle.
    /// A piece no longer than [`EPS_MM`] is dropped, so a segment wholly
    /// inside the discs has none. With no centres, or a radius that is not
    /// positive, the segment is its own one piece.
    #[must_use]
    pub fn outside_discs(&self, centres: &[Point], radius_mm: f64) -> Vec<Segment> {
        let length_mm = self.length_mm();
        if centres.is_empty() || radius_mm.is_nan() || radius_mm <= 0.0 {
            return vec![*self];
        }
        if length_mm <= EPS_MM {
            let inside = centres
                .iter()
                .any(|c| self.start.distance_to(*c) < radius_mm);
            return if inside { Vec::new() } else { vec![*self] };
        }
        // The stretches inside a disc, as fractions of the length.
        let mut inside: Vec<(f64, f64)> = centres
            .iter()
            .flat_map(|&c| self.inside_disc(c, radius_mm))
            .filter(|(a, b)| b > a)
            .collect();
        inside.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut pieces = Vec::new();
        let mut from = 0.0_f64;
        for (a, b) in inside.into_iter().chain(std::iter::once((1.0, 1.0))) {
            if (a - from) * length_mm > EPS_MM {
                pieces.extend(self.piece(from, a));
            }
            from = from.max(b);
        }
        pieces
    }

    /// The stretches of the segment inside the disc of `radius_mm` about
    /// `centre`, as fractions of its length, clamped to `[0, 1]`: at most
    /// one for a line, two for an arc whose sweep wraps past the disc.
    fn inside_disc(&self, centre: Point, radius_mm: f64) -> Vec<(f64, f64)> {
        let clamp = |(a, b): (f64, f64)| (a.clamp(0.0, 1.0), b.clamp(0.0, 1.0));
        match self.arc() {
            None => {
                // |start + f·d − centre|² = r², a quadratic in f.
                let d = self.end - self.start;
                let w = self.start - centre;
                let (a, b, c) = (d.dot(d), 2.0 * d.dot(w), w.dot(w) - radius_mm * radius_mm);
                let disc = b * b - 4.0 * a * c;
                if a <= 0.0 || disc <= 0.0 {
                    return Vec::new();
                }
                let root = disc.sqrt();
                vec![clamp(((-b - root) / (2.0 * a), (-b + root) / (2.0 * a)))]
            }
            Some(arc) => {
                let to_centre = centre - arc.centre;
                let gap_mm = to_centre.length();
                let r = arc.radius_mm;
                if gap_mm <= EPS_MM {
                    return if r < radius_mm {
                        vec![(0.0, 1.0)]
                    } else {
                        Vec::new()
                    };
                }
                // A point of the circle at angle φ is inside the disc when
                // cos(φ − α) ≥ k, α the direction to `centre`.
                let k = (r * r + gap_mm * gap_mm - radius_mm * radius_mm) / (2.0 * r * gap_mm);
                if k >= 1.0 {
                    return Vec::new();
                }
                let half_rad = k.max(-1.0).acos();
                let sweep_rad = arc.sweep_rad.abs();
                let tau = std::f64::consts::TAU;
                // The angle travelled from the start to α, in the sweep's
                // direction.
                let alpha = to_centre.y.atan2(to_centre.x);
                let toward =
                    (arc.sweep_rad.signum() * (alpha - arc.start_angle_rad)).rem_euclid(tau);
                [-tau, 0.0, tau]
                    .into_iter()
                    .map(|turn| (toward + turn - half_rad, toward + turn + half_rad))
                    .filter(|&(a, b)| b > 0.0 && a < sweep_rad)
                    .map(|(a, b)| clamp((a / sweep_rad, b / sweep_rad)))
                    .collect()
            }
        }
    }

    /// The part of the segment from fraction `from` to `to` of its length,
    /// running the same way; an arc's part is an arc of the same circle.
    /// `None` for a zero-length segment cut inside its ends.
    #[must_use]
    pub fn piece(&self, from: f64, to: f64) -> Option<Segment> {
        let length_mm = self.length_mm();
        let at = |f: f64| match f {
            f if f <= 0.0 => Some(self.start),
            f if f >= 1.0 => Some(self.end),
            f => self.point_at(f * length_mm).map(|(p, _)| p),
        };
        let (start, end) = (at(from)?, at(to)?);
        let bulge = match self.arc() {
            Some(arc) => (arc.sweep_rad * (to - from) / 4.0).tan(),
            None => 0.0,
        };
        Some(Segment { start, end, bulge })
    }

    /// The two halves of an arc past a half turn (|bulge| > 1): the
    /// [`Segment::piece`]s on either side of its middle, arcs of the same
    /// circle that each sweep less than a half turn, so the split is
    /// exact. `None` for any other segment, including one too short to be
    /// an arc ([`Segment::arc`]) whatever its bulge.
    pub(crate) fn halves_past_half_turn(&self) -> Option<(Segment, Segment)> {
        let past_half_turn = self.bulge.abs() > 1.0;
        if !past_half_turn || self.arc().is_none() {
            return None;
        }
        self.piece(0.0, 0.5).zip(self.piece(0.5, 1.0))
    }
}

/// How many equal chords replace `arc` so none strays more than
/// `tolerance_mm` (positive) from it: a chord spanning θ has sagitta
/// r·(1 − cos(θ/2)), so θ ≤ 2·acos(1 − tolerance/r). At least one.
#[allow(
    clippy::cast_possible_truncation,
    reason = "a chord count: at most a full turn over the step, which the tolerance floor bounds"
)]
fn chord_count(arc: Arc, tolerance_mm: f64) -> usize {
    let max_step_rad = 2.0 * (1.0 - tolerance_mm / arc.radius_mm).clamp(-1.0, 1.0).acos();
    if max_step_rad <= 0.0 {
        // The radius is so large next to the tolerance that the bow of the
        // whole arc is below it (1 − tolerance/r rounds to 1).
        return 1;
    }
    (arc.sweep_rad.abs() / max_step_rad).ceil().max(1.0) as usize
}

/// `value` limited to `[0, max]`. Unlike `f64::clamp`, it does not panic
/// when `max` is NaN, which an overflowing transform can produce; the
/// result is then `value` limited below by 0.
fn clamp_nan_safe(value: f64, max: f64) -> f64 {
    value.min(max).max(0.0)
}

/// An open or closed sequence of line and arc segments, millimetres, Y-up.
/// On an open polyline the last vertex's bulge is unused.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Polyline {
    vertices: Vec<Vertex>,
    closed: bool,
}

impl Polyline {
    /// This closed polyline without its spikes within `tolerance_mm`
    /// (`without_spikes_within`): vertices where the line runs out and
    /// back along itself, enclosing nothing, as a drawing's flattened
    /// curves can where a handle overshoots. An open polyline, or one of
    /// fewer than four vertices, is returned as it is.
    #[must_use]
    pub fn without_spikes(&self, tolerance_mm: f64) -> Self {
        if !self.closed || self.vertices.len() < 4 {
            return self.clone();
        }
        Self::new(
            without_spikes_within(self.vertices.iter().copied(), tolerance_mm),
            true,
        )
    }

    /// A polyline through `vertices`; `closed` adds the segment from the
    /// last vertex back to the first.
    #[must_use]
    pub fn new(vertices: Vec<Vertex>, closed: bool) -> Self {
        Self { vertices, closed }
    }

    /// A closed axis-aligned rectangle, counter-clockwise from `min`.
    #[must_use]
    pub fn rect(min: Point, width_mm: f64, height_mm: f64) -> Self {
        let (x0, y0, x1, y1) = (min.x, min.y, min.x + width_mm, min.y + height_mm);
        Self::new(
            vec![
                Vertex::line(x0, y0),
                Vertex::line(x1, y0),
                Vertex::line(x1, y1),
                Vertex::line(x0, y1),
            ],
            true,
        )
    }

    /// A closed counter-clockwise circle made of two half-circle arcs,
    /// starting at the point on +X from `centre`.
    #[must_use]
    pub fn circle(centre: Point, radius_mm: f64) -> Self {
        Self::new(
            vec![
                Vertex::new(centre.x + radius_mm, centre.y, 1.0),
                Vertex::new(centre.x - radius_mm, centre.y, 1.0),
            ],
            true,
        )
    }

    /// The vertices in order.
    #[must_use]
    pub fn vertices(&self) -> &[Vertex] {
        &self.vertices
    }

    /// True when the last vertex connects back to the first.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// The segments in order, including the closing segment of a closed
    /// polyline.
    pub fn segments(&self) -> impl Iterator<Item = Segment> + '_ {
        let open = self
            .vertices
            .iter()
            .zip(self.vertices.iter().skip(1))
            .map(|(a, b)| Segment {
                start: a.point(),
                end: b.point(),
                bulge: a.bulge,
            });
        let closing = match (self.closed, self.vertices.first(), self.vertices.last()) {
            (true, Some(first), Some(last)) if self.vertices.len() > 1 => Some(Segment {
                start: last.point(),
                end: first.point(),
                bulge: last.bulge,
            }),
            _ => None,
        };
        open.chain(closing)
    }

    /// Total length along all segments, mm.
    #[must_use]
    pub fn length_mm(&self) -> f64 {
        self.segments().map(|s| s.length_mm()).sum()
    }

    /// Signed enclosed area, mm²: positive when counter-clockwise, negative
    /// when clockwise, 0 for an open polyline.
    #[must_use]
    pub fn signed_area_mm2(&self) -> f64 {
        let Some(origin) = self.vertices.first().filter(|_| self.closed) else {
            return 0.0;
        };
        let origin = origin.point();
        self.segments()
            .map(|seg| {
                // Shoelace term for the chord, plus the circular segment
                // between chord and arc, which is signed with the sweep.
                // Taken about the first vertex, not the origin: far from
                // the origin, products of absolute coordinates cancel
                // catastrophically.
                let chord = (seg.start - origin).cross(seg.end - origin) / 2.0;
                let bow = seg.arc().map_or(0.0, |a| {
                    a.radius_mm * a.radius_mm / 2.0 * (a.sweep_rad - a.sweep_rad.sin())
                });
                chord + bow
            })
            .sum()
    }

    /// The tight bounding rectangle, including arc extremes; `None` when
    /// there are no vertices.
    #[must_use]
    pub fn bounds(&self) -> Option<Rect> {
        let first = self.vertices.first()?;
        let mut rect = Rect::from_point(first.point());
        for seg in self.segments() {
            rect = rect.including(seg.start).including(seg.end);
            if let Some(arc) = seg.arc() {
                for extreme in arc.axis_extremes() {
                    rect = rect.including(extreme);
                }
            }
        }
        Some(rect)
    }

    /// The largest absolute X or Y the polyline reaches, arc extremes
    /// included, mm; 0 with no vertices, and infinite when any coordinate
    /// is not a finite number. Compare it with [`crate::MAX_COORDINATE_MM`].
    #[must_use]
    pub fn reach_mm(&self) -> f64 {
        let mut reach: f64 = 0.0;
        let mut include = |p: Point| {
            for v in [p.x, p.y] {
                reach = if v.is_finite() {
                    reach.max(v.abs())
                } else {
                    f64::INFINITY
                };
            }
        };
        for v in &self.vertices {
            include(v.point());
        }
        for seg in self.segments() {
            if let Some(arc) = seg.arc() {
                if !arc.radius_mm.is_finite() {
                    return f64::INFINITY;
                }
                arc.axis_extremes().for_each(&mut include);
            }
        }
        reach
    }

    /// Position and unit tangent at `distance_mm` along the polyline. A
    /// closed polyline wraps the distance modulo its length; an open one
    /// clamps it. `None` when the polyline has zero length.
    #[must_use]
    pub fn point_at(&self, distance_mm: f64) -> Option<(Point, Vec2)> {
        let length = self.length_mm();
        if length <= EPS_MM {
            return None;
        }
        let target = if self.closed {
            distance_mm.rem_euclid(length)
        } else {
            clamp_nan_safe(distance_mm, length)
        };
        let mut walked = 0.0;
        let mut last = None;
        for seg in self.segments() {
            let seg_len = seg.length_mm();
            if seg_len <= EPS_MM {
                continue;
            }
            if target <= walked + seg_len {
                return seg.point_at(target - walked);
            }
            walked += seg_len;
            last = Some(seg);
        }
        // Rounding left `target` a hair past the summed length.
        last.and_then(|seg| seg.point_at(seg.length_mm()))
    }

    /// The same path with every arc replaced by chords, none further than
    /// `tolerance_mm` from the arc (floored at [`EPS_MM`]); line segments
    /// and vertices pass through unchanged, so every output vertex has a
    /// bulge of 0 and every input vertex is still present.
    #[must_use]
    pub fn with_arcs_flattened(&self, tolerance_mm: f64) -> Polyline {
        let vertices = self
            .flattened_with_sources(tolerance_mm)
            .into_iter()
            .map(|(p, _)| Vertex::line(p.x, p.y))
            .collect();
        Polyline::new(vertices, self.closed)
    }

    /// The vertices of [`Polyline::with_arcs_flattened`], each with the
    /// arc its outgoing chord is part of: the index of the segment that
    /// arc is in [`Polyline::segments`], and the arc. `None` where the
    /// outgoing segment is a line, or there is none (an open polyline's
    /// last vertex). The boolean that keeps arcs maps its output back to
    /// these (`crate::boolean_arcs`).
    pub(crate) fn flattened_with_sources(
        &self,
        tolerance_mm: f64,
    ) -> Vec<(Point, Option<(usize, Arc)>)> {
        let tolerance_mm = tolerance_mm.max(EPS_MM);
        let mut vertices = Vec::with_capacity(self.vertices.len());
        for (index, seg) in self.segments().enumerate() {
            match seg.arc() {
                Some(arc) => {
                    vertices.push((seg.start, Some((index, arc))));
                    let steps = chord_count(arc, tolerance_mm);
                    for i in 1..steps {
                        let angle =
                            arc.start_angle_rad + arc.sweep_rad * (i as f64) / (steps as f64);
                        let p = arc.centre + Vec2::new(angle.cos(), angle.sin()) * arc.radius_mm;
                        vertices.push((p, Some((index, arc))));
                    }
                }
                None => vertices.push((seg.start, None)),
            }
        }
        // `segments` starts one at every vertex but the last of an open
        // polyline (and at none of a lone vertex); keep those too.
        let covered = if self.closed && self.vertices.len() > 1 {
            self.vertices.len()
        } else {
            self.vertices.len().saturating_sub(1)
        };
        for v in self.vertices.iter().skip(covered) {
            vertices.push((v.point(), None));
        }
        vertices
    }

    /// The same path with no arc past a half turn (#694). Each arc with
    /// |bulge| > 1 is replaced by its two halves ([`Segment::piece`] on
    /// either side of its middle), so the path is unchanged and
    /// gains a vertex at the middle of each such arc. A bulge past 1 on a
    /// segment too short to be an arc ([`Segment::arc`]) becomes 0, the
    /// line every other reading of it takes. So does one on an open
    /// polyline's last vertex, which starts no segment. A half circle
    /// whose bulge rounding left within 1e-12 of ±1
    /// is held to ±1 rather than split. Other vertices are kept as they
    /// are, and a polyline with no bulge past 1 comes back equal.
    #[must_use]
    pub fn with_arcs_within_half_turns(&self) -> Polyline {
        let past = |v: &Vertex| v.bulge.abs() > 1.0;
        if !self.vertices.iter().any(past) {
            return self.clone();
        }
        let mut vertices = Vec::with_capacity(self.vertices.len() * 2);
        for (i, v) in self.vertices.iter().enumerate() {
            if !past(v) {
                vertices.push(*v);
                continue;
            }
            if v.bulge.abs() <= 1.0 + HALF_TURN_BULGE_NOISE {
                vertices.push(Vertex::new(v.x, v.y, v.bulge.signum()));
                continue;
            }
            let next = match self.vertices.get(i + 1) {
                Some(next) => Some(next),
                None if self.closed => self.vertices.first(),
                None => None,
            };
            let halves = next.and_then(|end| {
                Segment {
                    start: v.point(),
                    end: end.point(),
                    bulge: v.bulge,
                }
                .halves_past_half_turn()
            });
            match halves {
                Some((first, second)) => {
                    vertices.push(Vertex::new(v.x, v.y, first.bulge));
                    vertices.push(Vertex::new(second.start.x, second.start.y, second.bulge));
                }
                None => vertices.push(Vertex::new(v.x, v.y, 0.0)),
            }
        }
        Polyline::new(vertices, self.closed)
    }

    /// The same path traversed in the opposite direction, with each arc's
    /// bulge negated and the vertex order reversed.
    #[must_use]
    pub fn reversed(&self) -> Polyline {
        // Segment i (v[i] → v[i+1], bulge b[i]) becomes the segment that
        // starts at v[i+1]. Reversing the bulges and rotating left by one
        // lines each negated bulge up with its new start vertex.
        let mut bulges: Vec<f64> = self.vertices.iter().rev().map(|v| -v.bulge).collect();
        if !bulges.is_empty() {
            bulges.rotate_left(1);
        }
        if !self.closed
            && let Some(last) = bulges.last_mut()
        {
            *last = 0.0;
        }
        let vertices = self
            .vertices
            .iter()
            .rev()
            .zip(bulges)
            .map(|(v, bulge)| Vertex::new(v.x, v.y, bulge))
            .collect();
        Polyline::new(vertices, self.closed)
    }
}

/// The `vertices` of a closed polyline less its spikes: a vertex between
/// two straight segments where the line runs out and straight back along
/// itself, within [`EPS_MM`], encloses nothing, and goes; so does a vertex
/// repeated, whose segment's bulge the vertex before it takes. A spike
/// meets itself, so the polyline is no [`crate::Contour`] until they are
/// gone. i_overlay leaves such spikes where a clip's edge runs along a
/// subject's edge a rounding error off it (#464), and cavalier_contours
/// where it trims away a short side's inward offset (#513). Removing one
/// can make another, so the walk backs up after each. Fewer than four
/// vertices are left as they are: a triangle with a spike encloses no
/// area, and its caller drops it.
pub(crate) fn without_spikes(vertices: impl IntoIterator<Item = Vertex>) -> Vec<Vertex> {
    // `b` between `a` and `c` is a spike, or `b` repeats `a`.
    without_spikes_by(vertices, |a: Vertex, b: Vertex, c: Vertex| {
        let ab = b.point() - a.point();
        let length = ab.length();
        let straight = a.bulge.abs() < BULGE_EPS && b.bulge.abs() < BULGE_EPS;
        length <= EPS_MM
            || (straight
                && ab.dot(c.point() - b.point()) < 0.0
                && (ab.cross(c.point() - a.point()) / length).abs() <= EPS_MM)
    })
}

/// [`without_spikes`] with a spike's tip within `tolerance_mm` of the
/// line between its neighbours: the sliver it makes is no wider than
/// that. A drawing's curves, once flattened, can double back a few
/// micrometres and cross themselves where a curve's handle overshoots,
/// which a cutter cannot tell from a line; the leg out to such a tip can
/// be far shorter than the leg back, so the width is measured across
/// the sliver, from the tip.
pub(crate) fn without_spikes_within(
    vertices: impl IntoIterator<Item = Vertex>,
    tolerance_mm: f64,
) -> Vec<Vertex> {
    let tolerance_mm = tolerance_mm.max(EPS_MM);
    without_spikes_by(vertices, |a: Vertex, b: Vertex, c: Vertex| {
        let ab = b.point() - a.point();
        let ac = c.point() - a.point();
        let straight = a.bulge.abs() < BULGE_EPS && b.bulge.abs() < BULGE_EPS;
        let across = ac.length();
        // Out and straight back to where it began encloses nothing.
        let width = if across > EPS_MM {
            (ac.cross(ab) / across).abs()
        } else {
            0.0
        };
        ab.length() <= EPS_MM
            || (straight && ab.dot(c.point() - b.point()) < 0.0 && width <= tolerance_mm)
    })
}

/// The walk of [`without_spikes`], with `spike` saying whether `b`
/// between `a` and `c` is one.
fn without_spikes_by(
    vertices: impl IntoIterator<Item = Vertex>,
    spike: impl Fn(Vertex, Vertex, Vertex) -> bool,
) -> Vec<Vertex> {
    let mut out: Vec<Vertex> = Vec::new();
    for v in vertices {
        out.push(v);
        while let [.., a, b, c] = out[..] {
            if !spike(a, b, c) {
                break;
            }
            out.truncate(out.len() - 3);
            out.push(Vertex {
                bulge: b.bulge,
                ..a
            });
            out.push(c);
        }
    }
    // The seam: the last vertices and the first.
    while let [first, second, .., y, z] = out[..] {
        if spike(y, z, first) {
            out.pop();
            if let Some(last) = out.last_mut() {
                last.bulge = z.bulge;
            }
        } else if spike(z, first, second) {
            out.remove(0);
            if let Some(last) = out.last_mut() {
                last.bulge = first.bulge;
            }
        } else {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assert_approx_eq;
    use crate::point::approx_eq;
    use std::f64::consts::PI;

    const TOL: f64 = 1e-9;

    #[test]
    fn closed_rect_has_expected_length() {
        let rect = Polyline::rect(Point::new(0.0, 0.0), 100.0, 50.0);
        assert_approx_eq!(rect.length_mm(), 300.0, TOL);
    }

    #[test]
    fn open_rect_omits_closing_segment() {
        let rect = Polyline::rect(Point::new(0.0, 0.0), 100.0, 50.0);
        let open = Polyline::new(rect.vertices().to_vec(), false);
        assert_approx_eq!(open.length_mm(), 250.0, TOL);
    }

    #[test]
    fn circle_length_and_area() {
        let c = Polyline::circle(Point::new(5.0, 5.0), 10.0);
        assert_approx_eq!(c.length_mm(), 2.0 * PI * 10.0, TOL);
        assert_approx_eq!(c.signed_area_mm2(), PI * 100.0, TOL);
    }

    #[test]
    fn circle_bounds_include_arc_extremes() {
        let b = Polyline::circle(Point::new(5.0, 5.0), 10.0)
            .bounds()
            .unwrap();
        assert_approx_eq!(b.min.x, -5.0, TOL);
        assert_approx_eq!(b.min.y, -5.0, TOL);
        assert_approx_eq!(b.max.x, 15.0, TOL);
        assert_approx_eq!(b.max.y, 15.0, TOL);
    }

    #[test]
    fn arc_from_ends_sweeps_the_given_way() {
        let (start, end, centre) = (
            Point::new(0.0, 0.0),
            Point::new(20.0, 0.0),
            Point::new(10.0, 0.0),
        );
        // Clockwise from the left goes over the top.
        let cw = Arc::from_ends(start, end, centre, false);
        assert_approx_eq!(cw.radius_mm, 10.0, TOL);
        assert_approx_eq!(cw.sweep_rad, -PI, TOL);
        let top = cw.axis_extremes().map(|p| p.y).fold(f64::MIN, f64::max);
        assert_approx_eq!(top, 10.0, TOL);
        // Counter-clockwise goes under.
        let ccw = Arc::from_ends(start, end, centre, true);
        assert_approx_eq!(ccw.sweep_rad, PI, TOL);
        let bottom = ccw.axis_extremes().map(|p| p.y).fold(f64::MAX, f64::min);
        assert_approx_eq!(bottom, -10.0, TOL);
        // Ending where it starts sweeps nothing.
        assert_approx_eq!(
            Arc::from_ends(start, start, centre, true).sweep_rad,
            0.0,
            TOL
        );
    }

    #[test]
    fn reversed_circle_is_clockwise_and_same_shape() {
        let c = Polyline::circle(Point::new(0.0, 0.0), 10.0);
        let r = c.reversed();
        assert_approx_eq!(r.signed_area_mm2(), -PI * 100.0, TOL);
        let b = r.bounds().unwrap();
        assert_approx_eq!(b.width_mm(), 20.0, TOL);
        assert_approx_eq!(b.height_mm(), 20.0, TOL);
        assert_eq!(r.reversed(), c);
    }

    #[test]
    fn point_at_tangent_is_unit_and_along_segment() {
        // Line segment: (0,0) → (100,0), then a CCW quarter arc to (110,10)
        // about (100,10), then lines back.
        let quarter = (PI / 8.0).tan();
        let p = Polyline::new(
            vec![
                Vertex::line(0.0, 0.0),
                Vertex::new(100.0, 0.0, quarter),
                Vertex::line(110.0, 10.0),
                Vertex::line(0.0, 10.0),
            ],
            true,
        );

        let (pt, tan) = p.point_at(30.0).unwrap();
        assert_approx_eq!(tan.length(), 1.0, TOL);
        assert_approx_eq!(pt.x, 30.0, TOL);
        assert_approx_eq!(pt.y, 0.0, TOL);
        assert_approx_eq!(tan.x, 1.0, TOL);
        assert_approx_eq!(tan.y, 0.0, TOL);

        // Halfway round the arc: 45° from the start angle of −90°.
        let arc_len = PI / 2.0 * 10.0;
        let (pt, tan) = p.point_at(100.0 + arc_len / 2.0).unwrap();
        let s = std::f64::consts::FRAC_1_SQRT_2;
        assert_approx_eq!(tan.length(), 1.0, TOL);
        assert_approx_eq!(pt.x, 100.0 + 10.0 * s, TOL);
        assert_approx_eq!(pt.y, 10.0 - 10.0 * s, TOL);
        // CCW travel: tangent is the radius rotated +90°.
        assert_approx_eq!(tan.x, s, TOL);
        assert_approx_eq!(tan.y, s, TOL);
        // Tangent is perpendicular to the radius.
        assert_approx_eq!((pt - Point::new(100.0, 10.0)).dot(tan), 0.0, TOL);
    }

    #[test]
    fn point_at_wraps_on_closed_and_clamps_on_open() {
        let rect = Polyline::rect(Point::new(0.0, 0.0), 100.0, 50.0);
        let (pt, _) = rect.point_at(310.0).unwrap();
        assert_approx_eq!(pt.x, 10.0, TOL);
        assert_approx_eq!(pt.y, 0.0, TOL);

        let open = Polyline::new(rect.vertices().to_vec(), false);
        let (pt, _) = open.point_at(1000.0).unwrap();
        assert_approx_eq!(pt.x, 0.0, TOL);
        assert_approx_eq!(pt.y, 50.0, TOL);
    }

    #[test]
    fn clockwise_arc_tangent_points_along_travel() {
        let p = Polyline::new(
            vec![Vertex::new(10.0, 0.0, -1.0), Vertex::line(-10.0, 0.0)],
            false,
        );
        // CW half circle from (10,0) to (-10,0) passes through (0,-10).
        let (pt, tan) = p.point_at(PI * 5.0).unwrap();
        assert_approx_eq!(pt.x, 0.0, TOL);
        assert_approx_eq!(pt.y, -10.0, TOL);
        assert_approx_eq!(tan.x, -1.0, TOL);
        assert_approx_eq!(tan.y, 0.0, TOL);
    }

    /// #59: the shoelace sum stays accurate far from the origin, where
    /// products of absolute coordinates cancel catastrophically.
    #[test]
    fn area_is_accurate_far_from_origin() {
        let r = Polyline::rect(Point::new(1e9, 1e9), 80.0, 50.0);
        let area = r.signed_area_mm2();
        assert_approx_eq!(area, 4000.0, 4000.0 * 1e-6);
    }

    /// #59: a NaN length reaches `point_at`'s clamp through an overflowing
    /// transform; it must not panic a library crate.
    #[test]
    fn point_at_with_nan_length_does_not_panic() {
        let seg = Segment {
            start: Point::new(0.0, 0.0),
            end: Point::new(f64::NAN, 0.0),
            bulge: 0.0,
        };
        let _ = seg.point_at(1.0);
        let open = Polyline::new(
            vec![Vertex::line(0.0, 0.0), Vertex::line(f64::NAN, 0.0)],
            false,
        );
        let _ = open.point_at(1.0);
    }

    #[test]
    fn flattened_arcs_stay_within_tolerance() {
        let centre = Point::new(3.0, -2.0);
        let flat = Polyline::circle(centre, 20.0).with_arcs_flattened(0.01);
        assert!(flat.is_closed());
        assert!(flat.vertices().len() > 8);
        for seg in flat.segments() {
            assert!(seg.is_line(), "no bulge survives flattening: {seg:?}");
            assert_approx_eq!(seg.start.distance_to(centre), 20.0, TOL);
            let mid = seg.start + (seg.end - seg.start) * 0.5;
            let sagitta = 20.0 - mid.distance_to(centre);
            assert!(
                (0.0..=0.01).contains(&sagitta),
                "chord midpoint is {sagitta} mm off the arc"
            );
        }
        // Coarser tolerance, fewer chords; never fewer than the vertices.
        let coarse = Polyline::circle(centre, 20.0).with_arcs_flattened(1.0);
        assert!(coarse.vertices().len() < flat.vertices().len());
        assert!(coarse.vertices().len() >= 2);
    }

    #[test]
    fn flattening_keeps_lines_and_open_ends() {
        let quarter = (PI / 8.0).tan();
        let open = Polyline::new(
            vec![
                Vertex::line(0.0, 0.0),
                Vertex::new(100.0, 0.0, quarter),
                Vertex::line(110.0, 10.0),
            ],
            false,
        );
        let flat = open.with_arcs_flattened(0.01);
        assert!(!flat.is_closed());
        let v = flat.vertices();
        assert_eq!(v.first().map(|x| x.point()), Some(Point::new(0.0, 0.0)));
        assert_eq!(v.last().map(|x| x.point()), Some(Point::new(110.0, 10.0)));
        assert!(
            v.iter()
                .any(|x| approx_eq(x.x, 100.0, TOL) && approx_eq(x.y, 0.0, TOL))
        );
        assert!(v.len() > 3);
        assert_approx_eq!(flat.length_mm(), open.length_mm(), 0.05);
        // A polyline of lines only is unchanged.
        let rect = Polyline::rect(Point::new(0.0, 0.0), 10.0, 5.0);
        assert_eq!(rect.with_arcs_flattened(0.01), rect);
    }

    #[test]
    fn polyline_round_trips_through_json() {
        let c = Polyline::circle(Point::new(1.0, 2.0), 3.0);
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<Polyline>(&json).unwrap(), c);
    }

    fn assert_point(p: Point, x: f64, y: f64) {
        assert!(
            approx_eq(p.x, x, 1e-9) && approx_eq(p.y, y, 1e-9),
            "{p:?} is not ({x}, {y})"
        );
    }

    /// A line from (0, 0) to (10, 0) less the discs of radius 2 about
    /// (5, 0) and (10, 0): the pieces from 0 to 3 and from 7 to 8, the
    /// same way as the line.
    #[test]
    fn line_outside_discs_keeps_the_stretches_between_them() {
        let line = Segment {
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 0.0),
            bulge: 0.0,
        };
        let pieces = line.outside_discs(&[Point::new(10.0, 0.0), Point::new(5.0, 0.0)], 2.0);
        assert_eq!(pieces.len(), 2, "{pieces:?}");
        assert_point(pieces[0].start, 0.0, 0.0);
        assert_point(pieces[0].end, 3.0, 0.0);
        assert_point(pieces[1].start, 7.0, 0.0);
        assert_point(pieces[1].end, 8.0, 0.0);
        assert!(pieces.iter().all(Segment::is_line));
        // A disc that misses the line, and none at all, keep it whole.
        assert_eq!(line.outside_discs(&[Point::new(5.0, 3.0)], 2.0), vec![line]);
        assert_eq!(line.outside_discs(&[], 2.0), vec![line]);
        // A disc that holds it leaves nothing.
        assert!(line.outside_discs(&[Point::new(5.0, 0.0)], 6.0).is_empty());
    }

    /// The upper half of the unit circle about the origin, counter-
    /// clockwise from (1, 0), less the disc of radius √2 about (0, 1)
    /// (which reaches the circle at (±1, 0)): nothing. Less the disc of
    /// radius 2·sin(π/8) about (0, 1), the circle within π/4 of the top:
    /// two quarter-turn-less-π/4 arcs of the same circle, each the
    /// original's direction.
    #[test]
    fn arc_outside_discs_keeps_arcs_of_the_same_circle() {
        let upper = Segment {
            start: Point::new(1.0, 0.0),
            end: Point::new(-1.0, 0.0),
            bulge: 1.0,
        };
        let top = Point::new(0.0, 1.0);
        assert!(
            upper
                .outside_discs(&[top], 2.0_f64.sqrt() + 1e-9)
                .is_empty()
        );
        let pieces = upper.outside_discs(&[top], 2.0 * (PI / 8.0).sin());
        assert_eq!(pieces.len(), 2, "{pieces:?}");
        let (c, s) = ((PI / 4.0).cos(), (PI / 4.0).sin());
        assert_point(pieces[0].start, 1.0, 0.0);
        assert_point(pieces[0].end, c, s);
        assert_point(pieces[1].start, -c, s);
        assert_point(pieces[1].end, -1.0, 0.0);
        for piece in &pieces {
            let arc = piece.arc().unwrap();
            assert_approx_eq!(arc.radius_mm, 1.0, TOL);
            assert_approx_eq!(arc.sweep_rad, PI / 4.0, TOL);
        }
        // Clockwise the other way round: the same stretches, reversed.
        let upper_cw = Segment {
            start: Point::new(-1.0, 0.0),
            end: Point::new(1.0, 0.0),
            bulge: -1.0,
        };
        let pieces = upper_cw.outside_discs(&[top], 2.0 * (PI / 8.0).sin());
        assert_eq!(pieces.len(), 2, "{pieces:?}");
        assert_point(pieces[0].end, -c, s);
        assert_point(pieces[1].start, c, s);
    }

    /// An arc of three quarters of a turn whose start and end both lie in
    /// one disc: the disc cuts it at both ends, leaving the middle.
    #[test]
    fn arc_wrapping_past_a_disc_keeps_its_middle() {
        // From (0, -1) counter-clockwise round to (-1, 0): 270°.
        let arc = Segment {
            start: Point::new(0.0, -1.0),
            end: Point::new(-1.0, 0.0),
            bulge: (3.0 * PI / 8.0).tan(),
        };
        // Radius 1 about (-1, -1) reaches (0, -1) and (-1, 0).
        let pieces = arc.outside_discs(&[Point::new(-1.0, -1.0)], 1.0);
        assert_eq!(pieces.len(), 1, "{pieces:?}");
        assert_point(pieces[0].start, 0.0, -1.0);
        assert_point(pieces[0].end, -1.0, 0.0);
        let pieces = arc.outside_discs(&[Point::new(-1.0, -1.0)], 1.2);
        assert_eq!(pieces.len(), 1, "{pieces:?}");
        assert!(pieces[0].length_mm() < arc.length_mm() - 0.1, "{pieces:?}");
    }

    /// #694: a half circle whose bulge rounding left a few ulps past 1,
    /// as computed arcs often do (tan(π/4) is 0.999…, its inverse 1.000…),
    /// becomes a bulge of exactly ±1, not two quarter arcs, so the path
    /// keeps its vertices. A bulge of 1.000_001 is a real sweep past a
    /// half turn and is split.
    #[test]
    fn half_circle_rounded_past_one_is_held_to_one_not_split() {
        let noisy = Polyline::new(
            vec![
                Vertex::new(0.0, 0.0, 1.000_000_000_000_002),
                Vertex::new(10.0, 0.0, -1.000_000_000_000_036),
            ],
            true,
        );
        let held = noisy.with_arcs_within_half_turns();
        assert_eq!(held.vertices().len(), 2, "{held:?}");
        assert_eq!(held.vertices()[0].bulge, 1.0);
        assert_eq!(held.vertices()[1].bulge, -1.0);
        let past = Polyline::new(
            vec![Vertex::new(0.0, 0.0, 1.000_001), Vertex::line(10.0, 0.0)],
            false,
        );
        assert_eq!(past.with_arcs_within_half_turns().vertices().len(), 3);
    }

    /// #513: a spike between two lines goes, and so does a repeated vertex,
    /// the one before it taking its segment's bulge; a turn back into an
    /// arc is not a spike and stays.
    #[test]
    fn without_spikes_drops_line_spikes_and_repeats_keeping_arcs() {
        // A square whose left side runs down past (0, 5) to a tip 0.001 mm
        // up and straight back, and whose top's last vertex repeats.
        let square = [
            Vertex::line(0.0, 0.0),
            Vertex::line(10.0, 0.0),
            Vertex::line(10.0, 10.0),
            Vertex::line(0.0, 10.0),
            Vertex::new(0.0, 10.0, 0.4),
            Vertex::line(0.0, 5.0),
            Vertex::line(0.0, 5.001),
            Vertex::line(0.0, 5.0),
        ];
        let kept = without_spikes(square);
        assert_eq!(
            kept,
            vec![
                Vertex::line(0.0, 0.0),
                Vertex::line(10.0, 0.0),
                Vertex::line(10.0, 10.0),
                Vertex::new(0.0, 10.0, 0.4),
                Vertex::line(0.0, 5.0),
            ]
        );
        // Out along a line and back along an arc that leaves it at a tangent
        // (`bulge` 1, a half turn): no spike.
        let tear = [
            Vertex::line(0.0, 0.0),
            Vertex::new(10.0, 0.0, 1.0),
            Vertex::line(5.0, 0.0),
            Vertex::line(5.0, -5.0),
        ];
        assert_eq!(without_spikes(tear), tear.to_vec());
    }
}
