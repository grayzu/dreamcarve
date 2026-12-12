// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurface.test.ts (the waterline cases)
//   src/engine/toolpaths/finishSurfaceWaterlinePlateau.test.ts
//   src/engine/toolpaths/finishSurfaceWaterlineBudget.test.ts
//   src/engine/toolpaths/finishSurfaceWaterlineDecimation.test.ts
//   src/engine/toolpaths/finishSurfaceNeighbours.test.ts
//   src/engine/toolpaths/surfaceRetainedMaterial.test.ts (the waterline
//   cases)

//! Tests of Surface Finish's Waterline strategy
//! (`docs/specs/phase-7/design.md`, "Test plan → The other strategies
//! (slices 15–18)"). Each test that is a port names the upstream test
//! it is of; the rest are DreamCarve's own, on the emitted moves (S23
//! to S26).
//!
//! Re-derived for Y-up: Climb and Conventional, from the spindle's
//! turn, in `climb_is_clockwise_round_a_boss`. Every other assertion is
//! on heights and distances. The shapes are `dc_geometry::mesh::shapes`'
//! exact ones and boxes, not upstream's fixtures.
//!
//! Upstream cases not ported, and why:
//! - The region cases (`testWaterlineRegionActsAsFilterNotBoundaryContour`,
//!   `…IncludeRegionDilatesForCoverage`, `…ExcludeRegionKeepsToolCentreClearance`,
//!   `…OrderedIncludeThenExcludeComposition`, `…RegionCanOnlyNarrowCuts`):
//!   DreamCarve's boundary is shapes to cut within and to keep out of,
//!   with no order; `the_cutters_body_stays_out_of_kept_material` holds
//!   what they are for.
//! - The add-feature cases (`…TipCapBridgesPeakWithIntersectingAdd`,
//!   `…IgnoresContainingAddAsIntersectingWall`,
//!   `…CutsIntersectingAddFeatureWalls`,
//!   `…ClipsIntersectingWallToActualModelSpan`, `…RespectsClampFootprint`,
//!   and all of `finishSurfaceWaterlineEnvelope.test.ts`): there are no
//!   add features and no clamps.
//! - The cases of upstream's own knobs (`…MicroStepoverControlsProjectedDensity`,
//!   `…ZeroMicroStepoverUsesLegacyRatioFallback`,
//!   `…RefinementThresholdControlsProjectedBands`,
//!   `…MaxRingsPerBandLimitsProjectedRings`,
//!   `…QualityControlsNormalizeAndConvertUnits`,
//!   `…NewOperationGetsToolDerivedAdaptiveSpacing`): a DreamCarve
//!   Waterline has one switch, Adaptive, and spaces added rings by the
//!   finish's own spacing.
//! - `testWaterlineTipCapSmoothsConePeak`, `…TipCapFillsCollapsedBranch`:
//!   there are no tip stacks; a top is filled as any band is, which
//!   `flats_and_the_top_get_their_rings` and
//!   `adaptive_rings_cover_a_domes_crown` hold.
//! - `testUnreachablePlateauTopIsLeftAlone`: here every top is filled,
//!   whatever its size, since the heights come from the drop.
//! - `testWaterlineSnapsDriftedClosedRingEntryToPreviousEndpoint`: a
//!   ring is entered at its own nearest point; nothing is snapped.
//! - `testWaterlineBlendsWithRoughInCombinedSimulation`,
//!   `testWaterlinePocketBlockSimplification`,
//!   `test_decimation_cost_ratio`: the simulation is `dc-sim`'s, and the
//!   thinning is `section.rs`' own, tested there.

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
use crate::error::CamError;
use crate::surface::parallel::tests::{
    FOUR_TOOLS, NEVER_UNDER_MM, RIDE_MM, add_box, add_rect, cuts, distance_to_cutter_mm, inside,
    least_near, pocket, positions, profile_of, profile_outside, swept, three_shapes,
};
use crate::surface::tests::{
    Stood, bare_project, finish_of, mesh_model, place, rect, stood, wedge, wedge_at_20_30,
    wedge_project,
};
use crate::surface::{Tip, descent_feed_mm_min, surface_finish_cell_mm};
use crate::test_support::assert_safe;
use crate::toolpath::Toolpath;
use crate::warning::WarningCode;
use dc_geometry::mesh::shapes;
use dc_geometry::{Transform, TriMesh, assert_approx_eq};
use dc_project::test_support::sample_tab;
use dc_project::{Cleanup, FinishStrategy, InstanceId, Operation};

/// Parity with PureCutCNC's Waterline on its cone fixture.
mod parity;

// ── Fixtures ────────────────────────────────────────────────────────

/// A Waterline of instance `target` with `tool`, around the model, its
/// added rings `step_over_fraction` of the tool apart and its levels
/// `step_down_mm` apart, with the rings between levels added.
fn waterline(
    target: &str,
    tool: &str,
    step_over_fraction: f64,
    step_down_mm: f64,
) -> SurfaceFinishOp {
    SurfaceFinishOp {
        strategy: FinishStrategy::Waterline,
        step_over_fraction: Some(step_over_fraction),
        step_down_mm: Some(step_down_mm),
        adaptive: true,
        ..finish_of(&[target], tool)
    }
}

/// The same with only its levels' rings.
fn levels_only(
    target: &str,
    tool: &str,
    step_over_fraction: f64,
    step_down_mm: f64,
) -> SurfaceFinishOp {
    SurfaceFinishOp {
        adaptive: false,
        ..waterline(target, tool, step_over_fraction, step_down_mm)
    }
}

/// The toolpath of `op` with its warnings and the pieces of rings it is
/// made of, held to [`assert_safe`] and to the safety pass's contract
/// ([`hold_contract`]).
fn cut(project: &Project, op: &SurfaceFinishOp) -> (Toolpath, Vec<Warning>, Vec<Piece>) {
    let (toolpath, warnings, pieces) =
        traced(project, op, &Limits::DEFAULT).unwrap_or_else(|e| panic!("{e}"));
    assert_safe(&toolpath, project, &Operation::SurfaceFinish(op.clone()));
    hold_contract(project, op, &toolpath);
    (toolpath, warnings, pieces)
}

/// The points of `piece` in `toolpath`.
fn points_of(toolpath: &Toolpath, piece: &Piece) -> Vec<Point3> {
    toolpath.moves[piece.first..=piece.last]
        .iter()
        .map(|m| m.to)
        .collect()
}

/// What `dc-gcode`'s safety pass holds a finish's program to, on the
/// toolpath itself: at both ends of every cutting move, link and plunge
/// and every [`FOLLOW_STEP_MM`] between, the tip is at or above the
/// drop on the surface the generator used with the stock to leave
/// (S24), at or above the floor (S23), where the cutter's centre may be
/// and clear of kept material (S25); and the move is fed so it falls no
/// faster than the plunge rate (S26).
pub(in crate::surface) fn hold_contract(
    project: &Project,
    op: &SurfaceFinishOp,
    toolpath: &Toolpath,
) {
    let surface = Surface::of_finish(project, op).unwrap();
    let cell_mm = surface_finish_cell_mm(project, op).unwrap();
    let (mut fine, _) = surface.refined(cell_mm).unwrap();
    let tip = *surface.tip();
    let tool = project.tools.iter().find(|t| t.id == op.tool).unwrap();
    let (feed, plunge) = (tool.feed_mm_min.unwrap(), tool.plunge_mm_min.unwrap());
    for (a, b, fed) in cuts(toolpath) {
        assert_approx_eq!(fed, descent_feed_mm_min(a, b, feed, plunge), 1e-9);
        let steps = (a.xy().distance_to(b.xy()) / FOLLOW_STEP_MM)
            .ceil()
            .max(1.0) as u32;
        for k in 0..=steps {
            let t = f64::from(k) / f64::from(steps);
            let at = Point3::new(
                a.x + (b.x - a.x) * t,
                a.y + (b.y - a.y) * t,
                a.z + (b.z - a.z) * t,
            );
            let drop_mm = fine.drop_mm(&tip, at.xy()).unwrap().unwrap();
            assert!(
                at.z >= drop_mm + op.leave_mm - 1e-9,
                "{at:?} is {} mm under the drop on the move from {a:?} to {b:?}",
                drop_mm + op.leave_mm - at.z
            );
            assert!(at.z >= surface.floor_at(at.xy()).max(0.0) - 1e-9, "{at:?}");
            assert!(
                surface.domain_holds(at.xy(), 0.006),
                "{at:?} off the domain"
            );
            assert!(surface.kept().clear_at(at), "{at:?} in kept material");
        }
    }
}

