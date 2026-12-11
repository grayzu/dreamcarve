// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The Simulate step of a two-sided project, without a window
//! (two-sided functional spec, capability 166, acceptance 203 and 207;
//! `docs/specs/phase-7/two-sided-design.md`, "The stock from both
//! faces", "The renderer" and "Test plan → The window, simulate (slice
//! 32)"): a field a face in the job, one clock over the two sides'
//! playbacks with the turn between them, the side the clock is in, the
//! bottom face as the renderer is given it, and the panel's rows and
//! result a side. A project with one side is built and played as it
//! was.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_project::Depth;
use std::sync::Arc;

use dc_app::Command;
use dc_app::sim::{self, Built, Reached, SimResult, Speed, Transport, Underside, View3};
use dc_app::steps::{self, Session, Step};
use dc_app::test_support::Harness;
use dc_geometry::{Point, Point3};
use dc_job::EstimateConfig;
use dc_job::sim::{
    CellRect, CellSpec, Grid, Heightfield, OPEN_MM, Outcome, Quality, Solid, Timeline, build,
    compare,
};
use dc_job::simulate::{design_on, plan};
use dc_project::{Board, Face, Flip, Operation, OperationId, Sides, Turn};

use common::plaque;

const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];

fn op(id: &str) -> OperationId {
    OperationId::new(id)
}

/// The plaque cut from both faces, generated, at Draft: its *Square
/// recess* Pocket (`op2`) and its *Screw holes* Bore (`op3`) on the
/// bottom side, the rest on the top. The file lists `op3`, `op5`,
/// `op1`, `op2`, `op4`, so the cut order is `op5`, `op1`, `op4`, the
/// turn, `op3`, `op2`.
fn two_sided_plaque(flip: Flip) -> Harness {
    let mut harness = Harness::from_project(plaque());
    harness.run(Command::SetSides(Sides::Two { flip })).unwrap();
    for id in ["op2", "op3"] {
        harness
            .run(Command::MoveOperationToSide {
                id: op(id),
                side: Face::Bottom,
            })
            .unwrap();
    }
    harness.app.prefs_mut().sim.quality = Quality::Draft;
    harness.generate();
    harness
}

/// Runs the job the app hands out, as the shell's thread does, and hands
/// the result back.
fn simulate(harness: &mut Harness) -> Arc<Built> {
    let (job, runs) = harness.app.next_sim_job().expect("a job is due");
    let result = sim::execute(
        harness.app.project(),
        &runs,
        &job,
        &EstimateConfig::default(),
        &mut |_| true,
    );
    assert!(
        matches!(result, SimResult::Built(_)),
        "a two-sided project is simulated: {result:?}"
    );
    assert!(harness.app.accept_sim(result));
    Arc::clone(harness.app.sim_built().expect("a simulation"))
}

/// Frames until the transport asks for no more.
fn settle(transport: &mut Transport) {
    let mut frames = 0;
    while transport.frame(0.1) {
        frames += 1;
        assert!(frames < 100_000, "the transport settles");
    }
}

/// The two faces as the transport shows them.
fn faces(transport: &Transport) -> (Heightfield, Heightfield) {
    (
        transport.field().clone(),
        transport.under().expect("two faces").clone(),
    )
}

/// Whether two fields are the same stock to within a move played in
/// parts: every height within 10⁻⁹ mm, every cell cut by the same run.
fn near(a: &Heightfield, b: &Heightfield) -> bool {
    a.owners() == b.owners()
        && a.heights()
            .iter()
            .zip(b.heights())
            .all(|(a, b)| (a - b).abs() <= 1e-9)
}

