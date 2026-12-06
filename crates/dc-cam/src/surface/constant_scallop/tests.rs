// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceConstantScallop.test.ts
//   src/test/surfaceSlopeFixtures.ts (slopeTestMesh, mixedSlopeHeight)

//! Tests of Surface Finish's Constant scallop strategy
//! (`docs/specs/phase-7/design.md`, "Test plan → The other strategies
//! (slices 15–18)"). Each test that is a port names the upstream test
//! it is of; the rest are DreamCarve's own, on the emitted moves (S23
//! to S26), and acceptance 181 through `dc-sim`.
//!
//! Re-derived for Y-up: which way Climb and Conventional go, in
//! `climb_keeps_the_middle_on_the_left`. Every other assertion is on
//! heights and distances. Upstream's fixtures are height fields of a
//! function, a millimetre a facet, cut with a 4 mm ball; here the same
//! fields with the 3.175 mm ball of [`bare_project`], at a stepover of
//! a quarter of it, so the spacing is 0.794 mm.
//!
//! Upstream cases not ported, and why:
//! - "constant scallop preserves legacy motion": a scallop height of 0
//!   is an error here (capability 148), not the stepover's spacing;
//!   what is left, that the step-down changes nothing, is
//!   `the_step_down_changes_nothing`.
//! - "waterline coarse levels use scallop spacing projected through the
//!   steep threshold": a Waterline's, ported in slice 16
//!   (`waterline::tests`).
//! - The two halves of "a spacing the bounded grid cannot represent"
//!   and "an unusable stepover" that look for warnings: both are errors
//!   here, and are tested as errors.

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
use crate::surface::parallel::tests::{
    FOUR_TOOLS, NEVER_UNDER_MM, RIDE_MM, add_rect, cuts, inside as shapes_inside, pocket,
    positions, profile_of, profile_outside, swept, three_shapes,
};
use crate::surface::scallop::spacing_to_scallop_height_mm;
use crate::surface::tests::{
    bare_project, finish_of, mesh_model, place, rect, wedge, wedge_at_20_30, wedge_project,
};
use crate::surface::waterline::tests::{hold_contract, off_the_ground_mm};
use crate::surface::{Tip, surface_finish_cell_mm};
use crate::test_support::assert_safe;
use crate::warning::WarningCode;
use dc_geometry::mesh::shapes;
use dc_geometry::{Region, Transform, TriMesh, assert_approx_eq};
use dc_project::test_support::sample_tab;
use dc_project::{Boundary, Cleanup, FinishStrategy, InstanceId, Operation};

// ── Fixtures ────────────────────────────────────────────────────────

/// The 3.175 mm ball's radius, and the spacing at a stepover of a
/// quarter of it.
const BALL: f64 = 1.5875;
const STEPOVER: f64 = 0.25;
const SPACING: f64 = STEPOVER * 2.0 * BALL;

/// Where a height field's own origin stands on the stock.
const AT: (f64, f64) = (10.0, 10.0);

/// A Constant scallop of instance `target` with `tool`, around the
/// model, its passes `step_over_fraction` of the tool apart.
fn scallop(target: &str, tool: &str, step_over_fraction: f64) -> SurfaceFinishOp {
    SurfaceFinishOp {
        strategy: FinishStrategy::ConstantScallop,
        step_over_fraction: Some(step_over_fraction),
        ..finish_of(&[target], tool)
    }
}

/// The same as a Parallel finish at `angle_deg`.
fn parallel(target: &str, tool: &str, step_over_fraction: f64, angle_deg: f64) -> SurfaceFinishOp {
    SurfaceFinishOp {
        strategy: FinishStrategy::Parallel,
        angle_deg,
        ..scallop(target, tool, step_over_fraction)
    }
}

/// The toolpath of `op` with its warnings and passes, held to
/// [`assert_safe`] and to the safety pass's contract
/// ([`hold_contract`]).
fn cut(project: &Project, op: &SurfaceFinishOp) -> (Toolpath, Vec<Warning>, Vec<Piece>) {
    let (toolpath, warnings, pieces) =
        traced(project, op, &Limits::DEFAULT).unwrap_or_else(|e| panic!("{e}"));
    assert_safe(&toolpath, project, &Operation::SurfaceFinish(op.clone()));
    hold_contract(project, op, &toolpath);
    (toolpath, warnings, pieces)
}

/// Any finish's toolpath, held to [`assert_safe`].
fn any(project: &Project, op: &SurfaceFinishOp) -> Toolpath {
    let (toolpath, _) =
        super::super::generate_surface_finish(project, op).unwrap_or_else(|e| panic!("{e}"));
    assert_safe(&toolpath, project, &Operation::SurfaceFinish(op.clone()));
    toolpath
}

/// The points of `piece` in `toolpath`.
fn points_of(toolpath: &Toolpath, piece: &Piece) -> Vec<Point3> {
    toolpath.moves[piece.first..=piece.last]
        .iter()
        .map(|m| m.to)
        .collect()
}

/// A closed height field of `surface` over `width_mm` × `depth_mm`, a
/// facet a millimetre, with a skirt down to 0 and a bottom (upstream's
/// `slopeTestMesh`), its faces wound outwards.
fn height_field(surface: &dyn Fn(f64, f64) -> f64, width_mm: f64, depth_mm: f64) -> TriMesh {
    let (nx, ny) = (width_mm.round() as u32, depth_mm.round() as u32);
    let at = |i: u32, j: u32| j * (nx + 1) + i;
    let mut positions = Vec::new();
    for j in 0..=ny {
        for i in 0..=nx {
            let (x, y) = (
                f64::from(i) * width_mm / f64::from(nx),
                f64::from(j) * depth_mm / f64::from(ny),
            );
            positions.push(Point3::new(x, y, surface(x, y)));
        }
    }
    let mut triangles = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
    }
    // The rim, counter-clockwise seen from above, and under it a ring at
    // 0.
    let mut rim = Vec::new();
    rim.extend((0..nx).map(|i| at(i, 0)));
    rim.extend((0..ny).map(|j| at(nx, j)));
    rim.extend((1..=nx).rev().map(|i| at(i, ny)));
    rim.extend((1..=ny).rev().map(|j| at(0, j)));
    let base = u32::try_from(positions.len()).unwrap();
    for &i in &rim {
        let p = positions[i as usize];
        positions.push(Point3::new(p.x, p.y, 0.0));
    }
    let n = u32::try_from(rim.len()).unwrap();
    for k in 0..n {
        let next = (k + 1) % n;
        let (top, top_next) = (rim[k as usize], rim[next as usize]);
        triangles.push([top, base + k, base + next]);
        triangles.push([top, base + next, top_next]);
        if k > 0 && k + 1 < n {
            triangles.push([base, base + k + 1, base + k]);
        }
    }
    TriMesh::new(positions, triangles).unwrap()
}

