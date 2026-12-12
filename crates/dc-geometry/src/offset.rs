// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Parallel offset of contours with round joins, via cavalier_contours in
//! f64 with bulge arcs (`docs/specs/phase-1/design.md`, "Data model →
//! dc-geometry"). Replaces PureCutCNC's Clipper offset; its integer scaling
//! has no counterpart here.

use crate::contour::Contour;
use crate::distance::crossings;
use crate::point::{EPS_MM, Point};
use crate::polyline::{Polyline, Segment, Vertex, without_spikes};
use cavalier_contours::polyline::{PlineCreation, PlineOffsetOptions, PlineSource, PlineSourceMut};
use std::f64::consts::{PI, TAU};

pub(crate) type CavPolyline = cavalier_contours::polyline::Polyline<f64>;

/// Offsets `contour` by `delta_mm`. Positive `delta_mm` moves the contour
/// away from the area it encloses (grows it); negative moves it inward.
/// The rule is the same for a clockwise hole contour, so a hole offset by a
/// negative delta gets smaller. Results keep the input's orientation, and
/// corners become arcs (round joins). An inward offset can split a contour
/// into several or consume it: an empty result means nothing is left.
///
/// `cavalier_contours` sometimes gets an offset wrong at its default
/// tolerances (1e-5 mm for positions, 1e-4 mm for distances), and an
/// offset is then made again until one is right:
///
/// - #465: it can return open pieces, failing to close a loop, where a
///   traced convex curve (its points a little off any one circle) is
///   offset inward by about its radius, so the curve's offset collapses to
///   about a point and the slices there fall foul of its distance check.
///   An open piece is no contour, and dropped it took the whole loop with
///   it (a male Inlay's hole lost its floor).
/// - #466: it can return nothing, or slivers, for an offset that cannot be
///   empty, on a contour of long runs of very short round-join arcs, as a
///   Pocket's rings become after many step-overs round curved, flattened
///   outlines; an island a ring tree grows vanished, or a ring's swept
///   band lost its inside. A result is checked against the area any offset
///   by `δ` of a contour of area `A` and length `L` encloses (`plausible`).
/// - #490: grown round a contour that comes within micrometres of itself
///   (a Pocket ring whose two sides nearly meet), it can return the outline
///   without the loop inside it where it closes round a gap, or that loop
///   alone. A grown result is held to at most `A + L·δ + π·δ²` too, its
///   inside loops counted as holes.
/// - #555: grown round a hole of a letter, whose curve comes back to a
///   sharp point beside a bay, it can return open pieces at every
///   tolerance, which closed by a straight line ran across the round join
///   at the point, nearer the hole than the offset distance. The same
///   contour run the other way round slices differently and closes.
///
/// - A contour heightmap's level areas (2026-12-11): the outline of a
///   traced shore, thousands of short sides each turning at its corner,
///   came back as open pieces at every tolerance and from every retry,
///   grown by the radial leave or by a tool's radius. Closed by a
///   straight line, the pieces enclosed a wrong area, and a Surface
///   Rough laid its rings in one inset and held them to another (S9).
///   The offset is then made by i_overlay's outline instead
///   (`outlined`), which is polygonal and does not fail so.
///
/// The retries, in order: both tolerances at 1e-6, 1e-7, then 1e-8 mm
/// (`RETRY_EPS_MM`); the position tolerance alone at 1e-8 mm
/// (`FINE_POS_EQUAL_EPS_MM`); the contour rid of its redundant vertices;
/// the contour moved by at most 0.1, then 1 µm (`DECIMATE_MM`,
/// `decimated`); then the contour reversed, at the default tolerances and
/// each of the first four, its pieces reversed back (#555). The first
/// result that is closed and plausible is kept; when none is,
/// i_overlay's outline if it is plausible; else the first closed result,
/// else the first. A closed, plausible first result, the usual case, is
/// returned as it was.
///
/// Every piece loses its spikes first (`without_spikes`; #513): shrunk
/// past a short side, `cavalier_contours` can trim the side's offset away
/// but leave a spike where it was, the loop running to a point and
/// straight back, which meets itself. A spike encloses nothing, so the
/// area tests see the same piece.
#[must_use]
pub fn offset(contour: &Contour, delta_mm: f64) -> Vec<Contour> {
    let ccw = contour.is_ccw();
    let defaults = PlineOffsetOptions::default();
    let source = contour.polyline();
    let first = offset_with(source, ccw, delta_mm, &defaults);
    if first.closed && plausible(contour, delta_mm, &first) {
        return first.contours;
    }
    let both = |eps: f64| PlineOffsetOptions {
        pos_equal_eps: eps,
        offset_dist_eps: eps,
        ..PlineOffsetOptions::default()
    };
    let fine = PlineOffsetOptions {
        pos_equal_eps: FINE_POS_EQUAL_EPS_MM,
        ..PlineOffsetOptions::default()
    };
    let mut retries: Vec<(Polyline, PlineOffsetOptions<f64>)> = RETRY_EPS_MM
        .iter()
        .map(|&eps| (source.clone(), both(eps)))
        .collect();
    retries.push((source.clone(), fine.clone()));
    // #611, #637: see `without_redundant_vertices`.
    if let Some(p) = without_redundant_vertices(source, defaults.pos_equal_eps) {
        retries.push((p, PlineOffsetOptions::default()));
    }
    let decimations =
        DECIMATE_MM.map(|eps_mm| (decimated(source, eps_mm), PlineOffsetOptions::default()));
    retries.extend(decimations);
    // #555: the contour the other way round, whose pieces `offset_with`
    // winds its way and are turned back.
    let reversed = source.reversed();
    let backward: Vec<(Polyline, PlineOffsetOptions<f64>)> = std::iter::once(defaults)
        .chain(RETRY_EPS_MM.iter().map(|&eps| both(eps)))
        .chain(std::iter::once(fine))
        .map(|options| (reversed.clone(), options))
        .collect();
    let forward = retries.len();
    retries.extend(backward);
    let mut closed: Option<Vec<Contour>> = None;
    for (k, (polyline, options)) in retries.iter().enumerate() {
        let out = if k < forward {
            offset_with(polyline, ccw, delta_mm, options)
        } else {
            let mut out = offset_with(polyline, !ccw, delta_mm, options);
            out.contours = out.contours.iter().map(Contour::reversed).collect();
            out
        };
        if !out.closed {
            continue;
        }
        if plausible(contour, delta_mm, &out) {
            return out.contours;
        }
        if closed.is_none() {
            closed = Some(out.contours);
        }
    }
    if let Some(out) = outlined(contour, delta_mm)
        && plausible(contour, delta_mm, &out)
    {
        return out.contours;
    }
    match closed {
        Some(contours) if !first.closed => contours,
        _ => first.contours,
    }
}

/// How far, mm, [`outlined`] lets its polygons stand off the true
/// offset: its flattening of the contour's arcs, and the sagitta of the
/// chords it draws a round join with. A tenth of a micrometre, below the
/// 1 µm [`offset`]'s retries already move a contour (`DECIMATE_MM`).
const OUTLINE_DEVIATION_MM: f64 = 1e-4;

