// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tests of the refinement of a pass on closed-form surfaces. The ports
//! of upstream's `finishSurfaceCliffs.test.ts`, which tests it through
//! whole toolpaths, are with the Parallel strategy's tests.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use super::*;
use dc_geometry::assert_approx_eq;

const CELL: f64 = 0.4;

/// The pass through the points of `plan`, each put on `surface`,
/// refined.
fn refined(plan: &[Point], surface: impl Fn(Point) -> Option<f64>) -> Vec<Point3> {
    let points: Vec<Point3> = plan
        .iter()
        .map(|p| Point3::new(p.x, p.y, surface(*p).unwrap()))
        .collect();
    refine_at_cliffs(&points, &mut |p| Ok(surface(p)), CELL).unwrap()
}

/// How far under `surface` the polyline `points` runs anywhere, tested
/// every `step_mm` along it.
fn deepest_under(points: &[Point3], surface: impl Fn(Point) -> Option<f64>, step_mm: f64) -> f64 {
    let mut deepest = 0.0_f64;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let steps = ((b.x - a.x).hypot(b.y - a.y) / step_mm).ceil().max(1.0);
        let mut k = 0.0;
        while k <= steps {
            let t = k / steps;
            k += 1.0;
            let at = Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
            if let Some(z_mm) = surface(at) {
                deepest = deepest.max(z_mm - (a.z + (b.z - a.z) * t));
            }
        }
    }
    deepest
}

fn ends(length_mm: f64) -> [Point; 2] {
    [Point::new(0.0, 0.0), Point::new(length_mm, 0.0)]
}

/// Over a flat or along a slope every height read lies on the straight
/// move between the two points given: the pass is the same line, with
/// no point off it, which the caller's merging then makes one move.
#[test]
fn a_move_on_the_surface_stays_on_its_line() {
    let flat = refined(&ends(10.0), |_| Some(5.0));
    assert!(flat.iter().all(|p| (p.z - 5.0).abs() < 1e-12), "{flat:?}");
    let ramp = refined(&[Point::new(0.0, 0.0), Point::new(10.0, 5.0)], |p| {
        Some(p.x / 2.0)
    });
    assert!(ramp.len() > 2);
    for p in &ramp {
        assert_approx_eq!(p.z, p.x / 2.0, 1e-12);
        assert_approx_eq!(p.y, p.x / 2.0, 1e-12);
    }
    // One point, and none, come back as they are.
    let one = [Point3::new(1.0, 2.0, 3.0)];
    assert_eq!(
        refine_at_cliffs(&one, &mut |_| Ok(Some(9.0)), CELL).unwrap(),
        one.to_vec()
    );
    assert!(
        refine_at_cliffs(&[], &mut |_| Ok(Some(9.0)), CELL)
            .unwrap()
            .is_empty()
    );
}

/// Upstream's case (issue #938): two points that straddle a step. The
/// straight move between them would cut the step's corner off; the
/// refined pass goes along the low side, straight up before the step,
/// and along the high side, so it is nowhere under the surface, and it
/// is up no farther than a sixteenth of a cell before the step. Going
/// down it stays up until it is past.
#[test]
fn a_step_between_two_points_is_squared() {
    let step = |p: Point| Some(if p.x < 3.3 { 3.0 } else { 8.0 });
    let up = refined(&ends(6.0), step);
    assert_eq!(up.first(), Some(&Point3::new(0.0, 0.0, 3.0)));
    assert_eq!(up.last(), Some(&Point3::new(6.0, 0.0, 8.0)));
    assert!(deepest_under(&up, step, 0.0005) <= 1e-9, "{up:?}");
    let rise = up
        .windows(2)
        .find(|w| w[1].z - w[0].z > 4.0)
        .unwrap_or_else(|| panic!("no rise in {up:?}"));
    assert_approx_eq!(rise[0].x, rise[1].x, 1e-12);
    assert!(
        rise[0].x <= 3.3 && rise[0].x >= 3.3 - CELL / 16.0 - 1e-9,
        "{rise:?}"
    );
    let back = [Point::new(6.0, 0.0), Point::new(0.0, 0.0)];
    let down = refined(&back, step);
    assert!(deepest_under(&down, step, 0.0005) <= 1e-9, "{down:?}");
    let fall = down
        .windows(2)
        .find(|w| w[0].z - w[1].z > 4.0)
        .unwrap_or_else(|| panic!("no fall in {down:?}"));
    assert_approx_eq!(fall[0].x, fall[1].x, 1e-12);
    assert!(fall[0].x <= 3.3 && fall[0].x >= 3.3 - CELL / 16.0 - 1e-9);
}

