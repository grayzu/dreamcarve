// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceCleanup.test.ts

//! Tests of the cleanup after roughing (`docs/specs/phase-7/design.md`,
//! "Test plan → The other strategies (slices 15–18)"; functional spec,
//! capability 146, acceptance 185). Each test that is a port names the
//! upstream test it is of; the rest are DreamCarve's own, on the
//! emitted moves (S23 to S26).
//!
//! Re-derived for Y-up: every assertion here is on heights, distances
//! and extents in X, which do not change with the frame. The pocket
//! block and the frustum are upstream's, built from quads here, with
//! the block's bottom wound to look down.
//!
//! Upstream cases not ported, and why:
//! `testCleanupRejectsDisabledFinishModes` warns where a cleanup asking
//! for neither pass here asks for nothing (`neither_pass_asks_nothing`);
//! `testCleanupUsesInternalSamplingStepdown` samples 32 levels where the
//! levels here are the rough's or the finish's step-down
//! (`without_a_rough_the_finishs_step_down_is_used`);
//! `testCleanupWarnsOnStockToLeave`, since the leave is honoured and not
//! warned of; `…IntersectingOuterWallAvoidsDuplicateReturnLoop` and
//! `…RespectsContainingPocketWallsAndFloor`, which read upstream's
//! `.camj` fixtures of add and subtract features DreamCarve has not;
//! the seeded floor, slot feed, engagement and tangent link cases,
//! since the floors here are rings alone.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test code reports failure by panicking; a count of steps is small and positive"
)]

use super::*;
use crate::surface::parallel::tests::{NEVER_UNDER_MM, cuts, swept};
use crate::surface::tests::{bare_project, mesh_model, place, rect, rough_of, stood};
use crate::surface::{Tip, surface_finish_cell_mm};
use crate::test_support::assert_safe;
use crate::{WarningCode, generate_surface_finish};
use dc_geometry::mesh::shapes::{self, ExactShape};
use dc_geometry::{Transform, TriMesh};
use dc_project::Depth;
use dc_project::test_support::sample_pocket;
use dc_project::{Boundary, FinishStrategy, InstanceId, OperationId, PocketOp, ToolId};

/// The 6.35 mm end mill's radius.
const R: f64 = 3.175;

/// The stepped mesa of the exact shapes: flats at 4, 9 and 15 mm, of
/// radius 20, 13 and 6, standing at (50, 40) on 18 mm stock.
fn mesa() -> ExactShape {
    shapes::stepped_mesa(&[(20.0, 4.0), (13.0, 9.0), (6.0, 15.0)], 32)
}

/// Where the mesa stands.
const MESA_AT: Point = Point::new(50.0, 40.0);

/// A cleanup asking for `walls` and `floors`.
fn asking(walls: bool, floors: bool) -> Option<Cleanup> {
    Some(Cleanup { walls, floors })
}

/// A Surface Finish `o3` of instance `s` with `tool`, cleaning up as
/// `cleanup` asks.
fn finish(tool: &str, cleanup: Option<Cleanup>) -> SurfaceFinishOp {
    SurfaceFinishOp {
        targets: vec![InstanceId::new("s")],
        tool: ToolId::new(tool),
        step_over_fraction: Some(0.4),
        cleanup,
        ..dc_project::test_support::sample_surface_finish()
    }
}

/// The mesa with a rough `o2` (the end mill, 2 mm levels, 0.5 mm left
/// beside and above) and `finish` after it.
fn mesa_after_a_rough(finish: &SurfaceFinishOp) -> Project {
    let mut project = stood(mesa(), MESA_AT, 0.0, 18.0).project;
    project.operations = vec![
        Operation::SurfaceRough(SurfaceRoughOp {
            leave_radial_mm: 0.5,
            leave_axial_mm: 0.5,
            ..rough_of(&["s"])
        }),
        Operation::SurfaceFinish(finish.clone()),
    ];
    project
}

/// The cleanup portion of `op`'s toolpath alone, with its warnings, on
/// the surface its strategy is cut on.
fn cleaned(project: &Project, op: &SurfaceFinishOp) -> (Toolpath, Vec<Warning>) {
    let cell_mm = surface_finish_cell_mm(project, op).unwrap_or_else(|e| panic!("{e}"));
    generate(project, op, cell_mm).unwrap_or_else(|e| panic!("{e}"))
}

/// The cutting moves of `toolpath` that stay at one height and move in
/// plan, as (from, to).
fn level_cuts(toolpath: &Toolpath) -> Vec<(Point3, Point3)> {
    toolpath
        .moves
        .windows(2)
        .filter(|w| w[1].is_cut())
        .map(|w| (w[0].to, w[1].to))
        .filter(|(a, b)| (a.z - b.z).abs() < 1e-9 && a.xy().distance_to(b.xy()) > 1e-9)
        .collect()
}

/// The heights `toolpath` cuts at in plan, highest first.
fn levels_cut(toolpath: &Toolpath) -> Vec<f64> {
    let mut zs: Vec<f64> = level_cuts(toolpath).iter().map(|(a, _)| a.z).collect();
    zs.sort_by(|a, b| b.total_cmp(a));
    zs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    zs
}

