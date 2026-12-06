// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Waterline parity with PureCutCNC (design, open question 2;
//! functional acceptance 183): `tests/golden/surface-cone-waterline`.

use super::*;
use crate::surface::parallel::tests::{RIM_SLACK_MM, mesh_top_mm};

/// The case's project and PureCutCNC's moves in its frame, mm: a point
/// `(x, y, z)` in inches is `(25.4 x, 25.4 y + 8, 25.4 z)` here (the
/// case's README).
fn case() -> (Project, serde_json::Value) {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/surface-cone-waterline");
    let project = dc_project::load(&std::fs::read(dir.join("dreamcarve.dcv")).unwrap())
        .unwrap()
        .project;
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("toolpath.json")).unwrap()).unwrap();
    (project, json)
}

/// Each run of PureCutCNC's cutting moves between two lifts, as its
/// points, mm, in the case's frame.
fn golden_runs(json: &serde_json::Value) -> Vec<Vec<Point3>> {
    let point = |v: &serde_json::Value| {
        let of = |axis: &str| v[axis].as_f64().unwrap() * 25.4;
        Point3::new(of("x"), of("y") + 8.0, of("z"))
    };
    let mut runs: Vec<Vec<Point3>> = Vec::new();
    let mut current: Vec<Point3> = Vec::new();
    for m in json[0]["toolpath"]["moves"].as_array().unwrap() {
        if m["kind"] == "cut" {
            if current.is_empty() {
                current.push(point(&m["from"]));
            }
            current.push(point(&m["to"]));
        } else if !current.is_empty() {
            runs.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        runs.push(current);
    }
    runs
}

/// The cone's axis in the case's frame, mm: the middle of PureCutCNC's
/// lowest ring.
fn axis_of(runs: &[Vec<Point3>]) -> Point {
    let lowest = runs
        .iter()
        .min_by(|a, b| a[0].z.total_cmp(&b[0].z))
        .unwrap();
    let n = lowest.len() as f64;
    Point::new(
        lowest.iter().map(|p| p.x).sum::<f64>() / n,
        lowest.iter().map(|p| p.y).sum::<f64>() / n,
    )
}

/// The least, mean and greatest distance of `points` from `axis`, mm.
fn radii(points: &[Point3], axis: Point) -> (f64, f64, f64) {
    let d: Vec<f64> = points.iter().map(|p| p.xy().distance_to(axis)).collect();
    let n = d.len() as f64;
    (
        d.iter().copied().fold(f64::INFINITY, f64::min),
        d.iter().sum::<f64>() / n,
        d.iter().copied().fold(0.0, f64::max),
    )
}

/// The mean height of `points`, mm.
fn mean_z(points: &[Point3]) -> f64 {
    points.iter().map(|p| p.z).sum::<f64>() / points.len() as f64
}

/// PureCutCNC's run that is the same ring as `points`: the nearest in
/// mean radius and mean height together.
fn matching<'r>(runs: &'r [Vec<Point3>], points: &[Point3], axis: Point) -> &'r [Point3] {
    let (r, z) = (radii(points, axis).1, mean_z(points));
    let score = |run: &Vec<Point3>| (radii(run, axis).1 - r).abs() + (mean_z(run) - z).abs();
    runs.iter()
        .min_by(|a, b| score(a).total_cmp(&score(b)))
        .unwrap()
}