/// `surface` over `width_mm` × `depth_mm` as model `m1`, instance `s`,
/// its origin at [`AT`] on a stock 20 mm larger each way and a
/// millimetre thicker than its top.
fn field_project(surface: &dyn Fn(f64, f64) -> f64, width_mm: f64, depth_mm: f64) -> Project {
    let mesh = height_field(surface, width_mm, depth_mm);
    let top_mm = mesh.bounds().max.z;
    let mut project = bare_project(width_mm + 20.0, depth_mm + 20.0, top_mm + 1.0);
    project.models.push(mesh_model("m1", &mesh));
    place(
        &mut project,
        "s",
        Some("m1"),
        vec![rect(width_mm, depth_mm)],
        Transform::translate(AT.0, AT.1),
        Some((0.0, top_mm)),
    );
    project
}

/// The height of [`height_field`]'s mesh of `surface` at (`x`, `y`) of
/// its own frame, exactly: its facets are the two triangles of each
/// square millimetre, split along the diagonal from its lowest corner;
/// 0 off it.
fn faceted(surface: &dyn Fn(f64, f64) -> f64, x: f64, y: f64, width_mm: f64, depth_mm: f64) -> f64 {
    if !((0.0..=width_mm).contains(&x) && (0.0..=depth_mm).contains(&y)) {
        return 0.0;
    }
    let (i, j) = (x.floor().min(width_mm - 1.0), y.floor().min(depth_mm - 1.0));
    let (u, v) = (x - i, y - j);
    let (a, b, c, d) = (
        surface(i, j),
        surface(i + 1.0, j),
        surface(i + 1.0, j + 1.0),
        surface(i, j + 1.0),
    );
    if u >= v {
        a + (b - a) * u + (c - b) * v
    } else {
        a + (c - d) * u + (d - a) * v
    }
}

/// A plane rising in +Y at `degrees` (upstream's `ramp`).
fn ramp(degrees: f64) -> impl Fn(f64, f64) -> f64 {
    move |_, y| 2.0 + y * degrees.to_radians().tan()
}

/// Upstream's `dome`: an elliptic cap on a 60 × 24 mm field, 2 mm up.
fn dome(x: f64, y: f64) -> f64 {
    let (dx, dy) = ((x - 30.0) / 30.0, (y - 12.0) / 12.0);
    2.0 + 8.0 * (1.0 - dx * dx - dy * dy).max(0.0)
}

/// Upstream's `mixedSlopeHeight`: two 10° shoulders either side of a
/// 45° slope, rising along X.
fn mixed_slope(x: f64, _: f64) -> f64 {
    let ten = 10.0_f64.to_radians().tan();
    2.0 + x.min(20.0) * ten + (x - 20.0).clamp(0.0, 20.0) + (x - 40.0).max(0.0) * ten
}

/// The median separation of adjacent passes in the strip of X from
/// `x_low` to `x_high` of the field's own frame, measured along a plane
/// at `degrees` (upstream's `passSeparation3D`): the passes there run
/// along X, so the gaps between the Y of the moves along X that reach
/// into the strip, through the slope.
fn separation(toolpath: &Toolpath, degrees: f64, x_low: f64, x_high: f64) -> f64 {
    let mut rows: Vec<f64> = cuts(toolpath)
        .into_iter()
        .filter(|(a, b, _)| {
            (a.y - b.y).abs() < 1e-6
                && (a.x - b.x).abs() > 1e-6
                && a.x.max(b.x) >= AT.0 + x_low
                && a.x.min(b.x) <= AT.0 + x_high
        })
        .map(|(a, _, _)| (a.y * 1e6).round() / 1e6)
        .collect();
    rows.sort_by(f64::total_cmp);
    rows.dedup();
    let mut gaps: Vec<f64> = rows
        .windows(2)
        .map(|w| w[1] - w[0])
        .filter(|g| *g > 1e-6)
        .collect();
    assert!(gaps.len() > 4, "too few passes across the strip: {rows:?}");
    gaps.sort_by(f64::total_cmp);
    gaps[gaps.len() / 2] * 1.0_f64.hypot(degrees.to_radians().tan())
}

// ── Ported from finishSurfaceConstantScallop.test.ts ────────────────

/// Port of "pass separation follows the surface, where parallel spacing
/// stretches with slope": on planes at 0°, 30° and 45° the passes are a
/// spacing apart along the plane within 5 %; a Parallel finish's are
/// `spacing / cos θ` apart, at least 1.3 spacings at 45°.
#[test]
fn passes_are_a_spacing_apart_along_the_surface() {
    for degrees in [0.0, 30.0, 45.0] {
        let project = field_project(&ramp(degrees), 60.0, 40.0);
        let (toolpath, _, _) = cut(&project, &scallop("s", "t2", STEPOVER));
        let ours = separation(&toolpath, degrees, 25.0, 35.0);
        eprintln!("constant scallop at {degrees}°: {ours:.4} mm apart along the plane");
        assert!(
            (ours - SPACING).abs() <= SPACING * 0.05,
            "{degrees}°: {ours}"
        );
        let theirs = separation(
            &any(&project, &parallel("s", "t2", STEPOVER, 0.0)),
            degrees,
            25.0,
            35.0,
        );
        let stretch = 1.0 / degrees.to_radians().cos();
        assert!(
            (theirs - SPACING * stretch).abs() <= SPACING * 0.05,
            "parallel at {degrees}°: {theirs}"
        );
        if degrees > 44.0 {
            assert!(theirs >= SPACING * 1.3);
        }
    }
}

/// Port of "scallop height drives emitted parallel and constant-scallop
/// pass spacing": a scallop height that a spacing leaves sets that
/// spacing for both strategies, whatever the stepover says.
#[test]
fn a_scallop_height_sets_the_spacing() {
    let project = field_project(&ramp(0.0), 60.0, 40.0);
    let height_mm = spacing_to_scallop_height_mm(BALL, SPACING).unwrap();
    for strategy in [FinishStrategy::Parallel, FinishStrategy::ConstantScallop] {
        let op = SurfaceFinishOp {
            strategy,
            scallop_height_mm: Some(height_mm),
            ..scallop("s", "t2", 0.45)
        };
        let apart = separation(&any(&project, &op), 0.0, 25.0, 35.0);
        assert!(
            (apart - SPACING).abs() <= SPACING * 0.05,
            "{strategy:?}: {apart}"
        );
    }
}

/// What is left of "constant scallop preserves legacy motion and
/// ignores unused stepdown": the step-down, which a Constant scallop
/// does not read, changes nothing.
#[test]
fn the_step_down_changes_nothing() {
    let project = field_project(&ramp(30.0), 20.0, 15.0);
    let baseline = cut(&project, &scallop("s", "t2", STEPOVER)).0;
    assert!(baseline.moves.len() > 10);
    for step_down_mm in [Some(0.0), Some(-1.0), Some(f64::NAN), Some(100.0)] {
        let op = SurfaceFinishOp {
            step_down_mm,
            ..scallop("s", "t2", STEPOVER)
        };
        assert_eq!(any(&project, &op), baseline, "{step_down_mm:?}");
    }
}