/// `toolpath`'s cutting moves as runs: each the moves from one rapid to
/// the next, as their points.
fn runs(toolpath: &Toolpath) -> Vec<Vec<Point3>> {
    let mut out: Vec<Vec<Point3>> = Vec::new();
    let mut current: Vec<Point3> = Vec::new();
    for w in toolpath.moves.windows(2) {
        if w[1].is_cut() {
            if current.is_empty() {
                current.push(w[0].to);
            }
            current.push(w[1].to);
        } else if !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// The box of the level cuts of `toolpath` at `z_mm`, as (min x, max x).
fn x_range_at(toolpath: &Toolpath, z_mm: f64) -> (f64, f64) {
    level_cuts(toolpath)
        .iter()
        .filter(|(a, _)| (a.z - z_mm).abs() < 1e-9)
        .flat_map(|(a, b)| [a.x, b.x])
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        })
}

/// The 1 mm end mill the pocket block is cleaned with, `t5`: upstream's
/// 0.5 mm one would leave the block's own walls to the stand-off.
fn small_end_mill() -> dc_project::Tool {
    dc_project::Tool {
        id: ToolId::new("t5"),
        name: "1 mm end mill".into(),
        diameter_mm: 1.0,
        step_down_mm: Some(1.0),
        step_over_fraction: Some(0.5),
        ..dc_project::test_support::tool_6_35_upcut()
    }
}

/// A quad from `a` to `d`, wound as given, as two triangles.
fn quad(positions: &mut Vec<Point3>, triangles: &mut Vec<[u32; 3]>, corners: [Point3; 4]) {
    let base = u32::try_from(positions.len()).unwrap();
    positions.extend(corners);
    triangles.push([base, base + 1, base + 2]);
    triangles.push([base, base + 2, base + 3]);
}

/// A wall from `a` to `b` in plan, from `low` to `high`.
fn wall(
    positions: &mut Vec<Point3>,
    triangles: &mut Vec<[u32; 3]>,
    a: (f64, f64),
    b: (f64, f64),
    low: f64,
    high: f64,
) {
    quad(
        positions,
        triangles,
        [
            Point3::new(a.0, a.1, low),
            Point3::new(b.0, b.1, low),
            Point3::new(b.0, b.1, high),
            Point3::new(a.0, a.1, high),
        ],
    );
}

/// Upstream's pocket block (`makePocketBlockProject`): 20 × 10 × 4 mm,
/// with an 8 × 4 mm pocket from (6, 3) to its floor at 2 mm. Its
/// bottom is wound to look down, so it is no flat.
fn pocket_block() -> TriMesh {
    let (mut p, mut t) = (Vec::new(), Vec::new());
    let at = |x: f64, y: f64, z: f64| Point3::new(x, y, z);
    quad(
        &mut p,
        &mut t,
        [
            at(0.0, 0.0, 0.0),
            at(0.0, 10.0, 0.0),
            at(20.0, 10.0, 0.0),
            at(20.0, 0.0, 0.0),
        ],
    );
    for (a, b) in [
        ((0.0, 0.0), (20.0, 0.0)),
        ((20.0, 0.0), (20.0, 10.0)),
        ((20.0, 10.0), (0.0, 10.0)),
        ((0.0, 10.0), (0.0, 0.0)),
    ] {
        wall(&mut p, &mut t, a, b, 0.0, 4.0);
    }
    for [x0, y0, x1, y1] in [
        [0.0, 0.0, 20.0, 3.0],
        [0.0, 7.0, 20.0, 10.0],
        [0.0, 3.0, 6.0, 7.0],
        [14.0, 3.0, 20.0, 7.0],
    ] {
        quad(
            &mut p,
            &mut t,
            [
                at(x0, y0, 4.0),
                at(x1, y0, 4.0),
                at(x1, y1, 4.0),
                at(x0, y1, 4.0),
            ],
        );
    }
    quad(
        &mut p,
        &mut t,
        [
            at(6.0, 3.0, 2.0),
            at(14.0, 3.0, 2.0),
            at(14.0, 7.0, 2.0),
            at(6.0, 7.0, 2.0),
        ],
    );
    for (a, b) in [
        ((6.0, 3.0), (14.0, 3.0)),
        ((14.0, 3.0), (14.0, 7.0)),
        ((14.0, 7.0), (6.0, 7.0)),
        ((6.0, 7.0), (6.0, 3.0)),
    ] {
        wall(&mut p, &mut t, a, b, 2.0, 4.0);
    }
    TriMesh::new(p, t).unwrap()
}

/// `mesh`, 20 × 10 mm in plan, as instance `s` at (10, 10) on a 40 × 30
/// mm stock `thickness_mm` thick, from 0 to `top_mm`, with the 1 mm end
/// mill `t5`.
fn block_project(mesh: &TriMesh, top_mm: f64, thickness_mm: f64) -> Project {
    let mut project = bare_project(40.0, 30.0, thickness_mm);
    project.tools.push(small_end_mill());
    project.models.push(mesh_model("m1", mesh));
    place(
        &mut project,
        "s",
        Some("m1"),
        vec![rect(20.0, 10.0)],
        Transform::translate(10.0, 10.0),
        Some((0.0, top_mm)),
    );
    project
}