/// Changed from upstream, which looks only at a move whose ends differ
/// in height: a ridge between two level points is followed too. A V's
/// tip over a ridge: the height falls 1 in 1 either side of X = 2.03,
/// from a top half a cell wide, as a grid's cell would hold it.
#[test]
fn a_ridge_between_two_level_points_is_followed() {
    let ridge = |p: Point| Some(5.0 + (1.0 - ((p.x - 2.03).abs() - CELL / 16.0).max(0.0)).max(0.0));
    let over = refined(&ends(4.0), ridge);
    assert!(over.iter().any(|p| (p.z - 6.0).abs() < 1e-9), "{over:?}");
    let deepest = deepest_under(&over, ridge, 0.0005);
    assert!(deepest <= 2.0 * LEVEL_MM, "{deepest}");
}

/// A round ridge, as a ball leaves over an edge: the points added are
/// on it, and the moves between them run under it by no more than the
/// little a move a quarter of a cell long can.
#[test]
fn a_round_ridge_is_followed_to_the_tolerance() {
    let round = |p: Point| Some(5.0 + (9.0 - (p.x - 3.0).powi(2)).max(0.0).sqrt());
    let over = refined(&ends(6.0), round);
    // On it, or over it where its foot, which is upright, was squared.
    for p in &over {
        assert!(p.z >= round(p.xy()).unwrap() - 1e-9, "{p:?}");
    }
    assert!(over.iter().any(|p| (p.z - 8.0).abs() < 0.01), "{over:?}");
    let deepest = deepest_under(&over, round, 0.0005);
    assert!(deepest <= 2.0 * LEVEL_MM, "{deepest}");
}

/// Every point given is kept in its place, and every point added is on
/// the surface or above it.
#[test]
fn the_points_given_are_kept() {
    let bumps = |p: Point| Some(2.0 + (p.x * 3.0).sin() + (p.y * 5.0).cos());
    let plan = [
        Point::new(0.0, 0.0),
        Point::new(3.0, 1.0),
        Point::new(7.0, 1.5),
    ];
    let out = refined(&plan, bumps);
    let mut given = plan.iter();
    let mut next = given.next();
    for p in &out {
        if next.is_some_and(|g| g.distance_to(p.xy()) < 1e-12) {
            next = given.next();
        }
        assert!(p.z >= bumps(p.xy()).unwrap() - 1e-9, "{p:?}");
    }
    assert!(next.is_none(), "a point given was dropped: {out:?}");
    assert!(deepest_under(&out, bumps, 0.0005) <= 0.01);
}

/// The caller's budget stops the work: its error comes back.
#[test]
fn a_failing_height_stops_the_refinement() {
    let pass = [Point3::new(0.0, 0.0, 0.0), Point3::new(10.0, 0.0, 0.0)];
    let mut asked = 0;
    let refused = refine_at_cliffs(
        &pass,
        &mut |_| {
            asked += 1;
            if asked > 3 {
                Err(CamError::internal("spent"))
            } else {
                Ok(Some(0.0))
            }
        },
        CELL,
    );
    assert!(matches!(refused, Err(CamError::Internal { .. })));
}