/// `contour` offset by `delta_mm` with i_overlay's outline, as
/// [`offset`] gives it: every loop the contour's way round, a loop
/// inside a grown outline (round a bay it closes) told apart by
/// containment. `None` when there is nothing to offset.
///
/// The area the contour encloses is grown (or shrunk, for a negative
/// `delta_mm`) as a polygon on i_overlay's integer grid (i64, scaled to
/// the contour), with round joins of chords whose sagitta is
/// [`OUTLINE_DEVIATION_MM`] and no bevel for a slight turn. Arcs are
/// flattened within that first. The chords lie inside the true offset,
/// so a grown loop falls short of it and a shrunk one comes inside it by
/// no more than about that, and the grid's rounding (measured on a traced
/// shore of 11,000 sides grown by 3.5 mm: every vertex within 0.4 µm of
/// the offset distance). Slower than `cavalier_contours`, and arcs come
/// back as chords: kept for when it has failed.
fn outlined(contour: &Contour, delta_mm: f64) -> Option<Offset> {
    use i_overlay::mesh::float::outline::offset::OutlineOffset;
    use i_overlay::mesh::float::style::{LineJoin, OutlineStyle};
    if !(delta_mm.is_finite() && delta_mm != 0.0) {
        return None;
    }
    let ccw = contour.is_ccw();
    let flat = contour.polyline().with_arcs_flattened(OUTLINE_DEVIATION_MM);
    // i_overlay grows the area a counter-clockwise ring encloses.
    let mut ring: Vec<[f64; 2]> = flat.vertices().iter().map(|v| [v.x, v.y]).collect();
    if !ccw {
        ring.reverse();
    }
    if ring.len() < 3 {
        return None;
    }
    // A chord of angle θ on radius R stands R·θ²/8 off its arc.
    let step = (8.0 * OUTLINE_DEVIATION_MM / delta_mm.abs())
        .sqrt()
        .min(0.5);
    let style = OutlineStyle::new(delta_mm)
        .line_join(LineJoin::Round(step))
        .miter_min_turn(0.0);
    let shapes = ring.outline_as::<i64>(&style);
    let mut contours = Vec::new();
    let mut net_mm2 = 0.0;
    for shape in shapes {
        // Each shape is its outline (counter-clockwise), then its holes.
        for (k, path) in shape.iter().enumerate() {
            let vertices = without_spikes(path.iter().map(|p| Vertex::line(p[0], p[1])));
            let Ok(loop_) = Contour::oriented(Polyline::new(vertices, true)) else {
                continue;
            };
            let area_mm2 = loop_.signed_area_mm2().abs();
            net_mm2 += if k == 0 { area_mm2 } else { -area_mm2 };
            contours.push(if ccw { loop_ } else { loop_.reversed() });
        }
    }
    Some(Offset {
        contours,
        closed: true,
        net_mm2,
    })
}

/// The position and distance tolerances, mm, [`offset`] retries an offset
/// with when `cavalier_contours` gets it wrong at its defaults (1e-5 and
/// 1e-4), finest last (#465).
const RETRY_EPS_MM: [f64; 3] = [1e-6, 1e-7, 1e-8];

/// The position tolerance, mm, of [`offset`]'s next retry, the distance
/// tolerance at its default (#466): small enough to keep apart the ends
/// of round-join arcs a micrometre long, and far above f64's rounding at a
/// few metres.
const FINE_POS_EQUAL_EPS_MM: f64 = 1e-8;

/// How far, mm, [`offset`]'s last retries let the contour move: a tenth of
/// a micrometre, then one, far below any machine's resolution and the
/// flatten tolerance (#466).
const DECIMATE_MM: [f64; 2] = [1e-4, 1e-3];

/// The closed `polyline` with every vertex dropped that it can lose while
/// moving no more than `eps_mm`: arcs whose sagitta is under `eps_mm`
/// become lines, and runs of lines whose inner vertices all lie within
/// `eps_mm` of the line from the run's first vertex to its last become
/// that line. Its first vertex stays.
fn decimated(polyline: &Polyline, eps_mm: f64) -> Polyline {
    let vertices: Vec<Vertex> = polyline
        .segments()
        .map(|s| {
            let sagitta_mm = s.bulge.abs() * s.start.distance_to(s.end) / 2.0;
            let bulge = if sagitta_mm < eps_mm { 0.0 } else { s.bulge };
            Vertex::new(s.start.x, s.start.y, bulge)
        })
        .collect();
    let n = vertices.len();
    let mut kept: Vec<Vertex> = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        let Some(&anchor) = vertices.get(i) else {
            break;
        };
        kept.push(anchor);
        if anchor.bulge != 0.0 {
            i += 1;
            continue;
        }
        // Extend the line from `anchor` over vertices `i + 1 .. j` while
        // every one of them stays within `eps_mm` of it.
        let mut j = i + 1;
        while j < n {
            let (Some(inner), Some(end)) =
                (vertices.get(j), vertices.get(j + 1).or(vertices.first()))
            else {
                break;
            };
            if inner.bulge != 0.0 {
                break;
            }
            let chord = Segment {
                start: anchor.point(),
                end: end.point(),
                bulge: 0.0,
            };
            let fits = vertices
                .get(i + 1..=j)
                .unwrap_or(&[])
                .iter()
                .all(|v| crate::point_segment_distance_mm(chord, v.point()) <= eps_mm);
            if !fits {
                break;
            }
            j += 1;
        }
        i = j;
    }
    Polyline::new(kept, true)
}

/// One try of [`offset`].
struct Offset {
    /// The closed pieces, as [`offset`] returns them.
    contours: Vec<Contour>,
    /// Whether every piece `cavalier_contours` returned was closed.
    closed: bool,
    /// The area the pieces enclose, mm², less that of the loops inside
    /// them: what [`plausible`] holds a grown offset to.
    net_mm2: f64,
}

/// `polyline`, counter-clockwise when `ccw`, offset by `delta_mm` with
/// `cavalier_contours`' options `options`.
fn offset_with(
    polyline: &Polyline,
    ccw: bool,
    delta_mm: f64,
    options: &PlineOffsetOptions<f64>,
) -> Offset {
    let source = to_cavalier(polyline);
    // cavalier_contours offsets to the left of travel for a positive value:
    // inward on a CCW contour, outward on a CW one.
    let cav_delta = if ccw { -delta_mm } else { delta_mm };
    let pieces = source.parallel_offset_opt(cav_delta, options);
    let mut contours = Vec::with_capacity(pieces.len());
    let mut net_mm2 = 0.0;
    for piece in &pieces {
        // #513: a piece can run out to a point and straight back where a
        // short side's offset was trimmed away; the spike encloses nothing.
        let vertices = without_spikes(from_cavalier(piece).vertices().iter().copied());
        let Ok(contour) = Contour::oriented(Polyline::new(vertices, true)) else {
            continue;
        };
        // A piece runs the source's way round, a loop inside a grown
        // outline the other way.
        net_mm2 += if ccw { piece.area() } else { -piece.area() };
        contours.push(if ccw { contour } else { contour.reversed() });
    }
    Offset {
        closed: pieces.iter().all(PlineSource::is_closed),
        contours,
        net_mm2,
    }
}

/// Whether `out` can be `contour` offset by `delta_mm`, by the area it
/// encloses against the contour's area `A` and length `L`, each bound with
/// [`EPS_MM`] of length's slack.
///
/// - Grown by `t`, the result is the contour's points and those within
///   `t` of it, so its area `N`, the pieces' less the loops inside them
///   where the outline closes round a gap, is more than `A` and at most
///   `A + L·t + π·t²`: the outer parallel set of a connected plane region
///   gains no more than that (Sz.-Nagy's inequality; equal for a convex
///   region). #490: an offset that dropped such an inside loop (or kept
///   only it) enclosed more than `A`, all #466 asked, but far more than
///   the upper bound.
/// - Shrunk by `t`, it loses no more than the points within `t` of the
///   line, which cover at most `L·t` since each inner parallel curve is no
///   longer than the line, and the pieces lie apart inside it: `A − L·t ≤
///   S ≤ A`, `S` the area the pieces enclose.
fn plausible(contour: &Contour, delta_mm: f64, out: &Offset) -> bool {
    let area_mm2 = contour.signed_area_mm2().abs();
    let length_mm = contour.polyline().length_mm();
    if delta_mm > 0.0 {
        let gained_mm2 = length_mm * delta_mm + PI * delta_mm * delta_mm;
        let slack_mm2 = EPS_MM * (length_mm + TAU * delta_mm);
        out.net_mm2 > area_mm2 - slack_mm2 && out.net_mm2 <= area_mm2 + gained_mm2 + slack_mm2
    } else if delta_mm < 0.0 {
        let slack_mm2 = EPS_MM * length_mm;
        let enclosed_mm2: f64 = out.contours.iter().map(|c| c.signed_area_mm2().abs()).sum();
        let lost_mm2 = length_mm * -delta_mm;
        enclosed_mm2 >= area_mm2 - lost_mm2 - slack_mm2 && enclosed_mm2 <= area_mm2 + slack_mm2
    } else {
        true
    }
}