/// A finish of the block with the 1 mm end mill, levels 1 mm apart.
fn block_finish(cleanup: Option<Cleanup>) -> SurfaceFinishOp {
    SurfaceFinishOp {
        step_down_mm: Some(1.0),
        step_over_fraction: Some(0.5),
        ..finish("t5", cleanup)
    }
}

// ── Acceptance 185 ──────────────────────────────────────────────────

/// Acceptance 185 (`cleanup_cuts_each_terrace_once`): after a rough on
/// the stepped mesa, the cleanup cuts each terrace's wall and floor once
/// at its final level and nowhere else. The rough's levels are 2 mm
/// apart with 0.5 mm left, its flats at 15.5, 9.5 and 4.5 and its floor
/// at 0.5; the finish leaves nothing, so the terraces' final levels are
/// the flats themselves: the top at 15, the middle tier at 9, the
/// lowest at 4, the ground at 0.
///
/// Walls: the top tier's (radius 6) is found at 14, 12, 10 and 9.5 and
/// cut once, at 9; the middle's (13) at 8, 6 and 4.5, cut at 4; the
/// lowest's (20) at 4, 2 and 0.5, cut at 0. Floors: the top at 15, the
/// middle tier's ring at 9, the lowest's at 4; the ground round the
/// mesa is not a terrace of it. Every pass's points are counted from
/// the emitted moves.
#[test]
fn cleanup_cuts_each_terrace_once() {
    let op = finish("t1", asking(true, true));
    let project = mesa_after_a_rough(&op);
    let (toolpath, warnings) = cleaned(&project, &op);
    assert_eq!(warnings, []);
    assert_safe(&toolpath, &project, &Operation::SurfaceFinish(op.clone()));
    let radius = |p: Point3| p.xy().distance_to(MESA_AT);
    // A tier of radius `r` is a 32-gon: its sides are `r · cos(π/32)`
    // from its middle.
    let inner = (std::f64::consts::PI / 32.0).cos();
    // Every cut ends at a terrace's final level.
    for w in toolpath.moves.windows(2).filter(|w| w[1].is_cut()) {
        let z = w[1].to.z;
        assert!(
            [15.0, 9.0, 4.0, 0.0]
                .iter()
                .any(|level| (z - level).abs() < 1e-9),
            "a cut at {z}"
        );
    }
    assert_eq!(levels_cut(&toolpath), [15.0, 9.0, 4.0, 0.0]);

    // The walls: each tier's, in the band its pass runs in at its final
    // level, cut by one run, once round. (The floor above it ends in the
    // same band, at its own level.)
    for (tier_mm, z_mm) in [(6.0, 9.0), (13.0, 4.0), (20.0, 0.0)] {
        let band = |p: Point3| {
            let r = radius(p);
            r >= tier_mm * inner + R && r <= tier_mm + R + 0.1
        };
        let walls: Vec<(usize, f64)> = runs(&toolpath)
            .iter()
            .enumerate()
            .filter_map(|(index, run)| {
                let along: f64 = run
                    .windows(2)
                    .filter(|w| {
                        (w[0].z - z_mm).abs() < 1e-9
                            && (w[1].z - z_mm).abs() < 1e-9
                            && band(w[0])
                            && band(w[1])
                    })
                    .map(|w| w[0].xy().distance_to(w[1].xy()))
                    .sum();
                (along > 0.0).then_some((index, along))
            })
            .collect();
        let perimeter_mm = std::f64::consts::TAU * (tier_mm + R);
        let [(index, along)] = walls[..] else {
            panic!("tier {tier_mm}: {walls:?}");
        };
        assert!(
            along > 0.95 * perimeter_mm && along < 1.05 * perimeter_mm,
            "tier {tier_mm}: {along} mm of {perimeter_mm}"
        );
        assert!(
            runs(&toolpath)[index]
                .iter()
                .skip(1)
                .all(|p| (p.z - z_mm).abs() < 1e-9),
            "tier {tier_mm}"
        );
    }

    // The floors: everything cut over a terrace's floor is at its final
    // level, and each is cut.
    for (from_mm, to_mm, z_mm) in [
        (0.0, 6.0, 15.0),
        (6.0 + R + 0.1, 13.0, 9.0),
        (13.0 + R + 0.1, 20.0, 4.0),
    ] {
        let over: Vec<f64> = level_cuts(&toolpath)
            .iter()
            .filter(|(a, b)| {
                [*a, *b]
                    .iter()
                    .all(|p| radius(*p) >= from_mm && radius(*p) <= to_mm)
            })
            .map(|(a, _)| a.z)
            .collect();
        assert!(!over.is_empty(), "floor {from_mm} to {to_mm}");
        assert!(
            over.iter().all(|z| (z - z_mm).abs() < 1e-9),
            "floor {from_mm} to {to_mm}: {over:?}"
        );
    }

    // Nowhere else: at each level, nothing past where that terrace's
    // passes run.
    for (a, b) in level_cuts(&toolpath) {
        for p in [a, b] {
            let r = radius(p);
            let reach = match p.z {
                z if (z - 15.0).abs() < 1e-9 => (0.0, 6.0 + R + 0.1),
                z if (z - 9.0).abs() < 1e-9 => (6.0 * inner + R, 13.0 + R + 0.1),
                z if (z - 4.0).abs() < 1e-9 => (13.0 * inner + R, 20.0 + R + 0.1),
                _ => (20.0 * inner + R, 20.0 + R + 0.1),
            };
            assert!(r >= reach.0 && r <= reach.1, "{p:?} at radius {r}");
        }
    }
}

