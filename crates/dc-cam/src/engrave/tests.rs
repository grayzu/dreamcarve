// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/carving.ts (generateFollowLineToolpath, direct
//   mode; buildCarveLevels)

//! Tests of the Engrave generator, [`generate_engrave`]: the moves it
//! emits, the warnings beside them and the errors it refuses with.

use super::*;
use crate::error::FeedField;
use crate::test_support::assert_safe;
use crate::toolpath::{Move, MoveKind};
use crate::warning::WarningCode;
use dc_geometry::{EPS_MM, Point, Polyline, Transform, Vertex, assert_approx_eq};
use dc_project::Depth;
use dc_project::test_support::sample_project;
use dc_project::{
    DefinitionId, FeatureDefinition, FeatureInstance, InstanceId, MachiningOrder, Operation,
    OperationId, PathPoint, Stock, ToolId, ToolKind,
};
use std::collections::BTreeMap;

const TOL: f64 = 1e-6;
const THICKNESS_MM: f64 = 6.0;
const SAFE_Z_MM: f64 = THICKNESS_MM + 5.0;
const PLUNGE_MM_MIN: f64 = 300.0;
/// 1 mm deep in 0.5 mm steps on 6 mm stock.
const PASS_Z_MM: [f64; 2] = [5.5, 5.0];

/// An open L: (0, 0) → (10, 0) → (10, 10).
fn open_l() -> Polyline {
    Polyline::new(
        vec![
            Vertex::line(0.0, 0.0),
            Vertex::line(10.0, 0.0),
            Vertex::line(10.0, 10.0),
        ],
        false,
    )
}

fn rect_100x50() -> Polyline {
    Polyline::rect(Point::new(0.0, 0.0), 100.0, 50.0)
}

/// A 300 × 200 × 6 mm project with one definition made of `profiles`,
/// placed once per `(instance id, transform)`.
fn project(profiles: Vec<Polyline>, placements: &[(&str, Transform)]) -> Project {
    let mut p = sample_project();
    p.stock = Stock {
        width_mm: 300.0,
        height_mm: 200.0,
        thickness_mm: Some(THICKNESS_MM),
        sides: dc_project::Sides::One,
    };
    let def = FeatureDefinition {
        id: DefinitionId::new("d1"),
        name: "Shape".into(),
        shape: None,
        profiles,
        model: None,
    };
    p.definitions = BTreeMap::from([(def.id.clone(), def)]);
    p.instances = placements
        .iter()
        .map(|&(id, transform)| FeatureInstance {
            id: InstanceId::new(id),
            definition: DefinitionId::new("d1"),
            transform,
            name: format!("Shape {id}"),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: Some(THICKNESS_MM),
            z_bottom_mm: Some(0.0),
        })
        .collect();
    p.operations.clear();
    p
}

fn at_20_20() -> Transform {
    Transform::translate(20.0, 20.0)
}

fn l_project() -> Project {
    project(vec![open_l()], &[("i1", at_20_20())])
}

fn rect_project() -> Project {
    project(vec![rect_100x50()], &[("i1", at_20_20())])
}

/// Engrave of every instance in `project`, 1 mm deep in `step_down_mm`
/// steps, full depth first, no alternation.
fn engrave_op(project: &Project, step_down_mm: f64) -> EngraveOp {
    EngraveOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("o1"),
        name: "Engrave".into(),
        enabled: true,
        targets: project.instances.iter().map(|i| i.id.clone()).collect(),
        tool: ToolId::new("t1"),
        depth: Some(Depth::Mm(1.0)),
        step_down_mm: Some(step_down_mm),
        depth_passes: dc_project::DepthPasses::FullStepsFirst,
        alternate_direction: false,
        enter: PathPoint::Auto,
        leave: PathPoint::Auto,
        machining_order: MachiningOrder::FullDepthFirst,
        through_cut_allowance_mm: 0.0,
        safe_z_mm: 5.0,
        face: dc_project::Face::Top,
    }
}

/// Generates, and checks the result with [`assert_safe`].
fn generate(project: &Project, op: &EngraveOp) -> (Toolpath, Vec<Warning>) {
    let (toolpath, warnings) = generate_engrave(project, op).unwrap();
    assert_safe(&toolpath, project, &Operation::Engrave(op.clone()));
    (toolpath, warnings)
}

/// One run of XY cutting moves at one Z.
#[derive(Debug)]
struct Lap {
    z_mm: f64,
    /// Start point, then the end of every move.
    points: Vec<Point>,
    /// Index in the toolpath of the lap's first and last move.
    first: usize,
    last: usize,
}

impl Lap {
    fn x_extent_mm(&self) -> f64 {
        let xs = self.points.iter().map(|p| p.x);
        xs.clone().fold(f64::MIN, f64::max) - xs.fold(f64::MAX, f64::min)
    }
}

/// Splits the toolpath into laps: runs of XY cutting moves at one Z.
fn laps(toolpath: &Toolpath) -> Vec<Lap> {
    let mut laps: Vec<Lap> = Vec::new();
    let mut current: Option<Lap> = None;
    let mut pos = match toolpath.moves.first() {
        Some(m) => m.to,
        None => return laps,
    };
    for (index, mv) in toolpath.moves.iter().enumerate() {
        let level = (mv.to.z - pos.z).abs() <= EPS_MM;
        let xy = pos.xy().distance_to(mv.to.xy()) > EPS_MM;
        if !mv.is_rapid() && level && xy {
            let lap = current.get_or_insert_with(|| Lap {
                z_mm: mv.to.z,
                points: vec![pos.xy()],
                first: index,
                last: index,
            });
            lap.points.push(mv.to.xy());
            lap.last = index;
        } else if let Some(lap) = current.take() {
            laps.push(lap);
        }
        pos = mv.to;
    }
    laps.extend(current);
    laps
}

