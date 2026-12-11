// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Emitted-motion safety assertions for tests in this crate and, with the
//! `test-support` feature, in crates that depend on it
//! (`docs/rust-guidelines.md`, "Tests"; `docs/specs/phase-1/functional.md`,
//! safety rules S1–S3).

#![allow(
    clippy::panic,
    clippy::expect_used,
    reason = "a test assertion helper reports failure by panicking"
)]

pub mod relief;
pub mod seat;

use crate::entry::{CLEARED_POINT_TOLERANCE_MM, ENTRY_CLEARANCE_MM};
use crate::run::{RunLabel, ToolRun};
use crate::sequence::lowest_cut_through;
use crate::toolpath::{Move, MoveKind, Toolpath};
use crate::vcarve::{carve_regions, cone_in_material, cutting_height_mm, start_plane};
use dc_geometry::{EPS_MM, Point3, approx_eq};
use dc_project::{Board, InlayOp, Operation, PhotoVCarveOp, Project, Tool, VCarveOp};

/// Asserts that `toolpath`, generated for `op` in `project`, is safe to run.
/// Z is absolute: stock bottom 0, stock top `thickness`, safe Z
/// `thickness + op.safe_z_mm`. Tolerances are [`EPS_MM`]. Checks:
///
/// 1. **Depth (S1).** No move ends below `−op.through_cut_allowance_mm`.
/// 2. **Start and end.** A non-empty toolpath starts with a rapid that ends
///    at or above safe Z, and its last move ends at or above safe Z.
/// 3. **Rapids (S2, S15).** Every rapid carries no feed. A rapid that moves
///    in XY starts and ends at or above safe Z. A rapid in Z alone may end
///    below safe Z only in air: at or above the stock top, or at or above
///    the lowest Z a cutting move has already reached through that XY,
///    within [`CLEARED_POINT_TOLERANCE_MM`] (a drill's retract and peck
///    re-entry, S15; the rapid down to a ramp or helix above the floor the
///    pass before cut, S2 as changed in #214, which the safety pass holds
///    to the entry clearance above it). (The first move's start is
///    wherever the machine is; the post-processor raises Z before moving
///    in XY.)
/// 4. **Feeds (S3).** Every linear and arc move carries `Some` positive
///    feed. A straight plunge (Z falls, XY stays) carries the tool's plunge
///    rate. A straight move that falls while it moves in XY (a ramp or
///    helix descent, a tab's down slope) carries the feed rate scaled so
///    its vertical component is at most the plunge rate, `min(feed,
///    plunge × length / drop)` (S10's feed scale, #157): the cutting feed
///    where that is slow enough, else exactly the plunge-limited feed.
///    Every other move that changes XY carries the tool's feed rate,
///    except a Profile's last pass's level arcs, which may run as slow as
///    `feed · a / (a + r)` (#335).
/// 5. **Dwells.** A dwell ends where the tool already is and carries no
///    feed.
/// 6. **Cone (S17).** For a V-Carve or an Inlay side, the toolpath passes
///    [`crate::vcarve::cone_in_material`] on the carve's regions, start
///    plane and engagement as the project gives them (an Inlay male's: the
///    mirrored design's surround, engaged from the stock top), with the
///    bit's profile and cutting height: a V-bit's cone, or a tapered ball
///    nose's (#679).
/// 7. **Grooves (S19).** For a Photo V-Carve (#646), every cutting move
///    that ends at or below the start plane ends inside the picture's
///    footprint, no deeper than the maximum depth below the start plane
///    and with the flanks engaged no deeper than the cone; every one that
///    moves across above the start plane is at the link height (the
///    start plane plus `stepover_retract_mm`, or no lower than the stock
///    top plus the entry clearance when the plane is only vouched for).
///
/// Panics with the offending move index on the first violation. An
/// Inlay's toolpath is held as its female's, on the stock; a male's run is
/// checked by [`assert_run_safe`], on its own board (#498).
pub fn assert_safe(toolpath: &Toolpath, project: &Project, op: &Operation) {
    assert_safe_on(toolpath, project, op, Board::Female);
}