/// The finish after a cleanup: the cleanup's moves first, then the
/// strategy's, every one of them held to the safety rules of a finish.
#[test]
fn the_cleanup_comes_first_then_the_passes() {
    let op = finish("t1", asking(true, true));
    let project = mesa_after_a_rough(&op);
    let (cleanup, _) = cleaned(&project, &op);
    let (whole, warnings) = generate_surface_finish(&project, &op).unwrap();
    assert_eq!(crate::surface::tests::but_freed(&warnings), []);
    assert_safe(&whole, &project, &Operation::SurfaceFinish(op.clone()));
    assert!(!cleanup.moves.is_empty());
    assert!(whole.moves.len() > cleanup.moves.len());
    assert_eq!(whole.moves[..cleanup.moves.len()], cleanup.moves[..]);
    // The cleanup ends at safe Z, where the passes begin.
    let safe_z_mm = 18.0 + op.safe_z_mm;
    assert_eq!(cleanup.moves.last().unwrap().to.z, safe_z_mm);
    // A strategy's own passes are the same whichever asks for the
    // cleanup: a Waterline's, which is not given it, on one surface.
    let waterline = SurfaceFinishOp {
        strategy: FinishStrategy::Waterline,
        step_down_mm: Some(2.0),
        ..op.clone()
    };
    assert_eq!(
        super::beyond_mm(&waterline),
        super::super::waterline::beyond_mm(&waterline)
    );
}

/// A cleanup that asks for neither pass asks for nothing (upstream's
/// `testCleanupRejectsDisabledFinishModes` warns instead): the finish is
/// what it is without one.
#[test]
fn neither_pass_asks_nothing() {
    let op = finish("t1", asking(false, false));
    let project = mesa_after_a_rough(&op);
    let (cleanup, warnings) = cleaned(&project, &op);
    assert_eq!(cleanup.moves, []);
    assert_eq!(warnings, []);
    let plain = finish("t1", None);
    assert_eq!(
        generate_surface_finish(&project, &op).unwrap(),
        generate_surface_finish(&project, &plain).unwrap()
    );
}

// ── Which levels ────────────────────────────────────────────────────

/// Design, "Algorithms → Cleanup": the terraces are the levels of the
/// nearest enabled Surface Rough before the finish that shares a target
/// with it, its step-down, its flats and its leaves: not a disabled
/// one, not one of other targets, not one after.
#[test]
fn the_roughs_levels_are_the_terraces() {
    let op = finish("t1", asking(true, true));
    let mut project = mesa_after_a_rough(&op);
    let rough = |id: &str, step_mm: f64| SurfaceRoughOp {
        id: OperationId::new(id),
        step_down_mm: Some(step_mm),
        ..rough_of(&["s"])
    };
    // Before the finish: a disabled rough, and one of another model,
    // which is never read; after it, one that comes too late.
    project.operations.insert(
        1,
        Operation::SurfaceRough(SurfaceRoughOp {
            enabled: false,
            ..rough("disabled", 3.0)
        }),
    );
    project.operations.insert(
        2,
        Operation::SurfaceRough(SurfaceRoughOp {
            targets: vec![InstanceId::new("elsewhere")],
            ..rough("other", 3.0)
        }),
    );
    project
        .operations
        .push(Operation::SurfaceRough(rough("after", 1.0)));
    assert_eq!(
        terrace_levels(&project, &op).unwrap(),
        [
            16.0, 15.5, 14.0, 12.0, 10.0, 9.5, 8.0, 6.0, 4.5, 4.0, 2.0, 0.5
        ]
    );
}