fn assert_points(actual: &[Point], expected: &[(f64, f64)]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?} vs {expected:?}");
    for (a, &(x, y)) in actual.iter().zip(expected) {
        assert_approx_eq!(a.x, x, TOL);
        assert_approx_eq!(a.y, y, TOL);
    }
}

/// The Z of each non-rapid move, with repeats collapsed.
fn cut_z_transitions(toolpath: &Toolpath) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for mv in toolpath.moves.iter().filter(|m| !m.is_rapid()) {
        if out.last().is_none_or(|z| (z - mv.to.z).abs() > EPS_MM) {
            out.push(mv.to.z);
        }
    }
    out
}

fn assert_z(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?} vs {expected:?}");
    for (a, e) in actual.iter().zip(expected) {
        assert!((a - e).abs() <= EPS_MM, "{actual:?} vs {expected:?}");
    }
}

fn cuts(toolpath: &Toolpath) -> Vec<Move> {
    toolpath
        .moves
        .iter()
        .copied()
        .filter(|m| !m.is_rapid())
        .collect()
}

const L_FORWARD: [(f64, f64); 3] = [(20.0, 20.0), (30.0, 20.0), (30.0, 30.0)];
const L_BACKWARD: [(f64, f64); 3] = [(30.0, 30.0), (30.0, 20.0), (20.0, 20.0)];

/// Spec step 1: the tool centre follows the line as drawn, so the
/// cutting moves visit the placed vertices in order, with no offset.
#[test]
fn open_path_is_traced_on_the_line() {
    let p = l_project();
    let (tp, warnings) = generate(&p, &engrave_op(&p, 1.0));
    assert!(warnings.is_empty(), "{warnings:?}");
    let laps = laps(&tp);
    assert_eq!(laps.len(), 1, "{laps:?}");
    assert_approx_eq!(laps[0].z_mm, THICKNESS_MM - 1.0, TOL);
    assert_points(&laps[0].points, &L_FORWARD);
}

/// Even depth passes (the maintainer's request, 2026-11-29): 1 mm at a
/// 0.4 mm step-down is three laps of 1/3 mm, where full steps cut 0.4,
/// 0.4 and 0.2. Every lap of the rectangle is level at its Z, none is
/// deeper than the step-down below the one above, each descent is at
/// the plunge rate, and the moves pass [`assert_safe`].
#[test]
fn engrave_even_passes_cut_equal_depths() {
    let p = rect_project();
    let mut op = engrave_op(&p, 0.4);
    for (passes, expected) in [
        (
            dc_project::DepthPasses::Even,
            [THICKNESS_MM - 1.0 / 3.0, THICKNESS_MM - 2.0 / 3.0, 5.0],
        ),
        (dc_project::DepthPasses::FullStepsFirst, [5.6, 5.2, 5.0]),
    ] {
        op.depth_passes = passes;
        let (tp, _) = generate(&p, &op);
        let laps = laps(&tp);
        assert_eq!(laps.len(), 3, "{passes:?}: {laps:?}");
        let mut above = THICKNESS_MM;
        for (lap, z) in laps.iter().zip(expected) {
            assert_approx_eq!(lap.z_mm, z, TOL);
            assert!(above - lap.z_mm <= 0.4 + EPS_MM, "{passes:?}: {laps:?}");
            above = lap.z_mm;
            // The move into the lap comes straight down at the plunge rate.
            let descent = tp.moves[lap.first - 1];
            assert!(!descent.is_rapid(), "{descent:?}");
            assert_approx_eq!(descent.to.z, z, TOL);
            assert_approx_eq!(descent.feed_mm_min.unwrap(), PLUNGE_MM_MIN, TOL);
        }
    }
}

/// Spec step 3: a closed path's block ends at its start.
#[test]
fn closed_path_returns_to_start() {
    let p = rect_project();
    let (tp, _) = generate(&p, &engrave_op(&p, 1.0));
    let laps = laps(&tp);
    assert_eq!(laps.len(), 1, "{laps:?}");
    assert_points(
        &laps[0].points,
        &[
            (20.0, 20.0),
            (120.0, 20.0),
            (120.0, 70.0),
            (20.0, 70.0),
            (20.0, 20.0),
        ],
    );
}

/// Spec step 2: passes as Profile's. The operation's step-down wins
/// over the tool's 2 mm.
#[test]
fn passes_step_down_to_depth() {
    let p = rect_project();
    let (tp, _) = generate(&p, &engrave_op(&p, 0.5));
    let zs: Vec<f64> = laps(&tp).iter().map(|l| l.z_mm).collect();
    assert_z(&zs, &PASS_Z_MM);

    let mut op = engrave_op(&p, 0.5);
    op.step_down_mm = None;
    let (tp, _) = generate(&p, &op);
    let zs: Vec<f64> = laps(&tp).iter().map(|l| l.z_mm).collect();
    assert_z(&zs, &[THICKNESS_MM - 1.0]);
}

/// Spec step 3, D9: under `alternate_direction` the second pass of an
/// open path runs backwards from where the first ended, and the only
/// move between the passes is the plunge to the next Z.
#[test]
fn alternate_direction_reverses_odd_passes_without_retract() {
    let p = l_project();
    let mut op = engrave_op(&p, 0.5);
    op.alternate_direction = true;
    let (tp, _) = generate(&p, &op);
    let laps = laps(&tp);
    assert_eq!(laps.len(), 2, "{laps:?}");
    assert_points(&laps[0].points, &L_FORWARD);
    assert_points(&laps[1].points, &L_BACKWARD);
    let between = &tp.moves[laps[0].last + 1..laps[1].first];
    assert_eq!(
        between.len(),
        1,
        "one plunge between the passes: {between:?}"
    );
    let plunge = between[0];
    assert_eq!(plunge.kind, MoveKind::Linear);
    assert_approx_eq!(plunge.to.x, 30.0, TOL);
    assert_approx_eq!(plunge.to.y, 30.0, TOL);
    assert_approx_eq!(plunge.to.z, PASS_Z_MM[1], TOL);
    assert_approx_eq!(plunge.feed_mm_min.unwrap(), PLUNGE_MM_MIN, TOL);
}