/// The job holds a field a face. The top's is the stock's own, cut by
/// the top side's runs in project space; the bottom's is cut by the
/// bottom side's runs as they are, in the bottom's frame; each is the
/// field the engine builds of that side's runs alone, with its own
/// facts, design and comparison; and the turn and what only both faces
/// say are with the bottom. Nothing refuses. A change to one side cuts
/// that side's runs again and takes the other's from the last build.
#[test]
fn a_two_sided_job_holds_a_field_a_face() {
    for flip in FLIPS {
        let mut harness = two_sided_plaque(flip);
        let built = simulate(&mut harness);
        let project = harness.app.project().clone();
        let under = built.bottom.as_ref().expect("a bottom face");
        let ids = |runs: &[dc_job::simulate::PlannedRun]| -> Vec<String> {
            runs.iter().map(|run| run.op.to_string()).collect()
        };
        assert_eq!(ids(&built.plan.runs), ["op5", "op1", "op4"], "{flip:?}");
        assert_eq!(ids(&under.plan.runs), ["op3", "op2"], "{flip:?}");
        assert_eq!(built.plan.turn, None, "a face's plan has no turn");
        assert_eq!(under.plan.turn, None);
        assert_eq!(built.turn_run(), Some(3));
        assert_eq!(built.runs.len(), 3);
        assert_eq!(under.runs.len(), 2);
        assert_eq!(built.runs_cut, 5);
        assert_eq!(under.turn, Turn::of(&project).unwrap());

        // Each face is the engine's own build of its side's runs.
        let generated = harness.app.generation().current_runs().unwrap();
        let whole = plan(&project, &generated, &EstimateConfig::default()).unwrap();
        let board = whole.board(Board::Female).unwrap();
        assert_eq!(board.turn, Some(3));
        let grid = *built.finished.grid();
        for (face, field) in [
            (Face::Top, &built.finished),
            (Face::Bottom, &under.finished),
        ] {
            let stock = Heightfield::uncut(grid, board.thickness_mm).unwrap();
            let Outcome::Finished(direct) = build(
                stock,
                &board.face_runs(face),
                0,
                &mut |_, _| {},
                &mut |_| true,
            )
            .unwrap() else {
                panic!("not told to stop");
            };
            assert!(direct == **field, "{flip:?} {face:?}");
            assert!(field.heights().iter().any(|z| *z < board.thickness_mm));
        }
        assert_eq!(*under.finished.grid(), grid);
        let solid = Solid::new(&built.finished, &under.finished, &under.turn).unwrap();
        assert_eq!(under.solid, solid.facts());
        // The cut-out goes through from the top: the stock is open.
        assert!(under.solid.open_mm2 > 100.0, "{:?}", under.solid);
        // Each face against its own design.
        let settings = harness.app.sim_settings();
        for (face, design, comparison, field) in [
            (Face::Top, &built.design, &built.comparison, &built.finished),
            (
                Face::Bottom,
                &under.design,
                &under.comparison,
                &under.finished,
            ),
        ] {
            let asked = design_on(&project, board, &generated, grid, face);
            assert!(**design == asked, "{flip:?} {face:?}");
            let found = compare(field, &asked, settings.uncut_mm, settings.gouges_mm);
            assert!(**comparison == found, "{flip:?} {face:?}");
        }

        // The bottom's Bore off: the top is taken whole from the last
        // build, and so is the bottom's first run.
        harness
            .run(Command::SetOperationEnabled {
                id: op("op2"),
                enabled: false,
            })
            .unwrap();
        harness.generate();
        let again = simulate(&mut harness);
        assert_eq!(again.runs_cut, 0, "{flip:?}");
        assert!(Arc::ptr_eq(&again.finished, &built.finished) || again.finished == built.finished);
        assert_eq!(ids(&again.bottom.as_ref().unwrap().plan.runs), ["op3"]);
        // The top's first run off: the top's two others are cut again,
        // and nothing of the bottom.
        harness
            .run(Command::SetOperationEnabled {
                id: op("op5"),
                enabled: false,
            })
            .unwrap();
        harness.generate();
        let third = simulate(&mut harness);
        assert_eq!(third.runs_cut, 2, "{flip:?}");
        assert!(third.bottom.as_ref().unwrap().finished == again.bottom.as_ref().unwrap().finished);
    }
}

/// A project with one side is built and played as it was: no bottom
/// face, no turn, one playback under the transport, and the clock's
/// side is never said.
#[test]
fn a_one_sided_job_is_built_and_played_as_before() {
    let mut harness = Harness::from_project(plaque());
    harness.app.prefs_mut().sim.quality = Quality::Draft;
    harness.generate();
    let built = simulate(&mut harness);
    assert!(built.bottom.is_none());
    assert_eq!(built.turn_run(), None);
    assert_eq!(built.plan.runs.len(), 5);
    let mut transport = built.transport(Speed::X1);
    let alone = Transport::new(built.playback(), Speed::X1);
    assert_eq!(transport.turn_s(), None);
    assert!(transport.under().is_none());
    assert!(transport.total_s().to_bits() == alone.total_s().to_bits());
    assert!(transport.total_s().to_bits() == Timeline::of(&built.runs).total_s().to_bits());
    assert_eq!(transport.side(), None);
    assert!(!transport.at_turn());
    assert!(transport.field() == &*built.finished);
    // Played through, it never stops before its end.
    transport.set_speed(Speed::X500);
    transport.play();
    let mut stops = 0;
    let mut frames = 0;
    loop {
        frames += 1;
        assert!(frames < 100_000);
        if !transport.frame(0.1) {
            stops += 1;
            if transport.is_finished() {
                break;
            }
            transport.play();
        }
        assert_eq!(transport.side(), None);
    }
    assert_eq!(stops, 1);
    assert!(transport.field() == &*built.finished);
    let rows = sim::rows(
        harness.app.project(),
        harness.app.strings(),
        &built,
        f64::INFINITY,
    );
    assert!(rows.turn.is_none());
    assert_eq!(rows.rows.len(), 5);
    assert!(sim::solid_lines(harness.app.project(), &built).is_empty());
}