/// Design, "Algorithms → Cleanup": with no rough before it, the levels
/// are those of the finish's own step-down, with its leave above the
/// flats and the floor; a step-down of 3 mm and one of 2 mm give two
/// sets of terraces.
#[test]
fn without_a_rough_the_finishs_step_down_is_used() {
    let project = stood(mesa(), MESA_AT, 0.0, 18.0).project;
    let op = |step_mm: f64| SurfaceFinishOp {
        step_down_mm: Some(step_mm),
        leave_mm: 0.25,
        ..finish("t1", asking(true, true))
    };
    assert_eq!(
        terrace_levels(&project, &op(3.0)).unwrap(),
        [15.25, 15.0, 12.0, 9.25, 9.0, 6.0, 4.25, 3.0, 0.25]
    );
    assert_eq!(
        terrace_levels(&project, &op(2.0)).unwrap(),
        [
            16.0, 15.25, 14.0, 12.0, 10.0, 9.25, 8.0, 6.0, 4.25, 4.0, 2.0, 0.25
        ]
    );
    // And it cuts: the walls at the tiers' feet, 0.25 above.
    let (toolpath, _) = cleaned(&project, &op(3.0));
    assert_safe(&toolpath, &project, &Operation::SurfaceFinish(op(3.0)));
    assert_eq!(levels_cut(&toolpath), [15.25, 9.25, 4.25, 0.25]);
    // With no step-down set and none on the tool, there is no level.
    let mut bare = project.clone();
    bare.tools[0].step_down_mm = None;
    let unset = SurfaceFinishOp {
        step_down_mm: None,
        ..op(3.0)
    };
    assert!(matches!(
        generate(&bare, &unset, 0.4).unwrap_err(),
        CamError::MissingStepDown { .. }
    ));
}

// ── Ports of finishSurfaceCleanup.test.ts ───────────────────────────

/// `testCleanupWallsEmitOnlyLowestRetainedLevels`: the pocket's walls
/// are found at 3 and 2 and cut at 2, the block's own at 3, 2, 1 and 0
/// and cut at 0.
#[test]
fn walls_are_cut_only_at_their_deepest_level() {
    let project = block_project(&pocket_block(), 4.0, 4.0);
    let op = block_finish(asking(true, false));
    let (toolpath, warnings) = cleaned(&project, &op);
    assert_eq!(warnings, []);
    assert_safe(&toolpath, &project, &Operation::SurfaceFinish(op));
    assert_eq!(levels_cut(&toolpath), [2.0, 0.0]);
}

/// `testCleanupFloorsEmitOnlyLowestRetainedLevels`: the floors are the
/// block's top and the pocket's floor. The stock stands 1 mm over the
/// block here, since a level at the stock's top is no level.
#[test]
fn floors_are_cut_only_at_their_deepest_level() {
    let project = block_project(&pocket_block(), 4.0, 5.0);
    let op = block_finish(asking(false, true));
    let (toolpath, warnings) = cleaned(&project, &op);
    assert_eq!(warnings, []);
    assert_safe(&toolpath, &project, &Operation::SurfaceFinish(op));
    assert_eq!(levels_cut(&toolpath), [4.0, 2.0]);
}

/// `testCleanupOffsetFloorsReachFinishBoundary`: the top's floor reaches
/// the block's edges, and the pocket's floor reaches the pocket's walls
/// to within the cutter's radius and its stand-off (upstream's to its
/// radius).
#[test]
fn floors_reach_their_edges() {
    let project = block_project(&pocket_block(), 4.0, 5.0);
    let op = block_finish(asking(false, true));
    let (toolpath, _) = cleaned(&project, &op);
    let (top_low, top_high) = x_range_at(&toolpath, 4.0);
    assert!(top_low <= 10.0 && top_high >= 30.0, "{top_low} {top_high}");
    let reach_mm = 0.5 + stand_off_mm(FINE_CELL_MM) + 0.001;
    let (low, high) = x_range_at(&toolpath, 2.0);
    assert!(
        low <= 16.0 + reach_mm && high >= 24.0 - reach_mm,
        "{low} {high}"
    );
    // And never nearer the walls than that.
    assert!(low >= 16.5 && high <= 23.5, "{low} {high}");
}

/// `testCleanupSolidBlockOuterWallEmitsSingleContour`: a plain block's
/// foot is one ring, cut once (upstream's is four moves; this one's
/// corners are round).
#[test]
fn a_blocks_foot_is_one_ring() {
    let block = shapes::block(Point3::new(0.0, 0.0, 0.0), Point3::new(20.0, 10.0, 4.0));
    let project = block_project(&block, 4.0, 4.0);
    let op = block_finish(asking(true, false));
    let (toolpath, _) = cleaned(&project, &op);
    let at_foot: Vec<Vec<Point3>> = runs(&toolpath)
        .into_iter()
        .filter(|run| run.iter().skip(1).all(|p| p.z.abs() < 1e-9))
        .collect();
    let [ring] = &at_foot[..] else {
        panic!("{} runs at the foot", at_foot.len());
    };
    let (low, high) = x_range_at(&toolpath, 0.0);
    assert!(low < 10.0 && high > 30.0);
    assert!(
        ring.first()
            .unwrap()
            .xy()
            .distance_to(ring.last().unwrap().xy())
            < 1e-6
    );
    assert_eq!(levels_cut(&toolpath), [0.0]);
}

/// `testCleanupKeepsOuterWallEnvelopeTight`: nothing is cut farther from
/// the block than the cutter's radius and how far a cleanup reaches past
/// it ([`beyond_mm`]).
#[test]
fn the_cleanup_keeps_close_to_the_model() {
    let project = block_project(&pocket_block(), 4.0, 5.0);
    let op = block_finish(asking(true, true));
    let (toolpath, _) = cleaned(&project, &op);
    let allowed_mm = 0.5 + beyond_mm(&op) + 1e-6;
    for (a, b, _) in cuts(&toolpath) {
        for p in [a, b] {
            assert!(
                p.x >= 10.0 - allowed_mm
                    && p.x <= 30.0 + allowed_mm
                    && p.y >= 10.0 - allowed_mm
                    && p.y <= 20.0 + allowed_mm,
                "{p:?}"
            );
        }
    }
}