/// Whether `contour` offset inward by `inset_mm` can be empty: the points
/// inside a closed line of length `L` and within `t` of it cover at most
/// `L·t`, since each inner parallel curve is no longer than the line, so
/// an area above `L · inset_mm` always keeps a point farther in.
fn could_vanish(contour: &Contour, inset_mm: f64) -> bool {
    contour.signed_area_mm2().abs() <= contour.polyline().length_mm() * inset_mm
}

/// Offsets the open path `path` sideways by `left_mm` (#207): positive
/// moves it to the left of travel from its first vertex to its last, which
/// in Y-up (ADR-0001) is the normal `(−dy, dx)` of each segment's
/// direction `(dx, dy)`; negative moves it to the right. Each piece runs
/// the same way as `path` and ends square, on the normals through the
/// path's end vertices. A turn away from the offset side becomes an arc
/// about the vertex (a round join); a turn toward it is trimmed where the
/// two offset edges cross; an arc whose radius is `|left_mm|` or less on
/// the side its centre lies on collapses. What is left is every stretch at
/// least `|left_mm|` from all of `path`, so the result may be several
/// pieces or none. For an open `path`; a closed contour is [`offset`]'s.
#[must_use]
pub fn offset_open(path: &Polyline, left_mm: f64) -> Vec<Polyline> {
    let source = to_cavalier(path);
    // As for a contour: cavalier_contours offsets to the left of travel for
    // a positive value (pinned by
    // `open_offset_moves_left_of_travel_and_ends_square`).
    source
        .parallel_offset(left_mm)
        .iter()
        .map(from_cavalier)
        .filter(|p| p.vertices().len() >= 2 && p.length_mm() > EPS_MM)
        .collect()
}

/// The two ends of the strip `|left_mm|` wide beside the open path
/// `path` on the side of `left_mm` (#342; positive is the left of travel
/// from its first vertex to its last, as for [`offset_open`]): for its
/// first vertex, then its last, the line from the vertex along the normal
/// to that side, `|left_mm|` long, cut short where it first meets one of
/// `lines` (crossing or touching it) farther than [`EPS_MM`] from the
/// vertex. With `path` and its [`offset_open`] by `left_mm` they bound
/// the strip; a strip bounded only by those two is open at each end, so
/// a disc can reach into it past an end without coming near either.
/// Cutting each end short at the first line it meets keeps it to the
/// strip where the end segment is shorter than `|left_mm|` and another
/// segment runs across its normal. Empty for a closed path, one of no
/// length, or a `left_mm` no wider than [`EPS_MM`].
#[must_use]
pub fn strip_ends(path: &Polyline, left_mm: f64, lines: &[&Polyline]) -> Vec<Polyline> {
    let length_mm = path.length_mm();
    if path.is_closed() || length_mm <= EPS_MM || left_mm.is_nan() || left_mm.abs() <= EPS_MM {
        return Vec::new();
    }
    [0.0, length_mm]
        .into_iter()
        .filter_map(|at_mm| {
            let (vertex, tangent) = path.point_at(at_mm)?;
            let normal = tangent.perp() * left_mm.signum();
            let far = vertex + normal * left_mm.abs();
            let end = Segment {
                start: vertex,
                end: far,
                bulge: 0.0,
            };
            let reach_mm = lines
                .iter()
                .flat_map(|line| line.segments())
                .flat_map(|s| crossings(end, s))
                .map(|p| p.distance_to(vertex))
                .filter(|&d| d > EPS_MM)
                .fold(left_mm.abs(), f64::min);
            let tip = vertex + normal * reach_mm;
            Some(Polyline::new(
                vec![Vertex::line(vertex.x, vertex.y), Vertex::line(tip.x, tip.y)],
                false,
            ))
        })
        .collect()
}

/// Whether every point inside `contour` lies within `inset_mm` of it: the
/// contour offset inward by `inset_mm` is empty (#223, a part a bit of
/// radius `inset_mm` cut on its line removes whole).
///
/// An area above `L · inset_mm` always keeps a point farther in
/// (`could_vanish`), and only a smaller one is offset to find out, which
/// keeps a large outline of many chords from being offset at all.
#[must_use]
pub fn inset_is_empty(contour: &Contour, inset_mm: f64) -> bool {
    if inset_mm.is_nan() || inset_mm <= 0.0 || !could_vanish(contour, inset_mm) {
        return false;
    }
    offset(contour, -inset_mm).is_empty()
}

/// `polyline` without the vertices `cavalier_contours` counts as redundant
/// (repeats, and the middle of collinear runs, within `eps_mm`), or `None`
/// when it removes none or leaves too little to be a contour.
///
/// Not `Polyline::remove_redundant` on the closed polyline (#611, #637).
/// Its closing step reads the second vertex of what is left, so it panics
/// when it has dropped all but one. It drops a vertex when a cross product
/// is under the tolerance (1e-5), which is a statement about area and edge
/// length together, not about size: it holds for any shape under about
/// 4 µm across, and for a traced one of any size whose vertices are close
/// enough (a circle of 0.4 mm radius with 200 000 vertices). No test of the contour
/// before the call can promise a survivor. So the call is made on the same
/// vertices as an open polyline, which has no closing step: it keeps the
/// first and the last vertex and never indexes past what it holds, and the
/// ring is closed here. A first vertex in the middle of a run stays, and
/// the copy of it the last vertex may be is dropped.
fn without_redundant_vertices(polyline: &Polyline, eps_mm: f64) -> Option<Polyline> {
    let mut open = to_cavalier(polyline);
    open.set_is_closed(false);
    let reduced = open.remove_redundant(eps_mm)?;
    let mut vertices: Vec<Vertex> = reduced
        .iter_vertexes()
        .map(|v| Vertex::new(v.x, v.y, v.bulge))
        .collect();
    if let (Some(first), Some(last)) = (vertices.first(), vertices.last())
        && vertices.len() > 1
        && Point::new(first.x, first.y).distance_to(Point::new(last.x, last.y)) <= eps_mm
    {
        // The last vertex's bulge is the closing segment's, from where the
        // ring's first vertex now is.
        let bulge = last.bulge;
        vertices.pop();
        if let Some(end) = vertices.last_mut() {
            end.bulge = bulge;
        }
    }
    (vertices.len() >= 3 || (vertices.len() == 2 && vertices.iter().any(|v| v.bulge != 0.0)))
        .then(|| Polyline::new(vertices, true))
}

/// `polyline` as cavalier_contours takes it. Its `PlineVertex` holds an
/// arc of at most a half turn (|bulge| ≤ 1), and its offsets, booleans
/// and self-intersection tests assume that: past one they can miss a
/// crossing or an overlap (#686, #694). So each arc past a half turn goes
/// in as its two halves ([`Polyline::with_arcs_within_half_turns`]), which
/// is exact. Every polyline the crate hands cavalier_contours is built
/// here; its segment intersection gets single segments, split the same
/// way by `distance::crossings`.
pub(crate) fn to_cavalier(polyline: &Polyline) -> CavPolyline {
    let polyline = polyline.with_arcs_within_half_turns();
    let mut out = CavPolyline::with_capacity(polyline.vertices().len(), polyline.is_closed());
    for v in polyline.vertices() {
        out.add(v.x, v.y, v.bulge);
    }
    out
}

