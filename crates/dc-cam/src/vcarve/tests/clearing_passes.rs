// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tests of a carve's clearing passes (#406; `docs/specs/phase-3/design.md`,
//! "Clearing passes (dc-cam::vcarve::clearing)" and "Test plan → dc-cam —
//! vcarve (flat floor and clearing)"; functional capability 40, acceptance
//! 51).
//!
//! Acceptance 51 is acceptance 50's 30 × 10 mm rectangle (90° 6.35 mm
//! V-bit `t2`, flat depth 2 mm, a 26 × 6 mm floor) with a 3.175 mm end mill
//! `t3`; a 1.5 mm end mill `t4` is the second pass, and the sample's
//! 6.35 mm end mill `t1` is too wide for the floor.

use super::floor::{F_MM, FLOOR_Z_MM, block_cuts, distance_to_cuts, floor_cuts, with_90};
use super::*;
use crate::error::ClearingProblem;
use crate::footprint::footprint_at;
use crate::heightfield::Heightfield;
use crate::pocket::generate_pocket;
use crate::test_support::assert_run_safe;
use crate::test_support::seat::cutter_of;
use dc_geometry::{Rect, area_mm2, difference, floor_regions};
use dc_project::{
    ClearanceStrategy, ClearingPass, CornerRelief, CutDirection, Entry, Problem, WallPass, validate,
};

/// The floor's corners, relative to [`AT`]: the rectangle inset by
/// `F · tan 45° = 2`.
const FLOOR: (f64, f64, f64, f64) = (2.0, 2.0, 28.0, 8.0);

/// A flat end mill `id` of `diameter_mm`, every rate set, stepping down
/// 1 mm at a 0.4 step-over.
pub(super) fn end_mill(id: &str, diameter_mm: f64) -> Tool {
    Tool {
        id: ToolId::new(id),
        name: format!("{diameter_mm} mm end mill"),
        diameter_mm,
        step_down_mm: Some(1.0),
        step_over_fraction: Some(0.4),
        ..dc_project::test_support::tool_6_35_upcut()
    }
}

/// A pass with `tool`, offset, climb, plunging.
pub(super) fn pass(tool: &str) -> ClearingPass {
    ClearingPass {
        tool: ToolId::new(tool),
        strategy: ClearanceStrategy::Offset,
        direction: CutDirection::Climb,
        entry: Entry::Plunge,
    }
}

/// Acceptance 51: `profiles` (acceptance 50's rectangle when `None`) with
/// the end mills `t3` (3.175 mm) and `t4` (1.5 mm) added, the V-bit floor
/// at the operation's `step_over_fraction`, and `clearing`.
fn with_passes(
    profiles: Option<Vec<Polyline>>,
    step_over_fraction: Option<f64>,
    clearing: Vec<ClearingPass>,
) -> (Project, VCarveOp) {
    let (mut p, op) = with_90(
        profiles.unwrap_or_else(|| vec![rect(30.0, 10.0)]),
        step_over_fraction,
    );
    p.tools.push(end_mill("t3", 3.175));
    p.tools.push(end_mill("t4", 1.5));
    let op = VCarveOp { clearing, ..op };
    (with_op(&p, &op), op)
}

/// The generator's runs and warnings for `op` in `p`, each run checked with
/// `assert_run_safe`.
fn runs_of(p: &Project, op: &VCarveOp) -> (Vec<ToolRun>, Vec<Warning>) {
    let p = with_op(p, op);
    let (runs, warnings) = generate_vcarve(&p, op).expect("the carve generates");
    for run in &runs {
        assert_run_safe(run, &p, &Operation::VCarve(op.clone()));
    }
    (runs, warnings)
}

/// The V-bit's run of `runs`, the last.
fn main_run(runs: &[ToolRun]) -> &Toolpath {
    let run = runs.last().expect("a V-bit run");
    assert_eq!(run.label, RunLabel::Main);
    &run.toolpath
}

/// The clearing run of `runs` with `tool`.
pub(super) fn clearing_run<'r>(runs: &'r [ToolRun], tool: &str) -> &'r Toolpath {
    &runs
        .iter()
        .find(|r| r.label == RunLabel::Clearing(ToolId::new(tool)))
        .unwrap_or_else(|| panic!("no clearing run with {tool}: {runs:?}"))
        .toolpath
}

/// The XY length of `cuts`.
fn length_mm(cuts: &[(Point, Point)]) -> f64 {
    cuts.iter().map(|(a, b)| a.distance_to(*b)).sum()
}

/// The XY cuts of `toolpath` at Z `z_mm`.
fn cuts_at(toolpath: &Toolpath, z_mm: f64) -> Vec<(Point, Point)> {
    xy_cuts(toolpath)
        .into_iter()
        .filter(|(a, b)| (a.z - z_mm).abs() <= 1e-6 && (b.z - z_mm).abs() <= 1e-6)
        .map(|(a, b)| (a.xy(), b.xy()))
        .collect()
}