/// `testCleanupRespectsRegionMask`: inside a shape over the block's left
/// half, nothing is cut past it: the cutter's centre is its radius
/// inside the shape's edge at X = 20.
#[test]
fn a_boundarys_shapes_bound_the_cleanup() {
    let mut project = block_project(&pocket_block(), 4.0, 5.0);
    place(
        &mut project,
        "left",
        None,
        vec![rect(12.0, 14.0)],
        Transform::translate(8.0, 8.0),
        None,
    );
    let op = SurfaceFinishOp {
        boundary: Boundary::Shapes {
            within: vec![InstanceId::new("left")],
            keep_out: Vec::new(),
        },
        ..block_finish(asking(true, true))
    };
    let (toolpath, _) = cleaned(&project, &op);
    assert!(!toolpath.moves.is_empty());
    let high = cuts(&toolpath)
        .iter()
        .flat_map(|(a, b, _)| [a.x, b.x])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(high <= 20.0 - 0.5 + 1e-3, "{high}");
}

/// Upstream's frustum (`makeFrustumStlDataUrl`): a 12 × 8 base, a 4 × 4
/// top from (4, 2) at 6 mm.
fn frustum() -> TriMesh {
    let (mut p, mut t) = (Vec::new(), Vec::new());
    let at = |x: f64, y: f64, z: f64| Point3::new(x, y, z);
    let (b0, b1, b2, b3) = (
        at(0.0, 0.0, 0.0),
        at(12.0, 0.0, 0.0),
        at(12.0, 8.0, 0.0),
        at(0.0, 8.0, 0.0),
    );
    let (t0, t1, t2, t3) = (
        at(4.0, 2.0, 6.0),
        at(8.0, 2.0, 6.0),
        at(8.0, 6.0, 6.0),
        at(4.0, 6.0, 6.0),
    );
    quad(&mut p, &mut t, [b0, b3, b2, b1]);
    quad(&mut p, &mut t, [t0, t1, t2, t3]);
    for [a, b, c, d] in [
        [b0, b1, t1, t0],
        [b1, b2, t2, t1],
        [b2, b3, t3, t2],
        [b3, b0, t0, t3],
    ] {
        quad(&mut p, &mut t, [a, b, c, d]);
    }
    TriMesh::new(p, t).unwrap()
}

/// `testCleanupRespectsContainingPocketDepth`: the frustum in a Pocket's
/// recess 3 mm deep in 6 mm stock: nothing is cut below the Pocket's
/// floor.
#[test]
fn a_recess_floor_is_the_lowest_cut() {
    let mut project = bare_project(40.0, 30.0, 6.0);
    project.tools.push(small_end_mill());
    project.models.push(mesh_model("m1", &frustum()));
    place(
        &mut project,
        "s",
        Some("m1"),
        vec![rect(12.0, 8.0)],
        Transform::translate(10.0, 10.0),
        Some((0.0, 6.0)),
    );
    place(
        &mut project,
        "recess",
        None,
        vec![rect(16.0, 12.0)],
        Transform::translate(8.0, 8.0),
        None,
    );
    project.operations.push(Operation::Pocket(PocketOp {
        id: OperationId::new("o1"),
        targets: vec![InstanceId::new("recess")],
        depth: Some(Depth::Mm(3.0)),
        tool: ToolId::new("t5"),
        ..sample_pocket()
    }));
    let op = block_finish(asking(true, true));
    let (toolpath, warnings) = cleaned(&project, &op);
    assert_eq!(warnings, []);
    assert!(!toolpath.moves.is_empty());
    let lowest = cuts(&toolpath)
        .iter()
        .map(|(_, b, _)| b.z)
        .fold(f64::INFINITY, f64::min);
    assert!(lowest >= 3.0 - 1e-9, "{lowest}");
}