/// Port of "a scallop height at the ball radius refuses without
/// emitting non-finite motion": at the radius, and at 0, the error of
/// capability 148, and no toolpath.
#[test]
fn a_scallop_height_out_of_range_is_refused() {
    let project = field_project(&ramp(0.0), 60.0, 40.0);
    for height_mm in [BALL, 0.0] {
        let op = SurfaceFinishOp {
            scallop_height_mm: Some(height_mm),
            ..scallop("s", "t2", STEPOVER)
        };
        let refused = generate(&project, &op).unwrap_err();
        assert!(
            matches!(refused, CamError::SurfaceScallopOutOfRange { .. }),
            "{refused}"
        );
    }
}

/// Port of "the cutter stays on the cutter-location surface it is
/// lifted onto": on a plane at 45° the ball touches the plane with its
/// tip `R · (sec θ − 1)` above it, and no point of a pass in the
/// interior is below that (upstream allows a tenth of the spacing; here
/// it is the rounding), nor above it by more than [`RIDE_MM`].
#[test]
fn the_cutter_stays_on_the_surface_it_is_lifted_onto() {
    let degrees: f64 = 45.0;
    let plane = ramp(degrees);
    let ideal = |p: Point3| {
        plane(p.x - AT.0, p.y - AT.1) + BALL * (1.0_f64.hypot(degrees.to_radians().tan()) - 1.0)
    };
    let project = field_project(&plane, 60.0, 40.0);
    let (toolpath, _, _) = cut(&project, &scallop("s", "t2", STEPOVER));
    let (mut interior, mut under, mut over) = (0, 0.0_f64, 0.0_f64);
    for (a, b, _) in cuts(&toolpath) {
        for p in [a, b] {
            let (x, y) = (p.x - AT.0, p.y - AT.1);
            if x <= 6.0 || x >= 54.0 || y <= 6.0 || y >= 34.0 {
                continue;
            }
            interior += 1;
            under = under.max(ideal(p) - p.z);
            over = over.max(p.z - ideal(p));
        }
    }
    eprintln!("on the 45° plane: {interior} points, at most {under:.7} under and {over:.4} over");
    assert!(interior > 200, "{interior}");
    assert!(under <= 1e-6, "{under}");
    assert!(over <= RIDE_MM, "{over}");
}

/// Port of "the silhouette itself is machined as the seed pass": the
/// edge of where the cutter may cut is cut, on every side.
#[test]
fn the_domains_edge_is_the_first_pass() {
    let project = field_project(&ramp(30.0), 60.0, 40.0);
    let op = scallop("s", "t2", STEPOVER);
    let (toolpath, _, pieces) = cut(&project, &op);
    let edge = edge_of(&project, &op);
    let (mut low, mut high) = (
        Point::new(f64::INFINITY, f64::INFINITY),
        Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
    );
    for v in edge.iter().flat_map(|r| r.outer().polyline().vertices()) {
        let p = v.point();
        low = Point::new(low.x.min(p.x), low.y.min(p.y));
        high = Point::new(high.x.max(p.x), high.y.max(p.y));
    }
    let points: Vec<Point3> = pieces
        .iter()
        .filter(|p| p.level == 0)
        .flat_map(|p| points_of(&toolpath, p))
        .collect();
    assert!(!points.is_empty());
    for (side, reached) in [
        ("low x", points.iter().any(|p| p.x <= low.x + 0.01)),
        ("high x", points.iter().any(|p| p.x >= high.x - 0.01)),
        ("low y", points.iter().any(|p| p.y <= low.y + 0.01)),
        ("high y", points.iter().any(|p| p.y >= high.y - 0.01)),
    ] {
        assert!(reached, "the edge's pass never reached its {side} side");
    }
}

/// Port of "flat, domed and mixed-slope surfaces all generate, and
/// repeat exactly".
#[test]
fn flat_domed_and_sloped_fields_generate_and_repeat() {
    let flat = |_: f64, _: f64| 5.0;
    let sloped = ramp(30.0);
    for (name, surface) in [
        ("flat", &flat as &dyn Fn(f64, f64) -> f64),
        ("dome", &dome),
        ("ramp", &sloped),
    ] {
        let project = field_project(surface, 60.0, 24.0);
        let op = scallop("s", "t2", STEPOVER);
        let (first, warnings, _) = cut(&project, &op);
        assert!(cuts(&first).len() > 100, "{name}");
        let warnings = crate::surface::tests::but_freed(&warnings);
        assert!(warnings.is_empty(), "{name}: {warnings:?}");
        assert_eq!(generate(&project, &op).unwrap().0, first, "{name}");
    }
}

/// Twice the area the closed passes of `toolpath` go round, in plan.
fn wound(toolpath: &Toolpath, pieces: &[Piece]) -> f64 {
    pieces
        .iter()
        .filter(|p| p.closed)
        .map(|p| {
            let points = points_of(toolpath, p);
            points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .map(|(a, b)| a.x * b.y - b.x * a.y)
                .sum::<f64>()
        })
        .sum()
}

/// Port of "climb and conventional wind the same contours in opposite
/// directions", on the closed passes, which are the same curves either
/// way.
#[test]
fn climb_and_conventional_go_round_opposite_ways() {
    let project = field_project(&dome, 60.0, 24.0);
    let with = |direction| {
        let op = SurfaceFinishOp {
            direction,
            ..scallop("s", "t2", STEPOVER)
        };
        let (toolpath, _, pieces) = cut(&project, &op);
        wound(&toolpath, &pieces)
    };
    let (conventional, climb) = (
        with(FinishDirection::Conventional),
        with(FinishDirection::Climb),
    );
    assert!(conventional.abs() > 1.0);
    assert!(
        (conventional + climb).abs() <= conventional.abs() * 1e-3,
        "{conventional} {climb}"
    );
}

/// Y-up, from the spindle's turn (the module's notes): Climb keeps the
/// side of a pass farther from the domain's edge on its left, so on a
/// dome every closed pass goes round counter-clockwise; Conventional
/// clockwise.
#[test]
fn climb_keeps_the_middle_on_the_left() {
    let project = field_project(&dome, 60.0, 24.0);
    for (direction, ccw) in [
        (FinishDirection::Climb, true),
        (FinishDirection::Conventional, false),
    ] {
        let op = SurfaceFinishOp {
            direction,
            ..scallop("s", "t2", STEPOVER)
        };
        let (toolpath, _, pieces) = cut(&project, &op);
        let closed: Vec<&Piece> = pieces.iter().filter(|p| p.closed).collect();
        assert!(closed.len() > 5);
        for piece in closed {
            let area = wound(&toolpath, std::slice::from_ref(piece));
            assert_eq!(area > 0.0, ccw, "{direction:?}, level {}", piece.level);
        }
    }
}