/// The distance from `q` to the floor rectangle's boundary.
fn to_floor_boundary(q: Point) -> f64 {
    let (x0, y0, x1, y1) = FLOOR;
    let lo = at(x0, y0);
    let hi = at(x1, y1);
    (q.x - lo.x).min(hi.x - q.x).min(q.y - lo.y).min(hi.y - q.y)
}

/// The floor's corners, project space.
fn floor_corners() -> [Point; 4] {
    let (x0, y0, x1, y1) = FLOOR;
    [at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)]
}

/// Acceptance 51: the clearing run is the end mill's, at the floor's
/// depth, 2 mm below the stock top, stepping down 1 mm a pass from it (the
/// end mill steps down; the V-bit does not), and its footprint fills the
/// 26 × 6 mm floor region out to its edges and no further: every tool
/// centre at least the radius inside it, and some exactly there on each
/// side.
#[test]
fn clearing_pass_takes_the_floor_region_and_depth() {
    let (p, op) = with_passes(None, None, vec![pass("t3")]);
    let (runs, _) = runs_of(&p, &op);
    let run = runs.first().expect("a clearing run");
    assert_eq!(run.label, RunLabel::Clearing(ToolId::new("t3")));
    assert_eq!(run.tool, ToolId::new("t3"));
    let points = cut_points(&run.toolpath);
    assert_approx_eq!(min_z(&run.toolpath), FLOOR_Z_MM, 1e-9);
    assert!(
        points.iter().any(|q| (q.z - (TOP_MM - 1.0)).abs() <= 1e-9),
        "no pass at the 1 mm step-down"
    );
    let radius_mm = 3.175 / 2.0;
    let mut touches = [false; 4];
    for q in &points {
        let (x0, y0, x1, y1) = FLOOR;
        let (lo, hi) = (at(x0, y0), at(x1, y1));
        let gaps = [
            q.x - lo.x - radius_mm,
            hi.x - q.x - radius_mm,
            q.y - lo.y - radius_mm,
            hi.y - q.y - radius_mm,
        ];
        for (side, gap) in gaps.into_iter().enumerate() {
            assert!(gap >= -1e-6, "{q:?} reaches past the floor by {}", -gap);
            if gap <= 1e-6 {
                touches[side] = true;
            }
        }
    }
    assert_eq!(
        touches, [true; 4],
        "the run reaches every side of the floor"
    );
}

/// The carve's depth passes divide each clearing pass's depth (format
/// 32): the 2 mm floor at a 0.8 mm step-down is three levels of 2/3 mm
/// with even passes, and 0.8, 0.8 and 0.4 with full steps. No level is
/// deeper than the step-down below the one above, nothing is below the
/// floor, and the run passes `assert_run_safe` (safe Z, plunge rate,
/// feed, the stock bottom).
#[test]
fn clearing_pass_levels_follow_the_carves_depth_passes() {
    let (mut p, op) = with_passes(None, None, vec![pass("t3")]);
    for tool in &mut p.tools {
        if tool.id == ToolId::new("t3") {
            tool.step_down_mm = Some(0.8);
        }
    }
    for (passes, steps) in [
        (dc_project::DepthPasses::Even, [2.0 / 3.0; 3]),
        (dc_project::DepthPasses::FullStepsFirst, [0.8, 0.8, 0.4]),
    ] {
        let op = VCarveOp {
            depth_passes: passes,
            ..op.clone()
        };
        let (runs, _) = runs_of(&p, &op);
        let run = clearing_run(&runs, "t3");
        let mut levels: Vec<f64> = xy_cuts(run)
            .iter()
            .filter(|(a, b)| (a.z - b.z).abs() <= 1e-9)
            .map(|(a, _)| a.z)
            .collect();
        levels.sort_by(|a, b| b.total_cmp(a));
        levels.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
        assert_eq!(levels.len(), 3, "{passes:?}: {levels:?}");
        let mut above = TOP_MM;
        for (level, step) in levels.iter().zip(steps) {
            assert_approx_eq!(above - level, step, 1e-9);
            above = *level;
        }
        assert_approx_eq!(min_z(run), FLOOR_Z_MM, 1e-9);
    }
}

/// Design "Clearing passes", step 4: one run per pass in list order, each
/// with its own end mill, then the V-bit's.
#[test]
fn clearing_runs_come_before_the_v_bit_run_with_their_own_tools() {
    let (p, op) = with_passes(None, None, vec![pass("t3"), pass("t4")]);
    let (runs, warnings) = runs_of(&p, &op);
    assert!(warnings.is_empty(), "{warnings:?}");
    let labels: Vec<(RunLabel, ToolId)> = runs
        .iter()
        .map(|r| (r.label.clone(), r.tool.clone()))
        .collect();
    assert_eq!(
        labels,
        vec![
            (RunLabel::Clearing(ToolId::new("t3")), ToolId::new("t3")),
            (RunLabel::Clearing(ToolId::new("t4")), ToolId::new("t4")),
            (RunLabel::Main, ToolId::new("t2")),
        ]
    );
    for run in &runs {
        assert!(!run.toolpath.moves.is_empty(), "{:?} is empty", run.label);
    }
}