/// `testCleanupWarnsOnOpenSliceFallback`: a model with holes in its
/// skin, cleaned with no rough before it, is warned of by the finish.
#[test]
fn an_open_mesh_is_warned_of() {
    let (mut p, mut t) = (Vec::new(), Vec::new());
    let at = |x: f64, y: f64, z: f64| Point3::new(x, y, z);
    quad(
        &mut p,
        &mut t,
        [
            at(4.0, 2.0, 3.0),
            at(8.0, 2.0, 3.0),
            at(8.0, 6.0, 3.0),
            at(4.0, 6.0, 3.0),
        ],
    );
    quad(
        &mut p,
        &mut t,
        [
            at(4.0, 2.0, 6.0),
            at(8.0, 2.0, 6.0),
            at(8.0, 6.0, 6.0),
            at(4.0, 6.0, 6.0),
        ],
    );
    for (a, b) in [
        ((4.0, 2.0), (8.0, 2.0)),
        ((8.0, 2.0), (8.0, 6.0)),
        ((8.0, 6.0), (4.0, 6.0)),
        ((4.0, 6.0), (4.0, 2.0)),
    ] {
        wall(&mut p, &mut t, a, b, 3.0, 6.0);
    }
    for (a, b) in [
        ((0.0, 0.0), (12.0, 0.0)),
        ((12.0, 0.0), (12.0, 8.0)),
        ((12.0, 8.0), (0.0, 8.0)),
    ] {
        wall(&mut p, &mut t, a, b, 0.0, 3.0);
    }
    let shell = TriMesh::new(p, t).unwrap();
    let mut project = bare_project(40.0, 30.0, 6.0);
    project.tools.push(small_end_mill());
    project.models.push(mesh_model("m1", &shell));
    place(
        &mut project,
        "s",
        Some("m1"),
        vec![rect(12.0, 8.0)],
        Transform::translate(10.0, 10.0),
        Some((0.0, 6.0)),
    );
    let op = block_finish(asking(true, true));
    let (_, warnings) = cleaned(&project, &op);
    assert!(
        warnings
            .iter()
            .any(|w| w.code() == WarningCode::SurfaceOpenMesh),
        "{warnings:?}"
    );
}

// ── Tools ───────────────────────────────────────────────────────────

/// Design, "Algorithms → Cleanup": the walls take an end mill or a ball
/// nose, the floors an end mill. A ball nose's floors, a V-bit's and a
/// tapered ball nose's passes are refused by name, with the passes the
/// tool cannot cut.
#[test]
fn which_tools_clean_up() {
    let project = mesa_after_a_rough(&finish("t1", None));
    for (tool, walls, floors, refused) in [
        ("t1", true, true, None),
        ("t2", true, false, None),
        ("t2", true, true, Some("floors")),
        ("t2", false, true, Some("floors")),
        ("t3", true, false, Some("walls")),
        ("t3", true, true, Some("walls and floors")),
        ("t4", false, true, Some("floors")),
    ] {
        let op = SurfaceFinishOp {
            step_over_fraction: Some(0.4),
            ..finish(tool, asking(walls, floors))
        };
        let result = generate_surface_finish(&project, &op);
        match refused {
            None => {
                let (toolpath, _) = result.unwrap_or_else(|e| panic!("{tool}: {e}"));
                assert!(!toolpath.moves.is_empty());
            }
            Some(passes) => {
                let error = result.unwrap_err();
                assert!(
                    matches!(
                        &error,
                        CamError::SurfaceCleanupCutter { passes: p, tool_id, .. }
                            if *p == passes && tool_id.as_str() == tool
                    ),
                    "{tool} {walls} {floors}: {error}"
                );
            }
        }
    }
}

// ── S23 to S26 ──────────────────────────────────────────────────────

/// S23 to S26 on the cleanup alone, for each tool it accepts: the end
/// mill's walls and floors and the ball nose's walls, after the rough
/// on the mesa, with nothing and with 0.3 mm left. No point of the
/// cutter's true shape is under the mesa raised by the leave, or under
/// the floor, anywhere along any move (put down every 0.2 mm, measured
/// at 289 points of its underside); every move that goes down is fed as
/// a plunge; and with a shape kept out of beside the mesa, no point of
/// the cutter's body is in it.
#[test]
fn the_cleanup_never_enters_the_mesa() {
    let stood = stood(mesa(), MESA_AT, 0.0, 18.0);
    for (tool, cleanup) in [("t1", asking(true, true)), ("t2", asking(true, false))] {
        for leave_mm in [0.0, 0.3] {
            let op = SurfaceFinishOp {
                leave_mm,
                ..finish(tool, cleanup)
            };
            let project = mesa_after_a_rough(&op);
            let (toolpath, _) = cleaned(&project, &op);
            assert!(toolpath.moves.len() > 10, "{tool}");
            assert_safe(&toolpath, &project, &Operation::SurfaceFinish(op.clone()));
            let surface = Surface::of_finish(&project, &op).unwrap();
            let tip: Tip = *surface.tip();
            let floor_mm = surface.floor_z_mm();
            let ground =
                |q: Point| stood.top_mm(q).map_or(floor_mm, |z| z.max(floor_mm)) + leave_mm;
            let found = swept(&toolpath, &tip, &ground);
            assert!(
                found.deepest_mm <= NEVER_UNDER_MM,
                "{tool} leaving {leave_mm}: {} mm into the mesa at {:?}",
                found.deepest_mm,
                found.at
            );
            for (_, b, feed) in cuts(&toolpath) {
                assert!(b.z >= floor_mm - 1e-9);
                assert!(feed > 0.0);
            }
        }
    }
    // Within a field round the mesa, a shape kept out of over its
    // lowest tier, east of it.
    let mut project = mesa_after_a_rough(&finish("t1", None));
    place(
        &mut project,
        "field",
        None,
        vec![rect(60.0, 60.0)],
        Transform::translate(20.0, 10.0),
        None,
    );
    place(
        &mut project,
        "keep",
        None,
        vec![rect(10.0, 10.0)],
        Transform::translate(64.0, 35.0),
        None,
    );
    let op = SurfaceFinishOp {
        boundary: Boundary::Shapes {
            within: vec![InstanceId::new("field")],
            keep_out: vec![InstanceId::new("keep")],
        },
        ..finish("t1", asking(true, true))
    };
    if let Operation::SurfaceFinish(f) = &mut project.operations[1] {
        *f = op.clone();
    }
    let (toolpath, _) = cleaned(&project, &op);
    assert!(!toolpath.moves.is_empty());
    let surface = Surface::of_finish(&project, &op).unwrap();
    for at in crate::surface::parallel::tests::positions(&toolpath) {
        assert!(surface.kept().clear_at(at), "{at:?} is in the kept shape");
        // The cutter's whole body out of the column.
        let dx = (64.0 - at.x).max(at.x - 74.0).max(0.0);
        let dy = (35.0 - at.y).max(at.y - 45.0).max(0.0);
        assert!(dx.hypot(dy) >= R - 0.01, "{at:?}");
    }
}