/// One clock over the two sides: its length is the top's and the
/// bottom's together, the turn is at the top's length, and the job
/// opens at its end, both faces finished. Before the turn the bottom is
/// uncut; from it on the top is finished. The stock at any time is the
/// same whether the clock was played to it or put there, from before or
/// from after, for both flips.
#[test]
fn the_clock_is_the_top_then_the_bottom_and_a_seek_is_a_play() {
    for flip in FLIPS {
        let mut harness = two_sided_plaque(flip);
        let built = simulate(&mut harness);
        let under = built.bottom.as_ref().unwrap();
        let (top_s, bottom_s) = (
            Timeline::of(&built.runs).total_s(),
            Timeline::of(&under.runs).total_s(),
        );
        assert!(top_s > 10.0 && bottom_s > 10.0, "{top_s} and {bottom_s}");
        let transport = built.transport(Speed::X25);
        assert_eq!(transport.total_s().to_bits(), (top_s + bottom_s).to_bits());
        assert_eq!(transport.turn_s().map(f64::to_bits), Some(top_s.to_bits()));
        assert_eq!(transport.runs(), 5);
        assert_eq!(transport.time_s().to_bits(), (top_s + bottom_s).to_bits());
        assert!(transport.is_finished());
        assert!(transport.field() == &*built.finished);
        assert!(transport.under().unwrap() == &*under.finished);
        // A run's span is on the one clock: the bottom's after the turn.
        assert_eq!(
            transport.run_span_s(0).unwrap().0.to_bits(),
            0.0_f64.to_bits()
        );
        assert_eq!(
            transport.run_span_s(2).unwrap().1.to_bits(),
            top_s.to_bits()
        );
        assert_eq!(
            transport.run_span_s(3).unwrap().0.to_bits(),
            top_s.to_bits()
        );
        let last = transport.run_span_s(4).unwrap().1;
        assert!((last - (top_s + bottom_s)).abs() < 1e-9);
        assert_eq!(transport.run_span_s(5), None);

        let grid = *built.finished.grid();
        let uncut = Heightfield::uncut(grid, built.finished.top_z_mm()).unwrap();
        // Played from the start, stopped at whatever each stretch of
        // frames reaches; then the same time asked of a transport at
        // the job's end, and of one at its start.
        let mut played = built.transport(Speed::X25);
        played.play();
        assert!(played.frame(0.0), "back to the start");
        assert!(played.field() == &uncut && played.under().unwrap() == &uncut);
        let mut stops = Vec::new();
        for share in [0.2_f64, 0.6, 1.0, 1.3, 1.9] {
            let until_s = top_s * share.min(1.0) + bottom_s * (share - 1.0).max(0.0);
            let mut frames = 0;
            while played.time_s() < until_s {
                frames += 1;
                assert!(frames < 100_000, "{flip:?}: playing reaches {until_s}");
                if !played.frame(0.05) {
                    // The turn, or the end.
                    if played.is_finished() {
                        break;
                    }
                    assert!(played.at_turn(), "{flip:?}: stopped at {}", played.time_s());
                    if until_s <= top_s {
                        break;
                    }
                    played.play();
                }
            }
            let at_s = played.time_s();
            stops.push(at_s);
            let (top, bottom) = faces(&played);
            if at_s <= top_s {
                assert!(bottom == uncut, "{flip:?}: the bottom is uncut at {at_s}");
            }
            if at_s >= top_s {
                assert!(
                    top == *built.finished,
                    "{flip:?}: the top is whole at {at_s}"
                );
            }
            for from_end in [true, false] {
                let mut sought = built.transport(Speed::X1);
                if !from_end {
                    sought.scrub(0.0);
                    settle(&mut sought);
                    assert!(sought.field() == &uncut);
                }
                sought.scrub(at_s);
                assert_eq!(sought.shown_s().to_bits(), at_s.to_bits());
                settle(&mut sought);
                assert!((sought.time_s() - at_s).abs() <= 1e-9, "{flip:?} {at_s}");
                let (sought_top, sought_bottom) = faces(&sought);
                assert!(
                    near(&sought_top, &top) && near(&sought_bottom, &bottom),
                    "{flip:?}: a seek to {at_s} from the {} is the stock played to it",
                    if from_end { "end" } else { "start" }
                );
            }
        }
        // The stretches stopped in the top, at the turn, in the bottom.
        assert!(stops[0] > 0.0 && stops[1] > stops[0] && stops[1] < top_s);
        assert_eq!(stops[2].to_bits(), top_s.to_bits(), "{flip:?}: the turn");
        assert!(stops[3] > top_s && stops[4] > stops[3]);
    }
}

