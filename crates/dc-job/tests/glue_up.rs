// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Acceptance 238 (carved-inlay addendum, slice 57; capabilities 211,
//! 212; S34): the glue-up and the flush-up of a star, and of a circle,
//! inlaid into the generated lens. The stock's programs before the
//! glue-up, the male board's and the stock's after it are three setups
//! in that order, the after programs named `-glued-` with the glue-up's
//! header line on six post-processors and only on them, the operator's
//! step between in the export report and the setup sheet; after the
//! stop the plug is solid to the stock top (a rapid into it, as if it
//! were air, is refused by S34 by name); the flush-up's finish lies on
//! the original finish's lines and leaves the simulated surface over the
//! plug the lens within the finish's bound; Flush up off writes none and
//! with nothing after is `glue_up_nothing_after`; the glue-up is the
//! bottom side's in a lens cut from below. And the male-face match of
//! slice 56, sabotaged, is refused by S35 by name.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_cam::carved::flush::flush_of;
use dc_cam::carved::male::footprint_of;
use dc_cam::test_support::relief::{LENS_STOCK_MM, MIDDLE, lens, place, star};
use dc_gcode::ExportError;
use dc_geometry::{Point, Point3, Polyline, Region, Transform, Vertex};
use dc_job::sim::{CellSpec, Grid, Heightfield, Outcome, build};
use dc_job::simulate::plan;
use dc_job::{EmitOp, EstimateConfig, Move, MoveKind, ProgramSplit, RunLabel};
use dc_project::test_support::{sample_engrave, sample_inlay};
use dc_project::{
    Board, ClearanceStrategy, ClearingPass, CutDirection, Depth, Entry, Face, Flip, InlayOp,
    InlaySurface, InstanceId, Operation, OperationId, Project, Sides, ToolId,
};

const DATE: &str = "2026-12-11";
const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

/// The male board's thickness, mm.
const BOARD_MM: f64 = 19.0;

/// The Inlay's depth `D`, mm.
const D_MM: f64 = 3.0;

/// The header line of a program after the glue-up, as every bundled
/// post-processor writes the words.
const GLUED_LINE: &str = "Plug glued in, back sawn to the stock top";

/// A circle 24 mm across centred on `at`, counter-clockwise.
fn circle(at: Point) -> Polyline {
    Polyline::new(
        (0..64)
            .map(|k| {
                let a = std::f64::consts::TAU * f64::from(k) / 64.0;
                Vertex::line(at.x + 12.0 * a.cos(), at.y + 12.0 * a.sin())
            })
            .collect(),
        true,
    )
}

/// The Inlay of the design on the lens's surface: `D` deep, glue gap
/// 0.5 mm, plug 3 mm, margin 5 mm, the 30° V-bit and a 3.175 mm end mill
/// clearing pass, its male board `BOARD_MM` thick, Flush up `flush`.
fn inlay(flush: bool) -> InlayOp {
    let mut inlay = InlayOp {
        id: OperationId::new("inlay"),
        targets: vec![InstanceId::new("design")],
        tool: ToolId::new("t3"),
        depth_mm: Some(D_MM),
        glue_gap_mm: Some(0.5),
        plug_depth_mm: Some(3.0),
        margin_mm: Some(5.0),
        clearing: vec![ClearingPass {
            tool: ToolId::new("t5"),
            strategy: ClearanceStrategy::Offset,
            direction: CutDirection::Climb,
            entry: Entry::Plunge,
        }],
        step_over_fraction: Some(0.4),
        safe_z_mm: 5.0,
        surface: Some(InlaySurface {
            models: vec![InstanceId::new("relief")],
            raise_mm: InlaySurface::RAISE_MM,
            margin_mm: None,
            clean_up_mm: None,
            flush_up: flush,
        }),
        ..sample_inlay()
    };
    inlay.male_board.thickness_mm = Some(BOARD_MM);
    inlay
}