/// Spec step 3: without alternation every pass starts at the path's
/// first vertex: a retract to safe Z, a rapid back, a rapid down to
/// 1 mm above the floor just cut, and a plunge (changed in #227: the
/// plunge started at safe Z).
#[test]
fn no_alternation_retracts_between_passes() {
    let p = l_project();
    let (tp, _) = generate(&p, &engrave_op(&p, 0.5));
    let laps = laps(&tp);
    assert_eq!(laps.len(), 2, "{laps:?}");
    assert_points(&laps[0].points, &L_FORWARD);
    assert_points(&laps[1].points, &L_FORWARD);
    let between = &tp.moves[laps[0].last + 1..laps[1].first];
    assert_eq!(between.len(), 4, "{between:?}");
    assert!(between[0].is_rapid(), "{between:?}");
    assert_approx_eq!(between[0].to.x, 30.0, TOL);
    assert_approx_eq!(between[0].to.y, 30.0, TOL);
    assert_approx_eq!(between[0].to.z, SAFE_Z_MM, TOL);
    assert!(between[1].is_rapid(), "{between:?}");
    assert_approx_eq!(between[1].to.x, 20.0, TOL);
    assert_approx_eq!(between[1].to.y, 20.0, TOL);
    assert_approx_eq!(between[1].to.z, SAFE_Z_MM, TOL);
    assert!(between[2].is_rapid(), "{between:?}");
    assert_approx_eq!(between[2].to.z, PASS_Z_MM[0] + 1.0, TOL);
    assert_eq!(between[3].kind, MoveKind::Linear);
    assert_approx_eq!(between[3].to.z, PASS_Z_MM[1], TOL);
    assert_approx_eq!(between[3].feed_mm_min.unwrap(), PLUNGE_MM_MIN, TOL);
}

/// #227, S2: every pass reaches its plunge by a rapid straight down
/// from safe Z, and plunges at the plunge rate only from 1 mm above
/// the stock top (the first pass) or 1 mm above the floor the pass
/// before cut at the path's start (a later pass after a lift).
#[test]
fn later_pass_rapids_to_just_above_its_floor() {
    let p = l_project();
    let (tp, _) = generate(&p, &engrave_op(&p, 0.5));
    let downs: Vec<(usize, Move)> = tp
        .moves
        .iter()
        .copied()
        .enumerate()
        .filter(|(i, m)| m.is_rapid() && *i > 0 && m.to.z < tp.moves[i - 1].to.z - EPS_MM)
        .collect();
    let expected = [
        (THICKNESS_MM + 1.0, PASS_Z_MM[0]),
        (PASS_Z_MM[0] + 1.0, PASS_Z_MM[1]),
    ];
    assert_eq!(downs.len(), expected.len(), "{:?}", tp.moves);
    for (&(i, rapid), (rapid_z, pass_z)) in downs.iter().zip(expected) {
        assert_eq!(
            tp.moves[i - 1],
            Move::rapid(Point3::new(20.0, 20.0, SAFE_Z_MM))
        );
        assert_eq!(rapid, Move::rapid(Point3::new(20.0, 20.0, rapid_z)));
        assert_eq!(
            tp.moves[i + 1],
            Move::linear(Point3::new(20.0, 20.0, pass_z), PLUNGE_MM_MIN)
        );
    }
}

/// Capability 15: any cutter, as with Profile's On line, and the cutter
/// changes nothing about the moves.
#[test]
fn any_cutter_is_allowed() {
    let p = l_project();
    let (reference, _) = generate(&p, &engrave_op(&p, 0.5));
    assert!(!cuts(&reference).is_empty(), "the end mill cuts");
    for cutter in [
        ToolKind::BallNose,
        ToolKind::VBit {
            included_angle_deg: 60.0,
        },
        ToolKind::Engraver,
        ToolKind::Drill,
    ] {
        let mut p = l_project();
        p.tools[0].cutter = cutter.clone();
        let (tp, warnings) = generate(&p, &engrave_op(&p, 0.5));
        assert!(warnings.is_empty(), "{cutter:?}: {warnings:?}");
        assert_eq!(cuts(&tp), cuts(&reference), "{cutter:?}");
    }
}

/// Spec step 1: a path of fewer than two distinct points warns and is
/// skipped; the others are still cut.
#[test]
fn degenerate_path_warns() {
    let p = project(
        vec![
            Polyline::new(vec![Vertex::line(0.0, 0.0), Vertex::line(10.0, 0.0)], false),
            Polyline::new(vec![Vertex::line(5.0, 5.0)], false),
            Polyline::new(vec![Vertex::line(7.0, 7.0), Vertex::line(7.0, 7.0)], false),
        ],
        &[("i1", at_20_20())],
    );
    let (tp, warnings) = generate(&p, &engrave_op(&p, 1.0));
    let degenerate: Vec<&Warning> = warnings
        .iter()
        .filter(|w| w.code() == WarningCode::EngravePathDegenerate)
        .collect();
    assert_eq!(degenerate.len(), 2, "{warnings:?}");
    for (w, profile) in degenerate.iter().zip([1, 2]) {
        let Warning::EngravePathDegenerate { op, shape } = w else {
            panic!("{w:?}");
        };
        assert_eq!(op.as_str(), "o1", "{w:?}");
        assert_eq!(shape.instance.as_str(), "i1", "{w:?}");
        assert_eq!(shape.instance_name, "Shape i1", "{w:?}");
        assert_eq!(shape.profile, profile, "{w:?}");
    }
    let laps = laps(&tp);
    assert_eq!(laps.len(), 1, "{laps:?}");
    assert_points(&laps[0].points, &[(20.0, 20.0), (30.0, 20.0)]);
}

