// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 6, slice 3 (`docs/specs/phase-6/design.md`, "Test plan → Runs
//! and reuse"): the plan is the runs export writes, each board has its
//! own, and the stock they leave is what the fixtures cut.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_geometry::{Point, Point3, Rect, assert_approx_eq};
use dc_job::sim::{
    CellSpec, Comparison, Cutter, Design, GOUGE_MM, GOUGE_RANGE_MM, Grid, Heightfield, Motion,
    Outcome, Quality, SimMove, UNCUT_MM, build, compare, facts,
};
use dc_job::simulate::{BoardPlan, Plan, design, heightmap_png, is_heightmap, plan, sim_moves};
use dc_job::{EmitOp, EstimateConfig, Move, ProgramSplit, Toolpath};
use dc_project::Depth;
use dc_project::{Board, CornerRelief, Operation, PostProcessorRef, Project, ToolId};

use common::{DATE, load_dcv, repo_root};

/// The six bundled post-processors.
const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

fn fixture(name: &str) -> Project {
    load_dcv(
        &repo_root()
            .join("tests/fixtures")
            .join(format!("{name}.dcv")),
    )
}

fn generated(project: &Project) -> Vec<EmitOp> {
    let built = dc_job::build(project, ProgramSplit::ProjectDefault, DATE);
    assert!(!built.findings.has_errors(), "{:?}", built.findings);
    built.generated.expect("a project with no error generates")
}

fn planned(project: &Project) -> Plan {
    plan(project, &generated(project), &EstimateConfig::default()).expect("a valid project plans")
}

fn cut(board: &BoardPlan, spec: CellSpec) -> Heightfield {
    let grid = Grid::of(board.width_mm, board.height_mm, spec).unwrap();
    let stock = Heightfield::uncut(grid, board.thickness_mm).unwrap();
    match build(stock, &board.sim_runs(), 0, &mut |_, _| {}, &mut |_| true).unwrap() {
        Outcome::Finished(field) => field,
        Outcome::Stopped => panic!("not told to stop"),
    }
}

/// Acceptance 142 (S22): the simulation reads the runs export writes, in
/// the programs' order. On all six post-processors and both program
/// splits, the tool runs of the programs, in the order the programs are
/// run, are the plan's runs grouped where the tool changes, operation
/// for operation; and the plan's cutting moves are the generated
/// toolpaths' cutting moves, move for move.
#[test]
fn the_plan_is_the_runs_export_writes() {
    for name in ["plaque", "sign", "dc"] {
        for post in POSTS {
            let mut project = fixture(name);
            project.post_processor = PostProcessorRef::latest(post).expect("a bundled post");
            for split in [ProgramSplit::ProgramPerTool, ProgramSplit::OneProgram] {
                let case = format!("{name} on {post}, {split:?}");
                let built = dc_job::build(&project, split, DATE);
                if built.findings.has_errors() {
                    // GRBL has no M6: one program for all tools is refused
                    // for a project with two.
                    assert!(
                        split == ProgramSplit::OneProgram,
                        "{case}: {:?}",
                        built.findings
                    );
                    continue;
                }
                let runs = built.generated.as_deref().expect("generated");
                let plan = plan(&project, runs, &EstimateConfig::default()).unwrap();

                // The programs' tool runs, in the order they are run.
                let finished =
                    dc_job::finish(&project, runs, split, DATE, &EstimateConfig::default());
                let mut written: Vec<(Board, ToolId, Vec<String>)> = Vec::new();
                for program in &finished.programs {
                    for run in &program.runs {
                        written.push((
                            program.program.board,
                            run.tool.clone(),
                            run.operations.iter().map(ToString::to_string).collect(),
                        ));
                    }
                }
                // The plan's runs, grouped where the tool changes.
                let mut grouped: Vec<(Board, ToolId, Vec<String>)> = Vec::new();
                for board in &plan.boards {
                    for run in &board.runs {
                        let op = run.op.to_string();
                        match grouped.last_mut() {
                            Some((b, tool, ops)) if *b == board.board && *tool == run.tool => {
                                if ops.last() != Some(&op) {
                                    ops.push(op);
                                }
                            }
                            _ => grouped.push((board.board, run.tool.clone(), vec![op])),
                        }
                    }
                }
                assert_eq!(grouped, written, "{case}");

                // Move for move, the generated toolpaths.
                let enabled: Vec<&EmitOp> = runs.iter().filter(|r| r.op.enabled()).collect();
                let planned: Vec<_> = plan.boards.iter().flat_map(|b| &b.runs).collect();
                let by_board = |board: Board| enabled.iter().filter(move |r| r.board == board);
                let in_order: Vec<&&EmitOp> = by_board(Board::Female)
                    .chain(by_board(Board::Male))
                    .collect();
                assert_eq!(planned.len(), in_order.len(), "{case}");
                for (run, emitted) in planned.iter().zip(in_order) {
                    assert_eq!(run.op, *emitted.op.id(), "{case}");
                    assert_eq!(run.label, emitted.label, "{case}");
                    assert_eq!(run.sim.moves.len(), emitted.toolpath.moves.len(), "{case}");
                    for (k, (sim, mv)) in run
                        .sim
                        .moves
                        .iter()
                        .zip(&emitted.toolpath.moves)
                        .enumerate()
                    {
                        assert_eq!(sim.to, mv.to, "{case}: move {k} of {}", run.op);
                        assert_eq!(sim.cuts(), k > 0 && mv.is_cut(), "{case}: move {k}");
                    }
                }
            }
        }
    }
}

/// A rapid and a dwell cut nothing; a toolpath's first move starts where
/// it ends.
#[test]
fn a_rapid_and_a_dwell_cut_nothing() {
    let p = |x: f64, z: f64| Point3::new(x, 5.0, z);
    let toolpath = Toolpath {
        moves: vec![
            Move::rapid(p(10.0, 20.0)),
            Move::rapid(p(10.0, 13.0)),
            Move::linear(p(10.0, 6.0), 300.0),
            Move::dwell(p(10.0, 6.0), 1.5),
            Move::linear(p(40.0, 6.0), 1200.0),
            Move::rapid(p(40.0, 20.0)),
        ],
    };
    let moves = sim_moves(&toolpath, &EstimateConfig::default());
    let motions: Vec<Motion> = moves.iter().map(|m| m.motion).collect();
    assert_eq!(
        motions,
        [
            Motion::Travel,
            Motion::Travel,
            Motion::Cut,
            Motion::Travel,
            Motion::Cut,
            Motion::Travel
        ]
    );
    assert_eq!(moves[0].from, moves[0].to);
    for pair in moves.windows(2) {
        assert_eq!(pair[0].to, pair[1].from);
    }
}

/// A move's seconds are its length over its feed; a dwell's are its
/// own; a rapid takes none until the user sets a rapid rate; the scale
/// factor multiplies them all, as it does the estimate.
#[test]
fn a_runs_seconds_are_its_lengths_over_its_feeds() {
    let p = |x: f64, z: f64| Point3::new(x, 5.0, z);
    let toolpath = Toolpath {
        moves: vec![
            Move::rapid(p(10.0, 20.0)),
            Move::rapid(p(10.0, 13.0)),
            Move::linear(p(10.0, 6.0), 300.0),
            Move::dwell(p(10.0, 6.0), 1.5),
            Move::linear(p(40.0, 6.0), 1200.0),
        ],
    };
    let plain = sim_moves(&toolpath, &EstimateConfig::default());
    let seconds: Vec<f64> = plain.iter().map(|m| m.seconds).collect();
    // 7 mm at 300 mm/min is 1.4 s; 30 mm at 1200 mm/min is 1.5 s.
    for (got, want) in seconds.iter().zip([0.0, 0.0, 1.4, 1.5, 1.5]) {
        assert_approx_eq!(*got, want, 1e-12);
    }
    let set = EstimateConfig {
        rapid_mm_min: Some(4200.0),
        scale_factor: 2.0,
    };
    let scaled: Vec<f64> = sim_moves(&toolpath, &set)
        .iter()
        .map(|m| m.seconds)
        .collect();
    // The 7 mm rapid at 4200 mm/min is 0.1 s; everything doubled.
    for (got, want) in scaled.iter().zip([0.0, 0.2, 2.8, 3.0, 3.0]) {
        assert_approx_eq!(*got, want, 1e-12);
    }
}