/// Playing stops once at the turn, on the marker: the top finished to
/// the bit, the bottom uncut, the clock at the turn. Play goes on from
/// there through the bottom to the end, which is the build's, field for
/// field (acceptance 203), with no other stop. Played again from the
/// end, it starts from uncut stock and stops at the turn once more.
/// A top side that cuts nothing has no stretch before its turn to stop
/// after.
#[test]
fn playing_stops_once_at_the_turn() {
    for flip in FLIPS {
        let mut harness = two_sided_plaque(flip);
        let built = simulate(&mut harness);
        let under = built.bottom.as_ref().unwrap();
        let uncut = Heightfield::uncut(*built.finished.grid(), built.finished.top_z_mm()).unwrap();
        let mut transport = built.transport(Speed::X500);
        let turn_s = transport.turn_s().unwrap();
        for round in 0..2 {
            assert!(!transport.at_turn());
            transport.play();
            let mut frames = 0;
            while transport.frame(0.1) {
                frames += 1;
                assert!(frames < 100_000);
                assert!(
                    transport.time_s() <= turn_s,
                    "{flip:?}: it stops at the turn"
                );
            }
            assert!(!transport.playing(), "{flip:?}, round {round}");
            assert!(transport.at_turn());
            assert!(!transport.is_finished());
            assert_eq!(transport.time_s().to_bits(), turn_s.to_bits());
            assert_eq!(transport.shown_s().to_bits(), turn_s.to_bits());
            assert!(transport.field() == &*built.finished);
            assert!(transport.under().unwrap() == &uncut);
            assert!(
                transport.pose().is_none(),
                "no tool is in the stock at the turn"
            );
            // Paused there, nothing moves.
            assert!(!transport.frame(0.1));
            assert!(transport.at_turn());

            transport.play();
            let mut frames = 0;
            while transport.frame(0.1) {
                frames += 1;
                assert!(frames < 100_000);
                assert!(transport.playing());
                assert!(transport.time_s() > turn_s);
                assert!(transport.field() == &*built.finished, "the top stays whole");
                if !transport.is_finished() {
                    // The tool is the bottom's, on a run after the turn.
                    let pose = transport.pose().expect("a tool in the bottom");
                    assert_eq!(transport.pose_face(), Face::Bottom);
                    assert!(pose.run >= 3, "{pose:?}");
                }
            }
            assert!(transport.is_finished(), "{flip:?}, round {round}");
            assert!(!transport.at_turn());
            assert!(transport.field() == &*built.finished);
            assert!(transport.under().unwrap() == &*under.finished);
        }

        // Only the bottom is cut: there is nothing to stop after.
        for id in ["op5", "op1", "op4"] {
            harness
                .run(Command::SetOperationEnabled {
                    id: op(id),
                    enabled: false,
                })
                .unwrap();
        }
        harness.generate();
        let bottom_only = simulate(&mut harness);
        assert_eq!(bottom_only.turn_run(), Some(0));
        let mut transport = bottom_only.transport(Speed::X500);
        assert_eq!(transport.turn_s(), Some(0.0));
        transport.play();
        let mut frames = 0;
        while transport.frame(0.1) {
            frames += 1;
            assert!(frames < 100_000);
        }
        assert!(
            transport.is_finished(),
            "{flip:?}: it plays straight through"
        );
    }
}

/// Scrubbing back across the turn restores the top-only state exactly:
/// from anywhere in the bottom's part, a place before the turn shows
/// the bottom face uncut to the bit, with no cell cut by any run, and
/// the top as a seek straight to that place leaves it; the turn itself
/// shows the top finished and the bottom uncut. So do a row's click and
/// a step back across it.
#[test]
fn scrubbing_back_across_the_turn_restores_the_top_alone() {
    for flip in FLIPS {
        let mut harness = two_sided_plaque(flip);
        let built = simulate(&mut harness);
        let under = built.bottom.as_ref().unwrap();
        let uncut = Heightfield::uncut(*built.finished.grid(), built.finished.top_z_mm()).unwrap();
        let mut transport = built.transport(Speed::X1);
        let (turn_s, total_s) = (transport.turn_s().unwrap(), transport.total_s());
        let in_bottom = turn_s + (total_s - turn_s) * 0.6;
        transport.scrub(in_bottom);
        settle(&mut transport);
        assert!(transport.under().unwrap() != &uncut);
        assert!(transport.under().unwrap() != &*under.finished);
        assert!(transport.field() == &*built.finished);

        let in_top = turn_s * 0.4;
        transport.scrub(in_top);
        settle(&mut transport);
        assert!((transport.time_s() - in_top).abs() <= 1e-9);
        assert!(
            transport.under().unwrap() == &uncut,
            "{flip:?}: uncut to the bit"
        );
        assert!(
            transport.take_under_dirty().is_some(),
            "the bottom is sent again"
        );
        let mut straight = built.transport(Speed::X1);
        straight.scrub(0.0);
        settle(&mut straight);
        straight.scrub(in_top);
        settle(&mut straight);
        assert!(near(transport.field(), straight.field()), "{flip:?}");
        assert!(transport.field() != &*built.finished);
        assert_eq!(transport.pose_face(), Face::Top);

        // Back into the bottom, then to the turn itself.
        transport.scrub(in_bottom);
        settle(&mut transport);
        transport.scrub(turn_s);
        settle(&mut transport);
        assert!(transport.at_turn());
        assert!(transport.field() == &*built.finished);
        assert!(transport.under().unwrap() == &uncut);

        // A row of the top, clicked from the bottom's part.
        transport.scrub(in_bottom);
        settle(&mut transport);
        transport.to_run_end(1);
        assert!(transport.under().unwrap() == &uncut);
        let (_, end_s) = transport.run_span_s(1).unwrap();
        assert!((transport.time_s() - end_s).abs() <= 1e-9);
        // A row of the bottom: the top whole, the bottom as its first
        // run leaves it.
        transport.to_run_end(3);
        assert!(transport.field() == &*built.finished);
        assert!(transport.under().unwrap() == &**under.checkpoints.get(1).unwrap());
        // The top's last row is the turn.
        transport.to_run_end(2);
        assert!(transport.at_turn());

        // Steps: on from the turn into the bottom, far enough for a
        // move to reach the stock, back to the turn, and back again
        // into the top.
        transport.step_moves(40);
        assert!(transport.time_s() > turn_s);
        assert!(transport.under().unwrap() != &uncut);
        transport.step_moves(-40);
        assert!(transport.at_turn());
        assert!(transport.under().unwrap() == &uncut);
        assert!(transport.field() == &*built.finished);
        transport.step_moves(-40);
        assert!(transport.time_s() < turn_s);
        assert!(transport.field() != &*built.finished);
        assert!(transport.under().unwrap() == &uncut);
    }
}