/// The lens with `design` (a star, or a circle) on it, its Inlay, and,
/// when `after`, a 1 mm Engrave of a small square in the stock's corner
/// after it with the end mill: the part's work after the glue-up.
fn lens_inlay(design: Polyline, flush: bool, after: bool) -> Project {
    let mut project = lens();
    place(
        &mut project,
        "design",
        None,
        vec![design],
        Transform::IDENTITY,
        None,
    );
    project.operations.push(Operation::Inlay(inlay(flush)));
    if after {
        place(
            &mut project,
            "corner",
            None,
            vec![Polyline::rect(Point::new(3.0, 3.0), 8.0, 8.0)],
            Transform::IDENTITY,
            None,
        );
        project
            .operations
            .push(Operation::Engrave(dc_project::EngraveOp {
                id: OperationId::new("corner-engrave"),
                targets: vec![InstanceId::new("corner")],
                tool: ToolId::new("t5"),
                depth: Some(Depth::Mm(1.0)),
                ..sample_engrave()
            }));
    }
    project
}

/// The star 30 mm across on the lens's middle.
fn star_design() -> Polyline {
    star(MIDDLE, 30.0)
}

/// A project of this file and its name in [`common::built_once`]'s
/// cache.
type Lens = (String, Project);

/// [`lens_inlay`] of the star (or the circle), named.
fn fixture(star: bool, flush: bool, after: bool) -> Lens {
    let design = if star { star_design() } else { circle(MIDDLE) };
    (
        format!("lens star {star} flush {flush} after {after}"),
        lens_inlay(design, flush, after),
    )
}

/// `lens` on `post`, built whole: every board, every setup; its
/// toolpaths generated once for the file ([`common::built_once`]).
fn built(lens: &Lens, post: &str) -> dc_job::Built {
    common::built_once(&lens.0, &lens.1, post, None, DATE)
}

/// How many lines of `text` say the program is after the glue-up.
fn glued_lines(text: &str) -> usize {
    text.lines().filter(|l| l.contains(GLUED_LINE)).count()
}

/// Acceptance 238, S34: three setups in order, the stock's programs
/// before the glue-up, the male board's, the stock's after it; no
/// setup's programs are split by another's; the after programs hold the
/// flush-up and the Engrave and nothing of before; for a star and a
/// circle.
#[test]
fn glue_up_splits_three_setups_in_order() {
    for star in [true, false] {
        let built = built(&fixture(star, true, true), "grbl");
        let keys: Vec<(Board, Option<Face>, bool)> = built
            .programs
            .iter()
            .map(dc_job::Program::setup_key)
            .collect();
        let mut order: Vec<(Board, Option<Face>, bool)> = keys.clone();
        order.dedup();
        assert_eq!(
            order,
            [
                (Board::Female, None, false),
                (Board::Male, None, false),
                (Board::Female, None, true),
            ],
            "{keys:?}"
        );
        // What each part cuts: the glued programs' operations are the
        // flush-up's copies and the Engrave.
        let generated = built.generated.unwrap();
        let glued = dc_gcode::written_by_setup(&generated);
        let after: Vec<String> = glued
            .iter()
            .filter(|(setup, _)| setup.glued)
            .flat_map(|(_, runs)| runs.iter().map(|r| r.label.naming(r.op.id().as_str())))
            .collect();
        // The rough is written when it has room to cut over the plug
        // (a tool run that cuts nothing is left out, as everywhere).
        let flush = if star {
            vec!["inlay (flush-up, rough)", "inlay (flush-up, finish)"]
        } else {
            vec!["inlay (flush-up, finish)"]
        };
        assert_eq!(after[..after.len() - 1], flush[..], "{after:?}");
        assert_eq!(after.last().map(String::as_str), Some("corner-engrave"));
    }
}

/// Capability 211: the after programs are named `<stem>-glued-<k>-T<n>`,
/// counted from 1, and no other program is.
#[test]
fn after_programs_named_glued() {
    let lens = fixture(true, true, true);
    let built = built(&lens, "grbl");
    let names = dc_job::program_names(&lens.1, "lens", &built.programs);
    let glued: Vec<&String> = names.iter().filter(|n| n.contains("-glued-")).collect();
    assert!(glued.len() >= 2, "{names:?}");
    assert!(glued[0].starts_with("lens-glued-1-T"), "{names:?}");
    for (name, program) in names.iter().zip(&built.programs) {
        assert_eq!(name.contains("-glued-"), program.glued, "{name}");
    }
}

