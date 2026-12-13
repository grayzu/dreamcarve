// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tests of rest roughing (`docs/specs/phase-7/rest-rough.md`,
//! acceptance 249 to 256, S37) on a generated mesh: three blocks in a
//! row with a slot between each two, one the small end mill fits and one
//! it does not. The maps' acceptance tests are `dc-job`'s
//! (`tests/rest_rough.rs`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use super::*;
use crate::heightfield::{Cutter, Heightfield};
use crate::run::{RunLabel, ToolRun};
use crate::surface::tests::{bare_project, mesh_model, place, rough_of};
use crate::test_support::assert_safe;
use crate::{WarningCode, generate_surface_rough};
use dc_geometry::{Point, Point3, Polyline, Rect, Transform, TriMesh, mesh::shapes};
use dc_project::test_support::{sample_pocket, tool_6_35_upcut};
use dc_project::{Board, Face, InstanceId, PocketOp, Tool, ToolId};

/// The stock's thickness, mm; the blocks stand from 6 mm to its top.
const THICKNESS_MM: f64 = 18.0;

/// The blocks' bottom, mm above the stock's.
const BOTTOM_MM: f64 = 6.0;

/// The leaves of every rough here, mm, across and down.
const LEAVE_MM: f64 = 0.3;

/// The grid the cut is simulated on, mm.
const GRID_MM: f64 = 0.1;

/// The 3.175 mm end mill, `t5`.
fn small() -> Tool {
    Tool {
        id: ToolId::new("t5"),
        name: "3.175 mm end mill".into(),
        diameter_mm: 3.175,
        ..tool_6_35_upcut()
    }
}

/// The 1.5875 mm end mill, `t6`.
fn smaller() -> Tool {
    Tool {
        id: ToolId::new("t6"),
        name: "1.5875 mm end mill".into(),
        diameter_mm: 1.5875,
        step_down_mm: Some(1.0),
        ..tool_6_35_upcut()
    }
}

/// Three blocks 10 mm wide and 30 mm long side by side from (10, 10),
/// the first gap `slots_mm.0` wide and the second `slots_mm.1`, from 6
/// mm to the stock's top: one mesh, model `m1`, instance `s`, on a 70 ×
/// 50 mm stock, so the big end mill fits round them, with the tools
/// `t1` (6.35 mm), `t5` and `t6`.
fn slotted(slots_mm: (f64, f64)) -> Project {
    let height_mm = THICKNESS_MM - BOTTOM_MM;
    let xs = [10.0, 20.0 + slots_mm.0, 30.0 + slots_mm.0 + slots_mm.1];
    let mut positions = Vec::new();
    let mut triangles = Vec::new();
    for x in xs {
        let block = shapes::block(
            Point3::new(x, 10.0, 0.0),
            Point3::new(x + 10.0, 40.0, height_mm),
        );
        let base = u32::try_from(positions.len()).unwrap();
        positions.extend_from_slice(block.positions());
        triangles.extend(
            block
                .triangles()
                .iter()
                .map(|[a, b, c]| [a + base, b + base, c + base]),
        );
    }
    let mesh = TriMesh::new(positions, triangles).unwrap();
    let mut project = bare_project(70.0, 50.0, THICKNESS_MM);
    project.tools.push(small());
    project.tools.push(smaller());
    project.models.push(mesh_model("m1", &mesh));
    let right = xs[2] + 10.0;
    place(
        &mut project,
        "s",
        Some("m1"),
        vec![Polyline::rect(Point::new(10.0, 10.0), right - 10.0, 30.0)],
        Transform::IDENTITY,
        Some((BOTTOM_MM, THICKNESS_MM)),
    );
    project
}

/// The 6.35 mm rough `o1`, leaving [`LEAVE_MM`] each way.
fn big_rough() -> SurfaceRoughOp {
    SurfaceRoughOp {
        id: OperationId::new("o1"),
        name: "Rough".into(),
        leave_radial_mm: LEAVE_MM,
        leave_axial_mm: LEAVE_MM,
        ..rough_of(&["s"])
    }
}

/// A rest rough `id` of `rest_of` with tool `tool`, as *Add rest rough*
/// makes it: the big rough's settings, by area.
fn rest_rough(id: &str, rest_of: &str, tool: &str) -> SurfaceRoughOp {
    SurfaceRoughOp {
        id: OperationId::new(id),
        name: format!("Rest {id}"),
        tool: ToolId::new(tool),
        rest_of: Some(OperationId::new(rest_of)),
        order: SurfaceOrder::ByArea,
        ..big_rough()
    }
}