/// The V-bit's floor of `op` in `p` as its blocks give it, the clearing
/// passes' reach taken off: the cuts of the blocks with a cleared area,
/// its rings and boundary trace (medial runs have none), each `(from, to)`
/// in XY.
fn v_bit_floor(p: &Project, op: &VCarveOp) -> Vec<(Point, Point)> {
    let p = with_op(p, op);
    let tool = p
        .tools
        .iter()
        .find(|t| t.id == op.tool)
        .expect("the bit")
        .clone();
    let targets = carve_regions(&p, &op.id, &op.targets, &mut Vec::new()).expect("targets");
    let carve = Carve {
        regions: targets.regions,
        shapes: targets.shapes,
        start_plane_z_mm: TOP_MM,
        engaged_from_z_mm: TOP_MM,
        flat_depth_mm: op.flat_depth_mm,
        strategy: &VCarveStrategy::Medial,
        step_over_fraction: op.step_over_fraction.or(tool.step_over_fraction),
        cleared_by: op
            .clearing
            .iter()
            .filter_map(|pass| p.tools.iter().find(|t| t.id == pass.tool))
            .map(|t| Clearing {
                radius_mm: t.diameter_mm / 2.0,
            })
            .collect(),
        open_edge: None,
        design: None,
    };
    blocks(&p, &op.id, &tool, &carve, &mut Vec::new())
        .expect("blocks")
        .iter()
        .filter(|b| b.cleared.is_some())
        .flat_map(block_cuts)
        .filter(|(a, b)| a.xy().distance_to(b.xy()) > EPS_MM)
        .map(|(a, b)| (a.xy(), b.xy()))
        .collect()
}

/// Acceptance 51: with the end mill the V-bit's floor (its rings and
/// boundary trace at Z −2) lies only where the end mill could not reach,
/// within its 1.5875 mm radius of the floor boundary (the trace and the
/// four corners), and is under a third of its length without the pass (at
/// the recommended `step_over_fraction` 0.1; at 0.4 the trace alone is
/// 40 % of it). The medial chains from the corners keep their stretch at
/// Z −2 to the junction either way (design step 6): they are not the
/// floor's.
#[test]
fn floor_cutting_shrinks_to_what_the_end_mill_cannot_reach() {
    let (p, op) = with_passes(None, Some(0.1), vec![pass("t3")]);
    runs_of(&p, &op);
    let floor = v_bit_floor(&p, &op);
    assert!(!floor.is_empty(), "the V-bit still traces the floor");
    for &(a, b) in &floor {
        for k in 0..=10 {
            let t = f64::from(k) / 10.0;
            let q = Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
            let d = to_floor_boundary(q);
            assert!(
                d <= 1.5875 + 1e-6,
                "the V-bit cuts the floor at {q:?}, {d} mm inside it"
            );
        }
    }
    let alone = VCarveOp {
        clearing: Vec::new(),
        ..op.clone()
    };
    let before_mm = length_mm(&v_bit_floor(&p, &alone));
    let after_mm = length_mm(&floor);
    assert!(
        after_mm < before_mm / 3.0,
        "{after_mm} mm at the floor with the pass, {before_mm} mm without"
    );
}

/// Acceptance 51: the end mill's footprint at Z −2 and the V-bit's 4 mm
/// wide one there together still cover the floor within 0.05 mm.
#[test]
fn floor_coverage_with_the_pass_still_reaches_the_floor() {
    let (p, op) = with_passes(None, None, vec![pass("t3")]);
    let (runs, _) = runs_of(&p, &op);
    let v_bit = floor_cuts(main_run(&runs));
    let end_mill = cuts_at(clearing_run(&runs, "t3"), FLOOR_Z_MM);
    let (x0, y0, ..) = FLOOR;
    for i in 0..=260 {
        for j in 0..=60 {
            let q = at(x0 + f64::from(i) * 0.1, y0 + f64::from(j) * 0.1);
            let by_v_bit = distance_to_cuts(&v_bit, q) <= F_MM + 0.05;
            let by_end_mill = distance_to_cuts(&end_mill, q) <= 3.175 / 2.0 + 0.05;
            assert!(by_v_bit || by_end_mill, "floor point {q:?} is not cut");
        }
    }
}