/// Acceptance 238 on six post-processors: the glue-up's header line is
/// in every after program, once, and in no other; every program passed
/// the safety pass (S34 on every written file).
#[test]
fn header_line_only_on_after_programs_six_posts() {
    let lens = fixture(true, true, true);
    for post in POSTS {
        let built = built(&lens, post);
        assert!(built.programs.iter().any(|p| p.glued), "{post}");
        for program in &built.programs {
            assert_eq!(
                glued_lines(&program.text),
                usize::from(program.glued),
                "{post}: {:?}",
                program.setup_key()
            );
        }
    }
}

/// Capability 211: the operator's step, glue in, saw the back to the
/// stock top, put the stock back, is printed between the male board's
/// programs and the stock's after the glue-up, in the export report and
/// on the setup sheet, once.
#[test]
fn operator_step_in_details_and_setup_sheet() {
    let lens = fixture(true, true, true);
    let project = &lens.1;
    let built = built(&lens, "grbl");
    let generated = built.generated.clone().unwrap();
    let step = dc_job::summary::glue_up_instruction(project).unwrap();
    assert!(
        step.contains("Saw the plug's back down to the stock top"),
        "{step}"
    );
    let names = dc_job::program_names(project, "lens", &built.programs);
    let estimates = dc_job::Estimates::new(project, &built.programs, EstimateConfig::default());
    let report = dc_job::report::export_report(
        project,
        &dc_job::report::Written {
            programs: &built.programs,
            outputs: &names,
            split: ProgramSplit::ProjectDefault,
            generated: &generated,
            preview: None,
            switched: &[],
        },
        &estimates,
    );
    let at = report.iter().position(|l| *l == step).expect("the step");
    assert_eq!(report.iter().filter(|l| **l == step).count(), 1);
    // In the list of programs to run, in order: the male board's
    // before it, the glued ones after it.
    let first_glued = report
        .iter()
        .position(|l| l.contains("-glued-1-"))
        .expect("a glued program");
    assert!(
        report[..at].iter().any(|l| l.contains("-male-")) && at < first_glued,
        "{report:#?}"
    );

    let (programs, _) = dc_job::summarize(
        project,
        &generated,
        built.programs.clone(),
        ProgramSplit::ProjectDefault,
        &EstimateConfig::default(),
    );
    let html = dc_job::setup_sheet::render(
        &dc_job::setup_sheet::Sheet {
            project,
            programs: &programs,
            names: &names,
            warnings: &built.findings.warnings,
            split: ProgramSplit::ProjectDefault,
            estimate: EstimateConfig::default(),
            date: DATE,
            version: "test",
        },
        &|label| label.key().to_owned(),
    );
    let escaped = dc_job::setup_sheet::escape(&step);
    assert_eq!(html.matches(&escaped).count(), 1, "{html}");
    assert!(html.find(&escaped).unwrap() < html.find("the stock after the glue-up").unwrap());
}

/// Every run of `lens`, generated whole (once for the file).
fn runs_of(lens: &Lens) -> Vec<EmitOp> {
    built(lens, "grbl").generated.unwrap()
}

