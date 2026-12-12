// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/roughSurface.test.ts
//   src/engine/toolpaths/roughSurfaceNeighbours.test.ts
//   src/engine/toolpaths/surfaceStepdown3dFloorLevels.test.ts
//   src/engine/toolpaths/surfaceStepdown3dDecimation.test.ts

//! Tests of Surface Rough (`docs/specs/phase-7/design.md`, "Test plan →
//! Rough"). Each test that is a port names the upstream test it is of;
//! the rest are DreamCarve's own, on the emitted moves (S23 to S26).
//!
//! Re-derived for Y-up: every assertion here is on heights, distances
//! and areas, so nothing changes sign. The shapes are
//! `dc_geometry::mesh::shapes`' exact ones, not upstream's frustums.
//!
//! Upstream cases not ported, and why: the helix and region-mask entry
//! cases, slot feed and engagement telemetry, tangent links, wall
//! cleanup, seeded offset and trochoidal (DreamCarve's rough has none of
//! those: entries and links are the Pocket code's, tested there); the
//! add-feature cases (`AvoidsSurroundingAddFeature`,
//! `IgnoresContainingBaseFeature`, `UsesContainingAddTopAsEmbeddedModelFloor`,
//! `IgnoresTightBaseWhenPocketLimitsEnvelope`, the split pocket depths
//! and the raised add of the neighbours file), since DreamCarve has no
//! add and subtract features; the legacy model format and mixed-target
//! cases, which are about upstream's project file; the decimation
//! file's ring-simplifier and containment cases, which slice 8 ported
//! with `section`; and `quantized_depth_map_collapses_to_the_stepdown`,
//! which `a_flat_gets_its_own_level` covers by its area rule.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]

use super::*;
use crate::heightfield::{Cutter, Heightfield};
use crate::run::{RunLabel, ToolRun};
use crate::surface::tests::{
    bare_project, but_freed, mesh_model, place, rect, rough_of, stood, wedge_at_20_30,
};
use crate::test_support::assert_safe;
use crate::{FeedField, WarningCode};
use dc_geometry::mesh::shapes::{self, ExactShape};
use dc_geometry::{Point3, Polyline, Rect, Transform, TriMesh, Vertex, assert_approx_eq};
use dc_project::Depth;
use dc_project::test_support::{relief_project, sample_pocket, sample_surface_rough, sample_tab};
use dc_project::{
    Board, Boundary, CutDirection, Entry, Operation, OperationId, PocketOp, Side, ToolId,
};

/// The 6.35 mm end mill's radius.
const R: f64 = 3.175;

/// How far in plan a cutter may be found inside the model grown by the
/// leave before S24 is broken, mm: the tolerance of the booleans that
/// make a level's area, a tenth of the 0.01 mm S24 itself allows.
const S24_SLACK_MM: f64 = 0.001;

/// The grid the cut is simulated on, mm.
const GRID_MM: f64 = 0.25;

/// The stepped mesa of the exact shapes: flats at 4, 9 and 15 mm, of
/// radius 20, 13 and 6.
fn mesa() -> ExactShape {
    shapes::stepped_mesa(&[(20.0, 4.0), (13.0, 9.0), (6.0, 15.0)], 32)
}

/// The mushroom of the exact shapes: a stem of radius 5 to 10 mm and a
/// cap of radius 14 over it.
fn mushroom() -> ExactShape {
    shapes::mushroom(5.0, 10.0, 14.0, 3.0, 4.0, 32)
}

/// A Surface Rough of instance `s` with the end mill, leaving nothing.
fn rough() -> SurfaceRoughOp {
    rough_of(&["s"])
}