/// How near the true cutter, its tip at `at`, is to the solid under
/// `ground_mm`, mm, measured in space: the least distance found from
/// the cutter to the top of the ground at points under it and up to
/// 0.4 mm outside its rim (a wall beside it is the ground just inside
/// the wall), 0.1 mm apart, looked at closely round the nearest six. At or above
/// the true distance.
pub(in crate::surface) fn off_the_ground_mm(
    tip: &Tip,
    profile: &[(f64, f64)],
    at: Point3,
    ground_mm: &dyn Fn(Point) -> f64,
) -> f64 {
    let axis = at.xy();
    let apart = |q: Point| distance_to_cutter_mm(profile, q.distance_to(axis), ground_mm(q) - at.z);
    let reach_mm = tip.radius_mm() + 0.4;
    let mut starts: Vec<(f64, Point)> = vec![(apart(axis), axis)];
    for ring in 1..=36 {
        let d_mm = reach_mm * f64::from(ring) / 36.0;
        for spoke in 0..48 {
            let a = f64::from(spoke) * std::f64::consts::TAU / 48.0;
            let q = Point::new(at.x + d_mm * a.cos(), at.y + d_mm * a.sin());
            starts.push((apart(q), q));
        }
    }
    starts.sort_by(|a, b| a.0.total_cmp(&b.0));
    starts
        .iter()
        .take(6)
        .map(|&(_, start)| least_near(start, &apart).1)
        .fold(f64::INFINITY, f64::min)
}

/// A 30 × 20 mm box 10 mm high as instance `b` at (20, 30) on a
/// 100 × 80 × 20 mm stock, from 5 to 15 mm.
fn boss() -> Project {
    let mut project = bare_project(100.0, 80.0, 20.0);
    add_box(&mut project, "m1", "b", 20.0, 30.0, 30.0, 20.0, (5.0, 15.0));
    project
}

/// A 40 × 40 × 10 mm block with a 20 × 20 mm pit 6 mm deep in the
/// middle of its top, closed, its faces wound outwards.
fn pitted_block() -> TriMesh {
    let p = |x: f64, y: f64, z: f64| Point3::new(x, y, z);
    let positions = vec![
        // 0..4 the bottom, 4..8 the top's outer corners.
        p(0.0, 0.0, 0.0),
        p(40.0, 0.0, 0.0),
        p(40.0, 40.0, 0.0),
        p(0.0, 40.0, 0.0),
        p(0.0, 0.0, 10.0),
        p(40.0, 0.0, 10.0),
        p(40.0, 40.0, 10.0),
        p(0.0, 40.0, 10.0),
        // 8..12 the pit's rim, 12..16 its floor.
        p(10.0, 10.0, 10.0),
        p(30.0, 10.0, 10.0),
        p(30.0, 30.0, 10.0),
        p(10.0, 30.0, 10.0),
        p(10.0, 10.0, 4.0),
        p(30.0, 10.0, 4.0),
        p(30.0, 30.0, 4.0),
        p(10.0, 30.0, 4.0),
    ];
    let mut triangles = vec![[0, 2, 1], [0, 3, 2], [12, 13, 14], [12, 14, 15]];
    for k in 0..4_u32 {
        let n = (k + 1) % 4;
        // The outer wall, the top between the rim and the edge, and the
        // pit's wall.
        triangles.push([k, n, 4 + n]);
        triangles.push([k, 4 + n, 4 + k]);
        triangles.push([4 + k, 4 + n, 8 + n]);
        triangles.push([4 + k, 8 + n, 8 + k]);
        triangles.push([8 + k, 8 + n, 12 + n]);
        triangles.push([8 + k, 12 + n, 12 + k]);
    }
    TriMesh::new(positions, triangles).unwrap()
}

/// Twice the area a ring's points go round, in plan: above 0 for
/// counter-clockwise.
fn doubled_area(points: &[Point3]) -> f64 {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum()
}

// ── Levels ──────────────────────────────────────────────────────────

/// Ports of `testWaterlineStepLevelsDescend`, `testWaterlineReachesModelTop`
/// and `test_only_a_reachable_floor_earns_a_level`: the levels are the
/// top, each step below it, the floor, and the flats between, highest
/// first, none twice.
#[test]
fn the_levels_are_the_top_the_steps_the_floor_and_the_flats() {
    assert_eq!(
        levels(15.0, 5.0, 4.0, &[]).unwrap(),
        vec![15.0, 11.0, 7.0, 5.0]
    );
    assert_eq!(
        levels(15.0, 5.0, 4.0, &[12.5, 7.0, 3.0, 15.0]).unwrap(),
        vec![15.0, 12.5, 11.0, 7.0, 5.0]
    );
    // Nothing to cut between a floor and a top that are one.
    assert!(levels(5.0, 5.0, 1.0, &[]).unwrap().is_empty());
    assert_eq!(levels(15.0, 5.0, 0.0, &[]), Err(LevelsRefused::Step));
    assert!(matches!(
        levels(15.0, 5.0, 1e-4, &[]),
        Err(LevelsRefused::TooMany(_))
    ));
}

/// A stepped mesa's flats at 8 and 11 mm and its top at 14, each large
/// enough for the 6.35 mm end mill, cut with levels 4 mm apart.
fn mesa() -> Stood {
    stood(
        shapes::stepped_mesa(&[(14.0, 3.0), (9.0, 6.0), (4.0, 9.0)], 96),
        Point::new(50.0, 40.0),
        5.0,
        24.0,
    )
}

/// Acceptance 180, functional 144 and ports of
/// `testWaterlineGeneratesContourMoves` and
/// `testReachablePlateauTopIsMachined`: a Waterline cuts a ring at the
/// top, at each step, at the floor and at each flat's own height, where
/// the cutter stands on the flat with its side the stand-off from the
/// wall above; and, Adaptive on or off, every point of each flat and of
/// the top is under the flat cutter at the flat's own height
/// (functional 144: "Waterline adds rings on flats and at the model's
/// top"; only the rings between levels are Adaptive's). With Adaptive
/// off, rings are added at the top and the flats alone.
#[test]
fn flats_and_the_top_get_their_rings() {
    let mesa = mesa();
    let centre = Point::new(50.0, 40.0);
    let op = levels_only("s", "t1", 0.4, 4.0);
    let (toolpath, warnings, pieces) = cut(&mesa.project, &op);
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut found: Vec<f64> = pieces
        .iter()
        .filter(|p| !p.added)
        .map(|p| p.bound_mm)
        .collect();
    found.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    assert_eq!(found, vec![14.0, 11.0, 10.0, 8.0, 6.0, 5.0]);
    assert!(pieces.iter().all(|p| p.closed));
    for piece in pieces.iter().filter(|p| p.added) {
        assert!(
            [14.0, 11.0, 8.0]
                .iter()
                .any(|flat| (piece.bound_mm - flat).abs() < 1e-9),
            "a ring added off the top and the flats with Adaptive off, at {}",
            piece.bound_mm
        );
    }
    let flats_cut = |toolpath: &Toolpath, adaptive: &str| {
        let at = positions(toolpath);
        for (flat_mm, from_mm, to_mm) in [(14.0, 0.0, 3.9), (11.0, 4.1, 8.9), (8.0, 9.1, 13.9)] {
            for ring in 0..=12 {
                let r = from_mm + (to_mm - from_mm) * f64::from(ring) / 12.0;
                for spoke in 0..24 {
                    let a = f64::from(spoke) * std::f64::consts::TAU / 24.0;
                    let q = Point::new(centre.x + r * a.cos(), centre.y + r * a.sin());
                    assert!(
                        at.iter().any(|p| (p.z - flat_mm).abs() < 0.01
                            && p.xy().distance_to(q) <= 3.175),
                        "Adaptive {adaptive}: the flat at {flat_mm} mm is not cut at {q:?}"
                    );
                }
            }
        }
    };
    flats_cut(&toolpath, "off");
    let surface = Surface::of_finish(&mesa.project, &op).unwrap();
    let (fine, _) = surface
        .refined(surface_finish_cell_mm(&mesa.project, &op).unwrap())
        .unwrap();
    let off_mm = 3.175 + stand_off_mm(fine.fine_cell_mm());
    // The ring at each flat's height runs round the step above it; the
    // top's round the top itself.
    for (level_mm, radius_mm) in [(14.0, 4.0), (11.0, 4.0), (8.0, 9.0), (5.0, 14.0)] {
        let piece = pieces
            .iter()
            .find(|p| !p.added && (p.bound_mm - level_mm).abs() < 1e-9)
            .unwrap();
        for p in points_of(&toolpath, piece) {
            assert_approx_eq!(p.z, level_mm, 1e-9);
            assert_approx_eq!(p.xy().distance_to(centre), radius_mm + off_mm, 0.012);
        }
    }

    let (toolpath, warnings, pieces) = cut(&mesa.project, &waterline("s", "t1", 0.4, 4.0));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(pieces.iter().any(|p| p.added));
    flats_cut(&toolpath, "on");
}

// ── Rings ───────────────────────────────────────────────────────────

/// The highest tip height at which a cutter whose axis is `rho_mm` from
/// the axis of a cone (radius 12, 10 high, standing on `floor_mm`) has
/// no point under the cone or the floor, and how far from the cutter's
/// axis it then touches: the cone's own closed form, tried every
/// thousandth of the radius towards the cone's axis, where the cone is
/// highest under the cutter.
fn on_the_cone(tip: &Tip, rho_mm: f64, floor_mm: f64) -> (f64, f64) {
    let cone = |x: f64| floor_mm + (10.0 * (1.0 - x.abs() / 12.0)).max(0.0);
    let mut best = (f64::NEG_INFINITY, 0.0);
    for k in 0..=1000 {
        let d = tip.radius_mm() * f64::from(k) / 1000.0;
        let z = cone(rho_mm - d) - tip.height_mm(d).unwrap();
        if z > best.0 {
            best = (z, d);
        }
    }
    best
}