/// S34 sabotaged (acceptance 238): the flush-up's rough given a rapid
/// first, straight down over the star's middle to 1 mm under the stock
/// top, and one to just above the pocket's floor as though the plug
/// were air, is refused by the export safety pass as S34, by name: the
/// plug is solid to the stock top after the glue-up. Unsabotaged, the
/// same runs export.
#[test]
fn s34_refuses_rapid_under_top_over_footprint() {
    let lens = fixture(true, true, true);
    let project = lens.1.clone();
    let sound = runs_of(&lens);
    assert!(dc_gcode::emit_programs(&project, &sound, ProgramSplit::ProjectDefault, DATE).is_ok());
    let inlay = project
        .operations
        .iter()
        .find(|o| matches!(o, Operation::Inlay(_)))
        .unwrap()
        .clone();
    let floor = dc_cam::carved::OnSurface::of(&project, &inlay)
        .unwrap()
        .expect("an Inlay on the surface")
        .carved
        .at_mm(MIDDLE)
        .unwrap()
        - D_MM;
    for z in [LENS_STOCK_MM - 1.0, floor + 1.0] {
        let mut runs = sound.clone();
        let rough = runs
            .iter_mut()
            .find(|r| r.label == RunLabel::FlushUp(OperationId::new("rough")))
            .expect("the flush-up's rough");
        let up = LENS_STOCK_MM + 5.0;
        let mut moves = vec![
            Move::rapid(Point3::new(MIDDLE.x, MIDDLE.y, up)),
            Move::rapid(Point3::new(MIDDLE.x, MIDDLE.y, z)),
            Move::rapid(Point3::new(MIDDLE.x, MIDDLE.y, up)),
        ];
        moves.append(&mut rough.toolpath.moves);
        rough.toolpath.moves = moves;
        let err = dc_gcode::emit_programs(&project, &runs, ProgramSplit::ProjectDefault, DATE)
            .unwrap_err();
        assert!(
            matches!(err, ExportError::RapidIntoPlug { z_mm, top_mm, .. }
                if (z_mm - z).abs() < 0.01 && (top_mm - LENS_STOCK_MM).abs() < 1e-9),
            "{z}: {err:?}"
        );
    }
}

/// S34: a flush-up run handed to the emitter before its glue-up (with
/// the Inlay's female after it) is refused by name.
#[test]
fn a_flush_up_before_its_glue_up_is_refused() {
    let lens = fixture(true, true, false);
    let project = lens.1.clone();
    let mut runs = runs_of(&lens);
    let k = runs
        .iter()
        .position(|r| matches!(r.label, RunLabel::FlushUp(_)))
        .unwrap();
    let flush = runs.remove(k);
    runs.insert(0, flush);
    let err =
        dc_gcode::emit_programs(&project, &runs, ProgramSplit::ProjectDefault, DATE).unwrap_err();
    assert!(
        matches!(err, ExportError::FlushUpBeforeGlueUp { ref op } if op.as_str() == "inlay"),
        "{err:?}"
    );
}

/// The `v` of `p` in a Parallel finish's frame at `angle_deg`: across
/// its passes.
fn v_of(p: Point3, angle_deg: f64) -> f64 {
    let (s, c) = angle_deg.to_radians().sin_cos();
    -p.x * s + p.y * c
}

/// Capability 211: the flush-up's finish passes lie on the original
/// finish's lines: every cutting move of it ends on a line the original
/// cuts along, to a micrometre.
#[test]
fn flush_up_lies_on_original_finish_lines() {
    let lens = fixture(true, true, false);
    let project = lens.1.clone();
    let runs = runs_of(&lens);
    let angle = project
        .operations
        .iter()
        .find_map(|o| match o {
            Operation::SurfaceFinish(f) => Some(f.angle_deg),
            _ => None,
        })
        .unwrap();
    let cutting = |label: &RunLabel| -> Vec<Point3> {
        let run = runs.iter().find(|r| &r.label == label).unwrap();
        run.toolpath
            .moves
            .iter()
            .filter(|m| m.feed_mm_min.is_some() && matches!(m.kind, MoveKind::Linear))
            .map(|m| m.to)
            .collect()
    };
    let original = runs
        .iter()
        .find(|r| r.op.id().as_str() == "finish" && r.label == RunLabel::Main)
        .unwrap();
    let lines: Vec<f64> = original
        .toolpath
        .moves
        .windows(2)
        .filter(|w| w[1].feed_mm_min.is_some())
        .filter(|w| (v_of(w[0].to, angle) - v_of(w[1].to, angle)).abs() < 1e-9)
        .map(|w| v_of(w[1].to, angle))
        .collect();
    let flushed = cutting(&RunLabel::FlushUp(OperationId::new("finish")));
    assert!(flushed.len() > 100, "{}", flushed.len());
    let mut on = std::collections::BTreeSet::new();
    for p in &flushed {
        let v = v_of(*p, angle);
        let nearest = lines
            .iter()
            .map(|l| (l - v).abs())
            .fold(f64::INFINITY, f64::min);
        assert!(nearest < 1e-6, "{p:?} is {nearest} mm off every line");
        #[allow(clippy::cast_possible_truncation, reason = "a pass's place")]
        on.insert((v * 1e4).round() as i64);
    }
    assert!(on.len() >= 20, "{} lines", on.len());
}