/// [`assert_safe`] on `board`, `project` already that board's (the male
/// board's stock is its own, so resolving it again,
/// [`Project::on_male_board`], changes nothing).
fn assert_safe_on(toolpath: &Toolpath, project: &Project, op: &Operation, board: Board) {
    let tool = project
        .tools
        .iter()
        .find(|t| &t.id == op.tool())
        .expect("operation's tool is in the project");
    let thickness_mm = project.stock.thickness_mm.expect("stock has a thickness");
    // A Drill never cuts in XY, so it needs no cutting feed; with none set,
    // any XY cutting move fails the feed check.
    let feed_mm_min = match op {
        Operation::Drill(_) => tool.feed_mm_min.unwrap_or(f64::NAN),
        _ => tool.feed_mm_min.expect("tool has a feed"),
    };
    // #335: a last pass's inside arcs run as slow as `feed · a / (a + r)`.
    let level_floor_mm_min = match op {
        Operation::Profile(p) => p.last_pass.as_ref().map_or(feed_mm_min, |l| {
            feed_mm_min * l.stock_to_leave_mm / (l.stock_to_leave_mm + tool.diameter_mm / 2.0)
        }),
        _ => feed_mm_min,
    };
    assert_safe_within(
        toolpath,
        &Limits {
            safe_z_mm: thickness_mm + op.safe_z_mm(),
            stock_top_mm: thickness_mm,
            floor_z_mm: -op.through_cut_allowance_mm(),
            feed_mm_min,
            plunge_mm_min: tool.plunge_mm_min.expect("tool has a plunge rate"),
            level_floor_mm_min,
        },
    );
    match op {
        Operation::VCarve(carve) => assert_cone_in_material(toolpath, project, carve, tool),
        Operation::Inlay(inlay) => {
            assert_inlay_cone_in_material(toolpath, project, inlay, tool, board);
        }
        Operation::PhotoVCarve(photo) => assert_grooves_in_picture(toolpath, project, photo, tool),
        _ => {}
    }
}

/// S19 on the toolpath of Photo V-Carve `op` (check 7 of [`assert_safe`]),
/// its footprint, planes and link height re-derived from the project.
fn assert_grooves_in_picture(
    toolpath: &Toolpath,
    project: &Project,
    op: &PhotoVCarveOp,
    tool: &Tool,
) {
    let bitmap = project
        .bitmaps
        .iter()
        .find(|b| b.id == op.image)
        .expect("the Photo V-Carve's bitmap is in the project");
    let (min_x, min_y) = (bitmap.x_mm, bitmap.y_mm);
    let (max_x, max_y) = (min_x + bitmap.width_mm, min_y + bitmap.height_mm);
    let thickness_mm = project.stock.thickness_mm.expect("stock has a thickness");
    let plane = thickness_mm - op.start_depth_mm;
    let max_depth_mm = op
        .max_depth_mm
        .expect("the Photo V-Carve has a maximum depth");
    let cleared = op.start_depth_mm <= 0.0
        || dc_project::cleared_start_plane(project, &Operation::PhotoVCarve(op.clone()))
            .is_some_and(|p| p.is_at(op.start_depth_mm));
    let (engaged_from, link_z) = if cleared {
        (plane, plane + op.stepover_retract_mm)
    } else {
        (
            thickness_mm,
            (plane + op.stepover_retract_mm).max(thickness_mm + ENTRY_CLEARANCE_MM),
        )
    };
    let cone_mm = cutting_height_mm(tool).expect("the V-bit has a cone");
    let mut previous: Option<Point3> = None;
    for (i, mv) in toolpath.moves.iter().enumerate() {
        let from = previous;
        previous = Some(mv.to);
        if !mv.is_cut() {
            continue;
        }
        assert_eq!(
            mv.kind,
            MoveKind::Linear,
            "move {i} of a groove is an arc: {mv:?}"
        );
        let p = mv.to;
        let across = from.is_some_and(|f| f.xy().distance_to(p.xy()) > EPS_MM);
        if p.z <= plane + EPS_MM {
            assert!(
                p.x >= min_x - EPS_MM
                    && p.x <= max_x + EPS_MM
                    && p.y >= min_y - EPS_MM
                    && p.y <= max_y + EPS_MM,
                "move {i} leaves the picture (S19): {mv:?}"
            );
            assert!(
                p.z >= plane - max_depth_mm - EPS_MM,
                "move {i} is below the maximum depth (S19): {mv:?}"
            );
            assert!(
                engaged_from - p.z <= cone_mm + EPS_MM,
                "move {i} engages the flanks past the cone: {mv:?}"
            );
            assert!(
                !across || from.is_some_and(|f| f.z <= plane + EPS_MM),
                "move {i} cuts across from above the start plane (S19): {mv:?}"
            );
        } else if across {
            assert!(
                approx_eq(p.z, link_z, EPS_MM)
                    && from.is_some_and(|f| approx_eq(f.z, link_z, EPS_MM)),
                "move {i} crosses between grooves away from the link height {link_z} (S19): {mv:?}"
            );
        }
    }
}