/// Acceptance 51: a 1.5 mm pass after the 3.175 mm one clears only what
/// that one left, the floor's corners: every tool centre of its run is
/// within its radius of what the first left, which lies within 1.5875 mm
/// of a corner, and it cuts a small part of what it cuts alone.
#[test]
fn second_pass_clears_only_what_the_first_left() {
    let (p, op) = with_passes(None, None, vec![pass("t3"), pass("t4")]);
    let (runs, _) = runs_of(&p, &op);
    let second = clearing_run(&runs, "t4");
    let points = cut_points(second);
    assert!(!points.is_empty(), "the second pass cuts");
    for q in &points {
        let near = floor_corners()
            .iter()
            .map(|c| c.distance_to(q.xy()))
            .fold(f64::INFINITY, f64::min);
        assert!(
            near <= 1.5875 + 0.75 + 1e-6,
            "the 1.5 mm pass cuts at {q:?}, {near} mm from a floor corner"
        );
    }
    let alone = VCarveOp {
        clearing: vec![pass("t4")],
        ..op.clone()
    };
    let (runs_alone, _) = runs_of(&p, &alone);
    let rest_mm = length_mm(&cuts_at(second, FLOOR_Z_MM));
    let full_mm = length_mm(&cuts_at(clearing_run(&runs_alone, "t4"), FLOOR_Z_MM));
    assert!(
        rest_mm < full_mm / 5.0,
        "{rest_mm} mm after the 3.175 mm pass, {full_mm} mm alone"
    );
}

/// Acceptance 51 and capability 40: the two passes the other way round warn
/// `clearing_not_descending` and the carve still generates. The 3.175 mm
/// pass after the 1.5 mm one can reach nothing that one left (a disc
/// reaches nothing a narrower disc cannot), so it also warns
/// `clearing_no_room` and has no run.
#[test]
fn wider_second_pass_warns_not_descending_and_still_runs() {
    let (p, op) = with_passes(None, None, vec![pass("t4"), pass("t3")]);
    let (runs, warnings) = runs_of(&p, &op);
    assert!(
        warnings.contains(&Warning::ClearingNotDescending {
            op: op.id.clone(),
            tool: ToolId::new("t3"),
            diameter_mm: 3.175,
            earlier_tool: ToolId::new("t4"),
            earlier_diameter_mm: 1.5,
        }),
        "{warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.code() == WarningCode::ClearingNoRoom),
        "{warnings:?}"
    );
    let labels: Vec<RunLabel> = runs.iter().map(|r| r.label.clone()).collect();
    assert_eq!(
        labels,
        vec![RunLabel::Clearing(ToolId::new("t4")), RunLabel::Main]
    );
    // Validation says it too.
    let codes: Vec<&str> = validate(&with_op(&p, &op))
        .iter()
        .map(Problem::code)
        .collect();
    assert!(codes.contains(&"clearing_not_descending"), "{codes:?}");
}

/// Acceptance 51: a pass on a carve with no flat depth has no floor to
/// clear: validation's `clearing_needs_flat_depth`, and the generator's
/// `ClearingInvalid`.
#[test]
fn clearing_without_a_flat_depth_is_an_error() {
    let (p, op) = with_passes(None, None, vec![pass("t3")]);
    let op = VCarveOp {
        flat_depth_mm: None,
        ..op
    };
    let p = with_op(&p, &op);
    let codes: Vec<&str> = validate(&p).iter().map(Problem::code).collect();
    assert!(codes.contains(&"clearing_needs_flat_depth"), "{codes:?}");
    match generate_vcarve(&p, &op) {
        Err(CamError::ClearingInvalid {
            op: id,
            tool,
            reason: ClearingProblem::NoFlatDepth,
        }) => {
            assert_eq!(id, op.id);
            assert_eq!(tool, ToolId::new("t3"));
        }
        other => panic!("expected ClearingInvalid, got {other:?}"),
    }
}

/// Acceptance 51: a pass naming the V-bit is `clearing_needs_end_mill`, and
/// the generator refuses it.
#[test]
fn clearing_pass_with_a_v_bit_is_an_error() {
    let (p, op) = with_passes(None, None, vec![pass("t2")]);
    let codes: Vec<&str> = validate(&p).iter().map(Problem::code).collect();
    assert!(codes.contains(&"clearing_needs_end_mill"), "{codes:?}");
    assert!(
        matches!(
            generate_vcarve(&p, &op),
            Err(CamError::ClearingInvalid {
                reason: ClearingProblem::NotEndMill { .. },
                ..
            })
        ),
        "{:?}",
        generate_vcarve(&p, &op)
    );
}

/// Acceptance 51 and capability 40: the carve never trusts a clearing run,
/// so removing the list gives the V-bit the whole floor again: one run,
/// acceptance 50's carve move for move, with more floor cutting than with
/// the pass.
#[test]
fn removing_the_list_gives_the_v_bit_the_whole_floor() {
    let (p, op) = with_passes(None, None, vec![pass("t3")]);
    let (with_pass, _) = runs_of(&p, &op);
    let removed = VCarveOp {
        clearing: Vec::new(),
        ..op.clone()
    };
    let (runs, _) = runs_of(&p, &removed);
    assert_eq!(runs.len(), 1, "{runs:?}");
    let (p50, op50) = with_90(vec![rect(30.0, 10.0)], None);
    let (plain, _) = carve(&p50, &op50);
    assert_eq!(main_run(&runs), &plain);
    assert!(
        length_mm(&floor_cuts(main_run(&runs))) > length_mm(&floor_cuts(main_run(&with_pass))),
        "the V-bit cuts more floor without the pass"
    );
}