/// Capability 211: Flush up off writes no flush-up; the glue-up still
/// divides the stock's programs, the Engrave after it.
#[test]
fn flush_up_off_writes_none() {
    let built = built(&fixture(true, false, true), "grbl");
    let generated = built.generated.unwrap();
    assert!(
        !generated
            .iter()
            .any(|r| matches!(r.label, RunLabel::FlushUp(_))),
        "a flush-up was generated"
    );
    let glued: Vec<&dc_job::Program> = built.programs.iter().filter(|p| p.glued).collect();
    assert_eq!(glued.len(), 1);
    assert!(glued[0].text.contains("Engrave"), "{}", glued[0].text);
    assert!(
        !built
            .findings
            .warnings
            .iter()
            .any(|w| w.code.as_deref() == Some(dc_job::GLUE_UP_NOTHING_AFTER_CODE))
    );
}

/// Capability 214: Flush up off and nothing after the Inlay is the
/// warning `glue_up_nothing_after`, at the Inlay's Flush up; with the
/// flush-up on it is not.
#[test]
fn glue_up_with_nothing_after_warns() {
    for (flush, warned) in [(false, true), (true, false)] {
        let built = built(&fixture(true, flush, false), "grbl");
        let found = built
            .findings
            .warnings
            .iter()
            .find(|w| w.code.as_deref() == Some(dc_job::GLUE_UP_NOTHING_AFTER_CODE));
        assert_eq!(found.is_some(), warned, "{:?}", built.findings.warnings);
        if let Some(w) = found {
            assert_eq!(
                w.field.as_deref(),
                Some("operations[inlay].surface.flush_up")
            );
            assert_eq!(w.op.as_ref().map(OperationId::as_str), Some("inlay"));
        }
    }
}

/// Whether `p` is inside one of `regions`, at least `by_mm` in from
/// every edge.
fn well_inside(regions: &[Region], p: Point, by_mm: f64) -> bool {
    regions.iter().any(|r| r.contains_point(p))
        && regions
            .iter()
            .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
            .all(|c| {
                c.polyline()
                    .segments()
                    .all(|s| dc_geometry::point_segment_distance_mm(s, p) > by_mm)
            })
}

/// The stock's simulated heights, cells of `cell_mm`: before the
/// glue-up, just after it, and at the end.
fn simulated(lens: &Lens, cell_mm: f64) -> (Grid, [Heightfield; 3]) {
    let generated = runs_of(lens);
    let planned = plan(&lens.1, &generated, &EstimateConfig::default()).unwrap();
    let board = planned.board(Board::Female).unwrap();
    let at = board
        .runs
        .iter()
        .position(|r| r.label == RunLabel::GlueUp)
        .expect("the glue-up in the plan");
    let grid = Grid::of(board.width_mm, board.height_mm, CellSpec::CellMm(cell_mm)).unwrap();
    let stock = Heightfield::uncut(grid, board.thickness_mm).unwrap();
    let mut kept = Vec::new();
    let mut keep = |runs_cut: usize, field: &Heightfield| {
        if runs_cut == at || runs_cut == at + 1 {
            kept.push(field.clone());
        }
    };
    let last = match build(stock, &board.sim_runs(), 0, &mut keep, &mut |_| true).unwrap() {
        Outcome::Finished(field) => field,
        Outcome::Stopped => panic!("not told to stop"),
    };
    let [before, glued]: [Heightfield; 2] = kept.try_into().unwrap();
    (grid, [before, glued, last])
}

/// The stock as `lens`'s runs leave it, on `grid`.
fn finished_stock(lens: &Lens, grid: Grid) -> Heightfield {
    let generated = runs_of(lens);
    let planned = plan(&lens.1, &generated, &EstimateConfig::default()).unwrap();
    let board = planned.board(Board::Female).unwrap();
    let stock = Heightfield::uncut(grid, board.thickness_mm).unwrap();
    match build(stock, &board.sim_runs(), 0, &mut |_, _| {}, &mut |_| true).unwrap() {
        Outcome::Finished(field) => field,
        Outcome::Stopped => panic!("not told to stop"),
    }
}