/// Acceptance 180. On a cone (radius 12, 10 high, 180 sides) each
/// level's ring is a circle, in plan and in height: its radius the
/// cone's at the level plus the cutter's radius and the stand-off
/// (within 0.012 mm: the sides' chords, the thinning and the
/// flattening), and its height the cutter's contact height there on
/// the cone's closed form, or the height `min(h(R), R)` below the level
/// where that is higher, within the drop's bound (0.075 mm above,
/// nothing below). For the tapered ball nose, taller than it is wide,
/// the radius in plan is not its whole radius but its radius `R` above
/// its tip (the cone is far shallower than its flank, so nothing above
/// the level comes nearer); and its top's own ring is within a spacing
/// of the apex, so nothing is added there.
///
/// So the plan radius is the cone's radius at the height the cutter
/// touches it plus the cutter's contact offset, the distance from its
/// axis to where it touches: a ball's is `R · sin(slope)`, a V-bit's
/// nothing on a cone shallower than its flank (it stands on its tip),
/// a tapered ball nose's `ρ · sin(slope)` of its tip's ball; a flat
/// cutter's is its whole radius, its rim the stand-off short of the
/// cone at its level.
#[test]
fn rings_on_a_cone_are_circles() {
    let cone = stood(
        shapes::cone(12.0, 10.0, 180),
        Point::new(50.0, 40.0),
        5.0,
        24.0,
    );
    let slope = (10.0_f64 / 12.0).atan();
    for (name, tool, step_over) in FOUR_TOOLS {
        let op = levels_only("s", tool, step_over, 1.0);
        let (toolpath, warnings, pieces) = cut(&cone.project, &op);
        assert!(warnings.is_empty(), "{warnings:?}");
        let surface = Surface::of_finish(&cone.project, &op).unwrap();
        let tip = *surface.tip();
        let radius_mm = tip.radius_mm();
        let rim_mm = tip.height_mm(radius_mm).unwrap();
        let fall_mm = rim_mm.min(radius_mm);
        // The cutter's radius `fall_mm` above its tip: all of it for a
        // cutter no taller than wide.
        let (mut near_mm, mut over_mm) = (0.0_f64, radius_mm);
        if rim_mm <= fall_mm {
            near_mm = radius_mm;
        }
        while over_mm - near_mm > 1e-12 {
            let middle = 0.5 * (near_mm + over_mm);
            if tip.height_mm(middle).unwrap() < fall_mm {
                near_mm = middle;
            } else {
                over_mm = middle;
            }
        }
        if name != "tapered" {
            assert_approx_eq!(near_mm, radius_mm, 1e-9);
        }
        let (fine, _) = surface
            .refined(surface_finish_cell_mm(&cone.project, &op).unwrap())
            .unwrap();
        let off_mm = near_mm + stand_off_mm(fine.fine_cell_mm());
        let level_rings: Vec<&Piece> = pieces.iter().filter(|p| !p.added).collect();
        assert_eq!(
            level_rings.len(),
            11,
            "{name}: a ring a level, 15 down to 5"
        );
        // Functional 144: the top gets its rings with Adaptive off, and
        // only the top: the cone has no flat.
        let top_mm = level_rings[0].bound_mm;
        let spacing_mm = step_over * 2.0 * radius_mm;
        assert_eq!(
            pieces.iter().any(|p| p.added),
            off_mm > spacing_mm,
            "{name}: the cone's top has rings when its own ring is a spacing from the apex"
        );
        for piece in pieces.iter().filter(|p| p.added) {
            assert_approx_eq!(piece.bound_mm, top_mm, 1e-9);
        }
        assert!(
            positions(&toolpath)
                .iter()
                .any(|p| p.xy().distance_to(cone.at) <= spacing_mm),
            "{name}: nothing is cut within a spacing of the apex"
        );
        let (mut worst_over_mm, mut offsets) = (0.0_f64, Vec::new());
        for piece in level_rings {
            assert!(piece.closed);
            let level_mm = piece.bound_mm + fall_mm;
            let want_mm = 12.0 * (15.0 - level_mm) / 10.0 + off_mm;
            let points = points_of(&toolpath, piece);
            let (expected_mm, touches_mm) = on_the_cone(&tip, want_mm, 5.0);
            let held_mm = expected_mm.max(piece.bound_mm).max(5.0);
            for p in &points {
                assert_approx_eq!(p.xy().distance_to(cone.at), want_mm, 0.012);
                assert!(
                    p.z >= held_mm - 1e-6 && p.z <= held_mm + 0.075,
                    "{name} at {level_mm}: {} where the cone asks {held_mm}",
                    p.z
                );
                worst_over_mm = worst_over_mm.max(p.z - held_mm);
            }
            if expected_mm > piece.bound_mm && level_mm > 6.5 && level_mm < 14.5 {
                offsets.push(touches_mm);
            }
        }
        let mean_mm = offsets.iter().sum::<f64>() / offsets.len().max(1) as f64;
        eprintln!(
            "ACC180 {name}: rings at most {worst_over_mm:.4} mm above the cone's contact height; contact offset {mean_mm:.4} mm of radius {radius_mm}"
        );
        match name {
            // Held at its level, its rim the stand-off from the cone.
            "flat" => assert!(offsets.is_empty()),
            "ball" => assert_approx_eq!(mean_mm, radius_mm * slope.sin(), 0.01 * radius_mm),
            "v" => assert_approx_eq!(mean_mm, 0.0, 1e-9),
            _ => assert!(mean_mm > 0.0 && mean_mm < radius_mm / 2.0),
        }
    }
}