/// S1: the depth may reach the stock bottom plus the allowance and no
/// further.
#[test]
fn depth_obeys_material_bottom() {
    let p = l_project();
    let mut op = engrave_op(&p, 2.0);
    op.depth = Some(Depth::Mm(THICKNESS_MM + 0.5));
    let err = generate_engrave(&p, &op).unwrap_err();
    assert!(
        matches!(err, CamError::BelowMaterialBottom { .. }),
        "{err:?}"
    );

    op.through_cut_allowance_mm = 0.5;
    let (tp, _) = generate(&p, &op);
    let lowest = cuts(&tp)
        .iter()
        .map(|m| m.to.z)
        .fold(f64::INFINITY, f64::min);
    assert_approx_eq!(lowest, -0.5, TOL);
}

/// An Engrave as deep as the stock is thick is a through cut: it goes the
/// allowance below the stock bottom (the maintainer's decision,
/// 2026-11-24).
#[test]
fn an_engrave_as_deep_as_the_stock_goes_the_allowance_further() {
    let p = l_project();
    let mut op = engrave_op(&p, 2.0);
    op.depth = Some(Depth::Mm(THICKNESS_MM));
    op.through_cut_allowance_mm = 0.3;
    let (tp, _) = generate(&p, &op);
    let lowest = cuts(&tp)
        .iter()
        .map(|m| m.to.z)
        .fold(f64::INFINITY, f64::min);
    assert_approx_eq!(lowest, -0.3, TOL);
}

/// Port of `testDirectModeRegression` (PureCutCNC `carving.test.ts`):
/// a 20 mm line with a 4 mm flat end mill 1 mm deep. Upstream compares
/// an unset carve strategy with an explicit `direct`; DreamCarve has
/// only direct mode, so the port asserts the same thing it did, that
/// two generations are move-for-move identical, and that every cut
/// stays on the guide centreline. The line sits at Y = 20 rather than
/// upstream's Y = 0 so the cutter's edge stays on the stock (S7).
#[test]
fn direct_mode_regression() {
    let mut p = project(
        vec![Polyline::new(
            vec![Vertex::line(0.0, 0.0), Vertex::line(20.0, 0.0)],
            false,
        )],
        &[("line1", at_20_20())],
    );
    p.tools[0].diameter_mm = 4.0;
    let op = engrave_op(&p, 2.0);
    let (first, _) = generate(&p, &op);
    let (second, _) = generate(&p, &op);
    assert!(!first.moves.is_empty(), "direct mode must produce moves");
    assert_eq!(first, second, "same moves, same order");
    let cuts = cuts(&first);
    assert!(!cuts.is_empty(), "direct mode must have cut moves");
    for (i, mv) in cuts.iter().enumerate() {
        assert!(
            (mv.to.y - 20.0).abs() <= 1e-6,
            "cut {i} must stay on the guide centreline, got y={}",
            mv.to.y
        );
    }
}

/// Spec step 4: containment pairs still apply to closed paths, so an
/// outline inside another is cut first under both orders.
#[test]
fn closed_path_inside_another_is_cut_first() {
    let p = project(
        vec![
            rect_100x50(),
            Polyline::rect(Point::new(30.0, 10.0), 20.0, 20.0),
        ],
        &[("i1", at_20_20())],
    );
    for order in [MachiningOrder::FullDepthFirst, MachiningOrder::PassFirst] {
        let mut op = engrave_op(&p, 0.5);
        op.machining_order = order;
        let (tp, _) = generate(&p, &op);
        let laps = laps(&tp);
        assert_eq!(laps.len(), 4, "{order:?}: {laps:?}");
        assert_approx_eq!(laps[0].x_extent_mm(), 20.0, TOL);
    }
}

/// Spec step 4: open paths are their own units with no containment,
/// so an open path inside an outline drawn first does not jump ahead
/// of it.
#[test]
fn open_path_inside_an_outline_is_not_forced_first() {
    let p = project(
        vec![
            rect_100x50(),
            Polyline::new(
                vec![Vertex::line(30.0, 10.0), Vertex::line(50.0, 10.0)],
                false,
            ),
        ],
        &[("i1", at_20_20())],
    );
    let (tp, _) = generate(&p, &engrave_op(&p, 1.0));
    let laps = laps(&tp);
    assert_eq!(laps.len(), 2, "{laps:?}");
    assert_approx_eq!(laps[0].x_extent_mm(), 100.0, TOL);
    assert_approx_eq!(laps[1].x_extent_mm(), 20.0, TOL);
}

/// Engrave takes no part in D6. It cuts every line as drawn at
/// one depth, so lines that cross or touch (lettering, a hatch, a
/// border meeting its corners) are the design, not two shapes cut
/// into each other: crossing lines and a line touching an outline
/// give no `toolpaths_overlap`.
#[test]
fn crossing_lines_do_not_warn_toolpaths_overlap() {
    let p = project(
        vec![
            rect_100x50(),
            Polyline::new(
                vec![Vertex::line(50.0, 0.0), Vertex::line(50.0, 50.0)],
                false,
            ),
            Polyline::new(
                vec![Vertex::line(10.0, 25.0), Vertex::line(90.0, 25.0)],
                false,
            ),
            Polyline::new(
                vec![Vertex::line(20.0, 50.0), Vertex::line(20.0, 70.0)],
                false,
            ),
        ],
        &[("i1", at_20_20())],
    );
    let (_, warnings) = generate(&p, &engrave_op(&p, 1.0));
    assert!(
        warnings
            .iter()
            .all(|w| w.code() != WarningCode::ToolpathsOverlap),
        "{warnings:?}"
    );
}