/// `project` with `ops` as its operations, in order.
fn with_ops(mut project: Project, ops: &[SurfaceRoughOp]) -> Project {
    project.operations = ops.iter().cloned().map(Operation::SurfaceRough).collect();
    project
}

/// The rough and its rest with the small end mill, on slots 4 and 2.5 mm
/// wide: the small mill fits the first (it needs 3.775 mm with the
/// leave), not the second.
fn two_roughs() -> Project {
    with_ops(
        slotted((4.0, 2.5)),
        &[big_rough(), rest_rough("o2", "o1", "t5")],
    )
}

/// Generates `op` of `project`, held to S1 to S7 and S26 as every
/// generator's is ([`assert_safe`]).
fn generated(project: &Project, op: &SurfaceRoughOp) -> (Toolpath, Vec<Warning>) {
    let (toolpath, warnings) = generate_surface_rough(project, op).unwrap();
    assert_safe(&toolpath, project, &Operation::SurfaceRough(op.clone()));
    (toolpath, warnings)
}

/// The operation `id` of `project`.
fn op_of(project: &Project, id: &str) -> SurfaceRoughOp {
    project
        .operations
        .iter()
        .find_map(|o| match o {
            Operation::SurfaceRough(r) if r.id.as_str() == id => Some(r.clone()),
            _ => None,
        })
        .unwrap()
}

/// What `runs`, each a toolpath and its tool's radius, leave of the
/// stock, cut in turn.
fn simulated(runs: &[(&Toolpath, f64)]) -> Heightfield {
    let bounds = Rect {
        min: Point::new(-5.0, -5.0),
        max: Point::new(75.0, 55.0),
    };
    let mut field = Heightfield::new(bounds, GRID_MM, THICKNESS_MM, None);
    let tool_runs: Vec<ToolRun> = runs
        .iter()
        .enumerate()
        .map(|(k, (toolpath, _))| ToolRun {
            label: RunLabel::Main,
            tool: ToolId::new(format!("r{k}")),
            toolpath: (*toolpath).clone(),
            board: Board::Female,
        })
        .collect();
    let radii: Vec<(ToolId, f64)> = runs
        .iter()
        .enumerate()
        .map(|(k, (_, r))| (ToolId::new(format!("r{k}")), *r))
        .collect();
    field.cut_runs(&tool_runs, |run| {
        let radius_mm = radii
            .iter()
            .find(|(t, _)| *t == run.tool)
            .map_or(1.0, |(_, r)| *r);
        Cutter::Flat { radius_mm }
    });
    field
}

/// The height `field` leaves nearest `p`, mm.
fn height_at(field: &Heightfield, p: Point) -> f64 {
    let (nx, ny) = field.size();
    let mut best = (f64::INFINITY, THICKNESS_MM);
    for i in 0..nx {
        for j in 0..ny {
            let d = field.sample(i, j).distance_to(p);
            if d < best.0 {
                best = (d, field.z_mm(i, j));
            }
        }
    }
    best.1
}

/// Every point a cutting move of `toolpath` starts or ends at.
fn cut_points(toolpath: &Toolpath) -> Vec<Point3> {
    toolpath
        .moves
        .windows(2)
        .filter(|w| w[1].is_cut())
        .flat_map(|w| [w[0].to, w[1].to])
        .collect()
}

/// How far `x` is from the band `from..=to`, mm.
fn off_band(x: f64, (from, to): (f64, f64)) -> f64 {
    (from - x).max(x - to).max(0.0)
}

/// Capability 226, design "Levels and the leftover": the rest's levels
/// are every one of the first rough's, with its own steps between them
/// no taller than its step-down, each in the band of the level at or
/// below it.
#[test]
fn rest_levels_hold_every_root_level_and_step_no_more() {
    let root = [16.0, 14.0, 10.0, 6.3].map(|z_mm| RoughLevel {
        z_mm,
        flat: (z_mm - 10.0).abs() < 1e-9,
    });
    let levels = rest_levels(&root, 18.0, 1.5).unwrap();
    for level in &root {
        assert!(
            levels
                .iter()
                .any(|(l, _)| (l.z_mm - level.z_mm).abs() < 1e-12),
            "{level:?} is not a rest level: {levels:?}"
        );
    }
    let mut above = 18.0;
    for (level, band) in &levels {
        assert!(above - level.z_mm <= 1.5 + 1e-9, "{levels:?}");
        assert!(level.z_mm < above, "{levels:?}");
        assert!(root[*band].z_mm <= level.z_mm + 1e-12, "{levels:?}");
        assert!(
            *band == 0 || root[*band - 1].z_mm > level.z_mm,
            "{levels:?}"
        );
        above = level.z_mm;
    }
    // 18 → 16 is two steps of 1, 14 → 10 three of 4/3, 10 → 6.3 three.
    assert_eq!(levels.len(), 2 + 2 + 3 + 3, "{levels:?}");
    assert_eq!(rest_levels(&root, 18.0, 0.0), Err(LevelsRefused::Step));
}