/// Capability 40: a pass whose end mill reaches nothing (the 6.35 mm end
/// mill in the 6 mm wide floor) warns `clearing_no_room` and has no run,
/// and the V-bit then cuts the floor as without it.
#[test]
fn pass_that_reaches_nothing_warns_and_emits_no_run() {
    let (p, op) = with_passes(None, None, vec![pass("t1")]);
    let (runs, warnings) = runs_of(&p, &op);
    assert_eq!(
        warnings,
        vec![Warning::ClearingNoRoom {
            op: op.id.clone(),
            tool: "6.35 mm upcut".to_owned(),
            tool_id: ToolId::new("t1"),
            diameter_mm: 6.35,
        }]
    );
    assert_eq!(runs.len(), 1, "{runs:?}");
    let (p50, op50) = with_90(vec![rect(30.0, 10.0)], None);
    let (plain, _) = carve(&p50, &op50);
    assert_eq!(main_run(&runs), &plain);
}

/// S9 and S14: every clearing run's footprint, entries included, stays in
/// the carve's floor regions, as `floor_regions` re-derives them from the
/// targets, the V-bit's angle and the flat depth: here a square ring, whose
/// floor's island is the hole grown by 2 mm, cut with a helix and a raster
/// with ramps.
#[test]
fn clearing_run_footprint_stays_inside_the_floor() {
    let square_ring = vec![
        rect(30.0, 30.0),
        Polyline::rect(Point::new(10.0, 10.0), 10.0, 10.0),
    ];
    let helix = ClearingPass {
        entry: Entry::Helix {
            angle_deg: 3.0,
            diameter_fraction: 0.9,
        },
        ..pass("t3")
    };
    let raster = ClearingPass {
        strategy: ClearanceStrategy::Raster { angle_deg: 30.0 },
        direction: CutDirection::Conventional,
        entry: Entry::Ramp { angle_deg: 3.0 },
        ..pass("t4")
    };
    let (p, op) = with_passes(Some(square_ring), None, vec![helix, raster]);
    let (runs, _) = runs_of(&p, &op);
    let tolerance_mm = p.flatten_tolerance_mm;
    let floors = floor_regions(&regions_of(&p, &op), F_MM * slope_of(90.0), tolerance_mm);
    let boundary_mm: f64 = floors
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .map(|c| c.polyline().length_mm())
        .sum();
    for (tool, radius_mm) in [("t3", 3.175 / 2.0), ("t4", 0.75)] {
        let footprint = footprint_at(clearing_run(&runs, tool), radius_mm, tolerance_mm);
        assert!(!footprint.is_empty(), "{tool} cuts");
        let outside = area_mm2(&difference(&footprint, &floors, tolerance_mm));
        assert!(
            outside <= 2.0 * tolerance_mm * boundary_mm,
            "{tool}'s footprint is {outside} mm² outside the floor"
        );
    }
}

/// Design "Clearing passes", step 3: a pass is cut by the Pocket code. Its
/// run equals, move for move, a user's Pocket of the floor region drawn as
/// a shape, with the pass's tool, strategy, direction and entry, to the
/// floor's depth, wall pass last, no stock to leave, no corner relief, the
/// carve's safe Z, order and allowance; and the second pass equals a rest
/// Pocket of the same shape resting on the first.
#[test]
fn clearing_pass_is_cut_by_the_pocket_code() {
    let raster = ClearingPass {
        strategy: ClearanceStrategy::Raster { angle_deg: 30.0 },
        direction: CutDirection::Conventional,
        entry: Entry::Ramp { angle_deg: 3.0 },
        ..pass("t3")
    };
    for first in [pass("t3"), raster] {
        let second = pass("t4");
        let (p, op) = with_passes(None, None, vec![first.clone(), second.clone()]);
        let (runs, _) = runs_of(&p, &op);

        let tolerance_mm = p.flatten_tolerance_mm;
        let floors = floor_regions(&regions_of(&p, &op), F_MM * slope_of(90.0), tolerance_mm);
        let [floor] = floors.as_slice() else {
            panic!("one floor region: {floors:?}");
        };
        let mut user = p.clone();
        let drawn = FeatureDefinition {
            id: DefinitionId::new("dfloor"),
            name: "Floor".into(),
            shape: None,
            profiles: vec![floor.outer().polyline().clone()],
            model: None,
        };
        user.definitions.insert(drawn.id.clone(), drawn);
        user.instances.push(FeatureInstance {
            id: InstanceId::new("ifloor"),
            definition: DefinitionId::new("dfloor"),
            transform: Transform::IDENTITY,
            name: "Floor".into(),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: Some(THICKNESS_MM),
            z_bottom_mm: Some(0.0),
        });
        let pocket_of = |id: &str, pass: &ClearingPass, rest_of: Option<OperationId>| PocketOp {
            twin: None,
            stop_after: None,
            id: OperationId::new(id),
            name: "Floor pocket".into(),
            enabled: true,
            targets: vec![InstanceId::new("ifloor")],
            tool: pass.tool.clone(),
            strategy: pass.strategy.clone(),
            wall_pass: WallPass::Last,
            depth: Some(dc_project::Depth::Mm(op.start_depth_mm + F_MM)),
            step_down_mm: None,
            depth_passes: dc_project::DepthPasses::FullStepsFirst,
            step_over_fraction: None,
            direction: pass.direction,
            stock_to_leave_mm: 0.0,
            rest_of,
            entry: pass.entry.clone(),
            corner_relief: CornerRelief::None,
            machining_order: op.machining_order,
            through_cut_allowance_mm: op.through_cut_allowance_mm,
            safe_z_mm: op.safe_z_mm,
            face: dc_project::Face::Top,
        };
        let rough = pocket_of("p1", &first, None);
        let rest = pocket_of("p2", &second, Some(rough.id.clone()));
        user.operations = vec![
            Operation::Pocket(rough.clone()),
            Operation::Pocket(rest.clone()),
        ];
        let (rough_path, _) = generate_pocket(&user, &rough).expect("the user's Pocket");
        let (rest_path, _) = generate_pocket(&user, &rest).expect("the user's rest Pocket");
        assert_eq!(clearing_run(&runs, "t3"), &rough_path, "{first:?}");
        assert_eq!(clearing_run(&runs, "t4"), &rest_path, "{first:?}");
    }
}