/// Capability 212: in the simulation the pocket is empty before the
/// stop, `D` below the lens at the star's middle; just after it every
/// cell of the plug's footprint stands at the stock top; at the end the
/// flush-up has cut it down again.
#[test]
fn simulation_plug_solid_after_stop() {
    let lens = fixture(true, true, false);
    let project = lens.1.clone();
    let inlay = match project.operations.last().unwrap() {
        Operation::Inlay(inlay) => inlay.clone(),
        _ => unreachable!(),
    };
    let footprint = footprint_of(&project, &inlay).unwrap();
    let (grid, [before, glued, last]) = simulated(&lens, 0.25);
    let c = dc_cam::carved::OnSurface::of(&project, &Operation::Inlay(inlay))
        .unwrap()
        .unwrap()
        .carved;
    let middle = (0..grid.ny())
        .flat_map(|j| (0..grid.nx()).map(move |i| (i, j)))
        .min_by(|a, b| {
            let d = |c: &(u32, u32)| grid.centre(c.0, c.1).distance_to(MIDDLE);
            d(a).total_cmp(&d(b))
        })
        .unwrap();
    let floor = c.at_mm(grid.centre(middle.0, middle.1)).unwrap() - D_MM;
    let z_before = before.z_mm(middle.0, middle.1).unwrap();
    assert!(
        (z_before - floor).abs() < 0.1,
        "the pocket before the stop: {z_before} for a floor at {floor}"
    );
    let mut cells = 0;
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            let p = grid.centre(i, j);
            if well_inside(&footprint, p, 0.3) {
                assert!(
                    (glued.z_mm(i, j).unwrap() - LENS_STOCK_MM).abs() < 1e-12,
                    "{p:?} after the stop"
                );
                cells += 1;
            }
        }
    }
    assert!(cells > 5000, "{cells}");
    // 10 mm from the middle the lens is 0.46 mm below the stock top.
    let off = (0..grid.ny())
        .flat_map(|j| (0..grid.nx()).map(move |i| (i, j)))
        .min_by(|a, b| {
            let at = Point::new(MIDDLE.x + 10.0, MIDDLE.y);
            let d = |c: &(u32, u32)| grid.centre(c.0, c.1).distance_to(at);
            d(a).total_cmp(&d(b))
        })
        .unwrap();
    assert!((glued.z_mm(off.0, off.1).unwrap() - LENS_STOCK_MM).abs() < 1e-12);
    let z_last = last.z_mm(off.0, off.1).unwrap();
    assert!(
        z_last < LENS_STOCK_MM - 0.3,
        "the flush-up cut nothing: {z_last}"
    );
}

/// Acceptance 238: after the flush-up the simulated surface over the
/// plug's footprint is the lens as its own finish leaves it (with no
/// inlay), within the finish's bound above it (0.10 mm, acceptance 178)
/// and never below it by more than 0.01 mm: the plug ends flush.
#[test]
fn flush_up_surface_is_the_lens_within_bound() {
    for star in [true, false] {
        let lens = fixture(star, true, false);
        let project = &lens.1;
        let inlay = match project.operations.last().unwrap() {
            Operation::Inlay(inlay) => inlay.clone(),
            _ => unreachable!(),
        };
        let footprint = footprint_of(project, &inlay).unwrap();
        let (grid, [_, _, last]) = simulated(&lens, 0.1);
        // The lens as its own rough and finish leave it, with no inlay:
        // the same project for either design.
        let mut relief = project.clone();
        relief.operations.pop();
        let finished = finished_stock(&("lens relief".to_owned(), relief), grid);
        let (mut cells, mut above, mut below) = (0, 0.0_f64, 0.0_f64);
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                let p = grid.centre(i, j);
                if !well_inside(&footprint, p, 0.2) {
                    continue;
                }
                let want = finished.z_mm(i, j).unwrap();
                let z = last.z_mm(i, j).unwrap();
                above = above.max(z - want);
                below = below.max(want - z);
                cells += 1;
            }
        }
        let text = format!(
            "flush-up: {cells} cells over the footprint, at most {above:.4} mm above the finished lens and {below:.4} mm below\n"
        );
        eprint!("{text}");
        assert!(cells > 10_000, "{cells}");
        assert!(above <= 0.10, "{above}");
        assert!(below <= 0.01, "{below}");
    }
}