/// Acceptance 249 (S14): the rest cuts only within its radius of what
/// the rough left, the two slots, and nothing it reached: every cutting
/// point's center is within the small mill's radius of a slot.
#[test]
fn the_rest_cuts_only_round_what_the_rough_left() {
    let project = two_roughs();
    let (toolpath, _) = generated(&project, &op_of(&project, "o2"));
    let points = cut_points(&toolpath);
    assert!(!points.is_empty(), "the rest cuts nothing");
    let r = small().diameter_mm / 2.0;
    for p in points.iter().filter(|p| p.z < THICKNESS_MM - 1e-6) {
        let near = off_band(p.x, (20.0, 24.0)).min(off_band(p.x, (34.0, 36.5)));
        assert!(
            near <= r + 0.01,
            "a cut at {p:?} is {near} mm from every slot"
        );
    }
}

/// Acceptance 250 and 251: after both, the slot the small mill fits is
/// cut to its floor and the other keeps its stock; within the first,
/// the levels are cut top down, none taller than the step-down, and
/// every one of the first rough's levels among them.
#[test]
fn after_both_the_slot_the_small_mill_fits_is_cut_to_its_floor() {
    let project = two_roughs();
    let (rough, _) = generated(&project, &op_of(&project, "o1"));
    let (rest, _) = generated(&project, &op_of(&project, "o2"));
    let alone = simulated(&[(&rough, 3.175)]);
    let both = simulated(&[(&rough, 3.175), (&rest, 3.175 / 2.0)]);
    let in_slot = Point::new(22.0, 25.0);
    assert!(height_at(&alone, in_slot) > THICKNESS_MM - 1e-6);
    let floor_mm = BOTTOM_MM + LEAVE_MM;
    assert!(
        height_at(&both, in_slot) <= floor_mm + 0.01,
        "{}",
        height_at(&both, in_slot)
    );
    assert!(height_at(&both, Point::new(35.25, 25.0)) > THICKNESS_MM - 1e-6);
    // In the slot, top down, in steps no taller than the step-down.
    let zs: Vec<f64> = cut_points(&rest)
        .into_iter()
        .filter(|p| (20.0..=24.0).contains(&p.x) && (10.0..=40.0).contains(&p.y))
        .map(|p| p.z)
        .collect();
    assert!(!zs.is_empty());
    assert!(
        zs.windows(2).all(|w| w[1] <= w[0] + 1e-9),
        "the slot is not cut top down: {zs:?}"
    );
    let mut levels = zs.clone();
    levels.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let step_mm = small().step_down_mm.unwrap();
    assert!(THICKNESS_MM - levels[0] <= step_mm + 1e-9, "{levels:?}");
    assert!(
        levels.windows(2).all(|w| w[0] - w[1] <= step_mm + 1e-9),
        "{levels:?}"
    );
    for z in levels_cut_by(&rough) {
        assert!(
            levels.iter().any(|l| (l - z).abs() < 1e-9),
            "the rough's level {z} is not among {levels:?}"
        );
    }
}

/// The heights `toolpath` cuts level moves at.
fn levels_cut_by(toolpath: &Toolpath) -> Vec<f64> {
    let mut zs: Vec<f64> = toolpath
        .moves
        .windows(2)
        .filter(|w| w[1].is_cut())
        .filter(|w| (w[0].to.z - w[1].to.z).abs() < 1e-9)
        .map(|w| w[1].to.z)
        .collect();
    zs.sort_by(|a, b| b.total_cmp(a));
    zs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    zs
}

/// Capability 227 and S37: an inlet's first level is entered from safe
/// Z, each later one from the level above, inside what it cleared: the
/// rest goes down from safe Z once per inlet, fewer times than it has
/// levels, and every descent that starts below the stock top starts at
/// a level it has cut.
#[test]
fn a_later_level_is_entered_from_the_level_above() {
    let project = two_roughs();
    let (toolpath, _) = generated(&project, &op_of(&project, "o2"));
    let levels = levels_cut_by(&toolpath);
    let safe_mm = THICKNESS_MM + 5.0;
    let from_safe = toolpath
        .moves
        .windows(2)
        .filter(|w| w[0].to.z >= safe_mm - 1e-9 && w[1].to.z < w[0].to.z - 1e-9)
        .count();
    assert!(from_safe >= 1);
    assert!(
        from_safe < levels.len(),
        "{from_safe} entries from safe Z for {} levels",
        levels.len()
    );
    for w in toolpath.moves.windows(2) {
        let (a, b) = (w[0].to, w[1]);
        if b.is_cut() && b.to.z < a.z - 1e-9 && a.z < THICKNESS_MM - 1e-9 {
            assert!(
                levels.iter().any(|z| (z - a.z).abs() < 1e-9),
                "a descent from {a:?} starts at no level"
            );
        }
    }
}