/// Acceptance 150: the lettered inlay's two boards have their own runs,
/// thickness and stock; the stock's runs are every operation's but the
/// male's.
#[test]
fn each_board_has_its_own_runs() {
    let project = fixture("dc");
    let runs = generated(&project);
    let plan = planned(&project);
    assert_eq!(
        plan.boards.iter().map(|b| b.board).collect::<Vec<_>>(),
        [Board::Female, Board::Male]
    );
    let (female, male) = (
        plan.board(Board::Female).unwrap(),
        plan.board(Board::Male).unwrap(),
    );
    assert_eq!(
        female.runs.len(),
        runs.iter().filter(|r| r.board == Board::Female).count()
    );
    assert_eq!(
        male.runs.len(),
        runs.iter().filter(|r| r.board == Board::Male).count()
    );
    assert!(!female.runs.is_empty() && !male.runs.is_empty());
    let (_, male_stock) = project.male_board().expect("the pair cuts a male");
    assert_approx_eq!(male.thickness_mm, male_stock.thickness_mm.unwrap(), 0.0);
    assert_approx_eq!(male.width_mm, male_stock.width_mm, 0.0);
    assert_approx_eq!(
        female.thickness_mm,
        project.stock.thickness_mm.unwrap(),
        0.0
    );
    // A project with no Inlay has the stock alone, and a project with no
    // run still has its stock.
    assert_eq!(planned(&fixture("plaque")).boards.len(), 1);
    let none = plan_of_nothing(&fixture("plaque"));
    assert_eq!(none.boards.len(), 1);
    assert!(none.boards[0].runs.is_empty());

    // Each board is cut by its own runs: cutting the female leaves the
    // male's stock uncut and the reverse.
    let female_field = cut(female, CellSpec::Quality(Quality::Draft));
    let male_field = cut(male, CellSpec::Quality(Quality::Draft));
    assert!(facts(&female_field, &female.sim_runs()).removed_mm3 > 0.0);
    assert!(facts(&male_field, &male.sim_runs()).removed_mm3 > 0.0);
}

fn plan_of_nothing(project: &Project) -> Plan {
    plan(project, &[], &EstimateConfig::default()).unwrap()
}

/// A run's key changes with its moves and its board, and with nothing
/// else: the same project plans the same keys twice, a moved shape
/// changes its operation's runs' keys and no other's, and a thicker
/// stock changes them all.
#[test]
fn a_runs_key_follows_what_the_simulation_reads() {
    let project = fixture("plaque");
    let keys =
        |p: &Project| -> Vec<u64> { planned(p).boards[0].runs.iter().map(|r| r.key).collect() };
    let base = keys(&project);
    assert_eq!(base, keys(&project));
    assert!(base.len() >= 5);

    let mut deeper = project.clone();
    let changed = deeper
        .operations
        .iter_mut()
        .position(|op| match op {
            Operation::Pocket(pocket) => {
                pocket.depth = (pocket.depth.and_then(Depth::mm).map(|d| d - 0.5)).map(Depth::Mm);
                true
            }
            _ => false,
        })
        .expect("the plaque has a Pocket");
    let after = keys(&deeper);
    let runs = &planned(&deeper).boards[0].runs;
    for (k, run) in runs.iter().enumerate() {
        assert_eq!(
            base[k] != after[k],
            run.op_index == changed,
            "run {k} of {}",
            run.op
        );
    }

    let mut thicker = project.clone();
    thicker.stock.thickness_mm = project.stock.thickness_mm.map(|t| t + 1.0);
    let after = keys(&thicker);
    assert!(base.iter().zip(&after).all(|(a, b)| a != b));
}

/// Ported from PureCutCNC's `tabbedEdgeSimulation.test.ts`, on the
/// plaque's own outline in place of upstream's 50 × 40 rectangle: at two
/// qualities, the stock stands at its tab's height at each of the
/// Profile's four tabs and is cut through on both sides of it, along the
/// outline (acceptance 138). The simulation has no notion of a tab: one
/// stands because the generated path rises over it. The plaque stands in
/// for the functional spec's coaster, which has no committed project.
#[test]
fn the_plaques_tabs_stand() {
    let project = fixture("plaque");
    let plan = planned(&project);
    let board = plan.board(Board::Female).unwrap();
    let profile = project
        .operations
        .iter()
        .find_map(|op| match op {
            Operation::Profile(p) => Some(p),
            _ => None,
        })
        .expect("the plaque is cut out by a Profile");
    // The phase 2 test part's Profile: four tabs, 8 mm long and 3 mm
    // high, placed by count.
    let tab_top_mm = profile
        .tabs
        .as_ref()
        .expect("the Cut out has tabs")
        .height_mm;
    assert_approx_eq!(tab_top_mm, 3.0, 0.0);
    let run = board
        .runs
        .iter()
        .position(|r| r.op == profile.id)
        .expect("the Profile's run");
    let thickness_mm = board.thickness_mm;
    for quality in [Quality::Draft, Quality::Standard] {
        let field = cut(board, CellSpec::Quality(quality));
        // No cell is below the bottom, and none above the top.
        assert!(
            field
                .heights()
                .iter()
                .all(|&z| (0.0..=thickness_mm).contains(&z))
        );
        let found = facts(&field, &board.sim_runs());
        assert!(found.through_mm2 > 100.0, "{quality:?}: {found:?}");
        assert!(
            found.through_runs.contains(&u16::try_from(run).unwrap()),
            "{quality:?}"
        );

        // What the Profile's run left standing in its own trench: the
        // tabs, each a patch of cells, the rest of the trench cut
        // through.
        let (nx, ny) = (field.grid().nx() as usize, field.grid().ny() as usize);
        let standing: Vec<bool> = field
            .heights()
            .iter()
            .zip(field.owners())
            .map(|(&z, &owner)| usize::from(owner) == run && z > 0.5)
            .collect();
        let mut seen = vec![false; nx * ny];
        let mut patches: Vec<f64> = Vec::new();
        for start in 0..nx * ny {
            if !standing[start] || seen[start] {
                continue;
            }
            let (mut stack, mut top) = (vec![start], 0.0_f64);
            seen[start] = true;
            while let Some(k) = stack.pop() {
                top = top.max(field.heights()[k]);
                let (i, j) = ((k % nx) as isize, (k / nx) as isize);
                for (di, dj) in [
                    (1, 0),
                    (-1, 0),
                    (0, 1),
                    (0, -1),
                    (1, 1),
                    (1, -1),
                    (-1, 1),
                    (-1, -1),
                ] {
                    let (a, b) = (i + di, j + dj);
                    if a < 0 || b < 0 || a >= nx as isize || b >= ny as isize {
                        continue;
                    }
                    let n = b as usize * nx + a as usize;
                    if standing[n] && !seen[n] {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }
            patches.push(top);
        }
        // Four of them are the tabs, each standing at the tab's height.
        // The other is beside the trench at the back: the lead-in arc,
        // which the first pass alone cuts, 4 mm deep.
        let tabs = patches
            .iter()
            .filter(|&&top| (top - tab_top_mm).abs() < 1e-9)
            .count();
        assert_eq!(tabs, 4, "{quality:?}: {patches:?}");
        for top in patches {
            assert!(
                (top - tab_top_mm).abs() < 1e-9 || top > tab_top_mm + 0.5,
                "{quality:?}: a patch stands {top} mm high"
            );
        }
    }
}

/// The box of instance `id`'s outlines as placed on the stock.
fn bounds_of(project: &Project, id: &str) -> Rect {
    let instance = project
        .instances
        .iter()
        .find(|i| i.id.as_str() == id)
        .unwrap_or_else(|| panic!("instance {id}"));
    let definition = &project.definitions[&instance.definition];
    let mut bounds: Option<Rect> = None;
    for profile in &definition.profiles {
        let placed = instance.transform.apply_polyline(profile).unwrap();
        let b = placed.bounds().unwrap();
        bounds = Some(bounds.map_or(b, |a| a.including(b.min).including(b.max)));
    }
    bounds.unwrap()
}

fn centre_of(rect: Rect) -> Point {
    Point::new(
        (rect.min.x + rect.max.x) / 2.0,
        (rect.min.y + rect.max.y) / 2.0,
    )
}

/// The operation of `id`'s place in the project's list: the number the
/// design knows it by.
fn op_number(project: &Project, id: &str) -> u16 {
    let index = project
        .operations
        .iter()
        .position(|op| op.id().as_str() == id)
        .unwrap_or_else(|| panic!("operation {id}"));
    u16::try_from(index).unwrap()
}

/// A project's stock simulated at `quality`, with its design surface and
/// the comparison of the two.
fn checked(project: &Project, quality: Quality) -> (Heightfield, Design, Comparison) {
    let runs = generated(project);
    let plan = plan(project, &runs, &EstimateConfig::default()).unwrap();
    let board = plan.board(Board::Female).unwrap();
    let field = cut(board, CellSpec::Quality(quality));
    let asked = design(project, board, &runs, *field.grid());
    let found = compare(&field, &asked, UNCUT_MM, GOUGE_MM);
    (field, asked, found)
}

fn asked_at(design: &Design, p: Point) -> (f64, Option<u16>) {
    let (i, j) = design.grid().cell_at(p).expect("on the board");
    (design.z_mm(i, j).unwrap(), design.asked_by(i, j))
}

/// Acceptance 146: on the plaque, which has one operation of most
/// kinds, the design surface at named points is the functional spec's
/// table: a Pocket's floor inside its region and the top on its island;
/// a Bore's circle, through; an Outside Profile's trench its tool's
/// width wide round the outline, through but for its tabs, and the top
/// beyond it; nothing for the Engrave, whose line is what it cuts.
#[test]
fn each_operation_asks_for_its_table_row() {
    let project = fixture("plaque");
    let (_, asked, _) = checked(&project, Quality::Standard);
    let top_mm = project.stock.thickness_mm.unwrap();
    let cell_mm = asked.grid().cell_mm();

    // op1, the Panel: a rounded rectangle (i2) with a round island (i3),
    // 4 mm deep.
    let (panel, island) = (bounds_of(&project, "i2"), bounds_of(&project, "i3"));
    let in_panel = Point::new(panel.min.x + 10.0, centre_of(panel).y);
    let (z, op) = asked_at(&asked, in_panel);
    assert_approx_eq!(z, top_mm - 4.0, 1e-9);
    assert_eq!(op, Some(op_number(&project, "op1")));
    assert_eq!(
        asked_at(&asked, centre_of(island)),
        (top_mm, None),
        "the island"
    );

    // op2, the Square recess (i4), 6 mm deep, its corners sharp.
    let square = bounds_of(&project, "i4");
    let corner = Point::new(square.min.x + 2.0 * cell_mm, square.min.y + 2.0 * cell_mm);
    for p in [centre_of(square), corner] {
        let (z, op) = asked_at(&asked, p);
        assert_approx_eq!(z, top_mm - 6.0, 1e-9);
        assert_eq!(op, Some(op_number(&project, "op2")));
    }

    // op3, the Screw holes: each circle bored through.
    for hole in ["i5", "i6", "i7", "i8"] {
        let (z, op) = asked_at(&asked, centre_of(bounds_of(&project, hole)));
        assert_approx_eq!(z, 0.0, 0.0);
        assert_eq!(op, Some(op_number(&project, "op3")));
    }

    // op4, the Cut out: a trench 6.35 mm wide outside the outline (i1).
    let outline = bounds_of(&project, "i1");
    let quarter_up = outline.min.y + (outline.max.y - outline.min.y) / 4.0;
    let cut_out = Some(op_number(&project, "op4"));
    assert_eq!(
        asked_at(&asked, Point::new(outline.min.x - 3.0, quarter_up)),
        (0.0, cut_out)
    );
    assert_eq!(
        asked_at(
            &asked,
            Point::new(outline.min.x - 6.35 - 3.0 * cell_mm, quarter_up)
        ),
        (top_mm, None),
        "past the trench"
    );
    assert_eq!(
        asked_at(&asked, Point::new(outline.min.x + 2.0, quarter_up)),
        (top_mm, None),
        "the part itself"
    );
    // Its four tabs stand 3 mm high in the trench, and only there.
    let grid = *asked.grid();
    let mut tab_cells = 0;
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            if asked.asked_by(i, j) == cut_out && asked.z_mm(i, j).unwrap() > 0.0 {
                assert_approx_eq!(asked.z_mm(i, j).unwrap(), 3.0, 1e-9);
                tab_cells += 1;
            }
        }
    }
    // Four tabs of 8 mm, 6.35 mm across. The design keeps the trench at
    // the tab's top wherever the tool rides over the tab and a radius
    // past each end of that ride, where the tool's round end is still
    // coming down: more than the 8 mm that stands, never less, so a tab
    // is never reported as uncut.
    let tab_mm2 = f64::from(tab_cells) * cell_mm * cell_mm;
    assert!(
        tab_mm2 > 4.0 * 8.0 * 6.35 && tab_mm2 < 4.0 * (8.0 + 2.0 * 6.35 + 1.0) * 6.35,
        "{tab_mm2} mm² of tab"
    );

    // op5, the Engrave: its border runs 5 mm inside the outline, and
    // nothing is asked there.
    let on_border = Point::new(outline.min.x + 5.0, centre_of(outline).y);
    assert_eq!(asked_at(&asked, on_border), (top_mm, None));
}