/// The Z of every level `toolpath` cuts at, highest first: the heights
/// of its level cutting moves.
fn levels_cut(toolpath: &Toolpath) -> Vec<f64> {
    let mut zs: Vec<f64> = level_cuts(toolpath).iter().map(|(a, _)| a.z).collect();
    zs.sort_by(|a, b| b.total_cmp(a));
    zs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    zs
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

/// Every point a cutting move of `toolpath` ends at or starts from.
fn cut_points(toolpath: &Toolpath) -> Vec<Point3> {
    toolpath
        .moves
        .windows(2)
        .filter(|w| w[1].is_cut())
        .flat_map(|w| [w[0].to, w[1].to])
        .collect()
}

/// What `toolpath` leaves of stock `thickness_mm` thick, cut with a flat
/// cutter of `radius_mm`, on a grid of [`GRID_MM`] over the stock grown
/// by 10 mm.
fn simulated(toolpath: &Toolpath, radius_mm: f64, thickness_mm: f64) -> Heightfield {
    let bounds = Rect {
        min: Point::new(-10.0, -10.0),
        max: Point::new(110.0, 90.0),
    };
    let mut field = Heightfield::new(bounds, GRID_MM, thickness_mm, None);
    let run = ToolRun {
        label: RunLabel::Main,
        tool: ToolId::new("t1"),
        toolpath: toolpath.clone(),
        board: Board::Female,
    };
    field.cut_runs(&[run], |_| Cutter::Flat { radius_mm });
    field
}

/// S24 on `toolpath`: how far, mm, the cut goes below the model grown
/// by the leave, at its worst, and where. The cut is the flat cutter of
/// `radius_mm` swept along every cutting move ([`Heightfield`], exact
/// for straight moves at each grid point). The model grown by the leave
/// is, over a point, the highest the model is within `leave_radial_mm`
/// of it, raised by `leave_axial_mm`. A point counts only when the cut
/// is below that at every point within [`S24_SLACK_MM`] of it too.
fn deepest_gouge(
    toolpath: &Toolpath,
    radius_mm: f64,
    leaves_mm: (f64, f64),
    thickness_mm: f64,
    top_mm: &dyn Fn(Point) -> Option<f64>,
) -> (f64, Point) {
    let (leave_radial_mm, leave_axial_mm) = leaves_mm;
    let field = simulated(toolpath, radius_mm, thickness_mm);
    let around = |p: Point, r_mm: f64| {
        (0..16).map(move |k| {
            let a = f64::from(k) * std::f64::consts::TAU / 16.0;
            Point::new(p.x + r_mm * a.cos(), p.y + r_mm * a.sin())
        })
    };
    // The model grown by the leave, over `p`.
    let grown = |p: Point| -> Option<f64> {
        let beside = (leave_radial_mm > 0.0)
            .then(|| around(p, leave_radial_mm).chain(around(p, leave_radial_mm / 2.0)));
        std::iter::once(p)
            .chain(beside.into_iter().flatten())
            .filter_map(top_mm)
            .reduce(f64::max)
            .map(|z| z + leave_axial_mm)
    };
    let (nx, ny) = field.size();
    let mut worst = (0.0_f64, Point::default());
    for i in 0..nx {
        for j in 0..ny {
            let cut_mm = field.z_mm(i, j);
            if cut_mm >= thickness_mm - 1e-9 {
                continue;
            }
            let p = field.sample(i, j);
            let below = |q: Point| grown(q).map_or(0.0, |model_mm| (model_mm - cut_mm).max(0.0));
            // Nearly every point is clear where it is.
            if below(p) <= 0.0 {
                continue;
            }
            let by_mm = std::iter::once(p)
                .chain(around(p, S24_SLACK_MM))
                .map(|q| grown(q).map_or(0.0, |model_mm| (model_mm - cut_mm).max(0.0)))
                .fold(f64::INFINITY, f64::min);
            if by_mm > worst.0 {
                worst = (by_mm, p);
            }
        }
    }
    worst
}

/// How many grid points two cuts of one stock differ at by more than a
/// micron, and how many either cut at all.
fn differing(a: &Heightfield, b: &Heightfield, thickness_mm: f64) -> (usize, usize) {
    let (nx, ny) = a.size();
    let mut differ = 0;
    let mut cut = 0;
    for i in 0..nx {
        for j in 0..ny {
            let (za, zb) = (a.z_mm(i, j), b.z_mm(i, j));
            if za < thickness_mm - 1e-9 || zb < thickness_mm - 1e-9 {
                cut += 1;
            }
            if (za - zb).abs() > 1e-3 {
                differ += 1;
            }
        }
    }
    (differ, cut)
}

/// Generates `op` on `project` and holds the toolpath to S1 to S7 and
/// S26 as every generator's is held ([`assert_safe`]): rapids at safe Z
/// or straight down in the air, a feed on every cutting move, plunges at
/// the plunge rate, descents no faster, nothing below the stock bottom.
fn generated(project: &Project, op: &SurfaceRoughOp) -> (Toolpath, Vec<Warning>) {
    let (toolpath, warnings) = generate(project, op).unwrap();
    assert_safe(&toolpath, project, &Operation::SurfaceRough(op.clone()));
    (toolpath, warnings)
}

/// Design step 1, and upstream's `generateStepLevels`: from the top down
/// by the step, the top itself not a level, the floor always the last,
/// however thin the last step is.
#[test]
fn levels_step_down_and_end_on_the_floor() {
    let zs = |levels: Vec<RoughLevel>| levels.iter().map(|l| l.z_mm).collect::<Vec<_>>();
    assert_eq!(
        zs(levels_of(20.0, 5.0, 4.0, &[]).unwrap()),
        [16.0, 12.0, 8.0, 5.0]
    );
    // A step that lands on the floor is the floor once.
    assert_eq!(
        zs(levels_of(20.0, 4.0, 4.0, &[]).unwrap()),
        [16.0, 12.0, 8.0, 4.0]
    );
    // A step deeper than everything: the floor alone.
    assert_eq!(zs(levels_of(20.0, 5.0, 40.0, &[]).unwrap()), [5.0]);
    // Nothing between the top and the floor: no level.
    assert_eq!(levels_of(5.0, 5.0, 1.0, &[]).unwrap(), []);
    assert_eq!(levels_of(5.0, 7.0, 1.0, &[]).unwrap(), []);
    // A step that is not a size, or too many levels, is refused.
    assert_eq!(levels_of(20.0, 5.0, 0.0, &[]), Err(LevelsRefused::Step));
    assert_eq!(
        levels_of(20.0, 5.0, f64::NAN, &[]),
        Err(LevelsRefused::Step)
    );
    assert_eq!(
        levels_of(20.0, 0.0, 1e-6, &[]),
        Err(LevelsRefused::TooMany(20_000_000))
    );
    // Flats: between the steps, marked; one a step lands on is that
    // step, marked; one at the top or under the floor is not a level.
    let levels = levels_of(20.0, 5.0, 4.0, &[9.0, 12.000_000_4, 20.0, 3.0, 5.0]).unwrap();
    assert_eq!(zs(levels.clone()), [16.0, 12.0, 9.0, 8.0, 5.0]);
    assert_eq!(
        levels.iter().map(|l| l.flat).collect::<Vec<_>>(),
        [false, true, true, false, true]
    );

    // On the wedge, 5 to 15 mm in 20 mm stock with the tool's 2 mm
    // step: every level a step apart from the stock top, and the floor.
    let project = wedge_at_20_30();
    let (toolpath, warnings) = generated(&project, &rough_of(&["w"]));
    assert_eq!(warnings, []);
    assert_eq!(
        levels_cut(&toolpath),
        [18.0, 16.0, 14.0, 12.0, 10.0, 8.0, 6.0, 5.0]
    );
}

/// A security review's finding: the limit on levels holds for the
/// levels a model's flats ask for with the step-downs', counted after
/// they are merged, and a model over it is refused with the count and
/// the limit, never cut with levels left out.
#[test]
fn too_many_levels_are_refused() {
    // Flats every 0.001 mm above a 10 mm step's level: with the two
    // step levels (10 and 0), `count` flats make `count + 2` levels.
    let flats = |count: usize| -> Vec<f64> {
        (1..=count)
            .map(|k| 10.0 + 0.001 * f64::from(u32::try_from(k).unwrap()))
            .collect()
    };
    let at_limit = levels_of(20.0, 0.0, 10.0, &flats(MAX_LEVELS - 2)).unwrap();
    assert_eq!(at_limit.len(), MAX_LEVELS);
    assert_eq!(
        levels_of(20.0, 0.0, 10.0, &flats(MAX_LEVELS - 1)),
        Err(LevelsRefused::TooMany(MAX_LEVELS + 1))
    );
    // Flats that are one level with a step or with each other are not
    // counted twice.
    let same = vec![10.0; MAX_LEVELS * 2];
    assert_eq!(levels_of(20.0, 0.0, 10.0, &same).unwrap().len(), 2);

    // A mesh of flats, each a 6 mm square (36 mm², over the cutter's
    // disc) at a height of its own, 0.0015 mm apart from 1 mm up.
    let staircase = |count: u32| {
        let mut positions = Vec::new();
        let mut triangles = Vec::new();
        for k in 0..count {
            let z = 1.0 + 0.0015 * f64::from(k);
            let base = u32::try_from(positions.len()).unwrap();
            for (x, y) in [(0.0, 0.0), (6.0, 0.0), (6.0, 6.0), (0.0, 6.0)] {
                positions.push(Point3::new(x, y, z));
            }
            triangles.push([base, base + 1, base + 2]);
            triangles.push([base, base + 2, base + 3]);
        }
        let mesh = TriMesh::new(positions, triangles).unwrap();
        let mut project = bare_project(100.0, 80.0, 20.0);
        project.models.push(mesh_model("m1", &mesh));
        let top_mm = mesh.bounds().height_mm();
        place(
            &mut project,
            "s",
            Some("m1"),
            vec![rect(6.0, 6.0)],
            Transform::translate(40.0, 30.0),
            Some((1.0, 1.0 + top_mm)),
        );
        project
    };
    let limit = u32::try_from(MAX_LEVELS).unwrap();
    let error = generate(&staircase(limit + 50), &rough()).unwrap_err();
    let CamError::SurfaceTooManyLevels { op, levels, limit } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(op.as_str(), "o2");
    assert_eq!(*limit, MAX_LEVELS);
    assert!(*levels > MAX_LEVELS, "{levels}");
    assert_eq!(
        error.to_string(),
        format!(
            "operation `o2` would cut at {levels} levels, over the limit of 10000; use a larger step-down, or a model with fewer flat steps"
        )
    );
    // A model with a few flats of its own is not refused for them: its
    // surface is found and its levels counted (the open staircase then
    // has no section, which is its own warning).
    let few = Surface::of_rough(&staircase(40), &rough()).unwrap();
    assert_eq!(flats_mm(&few, R).len(), 40);
}

/// Acceptance 176 on the stepped mesa, and upstream's
/// `test_plateau_over_the_tool_disc_keeps_its_level`,
/// `test_plateau_under_the_tool_disc_earns_no_level`,
/// `test_the_bound_tracks_stock_to_leave_radial` and
/// `test_a_plateau_split_below_z_tolerance_counts_once`
/// (`surfaceStepdown3dFloorLevels.test.ts`): a flat as large as the
/// cutter's disc gets a level at its own height, raised by what is left
/// above; a smaller one does not.
#[test]
fn a_flat_gets_its_own_level() {
    // The mesa stands on the stock bottom in 18 mm stock: flats at 4, 9
    // and 15 mm, none on a 2 mm step from 18.
    let stood = stood(mesa(), Point::new(50.0, 40.0), 0.0, 18.0);
    let (toolpath, warnings) = generated(&stood.project, &rough());
    assert_eq!(but_freed(&warnings), []);
    assert_eq!(
        levels_cut(&toolpath),
        [16.0, 15.0, 14.0, 12.0, 10.0, 9.0, 8.0, 6.0, 4.0, 2.0, 0.0]
    );
    // With 0.5 mm left above, each flat's level is that much higher.
    let leaving = SurfaceRoughOp {
        leave_axial_mm: 0.5,
        ..rough()
    };
    let (toolpath, _) = generated(&stood.project, &leaving);
    assert_eq!(
        levels_cut(&toolpath),
        [
            16.0, 15.5, 14.0, 12.0, 10.0, 9.5, 8.0, 6.0, 4.5, 4.0, 2.0, 0.5
        ]
    );

    // The area rule, on a block with a square recess in its top: the
    // recess floor is a flat of `side²`, and the cutter's disc is
    // π · 3.175² = 31.67 mm², a square of side 5.63.
    let flats_of = |side_mm: f64, leave_mm: f64, split_mm: f64| {
        let block = recessed_block(side_mm, split_mm);
        let mut project = bare_project(100.0, 80.0, 20.0);
        project.models.push(mesh_model("m1", &block));
        place(
            &mut project,
            "s",
            Some("m1"),
            vec![rect(30.0, 30.0)],
            Transform::translate(30.0, 20.0),
            Some((0.0, 12.0)),
        );
        let op = SurfaceRoughOp {
            leave_radial_mm: leave_mm,
            ..rough()
        };
        let surface = Surface::of_rough(&project, &op).unwrap();
        flats_mm(&surface, R + leave_mm)
    };
    let has = |flats: &[f64], z_mm: f64| flats.iter().any(|z| (z - z_mm).abs() < 1e-6);
    assert!(has(&flats_of(5.8, 0.0, 0.0), 7.0));
    assert!(!has(&flats_of(5.4, 0.0, 0.0), 7.0));
    // 0.2 mm left beside the model makes the disc 35.8 mm².
    assert!(!has(&flats_of(5.8, 0.2, 0.0), 7.0));
    // Two halves 5 × 10⁻⁷ mm apart in height are one flat: each alone is
    // under the bound the whole clears.
    assert!(has(&flats_of(6.0, 0.0, 5e-7), 7.0));
    // The block's own top and bottom are flats too.
    assert!(has(&flats_of(5.8, 0.0, 0.0), 12.0));
    assert!(has(&flats_of(5.8, 0.0, 0.0), 0.0));
}

/// A 30 × 30 × 12 mm block with a square recess `side_mm` wide in the
/// middle of its top, its floor at 7 mm in two triangles, the second
/// `split_mm` higher. Only the faces a flat is found from: the top round
/// the recess, the recess floor and the bottom.
fn recessed_block(side_mm: f64, split_mm: f64) -> TriMesh {
    let (lo, hi) = (15.0 - side_mm / 2.0, 15.0 + side_mm / 2.0);
    let mut positions = Vec::new();
    let mut triangles = Vec::new();
    let mut quad = |corners: [(f64, f64); 4], zs: [f64; 2]| {
        let base = u32::try_from(positions.len()).unwrap();
        for (k, (x, y)) in corners.into_iter().enumerate() {
            // The second triangle's own corner takes the second height.
            positions.push(Point3::new(x, y, if k == 3 { zs[1] } else { zs[0] }));
        }
        triangles.push([base, base + 1, base + 2]);
        positions.push(Point3::new(corners[0].0, corners[0].1, zs[1]));
        positions.push(Point3::new(corners[2].0, corners[2].1, zs[1]));
        triangles.push([base + 4, base + 5, base + 3]);
    };
    quad(
        [(0.0, 0.0), (30.0, 0.0), (30.0, 30.0), (0.0, 30.0)],
        [0.0, 0.0],
    );
    quad(
        [(lo, lo), (hi, lo), (hi, hi), (lo, hi)],
        [7.0, 7.0 + split_mm],
    );
    // The top round the recess, as four strips.
    for strip in [
        [(0.0, 0.0), (30.0, 0.0), (30.0, lo), (0.0, lo)],
        [(0.0, hi), (30.0, hi), (30.0, 30.0), (0.0, 30.0)],
        [(0.0, lo), (lo, lo), (lo, hi), (0.0, hi)],
        [(hi, lo), (30.0, lo), (30.0, hi), (hi, hi)],
    ] {
        quad(strip, [12.0, 12.0]);
    }
    TriMesh::new(positions, triangles).unwrap()
}

/// Acceptance 176 on the mushroom, and upstream's
/// `testRoughSurfaceProtectsOverhangingModelShadow`: what a level above
/// protected stays protected, so nothing is cut under the cap, though
/// the stem's own section is far inside it.
#[test]
fn nothing_is_cut_under_an_overhang() {
    let stood = stood(mushroom(), Point::new(50.0, 40.0), 0.0, 18.0);
    let (toolpath, warnings) = generated(&stood.project, &rough());
    assert_eq!(but_freed(&warnings), []);
    // The cap is 14 mm in radius from 10 mm up; the stem 5 mm below.
    let under_the_cap: Vec<Point3> = cut_points(&toolpath)
        .into_iter()
        .filter(|p| p.z < 10.0 - 1e-9)
        .collect();
    assert!(!under_the_cap.is_empty(), "the stem's levels are cut");
    for p in under_the_cap {
        let from_axis_mm = p.xy().distance_to(stood.at);
        // The cap is turned in 32 flat sectors, whose middles are
        // 14 · cos(π / 32) from the axis.
        assert!(
            from_axis_mm >= 14.0 * (std::f64::consts::PI / 32.0).cos() + R - 0.02,
            "the cutter is under the cap at {p:?}, {from_axis_mm} mm from the axis"
        );
    }
    let (gouge_mm, at) = deepest_gouge(&toolpath, R, (0.0, 0.0), 18.0, &|p| stood.top_mm(p));
    assert!(
        gouge_mm <= 1e-6,
        "{gouge_mm} mm into the mushroom at {at:?}"
    );
}

/// Acceptance 184 and upstream's
/// `testRoughSurfaceKeepsOuterWallEnvelopeTight`: around the model a
/// rough's centre runs one ring out, its radius and its leave from the
/// outline, and no farther; above the model's top it clears over the
/// model, inside that ring.
#[test]
fn the_envelope_is_one_ring() {
    for leave_mm in [0.0, 0.5] {
        let stood = stood(shapes::cube(20.0), Point::new(40.0, 30.0), 0.0, 24.0);
        let op = SurfaceRoughOp {
            leave_radial_mm: leave_mm,
            ..rough()
        };
        let (toolpath, _) = generated(&stood.project, &op);
        let outline = Polyline::rect(stood.at, 20.0, 20.0);
        let reach_mm = R + leave_mm;
        let mut beside = 0;
        for p in cut_points(&toolpath) {
            let gap_mm = nearest_point(&outline, p.xy()).unwrap().gap_mm;
            let inside = p.x > 40.0 && p.x < 60.0 && p.y > 30.0 && p.y < 50.0;
            assert!(
                inside || gap_mm <= reach_mm + 0.01,
                "{p:?} is {gap_mm} mm from the outline, past the ring at {reach_mm}"
            );
            if p.z < 20.0 - 1e-9 {
                // Beside the cube: on the ring, not nearer.
                assert!(
                    !inside && gap_mm >= reach_mm - 0.01,
                    "{p:?} is {gap_mm} mm from the cube's wall"
                );
                beside += 1;
            }
        }
        assert!(beside > 0, "the wall is cut");
        // Over the cube, at its top and above, the stock is cleared.
        assert!(
            cut_points(&toolpath)
                .iter()
                .any(|p| p.z >= 20.0 - 1e-9 && p.xy().distance_to(Point::new(50.0, 40.0)) < 1.5),
            "the stock over the model is not cleared"
        );
    }
}

/// Acceptance 184 and 186 (S25), and upstream's
/// `testRoughSurfaceParallelStaysInClearableRegions`: a shape to cut
/// within and one to keep out of bound every cutting point by the
/// cutter's radius, the whole stock reaches the stock's edges and does
/// not pass them, and every cutting point is in the surface's domain.
#[test]
fn a_region_bounds_the_cut() {
    let stood = stood(
        shapes::cone(15.0, 20.0, 48),
        Point::new(50.0, 40.0),
        0.0,
        20.0,
    );
    let mut project = stood.project.clone();
    // Cut within 20..80 × 10..70, keeping out of a post at 24..34 ×
    // 14..24.
    place(
        &mut project,
        "within",
        None,
        vec![rect(60.0, 60.0)],
        Transform::translate(20.0, 10.0),
        None,
    );
    place(
        &mut project,
        "post",
        None,
        vec![rect(10.0, 10.0)],
        Transform::translate(24.0, 14.0),
        None,
    );
    let post = Polyline::rect(Point::new(24.0, 14.0), 10.0, 10.0);
    for clearance in [
        ClearanceStrategy::Offset,
        ClearanceStrategy::Raster { angle_deg: 30.0 },
    ] {
        let op = SurfaceRoughOp {
            boundary: Boundary::Shapes {
                within: vec![InstanceId::new("within")],
                keep_out: vec![InstanceId::new("post")],
            },
            clearance,
            ..rough()
        };
        let (toolpath, _) = generated(&project, &op);
        let surface = Surface::of_rough(&project, &op).unwrap();
        let points = cut_points(&toolpath);
        assert!(points.len() > 100);
        for p in &points {
            assert!(
                p.x >= 20.0 + R - 0.01
                    && p.x <= 80.0 - R + 0.01
                    && p.y >= 10.0 + R - 0.01
                    && p.y <= 70.0 - R + 0.01,
                "{p:?} is not a radius inside the shape"
            );
            let gap_mm = nearest_point(&post, p.xy()).unwrap().gap_mm;
            let in_post = p.x > 24.0 && p.x < 34.0 && p.y > 14.0 && p.y < 24.0;
            assert!(
                !in_post && gap_mm >= R - 0.01,
                "{p:?} is {gap_mm} mm from the post"
            );
            // The cutter's whole body is out of the kept column.
            assert!(surface.kept().clear_at(*p), "{p:?} is in kept material");
            let in_domain = surface.domain().iter().any(|r| {
                r.contains_point(p.xy())
                    || nearest_point(r.outer().polyline(), p.xy()).is_some_and(|n| n.gap_mm <= 0.01)
                    || r.holes().iter().any(|h| {
                        nearest_point(h.polyline(), p.xy()).is_some_and(|n| n.gap_mm <= 0.01)
                    })
            });
            assert!(in_domain, "{p:?} is outside the domain");
        }
        // The far corner of the shape is reached.
        assert!(
            points
                .iter()
                .any(|p| p.x > 80.0 - R - 0.5 && p.y > 70.0 - R - 0.5)
        );
    }

    // The whole stock: the cutter's edge reaches every edge of the stock
    // and never passes one (the off-stock rule every operation is held
    // to), with or without a leave.
    for leave_mm in [0.0, 0.5] {
        let op = SurfaceRoughOp {
            boundary: Boundary::WholeStock,
            leave_radial_mm: leave_mm,
            ..rough()
        };
        let (toolpath, _) = generated(&stood.project, &op);
        let points = cut_points(&toolpath);
        let (mut low, mut high) = (Point::new(f64::INFINITY, f64::INFINITY), Point::default());
        for p in &points {
            low = Point::new(low.x.min(p.x), low.y.min(p.y));
            high = Point::new(high.x.max(p.x), high.y.max(p.y));
        }
        // Within what thinning the model's sections cost, at most
        // 0.02 mm, which every edge of a level's area pays.
        for (reached, edge) in [
            (low.x, R),
            (low.y, R),
            (100.0 - high.x, R),
            (80.0 - high.y, R),
        ] {
            assert!(
                reached >= edge - 1e-6 && reached <= edge + 0.021,
                "the cutter's centre comes {reached} mm from an edge"
            );
        }
    }
}

/// Acceptance 176: Offset and Raster, both directions, clear the same
/// material. Compared as what each leaves of the stock on a 0.25 mm
/// grid: the two directions of one strategy to the grid point, the two
/// strategies but for the scallops a raster leaves against a curved
/// wall, which its ring along the wall then takes.
#[test]
fn offset_and_raster_clear_the_same_area() {
    let stood = stood(mesa(), Point::new(50.0, 40.0), 0.0, 18.0);
    let cut = |clearance: ClearanceStrategy, direction: CutDirection| {
        let op = SurfaceRoughOp {
            boundary: Boundary::WholeStock,
            clearance,
            direction,
            ..rough()
        };
        let (toolpath, _) = generated(&stood.project, &op);
        // Every strategy keeps out of the model.
        let (gouge_mm, at) = deepest_gouge(&toolpath, R, (0.0, 0.0), 18.0, &|p| stood.top_mm(p));
        assert!(gouge_mm <= 1e-6, "{gouge_mm} mm into the mesa at {at:?}");
        (levels_cut(&toolpath), simulated(&toolpath, R, 18.0))
    };
    let raster = ClearanceStrategy::Raster { angle_deg: 30.0 };
    let (levels, offset) = cut(ClearanceStrategy::Offset, CutDirection::Conventional);
    for (clearance, direction) in [
        (ClearanceStrategy::Offset, CutDirection::Climb),
        (raster.clone(), CutDirection::Conventional),
        (raster, CutDirection::Climb),
    ] {
        let (other_levels, other) = cut(clearance.clone(), direction);
        assert_eq!(other_levels, levels);
        let (differ, cut) = differing(&offset, &other, 18.0);
        assert!(cut > 100_000, "{cut} grid points cut");
        assert!(
            differ * 1000 <= cut,
            "{clearance:?} {direction:?}: {differ} of {cut} grid points differ"
        );
    }
}

/// Acceptance 176 and upstream's
/// `testRoughSurfaceMachiningOrderSingleFeatureIdentical`,
/// `…FeatureFirst` and `…LevelFirst`: with one target the two orders are
/// the same moves; with two, by area finishes one model before the
/// other is started and by level cuts each level at both, and they
/// clear the same material.
#[test]
fn by_area_and_by_level_cut_the_same_moves() {
    let stood = stood(mesa(), Point::new(50.0, 40.0), 0.0, 18.0);
    let ordered = |project: &Project, targets: &[&str], order: SurfaceOrder| {
        let op = SurfaceRoughOp {
            order,
            ..rough_of(targets)
        };
        generated(project, &op).0
    };
    assert_eq!(
        ordered(&stood.project, &["s"], SurfaceOrder::ByArea),
        ordered(&stood.project, &["s"], SurfaceOrder::ByLevel)
    );

    // Two cubes far apart.
    let cube = shapes::cube(12.0);
    let mut project = bare_project(100.0, 80.0, 16.0);
    project.models.push(mesh_model("m1", cube.mesh()));
    for (instance, x) in [("a", 15.0), ("b", 70.0)] {
        place(
            &mut project,
            instance,
            Some("m1"),
            vec![rect(12.0, 12.0)],
            Transform::translate(x, 30.0),
            Some((0.0, 12.0)),
        );
    }
    let by_area = ordered(&project, &["a", "b"], SurfaceOrder::ByArea);
    let by_level = ordered(&project, &["a", "b"], SurfaceOrder::ByLevel);
    // Which cube each cutting point is at, in order.
    let sides = |toolpath: &Toolpath| -> Vec<bool> {
        let mut sides: Vec<bool> = cut_points(toolpath).iter().map(|p| p.x < 50.0).collect();
        sides.dedup();
        sides
    };
    assert_eq!(sides(&by_area), [true, false], "one cube, then the other");
    assert!(
        sides(&by_level).len() > 4,
        "by level goes between the cubes"
    );
    assert_eq!(levels_cut(&by_area), levels_cut(&by_level));
    let (differ, cut) = differing(
        &simulated(&by_area, R, 16.0),
        &simulated(&by_level, R, 16.0),
        16.0,
    );
    assert!(cut > 1000);
    assert_eq!(differ, 0, "of {cut} grid points cut");
}

/// Acceptance 186 (S25) and upstream's
/// `roughSurfaceNeighbours.test.ts` (both machining orders, "a
/// neighbour blocks every level"): a model the operation does not name
/// is kept out of, the cutter's edge its leave from the neighbour's
/// outline at every level, and two targets are both cut.
#[test]
fn a_neighbour_is_kept_out_of() {
    let cube = shapes::cube(12.0);
    let mut project = bare_project(100.0, 80.0, 16.0);
    project.models.push(mesh_model("m1", cube.mesh()));
    // The neighbour's wall is 5 mm from the target's: inside the ring.
    for (instance, x, top_mm) in [("a", 30.0, 12.0), ("b", 47.0, 8.0)] {
        place(
            &mut project,
            instance,
            Some("m1"),
            vec![rect(12.0, 12.0)],
            Transform::translate(x, 30.0),
            Some((0.0, top_mm)),
        );
    }
    let neighbour = Polyline::rect(Point::new(47.0, 30.0), 12.0, 12.0);
    for (order, leave_mm) in [
        (SurfaceOrder::ByArea, 0.0),
        (SurfaceOrder::ByLevel, 0.0),
        (SurfaceOrder::ByArea, 0.4),
    ] {
        let op = SurfaceRoughOp {
            order,
            leave_radial_mm: leave_mm,
            ..rough_of(&["a"])
        };
        let (toolpath, _) = generated(&project, &op);
        let points = cut_points(&toolpath);
        assert!(points.iter().any(|p| p.z < 1e-9), "the target is cut");
        for p in &points {
            let gap_mm = nearest_point(&neighbour, p.xy()).unwrap().gap_mm;
            let inside = p.x > 47.0 && p.x < 59.0 && p.y > 30.0 && p.y < 42.0;
            // At every level, the ones above the neighbour's top too.
            assert!(
                !inside && gap_mm >= R + leave_mm - 0.01,
                "{p:?} is {gap_mm} mm from the neighbour"
            );
        }
    }
    // Both named: both are cut round, to the floor.
    let (toolpath, _) = generated(&project, &rough_of(&["a", "b"]));
    let floor: Vec<Point3> = cut_points(&toolpath)
        .into_iter()
        .filter(|p| p.z < 1e-9)
        .collect();
    assert!(floor.iter().any(|p| p.x < 30.0 - R + 0.1));
    assert!(floor.iter().any(|p| p.x > 59.0 + R - 0.1));
    let tops = |p: Point| {
        let over = |x: f64, top: f64| {
            (p.x >= x && p.x <= x + 12.0 && p.y >= 30.0 && p.y <= 42.0).then_some(top)
        };
        over(30.0, 12.0).or(over(47.0, 8.0))
    };
    let (gouge_mm, at) = deepest_gouge(&toolpath, R, (0.0, 0.0), 16.0, &tops);
    assert!(gouge_mm <= 1e-6, "{gouge_mm} mm into a cube at {at:?}");
}

/// Upstream's `test_slice_vertex_budget_refuses_a_mesh_it_cannot_bound`
/// (`surfaceStepdown3dDecimation.test.ts`): a mesh whose outline at a
/// level has more corners than the budget, and that thinning cannot
/// bring within it, is refused with the count and the budget; the same
/// number of corners on a smooth outline thins and is cut.
#[test]
fn too_dense_a_level_is_refused() {
    let tube = |sawtooth: bool| {
        let count = 52_000_u32;
        let mut positions = Vec::new();
        for z in [0.0, 6.0] {
            for k in 0..count {
                let a = f64::from(k) * std::f64::consts::TAU / f64::from(count);
                // Teeth 0.1 mm deep, more than thinning may remove.
                let r = if sawtooth && k % 2 == 1 { 14.9 } else { 15.0 };
                positions.push(Point3::new(r * a.cos(), r * a.sin(), z));
            }
        }
        let mut triangles = Vec::new();
        for k in 0..count {
            let next = (k + 1) % count;
            triangles.push([k, next, count + next]);
            triangles.push([k, count + next, count + k]);
        }
        // Closed with a fan top and bottom.
        for k in 1..count - 1 {
            triangles.push([0, k + 1, k]);
            triangles.push([count, count + k, count + k + 1]);
        }
        let mesh = TriMesh::new(positions, triangles).unwrap();
        let mut project = bare_project(100.0, 80.0, 6.0);
        project.models.push(mesh_model("m1", &mesh));
        place(
            &mut project,
            "s",
            Some("m1"),
            // An outline as an importer stores one: thinned, here to
            // 64 sides round the tube.
            vec![Polyline::new(
                (0..64)
                    .map(|k| {
                        let a = f64::from(k) * std::f64::consts::TAU / 64.0;
                        Vertex::line(15.02 * a.cos(), 15.02 * a.sin())
                    })
                    .collect(),
                true,
            )],
            Transform::translate(50.0, 40.0),
            Some((0.0, 6.0)),
        );
        project
    };
    let dense = generate(&tube(true), &rough()).unwrap_err();
    let CamError::SurfaceTooDense {
        op,
        vertices,
        budget,
        ..
    } = &dense
    else {
        panic!("{dense:?}");
    };
    assert_eq!(op.as_str(), "o2");
    assert_eq!(*budget, ROUGH_SECTION_BUDGET.most);
    assert!(*vertices > ROUGH_SECTION_BUDGET.most, "{vertices}");
    let (toolpath, _) = generate(&tube(false), &rough()).unwrap();
    assert!(levels_cut(&toolpath).len() >= 2);
}

/// S24 on each exact shape: a flat cutter swept along every cutting
/// move never goes below the model grown by the stock to leave, for an
/// end mill and for a ball nose (whose ball is inside the flat cutter of
/// its radius), offset and raster, with every entry. The cut is taken
/// on a 0.25 mm grid, exact at each grid point for straight moves; a
/// point counts as inside the model only when every point within
/// 0.001 mm of it in plan is too ([`S24_SLACK_MM`]), and then by more
/// than 10⁻⁶ mm in height.
#[test]
fn no_point_is_inside_the_model_grown_by_the_leave() {
    let helix = Entry::Helix {
        diameter_fraction: 0.8,
        angle_deg: 20.0,
    };
    let ramp = Entry::Ramp { angle_deg: 10.0 };
    let raster = ClearanceStrategy::Raster { angle_deg: 70.0 };
    for shape in shapes::all() {
        let name = shape.name();
        let plan = shape.mesh().bounds();
        let at = Point::new(
            50.0 - (plan.min.x + plan.max.x) / 2.0,
            40.0 - (plan.min.y + plan.max.y) / 2.0,
        );
        let stood = stood(shape, at, 2.0, 24.0);
        for (tool, radius_mm, leaves, clearance, entry, boundary) in [
            (
                "t1",
                R,
                (0.0, 0.0),
                ClearanceStrategy::Offset,
                Entry::Plunge,
                Boundary::AroundModel,
            ),
            (
                "t1",
                R,
                (0.5, 0.3),
                raster.clone(),
                ramp.clone(),
                Boundary::WholeStock,
            ),
            (
                "t2",
                R / 2.0,
                (0.2, 0.2),
                ClearanceStrategy::Offset,
                helix.clone(),
                Boundary::AroundModel,
            ),
        ] {
            let op = SurfaceRoughOp {
                tool: ToolId::new(tool),
                leave_radial_mm: leaves.0,
                leave_axial_mm: leaves.1,
                clearance: clearance.clone(),
                entry,
                boundary,
                // The ball nose's own are 1 mm and a tenth: a program of
                // 300 000 moves, which says no more.
                step_down_mm: Some(3.0),
                step_over_fraction: Some(0.45),
                ..rough()
            };
            let (toolpath, _) = generated(&stood.project, &op);
            assert!(
                levels_cut(&toolpath).len() >= 5,
                "{name}: {:?}",
                levels_cut(&toolpath)
            );
            let (gouge_mm, at) =
                deepest_gouge(&toolpath, radius_mm, leaves, 24.0, &|p| stood.top_mm(p));
            assert!(
                gouge_mm <= 1e-6,
                "{name}, {tool}, {clearance:?}: {gouge_mm} mm into the model grown by {leaves:?} at {at:?}"
            );
            // The check has teeth: the same cut is inside the model
            // grown by a millimetre more each way.
            if name == "cube" {
                let more = (leaves.0 + 1.0, leaves.1 + 1.0);
                let (found_mm, _) =
                    deepest_gouge(&toolpath, radius_mm, more, 24.0, &|p| stood.top_mm(p));
                assert!(found_mm > 0.9, "{name}: {found_mm}");
            }
            // S23: the floor is the model's bottom and what is left
            // above it.
            let floor_mm = 2.0 + leaves.1;
            for p in cut_points(&toolpath) {
                assert!(p.z >= floor_mm - 1e-9, "{name}: {p:?} below {floor_mm}");
            }
        }
    }
}

/// S23: no move is below the stock bottom or the operation's floor, for
/// a model above the stock, standing through its top, inside it and
/// through its bottom, and in a Pocket's recess (acceptance 186).
#[test]
fn nothing_is_cut_below_the_floor() {
    let cone = || shapes::cone(15.0, 20.0, 48);
    let lowest = |toolpath: &Toolpath| {
        toolpath
            .moves
            .iter()
            .map(|m| m.to.z)
            .fold(f64::INFINITY, f64::min)
    };
    // Through the top: 10 to 30 mm in 20 mm stock. Levels from the
    // stock top, never above it.
    let through_top = stood(cone(), Point::new(50.0, 40.0), 10.0, 20.0);
    let (toolpath, warnings) = generated(&through_top.project, &rough());
    assert_eq!(warnings, []);
    assert_eq!(levels_cut(&toolpath), [18.0, 16.0, 14.0, 12.0, 10.0]);
    assert_approx_eq!(lowest(&toolpath), 10.0, 1e-9);
    let (gouge_mm, _) = deepest_gouge(&toolpath, R, (0.0, 0.0), 20.0, &|p| through_top.top_mm(p));
    assert!(gouge_mm <= 1e-6);

    // Inside: 0 to 20 in 24.
    let inside = stood(cone(), Point::new(50.0, 40.0), 0.0, 24.0);
    let (toolpath, _) = generated(&inside.project, &rough());
    assert_approx_eq!(lowest(&toolpath), 0.0, 1e-9);

    // Through the bottom: −5 to 15 in 20. Cut to the stock bottom, and
    // said so.
    let through_bottom = stood(cone(), Point::new(50.0, 40.0), -5.0, 20.0);
    let (toolpath, warnings) = generated(&through_bottom.project, &rough());
    assert_eq!(
        but_freed(&warnings),
        [Warning::SurfaceBelowStock {
            op: OperationId::new("o2"),
            by_mm: 5.0
        }]
    );
    assert_approx_eq!(lowest(&toolpath), 0.0, 1e-9);
    let (gouge_mm, _) = deepest_gouge(&toolpath, R, (0.0, 0.0), 20.0, &|p| {
        through_bottom.top_mm(p)
    });
    assert!(gouge_mm <= 1e-6);

    // Above: the floor is over the stock top, so there is nothing to
    // cut, which is a warning and no move.
    let above = stood(cone(), Point::new(50.0, 40.0), 22.0, 20.0);
    let (toolpath, warnings) = generated(&above.project, &rough());
    assert_eq!(toolpath.moves, []);
    assert_eq!(
        warnings.iter().map(Warning::code).collect::<Vec<_>>(),
        [WarningCode::SurfaceNoDepth]
    );

    // In a Pocket's recess 8 mm deep in 24 mm stock, the model from 0:
    // nothing below the Pocket's floor at 16 mm, and with 0.5 mm left
    // above nothing below 16.5.
    let mut recessed = stood(cone(), Point::new(50.0, 40.0), 0.0, 24.0).project;
    place(
        &mut recessed,
        "recess",
        None,
        vec![rect(60.0, 60.0)],
        Transform::translate(20.0, 10.0),
        None,
    );
    recessed.operations.push(Operation::Pocket(PocketOp {
        id: OperationId::new("o1"),
        targets: vec![InstanceId::new("recess")],
        depth: Some(Depth::Mm(8.0)),
        ..sample_pocket()
    }));
    for leave_mm in [0.0, 0.5] {
        let op = SurfaceRoughOp {
            leave_axial_mm: leave_mm,
            ..rough()
        };
        let (toolpath, _) = generated(&recessed, &op);
        assert_approx_eq!(lowest(&toolpath), 16.0 + leave_mm, 1e-9);
    }
}

/// S26 and S1 to S7 on the emitted moves, beyond what [`generated`]
/// holds every test's toolpath to: every cutting move has a feed, none
/// falls faster than the plunge rate, a rapid moves in plan only at
/// safe Z, and the toolpath ends at safe Z, for each entry.
#[test]
fn feeds_and_rapids_are_safe() {
    let stood = stood(mesa(), Point::new(50.0, 40.0), 0.0, 18.0);
    for entry in [
        Entry::Plunge,
        Entry::Ramp { angle_deg: 20.0 },
        Entry::Helix {
            diameter_fraction: 0.8,
            angle_deg: 30.0,
        },
    ] {
        let op = SurfaceRoughOp {
            entry: entry.clone(),
            safe_z_mm: 4.0,
            ..rough()
        };
        let (toolpath, warnings) = generated(&stood.project, &op);
        let warnings = but_freed(&warnings);
        // The one ring round the mesa's foot has no room for a ramp or
        // a helix, which is said and plunged.
        assert!(
            warnings.iter().all(|w| matches!(
                w.code(),
                WarningCode::EntryFallback | WarningCode::HelixDiameterReduced
            )),
            "{entry:?}: {warnings:?}"
        );
        assert_eq!(entry == Entry::Plunge, warnings.is_empty());
        let safe_z_mm = 22.0;
        assert_approx_eq!(toolpath.moves.last().unwrap().to.z, safe_z_mm, 1e-9);
        let mut descents = 0;
        for w in toolpath.moves.windows(2) {
            let (from, mv) = (w[0].to, &w[1]);
            let moves_in_plan = from.xy().distance_to(mv.to.xy()) > 1e-9;
            if mv.is_rapid() {
                assert!(mv.feed_mm_min.is_none());
                assert!(
                    !moves_in_plan || (from.z >= safe_z_mm - 1e-9 && mv.to.z >= safe_z_mm - 1e-9),
                    "a rapid across below safe Z: {from:?} to {mv:?}"
                );
                continue;
            }
            let feed = mv.feed_mm_min.expect("a cutting move has a feed");
            assert!(feed > 0.0 && feed <= 1000.0 + 1e-9, "{mv:?}");
            let fall_mm = from.z - mv.to.z;
            if fall_mm > 1e-9 {
                descents += 1;
                let run_mm = from.xy().distance_to(mv.to.xy());
                let length_mm = run_mm.hypot(fall_mm);
                // Millimetres a minute straight down.
                let down = feed * fall_mm / length_mm;
                assert!(down <= 300.0 + 1e-6, "{mv:?} falls at {down} mm/min");
            }
        }
        assert!(descents > 0);
    }

    // The tool's own rates, and none invented: without one there is no
    // toolpath, as for every generator.
    for (field, unset) in [(FeedField::Feed, true), (FeedField::Plunge, false)] {
        let mut project = stood.project.clone();
        if unset {
            project.tools[0].feed_mm_min = None;
        } else {
            project.tools[0].plunge_mm_min = None;
        }
        let error = generate(&project, &rough()).unwrap_err();
        assert!(
            matches!(&error, CamError::MissingFeed { field: f, .. } if *f == field),
            "{error:?}"
        );
    }
}

/// Functional 148 and acceptance 187, what a rough refuses, in the
/// order it looks: its targets, its tool, the tool's rates and cutter,
/// the step-over, the leaves, then the rest.
#[test]
fn what_cannot_be_cut_is_refused() {
    let stood = stood(mesa(), Point::new(50.0, 40.0), 0.0, 18.0);
    let project = &stood.project;
    let refused = |project: &Project, op: SurfaceRoughOp| generate(project, &op).unwrap_err();
    // Everything wrong at once: the targets are found first.
    let all_wrong = SurfaceRoughOp {
        targets: Vec::new(),
        tool: ToolId::new("none"),
        step_over_fraction: Some(2.0),
        leave_axial_mm: -1.0,
        ..rough()
    };
    assert!(matches!(
        refused(project, all_wrong.clone()),
        CamError::SurfaceNoTargets { .. }
    ));
    let mut with_shape = project.clone();
    place(
        &mut with_shape,
        "plain",
        None,
        vec![rect(10.0, 10.0)],
        Transform::translate(5.0, 5.0),
        None,
    );
    assert!(matches!(
        refused(
            &with_shape,
            SurfaceRoughOp {
                targets: vec![InstanceId::new("plain")],
                ..all_wrong.clone()
            }
        ),
        CamError::SurfaceTarget {
            problem: crate::SurfaceTargetProblem::NotModel,
            ..
        }
    ));
    let with_target = SurfaceRoughOp {
        targets: vec![InstanceId::new("s")],
        ..all_wrong
    };
    assert!(matches!(
        refused(project, with_target.clone()),
        CamError::UnknownTool { .. }
    ));
    // The V-bit is no roughing cutter.
    assert!(matches!(
        refused(
            project,
            SurfaceRoughOp {
                tool: ToolId::new("t3"),
                ..with_target.clone()
            }
        ),
        CamError::SurfaceRoughCutter { .. }
    ));
    let with_tool = SurfaceRoughOp {
        tool: ToolId::new("t1"),
        ..with_target
    };
    assert!(matches!(
        refused(project, with_tool.clone()),
        CamError::InvalidStepOver { .. }
    ));
    let with_step_over = SurfaceRoughOp {
        step_over_fraction: None,
        ..with_tool
    };
    assert!(matches!(
        refused(project, with_step_over),
        CamError::SurfaceLeave {
            field: "leave_axial_mm",
            ..
        }
    ));
    // More left above than the model is high (15 mm).
    let error = refused(
        project,
        SurfaceRoughOp {
            leave_axial_mm: 15.5,
            ..rough()
        },
    );
    assert_eq!(
        error.to_string(),
        "operation `o2` leaves 15.5 mm above instance `s`, which is only 15 mm high; leave less"
    );
    for (op, what) in [
        (
            SurfaceRoughOp {
                safe_z_mm: 0.0,
                ..rough()
            },
            "safe Z",
        ),
        (
            SurfaceRoughOp {
                clearance: ClearanceStrategy::Raster { angle_deg: 180.0 },
                ..rough()
            },
            "raster angle",
        ),
        (
            SurfaceRoughOp {
                entry: Entry::Ramp { angle_deg: 60.0 },
                ..rough()
            },
            "entry",
        ),
        (
            SurfaceRoughOp {
                step_down_mm: Some(0.0),
                ..rough()
            },
            "step-down",
        ),
    ] {
        let error = refused(project, op);
        assert!(
            matches!(
                error,
                CamError::InvalidSafeZ { .. }
                    | CamError::InvalidRasterAngle { .. }
                    | CamError::InvalidEntry { .. }
                    | CamError::InvalidStepDown { .. }
            ),
            "{what}: {error:?}"
        );
    }
    // A tool with no step-down of its own, and none on the operation.
    let mut no_step = project.clone();
    no_step.tools[0].step_down_mm = None;
    assert!(matches!(
        refused(&no_step, rough()),
        CamError::MissingStepDown { .. }
    ));

    // No level the tool fits at is not refused: the model fills the
    // shape it is cut within but for a rim narrower than the tool, so
    // nothing is cut, and that is said (a warning since 2026-12-06).
    let cube = self::stood(shapes::cube(20.0), Point::new(40.0, 30.0), 0.0, 20.0);
    let mut tight = cube.project;
    place(
        &mut tight,
        "rim",
        None,
        vec![rect(24.0, 24.0)],
        Transform::translate(38.0, 28.0),
        None,
    );
    let (nothing, said) = generate(
        &tight,
        &SurfaceRoughOp {
            boundary: Boundary::Shapes {
                within: vec![InstanceId::new("rim")],
                keep_out: Vec::new(),
            },
            ..rough()
        },
    )
    .unwrap();
    assert!(nothing.moves.is_empty());
    let [said] = &said[..] else {
        panic!("{said:?}");
    };
    assert_eq!(
        said.to_string(),
        "tool `6.35 mm upcut` (6.35 mm) has no room at any of its levels between its models and its boundary, so it cuts nothing; widen the boundary, leave less, or use a smaller tool"
    );
}

/// Functional 148: a flat wide enough by its area that the tool still
/// does not fit on is warned of, once, and nothing is cut at its level
/// (upstream's `surface3dFloorCollapsed`).
#[test]
fn a_flat_too_narrow_for_the_tool_warns() {
    // A 40 × 30 block, 12 mm high, with a slot 3 mm wide and 40 mm long
    // across its top, its floor at 7 mm: 120 mm² of flat, four times
    // the cutter's disc, and half as wide as the cutter. The cut is
    // held inside the block's own outline, so below the block's top
    // there is nowhere but the slot.
    let mesh = TriMesh::concat(&[
        shapes::block(Point3::new(0.0, 0.0, 0.0), Point3::new(40.0, 13.5, 12.0)),
        shapes::block(Point3::new(0.0, 13.5, 0.0), Point3::new(40.0, 16.5, 7.0)),
        shapes::block(Point3::new(0.0, 16.5, 0.0), Point3::new(40.0, 30.0, 12.0)),
    ])
    .unwrap();
    let mut project = bare_project(100.0, 80.0, 16.0);
    project.models.push(mesh_model("m1", &mesh));
    place(
        &mut project,
        "s",
        Some("m1"),
        vec![rect(40.0, 30.0)],
        Transform::translate(30.0, 20.0),
        Some((0.0, 12.0)),
    );
    place(
        &mut project,
        "within",
        None,
        vec![rect(40.0, 30.0)],
        Transform::translate(30.0, 20.0),
        None,
    );
    let op = SurfaceRoughOp {
        boundary: Boundary::Shapes {
            within: vec![InstanceId::new("within")],
            keep_out: Vec::new(),
        },
        ..rough()
    };
    let (toolpath, warnings) = generated(&project, &op);
    assert_eq!(
        warnings,
        [Warning::SurfaceFloorCollapsed {
            op: OperationId::new("o2"),
            z_mm: 7.0
        }]
    );
    // Over the block and on its top, and nowhere lower.
    assert_eq!(levels_cut(&toolpath), [14.0, 12.0]);
}

/// Capability 147 and the design's step 2: a tab that holds the model
/// stands below its top, so the levels below it keep the cutter's edge
/// off it, and the levels above it do not.
#[test]
fn a_tab_is_kept_below_its_top() {
    let stood = stood(shapes::cube(20.0), Point::new(40.0, 30.0), 0.0, 20.0);
    let mut project = stood.project.clone();
    let Some(Operation::Profile(sample)) = dc_project::test_support::sample_project()
        .operations
        .into_iter()
        .next()
    else {
        panic!("the sample project starts with a Profile");
    };
    project
        .operations
        .push(Operation::Profile(dc_project::ProfileOp {
            targets: vec![InstanceId::new("s")],
            side: Side::Outside,
            tabs: None,
            ..sample
        }));
    // A tab 6 mm wide and 5 mm high in the middle of the cube's lower
    // edge, at (50, 30).
    let mut tab = sample_tab("tab1", 10.0, 0.0);
    tab.instance = InstanceId::new("s");
    tab.height_mm = 5.0;
    project.tabs.push(tab);
    let op = SurfaceRoughOp {
        boundary: Boundary::WholeStock,
        ..rough()
    };
    let (toolpath, _) = generated(&project, &op);
    // What is left under the cube's lower edge, in the Profile's kerf
    // at the tab, and beside the opposite edge, where no tab is.
    let left_at = |toolpath: &Toolpath, p: Point| {
        let field = simulated(toolpath, R, 20.0);
        let (nx, ny) = field.size();
        (0..nx)
            .flat_map(|i| (0..ny).map(move |j| (i, j)))
            .map(|(i, j)| (field.sample(i, j).distance_to(p), field.z_mm(i, j)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap()
            .1
    };
    let (at_tab, opposite) = (Point::new(50.0, 28.5), Point::new(50.0, 51.5));
    // The tab's top is at 5 mm: the level at 6 is cut over it and the
    // levels at 4, 2 and 0 are not.
    assert_approx_eq!(left_at(&toolpath, at_tab), 6.0, 1e-9);
    assert_approx_eq!(left_at(&toolpath, opposite), 0.0, 1e-9);
    // Without the tab the same place is cut to the floor.
    project.tabs.clear();
    let (toolpath, _) = generated(&project, &op);
    assert_approx_eq!(left_at(&toolpath, at_tab), 0.0, 1e-9);
}

/// Capability 149 and the design's step 1: a heightmap is roughed as a
/// mesh is, from its grid's contours, and has no flats; the relief
/// project's rough, of a block and a terrain, cuts both and nothing
/// below their floor.
#[test]
fn a_heightmap_is_roughed_from_its_grid() {
    let project = relief_project();
    let op = sample_surface_rough();
    let (toolpath, warnings) = generated(&project, &op);
    assert_eq!(warnings, []);
    let surface = Surface::of_rough(&project, &op).unwrap();
    let points = cut_points(&toolpath);
    assert!(points.len() > 100);
    for p in &points {
        assert!(p.z >= surface.floor_z_mm() - 1e-9, "{p:?}");
    }
    // The cut keeps above the surface a strategy sees, by what is left.
    let (grid, _) = surface.grid(0.2).unwrap();
    for (a, b) in level_cuts(&toolpath) {
        for p in [a, b] {
            let tip_mm = super::super::drop_tip_mm(&grid, surface.tip(), p.xy()).unwrap();
            assert!(
                p.z >= tip_mm - 1e-6,
                "{p:?} is below the surface at {tip_mm}"
            );
        }
    }
    // The same project gives the same toolpath.
    assert_eq!(generate(&project, &op).unwrap().0, toolpath);
}

/// Upstream's `testRoughSurfaceKeepsTheModelEnvelopeInsideThePocket` and
/// `useModelFloorEnvelope`: where a model stands in a Pocket's recess,
/// the ring cleared round it follows the model's footprint at the
/// recess floor, not its stored outline. A plate with a boss, the plate
/// under the floor: only the boss is ringed, a radius from it, and the
/// stock over the plate, which the Pocket clears, is not cut again.
/// Without the Pocket the outline is ringed and the plate cleared over.
#[test]
fn in_a_recess_the_ring_follows_the_model_at_the_floor() {
    let mesh = TriMesh::concat(&[
        shapes::block(Point3::new(0.0, 0.0, 0.0), Point3::new(60.0, 40.0, 6.0)),
        shapes::block(Point3::new(25.0, 15.0, 6.0), Point3::new(35.0, 25.0, 16.0)),
    ])
    .unwrap();
    let mut project = bare_project(100.0, 80.0, 16.0);
    project.models.push(mesh_model("m1", &mesh));
    place(
        &mut project,
        "s",
        Some("m1"),
        vec![rect(60.0, 40.0)],
        Transform::translate(20.0, 20.0),
        Some((0.0, 16.0)),
    );
    let boss = Polyline::rect(Point::new(45.0, 35.0), 10.0, 10.0);
    let from_boss = |toolpath: &Toolpath| -> (f64, f64) {
        cut_points(toolpath)
            .iter()
            .map(|p| nearest_point(&boss, p.xy()).unwrap().gap_mm)
            .fold((f64::INFINITY, 0.0), |(low, high), d| {
                (low.min(d), high.max(d))
            })
    };
    // On the stock: the plate's outline is ringed, 25 mm from the boss.
    let (toolpath, _) = generated(&project, &rough());
    assert!(from_boss(&toolpath).1 > 25.0);

    // In a recess 8 mm deep that holds the plate: the floor is at 8 mm,
    // above the plate's top.
    place(
        &mut project,
        "recess",
        None,
        vec![rect(80.0, 60.0)],
        Transform::translate(10.0, 10.0),
        None,
    );
    project.operations.push(Operation::Pocket(PocketOp {
        id: OperationId::new("o1"),
        targets: vec![InstanceId::new("recess")],
        depth: Some(Depth::Mm(8.0)),
        ..sample_pocket()
    }));
    let (toolpath, warnings) = generated(&project, &rough());
    assert_eq!(warnings, []);
    assert_eq!(levels_cut(&toolpath), [14.0, 12.0, 10.0, 8.0]);
    let (nearest_mm, farthest_mm) = from_boss(&toolpath);
    assert!(nearest_mm >= R - 0.01, "{nearest_mm}");
    assert!(farthest_mm <= R + 0.01, "{farthest_mm}");
    let top = |p: Point| {
        let within =
            |x0: f64, y0: f64, x1: f64, y1: f64| p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1;
        if within(45.0, 35.0, 55.0, 45.0) {
            Some(16.0)
        } else {
            within(20.0, 20.0, 80.0, 60.0).then_some(6.0)
        }
    };
    let (gouge_mm, at) = deepest_gouge(&toolpath, R, (0.0, 0.0), 16.0, &top);
    assert!(gouge_mm <= 1e-6, "{gouge_mm} mm into the model at {at:?}");

    // A recess smaller than the ring bounds it: the cutter's edge stays
    // inside the Pocket's area.
    let Operation::Pocket(pocket) = &mut project.operations[0] else {
        panic!("the Pocket");
    };
    pocket.targets = vec![InstanceId::new("tight")];
    place(
        &mut project,
        "tight",
        None,
        vec![rect(62.0, 42.0)],
        Transform::translate(19.0, 19.0),
        None,
    );
    let (toolpath, _) = generated(&project, &rough());
    assert!(from_boss(&toolpath).1 <= R + 0.01);
}

/// Slice 12: what the safety pass holds a rough's program to is what
/// the generator cuts. [`surface_rough_areas`] gives each level's area
/// from the project alone; every point a cutting move of the generated
/// toolpath ends at, plunges and links among them, is in the area of a
/// level at or below its height, the cutter's radius and the radial
/// leave inside every edge of it (within the flatten tolerance), on
/// the mesa, the mushroom and a model in a recess, with a leave and
/// without. And the areas keep what must be kept: no level's area
/// reaches into the model at its height, a neighbour or a recess's
/// wall.
#[test]
fn the_areas_are_what_a_rough_cuts() {
    let recessed = {
        let mut project = stood(mesa(), Point::new(50.0, 40.0), 2.0, 18.0).project;
        place(
            &mut project,
            "recess",
            None,
            vec![rect(60.0, 56.0)],
            Transform::translate(20.0, 12.0),
            None,
        );
        project.operations.push(Operation::Pocket(PocketOp {
            id: OperationId::new("o1"),
            targets: vec![InstanceId::new("recess")],
            depth: Some(Depth::Mm(12.0)),
            ..sample_pocket()
        }));
        project
    };
    let cases = [
        (
            "mesa",
            stood(mesa(), Point::new(50.0, 40.0), 0.0, 16.0).project,
        ),
        (
            "mushroom",
            stood(mushroom(), Point::new(50.0, 40.0), 0.0, 14.0).project,
        ),
        ("recess", recessed),
    ];
    for (name, project) in &cases {
        for leave_mm in [0.0, 0.4] {
            let op = SurfaceRoughOp {
                leave_radial_mm: leave_mm,
                leave_axial_mm: leave_mm,
                ..rough()
            };
            let (toolpath, _) = generated(project, &op);
            let areas = surface_rough_areas(project, &op).unwrap();
            assert!(!areas.is_empty(), "{name}");
            assert_eq!(
                levels_cut(&toolpath),
                {
                    let mut zs: Vec<f64> = areas.iter().map(|a| a.z_mm).collect();
                    zs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
                    zs
                },
                "{name}: the levels with an area are the levels cut"
            );
            let clear_mm = R + leave_mm - project.flatten_tolerance_mm - 1e-6;
            let held = |p: Point3| {
                areas.iter().filter(|a| a.z_mm <= p.z + 1e-9).any(|area| {
                    area.regions.iter().any(|region| {
                        region.contains_point(p.xy())
                            && std::iter::once(region.outer())
                                .chain(region.holes())
                                .all(|c| {
                                    nearest_point(c.polyline(), p.xy())
                                        .is_none_or(|n| n.gap_mm >= clear_mm)
                                })
                    })
                })
            };
            let points = cut_points(&toolpath);
            assert!(points.len() > 100, "{name}: {} points", points.len());
            for p in points {
                assert!(
                    held(p),
                    "{name}, leaving {leave_mm}: {p:?} is in no level's area"
                );
            }
            if *name == "recess" {
                // Nothing of any level's area is past the recess's
                // walls, give or take the booleans' thousandth.
                for area in &areas {
                    for region in &area.regions {
                        let b = region.outer().polyline().bounds().unwrap();
                        assert!(
                            b.min.x >= 20.0 - 0.002
                                && b.max.x <= 80.0 + 0.002
                                && b.min.y >= 12.0 - 0.002
                                && b.max.y <= 68.0 + 0.002,
                            "{name}: a level at {} reaches {b:?}",
                            area.z_mm
                        );
                    }
                }
            }
        }
    }
    // The same areas every time, and none for a rough that is refused.
    let (_, project) = &cases[0];
    assert_eq!(
        surface_rough_areas(project, &rough()).unwrap(),
        surface_rough_areas(project, &rough()).unwrap()
    );
    let mut no_feed = project.clone();
    no_feed.tools[0].feed_mm_min = None;
    assert!(matches!(
        surface_rough_areas(&no_feed, &rough()),
        Err(CamError::MissingFeed { .. })
    ));
}

/// How far apart the cutter is put down along a move for
/// [`deepest_entry`], mm.
const SWEEP_STEP_MM: f64 = 0.05;

/// Where the cutter's tip is along every cutting move of `toolpath`:
/// at its ends and every [`SWEEP_STEP_MM`] or less between, an arc
/// along its curve and not its chord, the height taken evenly along
/// either.
pub(in crate::surface) fn cutter_positions(toolpath: &Toolpath) -> Vec<Point3> {
    let mut out = Vec::new();
    for w in toolpath.moves.windows(2) {
        let (from, to) = (w[0].to, w[1].to);
        let turn = match w[1].kind {
            MoveKind::Linear => None,
            MoveKind::ArcCcw { centre } => Some((centre, 1.0)),
            MoveKind::ArcCw { centre } => Some((centre, -1.0)),
            MoveKind::Rapid | MoveKind::Dwell { .. } => continue,
        };
        match turn {
            None => {
                let length_mm = from.xy().distance_to(to.xy()).max((from.z - to.z).abs());
                let steps = (length_mm / SWEEP_STEP_MM).ceil().max(1.0);
                let mut k = 0.0;
                while k <= steps {
                    let t = k / steps;
                    out.push(Point3::new(
                        from.x + (to.x - from.x) * t,
                        from.y + (to.y - from.y) * t,
                        from.z + (to.z - from.z) * t,
                    ));
                    k += 1.0;
                }
            }
            Some((centre, sense)) => {
                let radius_mm = from.xy().distance_to(centre);
                let start = (from.y - centre.y).atan2(from.x - centre.x);
                let end = (to.y - centre.y).atan2(to.x - centre.x);
                // The way round the arc goes, a whole turn when it
                // ends where it starts.
                let mut sweep = (end - start) * sense;
                if sweep <= 1e-12 {
                    sweep += std::f64::consts::TAU;
                }
                let steps = (radius_mm * sweep / SWEEP_STEP_MM).ceil().max(1.0);
                let mut k = 0.0;
                while k <= steps {
                    let t = k / steps;
                    let at = start + sense * sweep * t;
                    out.push(Point3::new(
                        centre.x + radius_mm * at.cos(),
                        centre.y + radius_mm * at.sin(),
                        from.z + (to.z - from.z) * t,
                    ));
                    k += 1.0;
                }
            }
        }
    }
    out
}

/// The triangles of `op`'s mesh targets as its surface places them:
/// the solid a rough must keep out of, in project space.
fn placed_triangles(project: &Project, op: &SurfaceRoughOp) -> Vec<[Point3; 3]> {
    let surface = Surface::of_rough(project, op).unwrap();
    surface
        .targets
        .iter()
        .flat_map(|target| match &target.placed {
            Placed::Mesh { mesh, .. } => mesh.corners().collect::<Vec<_>>(),
            Placed::Picture(_) | Placed::Contour(_) => Vec::new(),
        })
        .collect()
}

/// The part of triangle `corners` at or above `z_mm`, seen from above:
/// up to four points, in order round it.
fn seen_above(corners: [Point3; 3], z_mm: f64) -> Vec<Point> {
    let mut out = Vec::new();
    for k in 0..3 {
        let (a, b) = (corners[k], corners[(k + 1) % 3]);
        if a.z >= z_mm {
            out.push(a.xy());
        }
        if (a.z >= z_mm) != (b.z >= z_mm) {
            let t = (z_mm - a.z) / (b.z - a.z);
            out.push(Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
        }
    }
    out
}

/// How far `p` is from the convex polygon `polygon` (a point, a line or
/// an area), mm: nothing when it is in it.
fn distance_to_polygon_mm(p: Point, polygon: &[Point]) -> f64 {
    let count = polygon.len();
    let mut nearest = f64::INFINITY;
    let (mut left, mut right) = (0, 0);
    for k in 0..count {
        let (a, b) = (polygon[k], polygon[(k + 1) % count]);
        let (ex, ey) = (b.x - a.x, b.y - a.y);
        let (px, py) = (p.x - a.x, p.y - a.y);
        let cross = ex * py - ey * px;
        if cross > 0.0 {
            left += 1;
        } else if cross < 0.0 {
            right += 1;
        }
        let length2 = ex * ex + ey * ey;
        let t = if length2 > 0.0 {
            ((px * ex + py * ey) / length2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        nearest = nearest.min((px - ex * t).hypot(py - ey * t));
    }
    if count >= 3 && (left == 0 || right == 0) && left + right > 0 {
        0.0
    } else {
        nearest
    }
}

/// S24 against the model itself, with no grid between: how far, mm in
/// plan, a flat cutter of `radius_mm` gets into the solid `triangles`
/// bound at its worst along the cutting moves of `toolpath`
/// ([`cutter_positions`]), and where its tip then is. The cutter is a
/// cylinder from its tip up, so it is in the solid when any point of
/// the solid's skin at or above its tip is nearer its axis than its
/// radius: measured exactly, to each triangle's part more than
/// [`TIP_SLACK_MM`] above the tip. A
/// cutter that leaves something is tested grown by it: `radius_mm` the
/// radius and what is left beside the model, and its tip lowered by
/// `lower_mm`, what is left above.
fn deepest_entry(
    toolpath: &Toolpath,
    radius_mm: f64,
    lower_mm: f64,
    triangles: &[[Point3; 3]],
) -> (f64, Point3) {
    let mut worst = (0.0_f64, Point3::new(0.0, 0.0, 0.0));
    let boxed: Vec<([Point3; 3], Rect, f64)> = triangles
        .iter()
        .map(|&[a, b, c]| {
            let plan = Rect {
                min: Point::new(a.x.min(b.x).min(c.x), a.y.min(b.y).min(c.y)),
                max: Point::new(a.x.max(b.x).max(c.x), a.y.max(b.y).max(c.y)),
            };
            ([a, b, c], plan, a.z.max(b.z).max(c.z))
        })
        .collect();
    for at in cutter_positions(toolpath) {
        let tip_mm = at.z - lower_mm + TIP_SLACK_MM;
        for (corners, plan, top_mm) in &boxed {
            if *top_mm < tip_mm
                || at.x < plan.min.x - radius_mm
                || at.x > plan.max.x + radius_mm
                || at.y < plan.min.y - radius_mm
                || at.y > plan.max.y + radius_mm
            {
                continue;
            }
            let part = seen_above(*corners, tip_mm);
            if part.is_empty() {
                continue;
            }
            let entry_mm = radius_mm - distance_to_polygon_mm(at.xy(), &part);
            if entry_mm > worst.0 {
                worst = (entry_mm, at);
            }
        }
    }
    worst
}

/// The step of the ball's roughs, mm.
const BALL_STEP_MM: f64 = 6.0;

/// A ball of radius 10 mm standing at (50, 40) from 2 mm up, in stock
/// 27 mm thick: its equator is at 12 mm, half way between the levels a
/// 6 mm step puts at 15 and 9.
///
/// The step is that large for a reason. A section over 95 % of the
/// model's outline is taken as the whole outline from there down
/// (`SOLID_FLOOR_FRACTION`, upstream's solid floor), which hides the
/// flaw whenever the level above the widest part is within 0.2236 of
/// the radius of it: with a 4 mm step the section at 14 is 96 % of the
/// outline and the equator is kept by that rule alone. At 15 it is
/// 91 %.
fn ball_between_levels() -> crate::surface::tests::Stood {
    stood(
        shapes::ball(10.0, 48, 12),
        Point::new(50.0, 40.0),
        2.0,
        27.0,
    )
}

/// How far above the cutter's tip a part of the model must be to count
/// in [`deepest_entry`], mm: a section is taken a millionth of the
/// model's height above its level (`section::hair_mm`, 0.00002 mm for
/// the ball), so on a shallow face the model may be over the cutter's
/// edge and under that much above its tip.
const TIP_SLACK_MM: f64 = 2.5e-5;

/// What the sections of the two levels about the ball's equator miss
/// of it, mm: `r − √(r² − (step / 2)²)`, which for a small step is
/// `step² / (8 r)`. 0.4606 mm for the ball of [`ball_between_levels`]
/// with its 6 mm step (`step² / (8 r)` is 0.45).
fn bulge_mm(radius_mm: f64, step_mm: f64) -> f64 {
    radius_mm - (radius_mm.powi(2) - (step_mm / 2.0).powi(2)).sqrt()
}

/// S24 where a model is widest between two levels (the safety pass's
/// finding in slice 12): a ball roughed with a step that straddles its
/// equator, leaving nothing. A flat cutter is a cylinder from its tip
/// up, so at the level under the equator it must stay its radius from
/// the equator, not from the ball's narrower section at the level.
/// Swept along every cutting move against the ball's own triangles, no
/// point of the cutter is in the ball.
///
/// Protecting only the levels' sections (PureCutCNC's rule, and this
/// rough's before the fix) puts the cutter [`bulge_mm`] into the ball,
/// 0.46 mm here: the failure this test is for.
#[test]
fn a_ball_is_not_cut_into_between_two_levels() {
    let stood = ball_between_levels();
    let op = SurfaceRoughOp {
        step_down_mm: Some(BALL_STEP_MM),
        ..rough()
    };
    let (toolpath, warnings) = generated(&stood.project, &op);
    assert_eq!(warnings, []);
    assert_eq!(levels_cut(&toolpath), [21.0, 15.0, 9.0, 3.0, 2.0]);
    let triangles = placed_triangles(&stood.project, &op);
    let (entry_mm, at) = deepest_entry(&toolpath, R, 0.0, &triangles);
    let flaw_mm = bulge_mm(10.0, BALL_STEP_MM);
    assert!((flaw_mm - 0.4606).abs() < 1e-4 && (flaw_mm - 36.0 / 80.0).abs() < 0.011);
    assert!(
        entry_mm <= 1e-6,
        "the cutter is {entry_mm:.6} mm inside the ball with its tip at {at:?}; \
         protecting only the levels' sections predicts {flaw_mm:.4} mm \
         (step² / (8 r) = 0.45)"
    );
    // The cutter still comes to the ball: at the level under the
    // equator its edge passes within a few hundredths of the equator's
    // corners (the ring is offset from the ball's faceted shadow).
    let nearest_mm = cutter_positions(&toolpath)
        .into_iter()
        .filter(|p| p.z <= 9.0 + 1e-9)
        .map(|p| p.xy().distance_to(stood.at) - R)
        .fold(f64::INFINITY, f64::min);
    assert!(
        (10.0 * (std::f64::consts::PI / 48.0).cos() - 1e-3..10.0 + 0.02).contains(&nearest_mm),
        "under the equator the cutter's edge is {nearest_mm} mm from the axis"
    );
}

/// The same ball with stock to leave, 0.5 mm beside it and 0.3 mm
/// above: the leave is kept round the equator too, and not used up by
/// what the levels' sections miss. The cutter grown by the leave (its
/// radius and 0.5 mm, its tip 0.3 mm lower) is nowhere in the ball.
#[test]
fn a_ball_keeps_its_leave_between_two_levels() {
    let stood = ball_between_levels();
    let op = SurfaceRoughOp {
        step_down_mm: Some(BALL_STEP_MM),
        leave_radial_mm: 0.5,
        leave_axial_mm: 0.3,
        ..rough()
    };
    let (toolpath, _) = generated(&stood.project, &op);
    let triangles = placed_triangles(&stood.project, &op);
    let (entry_mm, at) = deepest_entry(&toolpath, R + 0.5, 0.3, &triangles);
    assert!(
        entry_mm <= 1e-6,
        "the cutter grown by its leave is {entry_mm:.6} mm inside the ball with its tip at \
         {at:?}; protecting only the levels' sections predicts about {:.4} mm",
        bulge_mm(10.0, BALL_STEP_MM)
    );
    // And the bare cutter is the leave away, or more.
    let (bare_mm, _) = deepest_entry(&toolpath, R + 0.5 - 0.01, 0.3, &triangles);
    assert!(bare_mm <= 0.0, "{bare_mm}");
}

/// The check has teeth, and the flaw is the size it is said to be: the
/// sections of the two levels about the equator, joined, are
/// [`bulge_mm`] short of the equator, as the faceted ball has it.
#[test]
fn the_levels_sections_alone_miss_the_bulge() {
    let stood = ball_between_levels();
    let op = SurfaceRoughOp {
        step_down_mm: Some(BALL_STEP_MM),
        ..rough()
    };
    let surface = Surface::of_rough(&stood.project, &op).unwrap();
    let (sections, _) = surface.sections(1.0).unwrap();
    let reach_mm = |z_mm: f64| {
        sections
            .at(z_mm, 0.0, ROUGH_SECTION_BUDGET)
            .unwrap()
            .regions
            .iter()
            .flat_map(|r| r.outer().polyline().vertices().iter().map(|v| v.point()))
            .map(|p| p.distance_to(stood.at))
            .fold(0.0, f64::max)
    };
    let widest_mm = reach_mm(15.0).max(reach_mm(9.0));
    // The ball is turned in bands of 7.5°: its skin at 3 mm from the
    // equator is a chord's sagitta inside the round ball's.
    let missed_mm = 10.0 - widest_mm;
    assert!(
        (missed_mm - bulge_mm(10.0, BALL_STEP_MM)).abs() < 0.03,
        "the sections reach {widest_mm} mm: {missed_mm} short"
    );
    assert!((reach_mm(12.0 - 1e-3) - 10.0).abs() < 1e-3);
}

/// A heightmap has nothing under anything: every section of it holds
/// the sections above it, so what a level protects is its own contour
/// of the grid and the rule for meshes adds nothing.
#[test]
fn a_heightmaps_section_holds_every_section_above() {
    let project = relief_project();
    let op = SurfaceRoughOp {
        targets: vec![InstanceId::new("i3")],
        ..sample_surface_rough()
    };
    let surface = Surface::of_rough(&project, &op).unwrap();
    let (sections, _) = surface.sections(0.5).unwrap();
    let mut above: Vec<Region> = Vec::new();
    let mut levels = 0;
    let mut z_mm = surface.stock_top_z_mm() - 0.25;
    while z_mm >= surface.floor_z_mm() {
        let section = sections.at(z_mm, 0.0, ROUGH_SECTION_BUDGET).unwrap();
        if !above.is_empty() {
            let outside = difference(&above, &section.regions, BOUNDARY_TOLERANCE_MM);
            assert!(
                area_mm2(&outside) <= 1e-6,
                "at {z_mm}: {} mm² of a section above is outside",
                area_mm2(&outside)
            );
            levels += 1;
        }
        above = section.regions;
        z_mm -= 0.25;
    }
    assert!(levels >= 8, "{levels}");
}

/// Acceptance 230 (capability 200): a Surface Rough's raster lines are
/// cut back and forth whatever the Direction. Under Conventional and
/// under Climb, the long straight cuts along the raster's angle run in
/// both senses; Direction sets only the wall rings.
#[test]
fn rough_raster_lines_run_both_ways_under_either_direction() {
    let stood = stood(mesa(), Point::new(50.0, 40.0), 0.0, 18.0);
    for direction in [CutDirection::Conventional, CutDirection::Climb] {
        let op = SurfaceRoughOp {
            boundary: Boundary::WholeStock,
            clearance: ClearanceStrategy::Raster { angle_deg: 0.0 },
            direction,
            ..rough()
        };
        let (toolpath, _) = generated(&stood.project, &op);
        let (mut plus, mut minus) = (0usize, 0usize);
        let mut at = toolpath
            .moves
            .first()
            .map_or(Point3::new(0.0, 0.0, 0.0), |m| m.to);
        for mv in &toolpath.moves {
            let (dx, dy) = (mv.to.x - at.x, mv.to.y - at.y);
            // A raster line: a level cut along X longer than 5 mm.
            if mv.is_cut() && dy.abs() < 1e-9 && (mv.to.z - at.z).abs() < 1e-9 && dx.abs() > 5.0 {
                if dx > 0.0 {
                    plus += 1;
                } else {
                    minus += 1;
                }
            }
            at = mv.to;
        }
        assert!(
            plus > 3 && minus > 3,
            "{direction:?}: {plus} raster lines toward +X, {minus} toward −X"
        );
    }
}