/// Capability 230 and acceptance 255: a chain of three. The 1.5875 mm
/// rest of the 3.175 mm rest cuts only round the slot neither earlier
/// one reached, and after all three that slot is cut to its floor.
#[test]
fn a_chain_of_three_cuts_only_what_the_last_tool_reaches() {
    let project = with_ops(
        slotted((4.0, 2.5)),
        &[
            big_rough(),
            rest_rough("o2", "o1", "t5"),
            rest_rough("o3", "o2", "t6"),
        ],
    );
    let (rough, _) = generated(&project, &op_of(&project, "o1"));
    let (rest, _) = generated(&project, &op_of(&project, "o2"));
    let (last, _) = generated(&project, &op_of(&project, "o3"));
    let r = smaller().diameter_mm / 2.0;
    let points = cut_points(&last);
    assert!(!points.is_empty());
    for p in points.iter().filter(|p| p.z < THICKNESS_MM - 1e-6) {
        let near = off_band(p.x, (34.0, 36.5));
        assert!(
            near <= r + 0.01,
            "a cut at {p:?} is {near} mm from the narrow slot"
        );
    }
    let all = simulated(&[(&rough, 3.175), (&rest, 3.175 / 2.0), (&last, r)]);
    let floor_mm = BOTTOM_MM + LEAVE_MM;
    let h = height_at(&all, Point::new(35.25, 25.0));
    assert!(h <= floor_mm + 0.01, "{h}");
}

/// Capability 229: a rest with a tool no smaller than the rough's
/// reaches nothing left: `rest_of_clears_nothing`, and no move.
#[test]
fn a_tool_no_smaller_clears_nothing() {
    let project = with_ops(
        slotted((4.0, 2.5)),
        &[big_rough(), rest_rough("o2", "o1", "t1")],
    );
    let (toolpath, warnings) = generated(&project, &op_of(&project, "o2"));
    assert!(toolpath.moves.is_empty(), "{toolpath:?}");
    assert!(
        warnings
            .iter()
            .any(|w| w.code() == WarningCode::RestOfClearsNothing),
        "{warnings:?}"
    );
}

/// Capability 227 and acceptance 255, as amended by 247: a slot 1.05
/// times the small mill's diameter, with nothing left beside it, is cut
/// as a full-width slot to its floor, and no hint says so (the retired
/// `rest_rough_slots`).
#[test]
fn a_slot_barely_wider_than_the_mill_is_cut_with_no_hint() {
    let rest = SurfaceRoughOp {
        leave_radial_mm: 0.0,
        leave_axial_mm: 0.0,
        ..rest_rough("o2", "o1", "t5")
    };
    let rough = SurfaceRoughOp {
        leave_radial_mm: 0.0,
        leave_axial_mm: 0.0,
        ..big_rough()
    };
    let first_mm = 1.05 * 3.175;
    let project = with_ops(slotted((first_mm, 1.0)), &[rough.clone(), rest.clone()]);
    let (big, _) = generated(&project, &rough);
    let (toolpath, warnings) = generated(&project, &rest);
    assert!(
        warnings
            .iter()
            .all(|w| w.code().to_string() != "rest_rough_slots"),
        "{warnings:?}"
    );
    let both = simulated(&[(&big, 3.175), (&toolpath, 3.175 / 2.0)]);
    let in_slot = Point::new(20.0 + first_mm / 2.0, 25.0);
    assert!(
        height_at(&both, in_slot) <= BOTTOM_MM + 0.01,
        "the slot is cut to {}",
        height_at(&both, in_slot)
    );
}