/// The flush-up's project after the glue-up keeps every operation but
/// the copies as drawn, and bounds the copies by its area, the plug's
/// footprint grown by the finish cutter's diameter.
#[test]
fn flush_up_copies_are_bounded_by_the_area() {
    let project = lens_inlay(star_design(), true, true);
    let inlay = match &project.operations[2] {
        Operation::Inlay(inlay) => inlay.clone(),
        _ => unreachable!(),
    };
    let flush = flush_of(&project, &inlay).unwrap();
    assert_eq!(
        flush.copies,
        [OperationId::new("rough"), OperationId::new("finish")]
    );
    for (drawn, after) in project.operations.iter().zip(&flush.project.operations) {
        let copied = flush.copies.contains(drawn.id());
        assert_eq!(drawn == after, !copied, "{}", drawn.id());
    }
    let footprint_area: f64 = flush.footprint.iter().map(Region::area_mm2).sum();
    let area: f64 = flush.area.iter().map(Region::area_mm2).sum();
    assert!(area > footprint_area + 100.0, "{area} {footprint_area}");
}

/// The lens cut from below in a two-sided stock (F4-6): the model seen
/// from the bottom, standing on the stock's bottom face, and its rough,
/// finish and the Inlay on the bottom side. Its bottom side's view is
/// the lens as cut from the top, the star being its own mirror image.
fn lens_from_below(flush: bool) -> Project {
    let mut project = lens_inlay(star_design(), flush, false);
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    for model in &mut project.models {
        model.seen_from = Face::Bottom;
    }
    for instance in &mut project.instances {
        if instance.id.as_str() == "relief" {
            let height = instance.z_top_mm.unwrap() - instance.z_bottom_mm.unwrap();
            instance.z_bottom_mm = Some(0.0);
            instance.z_top_mm = Some(height);
        }
    }
    for op in &mut project.operations {
        match op {
            Operation::SurfaceRough(o) => o.face = Face::Bottom,
            Operation::SurfaceFinish(o) => o.face = Face::Bottom,
            Operation::Inlay(o) => o.face = Face::Bottom,
            _ => {}
        }
    }
    project
}

/// F4-6 on six post-processors: an Inlay on the model's surface on the
/// bottom side has its glue-up among the bottom side's programs, the
/// bottom's before, the male board's, the bottom's after, each after
/// program saying both its side and the glue-up; and on the top side of
/// a two-sided stock, the top's before, the male board's and the top's
/// after.
#[test]
fn two_sided_inlay_on_each_face() {
    let mut on_top = lens_inlay(star_design(), true, false);
    on_top.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    for (project, face) in [(lens_from_below(true), Face::Bottom), (on_top, Face::Top)] {
        let lens = (format!("two-sided {face:?}"), project);
        let project = &lens.1;
        for post in POSTS {
            let built = built(&lens, post);
            let mut order: Vec<(Board, Option<Face>, bool)> = built
                .programs
                .iter()
                .map(dc_job::Program::setup_key)
                .collect();
            order.dedup();
            assert_eq!(
                order,
                [
                    (Board::Female, Some(face), false),
                    (Board::Male, None, false),
                    (Board::Female, Some(face), true),
                ],
                "{post} {face:?}"
            );
            let side = match face {
                Face::Top => "Side 1 of 2: top",
                Face::Bottom => "Side 2 of 2: bottom",
            };
            for program in built.programs.iter().filter(|p| p.glued) {
                assert_eq!(glued_lines(&program.text), 1, "{post}");
                assert!(program.text.contains(side), "{post}");
            }
            let names = dc_job::program_names(project, "lens", &built.programs);
            assert!(
                names
                    .iter()
                    .any(|n| n.starts_with(&format!("lens-{}-glued-1-", face.as_str()))),
                "{names:?}"
            );
        }
    }
}