/// The side switch and the timeline agree. The clock says which side
/// it is in: the top before the turn, the bottom after it, and neither
/// at the turn and at the job's end, moments that are both sides'. The
/// switch is told the clock's side when it has one. A press of the
/// switch moves the clock only out of the other side's part: Top shows
/// the stock as the top side leaves it, the turn; Bottom shows it as
/// the bottom side leaves it, the end.
#[test]
fn the_side_and_the_clock_agree() {
    let mut harness = two_sided_plaque(Flip::LeftToRight);
    let built = simulate(&mut harness);
    let mut transport = built.transport(Speed::X1);
    let (turn_s, total_s) = (transport.turn_s().unwrap(), transport.total_s());
    let at = |transport: &mut Transport, t_s: f64| {
        transport.scrub(t_s);
        // The side is the place asked for, before it is reached.
        let asked = transport.side();
        settle(transport);
        assert_eq!(transport.side(), asked);
        asked
    };
    assert_eq!(transport.side(), None, "the end is both sides'");
    assert_eq!(at(&mut transport, 0.0), Some(Face::Top));
    assert_eq!(at(&mut transport, turn_s * 0.5), Some(Face::Top));
    assert_eq!(at(&mut transport, turn_s), None, "the turn is both sides'");
    let in_bottom = turn_s + (total_s - turn_s) * 0.5;
    assert_eq!(at(&mut transport, in_bottom), Some(Face::Bottom));
    assert_eq!(at(&mut transport, total_s), None);

    // Top, pressed with the clock in the bottom's part or at the end.
    for from_s in [in_bottom, total_s] {
        at(&mut transport, from_s);
        transport.show_side(Face::Top);
        settle(&mut transport);
        assert!(transport.at_turn(), "from {from_s}");
        assert!(!transport.playing());
    }
    // Bottom, at the turn: the clock stays.
    transport.show_side(Face::Bottom);
    settle(&mut transport);
    assert!(transport.at_turn());
    // Bottom, with the clock in the top's part.
    at(&mut transport, turn_s * 0.5);
    transport.show_side(Face::Bottom);
    settle(&mut transport);
    assert!(transport.is_finished());
    // A press of the side the clock is in moves nothing.
    at(&mut transport, turn_s * 0.5);
    transport.show_side(Face::Top);
    settle(&mut transport);
    assert!((transport.time_s() - turn_s * 0.5).abs() <= 1e-9);
    at(&mut transport, in_bottom);
    transport.show_side(Face::Bottom);
    settle(&mut transport);
    assert!((transport.time_s() - in_bottom).abs() <= 1e-9);
}

/// The renderer's inputs for the stock's underside (S30): for each cell
/// of the top face, the height, the run and the check's flag of the
/// bottom face's cell that holds `Turn::point` of its centre, the
/// height as project Z. No mirror is written for it: the cell is
/// `Solid::under`'s. Made whole, or brought up to date from the cells
/// the playback changed, it is the same. An open cell is open in it:
/// its underside is at its top or above.
#[test]
fn the_underside_is_the_bottom_face_at_the_turned_cells() {
    for flip in FLIPS {
        let mut harness = two_sided_plaque(flip);
        let built = simulate(&mut harness);
        let under = built.bottom.as_ref().unwrap();
        let thickness_mm = built.finished.top_z_mm();
        let grid = *built.finished.grid();
        let seen = Underside::of(&grid, &under.finished, &under.turn);
        let solid = Solid::new(&built.finished, &under.finished, &under.turn).unwrap();
        let flags = seen.flags(&under.comparison.flags);
        let (mut cut, mut open) = (0, 0);
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                let k = grid.index(i, j).unwrap();
                let turned = under
                    .finished
                    .grid()
                    .cell_at(under.turn.point(grid.centre(i, j)))
                    .filter(|_| grid.on_board(i, j));
                assert_eq!(seen.under(i, j), turned);
                assert_eq!(seen.under(i, j), solid.under(i, j));
                let Some((ui, uj)) = turned else {
                    assert_eq!(seen.z_mm()[k].to_bits(), 0.0_f64.to_bits());
                    continue;
                };
                let below = under.finished.z_mm(ui, uj).unwrap();
                assert_eq!(seen.z_mm()[k].to_bits(), (thickness_mm - below).to_bits());
                assert_eq!(
                    Some(seen.owners()[k]),
                    under.finished.cut_by(ui, uj).or(Some(u16::MAX))
                );
                let bk = under.finished.grid().index(ui, uj).unwrap();
                assert_eq!(flags[k], under.comparison.flags[bk]);
                cut += usize::from(below < thickness_mm);
                if solid.is_open(i, j) {
                    open += 1;
                    assert!(built.finished.z_mm(i, j).unwrap() - seen.z_mm()[k] < OPEN_MM);
                }
            }
        }
        assert!(cut > 100 && open > 100, "{flip:?}: {cut} cut, {open} open");

        // Followed through the playback's changed cells.
        let mut transport = built.transport(Speed::X1);
        transport.scrub(transport.turn_s().unwrap());
        settle(&mut transport);
        let _ = transport.take_under_dirty();
        let mut followed = Underside::of(&grid, transport.under().unwrap(), &under.turn);
        assert!(
            followed
                .z_mm()
                .iter()
                .all(|z| z.to_bits() == 0.0_f64.to_bits())
        );
        let total_s = transport.total_s();
        let mut sent = CellRect {
            i0: u32::MAX,
            i1: 0,
            j0: u32::MAX,
            j1: 0,
        };
        for share in [0.3, 0.7, 1.0] {
            let turn_s = transport.turn_s().unwrap();
            transport.scrub(turn_s + (total_s - turn_s) * share);
            settle(&mut transport);
            let changed = transport.take_under_dirty().expect("the bottom was cut");
            let wrote = followed.update(transport.under().unwrap(), changed);
            sent = sent.union(wrote);
            let whole = Underside::of(&grid, transport.under().unwrap(), &under.turn);
            assert!(followed == whole, "{flip:?}: at {share} of the bottom");
        }
        assert!(followed == seen);
        // What was sent is where the bottom's cuts are in project
        // space, not the whole board.
        assert!(sent.len() < grid.len(), "{flip:?}: {sent:?}");
    }
    // A board of part cells: still `Solid::under`'s cells.
    let grid = Grid::of(100.3, 60.2, CellSpec::CellMm(0.7)).unwrap();
    let field = Heightfield::uncut(grid, 18.0).unwrap();
    let mut project = plaque();
    project.stock.width_mm = 100.3;
    project.stock.height_mm = 60.2;
    project.stock.thickness_mm = Some(18.0);
    for flip in FLIPS {
        project.stock.sides = Sides::Two { flip };
        let turn = Turn::of(&project).unwrap();
        let seen = Underside::of(&grid, &field, &turn);
        let solid = Solid::new(&field, &field, &turn).unwrap();
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                assert_eq!(seen.under(i, j), solid.under(i, j), "{flip:?}");
            }
        }
    }
}