/// The offset strategy (#407) shares the floor: with the pass its V-bit
/// floor shrinks to what the end mill cannot reach too, and every run is
/// safe, the cone test included.
#[test]
fn offset_carve_clears_with_the_pass_too() {
    let (p, op) = with_passes(None, Some(0.1), vec![pass("t3")]);
    let offset = VCarveOp {
        strategy: VCarveStrategy::Offset {
            step_over_mm: 0.5,
            direction: CutDirection::Climb,
        },
        ..op
    };
    let (runs, _) = runs_of(&p, &offset);
    assert_eq!(runs.len(), 2, "{runs:?}");
    let alone = VCarveOp {
        clearing: Vec::new(),
        ..offset.clone()
    };
    let (runs_alone, _) = runs_of(&p, &alone);
    let with_mm = length_mm(&floor_cuts(main_run(&runs)));
    let without_mm = length_mm(&floor_cuts(main_run(&runs_alone)));
    assert!(
        with_mm < without_mm / 2.0,
        "{with_mm} mm with the pass, {without_mm} mm without"
    );
}

/// #464 (a stress test's design): a rotated 5.1 × 7.9 mm rectangle carved
/// with the 90° bit at a 0.432 mm flat depth and floor step-over 0.337,
/// after the 3.175 mm end mill's pass, generates, both runs passing
/// `assert_run_safe`. The floor less the end mill's reach is the four
/// corners its radius rounds off; one came back from the boolean with a
/// spike along a whole side of the floor, and the V-bit's rings round it
/// cut 0.09 mm past the wall: "would cut 0.0881 mm past a wall"
/// (`dc_geometry`'s `difference_along_a_shared_side_leaves_no_spike`).
#[test]
fn rest_corners_after_a_pass_stay_on_the_floor() {
    let quad = Polyline::new(
        [
            (4.425300346927401, 9.415043038727124),
            (0.0, 6.875014947617232),
            (3.9461120657884816, 0.0),
            (8.371412412715882, 2.5400280911098916),
        ]
        .iter()
        .map(|&(x, y)| Vertex::line(x, y))
        .collect(),
        true,
    );
    let (mut p, op) = with_passes(
        Some(vec![quad]),
        Some(0.33673406934005534),
        vec![ClearingPass {
            direction: CutDirection::Conventional,
            ..pass("t3")
        }],
    );
    p.instances[0].transform = Transform::translate(23.291682667542652, 23.291682667542652);
    let op = VCarveOp {
        flat_depth_mm: Some(0.4319889717051823),
        ..op
    };
    let (runs, _) = runs_of(&p, &op);
    assert_eq!(runs.len(), 2, "the end mill's run and the V-bit's");
}

