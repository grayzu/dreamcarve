// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/import/dxf.ts (findKnotSpan, evaluateSplinePoint, sampledSplinePoints)

//! Rational B-spline evaluation by de Boor's algorithm, and its fitting
//! with tangent arcs to a distance tolerance, for `SPLINE` entities
//! (`docs/specs/phase-2/design.md`, "Algorithms → DXF import", step 2).
//! Upstream samples a fixed eight points per knot span; here each span
//! is fitted with arcs within the tolerance (`dc_geometry::biarc`; after
//! the maintainer's request of 2026-12-01: an imported curve is arcs, as
//! a drawn oval is), its tangents read from its own side of each knot, so
//! a smooth knot joins smoothly and a corner at a repeated knot stays
//! one.
//!
//! Indexing: every index below is bounded by the length checks in
//! [`BSpline::new`] (knots ≥ control points + degree + 1, control points >
//! degree), which de Boor's recurrence relies on.
#![allow(
    clippy::indexing_slicing,
    reason = "indices are bounded by the checks in BSpline::new; see the module doc"
)]

use dc_geometry::biarc::{ArcFit, IMPORT_MAX_DEPTH, SmoothCurve, fit_arcs, merged_lines};
use dc_geometry::{Point, Vec2, Vertex};

/// Highest degree a spline is evaluated at. AutoCAD draws splines of
/// degree 1 to 11; de Boor's work per point grows with the square of the
/// degree, so a file's degree is never trusted past this.
pub(super) const MAX_SPLINE_DEGREE: usize = 11;

/// Spans narrower than this in parameter space are empty (repeated knots).
const KNOT_EPS: f64 = 1e-12;

/// A rational B-spline in homogeneous form: each control point carries its
/// weight, and evaluation divides out the weight at the end.
pub(super) struct BSpline {
    degree: usize,
    knots: Vec<f64>,
    /// `(x · w, y · w, w)` per control point.
    control: Vec<(f64, f64, f64)>,
}

impl BSpline {
    /// A spline of `degree` over `knots` through the weighted `points`.
    /// `None` when the data cannot describe one: degree below 1 or above
    /// [`MAX_SPLINE_DEGREE`], fewer control points than the degree needs,
    /// too few knots, a weight that is not positive, or an empty domain.
    /// Missing weights are 1.
    pub(super) fn new(
        degree: usize,
        knots: &[f64],
        points: &[Point],
        weights: &[f64],
    ) -> Option<Self> {
        if degree == 0
            || degree > MAX_SPLINE_DEGREE
            || points.len() <= degree
            || knots.len() < points.len() + degree + 1
        {
            return None;
        }
        if knots.iter().any(|k| !k.is_finite()) || knots.windows(2).any(|w| w[1] < w[0]) {
            return None;
        }
        let n = points.len() - 1;
        if knots[n + 1] - knots[degree] <= KNOT_EPS {
            return None;
        }
        let control = points
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let w = weights.get(i).copied().unwrap_or(1.0);
                (w.is_finite() && w > 0.0).then_some((p.x * w, p.y * w, w))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            degree,
            knots: knots.to_vec(),
            control,
        })
    }

    /// The parameter range the curve is defined on.
    fn domain(&self) -> (f64, f64) {
        let n = self.control.len() - 1;
        (self.knots[self.degree], self.knots[n + 1])
    }

    /// Index of the knot span holding `u`, in `degree ..= n`.
    fn knot_span(&self, u: f64) -> usize {
        let n = self.control.len() - 1;
        if u >= self.knots[n + 1] {
            // The last non-empty span owns the domain's end.
            return (self.degree..=n)
                .rev()
                .find(|&i| self.knots[i + 1] - self.knots[i] > KNOT_EPS)
                .unwrap_or(n);
        }
        if u <= self.knots[self.degree] {
            return self.degree;
        }
        let (mut low, mut high) = (self.degree, n + 1);
        let mut mid = (low + high) / 2;
        while u < self.knots[mid] || u >= self.knots[mid + 1] {
            if u < self.knots[mid] {
                high = mid;
            } else {
                low = mid;
            }
            mid = (low + high) / 2;
        }
        mid
    }

    /// The point at parameter `u` (clamped to the domain) by de Boor's
    /// algorithm on the homogeneous control points.
    pub(super) fn point_at(&self, u: f64) -> Point {
        let (start, end) = self.domain();
        let u = u.clamp(start, end);
        let span = self.knot_span(u);
        let p = self.degree;
        let mut d: Vec<(f64, f64, f64)> = (0..=p).map(|j| self.control[span - p + j]).collect();
        for r in 1..=p {
            for j in (r..=p).rev() {
                let i = span - p + j;
                let denominator = self.knots[i + p - r + 1] - self.knots[i];
                let alpha = if denominator.abs() <= KNOT_EPS {
                    0.0
                } else {
                    (u - self.knots[i]) / denominator
                };
                let (ax, ay, aw) = d[j - 1];
                let (bx, by, bw) = d[j];
                d[j] = (
                    (1.0 - alpha) * ax + alpha * bx,
                    (1.0 - alpha) * ay + alpha * by,
                    (1.0 - alpha) * aw + alpha * bw,
                );
            }
        }
        let (x, y, w) = d[p];
        if w.abs() <= KNOT_EPS {
            // Weights are positive and convex combinations stay positive;
            // only rounding could land here, and then the point is lost.
            return Point::new(f64::NAN, f64::NAN);
        }
        Point::new(x / w, y / w)
    }

    /// The curve as tangent arcs within `tolerance_mm`, from its start to
    /// its end: each knot span fitted alone, then runs of straight pieces
    /// in line made one. The last vertex is the curve's end. `None` as
    /// soon as more than `limit` vertices would be needed.
    pub(super) fn arcs(&self, tolerance_mm: f64, limit: usize) -> Option<Vec<Vertex>> {
        let (start, end) = self.domain();
        let n = self.control.len() - 1;
        let fit = ArcFit {
            tolerance_mm,
            max_depth: IMPORT_MAX_DEPTH,
        };
        let mut out = Vec::new();
        for i in self.degree..=n {
            let (u0, u1) = (self.knots[i].max(start), self.knots[i + 1].min(end));
            if u1 - u0 <= KNOT_EPS {
                continue;
            }
            let span = Span {
                spline: self,
                u0,
                u1,
            };
            if !fit_arcs(&span, u0, u1, fit, limit, &mut out) {
                return None;
            }
        }
        let last = self.point_at(end);
        let mut vertices = merged_lines(out, last);
        if vertices.len() >= limit {
            return None;
        }
        vertices.push(Vertex::line(last.x, last.y));
        Some(vertices)
    }
}