/// Port of "axial stock to leave raises every cut by exactly what was
/// asked for". DreamCarve's one leave also widens *Around the model*, so
/// the case cuts the whole stock, whose domain the leave does not move.
#[test]
fn the_leave_raises_every_cut_by_exactly_itself() {
    let project = field_project(&dome, 60.0, 24.0);
    let with = |leave_mm| {
        let op = SurfaceFinishOp {
            leave_mm,
            boundary: Boundary::WholeStock,
            ..scallop("s", "t2", STEPOVER)
        };
        cut(&project, &op).0
    };
    let (base, raised) = (with(0.0), with(0.5));
    let (base, raised) = (positions(&base), positions(&raised));
    assert_eq!(base.len(), raised.len(), "leaving stock changed the passes");
    let safe_z_mm = project.stock.thickness_mm.unwrap() + 5.0;
    for (a, b) in base.iter().zip(&raised) {
        if a.z >= safe_z_mm - 1e-9 {
            // A retract or a rapid at safe Z: not a cut.
            continue;
        }
        assert!(
            (a.x - b.x).abs() <= 1e-6 && (a.y - b.y).abs() <= 1e-6,
            "{a:?} {b:?}"
        );
        assert!((b.z - a.z - 0.5).abs() <= 1e-6, "{a:?} {b:?}");
    }
}

/// Port of "a spacing the bounded grid cannot represent refuses instead
/// of cutting coarsely": a spacing under the finest cell, and one under
/// the cell a very large area must be sampled at, are the error of
/// capability 148, with both numbers, before any work.
#[test]
fn a_spacing_finer_than_the_cell_is_refused() {
    let project = field_project(&dome, 60.0, 24.0);
    let refused = generate(&project, &scallop("s", "t2", 0.0002)).unwrap_err();
    assert!(
        matches!(refused, CamError::ScallopSpacingTooFine { spacing_mm, cell_mm, .. }
            if spacing_mm < cell_mm && cell_mm >= MIN_SURFACE_CELL_MM),
        "{refused}"
    );
    // 3 m square of stock: four million cells are 1.5 mm, coarser than
    // the 0.794 mm spacing.
    let mut large = field_project(&dome, 60.0, 24.0);
    large.stock.width_mm = 3000.0;
    large.stock.height_mm = 3000.0;
    let op = SurfaceFinishOp {
        boundary: Boundary::WholeStock,
        ..scallop("s", "t2", STEPOVER)
    };
    let refused = generate(&large, &op).unwrap_err();
    assert!(
        matches!(refused, CamError::ScallopSpacingTooFine { spacing_mm, cell_mm, .. }
            if (spacing_mm - SPACING).abs() < 1e-9 && cell_mm > 1.0),
        "{refused}"
    );
    assert!(refused.to_string().contains("0.7937 mm"), "{refused}");
    // The cell the safety pass reads is the generator's.
    assert_approx_eq!(
        surface_finish_cell_mm(&project, &scallop("s", "t2", STEPOVER)).unwrap(),
        (BALL / 8.0).min(SPACING / 2.0),
        1e-12
    );
}

/// Port of "an unusable stepover is rejected the way the other 3D
/// strategies reject one".
#[test]
fn an_unusable_stepover_is_refused() {
    let project = field_project(&dome, 60.0, 24.0);
    for step_over in [0.0, -0.25, f64::NAN] {
        let refused = generate(&project, &scallop("s", "t2", step_over)).unwrap_err();
        assert!(
            matches!(refused, CamError::InvalidStepOver { .. }),
            "{step_over}: {refused}"
        );
    }
}

/// Port of "contours are linked at depth instead of retracting, and no
/// link cuts into the surface": on the dome most passes are joined by a
/// link that stays down, few lift, and no move, link or pass, is under
/// the dome.
#[test]
fn passes_are_linked_down_and_no_link_cuts_in() {
    let project = field_project(&dome, 60.0, 24.0);
    let op = scallop("s", "t2", STEPOVER);
    let (toolpath, _, pieces) = cut(&project, &op);
    let safe_z_mm = project.stock.thickness_mm.unwrap() + op.safe_z_mm;
    let mut links = 0;
    for pair in pieces.windows(2) {
        let between = &toolpath.moves[pair[0].last + 1..=pair[1].first];
        if between.iter().all(|m| m.is_cut()) {
            links += 1;
        }
    }
    let retracts = toolpath
        .moves
        .windows(2)
        .filter(|w| w[1].is_rapid() && w[1].to.z >= safe_z_mm - 1e-9 && w[0].to.z < safe_z_mm)
        .count();
    eprintln!(
        "dome: {} passes, {links} linked down, {retracts} retracts",
        pieces.len()
    );
    assert!(links >= 10, "{links}");
    assert!(retracts <= 6, "{retracts}");
    let found = swept(&toolpath, &Tip::Ball { radius_mm: BALL }, &|q| {
        faceted(&dome, q.x - AT.0, q.y - AT.1, 60.0, 24.0)
    });
    assert!(found.deepest_mm <= NEVER_UNDER_MM, "{found:?}");
}

/// Port of "a link the budget would allow is still refused when it
/// leaves the machinable domain": with the slope range 0° to 30° on two
/// shoulders either side of a 45° slope 20 mm wide, and a link reach of
/// 38 mm, no move that crosses the slope cuts: each is a rapid at safe
/// Z.
#[test]
fn a_link_does_not_cross_what_the_slope_range_leaves_out() {
    let project = field_project(&mixed_slope, 60.0, 24.0);
    let op = SurfaceFinishOp {
        slope_min_deg: Some(0.0),
        slope_max_deg: Some(30.0),
        ..scallop("s", "t2", 1.0)
    };
    const { assert!(2.0 * BALL * LINK_REACH_IN_SPACINGS > 20.0) };
    let (toolpath, _, _) = cut(&project, &op);
    let safe_z_mm = project.stock.thickness_mm.unwrap() + op.safe_z_mm;
    let mut crossings = 0;
    for w in toolpath.moves.windows(2) {
        let (a, b) = (w[0].to, w[1].to);
        if a.x.min(b.x) < AT.0 + 20.0 && a.x.max(b.x) > AT.0 + 39.5 {
            crossings += 1;
            assert!(w[1].is_rapid(), "a cut crosses the slope: {a:?} to {b:?}");
            assert_approx_eq!(b.z, safe_z_mm, 1e-9);
        }
    }
    assert!(crossings > 0);
}

// ── DreamCarve's own ────────────────────────────────────────────────