/// Capability 224, S14: `rest_of` must name an earlier enabled Surface
/// Rough with the same targets on the same side; anything else is
/// refused before anything is read.
#[test]
fn rest_of_must_name_an_earlier_enabled_rough_of_the_same_targets_and_side() {
    let base = slotted((4.0, 2.5));
    let rest = rest_rough("o2", "o1", "t5");
    let refused = |project: &Project, op: &SurfaceRoughOp| {
        assert_eq!(
            generate_surface_rough(project, op).unwrap_err(),
            CamError::SurfaceRestOfInvalid {
                op: op.id.clone(),
                rest_of: OperationId::new("o1"),
            }
        );
    };
    // Later in the list.
    refused(&with_ops(base.clone(), &[rest.clone(), big_rough()]), &rest);
    // Disabled.
    let off = SurfaceRoughOp {
        enabled: false,
        ..big_rough()
    };
    refused(&with_ops(base.clone(), &[off, rest.clone()]), &rest);
    // Other targets.
    let other = SurfaceRoughOp {
        targets: vec![InstanceId::new("s"), InstanceId::new("s")],
        ..big_rough()
    };
    refused(&with_ops(base.clone(), &[other, rest.clone()]), &rest);
    // The other side.
    let below = SurfaceRoughOp {
        face: Face::Bottom,
        ..big_rough()
    };
    refused(&with_ops(base.clone(), &[below, rest.clone()]), &rest);
    // Not a Surface Rough.
    let mut pocket_first = with_ops(base, std::slice::from_ref(&rest));
    pocket_first.operations.insert(
        0,
        Operation::Pocket(PocketOp {
            id: OperationId::new("o1"),
            ..sample_pocket()
        }),
    );
    refused(&pocket_first, &rest);
}

/// The rest centers of `op` by level, as the safety pass reads them.
fn centres_of(project: &Project, op: &SurfaceRoughOp) -> Vec<(f64, Vec<Region>)> {
    surface_rest_centres(project, op)
        .unwrap()
        .unwrap()
        .into_iter()
        .map(|l| (l.z_mm, l.centres))
        .collect()
}

/// Acceptance 254 (S37), on the generator's side: the rest alone on
/// uncut stock rapids across nowhere below the stock top, feeds only
/// inside its own centers, and cuts nothing of the blocks.
#[test]
fn on_uncut_stock_the_rest_moves_only_in_its_own_areas() {
    let project = two_roughs();
    let rest = op_of(&project, "o2");
    let (toolpath, _) = generated(&project, &rest);
    let centres = centres_of(&project, &rest);
    assert_eq!(check_moves(&toolpath, THICKNESS_MM, &centres, 0.021), None);
    let alone = simulated(&[(&toolpath, 3.175 / 2.0)]);
    let (nx, ny) = alone.size();
    let blocks = [(10.0, 20.0), (24.0, 34.0), (36.5, 46.5)];
    for i in 0..nx {
        for j in 0..ny {
            let p = alone.sample(i, j);
            let inside = (10.0 - LEAVE_MM + 0.01..=40.0 + LEAVE_MM - 0.01).contains(&p.y)
                && blocks
                    .iter()
                    .any(|&(a, b)| (a - LEAVE_MM + 0.01..=b + LEAVE_MM - 0.01).contains(&p.x));
            if inside {
                assert!(
                    alone.z_mm(i, j) >= THICKNESS_MM - 1e-6,
                    "the rest cut into a block at {p:?}"
                );
            }
        }
    }
}

/// S37, sabotaged: a feed across at a level from one slot to the other,
/// a rapid across below the stock top, and a feed falling across between
/// them are each found.
#[test]
fn s37_finds_a_link_through_uncut_stock() {
    let project = two_roughs();
    let rest = op_of(&project, "o2");
    let (toolpath, _) = generated(&project, &rest);
    let centres = centres_of(&project, &rest);
    let level = levels_cut_by(&toolpath)[0];
    let in_slot = Point3::new(22.0, 25.0, level);
    let across = Point3::new(35.25, 25.0, level);
    // Into the slot from safe Z, as the rest enters it: allowed.
    let safe = Point3::new(22.0, 25.0, THICKNESS_MM + 5.0);
    let sabotaged = |moves: Vec<Move>| {
        let mut bad = toolpath.clone();
        bad.moves.push(Move::rapid(safe));
        bad.moves.push(Move::linear(in_slot, 300.0));
        bad.moves.extend(moves);
        check_moves(&bad, THICKNESS_MM, &centres, 0.021)
    };
    assert_eq!(sabotaged(Vec::new()), None);
    assert!(sabotaged(vec![Move::linear(across, 500.0)]).is_some());
    assert!(sabotaged(vec![Move::rapid(across)]).is_some());
    let lower = Point3::new(35.25, 25.0, level - 1.0);
    assert!(sabotaged(vec![Move::linear(lower, 500.0)]).is_some());
}