/// The distance from `p` to the closed polyline `ring`, in plan, mm.
fn to_ring_mm(p: Point, ring: &[Point3]) -> f64 {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| {
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let length_sq = dx * dx + dy * dy;
            let t = if length_sq > 0.0 {
                (((p.x - a.x) * dx + (p.y - a.y) * dy) / length_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (p.x - a.x - dx * t).hypot(p.y - a.y - dy * t)
        })
        .fold(f64::INFINITY, f64::min)
}

/// The height of the closed polyline `ring` at its point nearest `p`.
fn ring_z_near(p: Point, ring: &[Point3]) -> f64 {
    ring.iter()
        .min_by(|a, b| a.xy().distance_to(p).total_cmp(&b.xy().distance_to(p)))
        .map_or(f64::NAN, |q| q.z)
}

/// The case's levels, mm: the model's top, 44.45 mm, then every 0.6 mm
/// below it to the floor, 0, which is one (the model has no flat).
fn lattice() -> Vec<f64> {
    let mut out: Vec<f64> = (0..75).map(|k| 44.45 - 0.6 * f64::from(k)).collect();
    out.push(0.0);
    out
}

/// What the README states and the test holds, mm.
const APART_LEAST_MM: f64 = 0.035;
const APART_MOST_MM: f64 = 0.075;
const BELOW_MM: f64 = 0.005;
const ABOVE_MM: f64 = 0.015;

/// Acceptance 183 for Waterline (design, open question 2), on
/// PureCutCNC's own cone fixture (`tests/golden/surface-cone-waterline`,
/// whose README states and justifies each bound):
///
/// - **Levels exactly.** Every level of PureCutCNC's that is a step
///   level (its stepdown lattice from the model's top, and the floor)
///   is one of DreamCarve's, which has those levels and no other: its
///   level rings are at the lattice's heights. Where several levels'
///   rings lie on the floor, DreamCarve cuts the ring once.
/// - **Each level's ring in plan**, against PureCutCNC's ring at the
///   same level: every point of ours is from 0.035 to 0.075 mm outside
///   theirs, our stand-off, less what PureCutCNC's mitres and the
///   24-sided cone's facets take back.
/// - **Z**: at its point nearest each of ours, theirs is no more than
///   0.005 mm above ours and no more than 0.015 mm below, but where the
///   ring is on the floor.
/// - Not compared, by the decided differences: the two levels within a
///   millimetre of the apex, where PureCutCNC replaces its rings with a
///   tip stack (not built here); the level whose ball rides the crease
///   where the cone meets the cylinder (25.85 mm), where PureCutCNC's
///   cell centres miss the crease (measured: 0.031 mm under ours, 0.110
///   over); and the rings either adds between levels, which come from
///   different schemes. That DreamCarve's cutter is under the model
///   nowhere is held against its triangles here too.
#[test]
fn surface_cone_waterline() {
    let (project, json) = case();
    let Some(Operation::SurfaceFinish(op)) = project.operations.first().cloned() else {
        panic!("a finish");
    };
    let (toolpath, warnings, pieces) = traced(&project, &op, &Limits::DEFAULT).unwrap();
    // (Upstream's cone stands on the stock's bottom and is cut free.)
    let warnings = crate::surface::tests::but_freed(&warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    let lattice = lattice();
    let on = |set: &[f64], z: f64| set.iter().any(|l| (l - z).abs() < 1e-6);

    // Levels.
    let mut ours: Vec<f64> = pieces
        .iter()
        .filter(|p| !p.added)
        .map(|p| p.bound_mm + 3.0)
        .collect();
    ours.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    assert!(ours.iter().all(|z| on(&lattice, *z)), "{ours:?}");
    let floor_rings = |z: f64| z - 3.0 <= 1e-9;
    for level in &lattice {
        assert!(
            on(&ours, *level) || floor_rings(*level),
            "level {level} is not cut"
        );
    }
    let theirs: Vec<f64> = json[0]["toolpath"]["stepLevels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|z| z.as_f64().unwrap() * 25.4)
        .filter(|z| on(&lattice, *z))
        .collect();
    assert!(theirs.len() > 40, "{theirs:?}");
    for level in &theirs {
        assert!(
            on(&ours, *level) || floor_rings(*level),
            "PureCutCNC's level {level}"
        );
    }

    // Each level's ring.
    let runs = golden_runs(&json);
    let axis = axis_of(&runs);
    let mut compared = 0;
    let (mut least, mut most, mut below, mut above) = (f64::INFINITY, 0.0_f64, 0.0_f64, 0.0_f64);
    for piece in pieces.iter().filter(|p| !p.added && p.closed) {
        let level = piece.bound_mm + 3.0;
        if level > 44.45 - 1.0 || (level - 25.85).abs() < 1e-6 {
            continue;
        }
        compared += 1;
        let points = points_of(&toolpath, piece);
        let run = matching(&runs, &points, axis);
        for p in &points {
            let apart = to_ring_mm(p.xy(), run);
            least = least.min(apart);
            most = most.max(apart);
            if p.z > 1e-9 {
                let dz = p.z - ring_z_near(p.xy(), run);
                below = below.max(-dz);
                above = above.max(dz);
            }
        }
    }
    eprintln!(
        "surface-cone-waterline: {compared} rings; ours {least:.4} to {most:.4} mm outside theirs; theirs at most {below:.4} mm above ours and {above:.4} below"
    );
    assert!(compared > 60, "{compared}");
    assert!(
        least >= APART_LEAST_MM && most <= APART_MOST_MM,
        "{least} {most}"
    );
    assert!(below <= BELOW_MM && above <= ABOVE_MM, "{below} {above}");

    // Under the model's own triangles nowhere.
    let deepest = deepest_into_mm(&project, &op, &toolpath, 1.0);
    eprintln!("surface-cone-waterline: at most {deepest:.7} mm into the model");
    assert!(deepest <= 1e-6, "{deepest}");
}

/// How far the cutter of Surface Finish `op` of `project` is, at most,
/// under the model's own triangles along `toolpath`, mm: put down every
/// `step_mm` along every cutting move and measured at 97 points of its
/// underside. 0 when it is under them nowhere.
fn deepest_into_mm(
    project: &Project,
    op: &SurfaceFinishOp,
    toolpath: &Toolpath,
    step_mm: f64,
) -> f64 {
    let surface = Surface::of_finish(project, op).unwrap();
    let mesh = surface.mesh.clone().unwrap();
    let tip = *surface.tip();
    let mut under: Vec<(f64, f64, f64)> = vec![(0.0, 0.0, 0.0)];
    for ring in 1..=6 {
        let d = (tip.radius_mm() - RIM_SLACK_MM) * f64::from(ring) / 6.0;
        for spoke in 0..16 {
            let a = f64::from(spoke) * std::f64::consts::TAU / 16.0;
            under.push((d * a.cos(), d * a.sin(), tip.height_mm(d).unwrap()));
        }
    }
    let mut deepest = 0.0_f64;
    for (a, b, _) in cuts(toolpath) {
        let steps = (a.xy().distance_to(b.xy()) / step_mm).ceil().max(1.0) as u32;
        for k in 0..=steps {
            let t = f64::from(k) / f64::from(steps);
            let at = Point3::new(
                a.x + (b.x - a.x) * t,
                a.y + (b.y - a.y) * t,
                a.z + (b.z - a.z) * t,
            );
            for &(dx, dy, up_mm) in &under {
                if let Some(top) = mesh_top_mm(&mesh, Point::new(at.x + dx, at.y + dy)) {
                    deepest = deepest.max(top - (at.z + up_mm));
                }
            }
        }
    }
    deepest
}

// ── The block ───────────────────────────────────────────────────────

/// A cutting move, from and to, mm, in the case's frame.
type BlockCut = (Point3, Point3);

/// The block case's project and PureCutCNC's cutting moves, mapped to
/// the case's frame: `(x, 76.2 − y, z)`, mm (the case's README).
fn block_case() -> (Project, serde_json::Value, Vec<BlockCut>) {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/surface-block-waterline");
    let project = dc_project::load(&std::fs::read(dir.join("dreamcarve.dcv")).unwrap())
        .unwrap()
        .project;
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("toolpath.json")).unwrap()).unwrap();
    let point = |v: &serde_json::Value| {
        let of = |axis: &str| v[axis].as_f64().unwrap();
        Point3::new(of("x"), 76.2 - of("y"), of("z"))
    };
    let cuts = json[0]["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["kind"] == "cut")
        .map(|m| (point(&m["from"]), point(&m["to"])))
        .collect();
    (project, json, cuts)
}

/// The distance in plan from `p` to `cut`, mm.
fn to_cut_mm(p: Point, (a, b): BlockCut) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length_sq = dx * dx + dy * dy;
    let t = if length_sq > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - a.x - dx * t).hypot(p.y - a.y - dy * t)
}

