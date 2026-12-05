// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The biarc fitter against the curves it follows, measured densely and
//! independently of its own sampling (after the maintainer's request of
//! 2026-12-01: an imported oval is arcs, as a drawn one is).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use super::*;
use crate::polyline::Polyline;

const TOL: f64 = 0.01;

/// How far `p` is from the curve `at` over `0..=1`: the nearest of 4,000
/// samples, then a golden-section search beside it, to well under a
/// nanometre for these smooth curves.
fn gap(at: &dyn Fn(f64) -> Point, p: Point) -> f64 {
    let steps = 4000;
    let (mut best_t, mut best) = (0.0, f64::INFINITY);
    for k in 0..=steps {
        let t = f64::from(k) / f64::from(steps);
        let d = at(t).distance_to(p);
        if d < best {
            (best_t, best) = (t, d);
        }
    }
    let (mut lo, mut hi) = (
        (best_t - 1.0 / f64::from(steps)).max(0.0),
        (best_t + 1.0 / f64::from(steps)).min(1.0),
    );
    let ratio = (5f64.sqrt() - 1.0) / 2.0;
    for _ in 0..80 {
        let a = hi - ratio * (hi - lo);
        let b = lo + ratio * (hi - lo);
        if at(a).distance_to(p) < at(b).distance_to(p) {
            hi = b;
        } else {
            lo = a;
        }
    }
    best.min(at(f64::midpoint(lo, hi)).distance_to(p))
}

/// The open polyline the fitter's `vertices` and `end` make.
fn polyline(vertices: &[Vertex], end: Point) -> Polyline {
    let mut all = vertices.to_vec();
    all.push(Vertex::line(end.x, end.y));
    Polyline::new(all, false)
}

/// Every arc is within `tolerance` of the curve all along it (64 points
/// an arc), and the curve within it of the arcs (2,000 points).
fn assert_within(at: &dyn Fn(f64) -> Point, fitted: &Polyline, tolerance: f64, case: &str) {
    for (i, segment) in fitted.segments().enumerate() {
        let length = segment.length_mm();
        for k in 0..=64 {
            let (p, _) = segment.point_at(length * f64::from(k) / 64.0).unwrap();
            let off = gap(at, p);
            assert!(
                off <= tolerance,
                "{case}: piece {i} strays {off} mm at {k}/64"
            );
        }
    }
    let segments: Vec<Segment> = fitted.segments().collect();
    for k in 0..=2000 {
        let p = at(f64::from(k) / 2000.0);
        let off = segments
            .iter()
            .map(|s| distance_to_segment(*s, p))
            .fold(f64::INFINITY, f64::min);
        assert!(
            off <= tolerance,
            "{case}: the curve is {off} mm off at {k}/2000"
        );
    }
}

/// The turn at each vertex between two pieces, radians: 0 where they
/// meet tangent.
fn turns(fitted: &Polyline) -> Vec<(Point, f64)> {
    let segments: Vec<Segment> = fitted.segments().collect();
    segments
        .windows(2)
        .map(|pair| {
            let (_, arriving) = pair[0].point_at(pair[0].length_mm()).unwrap();
            let (_, leaving) = pair[1].point_at(0.0).unwrap();
            (
                pair[1].start,
                arriving.cross(leaving).atan2(arriving.dot(leaving)),
            )
        })
        .collect()
}

fn cubic_at(p0: Point, c1: Point, c2: Point, p3: Point) -> impl Fn(f64) -> Point {
    move |t| Cubic { p0, c1, c2, p3 }.point(t)
}

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// Cubics of every kind a drawing hands over, each fitted within the
/// tolerance both ways, measured densely and apart from the fitter's own
/// sampling, with far fewer pieces than flattening makes.
#[test]
fn cubics_are_arcs_within_tolerance() {
    let cases = [
        (
            "gentle",
            [pt(0.0, 0.0), pt(20.0, 30.0), pt(60.0, 30.0), pt(80.0, 0.0)],
        ),
        (
            "tight",
            [pt(0.0, 0.0), pt(40.0, 40.0), pt(-20.0, 40.0), pt(10.0, 0.0)],
        ),
        // `flatten`'s shrunk property case (#225).
        (
            "shrunk",
            [
                pt(-86.789_338_779_879_57, -5.461_446_589_400_106),
                pt(91.760_128_305_684_76, -32.071_008_963_757_265),
                pt(-42.504_781_479_741_624, -16.363_669_339_829_194),
                pt(0.0, 60.115_254_630_605_09),
            ],
        ),
        (
            "retracted handle",
            [pt(0.0, 0.0), pt(0.0, 0.0), pt(30.0, 20.0), pt(50.0, 0.0)],
        ),
        (
            "small",
            [pt(0.0, 0.0), pt(0.2, 0.3), pt(0.6, 0.3), pt(0.8, 0.0)],
        ),
    ];
    for (case, [p0, c1, c2, p3]) in cases {
        let vertices = cubic_arcs(p0, c1, c2, p3, TOL, usize::MAX).unwrap();
        let fitted = polyline(&vertices, p3);
        assert_within(&cubic_at(p0, c1, c2, p3), &fitted, TOL, case);
        assert!(vertices.len() < 60, "{case}: {} pieces", vertices.len());
        for (at, turn) in turns(&fitted) {
            assert!(
                turn.abs() < 1e-6,
                "{case}: a corner of {turn} rad at {at:?}"
            );
        }
    }
}