/// Acceptance 257 (capability 232): a Waterline with *After roughing ▸
/// Walls* after the rough and its rest cleans the walls of the slot the
/// rest opened, and only within what the rest reached there; with the
/// rest switched off it cleans nothing in the slot, which no rough
/// entered.
#[test]
fn the_cleanup_after_a_rest_follows_the_walls_it_opened() {
    use crate::surface::tests::finish_of;
    use dc_project::{Cleanup, FinishStrategy, SurfaceFinishOp};
    let finish = SurfaceFinishOp {
        id: OperationId::new("o9"),
        strategy: FinishStrategy::Waterline,
        leave_mm: 0.0,
        step_down_mm: Some(2.0),
        cleanup: Some(Cleanup {
            walls: true,
            floors: false,
        }),
        ..finish_of(&["s"], "t5")
    };
    let cleaned = |rest_on: bool| {
        let mut project = two_roughs();
        for slot in &mut project.operations {
            if let Operation::SurfaceRough(r) = slot
                && r.id.as_str() == "o2"
            {
                r.enabled = rest_on;
            }
        }
        project
            .operations
            .push(Operation::SurfaceFinish(finish.clone()));
        let cell_mm = crate::surface::surface_finish_cell_mm(&project, &finish).unwrap();
        let (toolpath, _) = crate::surface::cleanup::generate(&project, &finish, cell_mm).unwrap();
        // The cutting moves that run in the slot, between its walls and
        // past its ends' corners.
        toolpath
            .moves
            .windows(2)
            .filter(|w| w[1].is_cut())
            .map(|w| (w[0].to, w[1].to))
            .filter(|(a, b)| {
                [a, b].iter().all(|p| (20.0..=24.0).contains(&p.x))
                    && a.y.max(b.y) > 15.0
                    && a.y.min(b.y) < 35.0
            })
            .collect::<Vec<_>>()
    };
    let with_rest = cleaned(true);
    assert!(!with_rest.is_empty(), "the slot's walls are not cleaned");
    // Its center 1.65 mm off a wall: within the rest's reach (its
    // centers, 21.8875 to 22.1125, grown by the difference of the two
    // clearances, and the slack).
    for (a, b) in &with_rest {
        assert!(
            (a.x - 22.0).abs() <= 0.36 && (b.x - 22.0).abs() <= 0.36,
            "a cleanup pass from {a:?} to {b:?} is past what the rest reached"
        );
    }
    assert_eq!(cleaned(false), [], "no rough entered the slot");
}

/// A link that stays down between two levels of an inlet must lie inside
/// what the level above cleared exactly (S24, S37): a line that crosses
/// a notch in the cleared area narrower than the steps it was read at is
/// refused; one that runs along a straight edge, or inside, is not.
/// Reading the line at points let such a link through, and the safety
/// pass refused the program (`InsideModel`) on a layered map's rest
/// (2026-12-13).
#[test]
fn a_link_across_a_notch_in_what_was_cleared_is_refused() {
    use dc_geometry::{Contour, Vertex, nest};
    let ring = |points: &[(f64, f64)]| {
        Contour::new(Polyline::new(
            points.iter().map(|&(x, y)| Vertex::line(x, y)).collect(),
            true,
        ))
        .unwrap()
    };
    // A 10 mm square with a notch 0.2 mm wide and 1 mm deep up from its
    // bottom edge, between the points a line along y = 0.5 is read at.
    let notched = nest(vec![ring(&[
        (0.0, 0.0),
        (5.15, 0.0),
        (5.15, 1.0),
        (5.35, 1.0),
        (5.35, 0.0),
        (10.0, 0.0),
        (10.0, 10.0),
        (0.0, 10.0),
    ])])
    .unwrap()
    .0;
    let tolerance_mm = 0.01;
    assert!(
        !line_within(
            &notched,
            Point::new(0.0, 0.5),
            Point::new(10.0, 0.5),
            tolerance_mm
        ),
        "across the notch"
    );
    assert!(line_within(
        &notched,
        Point::new(0.0, 0.0),
        Point::new(0.0, 10.0),
        tolerance_mm
    ));
    assert!(line_within(
        &notched,
        Point::new(1.0, 2.0),
        Point::new(9.0, 9.0),
        tolerance_mm
    ));
}

/// The same, for a line between two points of a cleared area's edge
/// that runs outside it all the way, touching it only at its ends: the
/// chord across a small bay of its outline, shorter than the step it
/// is read at. On a layered map's 1/16 in rest of a rest, the link from
/// a level's end to the next level's entry was such a chord across a
/// crescent of rest centers, and the safety pass refused it
/// (`InsideModel`, 2026-12-13).
#[test]
fn a_link_across_a_bay_of_what_was_cleared_is_refused() {
    use dc_geometry::{Contour, Vertex, nest};
    // A 10 mm square whose top dips 0.1 mm between x = 4.8 and 5.2.
    let bay = nest(vec![
        Contour::new(Polyline::new(
            [
                (0.0, 0.0),
                (10.0, 0.0),
                (10.0, 10.0),
                (5.2, 10.0),
                (5.0, 9.9),
                (4.8, 10.0),
                (0.0, 10.0),
            ]
            .iter()
            .map(|&(x, y)| Vertex::line(x, y))
            .collect(),
            true,
        ))
        .unwrap(),
    ])
    .unwrap()
    .0;
    let tolerance_mm = 0.01;
    assert!(
        !line_within(
            &bay,
            Point::new(4.8, 10.0),
            Point::new(5.2, 10.0),
            tolerance_mm
        ),
        "across the bay"
    );
    assert!(line_within(
        &bay,
        Point::new(0.0, 10.0),
        Point::new(4.8, 10.0),
        tolerance_mm
    ));
    assert!(line_within(
        &bay,
        Point::new(4.8, 10.0),
        Point::new(5.0, 5.0),
        tolerance_mm
    ));
}

