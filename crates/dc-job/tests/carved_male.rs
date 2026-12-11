// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Acceptance 236 on written programs and the simulated board
//! (carved-inlay addendum, slice 56, S35): the male of the star inlaid
//! into the generated lens exports on six post-processors through the
//! safety pass; its simulated face is the carved surface turned over,
//! `K − C` through `W`, and outside the area the board is uncut; moving
//! the star and the lens together changes no male program by a byte; a
//! board too thin is a Problem, not a cut.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_cam::carved::male::male_of;
use dc_cam::test_support::relief::{MIDDLE, lens, place, star};
use dc_geometry::{Point, Transform};
use dc_job::sim::{CellSpec, Grid, Heightfield, Outcome, build};
use dc_job::simulate::plan;
use dc_job::{EstimateConfig, ProgramSplit};
use dc_project::test_support::sample_inlay;
use dc_project::{
    Board, ClearanceStrategy, ClearingPass, CutDirection, Entry, InlayOp, InlaySurface, InstanceId,
    Operation, OperationId, PostProcessorRef, Project, ToolId,
};

const DATE: &str = "2026-12-11";
const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

/// The male board's thickness, mm.
const BOARD_MM: f64 = 19.0;

/// The lens with the star on it and an Inlay of it on the surface, 3 mm
/// deep, glue gap 0.5 mm, plug 3 mm, margin 5 mm, the 30° V-bit and a
/// 3.175 mm end mill clearing pass, its male board `BOARD_MM` thick.
fn lens_inlay() -> (Project, InlayOp) {
    let mut project = lens();
    place(
        &mut project,
        "star",
        None,
        vec![star(Point::new(0.0, 0.0), 30.0)],
        Transform::translate(MIDDLE.x, MIDDLE.y),
        None,
    );
    let mut inlay = InlayOp {
        id: OperationId::new("inlay"),
        targets: vec![InstanceId::new("star")],
        tool: ToolId::new("t3"),
        depth_mm: Some(3.0),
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
            clean_up_mm: Some(0.5),
            flush_up: true,
        }),
        ..sample_inlay()
    };
    inlay.male_board.thickness_mm = Some(BOARD_MM);
    project.operations.push(Operation::Inlay(inlay.clone()));
    (project, inlay)
}

/// The male board's programs of `project` on `post`, through the safety
/// pass, with no error.
fn male_programs(project: &Project, post: &str) -> Vec<dc_job::Program> {
    let mut project = project.clone();
    project.post_processor = PostProcessorRef::latest(post).unwrap();
    let built = dc_job::build_board(
        &project,
        ProgramSplit::ProjectDefault,
        DATE,
        Some(Board::Male),
    );
    assert!(
        built.findings.errors.is_empty(),
        "{post}: {:?}",
        built.findings.errors
    );
    assert!(!built.programs.is_empty(), "{post}");
    built.programs
}

/// The Z words of `text`, in the program's units.
fn z_words(text: &str) -> Vec<f64> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with(['(', ';']))
        .flat_map(|l| l.split_whitespace())
        .filter_map(|w| w.strip_prefix('Z'))
        .filter_map(|n| n.parse::<f64>().ok())
        .collect()
}

/// Acceptance 236 and S35 on six post-processors: the male board's
/// programs (the relief's rough and finish over the plug's face, the
/// clearing pass, the V-bit and the clean-up pass) export, every one
/// through the safety pass, and none goes below the board's floor under
/// the plug: work zero at the board's top, the face, the walls and the
/// floor, and the clean-up, `rise + (D − G) + P + c` down at most.
#[test]
fn male_emitted_on_six_posts() {
    let (project, inlay) = lens_inlay();
    let male = male_of(&project, &inlay).unwrap();
    let deepest = (male.c_range_mm.1 - male.c_range_mm.0) + 2.5 + 3.0 + 0.5;
    for post in POSTS {
        let programs = male_programs(&project, post);
        for program in &programs {
            let inches = program.text.contains("G20");
            let scale = if inches { 25.4 } else { 1.0 };
            let lowest = z_words(&program.text)
                .into_iter()
                .fold(f64::INFINITY, f64::min)
                * scale;
            assert!(
                lowest >= -deepest - 1e-3,
                "{post}: {lowest} below {deepest}"
            );
        }
    }
}

/// Capability 209 on written programs: moving the star and the lens
/// together by (17, −9) mm changes no male program by a byte.
#[test]
fn moving_star_and_lens_together_changes_no_male_program() {
    let (project, _) = lens_inlay();
    let mut moved = project.clone();
    for instance in &mut moved.instances {
        instance.transform = instance.transform.then(Transform::translate(17.0, -9.0));
    }
    for post in ["grbl", "linuxcnc"] {
        let here = male_programs(&project, post);
        let there = male_programs(&moved, post);
        assert_eq!(here.len(), there.len(), "{post}");
        for (a, b) in here.iter().zip(&there) {
            assert!(a.text == b.text, "{post}: a program differs");
        }
    }
}