/// An S-bend is split where it changes the way it turns: arcs turning
/// one way up to the inflection, then the other way, tangent there, with
/// a vertex on it.
#[test]
fn an_s_bend_stays_an_s_bend() {
    let (p0, c1, c2, p3) = (pt(0.0, 0.0), pt(30.0, 40.0), pt(50.0, -40.0), pt(80.0, 0.0));
    let vertices = cubic_arcs(p0, c1, c2, p3, TOL, usize::MAX).unwrap();
    let fitted = polyline(&vertices, p3);
    assert_within(&cubic_at(p0, c1, c2, p3), &fitted, TOL, "S");
    let inflection =
        kurbo::CubicBez::new((0.0, 0.0), (30.0, 40.0), (50.0, -40.0), (80.0, 0.0)).inflections()[0];
    let at = Cubic { p0, c1, c2, p3 }.point(inflection);
    let split = vertices
        .iter()
        .position(|v| v.point().distance_to(at) < 1e-9)
        .expect("a vertex at the inflection");
    assert!(
        vertices[..split].iter().all(|v| v.bulge < 0.0),
        "right first"
    );
    assert!(vertices[split..].iter().all(|v| v.bulge > 0.0), "then left");
    for (at, turn) in turns(&fitted) {
        assert!(turn.abs() < 1e-6, "a corner of {turn} rad at {at:?}");
    }
}

/// A cusp, where the curve stops and turns back, is a real corner and
/// stays one, a vertex on it; the curve on either side is smooth.
#[test]
fn a_cusp_stays_a_corner() {
    // B'(½) = 0: the cusp is at (5, 7.5).
    let (p0, c1, c2, p3) = (pt(0.0, 0.0), pt(10.0, 10.0), pt(0.0, 10.0), pt(10.0, 0.0));
    let vertices = cubic_arcs(p0, c1, c2, p3, TOL, usize::MAX).unwrap();
    let fitted = polyline(&vertices, p3);
    assert_within(&cubic_at(p0, c1, c2, p3), &fitted, TOL, "cusp");
    let cusp = pt(5.0, 7.5);
    for (at, turn) in turns(&fitted) {
        if at.distance_to(cusp) < 1e-9 {
            assert!(turn.abs() > 1.0, "the cusp turns {turn} rad");
        } else {
            assert!(turn.abs() < 1e-6, "a corner of {turn} rad at {at:?}");
        }
    }
    assert!(vertices.iter().any(|v| v.point().distance_to(cusp) < 1e-9));
}

/// A straight Bézier, its handles on the chord however spaced, is one
/// line.
#[test]
fn a_straight_cubic_is_a_line() {
    for (c1, c2) in [(pt(3.0, 0.0), pt(7.0, 0.0)), (pt(1.0, 0.0), pt(2.0, 0.0))] {
        let vertices = cubic_arcs(pt(0.0, 0.0), c1, c2, pt(10.0, 0.0), TOL, usize::MAX).unwrap();
        assert_eq!(vertices.len(), 1, "{vertices:?}");
        assert_eq!(vertices[0].bulge.to_bits(), 0.0f64.to_bits());
        assert_eq!(vertices[0].point(), pt(0.0, 0.0));
    }
}

