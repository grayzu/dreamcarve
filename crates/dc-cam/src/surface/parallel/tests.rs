// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurface.test.ts (the parallel cases)
//   src/engine/toolpaths/finishSurfaceCliffs.test.ts (the parallel cases)
//   src/engine/toolpaths/finishSurfaceDepthClamp.test.ts

//! Tests of Surface Finish's Parallel strategy
//! (`docs/specs/phase-7/design.md`, "Test plan → Parallel (slice 11)").
//! Each test that is a port names the upstream test it is of; the rest
//! are DreamCarve's own, on the emitted moves (S23 to S26).
//!
//! Re-derived for Y-up: the angle is counter-clockwise from +X, the
//! passes start at the lowest Y, and Conventional and Climb are derived
//! in their own test from the spindle's turn. Every other assertion is
//! on heights and distances, which do not change sign. The shapes are
//! `dc_geometry::mesh::shapes`' exact ones and boxes, not upstream's
//! fixtures.
//!
//! Upstream cases not ported, and why:
//! - `testFinishSurfaceAvoidsSurroundingAddFeature`,
//!   `testFinishSurfaceRespectsSplitPocketDepths` and
//!   `testFinishSurfaceExcludesAddOwnedPocketFromZRange`: DreamCarve has
//!   no add and subtract features, and one floor an operation. What they
//!   are for is held by `the_cutters_body_stays_out_of_a_kept_shape`
//!   and `the_floor_breaks_a_pass`.
//! - `testParallelFinishHonorsOrderedRegionMaskModes` and
//!   `testParallelFinishExcludeOnlyKeepsOuterCoverage`: DreamCarve's
//!   boundary is shapes to cut within and shapes to keep out of, with no
//!   order among them and no keep-out without a shape to cut within.
//! - "the axial stock a parallel finish leaves survives unit
//!   conversion": upstream's project units; DreamCarve's are millimetres
//!   throughout.
//! - The waterline and constant scallop cases of the three files:
//!   slices 16 and 17.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "small counts of samples, made from bounded sizes"
)]

use super::*;
use crate::error::{FeedField, SurfaceCutterProblem, SurfaceTargetProblem};
use crate::surface::tests::{
    Stood, bare_project, finish_of, mesh_model, place, rect, stood, wedge, wedge_at_20_30,
};
use crate::test_support::assert_safe;
use crate::warning::WarningCode;
use dc_geometry::mesh::shapes;
use dc_geometry::{Polyline, Transform, TriMesh, assert_approx_eq};
use dc_project::Depth;
use dc_project::test_support::{
    gray16_png_base64, heightmap_model, sample_pocket, sample_project, sample_tab, tool_6_35_upcut,
};
use dc_project::{
    Boundary, Cleanup, InstanceId, Operation, OperationId, PocketOp, ProfileOp, Side, ToolId,
};

/// The same finish with a slope range set (phase 7, slice 15).
mod slope;

/// The 6.35 mm end mill's radius, and the 3.175 mm ball nose's.
const FLAT: f64 = 3.175;
const BALL: f64 = 1.5875;

/// How far along a move the cutter is put down to be measured, mm, and
/// how far its rim is pulled in before it is: the tolerance of the
/// domain's booleans and of the merging of points, each 0.001 mm.
pub(in crate::surface) const SWEEP_STEP_MM: f64 = 0.2;
pub(in crate::surface) const RIM_SLACK_MM: f64 = 0.002;

/// What S24 allows a cutter in the model, mm.
const S24_MM: f64 = 0.01;

// ── Fixtures ────────────────────────────────────────────────────────

/// A Surface Finish of instance `target` with `tool`, around the model,
/// its passes `step_over_fraction` of the tool apart.
fn finish(target: &str, tool: &str, step_over_fraction: f64) -> SurfaceFinishOp {
    SurfaceFinishOp {
        step_over_fraction: Some(step_over_fraction),
        ..finish_of(&[target], tool)
    }
}

/// The toolpath of `op`, held to [`assert_safe`], with its warnings.
fn cut(project: &Project, op: &SurfaceFinishOp) -> (Toolpath, Vec<Warning>) {
    let (toolpath, warnings) = generate(project, op).unwrap_or_else(|e| panic!("{e}"));
    assert_safe(&toolpath, project, &Operation::SurfaceFinish(op.clone()));
    (toolpath, warnings)
}

/// Every cutting move of `toolpath` as (from, to, feed).
pub(in crate::surface) fn cuts(toolpath: &Toolpath) -> Vec<(Point3, Point3, f64)> {
    toolpath
        .moves
        .windows(2)
        .filter(|w| w[1].is_cut())
        .map(|w| (w[0].to, w[1].to, w[1].feed_mm_min.unwrap()))
        .collect()
}

/// The cutting moves of `toolpath` that run along a pass at `angle_deg`:
/// those that move in plan and stay at one `v`. Each as (from, to, `v`).
fn along(toolpath: &Toolpath, angle_deg: f64) -> Vec<(Point3, Point3, f64)> {
    let frame = Frame::of(angle_deg);
    cuts(toolpath)
        .into_iter()
        .filter_map(|(a, b, _)| {
            let ((ua, va), (ub, vb)) = (frame.uv(a.xy()), frame.uv(b.xy()));
            ((va - vb).abs() < 1e-7 && (ua - ub).abs() > 1e-9).then_some((a, b, va))
        })
        .collect()
}

/// The `v` of each pass of `toolpath`, in the order they are cut.
fn pass_vs(toolpath: &Toolpath, angle_deg: f64) -> Vec<f64> {
    let mut vs: Vec<f64> = Vec::new();
    for (_, _, v) in along(toolpath, angle_deg) {
        if vs.last().is_none_or(|last| (last - v).abs() > 1e-6) {
            vs.push(v);
        }
    }
    vs
}

/// How many times `toolpath` comes down from safe Z: its plunges.
pub(in crate::surface) fn plunges(toolpath: &Toolpath, safe_z_mm: f64) -> usize {
    toolpath
        .moves
        .windows(2)
        .filter(|w| w[0].is_rapid() && w[0].to.z >= safe_z_mm - 1e-9 && w[1].is_cut())
        .count()
}

/// A box as model `id`, instance `instance`, from (`x`, `y`) `w` by `h`
/// in plan, from `bottom` to `top`.
#[allow(clippy::too_many_arguments, reason = "a box is its six numbers")]
pub(in crate::surface) fn add_box(
    project: &mut Project,
    id: &str,
    instance: &str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    (bottom, top): (f64, f64),
) {
    let mesh = shapes::block(Point3::new(0.0, 0.0, 0.0), Point3::new(w, h, top - bottom));
    project.models.push(mesh_model(id, &mesh));
    place(
        project,
        instance,
        Some(id),
        vec![rect(w, h)],
        Transform::translate(x, y),
        Some((bottom, top)),
    );
}

/// Adds a plain rectangle `instance` from (`x`, `y`), `w` by `h`.
pub(in crate::surface) fn add_rect(
    project: &mut Project,
    instance: &str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) {
    place(
        project,
        instance,
        None,
        vec![rect(w, h)],
        Transform::translate(x, y),
        None,
    );
}

pub(in crate::surface) fn inside(within: &[&str], keep_out: &[&str]) -> Boundary {
    let ids = |names: &[&str]| names.iter().map(|n| InstanceId::new(*n)).collect();
    Boundary::Shapes {
        within: ids(within),
        keep_out: ids(keep_out),
    }
}

/// A Pocket `id` of `targets`, `depth_mm` deep.
pub(in crate::surface) fn pocket(id: &str, targets: &[&str], depth_mm: f64) -> Operation {
    Operation::Pocket(PocketOp {
        id: OperationId::new(id),
        targets: targets.iter().map(|t| InstanceId::new(*t)).collect(),
        depth: Some(Depth::Mm(depth_mm)),
        ..sample_pocket()
    })
}

/// An enabled Profile outside `targets` with the 6.35 mm end mill.
pub(in crate::surface) fn profile_outside(targets: &[&str]) -> Operation {
    let Some(Operation::Profile(sample)) = sample_project().operations.into_iter().next() else {
        panic!("the sample project starts with a Profile");
    };
    Operation::Profile(ProfileOp {
        targets: targets.iter().map(|t| InstanceId::new(*t)).collect(),
        side: Side::Outside,
        tabs: None,
        ..sample
    })
}

/// A 30 × 20 mm box 10 mm high as instance `b` at (20, 30) on a
/// 100 × 80 × 20 mm stock, from 5 to 15 mm, and a rectangle `top` over
/// the middle of its top, from (24, 33) to (46, 47).
fn flat_top() -> Project {
    let mut project = bare_project(100.0, 80.0, 20.0);
    add_box(&mut project, "m1", "b", 20.0, 30.0, 30.0, 20.0, (5.0, 15.0));
    add_rect(&mut project, "top", 24.0, 33.0, 22.0, 14.0);
    project
}

// ── The cutter against a shape ──────────────────────────────────────

/// The cutter's underside as points to measure at: (dx, dy, height
/// above the tip), on 12 rings of 24 from the axis to the rim, the rim
/// pulled in by [`RIM_SLACK_MM`].
pub(in crate::surface) fn probes(tip: &Tip) -> Vec<(f64, f64, f64)> {
    let reach_mm = tip.radius_mm() - RIM_SLACK_MM;
    let mut out = vec![(0.0, 0.0, 0.0)];
    for ring in 1..=12 {
        let d_mm = reach_mm * f64::from(ring) / 12.0;
        let under_mm = tip.height_mm(d_mm).unwrap();
        for spoke in 0..24 {
            let a = f64::from(spoke) * std::f64::consts::TAU / 24.0;
            out.push((d_mm * a.cos(), d_mm * a.sin(), under_mm));
        }
    }
    out
}

/// Where the cutter is put down along `toolpath`'s cutting moves, links
/// that stay down and plunges among them: both ends of each and every
/// [`SWEEP_STEP_MM`] in plan between.
pub(in crate::surface) fn positions(toolpath: &Toolpath) -> Vec<Point3> {
    let mut out = Vec::new();
    for (a, b, _) in cuts(toolpath) {
        let steps = (a.xy().distance_to(b.xy()) / SWEEP_STEP_MM).ceil().max(1.0) as u32;
        for k in 0..=steps {
            let t = f64::from(k) / f64::from(steps);
            out.push(Point3::new(
                a.x + (b.x - a.x) * t,
                a.y + (b.y - a.y) * t,
                a.z + (b.z - a.z) * t,
            ));
        }
    }
    out
}

/// What the cutter was found to do along a toolpath.
#[derive(Debug, Clone, Copy)]
pub(in crate::surface) struct Swept {
    /// The most any point of the cutter is under the ground, mm, and
    /// where its tip was: 0 when none is.
    pub deepest_mm: f64,
    pub at: Point3,
    /// The nearest the cutter comes to the ground anywhere, mm: below 0
    /// when it is under it.
    pub nearest_mm: f64,
}

/// S24 on `toolpath`: `tip`, with its true shape, put down at every one
/// of [`positions`], against `ground_mm`, what must not be cut, at every
/// one of [`probes`].
pub(in crate::surface) fn swept(
    toolpath: &Toolpath,
    tip: &Tip,
    ground_mm: &dyn Fn(Point) -> f64,
) -> Swept {
    let probes = probes(tip);
    let mut found = Swept {
        deepest_mm: 0.0,
        at: Point3::default(),
        nearest_mm: f64::INFINITY,
    };
    for at in positions(toolpath) {
        let mut clear_mm = f64::INFINITY;
        for &(dx, dy, under_mm) in &probes {
            let above_mm = at.z + under_mm - ground_mm(Point::new(at.x + dx, at.y + dy));
            clear_mm = clear_mm.min(above_mm);
        }
        found.nearest_mm = found.nearest_mm.min(clear_mm);
        if -clear_mm > found.deepest_mm {
            found.deepest_mm = -clear_mm;
            found.at = at;
        }
    }
    found
}

/// The three shapes of acceptance 178, each standing at (50, 40) from
/// 5 mm up on a 100 × 80 × 24 mm stock: a dome of radius 12, a cone of
/// radius 12 and height 10, and the 30 × 20 × 10 wedge.
pub(in crate::surface) fn three_shapes() -> Vec<Stood> {
    let at = Point::new(50.0, 40.0);
    vec![
        stood(shapes::hemisphere(12.0, 24, 8), at, 5.0, 24.0),
        stood(shapes::cone(12.0, 10.0, 24), at, 5.0, 24.0),
        stood(wedge(), Point::new(35.0, 30.0), 5.0, 24.0),
    ]
}

/// The four cutters of `bare_project` and the stepover each is tested
/// at.
pub(in crate::surface) const FOUR_TOOLS: [(&str, &str, f64); 4] = [
    ("flat", "t1", 0.4),
    ("ball", "t2", 0.5),
    ("v", "t3", 0.4),
    ("tapered", "t4", 0.25),
];

/// How near the true cutter is to a shape at one place, and how.
#[derive(Debug, Clone, Copy, Default)]
pub(in crate::surface) struct Ride {
    /// The least height of the cutter's underside above the ground
    /// straight below it, mm: how far the cutter could still come down.
    pub up_mm: f64,
    /// The least distance from the ground to the cutter, mm, in space:
    /// what is left on the surface, measured along its normal.
    pub normal_mm: f64,
    /// How steeply the ground climbs where the cutter is nearest it
    /// straight down, mm a mm.
    pub slope: f64,
}