// What a rough could not reach (`docs/specs/phase-7/rest-rough.md`,
// capabilities 244 to 246, acceptance 271, 272 and 274) on the mesh:
// slots 4 and 2.5 mm wide between the blocks, open at both ends.

/// The area of the cap a disc of radius `reach_mm` takes from the mouth
/// of a slot `width_mm` wide when it is as near the slot's corners as it
/// may be, mm²: the segment its arc cuts off across the mouth.
fn mouth_cap_mm2(reach_mm: f64, width_mm: f64) -> f64 {
    let half_mm = width_mm / 2.0;
    let d_mm = (reach_mm * reach_mm - half_mm * half_mm).sqrt();
    reach_mm * reach_mm * (d_mm / reach_mm).acos() - d_mm * half_mm
}

/// What the big rough leaves of a slot `width_mm` wide and 30 mm long,
/// mm²: the slot less the cap its reach takes from each mouth.
fn slot_left_mm2(width_mm: f64) -> f64 {
    width_mm * 30.0 - 2.0 * mouth_cap_mm2(3.175 + LEAVE_MM, width_mm)
}

/// Acceptance 271 on the mesh: the 6.35 mm rough, leaving 0.3 mm, leaves
/// the two slots less the caps its 3.475 mm reach takes from their
/// mouths, exactly within 0.5 %, in two places; the simulation of its
/// toolpath, cut as wide as its reach, leaves the same within half a
/// cell along the slots' edges.
#[test]
fn the_rough_leaves_the_slots_less_their_mouths() {
    let project = with_ops(slotted((4.0, 2.5)), &[big_rough()]);
    let rough = op_of(&project, "o1");
    let unreached = surface_unreached(&project, &rough, &mut || false)
        .unwrap()
        .expect("not stopped");
    let exact_mm2 = slot_left_mm2(4.0) + slot_left_mm2(2.5);
    assert!(
        (unreached.area_mm2 - exact_mm2).abs() <= 0.005 * exact_mm2,
        "{} mm², not {exact_mm2} mm²",
        unreached.area_mm2
    );
    assert_eq!(unreached.places, 2);
    // The rough's own toolpath, cut as wide as its bit and its leave.
    let (toolpath, _) = generated(&project, &rough);
    let field = simulated(&[(&toolpath, 3.175 + LEAVE_MM)]);
    let (nx, ny) = field.size();
    // Cells between the blocks, in their row, standing over the floor
    // and the leave; a cell centered on a block's side is half in it.
    let mut left_cells = 0.0_f64;
    for i in 0..nx {
        for j in 0..ny {
            let p = field.sample(i, j);
            if !(p.x > 10.0 && p.x < 46.5 && p.y > 10.0 && p.y < 40.0)
                || field.z_mm(i, j) <= BOTTOM_MM + LEAVE_MM + 0.05
            {
                continue;
            }
            let weight = [10.0, 24.0, 36.5].iter().fold(1.0_f64, |w, x0| {
                let (a, b) = (*x0, x0 + 10.0);
                if (p.x - a).abs() < 1e-6 || (p.x - b).abs() < 1e-6 {
                    w.min(0.5)
                } else if p.x > a && p.x < b {
                    0.0
                } else {
                    w
                }
            });
            left_cells += weight;
        }
    }
    let simulated_mm2 = left_cells * GRID_MM * GRID_MM;
    let edges_mm = 4.0 * 30.0;
    assert!(
        (simulated_mm2 - exact_mm2).abs() <= 0.5 * GRID_MM * edges_mm,
        "simulated {simulated_mm2} mm², exact {exact_mm2} mm²"
    );
}