/// The safety pass's finish check (`dc-gcode`'s `material::surface`),
/// on the cleanup's own moves: every point of every cutting move, at
/// its ends and every 0.03 mm (or a quarter of the radius) between, is
/// at or above the floor there, in the finish's domain (with its
/// slack), clear of what is kept, and at or above `Refined::drop + leave`
/// on the fine cells of the finish's own cell, with no slack at all.
/// So the written program, rounded to its last place, passes it.
#[test]
fn every_cleanup_point_passes_the_finish_check() {
    let mut cases = Vec::new();
    for (tool, cleanup) in [("t1", asking(true, true)), ("t2", asking(true, false))] {
        for leave_mm in [0.0, 0.3] {
            let op = SurfaceFinishOp {
                leave_mm,
                ..finish(tool, cleanup)
            };
            cases.push((mesa_after_a_rough(&op), op));
        }
    }
    let block = block_finish(asking(true, true));
    cases.push((block_project(&pocket_block(), 4.0, 5.0), block));
    for (project, op) in cases {
        let (toolpath, _) = cleaned(&project, &op);
        assert!(!toolpath.moves.is_empty());
        let surface = Surface::of_finish(&project, &op).unwrap();
        let cell_mm = surface_finish_cell_mm(&project, &op).unwrap();
        let (mut fine, _) = surface.refined(cell_mm).unwrap();
        let tip = *surface.tip();
        let step_mm = crate::surface::FINISH_STEP_MM.min(tip.radius_mm() / 4.0);
        for (from, to, _) in cuts(&toolpath) {
            let steps = (from.xy().distance_to(to.xy()) / step_mm).ceil().max(1.0) as u32;
            for k in 0..=steps {
                let t = f64::from(k) / f64::from(steps);
                let at = Point3::new(
                    from.x + (to.x - from.x) * t,
                    from.y + (to.y - from.y) * t,
                    from.z + (to.z - from.z) * t,
                );
                let p = at.xy();
                assert!(at.z >= surface.floor_at(p) - 1e-9, "{at:?} below the floor");
                assert!(
                    surface.domain_holds(p, crate::surface::parallel::DOMAIN_SLACK_MM),
                    "{at:?} outside the domain"
                );
                assert!(surface.kept().clear_at(at), "{at:?} in kept material");
                if at.z >= surface.stock_top_z_mm() {
                    continue;
                }
                let drop_mm = fine.drop_within_mm(&tip, p, 0.0).unwrap().unwrap();
                assert!(
                    at.z >= drop_mm + op.leave_mm - 1e-9,
                    "{at:?} under the drop {drop_mm} with {} left",
                    op.leave_mm
                );
            }
        }
    }
}

/// S26: a cleanup's descents are fed no faster than the plunge rate,
/// and its level moves at the feed.
#[test]
fn a_cleanup_is_fed_as_a_finish() {
    let op = finish("t1", asking(true, true));
    let project = mesa_after_a_rough(&op);
    let (toolpath, _) = cleaned(&project, &op);
    for (a, b, feed) in cuts(&toolpath) {
        if b.z < a.z - 1e-9 && a.xy().distance_to(b.xy()) < 1e-9 {
            assert_eq!(feed, 300.0);
        } else if (a.z - b.z).abs() < 1e-9 {
            assert_eq!(feed, 1000.0);
        }
    }
}

// ── Bounds on the work ──────────────────────────────────────────────

/// The work is bounded, each bound named: the floors' rings are counted
/// before they are made, and more than one operation may cut is refused
/// (`cleanup passes`) before they are.
#[test]
fn a_cleanup_too_fine_is_refused_before_it_is_done() {
    let op = SurfaceFinishOp {
        step_over_fraction: Some(1e-5),
        ..finish("t1", asking(false, true))
    };
    let project = mesa_after_a_rough(&op);
    let error = generate(&project, &op, 0.4).unwrap_err();
    assert!(
        matches!(
            &error,
            CamError::SurfaceTooFine { what: "cleanup passes", limit, .. } if *limit == MAX_PASSES
        ),
        "{error}"
    );
}