/// A drawing program's quarter circle (handles 0.5523 of the radius),
/// which is not the exact arc SVG recognition knows, is a few arcs of
/// nearly its radius.
#[test]
fn a_quarter_circle_cubic_is_a_few_arcs() {
    let k = 0.5523 * 10.0;
    let (p0, c1, c2, p3) = (pt(10.0, 0.0), pt(10.0, k), pt(k, 10.0), pt(0.0, 10.0));
    let vertices = cubic_arcs(p0, c1, c2, p3, TOL, usize::MAX).unwrap();
    let fitted = polyline(&vertices, p3);
    assert_within(&cubic_at(p0, c1, c2, p3), &fitted, TOL, "quarter");
    assert!(vertices.len() <= 2, "{} pieces", vertices.len());
    for arc in fitted.segments().filter_map(|s| s.arc()) {
        assert!((arc.radius_mm - 10.0).abs() < 0.05, "{}", arc.radius_mm);
        assert!(arc.sweep_rad > 0.0);
    }
}

/// The same curve fits to the same bits.
#[test]
fn fitting_is_deterministic() {
    let fit = || {
        cubic_arcs(
            pt(0.0, 0.0),
            pt(30.0, 40.0),
            pt(50.0, -40.0),
            pt(80.0, 0.0),
            TOL,
            usize::MAX,
        )
        .unwrap()
    };
    let bits = |v: &[Vertex]| -> Vec<[u64; 3]> {
        v.iter()
            .map(|v| [v.x.to_bits(), v.y.to_bits(), v.bulge.to_bits()])
            .collect()
    };
    assert_eq!(bits(&fit()), bits(&fit()));
}

/// An ellipse turned and sheared (an affine image, its semi-diameters
/// conjugate, not its axes) is arcs within the tolerance meeting tangent
/// all the way round, back where it started; a quarter of it the same.
#[test]
fn an_elliptic_arc_is_arcs_within_tolerance() {
    let (centre, u, v) = (pt(50.0, 40.0), Vec2::new(20.0, 5.0), Vec2::new(-4.0, 9.0));
    let at = |t: f64| {
        let (sin, cos) = (std::f64::consts::TAU * t).sin_cos();
        centre + u * cos + v * sin
    };
    let vertices =
        elliptic_arcs(centre, u, v, 0.0, std::f64::consts::TAU, TOL, usize::MAX).unwrap();
    let start = at(0.0);
    let fitted = Polyline::new(vertices.clone(), true);
    assert_within(&at, &fitted, TOL, "ellipse");
    assert!(vertices.len() < 50, "{} arcs", vertices.len());
    assert!(fitted.segments().all(|s| s.arc().is_some()));
    assert!(vertices[0].point().distance_to(start) < 1e-12);
    let mut closed = turns(&polyline(&vertices, start));
    // The joint back at the start.
    let segments: Vec<Segment> = fitted.segments().collect();
    let (_, arriving) = segments
        .last()
        .unwrap()
        .point_at(segments.last().unwrap().length_mm())
        .unwrap();
    let (_, leaving) = segments[0].point_at(0.0).unwrap();
    closed.push((start, arriving.cross(leaving).atan2(arriving.dot(leaving))));
    for (at, turn) in closed {
        assert!(turn.abs() < 1e-6, "a corner of {turn} rad at {at:?}");
    }
    // A quarter turn backwards from 1 rad.
    let back = |t: f64| {
        let (sin, cos) = (1.0 - std::f64::consts::FRAC_PI_2 * t).sin_cos();
        centre + u * cos + v * sin
    };
    let vertices = elliptic_arcs(
        centre,
        u,
        v,
        1.0,
        -std::f64::consts::FRAC_PI_2,
        TOL,
        usize::MAX,
    )
    .unwrap();
    assert!(vertices[0].point().distance_to(back(0.0)) < 1e-12);
    assert_within(&back, &polyline(&vertices, back(1.0)), TOL, "backwards");
}

/// The fit stops at its limit; a flat ellipse has none to fit.
#[test]
fn a_fit_past_its_limit_or_of_no_size_is_none() {
    let tau = std::f64::consts::TAU;
    let (u, v) = (Vec2::new(20.0, 0.0), Vec2::new(0.0, 10.0));
    assert!(elliptic_arcs(pt(0.0, 0.0), u, v, 0.0, tau, 0.001, 4).is_none());
    assert!(elliptic_arcs(pt(0.0, 0.0), u, u, 0.0, tau, 0.01, usize::MAX).is_none());
    assert!(
        cubic_arcs(
            pt(0.0, 0.0),
            pt(30.0, 40.0),
            pt(50.0, -40.0),
            pt(80.0, 0.0),
            0.001,
            2
        )
        .is_none()
    );
}