/// Acceptance 146, the V-Carve: on the sign, the Background is asked to
/// its flat depth away from its walls and its oval island is left at the
/// top where the lettering does not carve it.
#[test]
fn a_v_carve_asks_for_its_cone_to_the_flat_depth() {
    let project = fixture("sign");
    let (field, asked, _) = checked(&project, Quality::Standard);
    let top_mm = project.stock.thickness_mm.unwrap();
    let background = Some(op_number(&project, "op2"));
    // Every cell the Background asks for is between the top and 2.5 mm
    // down, and most of its floor is at 2.5 mm.
    let grid = *asked.grid();
    let (mut cells, mut on_floor) = (0_u32, 0_u32);
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            if asked.asked_by(i, j) != background {
                continue;
            }
            let depth_mm = top_mm - asked.z_mm(i, j).unwrap();
            assert!((0.0..=2.5 + 1e-9).contains(&depth_mm), "{depth_mm} mm deep");
            cells += 1;
            on_floor += u32::from((depth_mm - 2.5).abs() < 1e-9);
            // What was cut there is at least as deep as asked, to the
            // threshold: the sign has no uncut material.
            assert!(field.z_mm(i, j).unwrap() <= asked.z_mm(i, j).unwrap() + 1.0);
        }
    }
    assert!(
        cells > 10_000 && on_floor > cells / 2,
        "{on_floor} of {cells}"
    );
}

/// Acceptance 147: the plaque's Square recess has dogbone relief and
/// reports nothing; with the relief turned off its four corners are
/// uncut, each the corner a 6.35 mm end mill leaves, the Pocket's full
/// 6 mm high. Acceptance 148: nothing else is reported, on the plaque,
/// the sign or the inlay pair: not beside the Profile's trench where its
/// lead-in cut, not on the Engrave, not on a tab.
#[test]
fn a_square_pocket_has_four_corners_and_none_with_dogbones() {
    for name in ["plaque", "sign", "dc"] {
        for quality in [Quality::Draft, Quality::Standard] {
            let (_, _, found) = checked(&fixture(name), quality);
            assert!(
                found.places.is_empty(),
                "{name} at {quality:?}: {:?}",
                found.places
            );
        }
    }

    let mut project = fixture("plaque");
    for op in &mut project.operations {
        if let Operation::Pocket(pocket) = op
            && pocket.id.as_str() == "op2"
        {
            assert_eq!(pocket.corner_relief, CornerRelief::Dogbone);
            pocket.corner_relief = CornerRelief::None;
        }
    }
    let square = bounds_of(&project, "i4");
    let recess = Some(op_number(&project, "op2"));
    for quality in [Quality::Standard, Quality::Fine] {
        let (field, _, found) = checked(&project, quality);
        assert_eq!(found.places.len(), 4, "{quality:?}: {:?}", found.places);
        let r = 6.35 / 2.0;
        let corner_mm2 = (1.0 - std::f64::consts::FRAC_PI_4) * r * r;
        for place in &found.places {
            assert_eq!(place.op, recess);
            assert_approx_eq!(place.height_mm, 6.0, 1e-9);
            assert!(
                place.area_mm2 > corner_mm2 / 3.0 && place.area_mm2 < corner_mm2,
                "{quality:?}: a corner of {} mm², under {corner_mm2}",
                place.area_mm2
            );
            // In a corner of the square.
            let c = centre_of(place.bounds);
            assert!(
                (c.x - square.min.x).min(square.max.x - c.x) < r
                    && (c.y - square.min.y).min(square.max.y - c.y) < r,
                "a place at {c:?}"
            );
        }
        let flagged = found.flags.iter().filter(|&&f| f != 0).count();
        assert_eq!(
            flagged,
            found.places.iter().map(|p| p.cells as usize).sum::<usize>()
        );
        assert_eq!(found.flags.len(), field.heights().len());
    }
}