/// The Bottom view is a preset: it looks straight up at the underside,
/// laid out as the stock would be seen lying turned over by the
/// project's flip. Left to right: +Y up the screen and +X to the left.
/// Front to back: +X to the right and +Y down.
#[test]
fn the_bottom_view_looks_up_at_the_stock_as_it_lies_turned_over() {
    let bounds = sim::Box3 {
        min: Point3::new(0.0, 0.0, 0.0),
        max: Point3::new(120.0, 80.0, 18.0),
    };
    for (flip, x_right, y_down) in [
        (Flip::LeftToRight, false, false),
        (Flip::FrontToBack, true, true),
    ] {
        let mut camera = sim::OrbitCamera::framing(bounds, (800.0, 600.0));
        camera.preset(View3::Bottom(flip));
        camera.fit(bounds);
        assert_eq!(camera.view(), Some(View3::Bottom(flip)));
        assert!(camera.eye().z < 0.0, "{flip:?}: the eye is under the bed");
        let px = |x: f64, y: f64| camera.to_screen(Point3::new(x, y, 0.0)).unwrap();
        let (origin, along_x, along_y) = (px(10.0, 10.0), px(110.0, 10.0), px(10.0, 70.0));
        assert_eq!(along_x.0 > origin.0, x_right, "{flip:?}: +X");
        assert!((along_x.1 - origin.1).abs() < 1e-6);
        assert_eq!(along_y.1 > origin.1, y_down, "{flip:?}: +Y");
        assert!((along_y.0 - origin.0).abs() < 1e-6);
        // The stock is framed.
        for corner in [px(0.0, 0.0), px(120.0, 80.0)] {
            assert!(corner.0 > 0.0 && corner.0 < 800.0 && corner.1 > 0.0 && corner.1 < 600.0);
        }
    }
    // The other views are what they were.
    let mut camera = sim::OrbitCamera::framing(bounds, (800.0, 600.0));
    assert_eq!(camera.view(), Some(View3::Home));
    camera.preset(View3::Top);
    assert_eq!(camera.view(), Some(View3::Top));
    let _ = Point::new(0.0, 0.0);
}