/// #482: a 40 mm square round two islands, the halves of a 20 mm square
/// wall 4 mm thick, `[` and `]` with gaps 1 mm wide between them at the
/// top and bottom. The V-bit's inset of 2 mm closes the gaps, so the
/// region's floor is two pieces of one shape: the ring round the islands,
/// and the 8 mm bay between them, which lies in the ring's island. The end
/// mill's run cuts both, the ring first at each level (as a pocket inside
/// an island is cut after the pocket round it), and does not fail with a
/// containment cycle: the pieces are one shape, which is never ordered
/// against itself.
#[test]
fn clearing_pass_cuts_a_bay_the_inset_closed_after_the_floor_round_it() {
    let left = polygon(&[
        (10.0, 10.0),
        (19.5, 10.0),
        (19.5, 14.0),
        (14.0, 14.0),
        (14.0, 26.0),
        (19.5, 26.0),
        (19.5, 30.0),
        (10.0, 30.0),
    ]);
    let right = polygon(&[
        (20.5, 10.0),
        (30.0, 10.0),
        (30.0, 30.0),
        (20.5, 30.0),
        (20.5, 26.0),
        (26.0, 26.0),
        (26.0, 14.0),
        (20.5, 14.0),
    ]);
    let (p, op) = with_passes(
        Some(vec![rect(40.0, 40.0), left, right]),
        None,
        vec![pass("t3")],
    );
    let (runs, _) = runs_of(&p, &op);
    let run = clearing_run(&runs, "t3");
    let in_bay = |q: Point| {
        let (lo, hi) = (at(14.0, 14.0), at(26.0, 26.0));
        (lo.x..=hi.x).contains(&q.x) && (lo.y..=hi.y).contains(&q.y)
    };
    for z_mm in [TOP_MM - 1.0, FLOOR_Z_MM] {
        let cuts = cuts_at(run, z_mm);
        let bay: Vec<usize> = (0..cuts.len()).filter(|&i| in_bay(cuts[i].1)).collect();
        let ring: Vec<usize> = (0..cuts.len()).filter(|&i| !in_bay(cuts[i].1)).collect();
        assert!(!bay.is_empty(), "the bay is cut at Z {z_mm}");
        assert!(!ring.is_empty(), "the ring is cut at Z {z_mm}");
        assert!(
            ring.iter().max() < bay.iter().min(),
            "the ring before the bay at Z {z_mm}: ring {ring:?}, bay {bay:?}"
        );
    }
}

/// #489: a 40 mm square round one C-shaped island, a 20 mm square wall
/// 4 mm thick with a mouth 1 mm wide in its right side. The V-bit's
/// floor inset of 2 mm closes the mouth, and the 12 mm bay inside the C
/// keeps an 8 mm floor of its own.
fn closed_c() -> Vec<Polyline> {
    let c = polygon(&[
        (10.0, 10.0),
        (30.0, 10.0),
        (30.0, 19.5),
        (26.0, 19.5),
        (26.0, 14.0),
        (14.0, 14.0),
        (14.0, 26.0),
        (26.0, 26.0),
        (26.0, 20.5),
        (30.0, 20.5),
        (30.0, 30.0),
        (10.0, 30.0),
    ]);
    vec![rect(40.0, 40.0), c]
}

/// #489: the V-Carve of [`closed_c`], the V-bit's floor at step-over 0.1,
/// with no clearing pass and with the 3.175 mm end mill's, simulated as a
/// heightfield (0.1 mm grid) over the bay inside the C, leaves nothing
/// above the design's surface there: each cell at most `top − min(F, d /
/// slope)` within 0.05 mm, `d` its distance to the walls as drawn. On the
/// floor (`d ≥ F · slope`) the V-bit's rings may leave their ridges too,
/// up to `0.59 s / slope` at a ring's convex corner for a step-over `s`
/// (design, "V-Carve generator", step 6). Before #489 the floor left the
/// bay out (the grown island's inner loop was cut away with it), so
/// neither the V-bit nor the end mill cleared the bay's floor or traced
/// its walls, and wood stood in it up to the stock top.
#[test]
fn closed_c_bay_is_cut() {
    for clearing in [Vec::new(), vec![pass("t3")]] {
        let (p, op) = with_passes(Some(closed_c()), Some(FINE_STEP_OVER), clearing.clone());
        let window = Rect {
            min: at(14.0, 14.0),
            max: at(26.0, 26.0),
        };
        let (over_mm, q) = wood_over_design_mm(&p, &op, window);
        assert!(
            over_mm <= WOOD_TOLERANCE_MM,
            "clearing {}: the bay keeps {over_mm:.3} mm of wood too much at {q:?}",
            !clearing.is_empty(),
        );
    }
}

/// The step-over fraction of the V-bit's floor in the heightfield tests.
const FINE_STEP_OVER: f64 = 0.1;

/// How much wood a heightfield test lets stand above the design's surface.
const WOOD_TOLERANCE_MM: f64 = 0.05;