/// Acceptance 154: read from the simulation at Standard, the plaque is
/// its drawing's sizes to within a cell and its depths exactly: the two
/// pockets' floors, the four holes' diameter, the engraved line's depth.
#[test]
fn the_plaque_measures_as_it_is_drawn() {
    let project = fixture("plaque");
    let (field, _, _) = checked(&project, Quality::Standard);
    let top_mm = project.stock.thickness_mm.unwrap();
    let cell_mm = field.grid().cell_mm();
    let z_at = |p: Point| {
        let (i, j) = field.grid().cell_at(p).unwrap();
        field.z_mm(i, j).unwrap()
    };
    let panel = bounds_of(&project, "i2");
    assert_approx_eq!(
        z_at(Point::new(panel.min.x + 10.0, centre_of(panel).y)),
        top_mm - 4.0,
        1e-9
    );
    assert_approx_eq!(z_at(centre_of(bounds_of(&project, "i3"))), top_mm, 0.0);
    let square = bounds_of(&project, "i4");
    assert_approx_eq!(z_at(centre_of(square)), top_mm - 6.0, 1e-9);
    // The recess is 30 mm across at its middle: the floor's width there.
    let mid_y = centre_of(square).y;
    let across = (0..field.grid().nx())
        .filter(|&i| {
            let c = field.grid().centre(i, 0);
            c.x > square.min.x - 2.0
                && c.x < square.max.x + 2.0
                && z_at(Point::new(c.x, mid_y)) < top_mm - 5.9
        })
        .count();
    assert_approx_eq!(across as f64 * cell_mm, 30.0, 2.0 * cell_mm);
    // Each hole is cut through over a 5 mm circle.
    for hole in ["i5", "i6", "i7", "i8"] {
        let b = bounds_of(&project, hole);
        let centre = centre_of(b);
        assert_approx_eq!(b.max.x - b.min.x, 5.0, 1e-6);
        let (mut through, mut ring) = (0_u32, 0.0_f64);
        for j in 0..field.grid().ny() {
            for i in 0..field.grid().nx() {
                let c = field.grid().centre(i, j);
                if c.distance_to(centre) < 4.0 && field.is_through(i, j) {
                    through += 1;
                    ring = ring.max(c.distance_to(centre));
                }
            }
        }
        let area_mm2 = f64::from(through) * cell_mm * cell_mm;
        assert_approx_eq!(
            area_mm2,
            std::f64::consts::PI * 2.5 * 2.5,
            2.5 * 2.0 * 3.2 * cell_mm
        );
        assert_approx_eq!(ring, 2.5, cell_mm);
    }
}

/// Capability 125: the picture is a 16-bit grayscale PNG, one pixel a
/// cell, white at the board's top and black at its bottom, its first row
/// the grid's last (a picture's top is the highest Y); and it knows its
/// own pictures from anyone else's.
#[test]
fn a_heightmap_is_sixteen_bit_top_row_first() {
    let grid = Grid::of(4.0, 2.0, CellSpec::CellMm(1.0)).unwrap();
    let mut field = Heightfield::uncut(grid, 10.0).unwrap();
    let flat = Cutter::Flat { radius_mm: 0.1 };
    let dot =
        |x: f64, y: f64, z: f64| SimMove::cut(Point3::new(x, y, z), Point3::new(x, y, z), 0.0);
    // Half way down in the top row's first cell; through in the bottom
    // row's last.
    field.cut(&dot(0.5, 1.5, 5.0), (0.0, 1.0), &flat, 0);
    field.cut(&dot(3.5, 0.5, -1.0), (0.0, 1.0), &flat, 0);
    let png = heightmap_png(&field).unwrap();

    let decoder = png::Decoder::new(std::io::Cursor::new(&png));
    let mut reader = decoder.read_info().unwrap();
    assert_eq!((reader.info().width, reader.info().height), (4, 2));
    assert_eq!(reader.info().color_type, png::ColorType::Grayscale);
    assert_eq!(reader.info().bit_depth, png::BitDepth::Sixteen);
    let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut buffer).unwrap();
    let (pairs, _) = buffer.as_chunks::<2>();
    let pixels: Vec<u16> = pairs.iter().map(|p| u16::from_be_bytes(*p)).collect();
    // 5 of 10 mm is 32 767.5, which rounds up.
    assert_eq!(
        pixels,
        [32_768, 65_535, 65_535, 65_535, 65_535, 65_535, 65_535, 0]
    );

    assert!(is_heightmap(&png));
    let theirs = std::fs::read(repo_root().join("tests/fixtures/photo/gradient.png")).unwrap();
    assert!(!is_heightmap(&theirs), "another program's picture");
    assert!(!is_heightmap(b"not a picture"));
    assert!(!is_heightmap(&[]));
}

/// Slice 13's measurement (`docs/specs/phase-6/design.md`, "Slices"):
/// for each test part at each quality, the grid, the cells the kernel
/// tests and the time one build takes on this machine, as a table for
/// the worklog. Ignored: it measures, and holds nothing.
///
/// ```sh
/// cargo test -p dc-job --test simulate the_cost_of_each_part -- --ignored --nocapture
/// ```
#[test]
#[ignore = "prints a table of costs for the worklog; run by hand"]
#[allow(
    clippy::cast_precision_loss,
    clippy::print_stdout,
    reason = "a count shown in millions, in a table printed for a person"
)]
fn the_cost_of_each_part_at_each_quality() {
    println!("| Part | Quality | Cells | Moves | Cells tested | Build | Design and compare |");
    println!("| --- | --- | --- | --- | --- | --- | --- |");
    for name in ["plaque", "sign", "dc"] {
        let project = fixture(name);
        let runs = generated(&project);
        let plan = plan(&project, &runs, &EstimateConfig::default()).unwrap();
        for board in &plan.boards {
            let sims = board.sim_runs();
            let moves: usize = sims.iter().map(|run| run.moves.len()).sum();
            for quality in [Quality::Draft, Quality::Standard, Quality::Fine] {
                let grid =
                    Grid::of(board.width_mm, board.height_mm, CellSpec::Quality(quality)).unwrap();
                let mut field = Heightfield::uncut(grid, board.thickness_mm).unwrap();
                let started = std::time::Instant::now();
                let mut tested = 0_u64;
                for (owner, run) in sims.iter().enumerate() {
                    for mv in &run.moves {
                        tested += field
                            .cut(
                                mv,
                                (0.0, 1.0),
                                &run.cutter.cutter,
                                u16::try_from(owner).unwrap(),
                            )
                            .tested;
                    }
                }
                let built = started.elapsed();
                let started = std::time::Instant::now();
                let asked = design(&project, board, &runs, grid);
                let found = compare(&field, &asked, UNCUT_MM, GOUGE_MM);
                let checked = started.elapsed();
                println!(
                    "| {name} ({}) | {quality:?} | {} × {} | {moves} | {:.1} M | {:.0} ms | {:.0} ms ({} places) |",
                    board.board.as_str(),
                    grid.nx(),
                    grid.ny(),
                    tested as f64 / 1e6,
                    built.as_secs_f64() * 1e3,
                    checked.as_secs_f64() * 1e3,
                    found.places.len(),
                );
            }
        }
    }
}

/// `tests/fixtures/models/cube.stl`: a 10 mm cube with a corner at the
/// origin.
fn cube_file() -> dc_import::model::MeshFile {
    let bytes = std::fs::read(repo_root().join("tests/fixtures/models/cube.stl")).unwrap();
    dc_import::model::read_mesh(&bytes, dc_import::model::ModelFormat::Stl).unwrap()
}

/// `project` with the file's models added, the first moved to `at`.
fn with_model(
    project: &Project,
    file: &dc_import::model::MeshFile,
    at: Point,
) -> (Project, dc_project::InstanceId) {
    let choice = dc_job::model::MeshChoice {
        name: "model".into(),
        units: Some(dc_project::MeshUnits::Mm),
        up: dc_project::UpAxis::Z,
        flipped: false,
    };
    let placed = dc_job::model::place_mesh(project, file, &choice, None).expect("placed");
    let id = placed.instances[0].id.clone();
    let mut next = dc_job::model::add(project, &placed).expect("added");
    let instance = next.instances.iter_mut().find(|i| i.id == id).unwrap();
    instance.transform = dc_geometry::Transform::translate(at.x, at.y);
    (next, id)
}