/// [`assert_safe`] for one tool run of `op` (#406), on the run's board
/// (#498: a male Inlay's on its male board, `project`'s otherwise): its
/// own run with the operation's tool, the cone test included; a carve's
/// clearing run with its pass's end mill, whose rates it is held to, and
/// no cone test; and a male Inlay's cut-out (#443) the same with its end
/// mill, down to its
/// own through-cut allowance.
pub fn assert_run_safe(run: &ToolRun, project: &Project, op: &Operation) {
    // #498: a male Inlay's run is cut on its male board.
    let on_board;
    let project = match (run.board, op) {
        (Board::Male, Operation::Inlay(inlay)) => {
            on_board = project.on_male_board(inlay);
            &on_board
        }
        (Board::Male, _) => panic!("a male board run of an operation that is no Inlay: {op:?}"),
        (Board::Female, _) => project,
    };
    let (tool_id, floor_z_mm) = match &run.label {
        RunLabel::Main => {
            assert_safe_on(&run.toolpath, project, op, run.board);
            return;
        }
        RunLabel::Clearing(tool_id) | RunLabel::CleanUp(tool_id) => {
            (tool_id, -op.through_cut_allowance_mm())
        }
        // A male's relief rough or finish over its plug's face: held by
        // its own surface tests (carved-inlay addendum, slice 56).
        RunLabel::Surface(_) => return,
        // The flush-up's copies after a glue-up: held by their own
        // surface tests (slice 57); a glue-up cuts nothing.
        RunLabel::FlushUp(_) | RunLabel::GlueUp => return,
        // #443: a male Inlay's cut-out, through to its own allowance.
        RunLabel::CutOut(tool_id) => {
            let Operation::Inlay(InlayOp {
                cut_out: Some(cut_out),
                ..
            }) = op
            else {
                panic!("a cut-out run of an operation with no cut-out: {op:?}");
            };
            (tool_id, -cut_out.through_cut_allowance_mm)
        }
    };
    let tool = project
        .tools
        .iter()
        .find(|t| &t.id == tool_id)
        .expect("the run's tool is in the project");
    assert_eq!(&run.tool, tool_id, "a run cuts with its label's tool");
    let thickness_mm = project.stock.thickness_mm.expect("stock has a thickness");
    let feed_mm_min = tool.feed_mm_min.expect("tool has a feed");
    assert_safe_within(
        &run.toolpath,
        &Limits {
            safe_z_mm: thickness_mm + op.safe_z_mm(),
            stock_top_mm: thickness_mm,
            floor_z_mm,
            feed_mm_min,
            plunge_mm_min: tool.plunge_mm_min.expect("tool has a plunge rate"),
            level_floor_mm_min: feed_mm_min,
        },
    );
}