/// The most wood the 90° V-Carve `op` of `p` (its floor at
/// [`FINE_STEP_OVER`]) leaves above the design's surface in `window`, with
/// the cell where it does: its runs simulated as a heightfield (0.1 mm
/// grid), each cell of the carve's regions at most `top − min(F, d /
/// slope)`, `d` its distance to the walls as drawn. On the floor (`d ≥ F
/// · slope`) the V-bit's rings may leave their ridges too, up to `0.59 s
/// / slope` at a ring's convex corner for a step-over `s` (design, "V-Carve
/// generator", step 6). Cells outside the regions are not counted.
fn wood_over_design_mm(p: &Project, op: &VCarveOp, window: Rect) -> (f64, Point) {
    const STEP_MM: f64 = 0.1;
    let slope = slope_of(90.0);
    let ridge_mm = 0.59 * (FINE_STEP_OVER * 2.0 * F_MM * slope) / slope;
    let (runs, _) = runs_of(p, op);
    let regions = regions_of(&with_op(p, op), op);
    let mut field = Heightfield::new(window, STEP_MM, TOP_MM, None);
    field.cut_runs(&runs, |run| cutter_of(p, run));
    let (nx, ny) = field.size();
    let mut worst = (f64::NEG_INFINITY, Point::new(0.0, 0.0));
    for j in 0..ny {
        for i in 0..nx {
            let q = field.cell(i, j);
            if !regions.iter().any(|r| r.contains_point(q)) {
                continue;
            }
            let depth_mm = wall_distance(&regions, q) / slope;
            let ridge_mm = if depth_mm >= F_MM { ridge_mm } else { 0.0 };
            let over_mm = field.z_mm(i, j) - (TOP_MM - depth_mm.min(F_MM)) - ridge_mm;
            if over_mm > worst.0 {
                worst = (over_mm, q);
            }
        }
    }
    worst
}

/// #493: a 40 mm square with a 4 mm round island whose edge is 9.85 mm
/// off the bottom wall. The floor, inset by `F · tan 45° = 2`, has an
/// 8 mm island 5.85 mm off its wall, which the 6.35 mm end mill `t1`
/// cannot pass: its tool-centre region goes round the island, a C whose
/// mouth, the 5.26 mm between its cusps by the gap, closes as it grows
/// back by the radius. The end mill cuts the middle of the gap from the
/// cusps but leaves a sliver of floor under the island, up to 0.9 mm,
/// which belongs to the bay the grown reach closes round the island.
/// Simulated as a heightfield round the island ([`wood_over_design_mm`]),
/// the carve leaves nothing above the design's surface. Before #493 the
/// pass's reach took in the bay (`offset`'s loop round it was a region of
/// its own), the V-bit's rings skipped the sliver, and only the floor's
/// trace round the island cut it.
#[test]
fn clearing_reach_leaves_no_bay_uncut() {
    let island = Polyline::circle(Point::new(20.0, 11.85), 2.0);
    let (p, op) = with_passes(
        Some(vec![rect(40.0, 40.0), island]),
        Some(FINE_STEP_OVER),
        vec![pass("t1")],
    );
    let window = Rect {
        min: at(13.0, 0.0),
        max: at(27.0, 19.0),
    };
    let (over_mm, q) = wood_over_design_mm(&p, &op, window);
    assert!(
        over_mm <= WOOD_TOLERANCE_MM,
        "the bay keeps {over_mm:.3} mm of wood too much at {q:?}"
    );
}

/// #695: a regular heptagon, circumradius 12 mm, carved with the 15°
/// bit at flat depth 2 and step-over 0.1 after the 3.175 mm end mill's
/// pass. The end mill cannot reach the floor's corners: at each it leaves
/// a cusp 0.175 mm deep between the corner and its reach's round. The
/// seven cusps and the hairline strips the booleans leave along the
/// edges between them, where the reach meets the floor's edge, make
/// pieces whose area is under the tolerance times their perimeter, so the
/// floor took them for noise and cut none of them; only its trace ran
/// past each corner, and 0.1 mm off it the cone left wood 0.8 mm above
/// the floor. In the stress sweep this held line art `0x94`'s plug
/// 0.328 mm proud. Simulated as a 0.05 mm heightfield over the floor
/// ([`super::floor::floor_peak_mm`]), the floor stands no higher than its
/// straight-run ridge, `0.1 · F`, plus the flatten tolerance's
/// `2 · tolerance / slope`, as [`super::floor::floor_ridge_holds_at_corners`]
/// allows without a pass. Every run passes `assert_run_safe`.
#[test]
fn v_bit_floor_cuts_the_corner_cusps_a_pass_leaves() {
    let heptagon: Vec<(f64, f64)> = (0..7)
        .map(|k| {
            let a = 0.1 + std::f64::consts::TAU * f64::from(k) / 7.0;
            (20.0 + 12.0 * a.cos(), 20.0 + 12.0 * a.sin())
        })
        .collect();
    let (mut p, op) = with_passes(Some(vec![polygon(&heptagon)]), Some(0.1), vec![pass("t3")]);
    p.tools.retain(|t| t.id != op.tool);
    p.tools.push(v_bit(15.0));
    let ridge_mm = 0.1 * F_MM + 2.0 * p.flatten_tolerance_mm / slope_of(15.0);
    let (peak_mm, q) = super::floor::floor_peak_mm(&p, &op, 0.05, 0.05);
    assert!(
        peak_mm <= ridge_mm,
        "the floor stands {peak_mm:.3} mm at {q:?}, over {ridge_mm:.3}"
    );
}