/// Capability 11 on Engrave: pass first cuts every path at one depth
/// before stepping down; full depth first finishes each path.
#[test]
fn pass_first_cuts_every_path_before_stepping_down() {
    let p = project(
        vec![
            Polyline::new(vec![Vertex::line(0.0, 0.0), Vertex::line(10.0, 0.0)], false),
            Polyline::new(
                vec![Vertex::line(50.0, 0.0), Vertex::line(60.0, 0.0)],
                false,
            ),
        ],
        &[("i1", at_20_20())],
    );
    let mut op = engrave_op(&p, 0.5);
    op.machining_order = MachiningOrder::PassFirst;
    let (tp, _) = generate(&p, &op);
    assert_z(&cut_z_transitions(&tp), &[5.5, 5.0]);
    op.machining_order = MachiningOrder::FullDepthFirst;
    let (tp, _) = generate(&p, &op);
    assert_z(&cut_z_transitions(&tp), &[5.5, 5.0, 5.5, 5.0]);
}

/// Safety: a feed is never invented.
#[test]
fn missing_feed_is_error_not_invented() {
    let mut p = l_project();
    p.tools[0].feed_mm_min = None;
    let err = generate_engrave(&p, &engrave_op(&p, 1.0)).unwrap_err();
    assert!(
        matches!(
            err,
            CamError::MissingFeed {
                field: FeedField::Feed,
                ..
            }
        ),
        "{err:?}"
    );
    let mut p = l_project();
    p.tools[0].plunge_mm_min = None;
    let err = generate_engrave(&p, &engrave_op(&p, 1.0)).unwrap_err();
    assert!(
        matches!(
            err,
            CamError::MissingFeed {
                field: FeedField::Plunge,
                ..
            }
        ),
        "{err:?}"
    );
}

#[test]
fn unknown_tool_is_an_error() {
    let p = l_project();
    let mut op = engrave_op(&p, 1.0);
    op.tool = ToolId::new("nope");
    let err = generate_engrave(&p, &op).unwrap_err();
    assert!(matches!(err, CamError::UnknownTool { .. }), "{err:?}");
}

/// S7: the cutter's edge must stay on the stock. A line starting
/// 1 mm inside the left edge overhangs it by the radius less 1 mm.
#[test]
fn toolpath_off_stock_is_an_error() {
    let p = project(vec![open_l()], &[("i1", Transform::translate(1.0, 20.0))]);
    let err = generate_engrave(&p, &engrave_op(&p, 1.0)).unwrap_err();
    assert!(matches!(err, CamError::OffStock { .. }), "{err:?}");
}

// Where the bit enters and leaves a path (format 30; the maintainer's
// request, 2026-11-25).

/// A straight line from (20, 20) to (60, 20).
fn line_project() -> Project {
    project(
        vec![Polyline::new(
            vec![Vertex::line(0.0, 0.0), Vertex::line(40.0, 0.0)],
            false,
        )],
        &[("i1", at_20_20())],
    )
}

/// A point `length_fraction` along a path, or its end when `None`, as a
/// format 30 file said it.
fn fraction(length_fraction: Option<f64>) -> PathPoint {
    length_fraction.map_or(PathPoint::Auto, |length_fraction| PathPoint::Fraction {
        length_fraction,
    })
}

/// The one pass's cut along `project`'s path with `enter` and `leave`
/// fractions, 1 mm deep: its points, and the plunge that precedes it.
fn entered(project: &Project, enter: Option<f64>, leave: Option<f64>) -> (Vec<Point>, Move) {
    let (points, plunge, warnings) = entered_at(project, fraction(enter), fraction(leave));
    assert!(warnings.is_empty(), "{warnings:?}");
    (points, plunge)
}

/// `actual` is `expected`, point for point, to [`TOL`].
fn assert_same_points(actual: &[Point], expected: &[Point]) {
    let expected: Vec<(f64, f64)> = expected.iter().map(|p| (p.x, p.y)).collect();
    assert_points(actual, &expected);
}

/// [`entered`], with any points, and the warnings.
fn entered_at(
    project: &Project,
    enter: PathPoint,
    leave: PathPoint,
) -> (Vec<Point>, Move, Vec<Warning>) {
    let mut op = engrave_op(project, 1.0);
    op.enter = enter;
    op.leave = leave;
    let (tp, warnings) = generate(project, &op);
    let laps = laps(&tp);
    assert_eq!(laps.len(), 1, "one pass, never lifted: {laps:?}");
    (
        laps[0].points.clone(),
        tp.moves[laps[0].first - 1],
        warnings,
    )
}