/// The male board after its programs, simulated in cells of `cell_mm`.
fn simulated_male(project: &Project, cell_mm: f64) -> (Grid, Heightfield) {
    let built = dc_job::build_board(
        project,
        ProgramSplit::ProjectDefault,
        DATE,
        Some(Board::Male),
    );
    assert!(built.findings.errors.is_empty(), "{:?}", built.findings);
    let generated = built.generated.unwrap();
    let planned = plan(project, &generated, &EstimateConfig::default()).unwrap();
    let board = planned.board(Board::Male).expect("the male board");
    let grid = Grid::of(board.width_mm, board.height_mm, CellSpec::CellMm(cell_mm)).unwrap();
    let stock = Heightfield::uncut(grid, board.thickness_mm).unwrap();
    match build(stock, &board.sim_runs(), 0, &mut |_, _| {}, &mut |_| true).unwrap() {
        Outcome::Finished(field) => (grid, field),
        Outcome::Stopped => panic!("not told to stop"),
    }
}

/// Acceptance 236: the simulated male board's face over the area, where
/// the carve does not reach (past the band, and on the plug well in
/// from its walls), is `K − C` through `W`: within the finish's 0.10 mm
/// above it and never below it by more than 0.01 mm. Outside the area,
/// past the reach of the rough's cutter, the board is uncut.
#[test]
fn simulated_male_face_is_the_inverse_surface() {
    let (project, inlay) = lens_inlay();
    let male = male_of(&project, &inlay).unwrap();
    let (grid, field) = simulated_male(&project, 0.1);
    // The star, and the area's outlines, on the stock, as polygons.
    let star_points: Vec<Point> = star(MIDDLE, 30.0)
        .vertices()
        .iter()
        .map(|v| v.point())
        .collect();
    let area: Vec<Vec<Point>> = male
        .area
        .iter()
        .map(|r| {
            r.outer()
                .polyline()
                .with_arcs_flattened(0.01)
                .vertices()
                .iter()
                .map(|v| v.point())
                .collect()
        })
        .collect();
    // In `polygon` at least `by_mm` from its edge; within `by_mm` of it
    // or in it.
    let inside = |p: Point, by_mm: f64, polygon: &[Point]| {
        contains(polygon, p) && edge_distance(polygon, p) > by_mm
    };
    let near = |p: Point, polygon: &[Point], by_mm: f64| {
        contains(polygon, p) || edge_distance(polygon, p) <= by_mm
    };
    let w_dg = 2.5 * 15.0_f64.to_radians().tan();
    let (mut face_points, mut uncut_points, mut worst_above, mut worst_below) =
        (0, 0, 0.0_f64, 0.0_f64);
    for j in (0..grid.ny()).step_by(3) {
        for i in (0..grid.nx()).step_by(3) {
            let q = grid.centre(i, j);
            let p = male.board.w_inverse(q);
            let z = field.z_mm(i, j).unwrap();
            if !area.iter().any(|a| near(p, a, 3.175 + 0.3)) {
                assert!((z - BOARD_MM).abs() < 1e-9, "{q:?} cut to {z}");
                uncut_points += 1;
                continue;
            }
            // Over the face alone: in the area, where the finish's ball
            // reaches with its tip (its centre stays a radius inside the
            // area's edge), and either past the band or on the plug.
            let in_area = area.iter().any(|a| inside(p, 3.175 / 2.0 + 0.5, a));
            let past_band = !near(p, &star_points, 5.0 + 0.5);
            let on_plug = inside(p, w_dg + 0.3, &star_points);
            if !(in_area && (past_band || on_plug)) {
                continue;
            }
            let want = male.face_at(q).unwrap();
            worst_above = worst_above.max(z - want);
            worst_below = worst_below.max(want - z);
            face_points += 1;
        }
    }
    eprintln!(
        "male face: {face_points} cells, at most {worst_above:.4} mm above K − C and {worst_below:.4} mm below; {uncut_points} uncut cells outside"
    );
    assert!(face_points > 1000, "{face_points}");
    assert!(uncut_points > 1000, "{uncut_points}");
    assert!(worst_above <= 0.10, "{worst_above}");
    assert!(worst_below <= 0.01, "{worst_below}");
}

/// Whether `p` is inside the closed polygon `points` (even-odd).
fn contains(points: &[Point], p: Point) -> bool {
    let mut inside = false;
    for k in 0..points.len() {
        let (a, b) = (points[k], points[(k + 1) % points.len()]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

/// How far `p` is from the closed polygon `points`' edge, mm.
fn edge_distance(points: &[Point], p: Point) -> f64 {
    (0..points.len())
        .map(|k| {
            let (a, b) = (points[k], points[(k + 1) % points.len()]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 {
                (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            p.distance_to(Point::new(a.x + dx * t, a.y + dy * t))
        })
        .fold(f64::INFINITY, f64::min)
}

/// Capability 209 and 214 on the pipeline: a male board 1 mm thinner
/// than the plug needs is the error that names both figures, and no
/// male program is written.
#[test]
fn a_male_board_too_thin_is_a_problem_not_a_cut() {
    let (mut project, inlay) = lens_inlay();
    let needed = male_of(&project, &inlay).unwrap().needed_thickness_mm;
    for op in &mut project.operations {
        if let Operation::Inlay(i) = op {
            i.male_board.thickness_mm = Some(needed - 1.0);
        }
    }
    let built = dc_job::build_board(
        &project,
        ProgramSplit::ProjectDefault,
        DATE,
        Some(Board::Male),
    );
    assert!(built.programs.is_empty());
    assert!(
        built.findings.errors.iter().any(|f| f
            .message
            .contains(&format!("at least {needed:.2} mm thick"))
            && f.message.contains(&format!("{:.2} mm", needed - 1.0))),
        "{:?}",
        built.findings.errors
    );
}