/// S17 on the toolpath (`docs/specs/phase-3/design.md`, "Test plan":
/// every emitted-motion test runs the cone test for V operations): the
/// carve's regions, start plane and engagement re-derived from the
/// project as the generator derives them, then
/// [`crate::vcarve::cone_in_material`] at the project's flatten
/// tolerance.
fn assert_cone_in_material(toolpath: &Toolpath, project: &Project, op: &VCarveOp, tool: &Tool) {
    let mut warnings = Vec::new();
    let targets = carve_regions(project, &op.id, &op.targets, &mut warnings)
        .expect("the carve's targets resolve");
    let (start_plane_z_mm, engaged_from_z_mm) =
        start_plane(project, op).expect("the carve's start plane resolves");
    let profile = tool
        .carve_profile()
        .unwrap_or_else(|| panic!("a V-Carve's tool is a V-bit or a tapered ball nose: {tool:?}"));
    let cone_mm = cutting_height_mm(tool).expect("the bit has a cutting height");
    if let Err(violation) = cone_in_material(
        toolpath,
        &targets.regions,
        start_plane_z_mm,
        engaged_from_z_mm,
        &profile,
        cone_mm,
        project.flatten_tolerance_mm,
    ) {
        panic!("the bit cuts outside its material (S17): {violation:?}");
    }
}

/// S17 on the toolpath of Inlay side `op` (#436): its regions, start plane
/// and engagement as [`crate::inlay`] derives them, then
/// [`crate::vcarve::cone_in_material`] at the project's flatten tolerance.
fn assert_inlay_cone_in_material(
    toolpath: &Toolpath,
    project: &Project,
    op: &InlayOp,
    tool: &Tool,
    board: Board,
) {
    let side = crate::inlay::side(project, op, board, &mut Vec::new())
        .expect("the inlay's board resolves");
    let profile = tool
        .carve_profile()
        .unwrap_or_else(|| panic!("an Inlay's tool is a V-bit: {tool:?}"));
    let cone_mm = cutting_height_mm(tool).expect("the V-bit has a cone");
    if let Err(violation) = cone_in_material(
        toolpath,
        &side.targets.regions,
        side.start_plane_z_mm,
        side.engaged_from_z_mm,
        &profile,
        cone_mm,
        project.flatten_tolerance_mm,
    ) {
        panic!("the V-bit cuts outside its inlay's material (S17): {violation:?}");
    }
}

/// The limits [`assert_safe_within`] checks a toolpath against, for tests
/// that build moves or cut blocks without a project.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// Absolute safe Z, mm.
    pub safe_z_mm: f64,
    /// The stock top, mm: a rapid in Z alone may end at or above it.
    pub stock_top_mm: f64,
    /// Lowest permitted move end, mm: stock bottom minus the through-cut
    /// allowance.
    pub floor_z_mm: f64,
    /// The tool's cutting feed, mm/min. `NaN` when the operation has none,
    /// which then rejects every XY cutting move.
    pub feed_mm_min: f64,
    /// The tool's plunge rate, mm/min.
    pub plunge_mm_min: f64,
    /// The least feed a level move that changes XY may carry, mm/min:
    /// the cutting feed, or with a Profile's last pass the feed its
    /// inside arcs may be lowered to, `feed · a / (a + r)` (#335).
    pub level_floor_mm_min: f64,
}