/// The points of `cuts` every 0.25 mm in plan, both ends among them.
fn sampled(cuts: &[BlockCut]) -> Vec<Point3> {
    let mut out = Vec::new();
    for &(a, b) in cuts {
        let steps = (a.xy().distance_to(b.xy()) / 0.25).ceil().max(1.0) as u32;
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

/// The corners of PureCutCNC's cuts with the radius of each one's
/// neighbourhood, as the rough goldens define them
/// (`crates/dc-cam/tests/surface_golden.rs`, `corner_discs`): a point
/// where consecutive cuts turn by more than 20°, and round it the disc
/// of radius `2.42 · g + 0.05` mm, `g` being how far the corner is, in
/// plan, from `ours`, DreamCarve's level rings.
fn block_corners(golden: &[BlockCut], ours: &[Point3]) -> Vec<(Point, f64)> {
    // The cuts in runs, each run's cuts end to end; a closed run turns
    // at its start too.
    let mut runs: Vec<Vec<BlockCut>> = Vec::new();
    for &cut in golden {
        match runs.last_mut() {
            Some(run) if run.last().is_some_and(|last| last.1 == cut.0) => run.push(cut),
            _ => runs.push(vec![cut]),
        }
    }
    let mut discs = Vec::new();
    for run in &runs {
        let closed = run.len() > 2 && run[0].0 == run[run.len() - 1].1;
        let pairs = run
            .windows(2)
            .map(|w| (w[0], w[1]))
            .chain(closed.then(|| (run[run.len() - 1], run[0])));
        for ((a, b), (c, d)) in pairs {
            let (u, v) = (b.xy() - a.xy(), d.xy() - c.xy());
            if u.length() < 1e-9 || v.length() < 1e-9 {
                continue;
            }
            if u.cross(v).atan2(u.dot(v)).abs() > 20.0_f64.to_radians() {
                let gap = ours
                    .iter()
                    .map(|p| p.xy().distance_to(b.xy()))
                    .fold(f64::INFINITY, f64::min);
                // A corner of a ring that is none of ours' counterpart,
                // as the top's added rings are, has no ring of ours near.
                if gap <= CORNER_GAP_MM {
                    discs.push((b.xy(), 2.42 * gap + 0.05));
                }
            }
        }
    }
    discs
}

/// How far from DreamCarve's level rings a corner of PureCutCNC's may be
/// and be the corner of one of their counterparts, mm: a mitre stands
/// `(√2 − 1)` of the ring's offset off a round join, 0.69 mm for this
/// cutter's radius and DreamCarve's stand-off.
const CORNER_GAP_MM: f64 = 1.0;

/// The block's levels, mm: the model's top, 17.78 mm, and every
/// 1.27 mm below it to the floor; its three flats (12.7, 10.16 and
/// 6.35 mm) are on that lattice.
fn block_lattice() -> Vec<f64> {
    (0..=14).map(|k| 17.78 - 1.27 * f64::from(k)).collect()
}

/// The levels with nothing but walls, where PureCutCNC cuts only level
/// rings, mm: those not at a flat.
const BLOCK_WALL_LEVELS: [f64; 11] = [
    16.51, 15.24, 13.97, 11.43, 8.89, 7.62, 5.08, 3.81, 2.54, 1.27, 0.0,
];

/// The block's flats, mm: the plate's top, which the boss stands on, the
/// rectangular recess's floor and the round one's.
const BLOCK_FLATS_MM: [f64; 3] = [12.7, 10.16, 6.35];

/// What the block's README states and the test holds, mm.
const BLOCK_APART_LEAST_MM: f64 = 0.06;
const BLOCK_APART_MOST_MM: f64 = 0.075;

/// Acceptance 183 for Waterline (design, open question 2), on
/// PureCutCNC's own block fixture (`tests/golden/surface-block-waterline`,
/// whose README states and justifies each bound):
///
/// - **Levels exactly.** DreamCarve's level rings are at the model's
///   top and every 1.27 mm below it to the floor, the flats among them,
///   and at no other height; every one of PureCutCNC's `stepLevels` is
///   one of them.
/// - **Each level's ring in plan**, away from corners as the rough
///   goldens define them: every point of ours is from 0.06 to 0.075 mm
///   from PureCutCNC's cuts at or below its level, our stand-off; and on
///   the levels of walls alone every point of PureCutCNC's cuts there is
///   no more than 0.075 mm from our rings at that level.
/// - **Z**: each of our level rings is at its level. The ring of
///   PureCutCNC's nearest each point of ours is at the same height up to
///   the plate's top; on the boss's walls above it, PureCutCNC lets its
///   flat cutter down to the foot of the wall, the plate at 12.7 mm, and
///   DreamCarve keeps it at the level.
/// - Not compared: the corners' neighbourhoods, where PureCutCNC mitres
///   and DreamCarve joins round; the rings either program adds between
///   levels and on the flats and the top, which come from different
///   schemes; the direction, the order and the feeds. That DreamCarve's
///   cutter is under the model nowhere is held against its triangles.
#[test]
fn surface_block_waterline() {
    let (project, json, golden) = block_case();
    let Some(Operation::SurfaceFinish(op)) = project.operations.first().cloned() else {
        panic!("a finish");
    };
    let (toolpath, warnings, pieces) = traced(&project, &op, &Limits::DEFAULT).unwrap();
    // (Upstream's block stands on the stock's bottom and is cut free.)
    let warnings = crate::surface::tests::but_freed(&warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    let lattice = block_lattice();
    let on = |set: &[f64], z: f64| set.iter().any(|l| (l - z).abs() < 1e-5);

    // Levels: ours are the lattice, every one; PureCutCNC's are among
    // them. (A flat cutter's rim is at its tip: a ring's bound is its
    // level.)
    let mut ours: Vec<f64> = pieces
        .iter()
        .filter(|p| !p.added)
        .map(|p| p.bound_mm)
        .collect();
    ours.sort_by(|a, b| b.total_cmp(a));
    ours.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    assert_eq!(ours.len(), lattice.len(), "{ours:?}");
    assert!(ours.iter().all(|z| on(&lattice, *z)), "{ours:?}");
    let theirs: Vec<f64> = json[0]["toolpath"]["stepLevels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|z| z.as_f64().unwrap())
        .collect();
    assert!(theirs.len() > 10, "{theirs:?}");
    assert!(theirs.iter().all(|z| on(&ours, *z)), "{theirs:?}");

    // Our level rings, each point with its level.
    let ring_points: Vec<(Point3, f64)> = pieces
        .iter()
        .filter(|p| !p.added)
        .flat_map(|piece| {
            points_of(&toolpath, piece)
                .into_iter()
                .map(move |p| (p, piece.bound_mm))
        })
        .collect();
    let plan: Vec<Point3> = ring_points.iter().map(|(p, _)| *p).collect();
    let discs = block_corners(&golden, &plan);
    let in_corner = |p: Point| discs.iter().any(|(at, r)| at.distance_to(p) <= *r);

    // Ours against theirs at or below the level, outside corners, and
    // the height of theirs there.
    let (mut least, mut most, mut off_z, mut compared) = (f64::INFINITY, 0.0_f64, 0.0_f64, 0);
    let (mut same_z, mut let_down) = (0, 0);
    for (p, level) in &ring_points {
        assert!(
            (p.z - level).abs() < 1e-5,
            "{p:?} is not at its level {level}"
        );
        if in_corner(p.xy()) {
            continue;
        }
        compared += 1;
        let (apart, nearest) = golden
            .iter()
            .filter(|(a, b)| a.z.max(b.z) <= level + 1e-5)
            .map(|cut| (to_cut_mm(p.xy(), *cut), *cut))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        least = least.min(apart);
        most = most.max(apart);
        // At our level, or let down to a flat below it.
        let z = nearest.0.z.min(nearest.1.z);
        if (z - level).abs() < 1e-5 {
            same_z += 1;
        } else {
            let_down += 1;
            let to_flat = BLOCK_FLATS_MM
                .iter()
                .filter(|f| **f < level - 1e-5)
                .map(|f| (z - f).abs())
                .fold(f64::INFINITY, f64::min);
            off_z = off_z.max(to_flat).max((nearest.0.z - nearest.1.z).abs());
        }
    }
    // Theirs at each level of walls alone against ours there.
    let mut back = 0.0_f64;
    for level in BLOCK_WALL_LEVELS {
        let at_level: Vec<BlockCut> = golden
            .iter()
            .copied()
            .filter(|(a, b)| (a.z - level).abs() < 1e-5 && (b.z - level).abs() < 1e-5)
            .collect();
        let ours_here: Vec<BlockCut> = pieces
            .iter()
            .filter(|p| !p.added && (p.bound_mm - level).abs() < 1e-6)
            .flat_map(|piece| {
                let points = points_of(&toolpath, piece);
                let wrap = piece.closed.then(|| (points[points.len() - 1], points[0]));
                points
                    .windows(2)
                    .map(|w| (w[0], w[1]))
                    .chain(wrap)
                    .collect::<Vec<_>>()
            })
            .collect();
        for q in sampled(&at_level) {
            if in_corner(q.xy()) {
                continue;
            }
            let apart = ours_here
                .iter()
                .map(|cut| to_cut_mm(q.xy(), *cut))
                .fold(f64::INFINITY, f64::min);
            back = back.max(apart);
        }
    }
    eprintln!(
        "surface-block-waterline: {compared} points; ours {least:.4} to {most:.4} mm from theirs, theirs at most {back:.4} mm from ours; theirs at our height at {same_z} and let down to a flat at {let_down} (off a flat by {off_z:.6} mm); {} corners, the widest {:.3} mm",
        discs.len(),
        discs.iter().map(|d| d.1).fold(0.0, f64::max)
    );
    assert!(compared > 1_000, "{compared}");
    assert!(
        least >= BLOCK_APART_LEAST_MM && most <= BLOCK_APART_MOST_MM,
        "{least} {most}"
    );
    assert!(back <= BLOCK_APART_MOST_MM, "{back}");
    assert!(same_z > 100 && let_down > 100, "{same_z} {let_down}");
    assert!(off_z <= 1e-5, "{off_z}");

    let deepest = deepest_into_mm(&project, &op, &toolpath, 0.5);
    eprintln!("surface-block-waterline: at most {deepest:.7} mm into the model");
    assert!(deepest <= 1e-6, "{deepest}");
}
