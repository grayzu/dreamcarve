// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A heightmap model placed on the stock, and the highest it reaches
//! over a grid's cell (`docs/specs/phase-7/design.md`, "Sampling: the
//! height grid"). No upstream: PureCutCNC has no heightmap models.
//!
//! A heightmap's surface is the blend of its picture's heights between
//! pixel middles ([`HeightSamples::at`]). A cell of the grid holds the
//! highest that surface reaches anywhere over it, as a mesh's cell does,
//! and it is found exactly, not sampled:
//!
//! - Between four pixel middles the blend is linear along each of the
//!   picture's axes, so it has no peak of its own inside: over any
//!   piece of the plane its highest is on the piece's edge.
//! - The edge of a cell's part in one such square is made of stretches
//!   of the square's sides, where the blend is linear and highest at an
//!   end, which is a pixel middle or a crossing with the cell's edge;
//!   and of stretches of the cell's own edges, where the blend is a
//!   quadratic of the distance along, which three values give exactly.
//!
//! So the highest over a cell is the highest of: the pixel middles in
//! the cell; and along each edge of the cell, cut where it crosses a row
//! or a column of pixel middles, each piece's two ends and, where its
//! quadratic peaks between them, that peak. The design's first draft
//! took the cell's corners, its middle and the pixel middles inside,
//! which misses a ridge that crosses a cell between its corners.
//!
//! Beside the picture the surface continues flat at its edge's height
//! (the maintainer's decision of 2026-12-02): a point off the footprint
//! takes the height of its nearest point of the footprint
//! (`HeightSamples::nearest`), so a cell off it holds the highest over
//! the box its corners' nearest points span, an edge's stretch or a
//! corner's pixel.
//!
//! The cell is placed in the picture by the inverse of the instance's
//! transform, so a turned, scaled or mirrored heightmap is read as
//! exactly as an upright one. Nothing else here depends on Y-up: the
//! picture's own top row is at its highest Y, which
//! [`HeightSamples`] settles.

use dc_geometry::{Point, Rect, Transform};
use dc_project::HeightSamples;

/// How much of a cell must be over the footprint for the cell to have a
/// height, as a fraction of the cell's size across the footprint's
/// edge. A cell that only touches the footprint, or overlaps it by
/// rounding, has none, as a mesh's has not
/// ([`dc_geometry::HeightGrid`]).
const OVERLAP_MIN_CELLS: f64 = 1e-10;

/// How narrow a box of nearest points may be, mm, and be taken as a
/// stretch of an edge or a corner: far under any cell, and over the
/// rounding of a clamp.
const BOX_THIN_MM: f64 = 1e-9;

/// A heightmap model as one of its instances places it. Z is absolute,
/// millimetres above the stock bottom.
#[derive(Debug, Clone)]
pub(crate) struct Picture {
    samples: HeightSamples,
    /// Project space to the definition's.
    to_definition: Transform,
    /// Where a height of 0 is.
    z_bottom_mm: f64,
    /// From a height of 0 to a height of 1, above 0.
    span_mm: f64,
}

/// A point of the picture in pixels, from the middle of the first
/// column and of the top row: `u` to the right, `v` down the rows.
#[derive(Debug, Clone, Copy)]
struct Pixel {
    u: f64,
    v: f64,
}

impl Picture {
    /// `samples` placed by `transform` (definition space to project
    /// space), its heights 0 and 1 at `z_bottom_mm` and `z_top_mm`.
    /// `None` when the transform cannot be undone, or the picture has
    /// no pixel.
    pub(crate) fn new(
        samples: HeightSamples,
        transform: Transform,
        z_bottom_mm: f64,
        z_top_mm: f64,
    ) -> Option<Self> {
        if samples.width_px == 0 || samples.height_px == 0 {
            return None;
        }
        Some(Self {
            samples,
            to_definition: transform.inverse()?,
            z_bottom_mm,
            span_mm: z_top_mm - z_bottom_mm,
        })
    }