/// One knot span of a spline, `u0..u1`, a polynomial (rational) piece:
/// smooth inside, its tangents at its ends its own.
struct Span<'a> {
    spline: &'a BSpline,
    u0: f64,
    u1: f64,
}

/// How far a span's direction is read along it, as a fraction of it: a
/// second-order difference that far is exact to far below the flat
/// corner limit, and inside every piece the fitter can halve it into.
const DIFFERENCE_FRACTION: f64 = 1e-7;

impl SmoothCurve for Span<'_> {
    fn point(&self, t: f64) -> Point {
        self.spline.point_at(t)
    }

    /// A second-order one-sided difference, on the side of `t` that is
    /// inside the span: `(−3P(t) + 4P(t+h) − P(t+2h)) / 2h` ahead, the
    /// mirror behind.
    fn direction(&self, t: f64, ahead: bool) -> Option<Vec2> {
        let h = (self.u1 - self.u0) * DIFFERENCE_FRACTION;
        let h = if ahead { h } else { -h };
        let (p0, p1, p2) = (
            self.spline.point_at(t),
            self.spline.point_at(t + h),
            self.spline.point_at(t + 2.0 * h),
        );
        let d = Vec2::new(
            -3.0 * p0.x + 4.0 * p1.x - p2.x,
            -3.0 * p0.y + 4.0 * p1.y - p2.y,
        );
        let d = if ahead { d } else { -d };
        (d.x.is_finite() && d.y.is_finite() && d.length() > 0.0).then_some(d)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "tests")]

    use super::*;
    use dc_geometry::assert_approx_eq;

    /// Degree 1 through three points is the polyline through them: two
    /// lines, the corner at the middle knot kept; past its limit the fit
    /// stops.
    #[test]
    fn degree_one_is_the_control_polygon() {
        let points = [
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
        ];
        let spline = BSpline::new(1, &[0.0, 0.0, 1.0, 2.0, 2.0], &points, &[]).unwrap();
        let vertices = spline.arcs(0.01, usize::MAX).unwrap();
        assert_eq!(vertices.len(), 3, "{vertices:?}");
        for (got, want) in vertices.iter().zip(points) {
            assert_approx_eq!(got.x, want.x, 1e-9);
            assert_approx_eq!(got.y, want.y, 1e-9);
            assert_approx_eq!(got.bulge, 0.0, 0.0);
        }
        assert_eq!(
            spline.arcs(0.01, 2).map(|v| v.len()),
            None,
            "stops past the limit"
        );
    }

    /// A clamped cubic with four control points is a Bézier: at u = 0.5 the
    /// point is (P0 + 3 P1 + 3 P2 + P3) / 8.
    #[test]
    fn clamped_cubic_is_a_bezier() {
        let points = [
            Point::new(0.0, 0.0),
            Point::new(0.0, 10.0),
            Point::new(10.0, 10.0),
            Point::new(10.0, 0.0),
        ];
        let knots = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let spline = BSpline::new(3, &knots, &points, &[]).unwrap();
        let p = spline.point_at(0.5);
        assert_approx_eq!(p.x, 5.0, 1e-12);
        assert_approx_eq!(p.y, 7.5, 1e-12);
    }

    #[test]
    fn invalid_data_is_none() {
        let points = [Point::new(0.0, 0.0), Point::new(1.0, 0.0)];
        assert!(BSpline::new(0, &[0.0, 0.0, 1.0, 1.0], &points, &[]).is_none());
        assert!(BSpline::new(2, &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0], &points, &[]).is_none());
        assert!(BSpline::new(1, &[0.0, 0.0, 1.0], &points, &[]).is_none());
        assert!(BSpline::new(1, &[0.0, 0.0, 1.0, 1.0], &points, &[1.0, 0.0]).is_none());
        assert!(BSpline::new(1, &[1.0, 1.0, 1.0, 1.0], &points, &[]).is_none());
        assert!(BSpline::new(1, &[0.0, 0.0, 1.0, 1.0], &points, &[]).is_some());
    }
}