/// The male-face match of slice 56 sabotaged: the male's V-bit run made
/// from a project whose lens stands 1 mm off where it is drawn, so its
/// face is not the carved surface turned over, is refused by the export
/// safety pass against the project as drawn, as S35, by name.
#[test]
fn s35_refuses_a_male_carved_on_another_face() {
    let lens = fixture(true, true, false);
    let project = lens.1.clone();
    let mut moved = project.clone();
    for instance in &mut moved.instances {
        if instance.id.as_str() == "relief" {
            instance.transform = instance.transform.then(Transform::translate(1.0, 0.0));
        }
    }
    let male_v_bit = |runs: Vec<EmitOp>| -> Vec<EmitOp> {
        runs.into_iter()
            .filter(|r| r.board == Board::Male && r.label == RunLabel::Main)
            .collect()
    };
    let sound = male_v_bit(runs_of(&lens));
    assert_eq!(sound.len(), 1);
    assert!(dc_gcode::emit(&project, &sound, DATE).is_ok());
    // The moved project's male board alone.
    let sabotaged = male_v_bit(
        dc_job::build_board(
            &moved,
            ProgramSplit::ProjectDefault,
            DATE,
            Some(Board::Male),
        )
        .generated
        .unwrap(),
    );
    assert_eq!(sabotaged.len(), 1);
    let err = dc_gcode::emit(&project, &sabotaged, DATE).unwrap_err();
    assert!(
        matches!(&err, ExportError::OutsideCarve { op, .. } if op.as_str() == "inlay"),
        "{err:?}"
    );
}

/// Stop after with a glue-up (stop-after spec, capability 239,
/// acceptance 267): a stop on the operation before the Inlay ends the
/// stock's program there, before the glue-up, and the Inlay's first
/// program names it; a stop on the Inlay itself adds no program, and the
/// first program after the glue-up carries its note.
#[test]
fn stops_compose_with_the_glue_up() {
    let (_, base) = fixture(true, true, true);
    let plain = built(&fixture(true, true, true), "grbl");
    let inlay_at = base
        .operations
        .iter()
        .position(|o| matches!(o, Operation::Inlay(_)))
        .unwrap();
    let stop = Some(dc_project::StopAfter {
        note: "Check the relief".into(),
    });
    // Before the Inlay.
    let mut before = base.clone();
    before.operations[inlay_at - 1] = before.operations[inlay_at - 1]
        .clone()
        .with_stop_after(stop.clone());
    let stopped = built(
        &("lens stop before inlay".to_owned(), before.clone()),
        "grbl",
    );
    // Each tool of the lens is a program of its own already, so the stop
    // ends one that ended anyway; the program after it says so.
    assert_eq!(stopped.programs.len(), plain.programs.len());
    let keys = |b: &dc_job::Built| -> Vec<(Board, Option<Face>, bool)> {
        let mut keys: Vec<_> = b.programs.iter().map(dc_job::Program::setup_key).collect();
        keys.dedup();
        keys
    };
    assert_eq!(keys(&stopped), keys(&plain));
    let with_stop: Vec<usize> = stopped
        .programs
        .iter()
        .enumerate()
        .filter(|(_, p)| p.stop.is_some())
        .map(|(k, _)| k)
        .collect();
    assert_eq!(with_stop.len(), 1);
    let after_stop = &stopped.programs[with_stop[0]];
    assert_eq!(after_stop.setup_key(), (Board::Female, None, false));
    assert_eq!(
        after_stop.stop.as_ref().unwrap().op,
        *before.operations[inlay_at - 1].id()
    );
    // On the Inlay.
    let mut on_inlay = base.clone();
    on_inlay.operations[inlay_at] = on_inlay.operations[inlay_at].clone().with_stop_after(stop);
    let stopped = built(&("lens stop on inlay".to_owned(), on_inlay), "grbl");
    assert_eq!(stopped.programs.len(), plain.programs.len());
    let first_glued = stopped.programs.iter().find(|p| p.glued).unwrap();
    assert_eq!(
        first_glued.stop.as_ref().map(|s| s.note.as_str()),
        Some("Check the relief")
    );
    assert_eq!(
        stopped.programs.iter().filter(|p| p.stop.is_some()).count(),
        1
    );
}