    /// The surface's height at `p`, a point of project space, mm; `None`
    /// off the footprint. [`HeightSamples::at`], placed: what a test
    /// holds a grid's cells to.
    #[cfg(test)]
    pub(crate) fn top_at(&self, p: Point) -> Option<f64> {
        let fraction = self.samples.at(self.to_definition.apply(p))?;
        Some(self.z_of(fraction))
    }

    /// The continued surface's height at `p`, a point of project space,
    /// mm, when `p` is off the footprint: the height of its nearest
    /// point of the footprint ([`HeightSamples::at_nearest`]). `None` on
    /// the footprint, where the model itself is.
    pub(crate) fn beyond_at(&self, p: Point) -> Option<f64> {
        let q = self.to_definition.apply(p);
        let s = &self.samples;
        let off = q.x < 0.0 || q.y < 0.0 || q.x > s.width_mm || q.y > s.height_mm;
        if !off {
            return None;
        }
        Some(self.z_of(s.at_nearest(q)?))
    }

    /// A height from 0 to 1 as a Z, mm.
    fn z_of(&self, fraction: f64) -> f64 {
        self.z_bottom_mm + fraction * self.span_mm
    }

    /// The highest the surface reaches over `cell`, a rectangle of
    /// project space, mm, with the surface continued flat beyond the
    /// footprint at its edge's height (the maintainer's decision of
    /// 2026-12-02): each point off the footprint takes the height of its
    /// nearest point of the footprint ([`HeightSamples::nearest`]), so a
    /// cell off it, or across its edge, holds at least the edge's
    /// height level with it. The part of the cell over the footprint is
    /// found exactly, as the module's notes say how; the part off it is
    /// the highest over the box its corners' nearest points span, which
    /// holds every nearest point of the cell (taking the nearest point
    /// is a clamp on each axis of the footprint, which keeps each
    /// axis's order), so it is never below the surface and at most the
    /// rise across a cell above it. `None` only when neither has a
    /// height, which a picture with a pixel never is.
    pub(crate) fn highest_over(&self, cell: Rect) -> Option<f64> {
        let corners = [
            cell.min,
            Point::new(cell.max.x, cell.min.y),
            cell.max,
            Point::new(cell.min.x, cell.max.y),
        ]
        .map(|p| self.to_definition.apply(p));
        let over = self.highest_over_footprint(&corners);
        let beyond = self.highest_beyond(&corners);
        match (over, beyond) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        }
    }

    /// The highest the continued surface reaches over the part of the
    /// cell with corners `corners` (definition space) that is off the
    /// footprint; `None` when no corner is off it.
    fn highest_beyond(&self, corners: &[Point; 4]) -> Option<f64> {
        let (width_mm, height_mm) = (self.samples.width_mm, self.samples.height_mm);
        let off = |p: &Point| p.x < 0.0 || p.y < 0.0 || p.x > width_mm || p.y > height_mm;
        if !corners.iter().any(off) {
            return None;
        }
        let nearest = corners.map(|p| self.samples.nearest(p));
        let (min, max) = nearest.iter().fold(
            (
                Point::new(f64::INFINITY, f64::INFINITY),
                Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
            ),
            |(lo, hi), p| {
                (
                    Point::new(lo.x.min(p.x), lo.y.min(p.y)),
                    Point::new(hi.x.max(p.x), hi.y.max(p.y)),
                )
            },
        );
        let thin = |a: f64, b: f64| b - a <= BOX_THIN_MM;
        let highest = match (thin(min.x, max.x), thin(min.y, max.y)) {
            // A point: beyond a corner.
            (true, true) => self.fraction_at(self.pixel_of(min)),
            // A stretch of an edge.
            (true, false) | (false, true) => {
                self.highest_along(self.pixel_of(min), self.pixel_of(max), &mut Vec::new())
            }
            (false, false) => {
                let pixels = [min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)]
                    .map(|p| self.pixel_of(p));
                let mut cuts = Vec::new();
                let mut highest = self.highest_middle_within(&pixels);
                for (index, &from) in pixels.iter().enumerate() {
                    let to = pixels.get((index + 1) % pixels.len()).copied()?;
                    highest = highest.max(self.highest_along(from, to, &mut cuts));
                }
                highest
            }
        };
        highest.is_finite().then(|| self.z_of(highest))
    }

    /// The highest the surface reaches over the part of the cell with
    /// corners `corners` (definition space) over the footprint, exactly;
    /// `None` when no more than a sliver of it is.
    fn highest_over_footprint(&self, corners: &[Point; 4]) -> Option<f64> {
        let (width_mm, height_mm) = (self.samples.width_mm, self.samples.height_mm);
        // A cell wholly on the footprint is its own clipping: `clipped`
        // hands its corners back as they are, in their order. Slice 21:
        // the fine cells of a finish are made by the million, and are
        // nearly all of them on it.
        let on = |p: &Point| p.x >= 0.0 && p.x <= width_mm && p.y >= 0.0 && p.y <= height_mm;
        let cut_to_it;
        let over: &[Point] = if corners.iter().all(on) {
            corners
        } else {
            cut_to_it = clipped(corners, width_mm, height_mm);
            &cut_to_it
        };
        // How far the part over the footprint reaches along each of the
        // footprint's axes, against the cell's own reach along it.
        let reach = |points: &[Point], of: fn(&Point) -> f64| {
            let (low, high) = points
                .iter()
                .map(of)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
                    (l.min(v), h.max(v))
                });
            high - low
        };
        for of in [(|p: &Point| p.x) as fn(&Point) -> f64, |p: &Point| p.y] {
            let (part, whole) = (reach(over, of), reach(corners, of));
            // `part` is not a number for no points at all.
            if part.is_nan() || part <= whole * OVERLAP_MIN_CELLS {
                return None;
            }
        }
        // A quadrilateral cut to a rectangle has at most eight corners.
        let mut held = [Pixel { u: 0.0, v: 0.0 }; 8];
        let mut more = Vec::new();
        let pixels: &[Pixel] = if over.len() <= held.len() {
            for (slot, &p) in held.iter_mut().zip(over) {
                *slot = self.pixel_of(p);
            }
            held.get(..over.len()).unwrap_or_default()
        } else {
            more.extend(over.iter().map(|&p| self.pixel_of(p)));
            &more
        };
        let mut highest = f64::NEG_INFINITY;
        let mut cuts = Vec::new();
        for (index, &from) in pixels.iter().enumerate() {
            let to = pixels.get((index + 1) % pixels.len()).copied()?;
            highest = highest.max(self.highest_along(from, to, &mut cuts));
        }
        highest = highest.max(self.highest_middle_within(pixels));
        highest.is_finite().then(|| self.z_of(highest))
    }

    /// A point of definition space in pixels.
    fn pixel_of(&self, p: Point) -> Pixel {
        let s = &self.samples;
        Pixel {
            u: p.x / s.width_mm * f64::from(s.width_px) - 0.5,
            v: (s.height_mm - p.y) / s.height_mm * f64::from(s.height_px) - 0.5,
        }
    }

    /// The blended height at `p`, 0 to 1: [`HeightSamples::at`]'s
    /// arithmetic, for a point already known to be over the footprint.
    /// Beyond the outermost pixel middles the nearest stand in.
    fn fraction_at(&self, p: Pixel) -> f64 {
        let s = &self.samples;
        let (i0, i1, across) = between(p.u, s.width_px.saturating_sub(1));
        let (j0, j1, down) = between(p.v, s.height_px.saturating_sub(1));
        let at = |i: u32, j: u32| s.sample(i, j).unwrap_or(0.0);
        let top = at(i0, j0) * (1.0 - across) + at(i1, j0) * across;
        let bottom = at(i0, j1) * (1.0 - across) + at(i1, j1) * across;
        top * (1.0 - down) + bottom * down
    }

    /// The highest the blend reaches along the straight edge from
    /// `from` to `to`: the edge is cut where it crosses a row or a
    /// column of pixel middles, and on each piece the blend is a
    /// quadratic of the distance along, known from its two ends and its
    /// middle. `cuts` is room to work in, kept between edges.
    fn highest_along(&self, from: Pixel, to: Pixel, cuts: &mut Vec<f64>) -> f64 {
        let s = &self.samples;
        cuts.clear();
        crossings(from.u, to.u, s.width_px, cuts);
        crossings(from.v, to.v, s.height_px, cuts);
        let at = |t: f64| {
            self.fraction_at(Pixel {
                u: from.u + (to.u - from.u) * t,
                v: from.v + (to.v - from.v) * t,
            })
        };
        let piece = |t0: f64, t1: f64| {
            let (f0, f1, middle) = (at(t0), at(t1), at((t0 + t1) / 2.0));
            let mut highest = f0.max(f1);
            // f(s) = f0 + b·s + a·s² for s from 0 to 1 along the piece.
            let a = 2.0 * (f0 + f1 - 2.0 * middle);
            let b = f1 - f0 - a;
            if a < 0.0 {
                let peak_at = -b / (2.0 * a);
                if peak_at > 0.0 && peak_at < 1.0 {
                    highest = highest.max(f0 + b * peak_at + a * peak_at * peak_at);
                }
            }
            highest
        };
        // An edge that crosses no row or column is one piece, and `cuts`
        // is not touched: most edges of a fine cell (slice 21).
        if cuts.is_empty() {
            return f64::NEG_INFINITY.max(piece(0.0, 1.0));
        }
        cuts.extend([0.0, 1.0]);
        cuts.sort_by(f64::total_cmp);
        let mut highest = f64::NEG_INFINITY;
        for pair in cuts.windows(2) {
            let [t0, t1] = *pair else { continue };
            highest = highest.max(piece(t0, t1));
        }
        highest
    }

    /// The highest pixel inside the convex outline `pixels`, its edge
    /// included; none is `−∞`.
    fn highest_middle_within(&self, pixels: &[Pixel]) -> f64 {
        let s = &self.samples;
        let span = |of: fn(&Pixel) -> f64, count: u32| {
            let (low, high) = pixels
                .iter()
                .map(of)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
                    (l.min(v), h.max(v))
                });
            whole_between(low, high, count)
        };
        let (Some(columns), Some(rows)) = (span(|p| p.u, s.width_px), span(|p| p.v, s.height_px))
        else {
            return f64::NEG_INFINITY;
        };
        // Which way round the outline runs: a mirrored instance turns it.
        let turn: f64 = pixels
            .iter()
            .zip(pixels.iter().cycle().skip(1))
            .map(|(a, b)| a.u * b.v - b.u * a.v)
            .sum();
        let inside = |u: f64, v: f64| {
            pixels
                .iter()
                .zip(pixels.iter().cycle().skip(1))
                .all(|(a, b)| ((b.u - a.u) * (v - a.v) - (b.v - a.v) * (u - a.u)) * turn >= 0.0)
        };
        let mut highest = f64::NEG_INFINITY;
        for j in rows.0..=rows.1 {
            for i in columns.0..=columns.1 {
                if inside(f64::from(i), f64::from(j))
                    && let Some(fraction) = s.sample(i, j)
                {
                    highest = highest.max(fraction);
                }
            }
        }
        highest
    }
}