/// S24 and acceptance 178 for Constant scallop: on the dome, the cone
/// and the wedge, with each of the four cutters, no point of the
/// cutter's true shape is under the shape's closed form anywhere along
/// any move, and on every pass the cutter is within [`RIDE_MM`] of the
/// shape along its normal. Prints the table.
#[test]
fn the_cutter_never_enters_an_exact_shape() {
    let mut failed: Vec<String> = Vec::new();
    for stood in three_shapes() {
        for (name, tool, step_over) in FOUR_TOOLS {
            let op = scallop("s", tool, step_over);
            let (toolpath, warnings, pieces) = cut(&stood.project, &op);
            assert!(warnings.is_empty(), "{warnings:?}");
            let surface = Surface::of_finish(&stood.project, &op).unwrap();
            let tip = *surface.tip();
            let floor_mm = surface.floor_z_mm();
            let ground = |q: Point| stood.top_mm(q).map_or(floor_mm, |z| z.max(floor_mm));
            let found = swept(&toolpath, &tip, &ground);
            if found.deepest_mm > NEVER_UNDER_MM {
                failed.push(format!(
                    "{} with the {name}: {:.7} mm into the shape at {:?}",
                    stood.shape.name(),
                    found.deepest_mm,
                    found.at
                ));
            }
            let profile = profile_of(&tip);
            let mut off_mm = 0.0_f64;
            for piece in &pieces {
                let points = points_of(&toolpath, piece);
                let mut last = Point::new(f64::INFINITY, f64::INFINITY);
                for w in points.windows(2) {
                    let steps = (w[0].xy().distance_to(w[1].xy()) / 0.3).ceil().max(1.0) as u32;
                    for k in 0..=steps {
                        let t = f64::from(k) / f64::from(steps);
                        let at = Point3::new(
                            w[0].x + (w[1].x - w[0].x) * t,
                            w[0].y + (w[1].y - w[0].y) * t,
                            w[0].z + (w[1].z - w[0].z) * t,
                        );
                        if at.xy().distance_to(last) < 0.6 {
                            continue;
                        }
                        last = at.xy();
                        off_mm = off_mm.max(off_the_ground_mm(&tip, &profile, at, &ground));
                    }
                }
            }
            if off_mm > RIDE_MM {
                failed.push(format!(
                    "{} with the {name}: a pass {off_mm:.4} mm off the shape",
                    stood.shape.name()
                ));
            }
            eprintln!(
                "S24 TABLE {} {name}: deepest {:.7}, off the shape {off_mm:.3}",
                stood.shape.name(),
                found.deepest_mm
            );
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// S23: with the model inside the stock, above it and reaching through
/// it, no cutting point is below the stock's bottom or the floor; and in
/// a Pocket's recess none is below the Pocket's floor nor nearer its
/// walls than the cutter's radius, and a pass that would stand on the
/// recess's floor beside the model breaks.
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
            let op = scallop("w", tool, step_over);
            let (toolpath, warnings, pieces) = cut(&project, &op);
            assert_eq!(
                warnings
                    .iter()
                    .any(|w| w.code() == WarningCode::SurfaceBelowStock),
                warned,
                "{name}: {warnings:?}"
            );
            assert!(pieces.len() > 5, "{name} {tool}: nothing cut");
            for (a, b, _) in cuts(&toolpath) {
                assert!(
                    a.z.min(b.z) >= floor_mm - 1e-9,
                    "{name} {tool}: {a:?} {b:?}"
                );
            }
        }
    }

    let mut project = wedge_project(Transform::translate(20.0, 30.0));
    add_rect(&mut project, "recess", 18.0, 28.0, 34.0, 24.0);
    project.operations.push(pocket("p1", &["recess"], 12.0));
    for (name, tool, step_over) in FOUR_TOOLS {
        let op = scallop("w", tool, step_over);
        let Ok((toolpath, _, _)) = traced(&project, &op, &Limits::DEFAULT) else {
            // The 6.35 mm cutters have no room in a recess 2 mm wider
            // than the model.
            assert!(tool != "t2", "{name}");
            continue;
        };
        hold_contract(&project, &op, &toolpath);
        let radius_mm = Surface::of_finish(&project, &op).unwrap().tip().radius_mm();
        for p in positions(&toolpath) {
            if p.z >= 20.0 {
                continue;
            }
            assert!(
                p.z >= 8.0 - 1e-9,
                "{name}: {p:?} is below the recess's floor"
            );
            assert!(
                p.x >= 18.0 + radius_mm - 0.006
                    && p.x <= 52.0 - radius_mm + 0.006
                    && p.y >= 28.0 + radius_mm - 0.006
                    && p.y <= 52.0 - radius_mm + 0.006,
                "{name}: {p:?} is nearer a wall of the recess than the cutter's radius"
            );
        }
    }
}

/// S25 and acceptance 186: with a shape to keep out of beside the
/// wedge's slope, inside a shape to cut within, no point of the
/// cutter's body is in the shape's column or outside the shape it cuts
/// within on any move, for each of the four cutters, and a pass breaks
/// there and is not lifted over; a model the operation does not name is
/// kept out of by its outline.
#[test]
fn the_cutters_body_stays_out_of_kept_material() {
    let mut project = wedge_at_20_30();
    add_rect(&mut project, "field", 14.0, 24.0, 44.0, 32.0);
    add_rect(&mut project, "keep", 30.0, 44.0, 8.0, 10.0);
    for (name, tool, step_over) in FOUR_TOOLS {
        let op = SurfaceFinishOp {
            boundary: shapes_inside(&["field"], &["keep"]),
            ..scallop("w", tool, step_over)
        };
        let (toolpath, _, pieces) = cut(&project, &op);
        let radius_mm = Surface::of_finish(&project, &op).unwrap().tip().radius_mm();
        let mut nearest_mm = f64::INFINITY;
        for at in positions(&toolpath) {
            if at.z >= 20.0 {
                continue;
            }
            let dx = (30.0 - at.x).max(at.x - 38.0).max(0.0);
            let dy = (44.0 - at.y).max(at.y - 54.0).max(0.0);
            nearest_mm = nearest_mm.min(dx.hypot(dy));
            assert!(
                at.x >= 14.0 + radius_mm - 0.01
                    && at.x <= 58.0 - radius_mm + 0.01
                    && at.y >= 24.0 + radius_mm - 0.01
                    && at.y <= 56.0 - radius_mm + 0.01,
                "{name}: {at:?} is outside the field"
            );
        }
        assert!(nearest_mm >= radius_mm - 0.01, "{name}: {nearest_mm}");
        assert!(
            nearest_mm <= radius_mm + 0.5,
            "{name}: nothing near the shape"
        );
        // The passes go round the shape: the field is of where the
        // cutter may cut, and is never lifted over the shape.
        let highest = pieces
            .iter()
            .flat_map(|p| points_of(&toolpath, p))
            .map(|p| p.z)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(highest <= 15.0 + radius_mm + 1e-6, "{name}: {highest}");
    }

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
        let op = scallop("w", tool, step_over);
        let (toolpath, _, _) = cut(&project, &op);
        let radius_mm = Surface::of_finish(&project, &op).unwrap().tip().radius_mm();
        let mut nearest_mm = f64::INFINITY;
        for at in positions(&toolpath) {
            if at.z >= 20.0 {
                continue;
            }
            let dx = (20.0 - at.x).max(at.x - 50.0).max(0.0);
            let dy = (54.0 - at.y).max(at.y - 74.0).max(0.0);
            nearest_mm = nearest_mm.min(dx.hypot(dy));
        }
        assert!(nearest_mm >= radius_mm - 0.01, "{name}: {nearest_mm}");
    }
}