/// Design, "Surface Finish: Waterline", the ring's height: every
/// cutter cuts a ring a level on a steep side, the rings a step-down
/// apart. On the 10 mm boss (vertical walls), the cone (radius 12, 10
/// high) and the dome (radius 12), at a step-down of 1 mm, every level
/// whose ring may stand above the floor (`level − min(h(R), R) >
/// floor`) has a ring of its own there, none merged into another (on
/// the floor the rings of the levels below may be one); no two rings above
/// the floor are nearer than the step-down less the tolerance; and on
/// the steep parts (the boss's and the cone's every level, the dome's
/// from 4 to 8 mm above its foot, 71° to 48°) the rings' mean heights
/// are a step-down apart within 0.08 mm on the boss and the cone (the
/// drop's bound and the chords) and within 0.3 mm on the dome, where
/// the contact moves round the sphere: a ball's 1.09 mm apart, a
/// tapered ball nose's 1.15 to 1.27 mm, its ring standing where its
/// tip's ball and flank meet the steepening dome. A tapered ball nose's
/// rim stands 18.37 mm above its tip: held to it, its eleven rings on
/// the boss all fell to the floor and were one ring.
#[test]
fn every_cutter_cuts_a_ring_a_level_on_steep_sides() {
    let cone = stood(
        shapes::cone(12.0, 10.0, 180),
        Point::new(50.0, 40.0),
        5.0,
        24.0,
    );
    let dome = stood(
        shapes::hemisphere(12.0, 96, 32),
        Point::new(50.0, 40.0),
        5.0,
        24.0,
    );
    let mut failed: Vec<String> = Vec::new();
    for (shape, project, target, top_mm, steep, within_mm) in [
        ("boss", boss(), "b", 15.0, 5.0..=15.0, 0.08),
        ("cone", cone.project, "s", 15.0, 5.0..=15.0, 0.08),
        ("dome", dome.project, "s", 17.0, 9.0..=13.0, 0.3),
    ] {
        for (name, tool, step_over) in FOUR_TOOLS {
            let op = levels_only(target, tool, step_over, 1.0);
            let (toolpath, _, pieces) = cut(&project, &op);
            // Each level's ring at its mean height, highest first: the
            // levels from the top down.
            let mut heights: Vec<f64> = pieces
                .iter()
                .filter(|p| !p.added)
                .map(|p| {
                    let points = points_of(&toolpath, p);
                    points.iter().map(|q| q.z).sum::<f64>() / points.len() as f64
                })
                .collect();
            heights.sort_by(|a, b| b.total_cmp(a));
            eprintln!("RING A LEVEL {shape} {name}: {heights:.4?}");
            // Every level whose ring may stand above the floor has one
            // there; the rest may be one ring on the floor.
            let tip = *Surface::of_finish(&project, &op).unwrap().tip();
            let fall_mm = tip.height_mm(tip.radius_mm()).unwrap().min(tip.radius_mm());
            let above = (5..=top_mm as u32)
                .filter(|&level| f64::from(level) - fall_mm > 5.0 + 0.01)
                .count();
            let found = heights.iter().filter(|&&z| z > 5.0 + 0.01).count();
            if found < above {
                failed.push(format!(
                    "{shape} with the {name}: {found} rings above the floor for {above} levels: {heights:.3?}"
                ));
                continue;
            }
            for (k, pair) in heights.windows(2).enumerate() {
                let level_mm = top_mm - k as f64;
                let apart_mm = pair[0] - pair[1];
                // A ring the floor holds up is not the shape's.
                if pair[1] <= 5.0 + 0.01 {
                    continue;
                }
                let too_near = apart_mm < 1.0 - within_mm;
                let too_far = steep.contains(&level_mm)
                    && steep.contains(&(level_mm - 1.0))
                    && pair[1] >= 6.0 - within_mm
                    && apart_mm > 1.0 + within_mm;
                if too_near || too_far {
                    failed.push(format!(
                        "{shape} with the {name}: the rings of {level_mm} and the level under it at {:.4} and {:.4}",
                        pair[0], pair[1]
                    ));
                }
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// Acceptance 180 and ports of `testWaterlineAdaptivelyRefinesShallowSlope`,
/// `testWaterlineAdaptiveRefinementCanBeDisabled` and
/// `testWaterlineAdaptiveDoesNotRefineSteepVerticalWalls`. On a dome of
/// radius 12 with the 3.175 mm ball at a scallop height of 0.02 mm (a
/// spacing of 0.502 mm, levels 0.251 mm apart), the rings are circles;
/// in plan no two neighbours are farther apart than the spacing (and a
/// hundredth), from the middle of the crown, which is touched, down to
/// the foot; and across the dome's surface, between the points the ball
/// touches it at, no two are farther apart than the spacing and 2 %.
/// With the rings between levels turned off only the levels' rings are
/// cut, and the crown is left with one ring round it.
#[test]
fn adaptive_rings_cover_a_domes_crown() {
    let dome = stood(
        shapes::hemisphere(12.0, 96, 32),
        Point::new(50.0, 40.0),
        5.0,
        24.0,
    );
    let op = SurfaceFinishOp {
        scallop_height_mm: Some(0.02),
        ..waterline("s", "t2", 0.5, 1.0)
    };
    let radius_mm = 1.5875;
    let spacing_mm = scallop::scallop_height_to_spacing_mm(radius_mm, 0.02).unwrap();
    assert_approx_eq!(spacing_mm, 0.5024, 1e-3);
    // Each ring as its radius in plan and where its ball touches the
    // dome, as an angle from the dome's axis.
    let rings = |toolpath: &Toolpath, pieces: &[Piece]| {
        let mut out: Vec<(f64, f64)> = pieces
            .iter()
            .filter(|p| p.closed)
            .map(|piece| {
                let points = points_of(toolpath, piece);
                let n = points.len() as f64;
                let rho = points
                    .iter()
                    .map(|p| p.xy().distance_to(dome.at))
                    .sum::<f64>()
                    / n;
                let z = points.iter().map(|p| p.z).sum::<f64>() / n;
                for p in &points {
                    assert_approx_eq!(p.xy().distance_to(dome.at), rho, 0.02);
                }
                // The ball's centre from the dome's.
                (rho, rho.atan2(z + radius_mm - 5.0))
            })
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    };
    let (toolpath, warnings, pieces) = cut(&dome.project, &op);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(pieces.iter().any(|p| p.added));
    assert!(
        cuts(&toolpath)
            .iter()
            .any(|(_, b, _)| b.xy().distance_to(dome.at) < 0.01 && (b.z - 17.0).abs() < 0.05),
        "the crown's middle is not touched"
    );
    let found = rings(&toolpath, &pieces);
    let (mut widest_plan_mm, mut widest_across_mm) = (found[0].0, 12.0 * found[0].1);
    for pair in found.windows(2) {
        let ((rho_a, phi_a), (rho_b, phi_b)) = (pair[0], pair[1]);
        widest_plan_mm = widest_plan_mm.max(rho_b - rho_a);
        // On the dome itself, above where the ball meets the floor.
        if phi_b < 80.0_f64.to_radians() {
            widest_across_mm = widest_across_mm.max(12.0 * (phi_b - phi_a));
        }
    }
    eprintln!(
        "ADAPTIVE dome: {} rings, at most {widest_plan_mm:.4} mm apart in plan and {widest_across_mm:.4} mm across the surface, for a spacing of {spacing_mm:.4} mm",
        found.len()
    );
    assert!(widest_plan_mm <= spacing_mm + 0.01, "{widest_plan_mm}");
    assert!(widest_across_mm <= spacing_mm * 1.02, "{widest_across_mm}");

    let adaptive_rings = found.len();
    let (toolpath, _, pieces) = cut(
        &dome.project,
        &SurfaceFinishOp {
            adaptive: false,
            ..op
        },
    );
    // Functional 144: the top is filled with Adaptive off too, to its
    // middle, which is touched; nothing is added below the top's level.
    let top_mm = pieces
        .iter()
        .filter(|p| !p.added)
        .map(|p| p.bound_mm)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(pieces.iter().any(|p| p.added), "the crown has no rings");
    for piece in pieces.iter().filter(|p| p.added) {
        assert_approx_eq!(piece.bound_mm, top_mm, 1e-9);
    }
    assert!(
        cuts(&toolpath)
            .iter()
            .any(|(_, b, _)| b.xy().distance_to(dome.at) < 0.01 && (b.z - 17.0).abs() < 0.05),
        "the crown's middle is not touched with Adaptive off"
    );
    let level_only: Vec<Piece> = pieces.iter().filter(|p| !p.added).cloned().collect();
    let found = rings(&toolpath, &level_only);
    // The top's own ring is the cutter's radius and the stand-off out,
    // three spacings from the middle and more.
    assert!(found[0].0 > 3.0 * spacing_mm, "{}", found[0].0);
    // A level 0.251 mm apart: 12 mm of dome and its top.
    assert_eq!(found.len(), 49);
    let all = rings(&toolpath, &pieces);
    assert!(
        all.len() < adaptive_rings,
        "the bands between levels are Adaptive's: {} rings, {adaptive_rings} with Adaptive",
        all.len()
    );
}

/// Design, "Surface Finish: Waterline": for a spindle turning clockwise
/// seen from above, Climb is clockwise round material the tool is
/// outside of and counter-clockwise inside a hollow, and Conventional
/// the reverse (ports of `testWaterlineClimbWindsCorrectlyOnBothSides`
/// and `testWaterlineConventionalWindsOppositeOfClimb`, re-derived for
/// Y-up). From first principles: the cutter's edge beside the material
/// moves at `ω × r`, `ω` pointing down; where the material is on the
/// right of the tool's travel that is against the travel, the edge
/// cutting from the thick of the chip to nothing, which is climb. So on
/// every move of a Climb ring the material is on the right.
#[test]
fn climb_is_clockwise_round_a_boss() {
    let project = boss();
    let middle = Point::new(35.0, 40.0);
    for (direction, clockwise) in [
        (FinishDirection::Climb, true),
        (FinishDirection::Conventional, false),
    ] {
        let op = SurfaceFinishOp {
            direction,
            ..levels_only("b", "t1", 0.4, 2.0)
        };
        let (toolpath, _, pieces) = cut(&project, &op);
        assert!(pieces.len() >= 5);
        for piece in &pieces {
            let points = points_of(&toolpath, piece);
            assert_eq!(doubled_area(&points) < 0.0, clockwise, "{direction:?}");
            // The boss is on the right of every move of a Climb ring
            // that runs along one of its sides.
            for w in points.windows(2) {
                let (dx, dy) = (w[1].x - w[0].x, w[1].y - w[0].y);
                if dx.hypot(dy) < 5.0 {
                    continue;
                }
                let to_boss = (middle.x - w[0].x, middle.y - w[0].y);
                let on_the_right = dx * to_boss.1 - dy * to_boss.0 < 0.0;
                assert_eq!(on_the_right, clockwise);
            }
        }
    }

    // Inside a hollow: the pit of a block, whose wall is outside the
    // ring. Climb goes counter-clockwise there, the wall on its right.
    let mut project = bare_project(100.0, 80.0, 10.0);
    project.models.push(mesh_model("m1", &pitted_block()));
    place(
        &mut project,
        "b",
        Some("m1"),
        vec![rect(40.0, 40.0)],
        Transform::translate(30.0, 20.0),
        Some((0.0, 10.0)),
    );
    let pit = Point::new(50.0, 40.0);
    for (direction, clockwise) in [
        (FinishDirection::Climb, false),
        (FinishDirection::Conventional, true),
    ] {
        let op = SurfaceFinishOp {
            direction,
            ..levels_only("b", "t2", 0.4, 2.0)
        };
        let (toolpath, _, pieces) = cut(&project, &op);
        let inside: Vec<Vec<Point3>> = pieces
            .iter()
            .map(|piece| points_of(&toolpath, piece))
            .filter(|points| points.iter().all(|p| p.xy().distance_to(pit) < 14.0))
            .collect();
        assert!(inside.len() >= 3, "{} rings in the pit", inside.len());
        for points in inside {
            assert_eq!(doubled_area(&points) < 0.0, clockwise, "{direction:?}");
        }
    }
}

/// Ports of `testWaterlineFinishesOneColumnBeforeNext` and
/// `testWaterlineColumnDescentReusesSameXYWithPlunge`: of two bosses
/// one is cut from its top to its foot before the other is begun, the
/// tool coming up once between them; and beside a wall the tool goes
/// from one ring straight down to the next, fed at the plunge rate.
#[test]
fn one_boss_is_finished_before_the_next() {
    let mut project = bare_project(100.0, 80.0, 20.0);
    add_box(&mut project, "m1", "a", 12.0, 30.0, 20.0, 20.0, (5.0, 15.0));
    add_box(&mut project, "m2", "b", 62.0, 30.0, 20.0, 20.0, (5.0, 15.0));
    let op = SurfaceFinishOp {
        targets: vec![InstanceId::new("a"), InstanceId::new("b")],
        ..levels_only("a", "t1", 0.4, 2.0)
    };
    let (toolpath, _, pieces) = cut(&project, &op);
    // Each boss's flat top is filled too (functional 144), and is part
    // of finishing it.
    let sides: Vec<bool> = pieces
        .iter()
        .map(|piece| points_of(&toolpath, piece)[0].x < 50.0)
        .collect();
    assert_eq!(
        pieces.iter().filter(|p| !p.added).count(),
        12,
        "six levels a boss"
    );
    assert_eq!(sides.windows(2).filter(|w| w[0] != w[1]).count(), 1);
    let plunges = toolpath
        .moves
        .windows(2)
        .filter(|w| w[0].is_rapid() && w[1].is_cut())
        .count();
    assert_eq!(plunges, 2, "one entry a boss");
    let straight_down = cuts(&toolpath)
        .into_iter()
        .filter(|(a, b, fed)| {
            a.xy().distance_to(b.xy()) < 1e-9
                && a.z < 20.0
                && b.z < a.z
                && (*fed - 300.0).abs() < 1e-9
        })
        .count();
    assert_eq!(straight_down, 10, "five steps down a boss");
}

/// A ring that would be cut again exactly where one was cut is not: a
/// V-bit beside a wall is held up by the wall's top edge whatever the
/// level, and near the floor by the floor. The 90° V's rim is 3.175 mm
/// above its tip, so of eleven levels beside a 10 mm wall the four
/// lowest are one ring on the floor.
#[test]
fn a_ring_is_not_cut_twice() {
    let (toolpath, _, pieces) = cut(&boss(), &levels_only("b", "t3", 0.4, 1.0));
    // The levels' own rings; the boss's top is filled as well.
    let pieces: Vec<Piece> = pieces.into_iter().filter(|p| !p.added).collect();
    assert_eq!(pieces.len(), 8);
    let rings: Vec<Vec<Point3>> = pieces.iter().map(|p| points_of(&toolpath, p)).collect();
    for (i, a) in rings.iter().enumerate() {
        for b in &rings[i + 1..] {
            assert!((a[0].z - b[0].z).abs() > 0.5);
        }
    }
    assert_approx_eq!(rings.last().unwrap()[0].z, 5.0, 1e-9);
}

/// The stock to leave moves a ring out by itself and lifts it by
/// itself: beside the boss's wall the 6.35 mm end mill's rings are the
/// radius, the leave and the stand-off from it, and its lowest is the
/// leave above the floor.
#[test]
fn the_leave_is_left_beside_and_above() {
    let project = boss();
    let op = SurfaceFinishOp {
        leave_mm: 0.5,
        ..levels_only("b", "t1", 0.4, 2.0)
    };
    let (toolpath, _, pieces) = cut(&project, &op);
    let surface = Surface::of_finish(&project, &op).unwrap();
    let (fine, _) = surface
        .refined(surface_finish_cell_mm(&project, &op).unwrap())
        .unwrap();
    let off_mm = 3.175 + 0.5 + stand_off_mm(fine.fine_cell_mm());
    let mut lowest_mm = f64::INFINITY;
    // The levels' own rings; the boss's top is filled as well.
    for piece in pieces.iter().filter(|p| !p.added) {
        let points = points_of(&toolpath, piece);
        let least_x = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        assert_approx_eq!(least_x, 20.0 - off_mm, 0.002);
        lowest_mm = points.iter().map(|p| p.z).fold(lowest_mm, f64::min);
    }
    assert_approx_eq!(lowest_mm, 5.5, 1e-9);
}

/// Port of `testWaterlineCumulativeShadowProtectsUpperLevels`: under a
/// mushroom's cap nothing is followed. No part of the cutter is ever
/// under the cap's underside within its edge, while rings are cut
/// below the underside's height beside it.
#[test]
fn what_is_under_an_overhang_is_not_followed() {
    let mushroom = stood(
        shapes::mushroom(4.0, 6.0, 10.0, 2.0, 2.0, 96),
        Point::new(50.0, 40.0),
        5.0,
        24.0,
    );
    for (name, tool, step_over) in FOUR_TOOLS {
        let (toolpath, _, _) = cut(&mushroom.project, &waterline("s", tool, step_over, 1.0));
        let radius_mm = Surface::of_finish(&mushroom.project, &waterline("s", tool, 0.4, 1.0))
            .unwrap()
            .tip()
            .radius_mm();
        let tip = *Surface::of_finish(&mushroom.project, &waterline("s", tool, 0.4, 1.0))
            .unwrap()
            .tip();
        let mut below = 0;
        for at in positions(&toolpath) {
            if at.z < 10.9 {
                below += 1;
            }
            // The part of the cutter over the cap's footprint is above
            // the cap's underside, 11 mm up: its axis, if it is over
            // the cap, is at or above the cap, and otherwise its
            // underside where it crosses the cap's edge is.
            let axis_mm = at.xy().distance_to(mushroom.at);
            if axis_mm - radius_mm < 10.0 {
                let d_mm = (axis_mm - 10.0).max(0.0);
                assert!(
                    at.z + tip.height_mm(d_mm).unwrap() >= 11.0 - 1e-6,
                    "{name}: {at:?} is under the cap"
                );
            }
        }
        assert!(below > 50, "{name}: nothing cut beside the stem's height");
    }
}

/// Port of `testWaterlineRepeatIsStable`.
#[test]
fn generating_twice_gives_the_same_moves() {
    let dome = &three_shapes()[0];
    let op = waterline("s", "t2", 0.5, 1.0);
    let first = generate(&dome.project, &op).unwrap();
    assert_eq!(first, generate(&dome.project, &op).unwrap());
}

// ── S23 to S26 ──────────────────────────────────────────────────────

/// What S24 allows the sweep and how the cutter rides are measured as
/// the Parallel strategy's are (`the_cutter_never_enters_an_exact_shape`
/// there): on the dome, the cone and the wedge with each of the four
/// cutters, rings added, no point of the cutter's true shape is under
/// the shape's closed form, raised by the stock to leave, anywhere
/// along any cutting move, link or plunge (10⁻⁶ mm); and everywhere
/// along every ring the cutter is within 0.10 mm of touching the shape
/// or the floor, measured in space ([`off_the_ground_mm`]). A ring
/// either stands on the surface, as near as the drop puts it, or is
/// held at its level with its rim the stand-off from where the surface
/// reaches that level.
#[test]
fn the_cutter_never_enters_an_exact_shape() {
    let mut failed: Vec<String> = Vec::new();
    for stood in three_shapes() {
        for (name, tool, step_over) in FOUR_TOOLS {
            let mut worst_mm = 0.0_f64;
            for leave_mm in [0.0, 0.5] {
                if leave_mm > 0.0 && name != "ball" {
                    continue;
                }
                let op = SurfaceFinishOp {
                    leave_mm,
                    ..waterline("s", tool, step_over, 1.0)
                };
                let (toolpath, warnings, pieces) = cut(&stood.project, &op);
                assert!(warnings.is_empty(), "{warnings:?}");
                let surface = Surface::of_finish(&stood.project, &op).unwrap();
                let tip = *surface.tip();
                let floor_mm = surface.floor_z_mm();
                let ground =
                    |q: Point| stood.top_mm(q).map_or(floor_mm, |z| z.max(floor_mm)) + leave_mm;
                let found = swept(&toolpath, &tip, &ground);
                if found.deepest_mm > NEVER_UNDER_MM {
                    failed.push(format!(
                        "{} with the {name}: {:.7} mm into the shape at {:?}",
                        stood.shape.name(),
                        found.deepest_mm,
                        found.at
                    ));
                }
                if leave_mm > 0.0 {
                    // Beside a wall the leave is left sideways, which
                    // the ground raised by it does not show.
                    continue;
                }
                let profile = profile_of(&tip);
                let mut off_mm = 0.0_f64;
                let mut worst_at = Point3::default();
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
                            if at.xy().distance_to(last) < 0.4 {
                                continue;
                            }
                            last = at.xy();
                            let here = off_the_ground_mm(&tip, &profile, at, &ground);
                            if here > off_mm {
                                off_mm = here;
                                worst_at = at;
                            }
                        }
                    }
                }
                if off_mm > RIDE_MM {
                    failed.push(format!(
                        "{} with the {name}: a ring {off_mm:.4} mm off the shape",
                        stood.shape.name()
                    ));
                }
                worst_mm = worst_mm.max(off_mm);
                eprintln!(
                    "S24 {} {name}: deepest {:.7}; rings at most {off_mm:.4} mm off the shape, at {worst_at:?}",
                    stood.shape.name(),
                    found.deepest_mm
                );
            }
            eprintln!(
                "S24 TABLE {} {name}: off the shape {worst_mm:.3}",
                stood.shape.name()
            );
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// S23 and a port of `testWaterlineRespectsContainingPocketDepth`: with
/// the model inside the stock, standing above it and reaching through
/// it, no cutting point is below the stock's bottom or the operation's
/// floor, with the warning where the model reaches below; and in a
/// Pocket's recess none is below the Pocket's floor or nearer its walls
/// than the cutter's radius.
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
            let op = waterline("w", tool, step_over, 1.0);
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
            // No ring is above the stock's top: nothing there is
            // material.
            for piece in &pieces {
                for p in points_of(&toolpath, piece) {
                    assert!(p.z <= 20.0 + 1e-9, "{name} {tool}: {p:?}");
                }
            }
        }
    }

    let mut project = wedge_project(Transform::translate(20.0, 30.0));
    add_rect(&mut project, "recess", 18.0, 28.0, 34.0, 24.0);
    project.operations.push(pocket("p1", &["recess"], 12.0));
    for (name, tool, step_over) in FOUR_TOOLS {
        let op = waterline("w", tool, step_over, 1.0);
        let Ok((toolpath, _, _)) = traced(&project, &op, &Limits::DEFAULT) else {
            // The 6.35 mm cutters have no room in a recess 2 mm wider
            // than the model.
            assert!(tool != "t2", "{name}");
            continue;
        };
        hold_contract(&project, &op, &toolpath);
        let radius_mm = Surface::of_finish(&project, &op).unwrap().tip().radius_mm();
        for p in positions(&toolpath) {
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
        if tool == "t2" {
            assert!(positions(&toolpath).iter().any(|p| p.z > 14.0));
        }
    }
}

/// S25, acceptance 186 and the waterline cases of
/// `surfaceRetainedMaterial.test.ts` and `finishSurfaceNeighbours.test.ts`:
/// with a shape to keep out of standing beside the wedge's slope, no
/// point of the cutter's body is inside its column on any cutting move,
/// nor outside the shape the operation cuts within, for each of the
/// four cutters; a ring breaks there and is not lifted over. And a
/// model the operation does not name is kept out of by its outline.
#[test]
fn the_cutters_body_stays_out_of_kept_material() {
    let mut project = wedge_at_20_30();
    add_rect(&mut project, "field", 14.0, 24.0, 44.0, 32.0);
    add_rect(&mut project, "keep", 30.0, 44.0, 8.0, 10.0);
    let plain = wedge_at_20_30();
    for (name, tool, step_over) in FOUR_TOOLS {
        let op = SurfaceFinishOp {
            boundary: inside(&["field"], &["keep"]),
            ..waterline("w", tool, step_over, 1.0)
        };
        let (toolpath, _, pieces) = cut(&project, &op);
        let radius_mm = Surface::of_finish(&project, &op).unwrap().tip().radius_mm();
        let mut nearest_mm = f64::INFINITY;
        for at in positions(&toolpath) {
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
            "{name}: nothing is cut near the shape"
        );
        // Rings are broken, not lifted: no ring's point is higher than
        // the highest without the shape, but for how a piece's steps
        // and merging fall (0.01 mm).
        assert!(pieces.iter().any(|p| !p.closed), "{name}");
        let highest = |toolpath: &Toolpath, pieces: &[Piece]| {
            pieces
                .iter()
                .flat_map(|p| points_of(toolpath, p))
                .map(|p| p.z)
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let (free, _, free_pieces) = cut(&plain, &waterline("w", tool, step_over, 1.0));
        assert!(
            highest(&toolpath, &pieces) <= highest(&free, &free_pieces) + 0.01,
            "{name}: {} over {}",
            highest(&toolpath, &pieces),
            highest(&free, &free_pieces)
        );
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
        let op = waterline("w", tool, step_over, 1.0);
        let (toolpath, _, _) = cut(&project, &op);
        let radius_mm = Surface::of_finish(&project, &op).unwrap().tip().radius_mm();
        let mut nearest_mm = f64::INFINITY;
        for at in positions(&toolpath) {
            let dx = (20.0 - at.x).max(at.x - 50.0).max(0.0);
            let dy = (54.0 - at.y).max(at.y - 74.0).max(0.0);
            nearest_mm = nearest_mm.min(dx.hypot(dy));
        }
        assert!(nearest_mm >= radius_mm - 0.01, "{name}: {nearest_mm}");
    }
}

/// Port of `testWaterlineRespectsTabZRange`, and functional 144: a tab
/// of an enabled Profile, its top at 9 mm, on the wedge's low edge.
/// Inside its footprint no cutting point is below its top, and the
/// rings still cross it: they ride over.
#[test]
fn a_tab_is_ridden_over() {
    let mut project = wedge_at_20_30();
    project.operations.push(profile_outside(&["w"]));
    let op = waterline("w", "t2", 0.5, 1.0);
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

/// S26 on every move: each cutting move, link and plunge is fed
/// `descent_feed_mm_min` of its two ends ([`hold_contract`] holds that
/// of every toolpath here), so none falls faster than the plunge rate;
/// on the cone the ball's rings added on its side and the links down
/// it are slowed; and the toolpath ends at safe Z.
#[test]
fn every_descent_is_fed_as_a_plunge() {
    let (feed, plunge) = (1000.0, 300.0);
    for stood in three_shapes() {
        for (name, tool, step_over) in FOUR_TOOLS {
            let (toolpath, _, _) = cut(&stood.project, &waterline("s", tool, step_over, 1.0));
            let mut slowed = 0;
            for (a, b, fed) in cuts(&toolpath) {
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
            assert!(slowed > 0, "{name}: no descent is slowed");
            assert!(toolpath.moves.last().unwrap().is_rapid());
            assert_approx_eq!(toolpath.moves.last().unwrap().to.z, 29.0, 1e-9);
        }
    }
}

// ── The slope range ─────────────────────────────────────────────────

/// Functional 144, "a Waterline for the steep parts and a Parallel for
/// the rest". On the dome of radius 12 with the 3.175 mm ball, a
/// Waterline from 45° to 90° and a Parallel from 0° to 45° meet at the
/// 45° circle of the ball's path, 9.608 mm from the axis: no ring of
/// the Waterline is more than a cell and a half of the slope's grid
/// (0.3 mm) inside it, no pass of the Parallel as far outside it, and
/// the Waterline's innermost ring is no farther outside it than one
/// level's step in plan there (0.5 mm) and that cell and a half, which
/// is the widest the gap between the two can be.
#[test]
fn a_steep_waterline_meets_a_shallow_parallel() {
    let dome = &three_shapes()[0];
    let steep = SurfaceFinishOp {
        slope_min_deg: Some(45.0),
        slope_max_deg: Some(90.0),
        ..waterline("s", "t2", 0.5, 0.5)
    };
    let shallow = SurfaceFinishOp {
        strategy: FinishStrategy::Parallel,
        slope_min_deg: Some(0.0),
        slope_max_deg: Some(45.0),
        ..steep.clone()
    };
    let circle_mm = (12.0 + 1.5875) * std::f64::consts::FRAC_1_SQRT_2;
    let cells_mm = 1.5 * 1.5875 / 8.0;
    let (toolpath, warnings, pieces) = cut(&dome.project, &steep);
    assert!(warnings.is_empty(), "{warnings:?}");
    let innermost_mm = pieces
        .iter()
        .flat_map(|p| points_of(&toolpath, p))
        .map(|p| p.xy().distance_to(dome.at))
        .fold(f64::INFINITY, f64::min);
    let (passes, _) = crate::surface::generate_surface_finish(&dome.project, &shallow).unwrap();
    // The Parallel's passes on the dome, not on the flat floor round
    // it, which is in its range too: within the dome and the ball's
    // radius.
    let outermost_mm = positions(&passes)
        .iter()
        .map(|p| p.xy().distance_to(dome.at))
        .filter(|rho| *rho < 12.0 + 1.5875 - cells_mm)
        .fold(0.0, f64::max);
    eprintln!(
        "SLOPE: the Waterline's innermost ring {innermost_mm:.3} mm and the Parallel's outermost point {outermost_mm:.3} mm from the axis; the 45° circle at {circle_mm:.3}"
    );
    assert!(innermost_mm >= circle_mm - cells_mm, "{innermost_mm}");
    assert!(innermost_mm <= circle_mm + 0.5 + cells_mm, "{innermost_mm}");
    assert!(outermost_mm <= circle_mm + cells_mm, "{outermost_mm}");
    assert!(outermost_mm >= circle_mm - cells_mm, "{outermost_mm}");

    // A range no surface is in: the warning, and no moves.
    let none = SurfaceFinishOp {
        slope_min_deg: Some(89.9),
        ..steep
    };
    let (toolpath, warnings) = generate(&dome.project, &none).unwrap();
    assert!(toolpath.moves.is_empty());
    assert!(
        warnings
            .iter()
            .any(|w| w.code() == WarningCode::SurfaceSlopeEmpty)
    );
}

// ── What is refused, what is warned of, and the bounds on the work ──

/// A Waterline has its own things to refuse: cutting both ways and a
/// step-down that is not set or not a size. A ball nose with a scallop height takes its levels from it,
/// `spacing · sin(30°)` (upstream's `finishScallopWaterlineStepdown`),
/// and needs no step-down.
#[test]
fn what_a_waterline_cannot_do_is_refused() {
    let project = boss();
    let op = waterline("b", "t2", 0.5, 1.0);
    let refused = |op: SurfaceFinishOp| generate(&project, &op).unwrap_err();
    let both = refused(SurfaceFinishOp {
        direction: FinishDirection::BothWays,
        ..op.clone()
    });
    assert!(
        matches!(both, CamError::SurfaceRingDirection { .. }),
        "{both:?}"
    );
    assert_eq!(
        both.to_string(),
        "operation `o3` is a Waterline set to cut both ways, which only a Parallel finish can: its rings are cut one way round the model; set direction to conventional or climb"
    );
    // The cleanup is built (slice 18) and cut before the rings by
    // `generate_surface_finish`, which gives the strategy the operation
    // without it: the rings are the same whether it is set or not, and
    // nothing here refuses it.
    let with_cleanup = SurfaceFinishOp {
        cleanup: Some(Cleanup {
            walls: true,
            floors: false,
        }),
        ..op.clone()
    };
    assert_eq!(
        generate(&project, &with_cleanup).expect("not refused").0,
        generate(&project, &op).unwrap().0
    );
    // The V-bit records no step-down of its own.
    let unset = refused(SurfaceFinishOp {
        step_down_mm: None,
        ..waterline("b", "t3", 0.4, 1.0)
    });
    assert!(
        matches!(unset, CamError::MissingStepDown { .. }),
        "{unset:?}"
    );
    let zero = refused(SurfaceFinishOp {
        step_down_mm: Some(0.0),
        ..op.clone()
    });
    assert!(matches!(zero, CamError::InvalidStepDown { .. }), "{zero:?}");

    let scalloped = SurfaceFinishOp {
        scallop_height_mm: Some(0.05),
        step_down_mm: None,
        ..levels_only("b", "t2", 0.5, 1.0)
    };
    let (_, _, pieces) = cut(&project, &scalloped);
    let spacing_mm = scallop::scallop_height_to_spacing_mm(1.5875, 0.05).unwrap();
    let mut levels: Vec<f64> = pieces.iter().map(|p| p.bound_mm).collect();
    levels.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    assert_approx_eq!(levels[0] - levels[1], spacing_mm * 0.5, 1e-9);
}

/// A scallop height with *Slope from* 0 (the book's writer's finding):
/// the step-down was `spacing · sin 0° = 0` and the operation was
/// refused as an invalid step-down. A least slope of 0 is every slope,
/// so the step-down is reckoned at 30° as with none; and a step-down
/// that still comes out under [`MIN_WATERLINE_STEP_DOWN_MM`], typed or
/// from a scallop height at a slope of a degree, is refused by name
/// before any level is laid.
#[test]
fn a_scallop_height_with_slope_from_zero_steps_soundly() {
    let project = boss();
    let spacing_mm = scallop::scallop_height_to_spacing_mm(1.5875, 0.05).unwrap();
    let op = SurfaceFinishOp {
        scallop_height_mm: Some(0.05),
        step_down_mm: None,
        slope_min_deg: Some(0.0),
        slope_max_deg: Some(90.0),
        ..levels_only("b", "t2", 0.5, 1.0)
    };
    let (_, _, pieces) = cut(&project, &op);
    let mut levels: Vec<f64> = pieces
        .iter()
        .filter(|p| !p.added)
        .map(|p| p.bound_mm)
        .collect();
    levels.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    assert_approx_eq!(levels[0] - levels[1], spacing_mm * 0.5, 1e-9);

    let refused = |op: SurfaceFinishOp| {
        generate_within(&project, &op, &Limits::DEFAULT).expect_err("refused")
    };
    for (what, op) in [
        (
            "a scallop height at a degree",
            SurfaceFinishOp {
                scallop_height_mm: Some(0.001),
                slope_min_deg: Some(1.0),
                ..op.clone()
            },
        ),
        (
            "a typed step-down",
            SurfaceFinishOp {
                scallop_height_mm: None,
                step_down_mm: Some(MIN_WATERLINE_STEP_DOWN_MM / 2.0),
                ..op.clone()
            },
        ),
    ] {
        let err = refused(op);
        assert!(
            matches!(
                err,
                CamError::SurfaceStepDownTooSmall { step_down_mm, min_mm, .. }
                    if step_down_mm < min_mm && (min_mm - MIN_WATERLINE_STEP_DOWN_MM).abs() < 1e-12
            ),
            "{what}: {err:?}"
        );
        assert!(err.to_string().contains("step-down"), "{what}: {err}");
    }
}

/// Design, "Surface Finish: Waterline and Constant scallop": a tapered
/// ball nose's scallop height sets a Waterline's step-down by its tip's
/// radius while the ridge is inside the ball, `h < r_tip · (1 − sin
/// taper)`, as it sets a Parallel's and a Constant scallop's spacing
/// (`a_tapered_ball_nose_uses_its_tip_radius`), and then
/// `spacing · sin(Slope from, or 30°)`; past that the step-down is the
/// field's and `surface_scallop_not_used` names the height the ball ends
/// at. The fine tapered ball nose `t4`: a 1.143 mm ball, 6.7° a side.
#[test]
fn a_tapered_ball_nose_steps_down_by_its_tip_radius() {
    let project = boss();
    let tip_mm = 1.143;
    let ball_ends_mm = tip_mm * (1.0 - 6.7_f64.to_radians().sin());
    let tool = project
        .tools
        .iter()
        .find(|t| t.id.as_str() == "t4")
        .unwrap();
    let not_used = |warnings: &[Warning]| {
        warnings
            .iter()
            .filter(|w| w.code() == WarningCode::SurfaceScallopNotUsed)
            .cloned()
            .collect::<Vec<_>>()
    };
    // The step-down the levels are laid with: a tapered ball nose's
    // rim stands far above its tip, so its rings on the boss are few and
    // their bounds are not the levels.
    let step_down =
        |op: &SurfaceFinishOp| step_down_of(op, &Setup::of(&project, op).unwrap()).unwrap();
    let op = |height_mm: f64, slope_min_deg: Option<f64>| SurfaceFinishOp {
        scallop_height_mm: Some(height_mm),
        slope_min_deg,
        slope_max_deg: slope_min_deg.map(|_| 90.0),
        ..levels_only("b", "t4", 0.25, 1.0)
    };
    // Inside the ball: the tip's radius, and nothing said.
    for (height_mm, slope_min_deg, sine) in [
        (0.05, None, 0.5),
        (0.05, Some(60.0), 60.0_f64.to_radians().sin()),
    ] {
        let spacing_mm = 2.0 * (2.0 * tip_mm * height_mm - height_mm * height_mm).sqrt();
        let asked = op(height_mm, slope_min_deg);
        let set = scallop_step_down_mm(tool, &asked).expect("the scallop height sets it");
        assert_approx_eq!(set, spacing_mm * sine, 1e-12);
        assert_approx_eq!(step_down(&asked), spacing_mm * sine, 1e-12);
        let (_, warnings, _) = cut(&project, &asked);
        assert_eq!(not_used(&warnings), [], "{slope_min_deg:?}");
    }
    // Past it: the field's step-down, and why.
    let past = op(1.05, None);
    assert_eq!(scallop_step_down_mm(tool, &past), None);
    assert_approx_eq!(step_down(&past), 1.0, 1e-12);
    let (_, warnings, _) = cut(&project, &past);
    let [
        Warning::SurfaceScallopNotUsed {
            ball_height_mm: Some(named),
            scallop_height_mm,
            ..
        },
    ] = &not_used(&warnings)[..]
    else {
        panic!("{warnings:?}");
    };
    assert_approx_eq!(*named, ball_ends_mm, 1e-9);
    assert_approx_eq!(*scallop_height_mm, 1.05, 1e-12);
}

/// Port of `test_the_budget_refuses_a_mesh_it_cannot_bound`: a tube
/// with 52 000 teeth round it has more corners at a level than a
/// Waterline may work with, and thinning cannot take a tooth off. It is
/// refused with the level, the count and what to do about a mesh, never
/// cut short. Upstream's tube has 13 000 teeth against its 12 000; the
/// limit is 50 000 here since 2026-12-11 (`WATERLINE_SECTION_BUDGET`).
#[test]
fn a_mesh_too_dense_at_a_level_is_refused() {
    let count = 52_000_u32;
    let mut positions = Vec::new();
    for z in [0.0, 4.0] {
        for k in 0..count {
            let a = f64::from(k) * std::f64::consts::TAU / f64::from(count);
            let r = if k % 2 == 1 { 14.9 } else { 15.0 };
            positions.push(Point3::new(r * a.cos(), r * a.sin(), z));
        }
    }
    let mut triangles = Vec::new();
    for k in 0..count {
        let next = (k + 1) % count;
        triangles.push([k, next, count + next]);
        triangles.push([k, count + next, count + k]);
    }
    for k in 1..count - 1 {
        triangles.push([0, k + 1, k]);
        triangles.push([count, count + k, count + k + 1]);
    }
    let mesh = TriMesh::new(positions, triangles).unwrap();
    let mut project = bare_project(100.0, 80.0, 10.0);
    project.models.push(mesh_model("m1", &mesh));
    place(
        &mut project,
        "tube",
        Some("m1"),
        vec![crate::surface::tests::hull(&mesh)],
        Transform::translate(50.0, 40.0),
        Some((2.0, 6.0)),
    );
    let refused = generate(&project, &waterline("tube", "t2", 0.5, 1.0)).unwrap_err();
    assert!(
        matches!(
            refused,
            CamError::SurfaceTooDense {
                vertices,
                budget: 50_000,
                model: crate::error::DenseModel::Mesh,
                ..
            } if vertices > 50_000
        ),
        "{refused:?}"
    );
}

/// The bounds on a Waterline's work, each tried by lowering it
/// ([`Limits`]): too many levels, too many rings at one level, rings
/// too long to follow and too many moves are refused before the work is
/// done, with what there is too much of ([`CamError::SurfaceTooManyLevels`],
/// [`CamError::SurfaceTooFine`]); a tiny step-down is refused by the
/// limit every operation has.
#[test]
fn too_much_work_is_refused() {
    let project = boss();
    let op = waterline("b", "t2", 0.5, 1.0);
    let within = |limits: Limits| generate_within(&project, &op, &limits);
    assert!(within(Limits::DEFAULT).is_ok());
    let levels = within(Limits {
        levels: 5,
        ..Limits::DEFAULT
    })
    .unwrap_err();
    assert!(
        matches!(
            levels,
            CamError::SurfaceTooManyLevels {
                levels: 11,
                limit: 5,
                ..
            }
        ),
        "{levels:?}"
    );
    let tiny = generate(
        &project,
        &SurfaceFinishOp {
            step_down_mm: Some(1e-4),
            ..op.clone()
        },
    )
    .unwrap_err();
    // A step-down this small is refused by name before any level is
    // laid (`MIN_WATERLINE_STEP_DOWN_MM`); the 10,000 levels still bound
    // a model tall enough at the least step-down.
    assert!(
        matches!(tiny, CamError::SurfaceStepDownTooSmall { .. }),
        "{tiny:?}"
    );
    for (limits, named) in [
        (
            Limits {
                rings_per_level: 0,
                ..Limits::DEFAULT
            },
            "rings at one level",
        ),
        (
            Limits {
                heights: 1_000,
                ..Limits::DEFAULT
            },
            "heights along its rings",
        ),
        (
            Limits {
                points: 100,
                ..Limits::DEFAULT
            },
            "toolpath points",
        ),
    ] {
        let refused = within(limits).unwrap_err();
        assert!(
            matches!(refused, CamError::SurfaceTooFine { what, .. } if what == named),
            "{named}: {refused:?}"
        );
    }
}

/// Functional 148 and ports of `testOverBudgetCoarseningIsProportionalAndAnnounced`,
/// `testBudgetIsSilentWhenItDoesNotBind`, `testRefinementIsNotSpentTopDown`
/// and `testWaterlineAdaptiveSubdivisionIsBounded`. The levels' own
/// rings are never left out; the rings added between them are spaced
/// wider when following them all would take more heights than one
/// operation may read, with the warning that says both spacings, and
/// the wider spacing is used on every band alike, the top's among them.
/// And they stop at the most one operation may add, with the warning
/// that says how many were.
#[test]
fn added_rings_are_held_to_their_limits() {
    let dome = &three_shapes()[0];
    let op = waterline("s", "t2", 0.1, 1.0);
    let length_mm = |toolpath: &Toolpath, pieces: &[Piece], added: bool| {
        pieces
            .iter()
            .filter(|p| p.added == added)
            .flat_map(|p| {
                points_of(toolpath, p)
                    .windows(2)
                    .map(|w| w[0].xy().distance_to(w[1].xy()))
                    .collect::<Vec<f64>>()
            })
            .sum::<f64>()
    };
    let (free, warnings, free_pieces) = cut(&dome.project, &op);
    assert!(warnings.is_empty(), "the limits do not bind: {warnings:?}");
    let level_mm = length_mm(&free, &free_pieces, false);
    let added_mm = length_mm(&free, &free_pieces, true);
    assert!(added_mm > level_mm, "{added_mm} mm added to {level_mm}");

    // Room for the levels' rings and a third of the added ones.
    let limits = Limits {
        heights: ((level_mm + added_mm / 3.0) / FOLLOW_STEP_MM) as u64,
        ..Limits::DEFAULT
    };
    let (toolpath, warnings, pieces) = traced(&dome.project, &op, &limits).unwrap();
    hold_contract(&dome.project, &op, &toolpath);
    let [
        Warning::SurfaceRefinementCoarsened {
            requested_mm,
            effective_mm,
            ..
        },
    ] = &warnings[..]
    else {
        panic!("{warnings:?}");
    };
    assert_approx_eq!(*requested_mm, 0.3175, 1e-9);
    // Three times as far apart, as near as the estimate of their length
    // is.
    assert!(
        *effective_mm > 2.5 * 0.3175 && *effective_mm < 3.6 * 0.3175,
        "{effective_mm}"
    );
    assert_approx_eq!(length_mm(&toolpath, &pieces, false), level_mm, 1e-6);
    let coarse_mm = length_mm(&toolpath, &pieces, true);
    assert!(
        coarse_mm < 0.45 * added_mm && coarse_mm > 0.2 * added_mm,
        "{coarse_mm}"
    );
    // The crown is still covered, wider: not spent from the top down.
    let nearest_top = pieces
        .iter()
        .filter(|p| p.added)
        .flat_map(|p| points_of(&toolpath, p))
        .map(|p| p.xy().distance_to(dome.at))
        .fold(f64::INFINITY, f64::min);
    assert!(nearest_top <= *effective_mm + 0.01, "{nearest_top}");

    let limits = Limits {
        refinement_rings: 7,
        ..Limits::DEFAULT
    };
    let (toolpath, warnings, pieces) = traced(&dome.project, &op, &limits).unwrap();
    hold_contract(&dome.project, &op, &toolpath);
    assert_eq!(
        warnings,
        vec![Warning::SurfaceRefinementTruncated {
            op: op.id.clone(),
            rings: 7
        }]
    );
    assert_eq!(pieces.iter().filter(|p| p.added).count(), 7);
    assert_approx_eq!(length_mm(&toolpath, &pieces, false), level_mm, 1e-6);
}

/// After slice 21: a ring's corners within 0.002 mm of the chord
/// between the corners kept either side are one move, as Constant
/// scallop's curves' are. A drum of 1440 sides, radius 12 and 10 high,
/// has a ring of as many corners at every level, a nineteenth of a
/// millimetre apart and nearly in line; beside its wall an end mill's
/// ring is level, so its moves are its corners in plan, and a circle of
/// the ring's radius is within 0.002 mm of chords of half a millimetre,
/// about 200 of them.
/// Each ring's points are still on its circle, the cutter's radius and
/// the stand-off off the wall (within 0.012 mm, as acceptance 180 holds
/// a cone's), and every move is held to the drop over every step of it
/// ([`cut`]'s contract).
#[test]
fn a_rings_corners_in_line_are_one_chord() {
    let sides = 1440;
    let drum = stood(
        shapes::stepped_mesa(&[(12.0, 10.0)], sides),
        Point::new(50.0, 40.0),
        5.0,
        24.0,
    );
    let op = levels_only("s", "t1", 0.4, 2.0);
    let (toolpath, _, pieces) = cut(&drum.project, &op);
    let surface = Surface::of_finish(&drum.project, &op).unwrap();
    let (fine, _) = surface
        .refined(surface_finish_cell_mm(&drum.project, &op).unwrap())
        .unwrap();
    let want_mm = 12.0 + surface.tip().radius_mm() + stand_off_mm(fine.fine_cell_mm());
    let rings: Vec<&Piece> = pieces
        .iter()
        .filter(|p| !p.added && p.closed && p.bound_mm > 5.5)
        .collect();
    assert!(rings.len() >= 4, "{}", rings.len());
    for piece in rings {
        let points = points_of(&toolpath, piece);
        // 318 before; a circle of its radius within 0.002 mm of its
        // chords needs 194.
        assert!(points.len() <= 220, "a ring of {} points", points.len());
        for p in &points {
            assert_approx_eq!(p.xy().distance_to(drum.at), want_mm, 0.012);
        }
    }
}