fn from_cavalier(polyline: &CavPolyline) -> Polyline {
    let vertices = polyline
        .iter_vertexes()
        .map(|v| Vertex::new(v.x, v.y, v.bulge))
        .collect();
    Polyline::new(vertices, polyline.is_closed())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assert_approx_eq;
    use crate::point::Point;
    use crate::polyline::Polyline;

    const TOL: f64 = 1e-6;
    const TOOL_RADIUS_MM: f64 = 3.175;

    fn rect_100x50() -> Contour {
        Contour::new(Polyline::rect(Point::new(0.0, 0.0), 100.0, 50.0)).unwrap()
    }

    /// The least and the most distance from `contour` of any vertex of
    /// `loops`, mm.
    fn vertex_reach_mm(contour: &Contour, loops: &[Contour]) -> (f64, f64) {
        loops
            .iter()
            .flat_map(|c| c.polyline().vertices())
            .map(|v| {
                crate::distance::nearest_point(contour.polyline(), v.point())
                    .unwrap()
                    .gap_mm
            })
            .fold((f64::INFINITY, 0.0_f64), |(lo, hi), d| {
                (lo.min(d), hi.max(d))
            })
    }

    /// `outlined`, the offset's last resort (2026-12-11), is the offset:
    /// a rectangle either way round, grown and shrunk by a leave and by a
    /// tool's radius, keeps its winding, encloses the exact area within
    /// its chords' allowance, and every vertex is the distance off it.
    #[test]
    fn the_outline_is_the_offset_of_a_rectangle() {
        let rect = rect_100x50();
        for contour in [rect.clone(), rect.reversed()] {
            for delta_mm in [0.32, TOOL_RADIUS_MM, -0.32, -TOOL_RADIUS_MM] {
                let out = outlined(&contour, delta_mm).unwrap();
                assert!(plausible(&contour, delta_mm, &out), "{delta_mm}");
                assert_eq!(out.contours.len(), 1, "{delta_mm}");
                assert_eq!(out.contours[0].is_ccw(), contour.is_ccw());
                let t = delta_mm.abs();
                let want_mm2 = if delta_mm > 0.0 {
                    5000.0 + 300.0 * t + PI * t * t
                } else {
                    (100.0 - 2.0 * t) * (50.0 - 2.0 * t)
                };
                assert!(
                    (out.net_mm2 - want_mm2).abs() <= 300.0 * OUTLINE_DEVIATION_MM,
                    "{delta_mm}: {} for {want_mm2}",
                    out.net_mm2
                );
                let (lo, hi) = vertex_reach_mm(&contour, &out.contours);
                assert!(
                    lo >= t - 1e-3 && hi <= t + 1e-6,
                    "{delta_mm}: vertices {lo}..{hi} off"
                );
            }
        }
    }

    /// A C whose mouth is narrower than twice the distance, grown, closes
    /// round its bay: `outlined` gives the outline and the loop round
    /// the bay, both the C's way round, as `cavalier_contours` does.
    #[test]
    fn the_outline_of_a_grown_c_keeps_its_bay() {
        // A 20 mm square with a 10 mm cavity open by a 1 mm slot.
        let c = Contour::new(Polyline::new(
            [
                (0.0, 0.0),
                (20.0, 0.0),
                (20.0, 20.0),
                (10.5, 20.0),
                (10.5, 15.0),
                (15.0, 15.0),
                (15.0, 5.0),
                (5.0, 5.0),
                (5.0, 15.0),
                (9.5, 15.0),
                (9.5, 20.0),
                (0.0, 20.0),
            ]
            .iter()
            .map(|&(x, y)| Vertex::line(x, y))
            .collect(),
            true,
        ))
        .unwrap();
        let out = outlined(&c, 1.0).unwrap();
        let exact = offset(&c, 1.0);
        assert_eq!(out.contours.len(), 2);
        assert_eq!(exact.len(), 2);
        assert!(out.contours.iter().all(|l| l.is_ccw() == c.is_ccw()));
        assert!(plausible(&c, 1.0, &out));
        let areas = |loops: &[Contour]| {
            let mut a: Vec<f64> = loops.iter().map(|l| l.signed_area_mm2().abs()).collect();
            a.sort_by(f64::total_cmp);
            a
        };
        for (got, want) in areas(&out.contours).iter().zip(areas(&exact)) {
            assert!(
                (got - want).abs() <= 100.0 * OUTLINE_DEVIATION_MM,
                "{got} {want}"
            );
        }
    }

    #[test]
    fn outside_rect_grows_bounds_by_diameter() {
        let out = offset(&rect_100x50(), TOOL_RADIUS_MM);
        assert_eq!(out.len(), 1);
        let b = out[0].polyline().bounds().unwrap();
        assert_approx_eq!(b.width_mm(), 106.35, TOL);
        assert_approx_eq!(b.height_mm(), 56.35, TOL);
        assert_approx_eq!(b.min.x, -TOOL_RADIUS_MM, TOL);
        assert_approx_eq!(b.min.y, -TOOL_RADIUS_MM, TOL);
    }

    #[test]
    fn inside_rect_shrinks_bounds_by_diameter() {
        let out = offset(&rect_100x50(), -TOOL_RADIUS_MM);
        assert_eq!(out.len(), 1);
        let b = out[0].polyline().bounds().unwrap();
        assert_approx_eq!(b.width_mm(), 93.65, TOL);
        assert_approx_eq!(b.height_mm(), 43.65, TOL);
    }

    #[test]
    fn inside_offset_larger_than_shape_vanishes() {
        assert!(offset(&rect_100x50(), -30.0).is_empty());
    }

    /// A circle of radius 2.5 and a 3 mm square lie within 3.175 mm of
    /// their lines everywhere; a 3.3 mm circle and a 7 mm square do not,
    /// nor does a large circle of many chords, which the area bound settles
    /// without an offset.
    #[test]
    fn inset_is_empty_when_the_part_lies_within_the_inset() {
        let contour = |p: Polyline| Contour::new(p).unwrap();
        let at = Point::new(0.0, 0.0);
        assert!(inset_is_empty(
            &contour(Polyline::circle(at, 2.5)),
            TOOL_RADIUS_MM
        ));
        assert!(inset_is_empty(
            &contour(Polyline::rect(at, 3.0, 3.0)),
            TOOL_RADIUS_MM
        ));
        assert!(inset_is_empty(
            &contour(Polyline::rect(at, 50.0, 3.0)),
            TOOL_RADIUS_MM
        ));
        assert!(!inset_is_empty(
            &contour(Polyline::circle(at, 3.3)),
            TOOL_RADIUS_MM
        ));
        assert!(!inset_is_empty(
            &contour(Polyline::rect(at, 7.0, 7.0)),
            TOOL_RADIUS_MM
        ));
        let chords = (0..2000)
            .map(|k| {
                let a = f64::from(k) * std::f64::consts::TAU / 2000.0;
                Vertex::line(14.0 * a.cos(), 14.0 * a.sin())
            })
            .collect();
        assert!(!inset_is_empty(
            &contour(Polyline::new(chords, true)),
            TOOL_RADIUS_MM
        ));
        assert!(!inset_is_empty(&contour(Polyline::circle(at, 2.5)), 0.0));
    }

    #[test]
    fn round_joins_produce_arc_vertices() {
        let out = offset(&rect_100x50(), TOOL_RADIUS_MM);
        let arcs = out[0]
            .polyline()
            .segments()
            .filter(|s| !s.is_line())
            .count();
        assert_eq!(arcs, 4);
    }

    #[test]
    fn offset_keeps_ccw_orientation() {
        for delta in [TOOL_RADIUS_MM, -TOOL_RADIUS_MM] {
            assert!(offset(&rect_100x50(), delta).iter().all(Contour::is_ccw));
        }
    }

    #[test]
    fn negative_offset_of_cw_hole_shrinks_it_and_stays_cw() {
        let hole = Contour::new(Polyline::circle(Point::new(0.0, 0.0), 15.0))
            .unwrap()
            .reversed();
        let out = offset(&hole, -TOOL_RADIUS_MM);
        assert_eq!(out.len(), 1);
        assert!(!out[0].is_ccw());
        let b = out[0].polyline().bounds().unwrap();
        assert_approx_eq!(b.width_mm(), 30.0 - 6.35, TOL);
    }

    fn open(points: &[(f64, f64)]) -> Polyline {
        Polyline::new(
            points.iter().map(|&(x, y)| Vertex::line(x, y)).collect(),
            false,
        )
    }

    fn ends(p: &Polyline) -> (Point, Point) {
        let vs = p.vertices();
        (vs[0].point(), vs[vs.len() - 1].point())
    }

    /// #207: a positive `left_mm` moves an open path to the left of
    /// travel from its first vertex to its last, which in Y-up is the
    /// normal `(−dy, dx)`; a negative one to the right. The result runs
    /// the same way as the path and ends square, on the normals through
    /// the path's end vertices.
    #[test]
    fn open_offset_moves_left_of_travel_and_ends_square() {
        let line = open(&[(0.0, 0.0), (100.0, 0.0)]);
        for (left_mm, y) in [
            (TOOL_RADIUS_MM, TOOL_RADIUS_MM),
            (-TOOL_RADIUS_MM, -TOOL_RADIUS_MM),
        ] {
            let out = offset_open(&line, left_mm);
            assert_eq!(out.len(), 1, "{left_mm}: {out:?}");
            assert!(!out[0].is_closed());
            let (start, end) = ends(&out[0]);
            assert!(start.distance_to(Point::new(0.0, y)) <= TOL, "{start:?}");
            assert!(end.distance_to(Point::new(100.0, y)) <= TOL, "{end:?}");
        }
        // Drawn the other way, left is the other side.
        let back = offset_open(&line.reversed(), TOOL_RADIUS_MM);
        let (start, end) = ends(&back[0]);
        assert!(start.distance_to(Point::new(100.0, -TOOL_RADIUS_MM)) <= TOL);
        assert!(end.distance_to(Point::new(0.0, -TOOL_RADIUS_MM)) <= TOL);
        // Upward, left is −X.
        let up = offset_open(&open(&[(0.0, 0.0), (0.0, 50.0)]), TOOL_RADIUS_MM);
        let (start, _) = ends(&up[0]);
        assert!(start.distance_to(Point::new(-TOOL_RADIUS_MM, 0.0)) <= TOL);
    }

    /// #207: on the outside of a turn the offset rounds the corner with
    /// an arc about the vertex, as a closed offset does; on the inside the
    /// two offset edges are trimmed where they cross. Either way every
    /// point of the result keeps the distance from the path.
    #[test]
    fn open_offset_rounds_outer_turns_and_trims_inner_ones() {
        // Turns left at (50, 0): left is the inside of the turn.
        let l_path = open(&[(0.0, 0.0), (50.0, 0.0), (50.0, 50.0)]);
        let inner = offset_open(&l_path, TOOL_RADIUS_MM);
        assert_eq!(inner.len(), 1, "{inner:?}");
        let corner = Point::new(50.0 - TOOL_RADIUS_MM, TOOL_RADIUS_MM);
        assert!(
            inner[0]
                .vertices()
                .iter()
                .any(|v| v.point().distance_to(corner) <= TOL),
            "trimmed at {corner:?}: {inner:?}"
        );
        assert!(inner[0].segments().all(|s| s.is_line()));
        let outer = offset_open(&l_path, -TOOL_RADIUS_MM);
        assert_eq!(outer.len(), 1, "{outer:?}");
        assert_eq!(outer[0].segments().filter(|s| !s.is_line()).count(), 1);
        let (start, end) = ends(&outer[0]);
        assert!(start.distance_to(Point::new(0.0, -TOOL_RADIUS_MM)) <= TOL);
        assert!(end.distance_to(Point::new(50.0 + TOOL_RADIUS_MM, 50.0)) <= TOL);
        for piece in inner.iter().chain(&outer) {
            for s in piece.segments() {
                for k in 0..=8 {
                    let (p, _) = s.point_at(s.length_mm() * f64::from(k) / 8.0).unwrap();
                    let d = l_path
                        .segments()
                        .map(|t| crate::point_segment_distance_mm(t, p))
                        .fold(f64::INFINITY, f64::min);
                    assert!(d >= TOOL_RADIUS_MM - TOL, "{p:?} is {d} from the path");
                }
            }
        }
    }

    /// #207: an arc whose radius is less than the offset on the side its
    /// centre lies on collapses: nothing of the path is left to cut.
    #[test]
    fn open_offset_of_a_tight_arc_toward_its_centre_vanishes() {
        // A half circle of radius 2 from (2, 0) to (−2, 0) counter-clockwise
        // round the origin: its centre is on its left.
        let arc = Polyline::new(
            vec![Vertex::new(2.0, 0.0, 1.0), Vertex::line(-2.0, 0.0)],
            false,
        );
        assert!(offset_open(&arc, TOOL_RADIUS_MM).is_empty());
        let grown = offset_open(&arc, -TOOL_RADIUS_MM);
        assert_eq!(grown.len(), 1);
        assert_approx_eq!(
            grown[0].length_mm(),
            std::f64::consts::PI * (2.0 + TOOL_RADIUS_MM),
            1e-6
        );
    }

    /// #342: the ends of the strip an open path keeps run from its first
    /// and last vertices along their normals to the strip's side, the
    /// strip's width long, and stop where they first meet a line. A 100 mm
    /// line's strip on its right ends at X 0 and X 100, `r` down. A 30° V
    /// drawn down a 20 mm arm and up a 2 mm one keeps its inside when cut
    /// round it: the end at the 2 mm arm's tip meets the first arm
    /// `2·tan 30°` from the tip, so stops there; the end at the first
    /// vertex is `r` long. Closed paths and zero widths have none.
    #[test]
    fn strip_ends_run_along_the_end_normals_to_the_first_line() {
        let line = open(&[(0.0, 0.0), (100.0, 0.0)]);
        let ends = strip_ends(&line, -TOOL_RADIUS_MM, &[&line]);
        assert_eq!(ends.len(), 2, "{ends:?}");
        for (end, x) in ends.iter().zip([0.0, 100.0]) {
            let (from, to) = self::ends(end);
            assert!(from.distance_to(Point::new(x, 0.0)) <= TOL, "{end:?}");
            assert!(
                to.distance_to(Point::new(x, -TOOL_RADIUS_MM)) <= TOL,
                "{end:?}"
            );
        }
        let (sin, cos) = 15f64.to_radians().sin_cos();
        let v = open(&[
            (-20.0 * sin, 20.0 * cos),
            (0.0, 0.0),
            (2.0 * sin, 2.0 * cos),
        ]);
        let ends = strip_ends(&v, TOOL_RADIUS_MM, &[&v]);
        assert_eq!(ends.len(), 2, "{ends:?}");
        assert_approx_eq!(ends[0].length_mm(), TOOL_RADIUS_MM, TOL);
        assert_approx_eq!(ends[1].length_mm(), 2.0 * 30f64.to_radians().tan(), TOL);
        let (from, _) = self::ends(&ends[1]);
        assert!(from.distance_to(Point::new(2.0 * sin, 2.0 * cos)) <= TOL);
        assert!(strip_ends(&Polyline::rect(Point::new(0.0, 0.0), 5.0, 5.0), 1.0, &[]).is_empty());
        assert!(strip_ends(&line, 0.0, &[]).is_empty());
    }

    #[test]
    fn circle_offset_stays_a_circle() {
        let c = Contour::new(Polyline::circle(Point::new(0.0, 0.0), 45.0)).unwrap();
        let out = offset(&c, TOOL_RADIUS_MM);
        let r = 45.0 + TOOL_RADIUS_MM;
        assert_approx_eq!(out[0].signed_area_mm2(), std::f64::consts::PI * r * r, 1e-6);
    }

    /// #384: a Pocket's swept toolpath loop (`dc_cam::footprint::band`),
    /// grown by the tool radius. Its raw offset has sub-micron segments
    /// round the concave chords, and cavalier_contours 0.9.0 gives one
    /// dissected slice an end point on the segment after the one it names,
    /// 4.2 µm off it, which its debug build asserts on
    /// (`EndPointNotOnSegment`). The offset is right all the same: every
    /// point of a 10 µm grid is in it exactly when it is in the loop or
    /// within the radius of it, bar points within 1 µm of that boundary.
    #[test]
    fn offset_of_a_loop_with_sub_micron_raw_offset_segments_is_the_buffer() {
        let points = [
            (36.730_799_198_150_635, 47.185_787_320_137_024),
            (36.578_314_304_351_81, 47.337_913_334_369_66),
            (36.487_584_143_877_03, 47.536_300_778_388_98),
            (36.472_042_560_577_39, 47.753_896_743_059_16),
            (36.533_656_269_311_905, 47.963_165_193_796_16),
            (36.641_338_974_237_44, 48.106_601_804_494_86),
            (36.121_772_110_462_19, 47.880_961_924_791_336),
            (35.390_199_989_080_43, 47.476_627_320_051_19),
            (34.713_660_866_022_11, 47.013_674_765_825_27),
            (34.884_462_267_160_416, 47.041_286_617_517_47),
            (35.094_031_214_714_05, 47.001_096_695_661_545),
            (35.277_141_183_614_73, 46.891_528_844_833_374),
            (35.411_620_944_738_39, 46.725_849_747_657_776),
            (35.481_187_492_609_024, 46.524_120_032_787_32),
            (35.478_218_138_217_926, 46.356_073_677_539_825),
            (35.627_252_638_339_996, 46.603_415_012_359_62),
            (35.793_080_419_301_99, 46.819_530_189_037_32),
            (36.002_840_667_963_03, 46.993_326_753_377_914),
            (36.246_015_191_078_186, 47.116_089_791_059_494),
            (36.510_410_159_826_28, 47.181_663_513_183_594),
        ];
        let vertices = points.iter().map(|&(x, y)| Vertex::line(x, y)).collect();
        let contour = Contour::new(Polyline::new(vertices, true)).unwrap();
        let radius_mm = 0.603_240_318_194_811_6;
        let out = offset(&contour, radius_mm);
        assert_eq!(out.len(), 1, "{out:?}");
        let (grown, _) = crate::nest(out).unwrap();
        let (source, _) = crate::nest(vec![contour.clone()]).unwrap();
        let edges: Vec<Segment> = contour.polyline().segments().collect();
        let distance_mm = |p: Point| {
            edges
                .iter()
                .map(|e| {
                    let along = e.end - e.start;
                    let t = ((p - e.start).dot(along) / along.dot(along)).clamp(0.0, 1.0);
                    p.distance_to(e.start + along * t)
                })
                .fold(f64::INFINITY, f64::min)
        };
        let step_mm = 0.01;
        for i in 0..450 {
            for j in 0..450 {
                let p = Point::new(33.5 + f64::from(i) * step_mm, 45.0 + f64::from(j) * step_mm);
                let d = distance_mm(p);
                let inside_source = source[0].contains_point(p);
                if !inside_source && (d - radius_mm).abs() <= 1e-3 {
                    continue;
                }
                let expected = inside_source || d < radius_mm;
                assert_eq!(grown[0].contains_point(p), expected, "{p:?} at {d} mm");
            }
        }
    }

    /// #466: `plausible` takes the true offsets of a 100 × 50 rectangle
    /// (grown, shrunk, shrunk to nothing at 25 mm or more) and refuses
    /// what cavalier_contours returns when it fails: nothing for a grown
    /// contour or one shrunk by less than `A / L`, or a shrunk contour
    /// larger than the source.
    #[test]
    fn plausible_offsets_keep_to_the_area_bounds() {
        let rect = rect_100x50();
        for delta_mm in [3.0, -3.0, -24.0, -25.0, -30.0] {
            assert!(
                plausible(&rect, delta_mm, &attempt(&rect, delta_mm)),
                "{delta_mm}"
            );
        }
        // A / L = 5000 / 300: shrunk by less, something is always left.
        assert!(!plausible(&rect, 3.0, &nothing()));
        assert!(!plausible(&rect, -16.0, &nothing()));
        assert!(plausible(&rect, -17.0, &nothing()));
        let grown = attempt(&rect, 3.0);
        assert!(!plausible(&rect, -3.0, &grown));
        let shrunk = attempt(&rect, -3.0);
        assert!(!plausible(&rect, 3.0, &shrunk));
    }

    /// `contour` offset by `delta_mm` at cavalier_contours' defaults, as
    /// [`offset`] first tries it.
    fn attempt(contour: &Contour, delta_mm: f64) -> Offset {
        let defaults = PlineOffsetOptions::default();
        offset_with(contour.polyline(), contour.is_ccw(), delta_mm, &defaults)
    }

    /// #611: a 6 µm by 4 nm sliver (area near 3e-11 mm²) is offset without
    /// a panic, and an inset of it is empty.
    #[test]
    fn near_zero_area_contour_returns_empty() {
        let sliver = Contour::new(Polyline::rect(Point::new(10.0, 20.0), 0.006, 0.000_004))
            .expect("a sliver");
        for delta_mm in [-0.05_f64, -1e-3, -1e-6] {
            assert!(offset(&sliver, delta_mm).is_empty());
        }
        let _ = offset(&sliver, 0.05);
        assert!(inset_is_empty(&sliver, 0.05));
    }

    /// #611: the triangle of the sign fixture's stroke union, 6 µm long and
    /// a few nm wide. All its vertices are within `cavalier_contours`'
    /// default position tolerance of the chord, and `remove_redundant`
    /// indexes an empty polyline on it.
    #[test]
    fn sliver_triangle_of_the_sign_is_offset_without_a_panic() {
        let triangle = Contour::oriented(Polyline::new(
            vec![
                Vertex::line(68.469_385_257_611_78, 33.602_204_291_770_875),
                Vertex::line(68.469_446_292_768_03, 33.602_208_106_468_14),
                Vertex::line(68.469_416_490_445_64, 33.602_207_152_793_824),
            ],
            true,
        ))
        .expect("a triangle");
        for delta_mm in [-0.08_f64, -5.7e-5, -1e-6] {
            assert!(offset(&triangle, delta_mm).is_empty());
        }
        let _ = offset(&triangle, 0.08);
    }

    /// #637: a traced circle of 0.3 mm radius with 200 000 vertices, each
    /// 9.4 µm from the next, is one `remove_redundant` of the closed
    /// polyline panics on. The open one does not, and what it leaves is
    /// still a ring round the same area.
    #[test]
    fn dense_traced_circle_loses_redundant_vertices_without_a_panic() {
        let n = 200_000;
        let vertices: Vec<Vertex> = (0..n)
            .map(|k| {
                let a = TAU * f64::from(k) / f64::from(n);
                Vertex::line(10.0 + 0.3 * a.cos(), 10.0 + 0.3 * a.sin())
            })
            .collect();
        let ring = Polyline::new(vertices, true);
        if let Some(reduced) = without_redundant_vertices(&ring, 1e-5) {
            assert!(reduced.is_closed());
            assert!(reduced.vertices().len() >= 3);
            let (a, b) = (ring.signed_area_mm2(), reduced.signed_area_mm2());
            assert!((a - b).abs() < 1e-3 * a.abs(), "{a} against {b}");
        }
    }

    /// #637: a ring whose first vertex is in the middle of a straight run
    /// loses its repeats and collinear vertices, and a ring with nothing
    /// to lose is `None`.
    #[test]
    fn redundant_vertices_are_removed_and_a_clean_ring_is_left_alone() {
        let clean = Polyline::rect(Point::new(0.0, 0.0), 4.0, 2.0);
        assert!(without_redundant_vertices(&clean, 1e-5).is_none());
        let padded = Polyline::new(
            vec![
                Vertex::line(0.0, 0.0),
                Vertex::line(2.0, 0.0),
                Vertex::line(2.0, 0.0),
                Vertex::line(4.0, 0.0),
                Vertex::line(4.0, 2.0),
                Vertex::line(0.0, 2.0),
            ],
            true,
        );
        let reduced = without_redundant_vertices(&padded, 1e-5).expect("repeats removed");
        assert_eq!(reduced.vertices().len(), 4);
        assert_approx_eq!(reduced.signed_area_mm2(), 8.0, TOL);
    }

    /// An offset of no pieces.
    fn nothing() -> Offset {
        Offset {
            contours: Vec::new(),
            closed: true,
            net_mm2: 0.0,
        }
    }

    /// #490: a square ribbon 40 mm across and 0.4 mm wide, cut by a slit
    /// 0.01 mm wide, grown by 1.5875 mm closes round the slit: an outline
    /// and a loop inside it, about 568 mm² between them, within `A + L·t +
    /// π·t²` (64 + 508 + 8 mm²; the convex corners' arcs are the `π·t²`).
    /// `plausible` takes it, and refuses the outline alone (about
    /// 1 860 mm²) or the loop alone (about 1 300 mm²), though each encloses
    /// more than the ribbon, all #466 asked of a grown offset.
    #[test]
    fn plausible_refuses_a_grown_offset_without_its_inside_loop() {
        let points = [
            (20.005, 0.0),
            (40.0, 0.0),
            (40.0, 40.0),
            (0.0, 40.0),
            (0.0, 0.0),
            (19.995, 0.0),
            (19.995, 0.4),
            (0.4, 0.4),
            (0.4, 39.6),
            (39.6, 39.6),
            (39.6, 0.4),
            (20.005, 0.4),
        ];
        let vertices = points.iter().map(|&(x, y)| Vertex::line(x, y)).collect();
        let ribbon = Contour::new(Polyline::new(vertices, true)).unwrap();
        let radius_mm = 1.5875;
        let grown = attempt(&ribbon, radius_mm);
        assert_eq!(grown.contours.len(), 2, "{:?}", grown.contours);
        assert!(plausible(&ribbon, radius_mm, &grown), "{}", grown.net_mm2);
        for piece in &grown.contours {
            let alone = Offset {
                contours: vec![piece.clone()],
                closed: true,
                net_mm2: piece.signed_area_mm2().abs(),
            };
            assert!(
                !plausible(&ribbon, radius_mm, &alone),
                "{} mm² alone",
                alone.net_mm2
            );
        }
    }

    /// #466: `decimated` drops the vertices it can lose within its
    /// distance: collinear ones, a 0.5 µm jog, and an arc of 0.1 µm sagitta
    /// (made a line); it keeps a 5 µm jog, an arc of 5 µm sagitta and every
    /// corner.
    #[test]
    fn decimation_drops_only_what_moves_less_than_its_distance() {
        // An arc of chord `c` and bulge `b` has sagitta `b · c / 2`.
        let polyline = Polyline::new(
            vec![
                Vertex::line(0.0, 0.0),
                Vertex::line(10.0, 0.0),
                Vertex::line(20.0, 0.000_5),
                Vertex::new(30.0, 0.0, 0.000_02),
                Vertex::line(40.0, 0.0),
                Vertex::line(40.0, 10.0),
                Vertex::line(30.0, 10.005),
                Vertex::new(20.0, 10.0, 0.001),
                Vertex::line(10.0, 10.0),
                Vertex::line(0.0, 10.0),
            ],
            true,
        );
        let out = decimated(&polyline, 1e-3);
        let kept: Vec<(f64, f64, f64)> =
            out.vertices().iter().map(|v| (v.x, v.y, v.bulge)).collect();
        assert_eq!(
            kept,
            vec![
                (0.0, 0.0, 0.0),
                (40.0, 0.0, 0.0),
                (40.0, 10.0, 0.0),
                (30.0, 10.005, 0.0),
                (20.0, 10.0, 0.001),
                (10.0, 10.0, 0.0),
                (0.0, 10.0, 0.0),
            ]
        );
        assert!(out.is_closed());
    }

    /// #490: a Pocket ring 0.37 mm wide that comes within 8.5 µm of
    /// itself, cut down from the clearing pass of lettering seed `0x44`'s
    /// rounded male (1 819 vertices) to the 15 that still show the fault.
    /// Grown by the 3.175 mm end mill's radius, as `dc_cam::footprint`
    /// sweeps it, it closes round the triangle the ring runs about, so
    /// the offset is an outline and a loop inside it. cavalier_contours
    /// returns open pieces at its defaults and only the outline at 1e-6
    /// mm, which enclosed more than the ring (`S > A`, all #466 asked of a
    /// grown offset), so the swept band lost its inside and S9 refused
    /// the clearing pass. The triangle's middle stays outside the grown
    /// ring, and the grown ring gains no more than `L·t + π·t²`.
    #[test]
    fn grown_offset_of_a_ring_that_nearly_touches_itself_keeps_its_inside() {
        let points = [
            (35.384_650_469_217_16, 63.286_149_735_909_37),
            (63.133_251_488_599_64, 65.514_059_777_718_44),
            (67.883_413_374_814_85, 16.476_441_200_238_135),
            (17.721_956_849_489_075, 59.827_237_840_157_416),
            (32.736_379_862_222_535, 64.812_913_532_715_7),
            (17.785_990_476_999_146, 59.978_601_212_960_15),
            (17.540_629_864_129_883, 59.420_575_495_224_86),
            (67.720_686_376_485_69, 16.503_064_687_710_67),
            (68.160_596_132_669_31, 16.424_874_420_624_64),
            (63.165_025_055_799_35, 65.517_991_955_738_92),
            (45.939_591_944_608_55, 64.961_766_000_252_62),
            (45.926_901_758_108, 64.947_422_202_092_07),
            (45.902_668_357_286_316, 64.920_801_158_409_97),
            (45.816_175_163_183_075, 64.829_196_389_180_08),
            (45.375_199_139_509_064, 64.384_326_274_853_6),
        ];
        let vertices = points.iter().map(|&(x, y)| Vertex::line(x, y)).collect();
        let ring = Contour::new(Polyline::new(vertices, true)).unwrap();
        let radius_mm = 3.175 / 2.0;
        let (grown, _) = crate::nest(offset(&ring, radius_mm)).unwrap();
        let middle = Point::new(49.6, 47.3);
        assert!(
            grown.iter().all(|r| !r.contains_point(middle)),
            "the grown ring covers the triangle's middle: {grown:?}"
        );
        let area_mm2 = ring.signed_area_mm2().abs();
        let length_mm = ring.polyline().length_mm();
        let most_mm2 =
            area_mm2 + length_mm * radius_mm + std::f64::consts::PI * radius_mm * radius_mm;
        let grown_mm2 = crate::area_mm2(&grown);
        assert!(
            grown_mm2 > area_mm2 && grown_mm2 <= most_mm2,
            "grown {grown_mm2} mm², ring {area_mm2} mm², at most {most_mm2} mm²"
        );
    }

    /// The part of #513's male band (lettering seed `0xc0`, 90° bit) its
    /// cut-out path crossed itself on: a side drawn as chords, one of them
    /// 0.052 mm long and turning 1.2° from the next, shrunk by 2.382 mm
    /// (the V wall's `P·tan(α/2)` plus the end mill's radius).
    /// cavalier_contours trims the short chord's offset away but leaves a
    /// spike where it was: the loop runs to a point, 0.0007 mm on and
    /// straight back, so it meets itself and the Profile refused it, "the
    /// outline crosses itself". Every piece is a contour that does not.
    #[test]
    fn inward_offset_past_a_short_chord_leaves_no_spike() {
        let ring = Contour::new(Polyline::new(
            [
                (14.919_361_683_171_466, 34.656_471_247_386_08),
                (14.895_567_151_349_262, 28.453_857_118_796_45),
                (14.895_206_543_248_37, 28.401_987_428_378_206),
                (14.902_096_363_347_248, 27.910_923_714_350_8),
                (18.386_662_217_419_82, 19.666_971_499_632_936),
                (33.527_074_786_465_84, 14.744_692_618_559_938),
            ]
            .iter()
            .map(|&(x, y)| Vertex::line(x, y))
            .collect(),
            true,
        ))
        .unwrap();
        let inset = offset(&ring, -2.382_169_110_610_073_3);
        assert_eq!(inset.len(), 1, "{inset:?}");
        for piece in inset {
            let checked = Contour::new(piece.polyline().clone());
            assert!(checked.is_ok(), "{checked:?}: {piece:?}");
        }
    }

    /// #555: a hole of lettering seed `0xc4`'s male surround (90° bit),
    /// cut down from 266 vertices to the 18 that still show the fault: a
    /// letter's curve comes back to a sharp point beside a bay, and the
    /// hole, clockwise, is grown by the floor's inset, `P·tan(α/2)`.
    /// cavalier_contours returned open pieces at every tolerance, and the
    /// bay's loop, closed by a straight line across the round join at the
    /// point, came 0.016 mm nearer the hole than the inset; the V-bit's
    /// floor ring ran along it and the generator refused its own move.
    /// Every point of the offset is at least the offset distance from the
    /// hole.
    #[test]
    fn grown_hole_beside_a_sharp_point_keeps_its_distance() {
        let points = [
            (21.234_263_152_266_09, 19.361_309_663_903_345),
            (21.463_291_794_443_673, 19.342_558_221_470_94),
            (21.514_222_532_892_77, 19.284_130_291_592_707),
            (21.554_336_518_431_253, 19.238_450_543_534_388),
            (21.597_733_289_385_385, 19.194_055_394_780_268),
            (21.644_542_009_020_395, 19.150_919_513_356_317),
            (21.694_906_562_948_77, 19.109_028_832_566_37),
            (21.748_985_261_107_034, 19.068_380_729_806_055),
            (21.803_826_600_695_2, 19.031_470_672_738_184),
            (21.862_703_234_339_303, 18.996_372_656_476_13),
            (21.925_833_732_271_737, 18.963_120_655_667_414),
            (21.993_453_056_002_206, 18.931_766_764_771_57),
            (22.125_035_792_971_2, 18.881_760_315_549_005),
            (22.398_170_382_166_45, 18.824_897_544_037_928),
            (24.242_156_774_187_63, 18.771_547_035_824_884),
            (24.180_380_255_365_915, 18.718_938_665_043_94),
            (24.180_266_350_889_75, 18.718_841_628_682_245),
            (22.929_796_010_637_826, 18.292_408_542_286_98),
        ];
        let vertices = points.iter().map(|&(x, y)| Vertex::line(x, y)).collect();
        let hole = Contour::new(Polyline::new(vertices, true))
            .unwrap()
            .reversed();
        let inset_mm = 1.263_323_573_564_829_8;
        let grown = offset(&hole, inset_mm);
        assert!(!grown.is_empty());
        let from_hole = |p: Point| {
            hole.polyline()
                .segments()
                .map(|s| crate::point_segment_distance_mm(s, p))
                .fold(f64::INFINITY, f64::min)
        };
        for piece in &grown {
            let path = piece.polyline();
            let length_mm = path.length_mm();
            let mut at_mm = 0.0;
            while at_mm < length_mm {
                let (p, _) = path.point_at(at_mm).unwrap();
                let gap_mm = from_hole(p);
                assert!(
                    gap_mm >= inset_mm - 1e-4,
                    "{p:?} is {gap_mm} mm from the hole, under {inset_mm}: {grown:?}"
                );
                at_mm += 0.005;
            }
        }
    }

    /// The polylines of `contours`.
    fn lines(contours: &[Contour]) -> Vec<&Polyline> {
        contours.iter().map(Contour::polyline).collect()
    }

    /// #694: cavalier_contours takes arcs of at most a half turn. Shapes
    /// with an arc of 200°, 270° or 350° offset, in and out, to the same
    /// contours as the same shapes with that arc as two halves. The test
    /// covers a sector, a lobe and a notch on a rectangle, and an open
    /// arc offset to either side.
    #[test]
    fn arc_past_a_half_turn_offsets_like_its_split_halves() {
        const CLOSE_MM: f64 = 1e-5;
        for case in crate::big_arcs::cases() {
            let whole = Contour::new(case.whole.clone()).unwrap();
            let split = Contour::new(case.split.clone()).unwrap();
            assert_approx_eq!(whole.signed_area_mm2(), split.signed_area_mm2(), 1e-9);
            for delta_mm in [-3.0, -1.5, -0.5, 0.5, 1.5, 3.0] {
                let what = format!("{} offset by {delta_mm} mm", case.name);
                let (a, b) = (offset(&whole, delta_mm), offset(&split, delta_mm));
                assert_eq!(a.len(), b.len(), "{what}: {a:?} against {b:?}");
                let area = |cs: &[Contour]| cs.iter().map(Contour::signed_area_mm2).sum::<f64>();
                let length_mm: f64 = a.iter().map(|c| c.polyline().length_mm()).sum();
                assert!(
                    (area(&a) - area(&b)).abs() <= CLOSE_MM * length_mm.max(1.0),
                    "{what}: area {} against {}",
                    area(&a),
                    area(&b)
                );
                let off_mm = crate::big_arcs::deviation_mm(&lines(&a), &lines(&b));
                assert!(off_mm <= CLOSE_MM, "{what}: {off_mm} mm apart");
            }
        }
        for deg in crate::big_arcs::SWEEPS_DEG {
            let s = deg.to_radians();
            let whole = crate::big_arcs::open_arc(s, false);
            let split = crate::big_arcs::open_arc(s, true);
            for left_mm in [-3.0, -1.0, 1.0, 3.0] {
                let what = format!("open arc of {deg}° offset {left_mm} mm left");
                let (a, b) = (offset_open(&whole, left_mm), offset_open(&split, left_mm));
                assert_eq!(a.len(), b.len(), "{what}: {a:?} against {b:?}");
                let off_mm = crate::big_arcs::deviation_mm(
                    &a.iter().collect::<Vec<_>>(),
                    &b.iter().collect::<Vec<_>>(),
                );
                assert!(off_mm <= CLOSE_MM, "{what}: {off_mm} mm apart");
            }
        }
    }

    mod to_cavalier {
        use super::super::{from_cavalier, to_cavalier};
        use crate::distance::distance_to_segment;
        use crate::polyline::{Polyline, Vertex};
        use proptest::prelude::*;
        use proptest::test_runner::RngSeed;

        /// A bulge: mostly any size up to ±50 (a sweep of 355°), and
        /// sometimes exactly 0 or ±1, just past ±1, or huge.
        fn bulge() -> impl Strategy<Value = f64> {
            prop_oneof![
                4 => -50.0..50.0_f64,
                1 => prop::sample::select(vec![0.0, 1.0, -1.0, 1.000_001, -1.000_001, 1e6, -1e6]),
            ]
        }

        /// Two to eight vertices within ±50 mm, some repeating the one
        /// before so a segment has no length, open or closed.
        fn polyline() -> impl Strategy<Value = Polyline> {
            let vertex = (-50.0..50.0_f64, -50.0..50.0_f64, bulge());
            (
                prop::collection::vec((vertex, prop::bool::weighted(0.1)), 2..8),
                any::<bool>(),
            )
                .prop_map(|(raw, closed)| {
                    let mut vertices: Vec<Vertex> = Vec::new();
                    for ((x, y, bulge), repeat) in raw {
                        let (x, y) = match vertices.last() {
                            Some(last) if repeat => (last.x, last.y),
                            _ => (x, y),
                        };
                        vertices.push(Vertex::new(x, y, bulge));
                    }
                    Polyline::new(vertices, closed)
                })
        }

        proptest! {
            #![proptest_config(ProptestConfig {
                cases: 2048,
                rng_seed: RngSeed::Fixed(0x0694_0694),
                failure_persistence: None,
                ..ProptestConfig::default()
            })]

            /// #694: whatever bulges a polyline holds, none past a half
            /// turn (|bulge| > 1) reaches cavalier_contours. What does is
            /// the same path: every vertex of the source in order, the
            /// same length and area, and every point of it on the source.
            #[test]
            fn no_bulge_above_one_reaches_cavalier(source in polyline()) {
                let back = from_cavalier(&to_cavalier(&source));
                for v in back.vertices() {
                    prop_assert!(v.bulge.abs() <= 1.0, "bulge {} reaches cavalier", v.bulge);
                }
                prop_assert_eq!(back.is_closed(), source.is_closed());
                let mut kept = back.vertices().iter();
                for v in source.vertices() {
                    prop_assert!(
                        kept.any(|w| w.point() == v.point()),
                        "vertex ({}, {}) is kept, in order", v.x, v.y
                    );
                }
                let scale_mm = 1e-9 * (1.0 + source.length_mm());
                prop_assert!((back.length_mm() - source.length_mm()).abs() <= scale_mm);
                prop_assert!(
                    (back.signed_area_mm2() - source.signed_area_mm2()).abs()
                        <= scale_mm * (1.0 + source.reach_mm())
                );
                for seg in back.segments() {
                    let Some((p, _)) = seg.point_at(seg.length_mm() / 3.0) else {
                        continue;
                    };
                    let off_mm = source
                        .segments()
                        .map(|s| distance_to_segment(s, p))
                        .fold(f64::INFINITY, f64::min);
                    prop_assert!(off_mm <= scale_mm, "{} mm off the source", off_mm);
                }
            }
        }
    }
}