/// A tab of an enabled Profile, its top at 9 mm, on the wedge's low
/// edge: inside its footprint no cutting point is below its top, and
/// the passes still cross it: they ride over.
#[test]
fn a_tab_is_ridden_over() {
    let mut project = wedge_at_20_30();
    project.operations.push(profile_outside(&["w"]));
    let op = scallop("w", "t2", 0.5);
    let (plain, _, _) = cut(&project, &op);
    let mut tab = sample_tab("tab1", 15.0, 0.0);
    tab.instance = InstanceId::new("w");
    tab.height_mm = 9.0;
    project.tabs.push(tab);
    let surface = Surface::of_finish(&project, &op).unwrap();
    let in_footprint = |p: Point| surface.floor_at(p) > 8.0;
    let (toolpath, _, _) = cut(&project, &op);
    let mut over_the_tab = 0;
    for at in positions(&toolpath) {
        if in_footprint(at.xy()) {
            over_the_tab += 1;
            assert!(at.z >= 9.0 - 1e-9, "a cut into the tab: {at:?}");
        }
    }
    assert!(over_the_tab > 20, "{over_the_tab}");
    assert!(
        positions(&plain)
            .iter()
            .any(|at| in_footprint(at.xy()) && at.z < 8.0)
    );
}

/// S26: every move that goes down is fed so it falls no faster than the
/// plunge rate ([`hold_contract`] holds each to `descent_feed_mm_min`),
/// some are slowed, and the toolpath ends at safe Z.
#[test]
fn every_descent_is_fed_as_a_plunge() {
    let plunge = 300.0;
    for stood in three_shapes() {
        for (name, tool, step_over) in FOUR_TOOLS {
            let (toolpath, _, _) = cut(&stood.project, &scallop("s", tool, step_over));
            let mut slowed = 0;
            for (a, b, fed) in cuts(&toolpath) {
                let fall_mm = a.z - b.z;
                if fall_mm > 0.0 {
                    let length_mm = a.xy().distance_to(b.xy()).hypot(fall_mm);
                    assert!(fed * fall_mm / length_mm <= plunge * (1.0 + 1e-9), "{name}");
                    if fed < 1000.0 - 1e-6 {
                        slowed += 1;
                    }
                }
            }
            assert!(slowed > 0, "{name}: no descent is slowed");
            assert!(toolpath.moves.last().unwrap().is_rapid());
            assert_approx_eq!(toolpath.moves.last().unwrap().to.z, 29.0, 1e-9);
        }
    }
}

/// A slope-limited Constant scallop (capability 144): on the dome with
/// the ball, 0° to 30° and 30° to 90° each cut only where the range
/// lets them, both cut, and a range no surface is in warns and cuts
/// nothing.
#[test]
fn a_slope_range_limits_the_passes() {
    let stood = &three_shapes()[0];
    for (from, to) in [(0.0, 30.0), (30.0, 90.0)] {
        let op = SurfaceFinishOp {
            slope_min_deg: Some(from),
            slope_max_deg: Some(to),
            ..scallop("s", "t2", 0.5)
        };
        let (toolpath, warnings, pieces) = cut(&stood.project, &op);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(pieces.len() > 3, "{from}–{to}");
        let surface = Surface::of_finish(&stood.project, &op).unwrap();
        let cell_mm = surface_finish_cell_mm(&stood.project, &op).unwrap();
        let slope = surface.slope_domain(&op, cell_mm).unwrap().unwrap();
        for at in positions(&toolpath) {
            if at.z >= 29.0 - 1e-9 {
                continue;
            }
            assert!(slope.holds(at.xy(), 0.006), "{from}–{to}: {at:?}");
        }
    }
    let op = SurfaceFinishOp {
        slope_min_deg: Some(89.5),
        ..scallop("s", "t2", 0.5)
    };
    let (toolpath, warnings, _) = generate_inner(&stood.project, &op);
    assert!(toolpath.moves.is_empty());
    assert!(
        warnings
            .iter()
            .any(|w| w.code() == WarningCode::SurfaceSlopeEmpty)
    );
}

fn generate_inner(project: &Project, op: &SurfaceFinishOp) -> (Toolpath, Vec<Warning>, Vec<Piece>) {
    traced(project, op, &Limits::DEFAULT).unwrap_or_else(|e| panic!("{e}"))
}

/// What a Constant scallop does not do is refused: both ways (its
/// passes have one sense). A cleanup is not refused.
#[test]
fn what_a_constant_scallop_cannot_do_is_refused() {
    let project = wedge_at_20_30();
    let both = SurfaceFinishOp {
        direction: FinishDirection::BothWays,
        ..scallop("w", "t2", 0.5)
    };
    let refused = generate(&project, &both).unwrap_err();
    assert!(
        matches!(refused, CamError::SurfaceScallopDirection { .. }),
        "{refused}"
    );
    assert!(refused.to_string().contains("conventional or climb"));
    let cleanup = SurfaceFinishOp {
        cleanup: Some(Cleanup {
            walls: true,
            floors: false,
        }),
        ..scallop("w", "t2", 0.5)
    };
    // The cleanup is built (slice 18), and cut before the passes by
    // `cleanup`: this module does not refuse it.
    generate(&project, &cleanup).unwrap_or_else(|e| panic!("{e}"));
}

/// The work is bounded, each limit by a [`CamError::SurfaceTooFine`]
/// that names it, before it is spent: the field's cells, its curves,
/// their points, the heights along the passes and the moves.
#[test]
fn too_much_work_is_refused() {
    let project = wedge_at_20_30();
    let op = scallop("w", "t2", 0.5);
    let (toolpath, _, _) = cut(&project, &op);
    for (what, limits) in [
        (
            "distance field cells",
            Limits {
                field_cells: 100,
                ..Limits::DEFAULT
            },
        ),
        (
            "contours",
            Limits {
                contours: 3,
                ..Limits::DEFAULT
            },
        ),
        (
            "contour points",
            Limits {
                contour_points: 50,
                ..Limits::DEFAULT
            },
        ),
        (
            "heights along its passes",
            Limits {
                heights: 100,
                ..Limits::DEFAULT
            },
        ),
        (
            "toolpath points",
            Limits {
                points: 20,
                ..Limits::DEFAULT
            },
        ),
    ] {
        let refused = traced(&project, &op, &limits).unwrap_err();
        assert!(
            matches!(&refused, CamError::SurfaceTooFine { what: w, .. } if *w == what),
            "{what}: {refused}"
        );
    }
    assert!(toolpath.moves.len() > 20);
}