/// Phase 7, capability 133 and the Alex scenario (design, "Seeing a
/// model"): a project with a model and no operation at all still has a
/// design, built alone, and what it keeps is the model where the project
/// puts it: over every cell of the simulation's grid the model's own
/// height within what it rises across a cell, and nothing where it does
/// not stand. Nothing is asked to be cut. A hidden model keeps nothing.
#[test]
fn a_model_with_no_operations_is_the_designs_kept_surface() {
    use dc_geometry::mesh::shapes;
    let mut project = dc_project::test_support::sample_project();
    project.operations.clear();
    project.stock = dc_project::Stock {
        width_mm: 80.0,
        height_mm: 60.0,
        thickness_mm: Some(30.0),
        sides: dc_project::Sides::One,
    };
    // A cone 20 mm in radius and 20 mm high, its slope 45°.
    let cone = shapes::cone(20.0, 20.0, 64);
    let positions = cone
        .mesh()
        .positions()
        .iter()
        .map(|p| {
            #[allow(clippy::cast_possible_truncation, reason = "a file's f32")]
            let narrowed = [p.x as f32, p.y as f32, p.z as f32];
            narrowed
        })
        .collect();
    let file = dc_import::model::MeshFile {
        bodies: vec![dc_import::model::MeshBody {
            name: None,
            mesh_f32: dc_import::model::RawMesh::new(positions, cone.mesh().triangles().to_vec())
                .unwrap(),
            placement: None,
        }],
        units: None,
        notes: Vec::new(),
    };
    let centre = Point::new(40.0, 30.0);
    let (project, id) = with_model(&project, &file, centre);

    let plan = plan(&project, &[], &EstimateConfig::default()).expect("a plan of no runs");
    let board = plan.board(Board::Female).expect("the stock");
    assert!(board.runs.is_empty());
    let grid = Grid::of(
        board.width_mm,
        board.height_mm,
        CellSpec::Quality(Quality::Standard),
    )
    .unwrap();
    let asked = design(&project, board, &[], grid);
    assert!(
        asked.heights().iter().all(|z| (*z - 30.0).abs() <= 0.0),
        "nothing is asked to be cut"
    );
    assert_eq!(asked.kept().len(), grid.len());

    let cell_mm = grid.cell_mm();
    let rise_mm = cell_mm * 2.0_f64.sqrt();
    let (mut on, mut off) = (0_u32, 0_u32);
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            let c = grid.centre(i, j);
            let from_centre = c.distance_to(centre);
            // Within a cell of the rim either answer is the grid's.
            if (from_centre - 20.0).abs() <= rise_mm {
                continue;
            }
            let local = Point::new(c.x - centre.x, c.y - centre.y);
            match cone.top_mm(local) {
                Some(top_mm) if from_centre < 20.0 => {
                    // The cone stands from 10 mm to the stock top.
                    let exact = 10.0 + top_mm;
                    let kept = asked.kept_mm(i, j).expect("on the cone");
                    assert!(
                        kept >= exact - 1e-6 && kept <= exact + rise_mm + 1e-6,
                        "cell {i}, {j}: kept {kept}, the model {exact}"
                    );
                    assert_eq!(asked.kept_by(i, j), Some(0), "the project's first model");
                    on += 1;
                }
                _ => {
                    assert_eq!(asked.kept_mm(i, j), None, "cell {i}, {j} at {c:?}");
                    off += 1;
                }
            }
        }
    }
    assert!(on > 1000 && off > 1000, "{on} cells on the cone, {off} off");

    // Hidden, it asks for nothing.
    let mut hidden = project.clone();
    hidden
        .instances
        .iter_mut()
        .find(|i| i.id == id)
        .unwrap()
        .visible = false;
    assert!(design(&hidden, board, &[], grid).kept().is_empty());
}

/// The maintainer's decision of 2026-12-02 in the simulation's kept
/// surface (gouges, uncut material, the Model layer): beside a
/// heightmap the surface continues flat at its edge height. Where the
/// relief's finish reaches beside its terrain (its cutter over the
/// cell), a cell keeps the continued edge at its middle, as the finish
/// follows it; except where an operation asks the stock lower than
/// that on purpose, as a Pocket over the margin does, where nothing is
/// kept, so a cut-out or a pocket there is not a gouge. Farther out, and
/// beside the mesh, nothing is kept.
#[test]
fn a_heightmap_keeps_its_edge_beside_it_unless_an_operation_cuts_there() {
    let mut project = dc_project::test_support::relief_project();
    // The sample rectangle, 50 × 30 mm, moved over the terrain's lower
    // left, and pocketed 3 mm deep; then the finish of both models.
    let shape = project
        .instances
        .iter_mut()
        .find(|i| i.id.as_str() == "i1")
        .expect("the rectangle");
    shape.transform = dc_geometry::Transform::translate(30.0, 25.0);
    project.operations = vec![
        Operation::Pocket(dc_project::test_support::sample_pocket()),
        Operation::SurfaceFinish(dc_project::test_support::sample_surface_finish()),
    ];
    let terrain = project
        .models
        .iter()
        .find(|m| m.id.as_str() == "m2")
        .and_then(|m| m.local_heights().ok().flatten())
        .expect("the terrain's heights");
    // The terrain is 20 × 20 mm from (60, 50), from 3 to 6 mm; the block
    // 20 × 10 mm from (10, 50).
    let extended = |p: Point| {
        let nearest = Point::new((p.x - 60.0).clamp(0.0, 20.0), (p.y - 50.0).clamp(0.0, 20.0));
        3.0 + 3.0 * terrain.at(nearest).expect("on the footprint")
    };
    let beyond = |p: Point, (x0, y0, x1, y1): (f64, f64, f64, f64)| {
        (x0 - p.x)
            .max(p.x - x1)
            .max(0.0)
            .hypot((y0 - p.y).max(p.y - y1).max(0.0))
    };
    let plan = plan(&project, &[], &EstimateConfig::default()).expect("a plan");
    let board = plan.board(Board::Female).expect("the stock");
    let grid = Grid::of(
        board.width_mm,
        board.height_mm,
        CellSpec::Quality(Quality::Draft),
    )
    .unwrap();
    let asked = design(&project, board, &[], grid);
    let (mut kept, mut cut, mut far) = (0_u32, 0_u32, 0_u32);
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            let c = grid.centre(i, j);
            let (to_terrain, to_block) = (
                beyond(c, (60.0, 50.0, 80.0, 70.0)),
                beyond(c, (10.0, 50.0, 30.0, 60.0)),
            );
            if to_block < 6.0 || to_terrain < 0.3 {
                continue;
            }
            if to_terrain > 4.0 {
                // Past the 3.175 mm ball's reach beside the terrain.
                assert_eq!(asked.kept_mm(i, j), None, "kept far out at {c:?}");
                far += 1;
                continue;
            }
            if to_terrain > 1.2 {
                // The finish's reach, its radius past its domain, ends
                // in between.
                continue;
            }
            let want = extended(c);
            let k = grid.index(i, j).unwrap();
            let asked_mm = asked.heights()[k];
            if (asked_mm - want).abs() < 0.01 {
                continue;
            }
            if asked_mm > want {
                let got = asked
                    .kept_mm(i, j)
                    .unwrap_or_else(|| panic!("nothing kept beside the terrain at {c:?}"));
                assert_approx_eq!(got, want, 1e-9);
                kept += 1;
            } else {
                assert_eq!(asked.kept_mm(i, j), None, "the Pocket cuts {c:?}");
                cut += 1;
            }
        }
    }
    assert!(
        kept > 100 && cut > 20 && far > 1000,
        "{kept} kept, {cut} cut, {far} far"
    );
}

/// S22, for phase 7: a model changes nothing the simulation showed
/// before there were models. A project with no model keeps nothing, so
/// its design holds no kept surface at all; and the plaque with a model
/// standing in it cuts the same stock, asks for the same cuts of the
/// same operations and reports the same uncut material as the plaque
/// without, cell for cell; the gouges in the cube are all it adds.
#[test]
fn a_project_with_no_model_simulates_as_before() {
    for name in ["plaque", "sign", "dc"] {
        let (_, asked, _) = checked(&fixture(name), Quality::Draft);
        assert!(asked.kept().is_empty(), "{name} keeps nothing");
    }
    let plain = fixture("plaque");
    let (with_cube, _) = with_model(&plain, &cube_file(), Point::new(20.0, 20.0));
    assert_eq!(with_cube.models.len(), 1);
    let (field, asked, found) = checked(&plain, Quality::Standard);
    let (field_too, asked_too, found_too) = checked(&with_cube, Quality::Standard);
    assert_eq!(field, field_too, "the same stock");
    // Byte for byte: every height's bits and every owner.
    let bits =
        |field: &Heightfield| -> Vec<u64> { field.heights().iter().map(|z| z.to_bits()).collect() };
    assert_eq!(bits(&field), bits(&field_too));
    assert_eq!(field.owners(), field_too.owners());
    assert_eq!(asked.heights(), asked_too.heights(), "the same cuts asked");
    let grid = *asked.grid();
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            assert_eq!(asked.asked_by(i, j), asked_too.asked_by(i, j));
        }
    }
    // The same uncut material, place for place and flag for flag. What
    // the model adds is its own: the plaque's operations cut where the
    // cube stands, which slice 19 reports as gouges, in a second flag.
    assert_eq!(found.places, found_too.places, "the same uncut material");
    let uncut_only: Vec<u8> = found_too
        .flags
        .iter()
        .map(|f| f & !dc_job::sim::GOUGE_FLAG)
        .collect();
    assert_eq!(found.flags, uncut_only);
    assert!(found.gouges.is_empty(), "no model, no gouge");
    assert!(!found_too.gouges.is_empty(), "the cube is cut into");
    // The model is the only difference, and it is kept.
    assert!(!asked_too.kept().is_empty());
    assert_ne!(asked, asked_too);
}