/// Acceptance 272 on the mesh: the 3.175 mm end mill's rest reaches the
/// 4 mm slot's leftover whole and none of the 2.5 mm slot's, the exact
/// share within a point; the 1.5875 mm one reaches both.
#[test]
fn the_share_of_a_smaller_bit_is_the_slots_it_fits() {
    let project = with_ops(slotted((4.0, 2.5)), &[big_rough()]);
    let rough = op_of(&project, "o1");
    let base = surface_unreached(&project, &rough, &mut || false)
        .unwrap()
        .expect("not stopped");
    let share = |tool: Tool| {
        let rest = rest_rough("o2", "o1", tool.id.as_str());
        rest_reach_share(&project, &rest, &tool, &base, &mut || false)
            .unwrap()
            .expect("not stopped")
    };
    let exact = slot_left_mm2(4.0) / (slot_left_mm2(4.0) + slot_left_mm2(2.5));
    let small_share = share(small());
    assert!(
        (small_share - exact).abs() <= 0.01,
        "{small_share}, not {exact}"
    );
    let smaller_share = share(smaller());
    assert!(smaller_share >= 0.99, "{smaller_share}");
    // A bit no smaller reaches nothing.
    assert!(share(tool_6_35_upcut()) <= 0.01);
    // A bit that is not in the project is read as given.
    let outside = Tool {
        id: ToolId::new("t99"),
        ..small()
    };
    assert!((share(outside) - small_share).abs() < 1e-9);
}

/// Capability 246 and acceptance 274: told to stop at any step, the
/// read-out and the share stop there and give nothing; never told, they
/// ask at least once a level.
#[test]
fn the_read_out_and_the_share_stop_when_told() {
    let project = with_ops(slotted((4.0, 2.5)), &[big_rough()]);
    let rough = op_of(&project, "o1");
    let mut asked = 0_usize;
    let base = surface_unreached(&project, &rough, &mut || {
        asked += 1;
        false
    })
    .unwrap()
    .expect("not stopped");
    assert!(asked >= 2, "asked {asked} times");
    for stop_at in 1..=asked {
        let mut n = 0_usize;
        let stopped = surface_unreached(&project, &rough, &mut || {
            n += 1;
            n >= stop_at
        })
        .unwrap();
        assert_eq!(stopped, None, "told to stop at {stop_at}");
    }
    let rest = rest_rough("o2", "o1", "t5");
    let stopped = rest_reach_share(&project, &rest, &small(), &base, &mut || true).unwrap();
    assert_eq!(stopped, None);
}

/// [`slotted`]'s blocks with one outline each, as a mesh of separate
/// blocks is outlined, and not one round the row.
fn apart(slots_mm: (f64, f64)) -> Project {
    let mut project = slotted(slots_mm);
    let xs = [10.0, 20.0 + slots_mm.0, 30.0 + slots_mm.0 + slots_mm.1];
    let definition = project
        .definitions
        .get_mut(&dc_project::DefinitionId::new("d-s"))
        .unwrap();
    definition.profiles = xs
        .iter()
        .map(|x| Polyline::rect(Point::new(*x, 10.0), 10.0, 30.0))
        .collect();
    project
}

/// A read-out that says the rough cuts nothing (rest-rough spec,
/// capability 283, acceptance 284): separate blocks roughed *To the
/// model's edge* have no level to cut, since the slots between them are
/// outside every outline and so kept, and the read-out says the rough
/// cuts nothing, as its toolpath does. *Around the model* cuts round
/// and between them and does not say so; nor does a rough to the edge
/// of blocks under one outline round the row with a slot 8 mm wide,
/// which its bit fits.
#[test]
fn a_rough_of_separate_blocks_to_their_edges_cuts_nothing_and_says_so() {
    let read_out = |project: &Project| {
        let rough = op_of(project, "o1");
        let (toolpath, _) = generated(project, &rough);
        let unreached = surface_unreached(project, &rough, &mut || false)
            .unwrap()
            .expect("not stopped");
        (toolpath.moves.iter().any(Move::is_cut), unreached)
    };
    let edge = SurfaceRoughOp {
        boundary: dc_project::Boundary::ToModelEdge,
        ..big_rough()
    };
    let (cuts, unreached) = read_out(&with_ops(apart((4.0, 2.5)), std::slice::from_ref(&edge)));
    assert!(!cuts, "the rough of separate blocks cuts");
    assert!(unreached.cuts_nothing, "{unreached:?}");
    let around = SurfaceRoughOp {
        boundary: dc_project::Boundary::AroundModel,
        ..big_rough()
    };
    let (cuts, unreached) = read_out(&with_ops(apart((4.0, 2.5)), &[around]));
    assert!(cuts, "around the model cuts nothing");
    assert!(!unreached.cuts_nothing);
    let (cuts, unreached) = read_out(&with_ops(slotted((8.0, 2.5)), &[edge]));
    assert!(cuts, "the 8 mm slot is not cut");
    assert!(!unreached.cuts_nothing);
}