/// A tapered ball nose with a scallop height inside its ball is spaced
/// by it; an end mill's scallop height is not used and says so.
#[test]
fn a_scallop_height_the_tool_cannot_use_is_warned_of() {
    let project = wedge_at_20_30();
    let op = SurfaceFinishOp {
        scallop_height_mm: Some(0.05),
        ..scallop("w", "t1", 0.4)
    };
    let (_, warnings, _) = cut(&project, &op);
    assert!(
        warnings
            .iter()
            .any(|w| w.code() == WarningCode::SurfaceScallopNotUsed)
    );
}

// ── Acceptance 181, through dc-sim ──────────────────────────────────

/// The ridges left on `region` of the shape, inside `bounds`, mm,
/// measured along its normal: the stock simulated (by `dc-sim`, through
/// the crate's test heightfield, the one module that may name it) after
/// the moves of
/// `toolpath` that come near `bounds` with a ball of `radius_mm`, in
/// cells of 0.02 mm over `bounds` alone, less the shape's own height,
/// times the cosine of its slope there; the crests less the troughs, as
/// the 95th and the 5th of a hundred of the cells whose middle `region`
/// takes. The troughs are not on the shape: a finish's cutter stands
/// off a slope by what its fine cells may overstate it (up to 0.05 mm
/// along the normal at 60°), the same under crest and trough.
fn ridges_mm(
    toolpath: &Toolpath,
    radius_mm: f64,
    bounds: dc_geometry::Rect,
    top_mm: &dyn Fn(Point) -> Option<f64>,
    region: &dyn Fn(Point) -> bool,
) -> f64 {
    // A board over `bounds` and the cutter's reach round them.
    let reach_mm = radius_mm + 0.1;
    let board = dc_geometry::Rect {
        min: Point::new(bounds.min.x - reach_mm, bounds.min.y - reach_mm),
        max: Point::new(bounds.max.x + reach_mm, bounds.max.y + reach_mm),
    };
    let near: Vec<(Point3, Point3)> = cuts(toolpath)
        .into_iter()
        .filter(|(a, b, _)| {
            a.x.max(b.x) >= board.min.x
                && a.x.min(b.x) <= board.max.x
                && a.y.max(b.y) >= board.min.y
                && a.y.min(b.y) <= board.max.y
        })
        .map(|(a, b, _)| (a, b))
        .collect();
    let mut left: Vec<f64> = Vec::new();
    for (p, z) in crate::heightfield::ball_cut_mm(&near, radius_mm, board, 0.02, 100.0) {
        if !region(p) {
            continue;
        }
        let Some(top) = top_mm(p) else {
            continue;
        };
        let e = 0.01;
        let slope = |dx: f64, dy: f64| {
            let (Some(a), Some(b)) = (
                top_mm(Point::new(p.x + dx, p.y + dy)),
                top_mm(Point::new(p.x - dx, p.y - dy)),
            ) else {
                return 0.0;
            };
            (a - b) / (2.0 * e)
        };
        let gradient = slope(e, 0.0).hypot(slope(0.0, e));
        left.push((z - top) / gradient.hypot(1.0));
    }
    assert!(left.len() > 1000, "{} cells", left.len());
    left.sort_by(f64::total_cmp);
    let (trough, crest) = (left[left.len() * 5 / 100], left[left.len() * 95 / 100]);
    eprintln!("  troughs {trough:.4}, crests {crest:.4} mm off the shape");
    crest - trough
}