/// A mesh as a file with one body holds it.
fn mesh_file(mesh: &dc_geometry::TriMesh) -> dc_import::model::MeshFile {
    let positions = mesh
        .positions()
        .iter()
        .map(|p| {
            #[allow(clippy::cast_possible_truncation, reason = "a file's f32")]
            let narrowed = [p.x as f32, p.y as f32, p.z as f32];
            narrowed
        })
        .collect();
    dc_import::model::MeshFile {
        bodies: vec![dc_import::model::MeshBody {
            name: None,
            mesh_f32: dc_import::model::RawMesh::new(positions, mesh.triangles().to_vec()).unwrap(),
            placement: None,
        }],
        units: None,
        notes: Vec::new(),
    }
}

/// The sample project with no operation, a stock of `stock` (width,
/// height, thickness) and `mesh` on it, its file's origin at `at` and
/// its top at the stock's top. Its tools are the sample end mill, `t1`,
/// and a ball nose `ball_mm` across, `t2`; its one shape is the sample
/// rectangle `i1`, 50 × 30 mm at (10, 10).
fn model_project(
    stock: (f64, f64, f64),
    mesh: &dc_geometry::TriMesh,
    at: Point,
    ball_mm: f64,
) -> (Project, dc_project::InstanceId) {
    let mut project = dc_project::test_support::sample_project();
    project.operations.clear();
    project.stock = dc_project::Stock {
        width_mm: stock.0,
        height_mm: stock.1,
        thickness_mm: Some(stock.2),
        sides: dc_project::Sides::One,
    };
    project.tools.push(dc_project::Tool {
        diameter_mm: ball_mm,
        ..dc_project::test_support::tool_ball_3_175()
    });
    with_model(&project, &mesh_file(mesh), at)
}

/// A Surface Finish of `target` with the ball nose, id `finish`:
/// Parallel along X, nothing left, round the model.
fn finish_of(target: &dc_project::InstanceId) -> dc_project::SurfaceFinishOp {
    dc_project::SurfaceFinishOp {
        id: dc_project::OperationId::new("finish"),
        targets: vec![target.clone()],
        ..dc_project::test_support::sample_surface_finish()
    }
}

/// A Surface Rough of `target` with the end mill, id `rough`, that
/// leaves nothing on the model.
fn rough_of(target: &dc_project::InstanceId) -> dc_project::SurfaceRoughOp {
    dc_project::SurfaceRoughOp {
        id: dc_project::OperationId::new("rough"),
        targets: vec![target.clone()],
        leave_radial_mm: 0.0,
        leave_axial_mm: 0.0,
        ..dc_project::test_support::sample_surface_rough()
    }
}

/// The runs of every enabled operation of `project`, in its order, by
/// the generators alone: a surface operation is generated and not yet
/// exported (slice 12), so [`generated`], which builds the programs,
/// refuses it.
fn generated_alone(project: &Project) -> Vec<EmitOp> {
    let findings = dc_job::validation(project);
    assert!(!findings.has_errors(), "{findings:?}");
    let mut runs = Vec::new();
    for op in project.operations.iter().filter(|op| op.enabled()) {
        let made = dc_job::generate_operation(project, op.id());
        assert!(!made.findings.has_errors(), "{:?}", made.findings);
        assert!(!made.runs.is_empty(), "{} has a run", op.id());
        runs.extend(made.runs);
    }
    runs
}

/// What a project with a model comes to at Standard quality.
struct Checked {
    board: BoardPlan,
    field: Heightfield,
    asked: Design,
}

impl Checked {
    fn of(project: &Project) -> Self {
        let runs = generated_alone(project);
        let plan = plan(project, &runs, &EstimateConfig::default()).unwrap();
        let board = plan.board(Board::Female).unwrap().clone();
        let field = cut(&board, CellSpec::Quality(Quality::Standard));
        let asked = design(project, &board, &runs, *field.grid());
        Self {
            board,
            field,
            asked,
        }
    }

    fn compared(&self, gouge_mm: f64) -> Comparison {
        compare(&self.field, &self.asked, UNCUT_MM, gouge_mm)
    }

    /// The most any cell is below the lowest that is kept within `reach`
    /// cells of it, mm: with a reach of 1, the comparison's own rule
    /// and what a gouge threshold is compared with; with 0, below the
    /// cell's own kept height. 0 when no cell is below.
    fn deepest_under_mm(&self, reach: u32) -> f64 {
        let grid = *self.field.grid();
        let mut deepest_mm = 0.0_f64;
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                if !grid.on_board(i, j) || self.asked.kept_mm(i, j).is_none() {
                    continue;
                }
                let mut lowest_mm = f64::INFINITY;
                for b in j.saturating_sub(reach)..(j + reach + 1).min(grid.ny()) {
                    for a in i.saturating_sub(reach)..(i + reach + 1).min(grid.nx()) {
                        lowest_mm =
                            lowest_mm.min(self.asked.kept_mm(a, b).unwrap_or(f64::NEG_INFINITY));
                    }
                }
                deepest_mm = deepest_mm.max(lowest_mm - self.field.z_mm(i, j).unwrap());
            }
        }
        deepest_mm
    }
}

/// Acceptance 192 (capability 152): a Surface Finish that follows a
/// hemisphere with a ball nose gouges nothing at Standard quality and
/// the threshold the app starts with, nor at the least a threshold may
/// be. Measured at Standard (cells of 0.049 mm): no cell is below the
/// lowest the model is within a cell of it at all, so the margin is the
/// whole threshold. Against a cell's own height alone, without the
/// neighbourhood, the stock is 0.0003 mm lower at the most.
#[test]
fn a_finish_on_a_hemisphere_has_no_gouge() {
    use dc_geometry::mesh::shapes;
    let dome = shapes::hemisphere(15.0, 96, 24);
    let (mut project, id) = model_project(
        (50.0, 50.0, 20.0),
        dome.mesh(),
        Point::new(25.0, 25.0),
        3.175,
    );
    project
        .operations
        .push(Operation::SurfaceFinish(finish_of(&id)));
    let checked = Checked::of(&project);
    // The dome is cut: the stock is at the floor beside it, 15 mm down.
    let found = facts(&checked.field, &checked.board.sim_runs());
    assert_approx_eq!(found.deepest_mm, 15.0, 0.01);
    // The model is kept, by the project's first model.
    let (i, j) = checked
        .asked
        .grid()
        .cell_at(Point::new(25.0, 25.0))
        .unwrap();
    assert_approx_eq!(checked.asked.kept_mm(i, j).unwrap(), 20.0, 0.01);
    assert_eq!(checked.asked.kept_by(i, j), Some(0));

    let deepest_mm = checked.deepest_under_mm(1);
    for gouge_mm in [GOUGE_MM, GOUGE_RANGE_MM.0] {
        let compared = checked.compared(gouge_mm);
        assert!(
            compared.gouges.is_empty(),
            "at {gouge_mm} mm: {:?}; deepest {deepest_mm} mm",
            compared.gouges
        );
        assert!(
            compared
                .flags
                .iter()
                .all(|f| f & dc_job::sim::GOUGE_FLAG == 0)
        );
    }
    assert!(
        deepest_mm < GOUGE_MM / 10.0,
        "the finish is {deepest_mm} mm under the model: little margin under {GOUGE_MM}"
    );
    // Without the neighbourhood: under a cell's own height, the highest
    // the model is over it, by rounding and no more.
    let own_mm = checked.deepest_under_mm(0);
    assert!(own_mm < 0.001, "{own_mm} mm under a cell's own height");
}