/// [`assert_safe`] with the limits given directly instead of read from a
/// project and operation. The checks are the same.
pub fn assert_safe_within(toolpath: &Toolpath, limits: &Limits) {
    let feed = limits.feed_mm_min;
    let plunge = limits.plunge_mm_min;
    let safe_z = limits.safe_z_mm;
    let floor_z = limits.floor_z_mm;
    let at_or_above = |z: f64, limit: f64| z >= limit - EPS_MM;

    let Some(first) = toolpath.moves.first() else {
        return;
    };
    assert!(
        first.is_rapid() && at_or_above(first.to.z, safe_z),
        "move 0 must be a rapid at safe Z {safe_z}: {first:?}"
    );

    let mut previous: Option<&Move> = None;
    for (i, mv) in toolpath.moves.iter().enumerate() {
        assert!(
            at_or_above(mv.to.z, floor_z),
            "move {i} goes below stock bottom − allowance ({floor_z}): {mv:?}"
        );
        let moves_xy = previous.is_some_and(|prev| prev.to.xy().distance_to(mv.to.xy()) > EPS_MM);
        match mv.kind {
            MoveKind::Rapid => {
                assert!(mv.feed_mm_min.is_none(), "rapid {i} carries a feed: {mv:?}");
                if let Some(prev) = previous {
                    assert!(
                        !moves_xy || at_or_above(prev.to.z, safe_z),
                        "rapid {i} moves in XY from below safe Z {safe_z}: {prev:?} -> {mv:?}"
                    );
                }
                if moves_xy || previous.is_none() {
                    assert!(
                        at_or_above(mv.to.z, safe_z),
                        "rapid {i} ends below safe Z {safe_z}: {mv:?}"
                    );
                } else if !at_or_above(mv.to.z, safe_z)
                    && !at_or_above(mv.to.z, limits.stock_top_mm)
                {
                    let cut_z = lowest_cut_through(
                        toolpath.moves.get(..i).unwrap_or_default(),
                        mv.to.xy(),
                        CLEARED_POINT_TOLERANCE_MM,
                    );
                    assert!(
                        cut_z.is_some_and(|z| at_or_above(mv.to.z, z)),
                        "rapid {i} descends into uncut material: ends at Z {} where the deepest cut is {cut_z:?}: {mv:?}",
                        mv.to.z
                    );
                }
            }
            MoveKind::Linear | MoveKind::ArcCw { .. } | MoveKind::ArcCcw { .. } => {
                let Some(f) = mv.feed_mm_min else {
                    panic!("cutting move {i} has no feed: {mv:?}");
                };
                assert!(f > 0.0, "cutting move {i} has non-positive feed: {mv:?}");
                let prev = previous.expect("a cutting move follows the first rapid");
                let descends = mv.to.z < prev.to.z - EPS_MM;
                let moves_xy = moves_xy || !matches!(mv.kind, MoveKind::Linear);
                if descends && !moves_xy {
                    assert!(
                        approx_eq(f, plunge, EPS_MM),
                        "plunge {i} feeds at {f}, not plunge {plunge}: {mv:?}"
                    );
                } else if descends && matches!(mv.kind, MoveKind::Linear) {
                    let (dx, dy) = (mv.to.x - prev.to.x, mv.to.y - prev.to.y);
                    let drop = prev.to.z - mv.to.z;
                    let length = (dx * dx + dy * dy + drop * drop).sqrt();
                    let limited = feed.min(plunge * length / drop);
                    assert!(
                        approx_eq(f, limited, EPS_MM * limited.max(1.0)),
                        "descending XY move {i} feeds at {f}, not the plunge-limited {limited} (feed {feed}, plunge {plunge}): {prev:?} -> {mv:?}"
                    );
                } else if moves_xy {
                    // #335: a last pass's inside arc, level, as slow as its
                    // floor.
                    let level_arc = !descends
                        && !matches!(mv.kind, MoveKind::Linear)
                        && f >= limits.level_floor_mm_min - EPS_MM
                        && f <= feed + EPS_MM;
                    assert!(
                        approx_eq(f, feed, EPS_MM) || level_arc,
                        "XY cutting move {i} feeds at {f}, not feed {feed}: {mv:?}"
                    );
                }
            }
            MoveKind::Dwell { seconds } => {
                assert!(mv.feed_mm_min.is_none(), "dwell {i} carries a feed: {mv:?}");
                assert!(seconds > 0.0, "dwell {i} waits {seconds} s: {mv:?}");
                let prev = previous.expect("a dwell follows a move");
                assert!(
                    !moves_xy && approx_eq(prev.to.z, mv.to.z, EPS_MM),
                    "dwell {i} is not where the tool is: {prev:?} -> {mv:?}"
                );
            }
        }
        previous = Some(mv);
    }

    if let Some(last) = toolpath.moves.last() {
        assert!(
            at_or_above(last.to.z, safe_z),
            "toolpath ends below safe Z {safe_z}: {last:?}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_geometry::Point3;
    use dc_project::test_support::sample_project;

    /// The sample project (6 mm stock, safe Z 11 absolute, feed 1000,
    /// plunge 300) and its profile operation.
    fn fixture() -> (Project, Operation) {
        let project = sample_project();
        let op = project
            .operations
            .first()
            .cloned()
            .expect("sample project has an operation");
        (project, op)
    }

    /// Rapid in, plunge to `z`, one cut, retract: safe when `z` ≥ 0.
    fn one_cut(z: f64) -> Vec<Move> {
        vec![
            Move::rapid(Point3::new(0.0, 0.0, 11.0)),
            Move::linear(Point3::new(0.0, 0.0, z), 300.0),
            Move::linear(Point3::new(10.0, 0.0, z), 1000.0),
            Move::rapid(Point3::new(10.0, 0.0, 11.0)),
        ]
    }

    fn check(moves: Vec<Move>) {
        let (project, op) = fixture();
        assert_safe(&Toolpath { moves }, &project, &op);
    }

    #[test]
    fn accepts_a_safe_cut() {
        check(one_cut(0.0));
    }

    #[test]
    #[should_panic(expected = "below stock bottom")]
    fn rejects_cut_below_bottom() {
        check(one_cut(-0.1));
    }

    #[test]
    #[should_panic(expected = "must be a rapid at safe Z")]
    fn rejects_first_move_below_safe_z() {
        let mut moves = one_cut(0.0);
        moves[0].to.z = 10.0;
        check(moves);
    }

    #[test]
    #[should_panic(expected = "moves in XY from below safe Z")]
    fn rejects_rapid_across_from_depth() {
        let mut moves = one_cut(0.0);
        moves[3].to.x = 20.0;
        check(moves);
    }

    #[test]
    #[should_panic(expected = "has no feed")]
    fn rejects_cut_without_feed() {
        let mut moves = one_cut(0.0);
        moves[2].feed_mm_min = None;
        check(moves);
    }

    #[test]
    #[should_panic(expected = "not plunge")]
    fn rejects_descent_at_cutting_feed() {
        let mut moves = one_cut(0.0);
        moves[1].feed_mm_min = Some(1000.0);
        check(moves);
    }

    /// Rapid in, plunge to `drop`, ramp down to 0 over 5 mm of X, cut,
    /// retract.
    fn ramp_cut_by(drop: f64, ramp_feed: f64) -> Vec<Move> {
        vec![
            Move::rapid(Point3::new(0.0, 0.0, 11.0)),
            Move::linear(Point3::new(0.0, 0.0, drop), 300.0),
            Move::linear(Point3::new(5.0, 0.0, 0.0), ramp_feed),
            Move::linear(Point3::new(10.0, 0.0, 0.0), 1000.0),
            Move::rapid(Point3::new(10.0, 0.0, 11.0)),
        ]
    }

    /// A 1 mm drop over 5 mm: at feed 1000 the vertical rate is 196 mm/min,
    /// under the 300 plunge, so the ramp runs at the cutting feed.
    fn ramp_cut(ramp_feed: f64) -> Vec<Move> {
        ramp_cut_by(1.0, ramp_feed)
    }

    #[test]
    fn accepts_ramp_down_at_cutting_feed() {
        check(ramp_cut(1000.0));
    }

    /// S10's feed scale: a 2 mm drop over 5 mm at feed 1000 would descend
    /// at 371 mm/min, faster than the 300 plunge; scaled to
    /// `300 × length / drop` it is a feed derived from the tool.
    #[test]
    fn accepts_steep_ramp_at_plunge_limited_feed() {
        let length = (25.0_f64 + 4.0).sqrt();
        check(ramp_cut_by(2.0, 300.0 * length / 2.0));
    }

    /// Any other feed on a descending XY move is invented.
    #[test]
    #[should_panic(expected = "not the plunge-limited")]
    fn rejects_steep_ramp_at_an_invented_feed() {
        check(ramp_cut_by(2.0, 500.0));
    }

    #[test]
    #[should_panic(expected = "not the plunge-limited")]
    fn rejects_ramp_down_at_plunge_rate() {
        check(ramp_cut(300.0));
    }

    /// S10 (#157): the steep ramp at the cutting feed would descend at 371
    /// mm/min, past the 300 plunge, whatever made it: an entry or a tab's
    /// down slope.
    #[test]
    #[should_panic(expected = "not the plunge-limited")]
    fn rejects_steep_ramp_at_cutting_feed() {
        check(ramp_cut_by(2.0, 1000.0));
    }

    #[test]
    #[should_panic(expected = "carries a feed")]
    fn rejects_rapid_with_feed() {
        let mut moves = one_cut(0.0);
        moves[3].feed_mm_min = Some(1000.0);
        check(moves);
    }

    #[test]
    #[should_panic(expected = "ends below safe Z")]
    fn rejects_ending_in_the_stock() {
        let mut moves = one_cut(0.0);
        moves.pop();
        check(moves);
    }

    /// Rapid in, rapid down to 1 mm above the 6 mm stock, peck to 2, rapid
    /// up to the retract height, rapid back down to `reentry_z`, peck to
    /// 0, retract: a drill's moves (S15).
    fn peck_cycle(reentry_z: f64) -> Vec<Move> {
        vec![
            Move::rapid(Point3::new(0.0, 0.0, 11.0)),
            Move::rapid(Point3::new(0.0, 0.0, 7.0)),
            Move::linear(Point3::new(0.0, 0.0, 2.0), 300.0),
            Move::rapid(Point3::new(0.0, 0.0, 7.0)),
            Move::rapid(Point3::new(0.0, 0.0, reentry_z)),
            Move::linear(Point3::new(0.0, 0.0, 0.0), 300.0),
            Move::rapid(Point3::new(0.0, 0.0, 11.0)),
        ]
    }

    /// S15: a rapid in Z alone may end above the stock, or inside the air
    /// a cut has already opened at that XY.
    #[test]
    fn z_only_rapid_into_cut_air_is_accepted() {
        check(peck_cycle(2.5));
        check(peck_cycle(2.0));
    }

    /// S15: below the deepest cut at that XY is uncut material.
    #[test]
    #[should_panic(expected = "descends into uncut material")]
    fn z_only_rapid_below_cut_depth_is_rejected() {
        check(peck_cycle(1.5));
    }

    /// A cut at another XY does not open this hole.
    #[test]
    #[should_panic(expected = "descends into uncut material")]
    fn cut_elsewhere_does_not_open_this_hole() {
        let moves = vec![
            Move::rapid(Point3::new(10.0, 0.0, 11.0)),
            Move::rapid(Point3::new(10.0, 0.0, 7.0)),
            Move::linear(Point3::new(10.0, 0.0, 2.0), 300.0),
            Move::rapid(Point3::new(10.0, 0.0, 11.0)),
            Move::rapid(Point3::new(0.0, 0.0, 11.0)),
            Move::rapid(Point3::new(0.0, 0.0, 7.0)),
            Move::rapid(Point3::new(0.0, 0.0, 2.5)),
            Move::linear(Point3::new(0.0, 0.0, 0.0), 300.0),
            Move::rapid(Point3::new(0.0, 0.0, 11.0)),
        ];
        check(moves);
    }

    #[test]
    fn dwell_at_the_tool_position_is_accepted() {
        let mut moves = one_cut(0.0);
        moves.insert(3, Move::dwell(Point3::new(10.0, 0.0, 0.0), 0.5));
        check(moves);
    }

    #[test]
    #[should_panic(expected = "not where the tool is")]
    fn dwell_away_from_the_tool_is_rejected() {
        let mut moves = one_cut(0.0);
        moves.insert(3, Move::dwell(Point3::new(10.0, 0.0, 1.0), 0.5));
        check(moves);
    }
}