/// The two samples `at` lies between on an axis of samples `0..=last`,
/// and how far it is from the first to the second, 0 to 1; past either
/// end both are the end. As `dc_project`'s own.
fn between(at: f64, last: u32) -> (u32, u32, f64) {
    let at = at.clamp(0.0, f64::from(last));
    let low = at.floor();
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=last above"
    )]
    let first = low as u32;
    (first, first.saturating_add(1).min(last), at - low)
}

/// Adds to `cuts` how far along a run from `from` to `to`, 0 to 1, it
/// crosses each whole number strictly between them that is a sample of
/// an axis of `count` samples.
fn crossings(from: f64, to: f64, count: u32, cuts: &mut Vec<f64>) {
    let (low, high) = (from.min(to), from.max(to));
    let Some((first, last)) = whole_between(low, high, count) else {
        return;
    };
    for k in first..=last {
        let at = f64::from(k);
        if at > low && at < high {
            cuts.push((at - from) / (to - from));
        }
    }
}

/// The whole numbers from `low` to `high` that are samples of an axis
/// of `count` samples: the first and the last. `None` when there is
/// none.
fn whole_between(low: f64, high: f64, count: u32) -> Option<(u32, u32)> {
    if low.is_nan() || high.is_nan() || count == 0 {
        return None;
    }
    let (first, last) = (low.ceil().max(0.0), high.floor().min(f64::from(count - 1)));
    if last < first {
        return None;
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to the axis's samples above"
    )]
    Some((first as u32, last as u32))
}