/// The distance from a point `d_mm` from a cutter's axis and `up_mm`
/// above its tip, outside the cutter, to the cutter: to its underside
/// taken as 256 chords, which are in the cutter, and to its side above
/// them. Never less than the true distance.
pub(in crate::surface) fn distance_to_cutter_mm(
    profile: &[(f64, f64)],
    d_mm: f64,
    up_mm: f64,
) -> f64 {
    let mut nearest = f64::INFINITY;
    for w in profile.windows(2) {
        let ((r0, h0), (r1, h1)) = (w[0], w[1]);
        let (er, eh) = (r1 - r0, h1 - h0);
        let length_sq = er * er + eh * eh;
        let t = if length_sq > 0.0 {
            (((d_mm - r0) * er + (up_mm - h0) * eh) / length_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        nearest = nearest.min((d_mm - r0 - er * t).hypot(up_mm - h0 - eh * t));
    }
    if let Some(&(radius_mm, rim_mm)) = profile.last() {
        nearest = nearest.min((d_mm - radius_mm).hypot((rim_mm - up_mm).max(0.0)));
    }
    nearest
}

/// The lowest `value` is found to be near `start`: the best of a 5 × 5
/// square of points round the best so far, six times, each a third the
/// size of the one before, from 0.45 mm across. What it gives is a value
/// at a real point, so it is never under the least there is.
pub(in crate::surface) fn least_near(start: Point, value: &dyn Fn(Point) -> f64) -> (Point, f64) {
    let mut best = (start, value(start));
    let mut step_mm = 0.225;
    for _ in 0..6 {
        let centre = best.0;
        for a in -2..=2 {
            for b in -2..=2 {
                let q = Point::new(
                    centre.x + f64::from(a) * step_mm,
                    centre.y + f64::from(b) * step_mm,
                );
                let v = value(q);
                if v < best.1 {
                    best = (q, v);
                }
            }
        }
        step_mm /= 3.0;
    }
    best
}

/// [`Ride`] of `tip` with its tip at `at` over `ground_mm`: the cutter's
/// true shape against the ground's closed form. Each number is the
/// least found by looking closely round the nearest of [`probes`] and
/// along the rim beside it, so it is at or above the true one: a bound
/// on it holds the true one.
pub(in crate::surface) fn ride(
    tip: &Tip,
    probes: &[(f64, f64, f64)],
    profile: &[(f64, f64)],
    at: Point3,
    ground_mm: &dyn Fn(Point) -> f64,
) -> Ride {
    let reach_mm = tip.radius_mm() - RIM_SLACK_MM;
    let axis = at.xy();
    let above = |q: Point| {
        let d_mm = q.distance_to(axis);
        if d_mm > reach_mm {
            return f64::INFINITY;
        }
        at.z + tip.height_mm(d_mm).unwrap() - ground_mm(q)
    };
    let mut starts: Vec<(f64, Point)> = probes
        .iter()
        .map(|&(dx, dy, _)| Point::new(at.x + dx, at.y + dy))
        .map(|q| (above(q), q))
        .collect();
    starts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut found = (axis, f64::INFINITY);
    for &(_, start) in starts.iter().take(3) {
        let here = least_near(start, &above);
        if here.1 < found.1 {
            found = here;
        }
    }
    // A flat's nearest point is on its rim, which a square of points
    // does not follow: the rim 15° either side of the nearest found.
    let towards = (found.0.y - at.y).atan2(found.0.x - at.x);
    for k in -30..=30 {
        let a = towards + f64::from(k).to_radians() / 2.0;
        let q = Point::new(at.x + reach_mm * a.cos(), at.y + reach_mm * a.sin());
        let v = above(q);
        if v < found.1 {
            found = (q, v);
        }
    }
    let (under, up_mm) = found;
    let apart = |q: Point| distance_to_cutter_mm(profile, q.distance_to(axis), ground_mm(q) - at.z);
    let (_, normal_mm) = least_near(under, &apart);
    let e = 0.02;
    let slope = ((ground_mm(Point::new(under.x + e, under.y))
        - ground_mm(Point::new(under.x - e, under.y)))
        / (2.0 * e))
        .hypot(
            (ground_mm(Point::new(under.x, under.y + e))
                - ground_mm(Point::new(under.x, under.y - e)))
                / (2.0 * e),
        );
    Ride {
        up_mm,
        normal_mm: normal_mm.min(up_mm),
        slope,
    }
}

/// A cutter's underside as (distance from the axis, height above the
/// tip), from the axis to the rim in 256 steps.
pub(in crate::surface) fn profile_of(tip: &Tip) -> Vec<(f64, f64)> {
    (0..=256)
        .map(|k| {
            let d_mm = tip.radius_mm() * f64::from(k) / 256.0;
            (d_mm, tip.height_mm(d_mm.min(tip.radius_mm())).unwrap())
        })
        .collect()
}

/// What the sweep allows the cutter under a shape, mm: nothing, but for
/// the rounding of the arithmetic and of a model's single precision.
pub(in crate::surface) const NEVER_UNDER_MM: f64 = 1e-6;

/// How far the cutter may stand off a shape, mm: along the surface's
/// normal anywhere, and straight up over a slope of 45° or less. A
/// third of what the phase's bench part may be out by.
pub(in crate::surface) const RIDE_MM: f64 = 0.10;

/// S24 and acceptance 178: on the dome, the cone and the wedge, with
/// each of the four cutters, at pass angles of 0°, 30° and 90°, no
/// point of the cutter's true shape is under the shape's closed form,
/// raised by the stock to leave, anywhere along any cutting move, link
/// or plunge; and wherever its axis is over the shape the cutter is
/// within 0.10 mm of touching it, measured along the surface's normal,
/// and within 0.10 mm straight up where the surface it is nearest
/// climbs at 45° or less.
///
/// The cutter is put down every 0.2 mm along every move and measured at
/// 289 points of its underside for being under the shape; how near it
/// is, at every place 0.1 mm or more from the last, by looking closely
/// round the nearest of those points ([`ride`]). The ground is the
/// shape's own closed form over the shape and the floor beside it.
///
/// Straight up over a steep face says little of what is left on it: on
/// the dome's lowest band, which climbs 10 mm a millimetre, a cutter
/// 0.05 mm off the face is 0.5 mm above the point under its edge. That
/// is why the normal is the measure, and both are printed.
#[test]
fn the_cutter_never_enters_an_exact_shape() {
    let mut failed: Vec<String> = Vec::new();
    for stood in three_shapes() {
        for (name, tool, step_over) in FOUR_TOOLS {
            let (mut worst_normal_mm, mut worst_gentle_mm, mut worst_up_mm) =
                (0.0_f64, 0.0_f64, 0.0_f64);
            for (angle_deg, leave_mm) in [(0.0, 0.0), (30.0, 0.0), (90.0, 0.0), (0.0, 0.5)] {
                // The leave is tried with the ball alone: it is one
                // number added after the drop, whatever the cutter.
                if leave_mm > 0.0 && name != "ball" {
                    continue;
                }
                let op = SurfaceFinishOp {
                    leave_mm,
                    angle_deg,
                    ..finish("s", tool, step_over)
                };
                let (toolpath, warnings) = cut(&stood.project, &op);
                assert!(warnings.is_empty(), "{warnings:?}");
                let surface = Surface::of_finish(&stood.project, &op).unwrap();
                let tip = *surface.tip();
                let floor_mm = surface.floor_z_mm();
                let ground =
                    |q: Point| stood.top_mm(q).map_or(floor_mm, |z| z.max(floor_mm)) + leave_mm;
                let found = swept(&toolpath, &tip, &ground);
                if found.deepest_mm > NEVER_UNDER_MM {
                    failed.push(format!(
                        "{} with the {name} at {angle_deg}°: {:.7} mm into the shape at {:?}",
                        stood.shape.name(),
                        found.deepest_mm,
                        found.at
                    ));
                }
                let (probes, profile) = (probes(&tip), profile_of(&tip));
                let mut last = Point::new(f64::INFINITY, f64::INFINITY);
                let (mut normal, mut up, mut up_gentle) = (Ride::default(), 0.0_f64, 0.0_f64);
                for at in positions(&toolpath) {
                    if stood.top_mm(at.xy()).is_none() || at.xy().distance_to(last) < 0.1 {
                        continue;
                    }
                    last = at.xy();
                    let here = ride(&tip, &probes, &profile, at, &ground);
                    if here.normal_mm > normal.normal_mm {
                        normal = here;
                    }
                    up = up.max(here.up_mm);
                    if here.slope <= 1.0 {
                        up_gentle = up_gentle.max(here.up_mm);
                    }
                }
                if normal.normal_mm > RIDE_MM || up_gentle > RIDE_MM {
                    failed.push(format!(
                        "{} with the {name} at {angle_deg}°: {:.4} mm off the shape along the normal, {up_gentle:.4} mm straight up over 45° or less",
                        stood.shape.name(),
                        normal.normal_mm
                    ));
                }
                eprintln!(
                    "S24 {} {name} {angle_deg}° leave {leave_mm}: deepest {:.7}; off the shape {:.4} along the normal (slope {:.2}), {:.4} straight up at 45° or less, {:.4} straight up anywhere",
                    stood.shape.name(),
                    found.deepest_mm,
                    normal.normal_mm,
                    normal.slope,
                    up_gentle,
                    up,
                );
                worst_normal_mm = worst_normal_mm.max(normal.normal_mm);
                worst_gentle_mm = worst_gentle_mm.max(up_gentle);
                worst_up_mm = worst_up_mm.max(up);
            }
            eprintln!(
                "S24 TABLE {} {name}: normal {worst_normal_mm:.3}, up at 45° or less {worst_gentle_mm:.3}, up anywhere {worst_up_mm:.3}",
                stood.shape.name(),
            );
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

// ── Layout ──────────────────────────────────────────────────────────

/// Design, "Surface Finish: Parallel": passes are lines of constant `v`
/// in the frame turned by the angle, the first half a spacing above the
/// domain's lowest `v` and each a spacing above the one before. The
/// wedge's domain round the model is its 30 × 20 outline grown by the
/// ball's radius: at 0° from Y = 30 − R to 50 + R, which 15 passes
/// 1.5875 mm apart fit in.
#[test]
fn passes_are_a_spacing_apart_at_the_angle() {
    let project = wedge_at_20_30();
    let spacing_mm = 0.5 * 3.175;
    let op = finish("w", "t2", 0.5);
    let (toolpath, _) = cut(&project, &op);
    let vs = pass_vs(&toolpath, 0.0);
    assert_eq!(vs.len(), 15, "{vs:?}");
    assert_approx_eq!(vs[0], 30.0 - BALL + spacing_mm / 2.0, 1e-6);
    for pair in vs.windows(2) {
        assert_approx_eq!(pair[1] - pair[0], spacing_mm, 1e-9);
    }

    // At 30° the lowest `v` is the outline's corner (50, 30)'s, less the
    // radius: v = −x·sin + y·cos.
    let turned = SurfaceFinishOp {
        angle_deg: 30.0,
        ..op
    };
    let (toolpath, _) = cut(&project, &turned);
    let vs = pass_vs(&toolpath, 30.0);
    let lowest = -50.0 * 0.5 + 30.0 * 30.0_f64.to_radians().cos() - BALL;
    // The domain's round corner is chords, within the 0.001 mm its
    // booleans work to.
    assert_approx_eq!(vs[0], lowest + spacing_mm / 2.0, 1e-3);
    for pair in vs.windows(2) {
        assert_approx_eq!(pair[1] - pair[0], spacing_mm, 1e-9);
    }
    // Every cutting move that is not a link runs along a pass.
    let moved_in_plan = cuts(&toolpath)
        .iter()
        .filter(|(a, b, _)| a.xy().distance_to(b.xy()) > 1e-9)
        .count();
    let links = moved_in_plan - along(&toolpath, 30.0).len();
    assert!(links < vs.len(), "{links} links for {} passes", vs.len());
}

/// The survey's M11 and M12, re-derived: the angle is counter-clockwise
/// from +X seen from above, so at +30° every pass runs up and to the
/// right, along (cos 30°, sin 30°); the passes are taken from the lowest
/// `v`, and the first is cut from its lowest `u`, toward `+u`. (In
/// PureCutCNC the same number turns the other way on the machine, and
/// the first pass is at the far edge.)
#[test]
fn plus_thirty_is_counter_clockwise_from_x() {
    let project = wedge_at_20_30();
    let op = SurfaceFinishOp {
        angle_deg: 30.0,
        direction: FinishDirection::BothWays,
        ..finish("w", "t2", 0.5)
    };
    let (toolpath, _) = cut(&project, &op);
    let moves = along(&toolpath, 30.0);
    assert!(moves.len() > 10);
    let slope = 30.0_f64.to_radians().tan();
    for (a, b, _) in &moves {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        assert!(dx.abs() > 1e-9, "a pass at 30° is not along Y: {a:?} {b:?}");
        // Up and to the right, or back along the same line.
        assert_approx_eq!(dy / dx, slope, 1e-6);
    }
    let (first_from, first_to, first_v) = moves[0];
    assert!(
        first_to.x > first_from.x && first_to.y > first_from.y,
        "the first pass is cut toward +u: {first_from:?} to {first_to:?}"
    );
    let lowest = moves.iter().map(|m| m.2).fold(f64::INFINITY, f64::min);
    assert_approx_eq!(first_v, lowest, 1e-9);
    // −30° runs down and to the right: the mirror image.
    let mirrored = SurfaceFinishOp {
        angle_deg: -30.0,
        ..op
    };
    let (toolpath, _) = cut(&project, &mirrored);
    for (a, b, _) in along(&toolpath, -30.0) {
        assert_approx_eq!((b.y - a.y) / (b.x - a.x), -slope, 1e-6);
    }
}

/// Which way each pass of `toolpath` is cut, +1 toward `+u` and −1
/// toward `−u`, pass by pass; a pass cut both ways fails.
fn senses(toolpath: &Toolpath, angle_deg: f64) -> Vec<i32> {
    let frame = Frame::of(angle_deg);
    let mut out: Vec<(f64, i32)> = Vec::new();
    for (a, b, v) in along(toolpath, angle_deg) {
        let sense = if frame.uv(b.xy()).0 > frame.uv(a.xy()).0 {
            1
        } else {
            -1
        };
        match out.last() {
            Some((last, was)) if (last - v).abs() < 1e-6 => {
                assert_eq!(*was, sense, "the pass at v = {v} is cut both ways");
            }
            _ => out.push((v, sense)),
        }
    }
    out.into_iter().map(|(_, sense)| sense).collect()
}

/// Design, "Surface Finish: Parallel": Conventional and Climb cut every
/// pass one way and link back at safe Z; Both ways alternates.
///
/// Which way is which is derived here from the spindle, not taken from
/// upstream, which ignores the direction. The spindle turns clockwise
/// seen from above (M3): its angular velocity points down, ω = (0, 0,
/// −1). The passes step toward `+v`, so the stock still to cut is on
/// the `+v` side of every pass, at `r = n·R` from the axis, `n` the
/// unit vector toward `+v`. The cutting edge there moves at `ω × r`,
/// which is along `(n.y, −n.x)`. Milling is conventional when the edge
/// meets the stock moving the way the tool travels (the stock passes
/// the tool the other way, and the chip starts thin), and climb when it
/// moves against the tool's travel. So Conventional is toward `+u` and
/// Climb toward `−u`, at any angle.
#[test]
fn conventional_cuts_every_pass_one_way() {
    let project = wedge_at_20_30();
    for angle_deg in [0.0, 30.0, 90.0, 200.0] {
        let frame = Frame::of(angle_deg);
        for (direction, conventional) in [
            (FinishDirection::Conventional, true),
            (FinishDirection::Climb, false),
        ] {
            let op = SurfaceFinishOp {
                angle_deg,
                direction,
                ..finish("w", "t2", 0.5)
            };
            let (toolpath, _) = cut(&project, &op);
            let vs = pass_vs(&toolpath, angle_deg);
            assert!(vs.len() > 5);
            // The passes step toward +v: the uncut side.
            for pair in vs.windows(2) {
                assert!(pair[1] > pair[0], "{vs:?}");
            }
            // The unit vector toward +v, in the project's frame, and
            // the edge's velocity on that side of a clockwise cutter.
            let origin = frame.xy(0.0, 0.0);
            let up = frame.xy(0.0, 1.0);
            let n = (up.x - origin.x, up.y - origin.y);
            let edge = (n.1, -n.0);
            for (a, b, _) in along(&toolpath, angle_deg) {
                let travel = (b.x - a.x, b.y - a.y);
                let with_the_tool = edge.0 * travel.0 + edge.1 * travel.1;
                assert_eq!(
                    with_the_tool > 0.0,
                    conventional,
                    "{direction:?} at {angle_deg}°: {a:?} to {b:?}"
                );
            }
            let expected = if conventional { 1 } else { -1 };
            let senses = senses(&toolpath, angle_deg);
            assert!(senses.iter().all(|s| *s == expected), "{senses:?}");
            // Every pass is entered from safe Z: the tool goes back
            // above the stock, not across the surface.
            assert!(
                plunges(&toolpath, 25.0) >= vs.len(),
                "{} plunges for {} passes",
                plunges(&toolpath, 25.0),
                vs.len()
            );
        }
    }
    // Both ways: upstream's order, each pass from the end nearer where
    // the last one stopped.
    let both = SurfaceFinishOp {
        direction: FinishDirection::BothWays,
        ..finish("w", "t2", 0.5)
    };
    let (toolpath, _) = cut(&project, &both);
    let senses = senses(&toolpath, 0.0);
    for (k, sense) in senses.iter().enumerate() {
        assert_eq!(*sense, if k % 2 == 0 { 1 } else { -1 }, "{senses:?}");
    }
}

/// The 2.5D Profile's rule and this one are one rule: a Profile climbs
/// clockwise round a part (`profile_outside_climb_is_clockwise`), which
/// puts the part on the tool's right. Going toward `+u` with the stock
/// on the left, `+v`, is then the opposite: conventional.
#[test]
fn the_sense_agrees_with_the_profiles_rule() {
    // Clockwise round a part, at its highest Y: travelling toward +X,
    // the part at −Y.
    let (travel, toward_stock) = ((1.0, 0.0), (0.0, -1.0));
    let edge = (toward_stock.1, -toward_stock.0);
    let with_the_tool: f64 = edge.0 * travel.0 + edge.1 * travel.1;
    assert!(
        with_the_tool < 0.0,
        "climb: the edge moves against the tool"
    );
}

/// Design: after the chain, points in a line are dropped, so a pass
/// over a flat is one move between two points and not one a sample.
/// Over the flat top's middle, at 15 mm, every pass is one move.
#[test]
fn a_flat_is_two_points() {
    let project = flat_top();
    let op = SurfaceFinishOp {
        boundary: inside(&["top"], &[]),
        ..finish("b", "t2", 0.5)
    };
    let (toolpath, warnings) = cut(&project, &op);
    assert!(warnings.is_empty(), "{warnings:?}");
    let passes = pass_vs(&toolpath, 0.0);
    let moves = along(&toolpath, 0.0);
    assert!(passes.len() >= 7, "{passes:?}");
    assert_eq!(moves.len(), passes.len());
    for (a, b, _) in moves {
        assert_approx_eq!(a.z, 15.0, 1e-9);
        assert_approx_eq!(b.z, 15.0, 1e-9);
        // From one side of the shape, a radius in, to the other.
        assert_approx_eq!((b.x - a.x).abs(), 22.0 - 2.0 * BALL, 1e-3);
    }
}

/// `merged` on its own: a line is its ends, a move straight up keeps
/// both its ends, and a curve keeps enough points that none dropped is
/// more than the tolerances above or below the moves that are left.
#[test]
fn points_in_a_line_are_merged_within_the_tolerance() {
    let line: Vec<Point3> = (0..=50)
        .map(|k| Point3::new(f64::from(k) * 0.3, 2.0, 4.0 + f64::from(k) * 0.1))
        .collect();
    assert_eq!(merged(&line), vec![line[0], line[50]]);
    // A step: along, straight up, along.
    let step = [
        Point3::new(0.0, 0.0, 3.0),
        Point3::new(1.0, 0.0, 3.0),
        Point3::new(2.0, 0.0, 3.0),
        Point3::new(2.0, 0.0, 8.0),
        Point3::new(3.0, 0.0, 8.0),
        Point3::new(4.0, 0.0, 8.0),
    ];
    assert_eq!(merged(&step), vec![step[0], step[2], step[3], step[5]]);
    // A riser a hair high is still a riser: its foot is not moved.
    let hair = [
        Point3::new(0.0, 0.0, 3.0),
        Point3::new(2.0, 0.0, 3.0),
        Point3::new(2.0, 0.0, 3.5),
        Point3::new(4.0, 0.0, 3.5),
    ];
    assert_eq!(merged(&hair), hair.to_vec());
    // An arc of radius 50 over its top, a point every 0.05 mm.
    let arc: Vec<Point3> = (0..=400)
        .map(|k| {
            let x = f64::from(k) * 0.05;
            Point3::new(x, 0.0, (2500.0 - (x - 10.0).powi(2)).sqrt())
        })
        .collect();
    let kept = merged(&arc);
    assert!(
        kept.len() < arc.len() / 8 && kept.len() > 4,
        "{}",
        kept.len()
    );
    assert_eq!(kept.first(), arc.first());
    assert_eq!(kept.last(), arc.last());
    for p in &arc {
        // The move over `p`, and how far it is above it.
        let over = kept
            .windows(2)
            .find(|w| w[0].x <= p.x && p.x <= w[1].x)
            .unwrap();
        let t = (p.x - over[0].x) / (over[1].x - over[0].x);
        let above_mm = over[0].z + (over[1].z - over[0].z) * t - p.z;
        assert!(
            (-MERGE_BELOW_MM - 1e-12..=MERGE_ABOVE_MM + 1e-12).contains(&above_mm),
            "{p:?}: the move is {above_mm} above it"
        );
    }
    assert_eq!(merged(&line[..1]), line[..1].to_vec());
    assert!(merged(&[]).is_empty());
}

/// Acceptance 179 (port: `scallopHeight.test.ts`, at the generator): on
/// a flat, a 6 mm ball at a 0.05 mm scallop is spaced `2·√(2·r·h −
/// h²)`, 1.0909 mm, whatever its stepover says.
#[test]
fn scallop_spacing_on_a_flat() {
    let mut project = flat_top();
    project.tools.push(Tool {
        id: ToolId::new("t6"),
        name: "6 mm ball nose".into(),
        cutter: ToolKind::BallNose,
        diameter_mm: 6.0,
        ..tool_6_35_upcut()
    });
    let op = SurfaceFinishOp {
        scallop_height_mm: Some(0.05),
        boundary: inside(&["top"], &[]),
        ..finish("b", "t6", 0.9)
    };
    let (toolpath, warnings) = cut(&project, &op);
    assert!(warnings.is_empty(), "{warnings:?}");
    let spacing_mm = 2.0 * (2.0 * 3.0 * 0.05 - 0.05_f64.powi(2)).sqrt();
    assert_approx_eq!(spacing_mm, 1.090_871, 1e-6);
    let vs = pass_vs(&toolpath, 0.0);
    assert!(vs.len() >= 7, "{vs:?}");
    for pair in vs.windows(2) {
        assert_approx_eq!(pair[1] - pair[0], spacing_mm, 1e-9);
    }
    // The ridge two such passes leave on the flat is the height asked:
    // where the two balls cross, half a spacing from each.
    let ridge_mm = 3.0 - (9.0 - spacing_mm * spacing_mm / 4.0).sqrt();
    assert_approx_eq!(ridge_mm, 0.05, 1e-12);
}

// ── Links ───────────────────────────────────────────────────────────

/// Port of `testParallelFinishLinksScanlinesOnFlatPocket`, and design,
/// "A keep-down link": over a flat every pass is joined to the next by
/// a link that stays down, so the tool comes down once; and a link
/// stays down only over surface it clears. Two boxes side by side in Y,
/// the far one 6 mm higher: the passes over each are linked, and the
/// one link that would cross the step between them, under the high
/// box's edge, is a retract instead.
#[test]
fn a_link_stays_down_only_over_cut_surface() {
    let project = flat_top();
    let op = SurfaceFinishOp {
        boundary: inside(&["top"], &[]),
        direction: FinishDirection::BothWays,
        ..finish("b", "t1", 0.4)
    };
    let (toolpath, _) = cut(&project, &op);
    assert_eq!(plunges(&toolpath, 25.0), 1);
    for (a, b, _) in cuts(&toolpath).into_iter().skip(1) {
        assert_approx_eq!(a.z, 15.0, 1e-9);
        assert_approx_eq!(b.z, 15.0, 1e-9);
    }

    // The step: a low box from Y 20 to 40 at 9 mm, a high one from 40
    // to 60 at 15 mm, cut as one surface inside a shape over both.
    let mut project = bare_project(100.0, 80.0, 20.0);
    add_box(
        &mut project,
        "m1",
        "low",
        20.0,
        20.0,
        30.0,
        20.0,
        (5.0, 9.0),
    );
    add_box(
        &mut project,
        "m2",
        "high",
        20.0,
        40.0,
        30.0,
        20.0,
        (5.0, 15.0),
    );
    add_rect(&mut project, "over", 22.0, 22.0, 26.0, 36.0);
    let op = SurfaceFinishOp {
        targets: vec![InstanceId::new("low"), InstanceId::new("high")],
        boundary: inside(&["over"], &[]),
        direction: FinishDirection::BothWays,
        ..finish("low", "t1", 0.4)
    };
    let (toolpath, _) = cut(&project, &op);
    let vs = pass_vs(&toolpath, 0.0);
    assert!(vs.len() > 8);
    // Once at the start, and once more where the surface steps up.
    assert_eq!(plunges(&toolpath, 25.0), 2, "{vs:?}");
    // No cutting move, link or pass, is under either box: the flat
    // cutter's whole underside, against the two tops.
    let ground = |q: Point| {
        let on = |y0: f64| q.x >= 20.0 && q.x <= 50.0 && q.y >= y0 && q.y <= y0 + 20.0;
        if on(40.0) {
            15.0
        } else if on(20.0) {
            9.0
        } else {
            5.0
        }
    };
    let found = swept(&toolpath, &Tip::flat(FLAT), &ground);
    assert!(found.deepest_mm <= S24_MM, "{found:?}");
    // And the links that stay down are level: over the low box at 9,
    // over the high one at 15.
    for (a, b, _) in cuts(&toolpath) {
        if (a.y - b.y).abs() > 1e-6 {
            assert_approx_eq!(a.z, b.z, 1e-9);
        }
    }
}

/// A link that stays down stays inside the domain: round a shape to
/// keep out of, the straight line between the ends of two passes would
/// cut the corner of what is kept clear, so the tool lifts. No point of
/// any cutting move is nearer the kept shape than the cutter's radius.
#[test]
fn a_link_does_not_leave_the_domain() {
    let mut project = flat_top();
    // A round shape to keep out of, in the middle of the top.
    place(
        &mut project,
        "post",
        None,
        vec![Polyline::circle(Point::new(0.0, 0.0), 3.0)],
        Transform::translate(35.0, 40.0),
        None,
    );
    let op = SurfaceFinishOp {
        boundary: inside(&["top"], &["post"]),
        direction: FinishDirection::BothWays,
        ..finish("b", "t2", 0.5)
    };
    let (toolpath, _) = cut(&project, &op);
    let centre = Point::new(35.0, 40.0);
    let mut nearest = f64::INFINITY;
    for at in positions(&toolpath) {
        nearest = nearest.min(at.xy().distance_to(centre));
    }
    // The cutter's edge touches the post's and no more: its centre is
    // 3 + R away, within the booleans' tolerance and the link's slack.
    assert!(nearest >= 3.0 + BALL - 0.01, "{nearest}");
    assert!(nearest <= 3.0 + BALL + 0.4, "{nearest}");
}

// ── The floor, the stock and tabs ───────────────────────────────────

/// Port of `finishSurfaceDepthClamp.test.ts`, "nothing is cut at a
/// pocket floor the finish has no surface to reach", and of
/// `testFinishSurfaceRespectsContainingPocketDepth`. A Pocket 12 mm
/// deep round the wedge puts the floor at 8 mm; the wedge's ramp is
/// under it for its first 9 mm. No cutting point is below the floor
/// (S23), the pass is broken where the ramp goes under it and is not
/// ridden along it, and the ramp above it is still cut.
#[test]
fn the_floor_breaks_a_pass() {
    let mut project = wedge_at_20_30();
    add_rect(&mut project, "recess", 10.0, 20.0, 55.0, 45.0);
    let op = finish("w", "t2", 0.5);
    let at_z = |toolpath: &Toolpath, z_mm: f64| -> f64 {
        cuts(toolpath)
            .iter()
            .filter(|(a, b, _)| (a.z - z_mm).abs() < 1e-6 && (b.z - z_mm).abs() < 1e-6)
            .map(|(a, b, _)| a.xy().distance_to(b.xy()))
            .sum()
    };
    // Without the Pocket the floor is the wedge's own bottom, which the
    // cutter beside the wedge stands on.
    let (open, _) = cut(&project, &op);
    let lowest = cuts(&open)
        .iter()
        .map(|c| c.1.z)
        .fold(f64::INFINITY, f64::min);
    assert_approx_eq!(lowest, 5.0, 1e-9);
    // How much of the cutting is below 7.9 mm, in plan: the part of
    // each move that is, since a ramp is one move from its foot to its
    // top.
    let below = |toolpath: &Toolpath| -> f64 {
        cuts(toolpath)
            .iter()
            .map(|(a, b, _)| {
                let (low, high) = (a.z.min(b.z), a.z.max(b.z));
                let part = if high < 7.9 {
                    1.0
                } else if low >= 7.9 {
                    0.0
                } else {
                    (7.9 - low) / (high - low)
                };
                a.xy().distance_to(b.xy()) * part
            })
            .sum()
    };
    assert!(below(&open) > 50.0, "{}", below(&open));

    project.operations.push(pocket("p1", &["recess"], 12.0));
    let surface = Surface::of_finish(&project, &op).unwrap();
    assert_approx_eq!(surface.floor_z_mm(), 8.0, 1e-12);
    let (toolpath, warnings) = cut(&project, &op);
    assert!(warnings.is_empty(), "{warnings:?}");
    for (a, b, _) in cuts(&toolpath) {
        assert!(
            a.z.min(b.z) >= 8.0 - 1e-9,
            "a cut below the floor: {a:?} {b:?}"
        );
    }
    // Nothing rides the floor: a move or two may touch it where a pass
    // ends on it.
    assert!(at_z(&toolpath, 8.0) < 1.0, "{}", at_z(&toolpath, 8.0));
    // The ramp above the floor is cut, to its top.
    let highest = cuts(&toolpath).iter().map(|c| c.1.z).fold(0.0, f64::max);
    assert!(highest > 14.5, "{highest}");
    let on_the_ramp: f64 = cuts(&toolpath)
        .iter()
        .filter(|(a, b, _)| a.z > 9.0 && b.z > 9.0 && (a.y - b.y).abs() < 1e-9)
        .map(|(a, b, _)| (b.x - a.x).abs())
        .sum();
    assert!(on_the_ramp > 150.0, "{on_the_ramp}");
    // No pass starts over the part of the ramp that is under the floor.
    let under = cuts(&toolpath)
        .iter()
        .filter(|(a, b, _)| a.x.max(b.x) < 26.0 && a.y > 32.0 && a.y < 48.0)
        .count();
    assert_eq!(under, 0);
}

/// S23, with the model inside, above and through the stock: no cutting
/// point is below the stock's bottom or the operation's floor, and none
/// is above the stock's top, since nothing above it is material. A
/// model that reaches below the stock is cut only as far as the stock
/// goes, with the warning that says so, and the pass is not ridden
/// along the stock's bottom.
#[test]
fn nothing_is_cut_below_the_stock_or_the_floor() {
    for (name, (bottom, top), floor_mm, warned) in [
        ("inside", (5.0, 15.0), 5.0, false),
        ("above", (12.0, 22.0), 12.0, false),
        ("through", (-4.0, 6.0), 0.0, true),
    ] {
        let mut project = wedge_at_20_30();
        project.instances[0].z_bottom_mm = Some(bottom);
        project.instances[0].z_top_mm = Some(top);
        for (_, tool, step_over) in FOUR_TOOLS {
            let op = finish("w", tool, step_over);
            let (toolpath, warnings) = cut(&project, &op);
            assert_eq!(
                warnings
                    .iter()
                    .any(|w| w.code() == WarningCode::SurfaceBelowStock),
                warned,
                "{name}: {warnings:?}"
            );
            let surface = Surface::of_finish(&project, &op).unwrap();
            assert_approx_eq!(surface.floor_z_mm(), floor_mm, 1e-12);
            let all = cuts(&toolpath);
            assert!(all.len() > 10, "{name} {tool}: nothing cut");
            for (a, b, _) in &all {
                let low = a.z.min(b.z);
                assert!(
                    low >= floor_mm - 1e-9 && low >= 0.0,
                    "{name} {tool}: {a:?} {b:?}"
                );
                assert!(
                    b.z <= 20.0 + 1e-9 || a.z > 20.0,
                    "{name} {tool}: a cut above the stock top: {a:?} {b:?}"
                );
            }
            if name == "through" {
                let along_the_bottom: f64 = all
                    .iter()
                    .filter(|(a, b, _)| a.z.abs() < 1e-6 && b.z.abs() < 1e-6)
                    .map(|(a, b, _)| a.xy().distance_to(b.xy()))
                    .sum();
                assert!(
                    along_the_bottom < 1.0,
                    "{tool}: {along_the_bottom} mm at Z 0"
                );
            }
            if name == "above" {
                // The part of the ramp above the stock is cut at the
                // stock's top and no higher.
                let highest = all.iter().map(|c| c.1.z).fold(0.0, f64::max);
                assert!(
                    highest <= 20.0 + 1e-9 && highest > 20.0 - S24_MM,
                    "{highest}"
                );
            }
        }
    }
}

/// Ports of `testParallelFinishPreservesTabWhenSurfaceDipsIntoIt`,
/// `testParallelFinishCutsOverDeepTab` and "a tab still gets ridden
/// over, even where the surface is below the floor". A tab of an
/// Outside Profile stands on the wedge's low edge with its top at 9 mm.
/// Inside its footprint, grown by the cutter's radius, no cutting point
/// is below its top, and the footprint is still cut: the pass rides
/// over the tab, it does not stop at it. A tab whose top is below the
/// floor changes nothing.
#[test]
fn a_tab_is_ridden_over() {
    let mut project = wedge_at_20_30();
    project.operations.push(profile_outside(&["w"]));
    let op = finish("w", "t2", 0.5);
    let (plain, _) = cut(&project, &op);

    let mut tab = sample_tab("tab1", 15.0, 0.0);
    tab.instance = InstanceId::new("w");
    tab.height_mm = 9.0;
    project.tabs.push(tab);
    let surface = Surface::of_finish(&project, &op).unwrap();
    let in_footprint = |p: Point| surface.floor_at(p) > 8.0;
    let (toolpath, warnings) = cut(&project, &op);
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut over_the_tab = 0;
    for at in positions(&toolpath) {
        if in_footprint(at.xy()) {
            over_the_tab += 1;
            // A move may run the merging's hair under the points it
            // stands in for.
            assert!(at.z >= 9.0 - S24_MM, "a cut into the tab: {at:?}");
        }
    }
    assert!(over_the_tab > 20, "{over_the_tab}");
    // Without the tab the same ground is cut lower: the test is of the
    // tab.
    assert!(
        positions(&plain)
            .iter()
            .any(|at| in_footprint(at.xy()) && at.z < 8.0),
        "the surface is not under the tab's top"
    );
    // The cutter's whole body clears the tab's own material, the kerf's
    // width below the outline: its tip is up before its rim is over it.
    let tip = *surface.tip();
    let ground = |q: Point| {
        let on_tab = q.x >= 32.0 && q.x <= 38.0 && q.y >= 30.0 - 6.35 && q.y <= 30.0;
        if on_tab { 9.0 } else { 0.0 }
    };
    let found = swept(&toolpath, &tip, &ground);
    assert!(found.deepest_mm <= S24_MM, "{found:?}");

    // A tab under the floor is no tab to the finish.
    project.tabs[0].height_mm = 3.0;
    let (low, _) = cut(&project, &op);
    assert_eq!(low, plain);

    // Under a Pocket's floor at 8 mm the wedge's low end is not cut at
    // all; a tab there, 9 mm high, is ridden over all the same.
    add_rect(&mut project, "recess", 10.0, 15.0, 55.0, 50.0);
    project.operations.push(pocket("p1", &["recess"], 12.0));
    project.tabs[0].height_mm = 9.0;
    project.tabs[0].x_mm = 3.0;
    let surface = Surface::of_finish(&project, &op).unwrap();
    assert_approx_eq!(surface.floor_z_mm(), 8.0, 1e-12);
    let in_footprint = |p: Point| surface.floor_at(p) > 8.5;
    let (toolpath, _) = cut(&project, &op);
    let over: Vec<Point3> = positions(&toolpath)
        .into_iter()
        .filter(|at| in_footprint(at.xy()))
        .collect();
    assert!(over.len() > 20, "{}", over.len());
    assert!(over.iter().all(|at| at.z >= 9.0 - S24_MM));
    project.tabs.clear();
    let (untabbed, _) = cut(&project, &op);
    assert!(
        !positions(&untabbed)
            .iter()
            .any(|at| in_footprint(at.xy()) && at.x < 27.0),
        "the ground under the tab is cut without it, so the test proves nothing"
    );
}

// ── Kept material and the boundary ──────────────────────────────────

/// S25 and acceptance 186: with a shape to keep out of standing beside
/// the wedge's slope, a column to the stock top, no point of the
/// cutter's body is inside the column on any cutting move, for each of
/// the four cutters; nor outside the shape the operation cuts within.
/// The pass is broken there: no cutting point is lifted above the
/// model.
#[test]
fn the_cutters_body_stays_out_of_a_kept_shape() {
    let mut project = wedge_at_20_30();
    add_rect(&mut project, "field", 14.0, 24.0, 44.0, 32.0);
    // Over the middle of the ramp, and across its edge at Y = 50.
    add_rect(&mut project, "keep", 30.0, 44.0, 8.0, 10.0);
    for (name, tool, step_over) in FOUR_TOOLS {
        let op = SurfaceFinishOp {
            boundary: inside(&["field"], &["keep"]),
            direction: FinishDirection::BothWays,
            ..finish("w", tool, step_over)
        };
        let (toolpath, _) = cut(&project, &op);
        let surface = Surface::of_finish(&project, &op).unwrap();
        let tip = *surface.tip();
        let radius_mm = tip.radius_mm();
        let mut nearest_mm = f64::INFINITY;
        for at in positions(&toolpath) {
            // The cutter is a cylinder above its tip's shape, so any
            // part of its footprint over the column is in it: the
            // column stands to the stock top.
            let dx = (30.0 - at.x).max(at.x - 38.0).max(0.0);
            let dy = (44.0 - at.y).max(at.y - 54.0).max(0.0);
            nearest_mm = nearest_mm.min(dx.hypot(dy));
            // Inside the field by its radius.
            assert!(
                at.x >= 14.0 + radius_mm - 0.01
                    && at.x <= 58.0 - radius_mm + 0.01
                    && at.y >= 24.0 + radius_mm - 0.01
                    && at.y <= 56.0 - radius_mm + 0.01,
                "{name}: the cutter leaves the field at {at:?}"
            );
            assert!(surface.kept().clear_at(at), "{name}: {at:?}");
        }
        assert!(
            nearest_mm >= radius_mm - 0.01,
            "{name}: the cutter's edge is {:.4} mm inside the column",
            radius_mm - nearest_mm
        );
        // The pass is broken at the column, not lifted over it: no
        // move across the surface is above the model's top.
        for (a, b, _) in cuts(&toolpath) {
            if a.xy().distance_to(b.xy()) > 1e-9 {
                assert!(a.z.max(b.z) <= 15.0 + 1e-9, "{name}: lifted: {a:?} {b:?}");
            }
        }
        // And it comes up to it: the column is not given a wide berth.
        assert!(nearest_mm <= radius_mm + 0.3, "{name}: {nearest_mm}");
    }
}

/// S25, acceptance 186 and upstream's `finishSurfaceNeighbours` intent:
/// a model the operation does not name is kept out of by its outline,
/// for the cutter's whole body. A second wedge stands 4 mm from the
/// first.
#[test]
fn a_neighbouring_model_is_kept_out_of() {
    let mut project = wedge_at_20_30();
    project.models.push(mesh_model("m2", wedge().mesh()));
    place(
        &mut project,
        "near",
        Some("m2"),
        vec![rect(30.0, 20.0)],
        Transform::translate(20.0, 54.0),
        Some((5.0, 15.0)),
    );
    for (name, tool, step_over) in FOUR_TOOLS {
        let op = finish("w", tool, step_over);
        let (toolpath, _) = cut(&project, &op);
        let radius_mm = Surface::of_finish(&project, &op).unwrap().tip().radius_mm();
        let mut nearest_mm = f64::INFINITY;
        for at in positions(&toolpath) {
            let dx = (20.0 - at.x).max(at.x - 50.0).max(0.0);
            let dy = (54.0 - at.y).max(at.y - 74.0).max(0.0);
            nearest_mm = nearest_mm.min(dx.hypot(dy));
        }
        assert!(
            nearest_mm >= radius_mm - 0.01,
            "{name}: the cutter's edge is {:.4} mm inside the neighbour",
            radius_mm - nearest_mm
        );
    }
}

/// Acceptance 184. *Around the model*: the cutter's centre goes its
/// radius past the outline, so its far edge is a diameter past, and no
/// farther. *The whole stock*: the cutter's edge reaches the stock's
/// edge along every pass and never passes it.
#[test]
fn the_boundary_bounds_the_cut() {
    let project = wedge_at_20_30();
    let op = finish("w", "t1", 0.4);
    let (toolpath, _) = cut(&project, &op);
    let all = positions(&toolpath);
    let (mut x0, mut x1, mut y0, mut y1) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for at in &all {
        x0 = x0.min(at.x);
        x1 = x1.max(at.x);
        y0 = y0.min(at.y);
        y1 = y1.max(at.y);
    }
    assert_approx_eq!(x0, 20.0 - FLAT, 1e-3);
    assert_approx_eq!(x1, 50.0 + FLAT, 1e-3);
    // Across the passes: the first is half a spacing in, the last less
    // than a spacing from the far side.
    assert_approx_eq!(y0, 30.0 - FLAT + 1.27, 1e-3);
    assert!(
        (50.0 + FLAT - 2.54 - 1e-3..=50.0 + FLAT + 1e-3).contains(&y1),
        "{y1}"
    );

    let whole = SurfaceFinishOp {
        boundary: Boundary::WholeStock,
        ..op
    };
    let (toolpath, _) = cut(&project, &whole);
    let (mut x0, mut x1, mut y0, mut y1) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for (a, b, _) in cuts(&toolpath) {
        for p in [a, b] {
            x0 = x0.min(p.x);
            x1 = x1.max(p.x);
            y0 = y0.min(p.y);
            y1 = y1.max(p.y);
        }
    }
    assert_approx_eq!(x0, FLAT, 1e-9);
    assert_approx_eq!(x1, 100.0 - FLAT, 1e-9);
    // The passes are laid out from the stock's edge, 2.54 mm apart from
    // 1.27 mm: the first the cutter is on the stock for is at 3.81.
    assert_approx_eq!(y0, 3.81, 1e-9);
    assert!(
        (80.0 - FLAT - 2.54 - 1e-9..=80.0 - FLAT + 1e-9).contains(&y1),
        "{y1}"
    );
}

/// The off-stock rule every operation is held to: a model at the
/// stock's corner is finished only where the cutter is on the stock.
#[test]
fn the_cutter_stays_on_the_stock() {
    let mut project = wedge_at_20_30();
    project.instances[0].transform = Transform::translate(0.0, 0.0);
    for (_, tool, step_over) in FOUR_TOOLS {
        let op = finish("w", tool, step_over);
        let (toolpath, _) = cut(&project, &op);
        let radius_mm = Surface::of_finish(&project, &op).unwrap().tip().radius_mm();
        for (a, b, _) in cuts(&toolpath) {
            for p in [a, b] {
                assert!(
                    // To the tolerance the off-stock rule itself has.
                    p.x >= radius_mm - 1e-6 && p.y >= radius_mm - 1e-6,
                    "{tool}: off the stock at {p:?}"
                );
            }
        }
    }
}

// ── Feeds ───────────────────────────────────────────────────────────

/// S26 on every move: each cutting move, link and plunge is fed
/// `descent_feed_mm_min` of its two ends, so none falls faster than the
/// plunge rate, and a move that does not fall is at the cutting feed.
/// On the cone, whose side falls 0.83 in 1 where the tool's plunge rate
/// is 0.3 of its feed, passes are slowed.
#[test]
fn every_descent_is_fed_as_a_plunge() {
    let (feed, plunge) = (1000.0, 300.0);
    for stood in three_shapes() {
        for (name, tool, step_over) in FOUR_TOOLS {
            let (toolpath, _) = cut(&stood.project, &finish("s", tool, step_over));
            let mut slowed = 0;
            for (a, b, fed) in cuts(&toolpath) {
                assert_approx_eq!(fed, descent_feed_mm_min(a, b, feed, plunge), 1e-9);
                let fall_mm = a.z - b.z;
                if fall_mm > 0.0 {
                    let length_mm = a.xy().distance_to(b.xy()).hypot(fall_mm);
                    assert!(
                        fed * fall_mm / length_mm <= plunge * (1.0 + 1e-9),
                        "{name}: {a:?} to {b:?} falls at {}",
                        fed * fall_mm / length_mm
                    );
                    if fed < feed - 1e-6 {
                        slowed += 1;
                    }
                } else {
                    assert_approx_eq!(fed, feed, 1e-9);
                }
            }
            if stood.shape.name() == "cone" {
                assert!(slowed > 10, "{name}: no pass down the cone is slowed");
            }
            // Rapids are at safe Z or straight up to it, and carry no
            // feed; the toolpath ends there.
            assert!(toolpath.moves.last().unwrap().is_rapid());
            assert_approx_eq!(toolpath.moves.last().unwrap().to.z, 29.0, 1e-9);
        }
    }
}

// ── What is refused, and what is warned of ──────────────────────────

/// A tool with no feed or no plunge rate fails as every generator's
/// does: `MissingFeed`, naming the tool and the field. None is invented.
/// (A tool with no spindle speed is refused where every operation's is,
/// when the program is written: `dc-job`'s tests hold that.)
#[test]
fn a_tool_without_a_rate_is_refused() {
    for (field, expected) in [
        (FeedField::Feed, "feed rate"),
        (FeedField::Plunge, "plunge rate"),
    ] {
        let mut project = wedge_at_20_30();
        match field {
            FeedField::Feed => project.tools[1].feed_mm_min = None,
            FeedField::Plunge => project.tools[1].plunge_mm_min = None,
        }
        let refused = generate(&project, &finish("w", "t2", 0.5)).unwrap_err();
        assert!(
            matches!(&refused, CamError::MissingFeed { field: f, .. } if *f == field),
            "{refused:?}"
        );
        assert!(refused.to_string().contains(expected), "{refused}");
    }
    let project = wedge_at_20_30();
    let unknown = generate(&project, &finish("w", "t9", 0.5)).unwrap_err();
    assert!(
        matches!(unknown, CamError::UnknownTool { .. }),
        "{unknown:?}"
    );
    let mut drill = project.clone();
    drill.tools[0].cutter = ToolKind::Drill;
    let refused = generate(&drill, &finish("w", "t1", 0.4)).unwrap_err();
    assert!(
        matches!(
            refused,
            CamError::SurfaceCutter {
                problem: SurfaceCutterProblem::NoShape,
                ..
            }
        ),
        "{refused:?}"
    );
}

/// Design, "Data model": the strategies this module does not cut are
/// refused by name with a typed error, never passed over: Waterline and
/// Constant scallop, which `generate_surface_finish` cuts by their own
/// modules. (A slope range is cut: `tests/slope.rs`; the cleanup by
/// `cleanup`, before the passes.)
#[test]
fn what_is_not_built_is_refused_by_name() {
    let project = wedge_at_20_30();
    let op = finish("w", "t2", 0.5);
    for (strategy, named) in [
        (FinishStrategy::Waterline, "Waterline"),
        (FinishStrategy::ConstantScallop, "Constant scallop"),
    ] {
        let refused = generate(
            &project,
            &SurfaceFinishOp {
                strategy,
                ..op.clone()
            },
        )
        .unwrap_err();
        assert!(
            matches!(refused, CamError::SurfaceNotBuilt { .. }),
            "{refused:?}"
        );
        assert_eq!(
            refused.to_string(),
            format!(
                "operation `Finish` (`o3`) is a Surface Finish with the {named} strategy, which this build of DreamCarve cannot cut yet; nothing is exported while it is enabled"
            )
        );
    }
    // The cleanup after roughing is built (slice 18): this module cuts
    // the passes that follow it (`super::cleanup` cuts it), and does not
    // refuse it.
    for cleanup in [
        Cleanup {
            walls: true,
            floors: false,
        },
        Cleanup {
            walls: false,
            floors: true,
        },
    ] {
        let with = SurfaceFinishOp {
            cleanup: Some(cleanup),
            ..op.clone()
        };
        generate(&project, &with).unwrap_or_else(|e| panic!("{e}"));
    }
    // A cleanup that asks for neither pass asks for nothing.
    let nothing = SurfaceFinishOp {
        cleanup: Some(Cleanup {
            walls: false,
            floors: false,
        }),
        ..op.clone()
    };
    assert_eq!(
        generate(&project, &nothing).unwrap(),
        generate(&project, &op).unwrap()
    );
}

/// The targets are checked first, as upstream checks them: none, one
/// that is not in the project, one that is a shape.
#[test]
fn the_targets_must_be_models() {
    let mut project = wedge_at_20_30();
    add_rect(&mut project, "shape", 60.0, 10.0, 10.0, 10.0);
    let op = finish("w", "t2", 0.5);
    let none = SurfaceFinishOp {
        targets: Vec::new(),
        ..op.clone()
    };
    assert!(matches!(
        generate(&project, &none),
        Err(CamError::SurfaceNoTargets { .. })
    ));
    let missing = generate(&project, &finish("nowhere", "t2", 0.5)).unwrap_err();
    assert!(
        matches!(missing, CamError::UnknownInstance { .. }),
        "{missing:?}"
    );
    let shape = generate(&project, &finish("shape", "t2", 0.5)).unwrap_err();
    assert!(
        matches!(
            shape,
            CamError::SurfaceTarget {
                problem: SurfaceTargetProblem::NotModel,
                ..
            }
        ),
        "{shape:?}"
    );
}

/// Capability 148 and acceptance 179: a scallop height of 0 or less, or
/// not below the radius of the tool's ball, is an error
/// (`surface_scallop_out_of_range`), for a ball nose by its radius and
/// for a tapered ball nose by its tip's.
#[test]
fn a_scallop_height_out_of_range_is_refused() {
    let project = wedge_at_20_30();
    for (tool, height_mm, ball_radius_mm) in [
        ("t2", 0.0, None),
        ("t2", -0.1, None),
        ("t2", f64::NAN, None),
        ("t2", BALL, Some(BALL)),
        ("t2", 2.0, Some(BALL)),
        ("t4", 1.143, Some(1.143)),
        ("t1", 0.0, None),
    ] {
        let op = SurfaceFinishOp {
            scallop_height_mm: Some(height_mm),
            ..finish("w", tool, 0.5)
        };
        let refused = generate(&project, &op).unwrap_err();
        let CamError::SurfaceScallopOutOfRange {
            ball_radius_mm: named,
            ..
        } = &refused
        else {
            panic!("{tool} at {height_mm}: {refused:?}");
        };
        assert_eq!(*named, ball_radius_mm, "{tool} at {height_mm}");
    }
    let op = SurfaceFinishOp {
        scallop_height_mm: Some(2.0),
        ..finish("w", "t2", 0.5)
    };
    assert_eq!(
        generate(&project, &op).unwrap_err().to_string(),
        "operation `o3` has scallop_height_mm 2 mm; a scallop height is above 0 and below the radius of the tool's ball, 1.5875 mm"
    );
}

/// Design, "Surface Finish": a scallop height sets the spacing for a
/// ball nose, and for a tapered ball nose while the ridge is inside its
/// ball; past that, and for a cutter with no ball, the passes are
/// spaced by the stepover and a warning says why. It is never passed
/// over in silence.
#[test]
fn a_scallop_height_a_tool_cannot_use_is_warned_of() {
    let project = wedge_at_20_30();
    let spacing_of_passes = |op: &SurfaceFinishOp| {
        let (toolpath, warnings) = cut(&project, op);
        let vs = pass_vs(&toolpath, 0.0);
        (vs[1] - vs[0], warnings)
    };
    // The fine tapered ball nose: a 1.143 mm ball, 6.7° a side, so the
    // ball ends 1.143 · (1 − sin 6.7°) = 1.0096 mm up.
    let ball_ends_mm = 1.143 * (1.0 - 6.7_f64.to_radians().sin());
    let inside_the_ball = SurfaceFinishOp {
        scallop_height_mm: Some(0.3),
        ..finish("w", "t4", 0.25)
    };
    let (spacing_mm, warnings) = spacing_of_passes(&inside_the_ball);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_approx_eq!(
        spacing_mm,
        2.0 * (2.0 * 1.143 * 0.3 - 0.09_f64).sqrt(),
        1e-9
    );
    let past_the_ball = SurfaceFinishOp {
        scallop_height_mm: Some(1.05),
        ..finish("w", "t4", 0.25)
    };
    let (spacing_mm, warnings) = spacing_of_passes(&past_the_ball);
    assert_approx_eq!(spacing_mm, 0.25 * 6.35, 1e-9);
    let [
        Warning::SurfaceScallopNotUsed {
            ball_height_mm: Some(named),
            spacing_mm: used,
            ..
        },
    ] = &warnings[..]
    else {
        panic!("{warnings:?}");
    };
    assert_approx_eq!(*named, ball_ends_mm, 1e-9);
    assert_approx_eq!(*used, 0.25 * 6.35, 1e-12);
    // An end mill and a V-bit have no ball.
    for tool in ["t1", "t3"] {
        let op = SurfaceFinishOp {
            scallop_height_mm: Some(0.05),
            ..finish("w", tool, 0.4)
        };
        let (spacing_mm, warnings) = spacing_of_passes(&op);
        assert_approx_eq!(spacing_mm, 0.4 * 6.35, 1e-9);
        assert!(
            matches!(
                &warnings[..],
                [Warning::SurfaceScallopNotUsed {
                    ball_height_mm: None,
                    ..
                }]
            ),
            "{warnings:?}"
        );
        assert_eq!(warnings[0].code().as_str(), "surface_scallop_not_used");
    }
}

/// The stepover, the leave, the safe Z and the angle are held to their
/// ranges, each with the error that names it.
#[test]
fn the_settings_are_held_to_their_ranges() {
    let project = wedge_at_20_30();
    let op = finish("w", "t2", 0.5);
    // The tapered ball nose records no stepover of its own.
    let unset = SurfaceFinishOp {
        step_over_fraction: None,
        ..finish("w", "t4", 0.25)
    };
    assert!(matches!(
        generate(&project, &unset),
        Err(CamError::MissingStepOver { .. })
    ));
    // The ball nose's own is used when the operation sets none.
    let tools = SurfaceFinishOp {
        step_over_fraction: None,
        ..op.clone()
    };
    let (toolpath, _) = cut(&project, &tools);
    let vs = pass_vs(&toolpath, 0.0);
    assert_approx_eq!(vs[1] - vs[0], 0.1 * 3.175, 1e-9);
    for fraction in [0.0, -0.5, 1.5, f64::NAN] {
        let refused = generate(&project, &finish("w", "t2", fraction)).unwrap_err();
        assert!(
            matches!(refused, CamError::InvalidStepOver { .. }),
            "{refused:?}"
        );
    }
    for leave_mm in [-0.1, f64::NAN] {
        let refused = generate(
            &project,
            &SurfaceFinishOp {
                leave_mm,
                ..op.clone()
            },
        )
        .unwrap_err();
        assert!(
            matches!(refused, CamError::SurfaceLeave { .. }),
            "{refused:?}"
        );
    }
    // The wedge is 10 mm high: a leave of 10 is allowed, more is not.
    let too_much = generate(
        &project,
        &SurfaceFinishOp {
            leave_mm: 10.5,
            ..op.clone()
        },
    )
    .unwrap_err();
    assert_eq!(
        too_much.to_string(),
        "operation `o3` leaves 10.5 mm above instance `w`, which is only 10 mm high; leave less"
    );
    let no_safe_z = SurfaceFinishOp {
        safe_z_mm: 0.0,
        ..op.clone()
    };
    assert!(matches!(
        generate(&project, &no_safe_z),
        Err(CamError::InvalidSafeZ { .. })
    ));
    let no_angle = SurfaceFinishOp {
        angle_deg: f64::INFINITY,
        ..op
    };
    assert!(matches!(
        generate(&project, &no_angle),
        Err(CamError::SurfaceAngle { .. })
    ));
}

/// The work an operation may take is bounded, and what is over a bound
/// is refused before the work is done, with a typed error that names
/// the bound: the passes (a tiny stepover), the points they are sampled
/// at (a fine spacing over a large area) and the cells read (a large
/// cutter on a fine grid). Nothing is cut short to come under one.
#[test]
fn too_much_work_is_refused_before_it_is_done() {
    let mut project = bare_project(2000.0, 2000.0, 20.0);
    project.models.push(mesh_model("m1", wedge().mesh()));
    place(
        &mut project,
        "w",
        Some("m1"),
        vec![rect(30.0, 20.0)],
        Transform::translate(900.0, 900.0),
        Some((5.0, 15.0)),
    );
    project.tools.push(Tool {
        id: ToolId::new("t7"),
        name: "200 mm face mill".into(),
        diameter_mm: 200.0,
        ..tool_6_35_upcut()
    });
    for (tool, fraction, what, limit) in [
        ("t2", 1e-4, "passes", MAX_PASSES),
        ("t2", 0.09, "heights along its passes", MAX_HEIGHTS),
        ("t7", 0.02, "surface samples", MAX_CELL_READS),
    ] {
        let op = SurfaceFinishOp {
            boundary: Boundary::WholeStock,
            ..finish("w", tool, fraction)
        };
        let started = std::time::Instant::now();
        let refused = generate(&project, &op).unwrap_err();
        let CamError::SurfaceTooFine {
            what: named,
            count,
            limit: named_limit,
            ..
        } = &refused
        else {
            panic!("{tool} at {fraction}: {refused:?}");
        };
        assert_eq!((*named, *named_limit), (what, limit), "{refused}");
        assert!(*count > limit, "{refused}");
        assert!(
            started.elapsed().as_secs() < 20,
            "{what}: refused only after {:?}",
            started.elapsed()
        );
    }
    let op = SurfaceFinishOp {
        boundary: Boundary::WholeStock,
        ..finish("w", "t2", 1e-4)
    };
    let refused = generate(&project, &op).unwrap_err();
    let CamError::SurfaceTooFine { count, .. } = &refused else {
        panic!("{refused:?}");
    };
    // The stock's 2000 mm, a pass every 0.0003175 mm.
    assert!((6_299_000..6_300_000).contains(count), "{count}");
    assert_eq!(
        refused.to_string(),
        format!(
            "operation `o3` would need {count} passes, over the limit of 100000; space its passes wider (a larger stepover or scallop height), cut a smaller area with a boundary, or use a smaller tool"
        )
    );
}

/// Capability 148's warnings a Parallel finish raises: a floor that
/// leaves nothing (and then no move), a model sampled more coarsely
/// than its tool asks, and a tapered ball nose whose tip goes deeper
/// below the stock top than its flutes are long.
#[test]
fn the_warnings_of_a_parallel_finish() {
    // A Pocket whose floor is above the wedge's top: nothing to cut.
    let mut project = wedge_at_20_30();
    add_rect(&mut project, "recess", 10.0, 20.0, 55.0, 45.0);
    project.operations.push(pocket("p1", &["recess"], 4.0));
    let (toolpath, warnings) = cut(&project, &finish("w", "t2", 0.5));
    assert!(toolpath.moves.is_empty());
    assert!(
        matches!(&warnings[..], [Warning::SurfaceNoDepth { .. }]),
        "{warnings:?}"
    );

    // The whole of a 1200 × 900 mm stock at the ball nose's cell is
    // over four million cells.
    let mut large = bare_project(1200.0, 900.0, 20.0);
    large.models.push(mesh_model("m1", wedge().mesh()));
    place(
        &mut large,
        "w",
        Some("m1"),
        vec![rect(30.0, 20.0)],
        Transform::translate(500.0, 400.0),
        Some((5.0, 15.0)),
    );
    let op = SurfaceFinishOp {
        boundary: Boundary::WholeStock,
        ..finish("w", "t1", 1.0)
    };
    let (toolpath, warnings) = cut(&large, &op);
    assert!(!toolpath.moves.is_empty());
    let [
        Warning::SurfaceSamplingReduced {
            asked_mm, used_mm, ..
        },
    ] = &warnings[..]
    else {
        panic!("{warnings:?}");
    };
    assert_approx_eq!(*asked_mm, FLAT / 8.0, 1e-12);
    assert!(*used_mm > 0.5 && *used_mm < 0.6, "{used_mm}");

    // The tapered ball nose has 19.05 mm of flute. On stock 30 mm thick
    // with the wedge's floor at 5 mm its tip goes 25 mm below the top.
    let mut deep = wedge_at_20_30();
    deep.stock.thickness_mm = Some(30.0);
    let (_, warnings) = cut(&deep, &finish("w", "t4", 0.25));
    let [
        Warning::SurfaceBeyondFlute {
            flute_length_mm,
            by_mm,
            ..
        },
    ] = &warnings[..]
    else {
        panic!("{warnings:?}");
    };
    assert_approx_eq!(*flute_length_mm, 19.05, 1e-12);
    assert_approx_eq!(*by_mm, 25.0 - 19.05, 1e-9);
    // On the 20 mm stock it goes 15 mm down, within the flutes.
    let (_, warnings) = cut(&wedge_at_20_30(), &finish("w", "t4", 0.25));
    assert!(warnings.is_empty(), "{warnings:?}");
}

// ── Ports of upstream's cases ───────────────────────────────────────

/// A box with a boss on one corner of its top: the two-level model
/// upstream's `makeProject` has. 20 × 20 mm, its top at 9 mm, the boss
/// 6 × 6 mm to 13 mm, standing from 5 mm at (30, 30).
fn plateau_and_boss() -> Project {
    let mesh = TriMesh::concat(&[
        shapes::block(Point3::new(0.0, 0.0, 0.0), Point3::new(20.0, 20.0, 4.0)),
        shapes::block(Point3::new(12.0, 12.0, 0.0), Point3::new(18.0, 18.0, 8.0)),
    ])
    .unwrap();
    let mut project = bare_project(100.0, 80.0, 20.0);
    project.models.push(mesh_model("m1", &mesh));
    place(
        &mut project,
        "p",
        Some("m1"),
        vec![rect(20.0, 20.0)],
        Transform::translate(30.0, 30.0),
        Some((5.0, 13.0)),
    );
    project
}

/// Port of `testFinishSurfaceCoversLowerTopPlateau`: the lower of two
/// flats is finished too, at its own height, away from the boss.
#[test]
fn a_lower_plateau_beside_a_boss_is_cut() {
    let project = plateau_and_boss();
    let (toolpath, warnings) = cut(&project, &finish("p", "t2", 0.5));
    assert!(warnings.is_empty(), "{warnings:?}");
    let all = positions(&toolpath);
    let on_the_plateau = all
        .iter()
        .filter(|at| at.x > 31.0 && at.x < 39.0 && at.y > 31.0 && at.y < 39.0)
        .filter(|at| (at.z - 9.0).abs() < S24_MM)
        .count();
    assert!(on_the_plateau > 100, "{on_the_plateau}");
    let on_the_boss = all
        .iter()
        .filter(|at| at.x > 43.0 && at.x < 47.0 && at.y > 43.0 && at.y < 47.0)
        .filter(|at| (at.z - 13.0).abs() < S24_MM)
        .count();
    assert!(on_the_boss > 20, "{on_the_boss}");
}

/// Port of `testFinishSurfaceRepeatGenerationIsStable`: the same
/// operation on the same project is the same moves, exactly.
#[test]
fn generating_twice_gives_the_same_moves() {
    let project = plateau_and_boss();
    let op = finish("p", "t2", 0.5);
    assert_eq!(
        generate(&project, &op).unwrap(),
        generate(&project, &op).unwrap()
    );
}

/// Port of `finishSurfaceDepthClamp.test.ts`, "parallel raises every cut
/// by exactly the axial stock to leave" (upstream's #712): the same
/// passes, each point 0.5 mm higher.
#[test]
fn the_leave_raises_every_cut_by_exactly_itself() {
    let stood = stood(wedge(), Point::new(35.0, 30.0), 5.0, 25.0);
    let op = finish("s", "t2", 0.5);
    let (none, _) = cut(&stood.project, &op);
    let (raised, _) = cut(
        &stood.project,
        &SurfaceFinishOp {
            leave_mm: 0.5,
            ..op
        },
    );
    let (a, b) = (cuts(&none), cuts(&raised));
    assert!(a.len() > 100, "{}", a.len());
    assert_eq!(a.len(), b.len());
    for (low, high) in a.iter().zip(&b) {
        assert_approx_eq!(high.1.x, low.1.x, 1e-9);
        assert_approx_eq!(high.1.y, low.1.y, 1e-9);
        assert_approx_eq!(high.1.z - low.1.z, 0.5, 1e-9);
    }
}

/// A 2 mm end mill, id `t5`: upstream's cutter in its cliff tests.
fn two_mm_end_mill() -> Tool {
    Tool {
        id: ToolId::new("t5"),
        name: "2 mm end mill".into(),
        diameter_mm: 2.0,
        ..tool_6_35_upcut()
    }
}

/// Upstream's measure (`deepestCut`): how far the flat cutter's body is
/// under `surface_mm` anywhere under its footprint, the footprint
/// pulled in by `pulled_in_mm`, along every cutting move.
fn deepest_cut(
    toolpath: &Toolpath,
    radius_mm: f64,
    pulled_in_mm: f64,
    surface_mm: &dyn Fn(Point) -> Option<f64>,
) -> (f64, Point3) {
    let footprint_mm = radius_mm - pulled_in_mm;
    let mut probes = vec![(0.0, 0.0)];
    for r in [footprint_mm / 2.0, footprint_mm] {
        for k in 0..24 {
            let a = f64::from(k) * std::f64::consts::PI / 12.0;
            probes.push((r * a.cos(), r * a.sin()));
        }
    }
    let mut worst = (0.0_f64, Point3::default());
    for (a, b, _) in cuts(toolpath) {
        let steps = (a.xy().distance_to(b.xy()) / 0.05).ceil().max(1.0) as u32;
        for s in 0..=steps {
            let t = f64::from(s) / f64::from(steps);
            let at = Point3::new(
                a.x + (b.x - a.x) * t,
                a.y + (b.y - a.y) * t,
                a.z + (b.z - a.z) * t,
            );
            for (dx, dy) in &probes {
                if let Some(ground) = surface_mm(Point::new(at.x + dx, at.y + dy))
                    && ground - at.z > worst.0
                {
                    worst = (ground - at.z, at);
                }
            }
        }
    }
    worst
}

/// Port of `finishSurfaceCliffs.test.ts`, "parallel at 0 and 90 degrees
/// over a step" and "parallel on two touching models" (upstream's
/// #938): a step 5 mm high, which every pass at 0° crosses, up and down
/// in turn, and at 90° the links do; and two touching models of
/// different heights finished as one surface. The cutter's body is
/// nowhere more than 0.05 mm under the true surface, upstream's bound;
/// here it is not under it at all, to rounding, with the footprint
/// pulled in by 0.002 mm where upstream pulls it in by a cell and a
/// half.
#[test]
fn a_pass_does_not_cut_across_a_cliff() {
    // The step: 5 mm high for X < 30, 10 mm beyond, from 2 mm up.
    let mut step = bare_project(100.0, 80.0, 14.0);
    step.tools.push(two_mm_end_mill());
    add_box(&mut step, "m1", "low", 20.0, 20.0, 10.0, 20.0, (2.0, 5.0));
    add_box(&mut step, "m2", "tall", 30.0, 20.0, 10.0, 20.0, (2.0, 10.0));
    let step_surface = |q: Point| {
        (q.x >= 20.0 && q.x <= 40.0 && q.y >= 20.0 && q.y <= 40.0).then_some(if q.x < 30.0 {
            5.0
        } else {
            10.0
        })
    };
    for angle_deg in [0.0, 90.0] {
        let op = SurfaceFinishOp {
            targets: vec![InstanceId::new("low"), InstanceId::new("tall")],
            angle_deg,
            direction: FinishDirection::BothWays,
            ..finish("low", "t5", 0.25)
        };
        let (toolpath, _) = cut(&step, &op);
        let (depth_mm, at) = deepest_cut(&toolpath, 1.0, 0.002, &step_surface);
        eprintln!("cliffs: step at {angle_deg}°: deepest {depth_mm:.5} mm at {at:?}");
        assert!(
            depth_mm <= 0.05,
            "at {angle_deg}°: {depth_mm} mm under at {at:?}"
        );
        assert!(
            depth_mm <= S24_MM,
            "at {angle_deg}°: {depth_mm} mm under at {at:?}"
        );
        // Both levels are cut.
        let zs: Vec<f64> = cuts(&toolpath).iter().map(|c| c.1.z).collect();
        assert!(zs.iter().any(|z| (z - 5.0).abs() < 1e-9));
        assert!(zs.iter().any(|z| (z - 10.0).abs() < 1e-9));
    }

    // Upstream's pair: a low box and a tall narrow one against it,
    // whose bottom is above the low one's.
    let mut pair = bare_project(100.0, 80.0, 14.0);
    pair.tools.push(two_mm_end_mill());
    add_box(&mut pair, "m1", "low", 20.0, 20.0, 20.0, 10.0, (2.0, 5.0));
    add_box(&mut pair, "m2", "tall", 20.0, 30.0, 20.0, 4.0, (4.0, 10.0));
    let pair_surface = |q: Point| {
        let on = |y0: f64, y1: f64| q.x >= 20.0 && q.x <= 40.0 && q.y >= y0 && q.y <= y1;
        if on(30.0, 34.0) {
            Some(10.0)
        } else if on(20.0, 30.0) {
            Some(5.0)
        } else {
            None
        }
    };
    let op = SurfaceFinishOp {
        targets: vec![InstanceId::new("low"), InstanceId::new("tall")],
        direction: FinishDirection::BothWays,
        ..finish("low", "t5", 0.25)
    };
    let (toolpath, _) = cut(&pair, &op);
    let (depth_mm, at) = deepest_cut(&toolpath, 1.0, 0.002, &pair_surface);
    eprintln!("cliffs: two touching models: deepest {depth_mm:.5} mm at {at:?}");
    assert!(depth_mm <= S24_MM, "{depth_mm} mm under at {at:?}");
}

/// A surface given as heights over a square from the origin, `side_mm`
/// across, as a mesh of two triangles a `cell_mm` square: upstream's
/// `slopeTestMesh`. Open below, which a Parallel finish does not mind.
pub(in crate::surface) fn heights_mesh(
    surface_mm: &dyn Fn(f64, f64) -> f64,
    side_mm: f64,
    cell_mm: f64,
) -> TriMesh {
    let n = (side_mm / cell_mm).round() as u32;
    let mut positions = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (f64::from(i) * cell_mm, f64::from(j) * cell_mm);
            positions.push(Point3::new(x, y, surface_mm(x, y)));
        }
    }
    let at = |i: u32, j: u32| j * (n + 1) + i;
    let mut triangles = Vec::new();
    for j in 0..n {
        for i in 0..n {
            triangles.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            triangles.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    TriMesh::new(positions, triangles).unwrap()
}

/// Port of `finishSurfaceCliffs.test.ts`, "parallel on a cone with a
/// cavity in its side": a cone 0.15 mm a mm steep with a flat-floored
/// cavity cut into it, as a mesh of quarter-millimetre squares. A pass
/// across the cavity drops into it and climbs out without taking its
/// edges off. As upstream, the cutter's footprint is pulled in before
/// it is measured, here by the mesh's own square and no more, since the
/// mesh's wall is one square wide where the closed form's is upright;
/// the bound is upstream's 0.05 mm.
#[test]
fn a_pass_drops_into_a_cavity_without_cutting_its_edge() {
    let cone = |x: f64, y: f64| 8.0 - 0.15 * (x - 10.0).hypot(y - 10.0);
    let with_cavity = |x: f64, y: f64| {
        if x > 11.0 && x < 15.0 && y > 7.0 && y < 13.0 {
            3.0
        } else {
            cone(x, y)
        }
    };
    let mesh = heights_mesh(&with_cavity, 20.0, 0.25);
    let (low, high) = (mesh.bounds().min.z, mesh.bounds().max.z);
    let mut project = bare_project(100.0, 80.0, 12.0);
    project.tools.push(two_mm_end_mill());
    project.models.push(mesh_model("m1", &mesh));
    place(
        &mut project,
        "c",
        Some("m1"),
        vec![rect(20.0, 20.0)],
        Transform::translate(30.0, 30.0),
        Some((low, high)),
    );
    let op = SurfaceFinishOp {
        direction: FinishDirection::BothWays,
        ..finish("c", "t5", 0.25)
    };
    let (toolpath, _) = cut(&project, &op);
    let surface = |q: Point| {
        let (x, y) = (q.x - 30.0, q.y - 30.0);
        ((0.0..=20.0).contains(&x) && (0.0..=20.0).contains(&y)).then(|| with_cavity(x, y))
    };
    let (depth_mm, at) = deepest_cut(&toolpath, 1.0, 0.25 + 0.002, &surface);
    eprintln!("cliffs: cone with a cavity: deepest {depth_mm:.5} mm at {at:?}");
    assert!(depth_mm <= 0.05, "{depth_mm} mm under at {at:?}");
    // The cavity's floor is reached.
    assert!(
        cuts(&toolpath).iter().any(|c| (c.1.z - 3.0).abs() < 0.01),
        "the cavity is not cut"
    );
}

// ── A heightmap cuts as a mesh does ─────────────────────────────────

/// How far the farthest point of `a`'s cutting moves that `keep` holds,
/// taken every 0.1 mm, is from `b`'s cutting moves, mm, in space.
fn farthest_within(a: &Toolpath, b: &Toolpath, keep: impl Fn(Point) -> bool) -> f64 {
    let segments = cuts(b);
    let mut farthest = 0.0_f64;
    for (from, to, _) in cuts(a) {
        let steps = (from.xy().distance_to(to.xy()).hypot(to.z - from.z) / 0.1)
            .ceil()
            .max(1.0) as u32;
        for k in 0..=steps {
            let t = f64::from(k) / f64::from(steps);
            let p = [
                from.x + (to.x - from.x) * t,
                from.y + (to.y - from.y) * t,
                from.z + (to.z - from.z) * t,
            ];
            if !keep(Point::new(p[0], p[1])) {
                continue;
            }
            let mut nearest = f64::INFINITY;
            for (c, d, _) in &segments {
                // Only the moves near this point's pass.
                if (c.y - p[1]).abs() > 0.5 && (d.y - p[1]).abs() > 0.5 {
                    continue;
                }
                let (e, w) = (
                    [d.x - c.x, d.y - c.y, d.z - c.z],
                    [p[0] - c.x, p[1] - c.y, p[2] - c.z],
                );
                let length_sq = e[0] * e[0] + e[1] * e[1] + e[2] * e[2];
                let s = if length_sq > 0.0 {
                    ((w[0] * e[0] + w[1] * e[1] + w[2] * e[2]) / length_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let gap = ((w[0] - e[0] * s).powi(2)
                    + (w[1] - e[1] * s).powi(2)
                    + (w[2] - e[2] * s).powi(2))
                .sqrt();
                nearest = nearest.min(gap);
            }
            farthest = farthest.max(nearest);
        }
    }
    farthest
}

/// Acceptance 189: a wedge as a mesh and the same wedge as a 16-bit
/// gradient give finish toolpaths within 0.01 mm of each other wherever
/// the cutter's whole body is over the picture, and a step of the fine
/// cells (below). Beside it they differ
/// on purpose (the maintainer's decision of 2026-12-02): the mesh ends
/// at its walls and the picture's surface continues at its edge's
/// height, so there the picture's passes ride its edge, never below it.
///
/// The picture is 600 pixels along the ramp, each the ramp's height at
/// its middle, so between pixel middles its blend is the ramp exactly
/// and within half a pixel of either end it is level at the end pixel's
/// height: 10 / 1200 = 0.0083 mm above the mesh's ramp at its foot and
/// as much below at its top. A 16-bit level is 0.00015 mm. Measured,
/// as curves in space, over the picture: flat 0.0114 mm (a step of the
/// fine cells, 0.0124), ball 0.0018, V 0.0042, tapered 0.0033; before
/// the picture's surface was continued beside it, 0.009 mm everywhere.
#[test]
fn a_wedge_as_mesh_and_as_picture_cut_alike() {
    let as_mesh = wedge_at_20_30();
    let samples: Vec<u16> = (0..2_u32)
        .flat_map(|_| {
            (0..2400_u32).map(|i| ((f64::from(i) + 0.5) / 2400.0 * 65_535.0).round() as u16)
        })
        .collect();
    let mut as_picture = bare_project(100.0, 80.0, 20.0);
    as_picture.models.push(heightmap_model(
        gray16_png_base64(2400, 2, &samples),
        30.0,
        20.0,
    ));
    place(
        &mut as_picture,
        "w",
        Some("m2"),
        vec![rect(30.0, 20.0)],
        Transform::translate(20.0, 30.0),
        Some((5.0, 15.0)),
    );
    for (name, tool, step_over) in FOUR_TOOLS {
        let op = finish("w", tool, step_over);
        let (mesh, _) = cut(&as_mesh, &op);
        let (picture, warnings) = cut(&as_picture, &op);
        assert!(warnings.is_empty(), "{warnings:?}");
        // The wedge is 30 × 20 mm from (20, 30); the largest cutter's
        // radius is 3.175 mm.
        let over = |p: Point| p.x > 24.5 && p.x < 45.5 && p.y > 34.5 && p.y < 45.5;
        let apart =
            farthest_within(&mesh, &picture, over).max(farthest_within(&picture, &mesh, over));
        eprintln!("mesh and picture, {name}: {apart:.5} mm apart at most over the picture");
        // Beside its long sides the picture's passes ride the ramp's
        // edge, where the mesh's drop to the floor.
        let ramp = |x: f64| 5.0 + (x - 20.0).clamp(0.0, 30.0) / 3.0;
        for (from, to, _) in cuts(&picture) {
            for p in [from, to] {
                if (p.y < 29.5 || p.y > 50.5) && p.x > 21.0 && p.x < 49.0 {
                    assert!(
                        p.z >= ramp(p.x) - 0.01,
                        "{name}: {p:?} under the picture's edge at {}",
                        ramp(p.x)
                    );
                }
            }
        }
    }
}

/// The relief of the phase's fixture, a block and a heightmap cut as
/// one surface with the ball nose, is cut with no warning and safely:
/// what `dc-job` generates for it.
#[test]
fn the_relief_is_cut() {
    let project = dc_project::test_support::relief_project();
    let op = dc_project::test_support::sample_surface_finish();
    let (toolpath, warnings) = cut(&project, &op);
    assert!(warnings.is_empty(), "{warnings:?}");
    let all = cuts(&toolpath);
    // The block's top at 6 mm, and the terrain between 3 and 6.
    assert!(
        all.iter()
            .any(|c| (c.1.z - 6.0).abs() < S24_MM && c.1.x < 35.0)
    );
    assert!(
        all.iter()
            .any(|c| c.1.x > 60.0 && c.1.z > 3.0 && c.1.z < 6.0)
    );
    for (a, b, _) in &all {
        assert!(a.z.min(b.z) >= 2.0 - 1e-9, "below the floor: {a:?} {b:?}");
    }
}

// ── Where the ride comes from ───────────────────────────────────────

/// The height of polyline `points`, which lies over one line in plan,
/// where it is `along_mm` from its first point, nearest `near_mm` where
/// it stands upright there.
fn height_along(points: &[Point3], along_mm: f64, near_mm: f64) -> f64 {
    let first = points[0];
    let at = |p: Point3| (p.x - first.x).hypot(p.y - first.y);
    let mut best = f64::NAN;
    for w in points.windows(2) {
        let (a, b) = (at(w[0]), at(w[1]));
        if along_mm < a.min(b) - 1e-9 || along_mm > a.max(b) + 1e-9 {
            continue;
        }
        let z = if (b - a).abs() < 1e-12 {
            near_mm.clamp(w[0].z.min(w[1].z), w[0].z.max(w[1].z))
        } else {
            w[0].z + (w[1].z - w[0].z) * ((along_mm - a) / (b - a)).clamp(0.0, 1.0)
        };
        if best.is_nan() || (z - near_mm).abs() < (best - near_mm).abs() {
            best = z;
        }
    }
    best
}

/// A diagnostic, not a test: for a shape and a cutter, the place the
/// cutter rides highest above the shape along the emitted moves, and
/// what of that ride each step of the chain adds there, each measured
/// against the shape's closed form.
#[test]
#[ignore = "a diagnostic: prints where the cutter's ride above a shape comes from"]
fn where_the_ride_comes_from() {
    let shapes = three_shapes();
    for (what, shape, tool, step_over) in [
        ("flat on the cone", 1, "t1", 0.4),
        ("flat on the cone, 0.1 mm cell", 1, "t1", 0.4 / 6.35),
        ("ball on the dome", 0, "t2", 0.5),
        ("ball on the dome, 0.1 mm cell", 0, "t2", 0.4 / 3.175),
    ] {
        let stood = &shapes[shape];
        let op = finish("s", tool, step_over);
        let (toolpath, _) = cut(&stood.project, &op);
        let surface = Surface::of_finish(&stood.project, &op).unwrap();
        let tip = *surface.tip();
        let radius_mm = tip.radius_mm();
        let spacing_mm = step_over * 2.0 * radius_mm;
        let asked_mm = asked_cell_mm(radius_mm, spacing_mm);
        let (grid, _) = surface.grid(asked_mm).unwrap();
        let cell_mm = grid.cell_mm();
        let floor_mm = surface.floor_z_mm();
        let ground = |q: Point| stood.top_mm(q).map_or(floor_mm, |z| z.max(floor_mm));

        // The worst place, as the sweep measures it: straight up.
        let (probes, profile) = (probes(&tip), profile_of(&tip));
        let mut worst = (Ride::default(), Point3::default());
        for at in positions(&toolpath) {
            if stood.top_mm(at.xy()).is_none() {
                continue;
            }
            let here = ride(&tip, &probes, &profile, at, &ground);
            if here.up_mm > worst.0.up_mm {
                worst = (here, at);
            }
        }
        let (measured, at) = worst;
        let p = at.xy();
        let by_probes_mm = probes
            .iter()
            .map(|&(dx, dy, under)| at.z + under - ground(Point::new(at.x + dx, at.y + dy)))
            .fold(f64::INFINITY, f64::min);

        // The contact height on the closed form, densely.
        let mut contact_mm = ground(p);
        for ring in 1..=600 {
            let d_mm = radius_mm * f64::from(ring) / 600.0;
            let under_mm = tip.height_mm(d_mm.min(radius_mm)).unwrap();
            for spoke in 0..2880 {
                let a = f64::from(spoke) * std::f64::consts::TAU / 2880.0;
                let q = Point::new(p.x + d_mm * a.cos(), p.y + d_mm * a.sin());
                contact_mm = contact_mm.max(ground(q) - under_mm);
            }
        }
        // The surface's own grid, with the cutter measured to its
        // cells' nearest points: what a finish was dropped on before.
        let coarse_mm = drop_tip_mm(&grid, &tip, p).unwrap();
        // The fine cells, at the place and over the pass through it.
        let (fine, _) = surface.refined(asked_mm).unwrap();
        let fine_cell_mm = fine.fine_cell_mm();
        let mut probe = Probe {
            surface: &surface,
            fine,
            models: None,
            leave_mm: op.leave_mm,
            cells_a_read: 1,
            cells_left: u64::MAX,
        };
        let fine_mm = probe.required_mm(p).unwrap().unwrap();
        let on_pass: Vec<(Point3, Point3, f64)> = cuts(&toolpath)
            .into_iter()
            .filter(|(a, b, _)| (a.y - p.y).abs() < 1e-7 && (b.y - p.y).abs() < 1e-7)
            .collect();
        let from = on_pass
            .iter()
            .map(|c| c.0.x.min(c.1.x))
            .fold(f64::INFINITY, f64::min);
        let to = on_pass
            .iter()
            .map(|c| c.0.x.max(c.1.x))
            .fold(f64::NEG_INFINITY, f64::max);
        let followed = probe
            .follow(Point::new(from, p.y), Point::new(to, p.y))
            .unwrap();
        let weighed = probe.fine.weighed() / followed.len() as u64;
        let merged_points = merged(&followed);
        let along_mm = p.x - from;
        let followed_mm = height_along(&followed, along_mm, at.z);
        let merged_mm = height_along(&merged_points, along_mm, at.z);
        let slope = {
            let e = 0.01;
            let dx =
                (ground(Point::new(p.x + e, p.y)) - ground(Point::new(p.x - e, p.y))) / (2.0 * e);
            let dy =
                (ground(Point::new(p.x, p.y + e)) - ground(Point::new(p.x, p.y - e))) / (2.0 * e);
            dx.hypot(dy)
        };
        eprintln!(
            "\n{what}: cell {cell_mm:.4}, fine cell {fine_cell_mm:.4}, step {FOLLOW_STEP_MM}, R {radius_mm}; worst at ({:.4}, {:.4}, {:.4}), slope under the axis {slope:.2}\n\
             \x20 measured by the sweep                {:.4} straight up, {:.4} along the normal (slope there {:.2})\n\
             \x20 true ride (z - contact height)       {:.4}   [contact {contact_mm:.4}]\n\
             \x20 (f) the sweep's own error            {:+.4}   [slice 11's 289 probes alone: {:+.4}]\n\
             \x20     the surface's own grid - contact {:+.4}   bound m*sqrt2*cell = {:.4}\n\
             \x20 (a, b) the fine cells - contact      {:+.4}   bound m*sqrt2*fine = {:.4}\n\
             \x20 (c) the steps either side            {:+.4}   bound m*step = {:.4}\n\
             \x20 (d) merging                          {:+.4}\n\
             \x20 (e) leave, floor                     {:+.4}\n\
             \x20 emitted - merged again (should be 0) {:+.5}\n\
             \x20 cells weighed a height along the pass: {weighed}; points {} of {}",
            at.x,
            at.y,
            at.z,
            measured.up_mm,
            measured.normal_mm,
            measured.slope,
            at.z - contact_mm,
            measured.up_mm - (at.z - contact_mm),
            by_probes_mm - (at.z - contact_mm),
            coarse_mm - contact_mm,
            stood.shape.steepest_slope() * std::f64::consts::SQRT_2 * cell_mm,
            probe.fine.drop_mm(&tip, p).unwrap().unwrap() - contact_mm,
            stood.shape.steepest_slope() * std::f64::consts::SQRT_2 * fine_cell_mm,
            followed_mm - fine_mm,
            stood.shape.steepest_slope() * FOLLOW_STEP_MM,
            merged_mm - followed_mm,
            fine_mm - probe.fine.drop_mm(&tip, p).unwrap().unwrap(),
            at.z - merged_mm,
            merged_points.len(),
            followed.len(),
        );
    }
}

// ── The golden models, against their own triangles ──────────────────

/// The highest `mesh` reaches over `q`, mm: every triangle `q` is over
/// in plan, at `q`.
pub(in crate::surface) fn mesh_top_mm(mesh: &TriMesh, q: Point) -> Option<f64> {
    let mut top: Option<f64> = None;
    for [a, b, c] in mesh.corners() {
        let cross = |p: Point3, r: Point3| (r.x - p.x) * (q.y - p.y) - (r.y - p.y) * (q.x - p.x);
        let (wa, wb, wc) = (cross(b, c), cross(c, a), cross(a, b));
        let area = wa + wb + wc;
        if area.abs() < 1e-12 || [wa, wb, wc].iter().any(|w| w * area.signum() < -1e-9) {
            continue;
        }
        let z = (wa * a.z + wb * b.z + wc * c.z) / area;
        top = Some(top.map_or(z, |t: f64| t.max(z)));
    }
    top
}

/// S24 on the two PureCutCNC finish cases (`tests/golden/surface-block-
/// parallel`, `surface-cone-parallel`), against each model's own
/// triangles and no grid: the cutter's true shape, put down every
/// `step_mm` along every cutting move, is under the model at none of 97
/// points of its underside.
///
/// The block is flats and upright walls, with a boss and two recesses a
/// pass grazes: where the end mill drops into a recess, the recess is
/// wide enough for it. The cone is where DreamCarve's heights are
/// compared with PureCutCNC's, which reads its cells' centres and can
/// be under the cone: this is what says DreamCarve is not.
#[test]
fn the_golden_models_are_never_cut_into() {
    for (name, step_mm) in [
        ("surface-block-parallel", 0.25),
        ("surface-cone-parallel", 1.0),
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/golden")
            .join(name)
            .join("dreamcarve.dcv");
        let loaded = dc_project::load(&std::fs::read(path).unwrap()).unwrap();
        let project = loaded.project;
        let op = project
            .operations
            .iter()
            .find_map(|op| match op {
                Operation::SurfaceFinish(finish) => Some(finish.clone()),
                _ => None,
            })
            .unwrap();
        let (toolpath, _) = generate(&project, &op).unwrap();
        let surface = Surface::of_finish(&project, &op).unwrap();
        let mesh = surface.mesh.clone().unwrap();
        let tip = *surface.tip();
        let (radius_mm, floor_mm) = (tip.radius_mm(), surface.floor_z_mm());
        let mut under: Vec<(f64, f64, f64)> = vec![(0.0, 0.0, 0.0)];
        for ring in 1..=6 {
            let d = (radius_mm - RIM_SLACK_MM) * f64::from(ring) / 6.0;
            for spoke in 0..16 {
                let a = f64::from(spoke) * std::f64::consts::TAU / 16.0;
                under.push((d * a.cos(), d * a.sin(), tip.height_mm(d).unwrap()));
            }
        }
        let (mut deepest, mut lowest) = (0.0_f64, f64::INFINITY);
        for (a, b, _) in cuts(&toolpath) {
            let steps = (a.xy().distance_to(b.xy()) / step_mm).ceil().max(1.0) as u32;
            for k in 0..=steps {
                let t = f64::from(k) / f64::from(steps);
                let at = Point3::new(
                    a.x + (b.x - a.x) * t,
                    a.y + (b.y - a.y) * t,
                    a.z + (b.z - a.z) * t,
                );
                lowest = lowest.min(at.z);
                for &(dx, dy, up_mm) in &under {
                    let q = Point::new(at.x + dx, at.y + dy);
                    let ground = mesh_top_mm(&mesh, q).map_or(floor_mm, |z| z.max(floor_mm));
                    deepest = deepest.max(ground.min(surface.stock_top_z_mm()) - at.z - up_mm);
                }
            }
        }
        eprintln!("{name}: deepest {deepest:.7} mm into the model, lowest cut {lowest:.4} mm");
        assert!(
            deepest <= NEVER_UNDER_MM,
            "{name}: {deepest} mm into the model"
        );
    }
}

// ── How long a finish takes ─────────────────────────────────────────

/// A relief of `width_mm` × `depth_mm` as a mesh of `step_mm` squares:
/// rolling ground from 1 to 10 mm, its slopes up to about 45°.
fn rolling_relief(width_mm: f64, depth_mm: f64, step_mm: f64) -> TriMesh {
    let (nx, ny) = (
        (width_mm / step_mm).round() as u32,
        (depth_mm / step_mm).round() as u32,
    );
    let height = |x: f64, y: f64| {
        5.5 + 3.0 * (x / 7.0).sin() * (y / 9.0).cos() + 1.5 * (x / 2.9 + y / 3.7).sin()
    };
    let mut positions = Vec::new();
    for j in 0..=ny {
        for i in 0..=nx {
            let (x, y) = (f64::from(i) * step_mm, f64::from(j) * step_mm);
            positions.push(Point3::new(x, y, height(x, y)));
        }
    }
    let mut triangles = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            let a = j * (nx + 1) + i;
            let (b, c, d) = (a + 1, a + nx + 1, a + nx + 2);
            triangles.push([a, b, d]);
            triangles.push([a, d, c]);
        }
    }
    TriMesh::new(positions, triangles).unwrap()
}

/// A diagnostic, not a test: how long the two golden finishes and two
/// reliefs take to generate, and how many moves they make.
#[test]
#[ignore = "a diagnostic: prints how long finishes take to generate"]
fn how_long_a_finish_takes() {
    let timed = |what: &str, project: &Project, op: &SurfaceFinishOp| {
        let started = std::time::Instant::now();
        let (toolpath, warnings) = generate(project, op).unwrap();
        let cutting = toolpath.moves.iter().filter(|m| m.is_cut()).count();
        eprintln!(
            "TIME {what}: {:.2} s, {cutting} cutting moves, warnings {:?}",
            started.elapsed().as_secs_f64(),
            warnings.iter().map(Warning::code).collect::<Vec<_>>()
        );
    };
    for name in ["surface-cone-parallel", "surface-block-parallel"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/golden")
            .join(name)
            .join("dreamcarve.dcv");
        let project = dc_project::load(&std::fs::read(path).unwrap())
            .unwrap()
            .project;
        let op = project
            .operations
            .iter()
            .find_map(|op| match op {
                Operation::SurfaceFinish(finish) => Some(finish.clone()),
                _ => None,
            })
            .unwrap();
        timed(name, &project, &op);
    }
    // The relief test part's size: 150 × 100 mm, a 3.175 mm ball at a
    // scallop of 0.05 mm. Then 300 × 200 mm at a spacing that asks a
    // grid of four million cells.
    for (what, width_mm, depth_mm, scallop_mm, step_over) in [
        (
            "relief 150 x 100, scallop 0.05",
            150.0,
            100.0,
            Some(0.05),
            0.5,
        ),
        (
            "relief 300 x 200, four million cells",
            300.0,
            200.0,
            None,
            0.154,
        ),
    ] {
        let mut project = bare_project(width_mm + 20.0, depth_mm + 20.0, 12.0);
        let mesh = rolling_relief(width_mm, depth_mm, 0.5);
        project.models.push(mesh_model("m1", &mesh));
        place(
            &mut project,
            "r",
            Some("m1"),
            vec![rect(width_mm, depth_mm)],
            Transform::translate(10.0, 10.0),
            Some((1.0, 11.0)),
        );
        let op = SurfaceFinishOp {
            scallop_height_mm: scallop_mm,
            boundary: inside(&["r"], &[]),
            ..finish("r", "t2", step_over)
        };
        timed(what, &project, &op);
    }
}

/// Slice 12, S25: a finish round a model in a recess not much wider
/// than the model keeps off the recess's walls. The Pocket is 2 mm
/// wider than the wedge all round and the ball is 3.175 mm across: with
/// the outline alone the cutter's centre reached a radius past it, and
/// its side 1.17 mm into the wall. Every cutting point is now the
/// cutter's radius inside the walls, and the wedge is still cut.
#[test]
fn a_finish_in_a_tight_recess_stays_off_its_walls() {
    let mut project = crate::surface::tests::wedge_project(Transform::translate(20.0, 30.0));
    add_rect(&mut project, "recess", 18.0, 28.0, 34.0, 24.0);
    project.operations.push(pocket("p1", &["recess"], 12.0));
    let op = finish("w", "t2", 0.4);
    let (toolpath, _) = cut(&project, &op);
    let radius_mm = 1.5875;
    let cut_at = positions(&toolpath);
    assert!(cut_at.len() > 50, "{} cutting points", cut_at.len());
    for p in &cut_at {
        assert!(
            p.x >= 18.0 + radius_mm - 0.006
                && p.x <= 52.0 - radius_mm + 0.006
                && p.y >= 28.0 + radius_mm - 0.006
                && p.y <= 52.0 - radius_mm + 0.006,
            "{p:?} is nearer a wall of the recess than the cutter's radius"
        );
        assert!(p.z >= 8.0 - 1e-9, "{p:?} is below the recess's floor");
    }
    // The wedge's high end is cut to its top.
    assert!(cut_at.iter().any(|p| p.z > 14.5));
}