/// The request: a line entered a quarter along and left three quarters
/// along. The bit plunges at the quarter, cuts back to the start, runs
/// the whole line to its end, and comes back to the three quarters,
/// where it lifts. The whole line is cut and nothing off it.
#[test]
fn a_line_is_entered_and_left_where_it_says() {
    let p = line_project();
    let (points, plunge) = entered(&p, Some(0.25), Some(0.75));
    assert_points(
        &points,
        &[(30.0, 20.0), (20.0, 20.0), (60.0, 20.0), (50.0, 20.0)],
    );
    // The plunge is at the entry point, straight down, at the plunge rate.
    assert_eq!(plunge.kind, MoveKind::Linear);
    assert_approx_eq!(plunge.to.x, 30.0, TOL);
    assert_approx_eq!(plunge.to.y, 20.0, TOL);
    assert_approx_eq!(plunge.to.z, THICKNESS_MM - 1.0, TOL);
    assert_approx_eq!(plunge.feed_mm_min.unwrap(), PLUNGE_MM_MIN, TOL);

    // And the lift is at the exit point.
    let mut op = engrave_op(&p, 1.0);
    op.enter = fraction(Some(0.25));
    op.leave = fraction(Some(0.75));
    let (tp, _) = generate(&p, &op);
    let lap = &laps(&tp)[0];
    let lift = tp.moves[lap.last + 1];
    assert!(lift.is_rapid(), "{lift:?}");
    assert_approx_eq!(lift.to.x, 50.0, TOL);
    assert_approx_eq!(lift.to.y, 20.0, TOL);
    assert_approx_eq!(lift.to.z, SAFE_Z_MM, TOL);
}

/// The route is the shorter of the two that cut the whole path: out to
/// the nearer end first. Either point may be left unset, and is then the
/// end the cut starts from or finishes at; at an end already, a point
/// changes nothing but, for the far end, the way the path is run.
#[test]
fn the_route_covers_the_path_the_shorter_way() {
    let p = line_project();
    let route = |enter, leave| entered(&p, enter, leave).0;
    let at = |xs: &[f64]| xs.iter().map(|x| (*x, 20.0)).collect::<Vec<_>>();
    // Entered past the middle and left before it: the other way round.
    assert_points(
        &route(Some(0.75), Some(0.25)),
        &at(&[50.0, 60.0, 20.0, 30.0]),
    );
    // Only where it enters.
    assert_points(&route(Some(0.25), None), &at(&[30.0, 20.0, 60.0]));
    assert_points(&route(Some(0.75), None), &at(&[50.0, 60.0, 20.0]));
    // Only where it leaves.
    assert_points(&route(None, Some(0.75)), &at(&[20.0, 60.0, 50.0]));
    assert_points(&route(None, Some(0.25)), &at(&[60.0, 20.0, 30.0]));
    // At the ends.
    assert_points(&route(Some(0.0), Some(1.0)), &at(&[20.0, 60.0]));
    assert_points(&route(Some(1.0), None), &at(&[60.0, 20.0]));
    assert_points(&route(Some(1.0), Some(0.0)), &at(&[60.0, 20.0]));
    // Entered and left at one point: out, along, back.
    assert_points(&route(Some(0.5), Some(0.5)), &at(&[40.0, 20.0, 60.0, 40.0]));
}

/// Along a path with a corner the points are by length: three quarters
/// along the L is half way up its second leg.
#[test]
fn enter_and_leave_are_measured_along_the_path() {
    let p = l_project();
    let (points, _) = entered(&p, Some(0.75), None);
    assert_points(
        &points,
        &[(30.0, 25.0), (30.0, 30.0), (30.0, 20.0), (20.0, 20.0)],
    );
    let (points, _) = entered(&p, Some(0.25), Some(0.75));
    assert_points(
        &points,
        &[
            (25.0, 20.0),
            (20.0, 20.0),
            (30.0, 20.0),
            (30.0, 30.0),
            (30.0, 25.0),
        ],
    );
}

/// Every pass enters and leaves where it says: the bit lifts at the exit
/// and comes down again at the entry, to 1 mm above the floor it cut
/// there. Alternate direction would plunge at both points, so it is not
/// applied.
#[test]
fn every_pass_enters_and_leaves_at_the_same_points() {
    let p = line_project();
    for alternate in [false, true] {
        let mut op = engrave_op(&p, 0.5);
        op.enter = fraction(Some(0.25));
        op.leave = fraction(Some(0.75));
        op.alternate_direction = alternate;
        let (tp, _) = generate(&p, &op);
        let laps = laps(&tp);
        assert_eq!(laps.len(), 2, "{laps:?}");
        for lap in &laps {
            assert_points(
                &lap.points,
                &[(30.0, 20.0), (20.0, 20.0), (60.0, 20.0), (50.0, 20.0)],
            );
        }
        let between = &tp.moves[laps[0].last + 1..laps[1].first];
        assert_eq!(between.len(), 4, "{between:?}");
        assert!(between[0].is_rapid() && between[1].is_rapid() && between[2].is_rapid());
        assert_approx_eq!(between[0].to.z, SAFE_Z_MM, TOL);
        assert_approx_eq!(between[1].to.x, 30.0, TOL);
        assert_approx_eq!(between[2].to.z, PASS_Z_MM[0] + 1.0, TOL);
        assert_approx_eq!(between[3].to.z, PASS_Z_MM[1], TOL);
        assert_approx_eq!(between[3].feed_mm_min.unwrap(), PLUNGE_MM_MIN, TOL);
    }
}