/// Acceptance 192 (capability 152), on the wedge. A Surface Rough that
/// leaves nothing does not gouge it: each level is cleared outside the
/// model's own section at that level with a flat cutter's footprint, so
/// its steps touch the ramp and never enter it, and no threshold in the
/// range finds one. (The functional spec's draft expected the steps to
/// cut into the slope; they do not, and 152 and 192 say so now.)
///
/// What does gouge the wedge is a Pocket drawn across it: 1.5 mm deep
/// from the stock's top, it is under the ramp wherever the ramp is
/// higher than its floor, by up to 1.5 mm at the ramp's high end. It is
/// reported where it passes the threshold, by the Pocket, with its
/// depth, over less of the ramp as the threshold rises, and not at all
/// at a threshold above its depth.
#[test]
fn a_rough_with_no_leave_does_not_gouge_a_wedge_and_a_pocket_does() {
    use dc_geometry::mesh::shapes;
    // 40 mm long, rising 10 mm: from 2 mm at X = 10 to the stock's top
    // at X = 50, where its wall is.
    let wedge = shapes::wedge(40.0, 30.0, 10.0);
    let (mut project, id) = model_project(
        (60.0, 50.0, 12.0),
        wedge.mesh(),
        Point::new(10.0, 10.0),
        3.175,
    );
    project
        .operations
        .push(Operation::SurfaceRough(rough_of(&id)));
    let roughed = Checked::of(&project);
    // It cut: five levels of 2 mm and the floor.
    let found = facts(&roughed.field, &roughed.board.sim_runs());
    assert_approx_eq!(found.deepest_mm, 10.0, 1e-6);
    assert!(found.removed_mm3 > 5000.0, "{} mm³", found.removed_mm3);
    let deepest_mm = roughed.deepest_under_mm(1);
    assert!(deepest_mm <= 1e-9, "the rough is {deepest_mm} mm under");
    for gouge_mm in [GOUGE_RANGE_MM.0, GOUGE_MM, GOUGE_RANGE_MM.1] {
        let compared = roughed.compared(gouge_mm);
        assert!(compared.gouges.is_empty(), "{:?}", compared.gouges);
        // A rough asks for nothing: nothing is uncut either.
        assert!(compared.places.is_empty(), "{:?}", compared.places);
    }

    // The Pocket over the sample rectangle, from (10, 10) to (60, 40):
    // across the whole wedge, 1.5 mm deep.
    project.operations.clear();
    project
        .operations
        .push(Operation::Pocket(dc_project::PocketOp {
            id: dc_project::OperationId::new("pocket"),
            name: "Across".into(),
            depth: Some(Depth::Mm(1.5)),
            ..dc_project::test_support::sample_pocket()
        }));
    let pocketed = Checked::of(&project);
    let deepest_mm = pocketed.deepest_under_mm(1);
    // The ramp is 0.25 mm higher a millimetre along: a cell's rise is
    // what the neighbourhood takes off the 1.5 mm.
    let cell_mm = pocketed.field.grid().cell_mm();
    assert_approx_eq!(deepest_mm, 1.5, 2.0 * 0.25 * cell_mm + 1e-9);
    let mut last_mm2 = f64::INFINITY;
    for gouge_mm in [GOUGE_MM, 0.5, 1.0] {
        let compared = pocketed.compared(gouge_mm);
        let [gouge] = &compared.gouges[..] else {
            panic!("at {gouge_mm} mm: {:?}", compared.gouges);
        };
        let run = usize::from(gouge.op.expect("a run cut it"));
        assert_eq!(pocketed.board.runs[run].op.as_str(), "pocket");
        assert_approx_eq!(gouge.height_mm, deepest_mm, 1e-12);
        // From where the ramp is the threshold above the Pocket's
        // floor, 4 mm along for each millimetre, to its high end; as
        // wide as the wedge, less what the tool's round corners and the
        // cell at each edge leave.
        let from_x = 50.0 - (1.5 - gouge_mm) * 4.0;
        assert_approx_eq!(gouge.bounds.min.x, from_x, 3.0 * cell_mm);
        assert_approx_eq!(gouge.bounds.max.x, 50.0, 2.0 * cell_mm);
        let most_mm2 = (50.0 - from_x) * 30.0;
        assert!(
            gouge.area_mm2 < most_mm2 && gouge.area_mm2 > 0.9 * most_mm2,
            "at {gouge_mm} mm: {} mm² of {most_mm2}",
            gouge.area_mm2
        );
        assert!(gouge.area_mm2 < last_mm2, "less as the threshold rises");
        last_mm2 = gouge.area_mm2;
        // The report names the Pocket.
        let lines =
            dc_job::simulate::describe_gouges(&project, &pocketed.board, &compared, gouge_mm);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(
            lines[1].starts_with("  `Across` (pocket): 1 place, "),
            "{lines:?}"
        );
    }
    // A threshold above its depth finds none.
    let above = pocketed.compared(GOUGE_RANGE_MM.1);
    assert!(above.gouges.is_empty(), "{:?}", above.gouges);
    assert_eq!(
        dc_job::simulate::describe_gouges(&project, &pocketed.board, &above, GOUGE_RANGE_MM.1),
        ["No gouges: nowhere is the stock more than 2.000 mm below what must stay."]
    );
}

/// A block 60 × 40 × 10 mm with a groove 2 mm wide and 4 mm deep along
/// Y in its middle, from X = 29 to 31: three boxes side by side.
fn grooved_block() -> dc_geometry::TriMesh {
    use dc_geometry::mesh::shapes::block;
    let parts = [
        block(Point3::new(0.0, 0.0, 0.0), Point3::new(29.0, 40.0, 10.0)),
        block(Point3::new(29.0, 0.0, 0.0), Point3::new(31.0, 40.0, 6.0)),
        block(Point3::new(31.0, 0.0, 0.0), Point3::new(60.0, 40.0, 10.0)),
    ];
    let (mut positions, mut triangles) = (Vec::new(), Vec::new());
    for part in &parts {
        let base = u32::try_from(positions.len()).unwrap();
        positions.extend_from_slice(part.positions());
        triangles.extend(
            part.triangles()
                .iter()
                .map(|t| t.map(|corner| corner + base)),
        );
    }
    dc_geometry::TriMesh::new(positions, triangles).unwrap()
}

/// Acceptance 191 (capability 151): the model is the design surface.
/// A Surface Finish with a 6 mm ball nose over a block with a groove
/// 2 mm wide and 4 mm deep, inside a rectangle on the block's top: the
/// ball cannot enter the groove, and the stock left standing in it is
/// uncut material, one place, by the finish, nearly the groove's whole
/// depth high (the ball sinks 0.17 mm between its edges); nothing on
/// the open top is. Nothing is gouged. A Surface Rough alone asks for
/// nothing, so nothing it leaves is uncut.
#[test]
fn a_groove_too_narrow_is_uncut() {
    // The block from (15, 15) to (75, 55), its top at the stock's top;
    // the groove from X = 44 to 46.
    let (mut project, id) = model_project(
        (90.0, 70.0, 12.0),
        &grooved_block(),
        Point::new(15.0, 15.0),
        6.0,
    );
    // The rectangle from (20, 20) to (70, 50), on the block's top.
    project.instances[0].transform = dc_geometry::Transform::translate(20.0, 20.0);
    let finish = dc_project::SurfaceFinishOp {
        boundary: dc_project::Boundary::Shapes {
            within: vec![dc_project::InstanceId::new("i1")],
            keep_out: Vec::new(),
        },
        ..finish_of(&id)
    };
    project.operations.push(Operation::SurfaceFinish(finish));
    let checked = Checked::of(&project);
    let compared = checked.compared(GOUGE_MM);
    let [place] = &compared.places[..] else {
        panic!("{:?}", compared.places);
    };
    assert_eq!(place.op, Some(op_number(&project, "finish")));
    let cell_mm = checked.field.grid().cell_mm();
    // In the groove: its walls' cells are the grid's tolerance.
    assert!(
        place.bounds.min.x >= 44.0 && place.bounds.max.x <= 46.0,
        "{:?}",
        place.bounds
    );
    assert!(place.bounds.max.x - place.bounds.min.x > 2.0 - 4.0 * cell_mm);
    // Along it where the ball's centre may be: the rectangle less the
    // ball's radius at each end.
    assert_approx_eq!(place.bounds.min.y, 23.0, 2.0 * cell_mm);
    assert_approx_eq!(place.bounds.max.y, 47.0, 2.0 * cell_mm);
    // 4 mm deep, less what the ball sinks between the groove's edges:
    // 3 − √(3² − 1²) = 0.17 mm at its middle, less beside its walls.
    assert!(
        place.height_mm > 4.0 - 0.172 && place.height_mm < 4.0,
        "{} mm",
        place.height_mm
    );
    assert!(
        compared.gouges.is_empty(),
        "{:?}; deepest {} mm",
        compared.gouges,
        checked.deepest_under_mm(1)
    );
    // The design asks for the groove's floor in it and the top beside.
    assert_approx_eq!(
        asked_at(&checked.asked, Point::new(45.0, 35.0)).0,
        8.0,
        1e-9
    );
    assert_eq!(
        asked_at(&checked.asked, Point::new(30.0, 35.0)),
        (12.0, None)
    );

    // The rough alone, round the model: nothing is asked, nothing uncut.
    project.operations.clear();
    project
        .operations
        .push(Operation::SurfaceRough(rough_of(&id)));
    let roughed = Checked::of(&project);
    assert!(
        roughed
            .asked
            .heights()
            .iter()
            .all(|z| (*z - 12.0).abs() <= 0.0),
        "a rough asks for nothing"
    );
    let compared = roughed.compared(GOUGE_MM);
    assert!(compared.places.is_empty(), "{:?}", compared.places);
    assert!(compared.gouges.is_empty(), "{:?}", compared.gouges);
    let found = facts(&roughed.field, &roughed.board.sim_runs());
    assert!(found.removed_mm3 > 1000.0, "the rough cut: {found:?}");
}