/// The convex outline `corners` cut to the footprint, `[0, width_mm] ×
/// [0, height_mm]` of definition space: Sutherland and Hodgman's
/// clipping, a side at a time.
fn clipped(corners: &[Point; 4], width_mm: f64, height_mm: f64) -> Vec<Point> {
    type Side = (fn(Point) -> f64, f64, bool);
    let sides: [Side; 4] = [
        (|p| p.x, 0.0, true),
        (|p| p.x, width_mm, false),
        (|p| p.y, 0.0, true),
        (|p| p.y, height_mm, false),
    ];
    let mut outline = corners.to_vec();
    let mut next = Vec::with_capacity(8);
    for (of, limit, keep_above) in sides {
        let kept = |p: Point| {
            if keep_above {
                of(p) >= limit
            } else {
                of(p) <= limit
            }
        };
        next.clear();
        let Some(&last) = outline.last() else {
            return outline;
        };
        let mut before = last;
        for &p in &outline {
            if kept(before) != kept(p) {
                // The two are on opposite sides, so they differ there.
                let t = (limit - of(before)) / (of(p) - of(before));
                next.push(Point::new(
                    before.x + (p.x - before.x) * t,
                    before.y + (p.y - before.y) * t,
                ));
            }
            if kept(p) {
                next.push(p);
            }
            before = p;
        }
        std::mem::swap(&mut outline, &mut next);
    }
    outline
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "test code reports failure by panicking"
    )]

    use super::*;
    use dc_geometry::assert_approx_eq;
    use proptest::prelude::*;

    /// A picture of `width_px` × `height_px` over 12 × 9 mm whose
    /// heights are `of(column, row)`, placed by `transform` from 2 to
    /// 7 mm.
    fn picture(
        width_px: u32,
        height_px: u32,
        transform: Transform,
        of: impl Fn(u32, u32) -> f64,
    ) -> Picture {
        let height_fractions = (0..height_px)
            .flat_map(|j| (0..width_px).map(move |i| (i, j)))
            .map(|(i, j)| of(i, j))
            .collect();
        let samples = HeightSamples {
            width_px,
            height_px,
            width_mm: 12.0,
            height_mm: 9.0,
            height_fractions,
        };
        Picture::new(samples, transform, 2.0, 7.0).unwrap()
    }

    /// Heights with no pattern a blend could flatter: a hash of the
    /// pixel, 0 to 1.
    fn rough(i: u32, j: u32) -> f64 {
        let mixed = (i.wrapping_mul(2_654_435_761) ^ j.wrapping_mul(40_503)).wrapping_mul(97);
        f64::from(mixed % 1000) / 999.0
    }

    /// This module's blend is `HeightSamples::at`'s: the surface a cell
    /// is measured against is the one the project defines.
    #[test]
    fn the_blend_is_the_projects() {
        let picture = picture(7, 5, Transform::IDENTITY, rough);
        for step in 0..400 {
            let p = Point::new(
                12.0 * f64::from(step % 20) / 19.0,
                9.0 * f64::from(step / 20) / 19.0,
            );
            let want = picture.samples.at(p).unwrap();
            assert_approx_eq!(picture.fraction_at(picture.pixel_of(p)), want, 1e-12);
            assert_approx_eq!(picture.top_at(p).unwrap(), 2.0 + 5.0 * want, 1e-12);
        }
        assert!(picture.top_at(Point::new(12.1, 4.0)).is_none());
    }

    /// The case the design's first rule missed: a ridge along a row of
    /// pixel middles, crossed by a cell narrower than a pixel that
    /// holds no pixel middle. The cell's corners and its middle are all
    /// below the ridge; the highest is where the cell's edge crosses
    /// it.
    #[test]
    fn a_ridge_between_a_cells_corners_is_found() {
        // Three rows over 9 mm: row middles at y = 7.5, 4.5 and 1.5, the
        // middle row high.
        let picture = picture(
            4,
            3,
            Transform::IDENTITY,
            |_, j| if j == 1 { 1.0 } else { 0.0 },
        );
        let cell = Rect {
            min: Point::new(5.0, 4.0),
            max: Point::new(5.5, 4.9),
        };
        for corner in [cell.min, cell.max] {
            assert!(picture.top_at(corner).unwrap() < 6.5);
        }
        assert_approx_eq!(picture.highest_over(cell).unwrap(), 7.0, 1e-12);
    }

    /// The other thing a cell's corners miss: on an edge that slants
    /// across the picture the blend is a quadratic of the distance
    /// along, and can peak between the edge's ends. Four pixels with
    /// one high make the blend `u · v` between them; a cell turned 45°
    /// has an edge along `u + v = s`, on which `u · v` is highest in
    /// the middle, at `s² / 4`, and the rest of the cell is on the low
    /// side of that edge. Every corner of the cell is lower.
    #[test]
    fn a_peak_along_a_slanting_edge_is_found() {
        let samples = HeightSamples {
            width_px: 2,
            height_px: 2,
            width_mm: 2.0,
            height_mm: 2.0,
            // Top row first: the high pixel is the bottom right.
            height_fractions: vec![0.0, 0.0, 0.0, 1.0],
        };
        let turn = Transform::rotate(std::f64::consts::FRAC_PI_4);
        let picture = Picture::new(samples, turn, 0.0, 1.0).unwrap();
        // A cell of project space round the middle of the four pixels.
        let middle = turn.apply(Point::new(1.0, 1.0));
        let half = 0.15;
        let cell = Rect {
            min: Point::new(middle.x - half, middle.y - half),
            max: Point::new(middle.x + half, middle.y + half),
        };
        let got = picture.highest_over(cell).unwrap();
        let corners = [
            cell.min,
            cell.max,
            Point::new(cell.min.x, cell.max.y),
            Point::new(cell.max.x, cell.min.y),
        ]
        .map(|p| picture.top_at(p).unwrap());
        let highest_corner = corners.into_iter().fold(0.0, f64::max);
        // The edge towards the high pixel is `u + v = 1 + 0.15 · √2`.
        let s = 1.0 + half * std::f64::consts::SQRT_2;
        assert_approx_eq!(got, s * s / 4.0, 1e-12);
        assert!(
            got > highest_corner + 0.01,
            "{got} against {highest_corner}"
        );
        // And nothing in the cell is higher.
        for a in 0..=200 {
            for b in 0..=200 {
                let p = Point::new(
                    cell.min.x + 2.0 * half * f64::from(a) / 200.0,
                    cell.min.y + 2.0 * half * f64::from(b) / 200.0,
                );
                assert!(picture.top_at(p).unwrap() <= got + 1e-12, "{p:?}");
            }
        }
    }

    /// A cell over one pixel middle holds at least that pixel, and a
    /// flat picture is flat over every cell.
    #[test]
    fn a_flat_picture_is_flat_over_every_cell() {
        let picture = picture(6, 4, Transform::rotate(0.4), |_, _| 0.6);
        let cell = Rect {
            min: Point::new(1.0, 3.0),
            max: Point::new(1.7, 3.7),
        };
        assert_approx_eq!(picture.highest_over(cell).unwrap(), 5.0, 1e-12);
    }

    /// The maintainer's decision of 2026-12-02: outside a heightmap's
    /// rectangle the surface continues flat at the picture's edge
    /// height, each point taking the height of the nearest point of the
    /// rectangle's border. So a cell off the footprint holds the highest
    /// of the edge it faces, over the stretch of the edge level with
    /// it; a cell beyond a corner holds the corner pixel's height; and a
    /// cell across the edge holds at least what it holds inside and at
    /// least the edge beside it. Never below the extended surface at any
    /// point of the cell.
    #[test]
    fn a_cell_off_the_footprint_takes_the_edges_height() {
        // 12 × 9 mm from (10, 20) to (22, 29), six columns, four rows.
        let shifted = picture(6, 4, Transform::translate(10.0, 20.0), rough);
        let z_of = |fraction: f64| 2.0 + 5.0 * fraction;
        let cell = |x: f64, y: f64| Rect {
            min: Point::new(x, y),
            max: Point::new(x + 1.0, y + 1.0),
        };
        // The extended surface at a point: the blend at the nearest
        // point of the footprint.
        let extended = |p: Point| {
            let nearest = Point::new(p.x.clamp(10.0, 22.0), p.y.clamp(20.0, 29.0));
            shifted.top_at(nearest).unwrap()
        };
        let highest_sampled = |c: Rect| {
            let mut highest = f64::NEG_INFINITY;
            for a in 0..=100 {
                for b in 0..=100 {
                    let p = Point::new(
                        c.min.x + (c.max.x - c.min.x) * f64::from(a) / 100.0,
                        c.min.y + (c.max.y - c.min.y) * f64::from(b) / 100.0,
                    );
                    highest = highest.max(extended(p));
                }
            }
            highest
        };
        for (x, y) in [
            // Left of the left edge, level with it.
            (5.0, 22.0),
            // Touching the left edge.
            (9.0, 22.0),
            // Above the top edge, below the bottom one, right of the
            // right one.
            (14.0, 31.0),
            (14.0, 15.0),
            (25.0, 24.5),
            // Across the left edge, and across the top right corner.
            (9.5, 22.0),
            (21.5, 28.5),
        ] {
            let c = cell(x, y);
            let got = shifted
                .highest_over(c)
                .unwrap_or_else(|| panic!("{c:?}: no height"));
            let sampled = highest_sampled(c);
            assert!(
                got >= sampled - 1e-9 && got <= sampled + 1e-3,
                "{c:?}: {got} against {sampled} sampled"
            );
        }
        // Beyond a corner, the corner pixel: the top right is column 5
        // of the top row, the bottom left column 0 of the bottom row.
        assert_approx_eq!(
            shifted.highest_over(cell(30.0, 35.0)).unwrap(),
            z_of(rough(5, 0)),
            1e-12
        );
        assert_approx_eq!(
            shifted.highest_over(cell(0.0, 0.0)).unwrap(),
            z_of(rough(0, 3)),
            1e-12
        );
        // Turned, the nearest point is the turned rectangle's: a cell
        // far beyond the turned picture's corner still holds that
        // corner's pixel.
        let turned = picture(6, 4, Transform::rotate(0.4), rough);
        let corner = Transform::rotate(0.4).apply(Point::new(12.0, 9.0));
        let far = Point::new(
            corner.x + 30.0 * 0.4_f64.cos(),
            corner.y + 30.0 * 0.4_f64.sin(),
        );
        let c = Rect {
            min: Point::new(far.x + 20.0, far.y + 20.0),
            max: Point::new(far.x + 20.5, far.y + 20.5),
        };
        assert_approx_eq!(turned.highest_over(c).unwrap(), z_of(rough(5, 0)), 1e-12);
    }

    /// A transform that cannot be undone places nothing.
    #[test]
    fn a_singular_transform_places_nothing() {
        let samples = HeightSamples {
            width_px: 1,
            height_px: 1,
            width_mm: 1.0,
            height_mm: 1.0,
            height_fractions: vec![0.5],
        };
        assert!(Picture::new(samples, Transform::scale(0.0, 1.0), 0.0, 1.0).is_none());
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// The safety property of a heightmap's grid: over any cell,
        /// however the instance is turned, scaled or mirrored and
        /// whatever the cell's size against a pixel, the cell's height
        /// is never below the surface at any point of the cell, the
        /// surface continued flat beyond the footprint at its edge (the
        /// maintainer's decision of 2026-12-02). Over a cell wholly on
        /// the footprint it is the surface's height somewhere in it: no
        /// sampled point is higher, and one comes within what the
        /// surface can rise between samples. A cell that reaches off it
        /// holds the box of its nearest points, which may be up to the
        /// rise across the cell above the highest point, never more
        /// than the picture's top.
        #[test]
        fn a_cell_holds_exactly_the_highest_of_the_blend(
            angle in -3.2..3.2_f64,
            scale in 0.3..3.0_f64,
            mirrored in any::<bool>(),
            x in -2.0..10.0_f64, y in -2.0..8.0_f64,
            side in 0.05..4.0_f64,
            width_px in 1..9_u32, height_px in 1..9_u32,
        ) {
            let flip = if mirrored { -1.0 } else { 1.0 };
            let transform = Transform::scale(scale * flip, scale)
                .then(Transform::rotate(angle))
                .then(Transform::translate(3.0, -4.0));
            let picture = picture(width_px, height_px, transform, rough);
            // A cell placed in definition space and carried to the
            // project's, so that it lands on the footprint.
            let corner = transform.apply(Point::new(x, y));
            let cell = Rect { min: corner, max: Point::new(corner.x + side, corner.y + side) };
            let got = picture.highest_over(cell);
            prop_assert!(got.is_some(), "a cell with no height");
            let got = got.unwrap_or_default();
            let steps = 40;
            let mut sampled = f64::NEG_INFINITY;
            let mut whole = true;
            for a in 0..=steps {
                for b in 0..=steps {
                    let p = Point::new(
                        cell.min.x + side * f64::from(a) / f64::from(steps),
                        cell.min.y + side * f64::from(b) / f64::from(steps),
                    );
                    let z_mm = match picture.top_at(p) {
                        Some(z_mm) => z_mm,
                        None => {
                            whole = false;
                            picture.beyond_at(p).unwrap_or(f64::NEG_INFINITY)
                        }
                    };
                    sampled = sampled.max(z_mm);
                }
            }
            prop_assert!(got >= sampled - 1e-9, "cell {got} below a point at {sampled}");
            prop_assert!((2.0 - 1e-9..=7.0 + 1e-9).contains(&got));
            if whole {
                // Between samples the blend rises at most the whole
                // span over one pixel; a sample step is this many
                // pixels at the most.
                let pixel_mm = (12.0 / f64::from(width_px)).min(9.0 / f64::from(height_px));
                let step_px = side / f64::from(steps) / scale / pixel_mm;
                prop_assert!(
                    got <= sampled + 5.0 * 2.0 * step_px + 1e-9,
                    "cell {got} above every point, the highest {sampled}"
                );
            }
        }
    }
}