/// The panel's rows: the top side's operations in cut order, the turn
/// with the instruction the programs carry, then the bottom side's. A
/// row's runs are its places on the one clock, and the rows follow it
/// through the turn. The summary counts both sides' operations and
/// their time.
#[test]
fn the_rows_have_the_turn_between_the_sides() {
    let mut harness = two_sided_plaque(Flip::LeftToRight);
    let built = simulate(&mut harness);
    let (project, strings) = (harness.app.project(), harness.app.strings());
    let transport = built.transport(Speed::X1);
    let (turn_s, total_s) = (transport.turn_s().unwrap(), transport.total_s());
    let at_end = sim::rows(project, strings, &built, f64::INFINITY);
    let ids: Vec<&str> = at_end.rows.iter().map(|row| row.op.as_str()).collect();
    assert_eq!(ids, ["op5", "op1", "op4", "op3", "op2"]);
    let runs: Vec<_> = at_end.rows.iter().map(|row| row.runs.clone()).collect();
    assert_eq!(runs, [0..1, 1..2, 2..3, 3..4, 4..5]);
    assert!((at_end.total_s - total_s).abs() <= 1e-9);
    let turn = at_end.turn.as_ref().expect("the turn's row");
    assert_eq!(turn.before, 3);
    assert_eq!(turn.at_s.to_bits(), turn_s.to_bits());
    assert_eq!(
        Some(turn.text.clone()),
        dc_job::summary::turn_instruction(project)
    );
    assert!(turn.text.starts_with("Turn the stock over, left to right"));
    assert!(turn.passed);
    // A row keeps its operation's colour of the whole list.
    for row in &at_end.rows {
        let place = project
            .operations
            .iter()
            .position(|op| *op.id() == row.op)
            .unwrap();
        assert_eq!(row.colour, place, "{}", row.op);
        assert_eq!(row.reached, Reached::Done);
    }
    let reached = |t_s: f64| -> (Vec<Reached>, bool) {
        let rows = sim::rows(project, strings, &built, t_s);
        (
            rows.rows.iter().map(|row| row.reached).collect(),
            rows.turn.unwrap().passed,
        )
    };
    let (rows, passed) = reached(turn_s);
    assert_eq!(rows[..3], [Reached::Done; 3]);
    assert_eq!(rows[3..], [Reached::Ahead; 2]);
    assert!(!passed, "at the turn the stock is not yet turned over");
    let (from, to) = transport.run_span_s(3).unwrap();
    let (rows, passed) = reached(from + (to - from) * 0.25);
    assert_eq!(rows[..3], [Reached::Done; 3]);
    assert!(matches!(rows[3], Reached::Cutting(f) if (f - 0.25).abs() < 1e-9));
    assert_eq!(rows[4], Reached::Ahead);
    assert!(passed);
    let (rows, passed) = reached(turn_s * 0.5);
    assert_eq!(rows[3..], [Reached::Ahead; 2]);
    assert!(!passed);

    let line = steps::summary(&harness.app, &Session::default(), Step::Simulate);
    assert!(
        line.starts_with("5 operations · ")
            && line.ends_with(&dc_job::simulate::describe_duration(total_s)),
        "{line}"
    );
    // The Result's facts: a side at a time, then both together.
    let top = sim::facts_lines_on(project, &built, Face::Top);
    let bottom = sim::facts_lines_on(project, &built, Face::Bottom);
    assert!(top[0].starts_with("3 operations in 3 tool runs"), "{top:?}");
    assert!(
        bottom[0].starts_with("2 operations in 2 tool runs"),
        "{bottom:?}"
    );
    let both = sim::solid_lines(project, &built);
    assert_eq!(both[0], "Both sides together:");
    assert!(both[1].starts_with("Open through the stock: "), "{both:?}");
    assert!(both[2].starts_with("Thinnest left between the two sides: "));
    assert_eq!(sim::side_heading(strings, Face::Top), "Top side");
    assert_eq!(sim::side_heading(strings, Face::Bottom), "Bottom side");
}

/// Acceptance 203: gouges and uncut material are listed by side. The
/// wedge with its Pocket *Across* on the top and the same Pocket,
/// *Under*, on the bottom: each face is checked against the model as
/// that face sees it, and each has its own row, the bottom's with its
/// box brought back to project space for the click that frames it. The
/// summary counts both.
#[test]
fn gouges_and_uncut_material_are_listed_by_side() {
    let mut project = common::load_dcv(&common::fixture("wedge-pocket.dcv"));
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    let Some(Operation::Pocket(across)) = project.operations.first().cloned() else {
        panic!("the fixture's Pocket");
    };
    let mut under = across;
    under.id = op("o2");
    under.name = "Under".into();
    under.face = Face::Bottom;
    // The wedge stands from 2 mm above the bed: 3 mm from the bottom
    // face is a millimetre into its flat underside.
    under.depth = Some(Depth::Mm(3.0));
    project.operations.push(Operation::Pocket(under));
    let mut harness = Harness::from_project(project);
    assert!(
        harness.app.validation().errors.is_empty(),
        "{:?}",
        harness.app.validation().errors
    );
    harness.generate();
    let built = simulate(&mut harness);
    let (project, strings) = (harness.app.project(), harness.app.strings());
    assert!(sim::checks_gouges(&built));
    let top = sim::gouge_rows_on(project, strings, &built, Face::Top);
    let bottom = sim::gouge_rows_on(project, strings, &built, Face::Bottom);
    assert_eq!(top, sim::gouge_rows(project, strings, &built));
    let [above] = &top[..] else {
        panic!("{top:?}");
    };
    assert_eq!(above.op, Some(op("o1")));
    assert_eq!(above.text, "Across · 1 place · 166.7 mm² · up to 1.48 mm");
    let [below] = &bottom[..] else {
        panic!("{bottom:?}");
    };
    assert_eq!(below.op, Some(op("o2")));
    assert!(
        below.text.starts_with("Under · 1 place · ") && below.text.ends_with(" · up to 1 mm"),
        "{}",
        below.text
    );
    // The bottom's box is in project space: its comparison's own box,
    // which is in the bottom's frame, through the turn.
    let face = built.bottom.as_ref().unwrap();
    let [gouge] = &face.comparison.gouges[..] else {
        panic!("{:?}", face.comparison.gouges);
    };
    let back = dc_job::simulate::bounds_turned(&face.turn, gouge.bounds);
    assert!((below.bounds.min.x - back.min.x).abs() <= 1e-9);
    assert!((below.bounds.max.x - back.max.x).abs() <= 1e-9);
    assert!((below.bounds.min.y - back.min.y).abs() <= 1e-9);
    assert!((below.bounds.max.y - back.max.y).abs() <= 1e-9);
    // (The wedge is in the middle of its stock, so here the box is
    // its own mirror image; the window's rendered frame holds a place
    // that is not.)
    assert_eq!(
        sim::gouge_summary(strings, &built).as_deref(),
        Some("2 gouges")
    );
    let line = steps::summary(&harness.app, &Session::default(), Step::Simulate);
    assert!(
        line.starts_with("2 operations · ") && line.ends_with(" · 2 gouges"),
        "{line}"
    );
    // Uncut material, a side at a time; a row's box is in project space.
    for face in [Face::Top, Face::Bottom] {
        for row in sim::uncut_rows_on(project, strings, &built, face) {
            let around = sim::uncut_bounds_on(&built, face, row.op).expect("its places");
            assert!(around.min.x >= -1e-9 && around.max.x <= project.stock.width_mm + 1e-9);
        }
    }
    assert_eq!(
        sim::uncut_rows_on(project, strings, &built, Face::Top),
        sim::uncut_rows(project, strings, &built)
    );
}