/// Acceptance 181 (capability 144): on the wedge and the hemisphere a
/// Constant scallop's simulated ridges are as high on the steep part as
/// on the shallow part within 20 %, where a Parallel finish's differ by
/// more than twice. A ball of 3.175 mm at a scallop height of 0.03 mm.
/// The wedge rises 60° (20 mm over 11.55 mm): a Parallel finish's ridge
/// grows with the square of its stretch, `1 / cos θ`, so no slope under
/// 45° can show "more than twice"; its passes run along the slope's
/// level lines, across it. The shallow part of the wedge is the flat in
/// front of it, its steep part the middle of its slope; of the
/// hemisphere, its crown from 2 to 5 mm out (10° to 25°), and its steep
/// part the band from 55° to 65° where it climbs across a Parallel
/// finish's passes, within 20° of the Y axis.
#[test]
fn scallops_are_even_on_steep_and_shallow() {
    let height_mm = 0.03;
    let mut table = Vec::new();
    // The wedge: 11.55 mm along X rising 20 mm, 50 mm wide, at (40, 20)
    // on a 65 × 90 stock, cut within a rectangle round it: on the slope
    // and the flat in front of it the field's nearest edge is the
    // rectangle's left, so the passes there run along Y.
    let rise = 20.0;
    let run = rise / 60.0_f64.to_radians().tan();
    let wedge_shape = shapes::wedge(run, 50.0, rise);
    let mut project = bare_project(65.0, 90.0, 22.0);
    project.models.push(mesh_model("m1", wedge_shape.mesh()));
    place(
        &mut project,
        "w",
        Some("m1"),
        vec![rect(run, 50.0)],
        Transform::translate(40.0, 20.0),
        Some((0.0, rise)),
    );
    add_rect(&mut project, "field", 20.0, 12.0, 42.0, 66.0);
    let wedge_top = |p: Point| {
        let (x, y) = (p.x - 40.0, p.y - 20.0);
        if (0.0..=50.0).contains(&y) && (0.0..run).contains(&x) {
            Some(x / run * rise)
        } else {
            Some(0.0)
        }
    };
    let box_of = |x0: f64, y0: f64, x1: f64, y1: f64| dc_geometry::Rect {
        min: Point::new(x0, y0),
        max: Point::new(x1, y1),
    };
    // The middle of the slope, and the flat in front of it.
    let steep_wedge = box_of(40.0 + 2.5, 35.0, 40.0 + 7.0, 55.0);
    let shallow_wedge = box_of(25.0, 35.0, 35.0, 55.0);
    let in_box = |b: dc_geometry::Rect| {
        move |p: Point| p.x >= b.min.x && p.x < b.max.x && p.y >= b.min.y && p.y < b.max.y
    };
    // The hemisphere: radius 12 at (25, 25) on a 50 × 50 stock.
    let dome_shape = shapes::hemisphere(12.0, 96, 24);
    let mut dome_project = bare_project(50.0, 50.0, 13.0);
    dome_project
        .models
        .push(mesh_model("m1", dome_shape.mesh()));
    place(
        &mut dome_project,
        "w",
        Some("m1"),
        vec![crate::surface::tests::hull(dome_shape.mesh())],
        Transform::translate(25.0, 25.0),
        Some((0.0, 12.0)),
    );
    let dome_top = |p: Point| {
        dome_shape
            .top_mm(Point::new(p.x - 25.0, p.y - 25.0))
            .or(Some(0.0))
    };
    // The band from 55° to 65°, where it climbs across a Parallel
    // finish's passes along X: within 20° of the Y axis, on its far
    // side. The crown from 2 to 5 mm out.
    let (r_low, r_high) = (
        12.0 * 55.0_f64.to_radians().sin(),
        12.0 * 65.0_f64.to_radians().sin(),
    );
    let steep_dome_at = move |p: Point| {
        let (dx, dy) = (p.x - 25.0, p.y - 25.0);
        (r_low..r_high).contains(&dx.hypot(dy))
            && dy > 0.0
            && dx.abs() <= dy * 20.0_f64.to_radians().tan()
    };
    let shallow_dome_at = |p: Point| (2.0..5.0).contains(&(p.x - 25.0).hypot(p.y - 25.0));
    let steep_dome = box_of(
        25.0 - r_high * 0.5,
        25.0 + r_low * 20.0_f64.to_radians().cos(),
        25.0 + r_high * 0.5,
        25.0 + r_high,
    );
    let shallow_dome = box_of(20.0, 20.0, 30.0, 30.0);
    let (steep_w, shallow_w) = (in_box(steep_wedge), in_box(shallow_wedge));

    type Case<'a> = (
        &'a str,
        &'a Project,
        Boundary,
        f64,
        &'a dyn Fn(Point) -> Option<f64>,
        (dc_geometry::Rect, &'a dyn Fn(Point) -> bool),
        (dc_geometry::Rect, &'a dyn Fn(Point) -> bool),
    );
    let cases: [Case<'_>; 2] = [
        (
            "wedge",
            &project,
            shapes_inside(&["field"], &[]),
            90.0,
            &wedge_top,
            (steep_wedge, &steep_w),
            (shallow_wedge, &shallow_w),
        ),
        (
            "hemisphere",
            &dome_project,
            Boundary::AroundModel,
            0.0,
            &dome_top,
            (steep_dome, &steep_dome_at),
            (shallow_dome, &shallow_dome_at),
        ),
    ];
    for (name, project, boundary, angle_deg, top, steep, shallow) in cases {
        for strategy in [FinishStrategy::ConstantScallop, FinishStrategy::Parallel] {
            let op = SurfaceFinishOp {
                strategy,
                angle_deg,
                boundary: boundary.clone(),
                scallop_height_mm: Some(height_mm),
                ..scallop("w", "t2", 0.5)
            };
            let toolpath = any(project, &op);
            let (on_steep, on_shallow) = (
                ridges_mm(&toolpath, BALL, steep.0, top, steep.1),
                ridges_mm(&toolpath, BALL, shallow.0, top, shallow.1),
            );
            table.push(format!(
                "{name} {strategy:?}: steep {on_steep:.4} mm, shallow {on_shallow:.4} mm, ratio {:.2}",
                on_steep / on_shallow
            ));
            let ratio = on_steep.max(on_shallow) / on_steep.min(on_shallow);
            match strategy {
                FinishStrategy::ConstantScallop => {
                    assert!(ratio <= 1.2, "{}", table.join("\n"));
                }
                _ => assert!(on_steep > 2.0 * on_shallow, "{}", table.join("\n")),
            }
        }
    }
    eprintln!("ACCEPTANCE 181\n{}", table.join("\n"));
}

/// The cell the edge's pass is cut in: [`Surface::domain`] on the stock.
fn edge_of(project: &Project, op: &SurfaceFinishOp) -> Vec<Region> {
    let surface = Surface::of_finish(project, op).unwrap();
    let radius_mm = surface.tip().radius_mm();
    let on_stock_area = boundary::inset(&boundary::stock_area(project), radius_mm);
    intersection(
        surface.domain(),
        &on_stock_area,
        boundary::BOUNDARY_TOLERANCE_MM,
    )
}

// ── Slice 21: the size of a program ─────────────────────────────────

/// A field's curve crosses a cell every few hundredths of a millimetre:
/// what is in line within [`CURVE_TOLERANCE_MM`] is one chord, every
/// point left out is within the tolerance of what is kept, and a corner
/// is kept.
#[test]
fn a_curves_points_in_line_are_one_chord() {
    // A square's sides, a point every 0.03 mm, each 0.0009 mm to one
    // side or the other of the side by turns.
    let mut square: Vec<Point> = Vec::new();
    let corners = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
    for (k, &(x0, y0)) in corners.iter().enumerate() {
        let (x1, y1) = corners[(k + 1) % 4];
        for step in 0..333 {
            let t = f64::from(step) / 333.0;
            let off = if step % 2 == 0 { 0.0009 } else { -0.0009 };
            let (dx, dy) = ((x1 - x0) / 10.0, (y1 - y0) / 10.0);
            square.push(Point::new(
                x0 + (x1 - x0) * t - dy * off,
                y0 + (y1 - y0) * t + dx * off,
            ));
        }
    }
    let kept = simplified(&square, true, CURVE_TOLERANCE_MM);
    assert!(kept.len() <= 8, "{} points kept", kept.len());
    for corner in corners {
        assert!(
            kept.iter()
                .any(|p| p.distance_to(Point::new(corner.0, corner.1)) < 0.01),
            "{corner:?}"
        );
    }
    let ring: Vec<Point> = kept.iter().chain(kept.first()).copied().collect();
    for p in &square {
        let nearest = ring
            .windows(2)
            .map(|w| distance_to_chord(w[0], w[1], *p))
            .fold(f64::INFINITY, f64::min);
        assert!(nearest <= CURVE_TOLERANCE_MM + 1e-12, "{p:?}: {nearest}");
    }
    // An open curve keeps both its ends; a curve out of line by more
    // than the tolerance keeps its bend.
    let bent = [
        Point::new(0.0, 0.0),
        Point::new(1.0, 0.0),
        Point::new(2.0, 0.003),
        Point::new(3.0, 0.0),
    ];
    assert_eq!(
        simplified(&bent, false, CURVE_TOLERANCE_MM),
        vec![bent[0], bent[2], bent[3]]
    );
    assert_eq!(simplified(&bent[..2], false, CURVE_TOLERANCE_MM), bent[..2]);
    // So small a ring is kept as it is.
    let small = [
        Point::new(0.0, 0.0),
        Point::new(0.001, 0.0),
        Point::new(0.0, 0.001),
    ];
    assert_eq!(simplified(&small, true, CURVE_TOLERANCE_MM), small);
}

/// On a dome, the passes are fewer moves than the field's points, which
/// were one a point before slice 21 (18,141 moves, 0.145 mm each; now
/// 10,235, 0.257 mm), and every one is still held to the surface.
#[test]
fn a_domes_passes_are_chords_of_its_curves() {
    let project = field_project(&dome, 60.0, 24.0);
    let op = scallop("s", "t2", STEPOVER);
    let (toolpath, _, _) = cut(&project, &op);
    let moves = cuts(&toolpath);
    let length_mm: f64 = moves
        .iter()
        .map(|(a, b, _)| a.xy().distance_to(b.xy()))
        .sum();
    let mean_mm = length_mm / moves.len() as f64;
    assert!(
        moves.len() < 12_000 && mean_mm > 0.2,
        "{} moves, {mean_mm:.3} mm each",
        moves.len()
    );
    hold_contract(&project, &op, &toolpath);
}