/// Capabilities 147 and 152: the shapes an enabled surface operation
/// keeps out of stay at the stock's top, and are no model's; a disabled
/// operation keeps nothing, and a hidden model is not kept, though the
/// shapes still are.
#[test]
fn a_shape_kept_out_of_stays_at_the_stock_top() {
    use dc_job::sim::KEPT_SHAPE;
    // The grooved block from (15, 15) to (75, 55), 2 mm under the
    // stock's top; the rectangle from (2, 2) to (52, 32) across its
    // corner.
    let (mut project, id) = model_project(
        (90.0, 70.0, 12.0),
        &grooved_block(),
        Point::new(15.0, 15.0),
        6.0,
    );
    project.instances[0].transform = dc_geometry::Transform::translate(2.0, 2.0);
    let model = project.instances.iter_mut().find(|i| i.id == id).unwrap();
    model.z_top_mm = Some(10.0);
    model.z_bottom_mm = Some(0.0);
    project
        .operations
        .push(Operation::SurfaceRough(dc_project::SurfaceRoughOp {
            boundary: dc_project::Boundary::Shapes {
                within: Vec::new(),
                keep_out: vec![dc_project::InstanceId::new("i1")],
            },
            ..rough_of(&id)
        }));
    let plan = plan(&project, &[], &EstimateConfig::default()).unwrap();
    let board = plan.board(Board::Female).unwrap();
    let grid = Grid::of(90.0, 70.0, CellSpec::Quality(Quality::Draft)).unwrap();
    let kept_at = |project: &Project, x: f64, y: f64| {
        let asked = design(project, board, &[], grid);
        let (i, j) = grid.cell_at(Point::new(x, y)).unwrap();
        (asked.kept_mm(i, j), asked.kept_by(i, j))
    };
    // In the shape, off the model and on it: the stock's top.
    assert_eq!(kept_at(&project, 8.0, 8.0), (Some(12.0), Some(KEPT_SHAPE)));
    assert_eq!(
        kept_at(&project, 30.0, 25.0),
        (Some(12.0), Some(KEPT_SHAPE))
    );
    // On the model beyond the shape: the model's own height.
    let (z_mm, owner) = kept_at(&project, 65.0, 45.0);
    assert_approx_eq!(z_mm.unwrap(), 10.0, 1e-6);
    assert_eq!(owner, Some(0));
    assert_eq!(kept_at(&project, 85.0, 65.0), (None, None));

    // The model hidden: the shape is kept, the model is not.
    let mut hidden = project.clone();
    hidden
        .instances
        .iter_mut()
        .find(|i| i.id == id)
        .unwrap()
        .visible = false;
    assert_eq!(kept_at(&hidden, 8.0, 8.0), (Some(12.0), Some(KEPT_SHAPE)));
    assert_eq!(kept_at(&hidden, 65.0, 45.0), (None, None));

    // The operation disabled: only the model.
    let mut disabled = project.clone();
    let Operation::SurfaceRough(rough) = &mut disabled.operations[0] else {
        panic!("the rough");
    };
    rough.enabled = false;
    assert_eq!(kept_at(&disabled, 8.0, 8.0), (None, None));
    let (z_mm, owner) = kept_at(&disabled, 30.0, 25.0);
    assert_approx_eq!(z_mm.unwrap(), 10.0, 1e-6);
    assert_eq!(owner, Some(0));
}

/// The boundary *To the model's edge* in the simulation (the
/// maintainer's decision of 2026-12-06; capabilities 145, 151 and 152).
/// A ball of radius 10 mm stands on the bottom of 20 mm stock: its
/// widest line, its rim, is 10 mm up. Roughed and finished to its
/// edge, the simulated stock is at least that high everywhere outside
/// its outline, so the part is held all round and nothing is cut
/// through; nothing is a gouge; and the design keeps the rim's height
/// where the finish reaches outside the outline. A Profile round the
/// outline with tabs then cuts it out: its trench is asked lower on
/// purpose, so nothing is kept there and the cut-out is no gouge.
#[test]
fn a_part_cut_to_its_edge_is_held_until_a_profile_cuts_it_out() {
    use dc_geometry::mesh::shapes;
    let (centre, radius_mm, rim_mm) = (Point::new(30.0, 30.0), 10.0, 10.0);
    let ball = shapes::ball(radius_mm, 48, 12);
    let (mut project, id) = model_project((60.0, 60.0, 20.0), ball.mesh(), centre, 3.175);
    let to_edge = dc_project::Boundary::ToModelEdge;
    project
        .operations
        .push(Operation::SurfaceRough(dc_project::SurfaceRoughOp {
            boundary: to_edge.clone(),
            ..rough_of(&id)
        }));
    project
        .operations
        .push(Operation::SurfaceFinish(dc_project::SurfaceFinishOp {
            boundary: to_edge,
            step_over_fraction: Some(0.3),
            ..finish_of(&id)
        }));
    let beyond = |p: Point| p.distance_to(centre) - radius_mm;
    let surfaced = Checked::of(&project);
    let grid = *surfaced.field.grid();
    let (mut outside, mut kept) = (0_u32, 0_u32);
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            let c = grid.centre(i, j);
            if !grid.on_board(i, j) || beyond(c) < 0.1 {
                continue;
            }
            outside += 1;
            let z_mm = surfaced.field.z_mm(i, j).unwrap();
            assert!(
                z_mm >= rim_mm - 1e-6,
                "the stock at {c:?} is cut to {z_mm}, under the rim"
            );
            // Within the ball nose's radius of the outline the finish's
            // centre passes: the rim is kept there.
            if beyond(c) < 1.4 {
                let got = surfaced
                    .asked
                    .kept_mm(i, j)
                    .unwrap_or_else(|| panic!("nothing kept beside the ball at {c:?}"));
                assert!(
                    got >= rim_mm - 1e-9 && got <= rim_mm + 0.05,
                    "kept {got} at {c:?}"
                );
                kept += 1;
            }
        }
    }
    assert!(
        outside > 10_000 && kept > 500,
        "{outside} outside, {kept} kept"
    );
    let compared = surfaced.compared(GOUGE_MM);
    assert!(compared.gouges.is_empty(), "{:?}", compared.gouges);

    // The cut-out: the sample Profile, outside the model's outline,
    // through the stock, on four tabs.
    let Some(Operation::Profile(sample)) = dc_project::test_support::sample_project()
        .operations
        .into_iter()
        .next()
    else {
        panic!("the sample's Profile");
    };
    project
        .operations
        .push(Operation::Profile(dc_project::ProfileOp {
            id: dc_project::OperationId::new("cut-out"),
            targets: vec![id],
            depth: Some(Depth::Mm(20.0)),
            ..sample
        }));
    let cut_out = Checked::of(&project);
    let compared = cut_out.compared(GOUGE_MM);
    assert!(
        compared.gouges.is_empty(),
        "the cut-out is reported as a gouge: {:?}",
        compared.gouges
    );
    // Where the Profile's trench is, half way across its 6.35 mm kerf,
    // nothing is kept.
    let (mut trench, mut through) = (0_u32, 0_u32);
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            let c = grid.centre(i, j);
            if (beyond(c) - 3.175).abs() < 1.0 {
                trench += 1;
                assert_eq!(
                    cut_out.asked.kept_mm(i, j),
                    None,
                    "kept in the trench at {c:?}"
                );
                if cut_out.field.z_mm(i, j).unwrap() < 1e-6 {
                    through += 1;
                }
            }
        }
    }
    assert!(
        trench > 1000 && through > trench / 2,
        "{through} of {trench}"
    );
}