/// A closed path: where it enters is where the loop starts and ends, and
/// where it leaves carries the cut on past that point. Entered alone,
/// the passes follow one another without a lift, as a closed path's do.
#[test]
fn a_closed_path_starts_where_it_enters_and_runs_on_to_where_it_leaves() {
    let p = rect_project();
    // The rectangle is 300 mm round from (20, 20): half way is (120, 70).
    let (points, _) = entered(&p, Some(0.5), None);
    assert_points(
        &points,
        &[
            (120.0, 70.0),
            (20.0, 70.0),
            (20.0, 20.0),
            (120.0, 20.0),
            (120.0, 70.0),
        ],
    );
    // Left three quarters round: 75 mm past the start, along the top.
    let (points, _) = entered(&p, Some(0.5), Some(0.75));
    assert_points(
        &points,
        &[
            (120.0, 70.0),
            (20.0, 70.0),
            (20.0, 20.0),
            (120.0, 20.0),
            (120.0, 70.0),
            (45.0, 70.0),
        ],
    );
    // Left alone: the loop from its own start, then on to the point.
    let (points, _) = entered(&p, None, Some(0.1));
    assert_points(
        &points,
        &[
            (20.0, 20.0),
            (120.0, 20.0),
            (120.0, 70.0),
            (20.0, 70.0),
            (20.0, 20.0),
            (50.0, 20.0),
        ],
    );
    // Entered alone, two passes stay down between them.
    let mut op = engrave_op(&p, 0.5);
    op.enter = fraction(Some(0.5));
    let (tp, _) = generate(&p, &op);
    let laps = laps(&tp);
    assert_eq!(laps.len(), 2, "{laps:?}");
    let between = &tp.moves[laps[0].last + 1..laps[1].first];
    assert_eq!(between.len(), 1, "one plunge, no lift: {between:?}");
    assert_approx_eq!(between[0].to.x, 120.0, TOL);
    assert_approx_eq!(between[0].to.y, 70.0, TOL);
}

/// An arc is cut as arcs of its own circle from the point it is entered
/// at: every cut ends on the circle, and the cut is as long as the path
/// and the two stretches run twice.
#[test]
fn an_arc_is_entered_and_left_on_its_own_circle() {
    // Half a circle of radius 20 about (20, 0), from (0, 0) to (40, 0).
    let arc = Polyline::new(
        vec![Vertex::new(0.0, 0.0, 1.0), Vertex::line(40.0, 0.0)],
        false,
    );
    let length = arc.length_mm();
    let p = project(vec![arc], &[("i1", Transform::translate(40.0, 60.0))]);
    let mut op = engrave_op(&p, 1.0);
    op.enter = fraction(Some(0.25));
    op.leave = fraction(Some(0.75));
    let (tp, _) = generate(&p, &op);
    let centre = Point::new(60.0, 60.0);
    let mut from = None;
    let mut cut_mm = 0.0;
    for mv in &tp.moves {
        if let Some(from) = from
            && !mv.is_rapid()
            && mv.to.xy().distance_to(from) > EPS_MM
        {
            assert!(
                !matches!(mv.kind, MoveKind::Linear),
                "an arc is cut as an arc: {mv:?}"
            );
            assert_approx_eq!(mv.to.xy().distance_to(centre), 20.0, 1e-6);
            // The chord's arc on a circle of radius 20.
            let chord = mv.to.xy().distance_to(from);
            cut_mm += 2.0 * 20.0 * (chord / 40.0).asin();
        }
        from = Some(mv.to.xy());
    }
    assert_approx_eq!(cut_mm, length * 1.5, 1e-6);
}

// By a distance from either end, or near a picked point (format 31; the
// maintainer's request, 2026-11-25).