/// The maintainer's decisions of 2026-12-07 on the Simulate step: Bottom
/// on the side switch takes the 3D view to the Bottom view, and Top
/// puts back the view it had before (or, with none kept and the eye
/// under the stock, the Top view). The playback crossing the turn does
/// the same, unless the user has moved the view by hand: then the view
/// is theirs until the switch is pressed. A view already from below is
/// not moved by Bottom, and a view from above is not moved by Top.
#[test]
fn the_side_switch_takes_the_view_under_the_stock_and_back() {
    let bounds = sim::Box3 {
        min: Point3::new(0.0, 0.0, 0.0),
        max: Point3::new(120.0, 80.0, 18.0),
    };
    for flip in FLIPS {
        let home = {
            let mut camera = sim::OrbitCamera::framing(bounds, (800.0, 600.0));
            camera.preset(View3::Home);
            camera
        };
        // The switch: Bottom, then Top.
        let (mut camera, mut turned) = (home, sim::SideView::default());
        turned.pressed(&mut camera, Face::Bottom, flip, bounds);
        assert_eq!(camera.view(), Some(View3::Bottom(flip)), "{flip:?}");
        assert!(camera.eye().z < 0.0, "{flip:?}: under the bed");
        turned.pressed(&mut camera, Face::Top, flip, bounds);
        assert_eq!(camera, home, "{flip:?}: the view it had");
        // A card resized meanwhile keeps its size.
        turned.pressed(&mut camera, Face::Bottom, flip, bounds);
        camera.viewport_px = (1000.0, 500.0);
        turned.pressed(&mut camera, Face::Top, flip, bounds);
        assert_eq!(camera.viewport_px, (1000.0, 500.0));
        assert_eq!(
            sim::OrbitCamera {
                viewport_px: home.viewport_px,
                ..camera
            },
            home
        );

        // The playback, the view untouched: as the switch.
        let (mut camera, mut turned) = (home, sim::SideView::default());
        turned.followed(&mut camera, Face::Bottom, flip, bounds);
        assert_eq!(camera.view(), Some(View3::Bottom(flip)));
        turned.followed(&mut camera, Face::Top, flip, bounds);
        assert_eq!(camera, home, "{flip:?}: scrubbed back over the turn");

        // Moved by hand: the playback leaves it, both ways.
        turned.followed(&mut camera, Face::Bottom, flip, bounds);
        camera.orbit_free(40.0, -30.0);
        turned.moved_by_hand();
        assert!(turned.is_by_hand());
        let chosen = camera;
        turned.followed(&mut camera, Face::Top, flip, bounds);
        assert_eq!(camera, chosen, "{flip:?}: not against the user's view");
        let mut camera = home;
        camera.orbit(25.0, 10.0);
        let chosen = camera;
        turned.followed(&mut camera, Face::Bottom, flip, bounds);
        assert_eq!(camera, chosen, "{flip:?}: chosen by hand before the turn");
        // The switch still acts, and hands the view back.
        turned.pressed(&mut camera, Face::Bottom, flip, bounds);
        assert_eq!(camera.view(), Some(View3::Bottom(flip)));
        assert!(!turned.is_by_hand());
        turned.followed(&mut camera, Face::Top, flip, bounds);
        assert_eq!(camera, chosen, "{flip:?}: back to the view before Bottom");

        // Under the stock by hand already: Bottom leaves it; Top, with
        // nothing kept, is the Top view.
        let (mut camera, mut turned) = (home, sim::SideView::default());
        camera.orbit_free(0.0, -120.0);
        assert!(camera.pitch_rad < 0.0);
        let below = camera;
        turned.pressed(&mut camera, Face::Bottom, flip, bounds);
        assert_eq!(camera, below);
        turned.pressed(&mut camera, Face::Top, flip, bounds);
        assert_eq!(camera.view(), Some(View3::Top));
        // From above with nothing kept, Top moves nothing.
        let mut camera = home;
        turned.pressed(&mut camera, Face::Top, flip, bounds);
        assert_eq!(camera, home);
    }
}