/// A distance is measured along the path from its first point, or back
/// from its last: 10 mm from either end of the 40 mm line is the quarter
/// and the three quarters, so the route is the fractions' route; 5 mm
/// back from the end of the L is half way up its second leg.
#[test]
fn a_distance_is_measured_from_either_end() {
    let p = line_project();
    let (points, plunge, warnings) = entered_at(
        &p,
        PathPoint::FromStart { distance_mm: 10.0 },
        PathPoint::FromEnd { distance_mm: 10.0 },
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_points(
        &points,
        &[(30.0, 20.0), (20.0, 20.0), (60.0, 20.0), (50.0, 20.0)],
    );
    assert_eq!(plunge.kind, MoveKind::Linear);
    assert_approx_eq!(plunge.to.x, 30.0, TOL);
    assert_approx_eq!(plunge.to.y, 20.0, TOL);
    assert_approx_eq!(plunge.to.z, THICKNESS_MM - 1.0, TOL);
    assert_approx_eq!(plunge.feed_mm_min.unwrap(), PLUNGE_MM_MIN, TOL);
    // The same route as the fractions.
    assert_same_points(&points, &entered(&p, Some(0.25), Some(0.75)).0);

    let p = l_project();
    let (points, _, warnings) =
        entered_at(&p, PathPoint::FromEnd { distance_mm: 5.0 }, PathPoint::Auto);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_points(
        &points,
        &[(30.0, 25.0), (30.0, 30.0), (30.0, 20.0), (20.0, 20.0)],
    );
}

/// A distance of 0 is the end itself, with no warning: entered 0 from the
/// start and left 0 from the end the line is cut as drawn; entered 0 from
/// the end it is cut from its other end; a distance of exactly the path's
/// length is the far end, and no warning either.
#[test]
fn a_zero_distance_is_the_end_itself() {
    let p = line_project();
    let at = |xs: &[f64]| xs.iter().map(|x| (*x, 20.0)).collect::<Vec<_>>();
    for (enter, leave, expected) in [
        (
            PathPoint::FromStart { distance_mm: 0.0 },
            PathPoint::FromEnd { distance_mm: 0.0 },
            at(&[20.0, 60.0]),
        ),
        (
            PathPoint::FromEnd { distance_mm: 0.0 },
            PathPoint::Auto,
            at(&[60.0, 20.0]),
        ),
        (
            PathPoint::FromStart { distance_mm: 40.0 },
            PathPoint::FromEnd { distance_mm: 40.0 },
            at(&[60.0, 20.0]),
        ),
    ] {
        let (points, _, warnings) = entered_at(&p, enter, leave);
        assert!(warnings.is_empty(), "{enter:?} {leave:?}: {warnings:?}");
        assert_points(&points, &expected);
    }
}

/// A distance longer than the path is its far end: entered 50 mm from the
/// start of the 40 mm line, the bit enters at its end; left 100 mm from
/// its end, at its start. The whole line is still cut, on the line, and
/// each warns `engrave_point_past_end` at the distance's field, with the
/// path and its length.
#[test]
fn a_distance_past_the_end_is_the_far_end_and_warns() {
    let p = line_project();
    let (points, plunge, warnings) = entered_at(
        &p,
        PathPoint::FromStart { distance_mm: 50.0 },
        PathPoint::FromEnd { distance_mm: 100.0 },
    );
    assert_points(&points, &[(60.0, 20.0), (20.0, 20.0)]);
    assert_approx_eq!(plunge.to.x, 60.0, TOL);
    assert_approx_eq!(plunge.to.y, 20.0, TOL);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    for (w, (field, distance)) in warnings.iter().zip([
        ("enter.from_start.distance_mm", 50.0),
        ("leave.from_end.distance_mm", 100.0),
    ]) {
        let Warning::EngravePointPastEnd {
            op,
            shape,
            field: said,
            distance_mm,
            length_mm,
        } = w
        else {
            panic!("{w:?}");
        };
        assert_eq!((op.as_str(), *said), ("o1", field), "{w:?}");
        assert_eq!(shape.instance.as_str(), "i1", "{w:?}");
        assert_approx_eq!(*distance_mm, distance, TOL);
        assert_approx_eq!(*length_mm, 40.0, TOL);
        assert_eq!(
            w.field().as_deref(),
            Some(format!("operations[o1].{field}").as_str())
        );
        assert_eq!(w.code(), WarningCode::EngravePointPastEnd);
    }
}

/// On a closed path the start is also the end: 150 mm from the start of
/// the 300 mm rectangle is half way round, and 75 mm back from its end is
/// three quarters round, so the route is the fractions' route; 0 from the
/// end is the start, and the loop is cut as drawn.
#[test]
fn a_closed_path_is_entered_a_distance_round_from_its_start() {
    let p = rect_project();
    let (points, _, warnings) = entered_at(
        &p,
        PathPoint::FromStart { distance_mm: 150.0 },
        PathPoint::FromEnd { distance_mm: 75.0 },
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_points(
        &points,
        &[
            (120.0, 70.0),
            (20.0, 70.0),
            (20.0, 20.0),
            (120.0, 20.0),
            (120.0, 70.0),
            (45.0, 70.0),
        ],
    );
    let (points, _, _) = entered_at(&p, PathPoint::FromEnd { distance_mm: 0.0 }, PathPoint::Auto);
    assert_points(
        &points,
        &[
            (20.0, 20.0),
            (120.0, 20.0),
            (120.0, 70.0),
            (20.0, 70.0),
            (20.0, 20.0),
        ],
    );
}

/// A point near which, picked on the view, is each path's own nearest
/// point: two parallel lines, 30 mm apart, entered near (30, 35) and left
/// near (50, 35), are entered at (30, 20) and (30, 50) and left at (50, 20)
/// and (50, 50). Each is still cut whole, every cut on its own line, and
/// each pass plunges at its entry.
#[test]
fn each_path_is_entered_at_its_own_point_nearest_a_picked_point() {
    let p = project(
        vec![
            Polyline::new(vec![Vertex::line(0.0, 0.0), Vertex::line(40.0, 0.0)], false),
            Polyline::new(
                vec![Vertex::line(0.0, 30.0), Vertex::line(40.0, 30.0)],
                false,
            ),
        ],
        &[("i1", at_20_20())],
    );
    let mut op = engrave_op(&p, 0.5);
    op.enter = PathPoint::Near {
        x_mm: 30.0,
        y_mm: 35.0,
    };
    op.leave = PathPoint::Near {
        x_mm: 50.0,
        y_mm: 35.0,
    };
    let (tp, warnings) = generate(&p, &op);
    assert!(warnings.is_empty(), "{warnings:?}");
    let laps = laps(&tp);
    assert_eq!(laps.len(), 4, "two passes of each line: {laps:?}");
    for lap in &laps {
        let y = lap.points[0].y;
        assert!(
            (y - 20.0).abs() <= TOL || (y - 50.0).abs() <= TOL,
            "a lap on neither line: {lap:?}"
        );
        // Every cut stays on its own line.
        for point in &lap.points {
            assert_approx_eq!(point.y, y, TOL);
        }
        assert_points(&lap.points, &[(30.0, y), (20.0, y), (60.0, y), (50.0, y)]);
        let plunge = tp.moves[lap.first - 1];
        assert_eq!(plunge.kind, MoveKind::Linear, "{plunge:?}");
        assert_approx_eq!(plunge.to.x, 30.0, TOL);
        assert_approx_eq!(plunge.to.y, y, TOL);
        assert_approx_eq!(plunge.to.z, lap.z_mm, TOL);
    }
    let on = |y: f64| {
        laps.iter()
            .filter(|l| (l.points[0].y - y).abs() <= TOL)
            .count()
    };
    assert_eq!((on(20.0), on(50.0)), (2, 2));
}

/// A closed path entered near a point starts the loop at its point nearest
/// it and, left near another, runs on round to that one's nearest point:
/// near (120, 80) is the corner (120, 70), half way round, and near
/// (45, 100) is (45, 70) on the top, as the fractions 0.5 and 0.75.
#[test]
fn a_closed_path_starts_at_its_point_nearest_a_picked_point() {
    let p = rect_project();
    let (points, plunge, warnings) = entered_at(
        &p,
        PathPoint::Near {
            x_mm: 120.0,
            y_mm: 80.0,
        },
        PathPoint::Near {
            x_mm: 45.0,
            y_mm: 100.0,
        },
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_same_points(&points, &entered(&p, Some(0.5), Some(0.75)).0);
    assert_approx_eq!(plunge.to.x, 120.0, TOL);
    assert_approx_eq!(plunge.to.y, 70.0, TOL);
}
