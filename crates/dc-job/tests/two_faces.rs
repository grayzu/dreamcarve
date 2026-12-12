// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The stock from both faces (two-sided functional spec, capability 166,
//! acceptance 203 and 204; `docs/specs/phase-7/two-sided-design.md`,
//! "Test plan → The stock from both faces (slice 31)"): the plan's turn,
//! a field a face, the solid between them, the design and the
//! comparison of each face, playback through the turn, and the written
//! bottom programs cut into turned stock.
//!
//! The plaque is cut with 2.5D operations on both sides. The ball in
//! its block and the spoon are cut with a Surface Rough and a Surface
//! Finish from each side (slice 28), with no tab; the ball is cut
//! again with four model tabs (slice 29), which are what hold it.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "counts of cells on a board a few hundred cells across"
)]

mod common;

use dc_project::Depth;
use std::sync::Arc;

use dc_gcode::parse::{MachineMove, MotionKind};
use dc_gcode::transform::MachineTransform;
use dc_geometry::mesh::shapes::{self, TwoFaced};
use dc_geometry::{Point, Point3, Polyline, Transform, assert_approx_eq};
use dc_job::sim::{
    CellSpec, Checkpoints, GOUGE_MM, Grid, Heightfield, Outcome, Playback, SimMove, SimRun, Solid,
    Timeline, UNCUT_MM, build, compare, facts,
};
use dc_job::simulate::{BoardPlan, bounds_turned, design, design_on, plan};
use dc_job::{EmitOp, EstimateConfig, Program, ProgramSplit};
use dc_project::test_support::{sample_drill, sample_pocket, sample_project};
use dc_project::{
    Board, DefinitionId, Face, FeatureDefinition, FeatureInstance, Flip, InstanceId, ModelTab,
    Operation, OperationId, PostProcessorRef, Project, Sides, Stock, TabId, Turn,
};

use common::{DATE, SPOON_AT, ball_in_block, load_dcv, repo_root, spoon_in_block};

/// The stock: whole numbers, and a whole number of cells of [`CELL_MM`]
/// each way, so the two faces' cells line up exactly.
const W: f64 = 100.0;
const H: f64 = 60.0;
const T: f64 = 18.0;
const CELL_MM: f64 = 0.25;

const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];

/// The part `i1`, as its corners.
const PART: (f64, f64, f64, f64) = (10.0, 12.0, 60.0, 42.0);
/// The hole `i2`.
const HOLE: Point = Point { x: 22.0, y: 22.0 };
/// The pocket `i3`, as its corners. It is not its own mirror image
/// for either flip.
const POCKET: (f64, f64, f64, f64) = (30.0, 26.0, 54.0, 38.0);
/// A place in the pocket whose mirror image is outside it for both
/// flips.
const IN_POCKET: Point = Point { x: 32.0, y: 37.0 };
/// The sample end mill's radius, mm.
const TOOL_RADIUS_MM: f64 = 3.175;

/// The mirror of the bottom side, written out here and nowhere taken
/// from the engine.
fn by_hand(flip: Flip, p: Point) -> Point {
    match flip {
        Flip::LeftToRight => Point::new(W - p.x, p.y),
        Flip::FrontToBack => Point::new(p.x, H - p.y),
    }
}

/// A two-sided stock turned over by `flip`, with no operation: the part
/// `i1`, the hole `i2` and the pocket `i3`, and the sample end mill
/// `t1`.
fn plaque(flip: Flip) -> Project {
    let mut project = sample_project();
    project.name = "Plaque".into();
    project.stock = Stock {
        width_mm: W,
        height_mm: H,
        thickness_mm: Some(T),
        sides: Sides::Two { flip },
    };
    project.operations.clear();
    project.definitions.clear();
    project.instances.clear();
    let shapes = [
        (
            "1",
            Polyline::rect(Point::new(0.0, 0.0), 50.0, 30.0),
            (PART.0, PART.1),
        ),
        (
            "2",
            Polyline::circle(Point::new(0.0, 0.0), 4.0),
            (HOLE.x, HOLE.y),
        ),
        (
            "3",
            Polyline::rect(Point::new(0.0, 0.0), 24.0, 12.0),
            (POCKET.0, POCKET.1),
        ),
    ];
    for (n, profile, at) in shapes {
        let definition = DefinitionId::new(format!("d{n}"));
        project.definitions.insert(
            definition.clone(),
            FeatureDefinition {
                id: definition.clone(),
                name: format!("Shape {n}"),
                shape: None,
                profiles: vec![profile],
                model: None,
            },
        );
        project.instances.push(FeatureInstance {
            id: InstanceId::new(format!("i{n}")),
            definition,
            transform: Transform::translate(at.0, at.1),
            name: format!("Shape {n}"),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: None,
            z_bottom_mm: None,
        });
    }
    project
}

/// A Pocket of the pocket `i3`, `depth_mm` deep, from `face`.
fn pocket(id: &str, depth_mm: f64, face: Face) -> Operation {
    let mut op = sample_pocket();
    op.id = OperationId::new(id);
    op.name = format!("Pocket {id}");
    op.targets = vec![InstanceId::new("i3")];
    op.depth = Some(Depth::Mm(depth_mm));
    op.face = face;
    Operation::Pocket(op)
}

/// A Drill of the hole `i2`, `depth_mm` deep, from `face`.
fn drill(id: &str, depth_mm: f64, face: Face) -> Operation {
    let mut op = sample_drill();
    op.id = OperationId::new(id);
    op.name = format!("Drill {id}");
    op.targets = vec![InstanceId::new("i2")];
    op.depth = Some(Depth::Mm(depth_mm));
    op.face = face;
    Operation::Drill(op)
}

/// The sample's Profile round the part `i1`, through the stock, from
/// `face`: outside, four tabs 2 mm high.
fn profile(id: &str, face: Face) -> dc_project::ProfileOp {
    let Some(Operation::Profile(mut op)) = sample_project().operations.into_iter().next() else {
        panic!("the sample project starts with a Profile");
    };
    op.id = OperationId::new(id);
    op.name = format!("Profile {id}");
    op.targets = vec![InstanceId::new("i1")];
    op.depth = Some(Depth::Mm(T));
    op.face = face;
    op
}

fn with(mut project: Project, operations: Vec<Operation>) -> Project {
    project.operations = operations;
    project
}

/// The runs of a project that builds with no error.
fn generated(project: &Project) -> Vec<EmitOp> {
    let built = dc_job::build(project, ProgramSplit::ProjectDefault, DATE);
    assert!(!built.findings.has_errors(), "{:?}", built.findings.errors);
    built.generated.expect("a project with no error generates")
}

/// The plaque's stock as `runs` leave it on `grid`.
fn cut_runs(grid: Grid, runs: &[SimRun]) -> Heightfield {
    cut_stock(grid, T, runs)
}

/// A stock `thickness_mm` thick as `runs` leave it on `grid`.
fn cut_stock(grid: Grid, thickness_mm: f64, runs: &[SimRun]) -> Heightfield {
    let stock = Heightfield::uncut(grid, thickness_mm).unwrap();
    match build(stock, runs, 0, &mut |_, _| {}, &mut |_| true).unwrap() {
        Outcome::Finished(field) => field,
        Outcome::Stopped => panic!("not told to stop"),
    }
}

/// A two-sided project cut: its runs, its stock's plan, and a field a
/// face, each cut by its own side's runs in its own side's frame.
struct Cut {
    generated: Vec<EmitOp>,
    board: BoardPlan,
    grid: Grid,
    top: Heightfield,
    bottom: Heightfield,
    turn: Turn,
}

impl Cut {
    fn of(project: &Project) -> Self {
        Self::from_runs(project, generated(project))
    }

    fn from_runs(project: &Project, generated: Vec<EmitOp>) -> Self {
        Self::on_cells(project, generated, CELL_MM)
    }

    /// As [`Cut::from_runs`], on the project's own stock in cells of
    /// `cell_mm`.
    fn on_cells(project: &Project, generated: Vec<EmitOp>, cell_mm: f64) -> Self {
        let plan = plan(project, &generated, &EstimateConfig::default()).expect("it plans");
        let board = plan.board(Board::Female).expect("the stock is cut").clone();
        let stock = &project.stock;
        let thickness_mm = stock.thickness_mm.expect("a thickness");
        let grid = Grid::of(stock.width_mm, stock.height_mm, CellSpec::CellMm(cell_mm)).unwrap();
        let top = cut_stock(grid, thickness_mm, &board.face_runs(Face::Top));
        let bottom = cut_stock(grid, thickness_mm, &board.face_runs(Face::Bottom));
        Self {
            generated,
            board,
            grid,
            top,
            bottom,
            turn: Turn::of(project).expect("two sides"),
        }
    }

    fn solid(&self) -> Solid<'_> {
        Solid::new(&self.top, &self.bottom, &self.turn).expect("two faces of one stock")
    }

    fn field(&self, face: Face) -> &Heightfield {
        match face {
            Face::Top => &self.top,
            Face::Bottom => &self.bottom,
        }
    }

    /// The top-face cell that holds the project point `p`.
    fn cell(&self, p: Point) -> (u32, u32) {
        self.grid.cell_at(p).expect("on the stock")
    }
}

/// The pocket as the end mill leaves it: its rectangle with corners
/// rounded to the tool's radius. Its area, mm², and its rim's length,
/// mm.
fn pocket_area_and_rim() -> (f64, f64) {
    let (w, h, r) = (POCKET.2 - POCKET.0, POCKET.3 - POCKET.1, TOOL_RADIUS_MM);
    let pi = std::f64::consts::PI;
    (
        w * h - (4.0 - pi) * r * r,
        2.0 * (w + h) - 8.0 * r + 2.0 * pi * r,
    )
}

fn within(rect: (f64, f64, f64, f64), by_mm: f64, p: Point) -> bool {
    p.x >= rect.0 - by_mm && p.x <= rect.2 + by_mm && p.y >= rect.1 - by_mm && p.y <= rect.3 + by_mm
}

/// A project with one side plans and is asked exactly as it was: its
/// plan has no turn, every run is the top's, the plan of its top face
/// is the plan, `design_on` the top is `design`, and nothing is asked of
/// a bottom it does not have. (That its fields, reports and pictures
/// are what they were is held by the committed reports and pictures of
/// `dreamcarve`'s `tests/cli/simulate.rs` and by `tests/simulate.rs`,
/// none of which this slice changes.)
#[test]
fn a_one_sided_project_plans_and_is_asked_as_before() {
    for name in ["plaque", "sign", "dc"] {
        let project = load_dcv(
            &repo_root()
                .join("tests/fixtures")
                .join(format!("{name}.dcv")),
        );
        let runs = generated(&project);
        let plan = plan(&project, &runs, &EstimateConfig::default()).unwrap();
        for board in &plan.boards {
            assert_eq!(board.turn, None, "{name}");
            assert!(board.runs.iter().all(|run| run.face == Face::Top), "{name}");
            assert_eq!(board.faces(), [Face::Top], "{name}");
            assert_eq!(&board.on_face(Face::Top), board, "{name}");
            assert_eq!(board.face_runs(Face::Top), board.sim_runs(), "{name}");
            assert!(board.face_runs(Face::Bottom).is_empty(), "{name}");
            assert_eq!(
                board.cut_on(Face::Top, 1),
                1.min(board.runs.len()),
                "{name}"
            );
            assert_eq!(board.cut_on(Face::Bottom, usize::MAX), 0, "{name}");
            let grid = Grid::of(board.width_mm, board.height_mm, CellSpec::CellMm(0.5)).unwrap();
            let asked = design(&project, board, &runs, grid);
            assert_eq!(design_on(&project, board, &runs, grid, Face::Top), asked);
            let below = design_on(&project, board, &runs, grid, Face::Bottom);
            assert!(
                below
                    .heights()
                    .iter()
                    .all(|z| z.to_bits() == board.thickness_mm.to_bits())
                    && below.kept().is_empty(),
                "{name}: a project with one side asks nothing of a bottom"
            );
        }
    }
}

/// The plan of a two-sided stock is the top side's runs, the turn, then
/// the bottom side's, whatever the order of the list; each run is of
/// its side and in its side's frame; and a side's part of the plan is
/// that side's runs alone.
#[test]
fn the_plan_has_the_turn_between_the_sides() {
    for flip in FLIPS {
        // The bottom's pocket is first in the list.
        let project = with(
            plaque(flip),
            vec![
                pocket("o1", 5.0, Face::Bottom),
                drill("o2", 7.0, Face::Top),
                drill("o3", 7.0, Face::Bottom),
                pocket("o4", 5.0, Face::Top),
            ],
        );
        let cut = Cut::of(&project);
        let ops: Vec<(String, Face)> = cut
            .board
            .runs
            .iter()
            .map(|run| (run.op.to_string(), run.face))
            .collect();
        let named = |id: &str, face| (id.to_owned(), face);
        assert_eq!(
            ops,
            [
                named("o2", Face::Top),
                named("o4", Face::Top),
                named("o1", Face::Bottom),
                named("o3", Face::Bottom)
            ],
            "{flip:?}"
        );
        assert_eq!(cut.board.turn, Some(2));
        assert_eq!(cut.board.faces(), [Face::Top, Face::Bottom]);
        // A run's place in the project's list is kept through the view.
        let places: Vec<usize> = cut.board.runs.iter().map(|run| run.op_index).collect();
        assert_eq!(places, [1, 3, 0, 2]);
        for face in [Face::Top, Face::Bottom] {
            let on_face = cut.board.on_face(face);
            assert_eq!(on_face.turn, None);
            assert_eq!(on_face.runs.len(), 2);
            assert!(on_face.runs.iter().all(|run| run.face == face));
            assert_eq!(on_face.sim_runs(), cut.board.face_runs(face));
        }
        assert_eq!(cut.board.cut_on(Face::Top, 1), 1);
        assert_eq!(cut.board.cut_on(Face::Bottom, 1), 0);
        assert_eq!(cut.board.cut_on(Face::Top, 3), 2);
        assert_eq!(cut.board.cut_on(Face::Bottom, 3), 1);
        // The bottom's moves are in the bottom's frame: its pocket's
        // cuts are inside the mirror image of the pocket, at its depth
        // below the face that is up.
        let a = by_hand(flip, Point::new(POCKET.0, POCKET.1));
        let b = by_hand(flip, Point::new(POCKET.2, POCKET.3));
        let mirrored = (a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y));
        let pocket_run = &cut.board.planned_on(Face::Bottom)[0];
        let mut cuts = 0;
        for mv in pocket_run.sim.moves.iter().filter(|mv| mv.cuts()) {
            assert!(
                within(mirrored, -TOOL_RADIUS_MM + 1e-6, mv.to.xy()),
                "{mv:?}"
            );
            assert!(mv.to.z >= T - 5.0 - 1e-9);
            cuts += 1;
        }
        assert!(cuts > 8);
        // A run on the bottom is another cut than the same run on the
        // top: its key differs.
        let moved = with(plaque(flip), vec![pocket("o1", 5.0, Face::Top)]);
        let moved = Cut::of(&moved);
        assert_ne!(moved.board.runs[0].key, pocket_run.key);
    }
}

/// A pocket from the top and a pocket from the bottom at the same place
/// of the stock.
///
/// Together deeper than the thickness (10 mm and 10 mm of 18), they are
/// a through cut: the stock is open over the pocket, the volume removed
/// is the pocket's area times the thickness to within the cells on its
/// rim, counted once (the two faces' own volumes together say 20 mm of
/// an 18 mm board), and every open cell is inside the pocket as the
/// project draws it, for both flips.
///
/// Not meeting (5 mm and 6 mm), they leave the web the closed form
/// gives: 7 mm, from 6 to 13 mm above the bed.
#[test]
fn pockets_from_both_sides_meet_or_leave_their_web() {
    let (area_mm2, rim_mm) = pocket_area_and_rim();
    let centre = Point::new((POCKET.0 + POCKET.2) / 2.0, (POCKET.1 + POCKET.3) / 2.0);
    for flip in FLIPS {
        // They meet, and pass each other by 2 mm.
        let project = with(
            plaque(flip),
            vec![
                pocket("o1", 10.0, Face::Top),
                pocket("o2", 10.0, Face::Bottom),
            ],
        );
        let cut = Cut::of(&project);
        let solid = cut.solid();
        let found = solid.facts();
        // The grid's tolerance: the cells on the rim, each a cell wide.
        assert_approx_eq!(found.open_mm2, area_mm2, rim_mm * CELL_MM);
        assert_approx_eq!(found.removed_mm3, area_mm2 * T, rim_mm * CELL_MM * T);
        let own = facts(&cut.top, &cut.board.face_runs(Face::Top)).removed_mm3
            + facts(&cut.bottom, &cut.board.face_runs(Face::Bottom)).removed_mm3;
        assert_approx_eq!(own, area_mm2 * 20.0, rim_mm * CELL_MM * 20.0);
        assert!(found.removed_mm3 < own - area_mm2);
        // What stands is uncut: the thinnest is the whole thickness.
        assert_approx_eq!(found.thinnest_mm, T, 1e-9);
        let (ci, cj) = cut.cell(centre);
        assert!(
            solid.is_open(ci, cj),
            "{flip:?}: the pocket's middle is open"
        );
        let (ni, nj) = cut.cell(IN_POCKET);
        assert!(solid.is_open(ni, nj), "{flip:?}");
        // Its mirror image, where the bottom's frame has the pocket, is
        // uncut stock in project space.
        let (mi, mj) = cut.cell(by_hand(flip, IN_POCKET));
        assert_eq!(solid.span_mm(mi, mj), Some((T, 0.0)), "{flip:?}");
        let mut open = 0;
        for j in 0..cut.grid.ny() {
            for i in 0..cut.grid.nx() {
                if solid.is_open(i, j) {
                    open += 1;
                    let at = cut.grid.centre(i, j);
                    assert!(within(POCKET, 0.0, at), "{flip:?}: open at {at:?}");
                }
            }
        }
        assert!(open > 4000, "{open}");
        // The stock is still one piece: the frame round the opening.
        assert_eq!(solid.pieces().len(), 1);

        // They do not meet.
        let project = with(
            plaque(flip),
            vec![
                pocket("o1", 5.0, Face::Top),
                pocket("o2", 6.0, Face::Bottom),
            ],
        );
        let cut = Cut::of(&project);
        let solid = cut.solid();
        let found = solid.facts();
        assert_approx_eq!(found.open_mm2, 0.0, 0.0);
        assert_approx_eq!(found.thinnest_mm, 7.0, 1e-9);
        assert_approx_eq!(found.removed_mm3, area_mm2 * 11.0, rim_mm * CELL_MM * 11.0);
        let own = facts(&cut.top, &cut.board.face_runs(Face::Top)).removed_mm3
            + facts(&cut.bottom, &cut.board.face_runs(Face::Bottom)).removed_mm3;
        assert_approx_eq!(found.removed_mm3, own, 1e-6);
        let (top_mm, under_mm) = solid.span_mm(ci, cj).expect("a web");
        assert_approx_eq!(top_mm, 13.0, 1e-9);
        assert_approx_eq!(under_mm, 6.0, 1e-9);
        // Every cell with a web thinner than the stock is in the pocket.
        let mut webs = 0;
        for j in 0..cut.grid.ny() {
            for i in 0..cut.grid.nx() {
                let (top_mm, under_mm) = solid.span_mm(i, j).expect("nothing is open");
                if top_mm - under_mm < T {
                    webs += 1;
                    let at = cut.grid.centre(i, j);
                    assert!(within(POCKET, 0.0, at), "{flip:?}: cut at {at:?}");
                    assert_approx_eq!(top_mm - under_mm, 7.0, 1e-9);
                }
            }
        }
        assert!(webs > 4000, "{webs}");

        // Each face against its own design, in its own frame: the
        // pocket is asked at its depth from the face that is up, and
        // what is uncut is the four corners a round tool leaves, each
        // named by its operation's place in the project's list, the
        // bottom's too.
        for face in [Face::Top, Face::Bottom] {
            let asked = design_on(&project, &cut.board, &cut.generated, cut.grid, face);
            let found = compare(cut.field(face), &asked, UNCUT_MM, GOUGE_MM);
            assert!(found.gouges.is_empty());
            let in_view = match face {
                Face::Top => centre,
                Face::Bottom => by_hand(flip, centre),
            };
            let (i, j) = cut.cell(in_view);
            let (depth_mm, number) = match face {
                Face::Top => (5.0, 0),
                Face::Bottom => (6.0, 1),
            };
            assert_eq!(
                found.places.len(),
                4,
                "{flip:?} {face:?}: {:?}",
                found.places
            );
            for corner in &found.places {
                assert_eq!(corner.op, Some(number), "{flip:?} {face:?}");
                assert_approx_eq!(corner.height_mm, depth_mm, 1e-9);
                assert!(corner.area_mm2 < 2.0, "{corner:?}");
            }
            assert_approx_eq!(asked.z_mm(i, j).unwrap(), T - depth_mm, 1e-9);
            assert_eq!(asked.asked_by(i, j), Some(number), "{flip:?} {face:?}");
        }
        // Left out of the cut, the bottom's pocket is uncut material on
        // the bottom face and not on the top.
        let top_only = Cut::from_runs(
            &project,
            cut.generated
                .iter()
                .filter(|run| run.face == Face::Top)
                .cloned()
                .collect(),
        );
        let asked = design_on(&project, &cut.board, &cut.generated, cut.grid, Face::Bottom);
        let found = compare(&top_only.bottom, &asked, UNCUT_MM, GOUGE_MM);
        let [place] = found.places.as_slice() else {
            panic!("{flip:?}: {:?}", found.places);
        };
        assert_eq!(place.op, Some(1));
        assert_approx_eq!(place.height_mm, 6.0, 1e-9);
        // Its box is in the bottom's frame; turned back it is the
        // pocket's.
        let back = bounds_turned(&cut.turn, place.bounds);
        assert!(
            within(POCKET, CELL_MM, back.min) && within(POCKET, CELL_MM, back.max),
            "{flip:?}: {back:?}"
        );
        assert!(back.max.x - back.min.x > 23.0 && back.max.y - back.min.y > 11.0);
    }
}

/// A hole drilled from the bottom, mapped back to the top's cells, is
/// where the top sees the circle: its middle within a cell of the
/// drawn centre, for both flips; and drilled from both sides the two
/// holes are over each other, cell for cell but for their rims.
#[test]
fn a_bottom_hole_mapped_back_is_where_the_top_sees_it() {
    for flip in FLIPS {
        let project = with(
            plaque(flip),
            vec![drill("o1", 7.0, Face::Top), drill("o2", 7.0, Face::Bottom)],
        );
        let cut = Cut::of(&project);
        let solid = cut.solid();
        let (mut from_top, mut from_bottom, mut both) = (Vec::new(), Vec::new(), 0_usize);
        for j in 0..cut.grid.ny() {
            for i in 0..cut.grid.nx() {
                let (top_mm, under_mm) = solid.span_mm(i, j).expect("the holes do not meet");
                let at = cut.grid.centre(i, j);
                if top_mm < T {
                    assert_approx_eq!(top_mm, T - 7.0, 1e-9);
                    from_top.push(at);
                }
                if under_mm > 0.0 {
                    assert_approx_eq!(under_mm, 7.0, 1e-9);
                    from_bottom.push(at);
                }
                both += usize::from(top_mm < T && under_mm > 0.0);
            }
        }
        let middle = |cells: &[Point]| {
            let n = cells.len() as f64;
            Point::new(
                cells.iter().map(|p| p.x).sum::<f64>() / n,
                cells.iter().map(|p| p.y).sum::<f64>() / n,
            )
        };
        let disc_mm2 = std::f64::consts::PI * TOOL_RADIUS_MM * TOOL_RADIUS_MM;
        let rim_mm = 2.0 * std::f64::consts::PI * TOOL_RADIUS_MM;
        for (what, cells) in [("top", &from_top), ("bottom", &from_bottom)] {
            let at = middle(cells);
            assert!(
                (at.x - HOLE.x).abs() <= CELL_MM && (at.y - HOLE.y).abs() <= CELL_MM,
                "{flip:?}: the hole from the {what} is at {at:?}"
            );
            let area_mm2 = cells.len() as f64 * CELL_MM * CELL_MM;
            assert_approx_eq!(area_mm2, disc_mm2, rim_mm * CELL_MM);
        }
        // One hole over the other: all but the cells on the rims.
        let rim_cells = (rim_mm / CELL_MM).ceil() as usize;
        assert!(
            from_top.len() - both <= rim_cells && from_bottom.len() - both <= rim_cells,
            "{flip:?}: {} and {} cells, {both} in both",
            from_top.len(),
            from_bottom.len()
        );
        assert_approx_eq!(solid.facts().thinnest_mm, 4.0, 1e-9);
        // In its own frame the bottom's hole is at the mirror image.
        let mirrored = by_hand(flip, HOLE);
        let (i, j) = cut.cell(mirrored);
        assert_approx_eq!(cut.bottom.z_mm(i, j).unwrap(), T - 7.0, 1e-9);
        let (i, j) = cut.cell(HOLE);
        assert_approx_eq!(cut.bottom.z_mm(i, j).unwrap(), T, 0.0);
    }
}

/// A move below the stock as it lies turned over is caught as on any
/// stock: a bottom-side Profile through the stock, with an allowance,
/// ends its cuts below the bed the stock lies on; the bottom face is
/// never below that bed, is cut through there, and names the run; and
/// the solid is open there and nowhere else. Its tabs, 2 mm above the
/// bed the bottom lies on, stand at the top face of the stock as the
/// project has it, and join the part to the stock round it: taken away,
/// the part is a piece of its own.
#[test]
fn a_cut_through_from_the_bottom_is_open_and_its_tabs_stand_at_the_top() {
    for flip in FLIPS {
        let mut through = profile("o1", Face::Bottom);
        through.through_cut_allowance_mm = 0.5;
        let project = with(plaque(flip), vec![Operation::Profile(through.clone())]);
        let cut = Cut::of(&project);
        assert_eq!(cut.board.turn, Some(0), "the top cuts nothing");
        let lowest_mm = cut
            .board
            .planned_on(Face::Bottom)
            .iter()
            .flat_map(|run| &run.sim.moves)
            .filter(|mv| mv.cuts())
            .map(|mv| mv.to.z)
            .fold(f64::INFINITY, f64::min);
        assert_approx_eq!(lowest_mm, -0.5, 1e-9);
        let heights = cut.bottom.heights();
        assert!(heights.iter().all(|z| *z >= 0.0), "never below the bed");
        let runs = cut.board.face_runs(Face::Bottom);
        let (below, above) = (facts(&cut.bottom, &runs), facts(&cut.top, &[]));
        assert!(below.through_mm2 > 100.0, "{below:?}");
        assert_eq!(below.through_runs, [0]);
        assert_approx_eq!(below.deepest_mm, T, 0.0);
        assert_eq!(above.deepest_run, None);
        assert_approx_eq!(above.through_mm2, 0.0, 0.0);

        let solid = cut.solid();
        assert_approx_eq!(solid.facts().open_mm2, below.through_mm2, 1e-9);
        // The tabs: 2 mm from the bed in the bottom's frame, so from 16
        // to 18 mm in project space, and in the trench round the part.
        let mut tab_cells = 0;
        for j in 0..cut.grid.ny() {
            for i in 0..cut.grid.nx() {
                let Some((top_mm, under_mm)) = solid.span_mm(i, j) else {
                    assert!(
                        !within(PART, -CELL_MM, cut.grid.centre(i, j)),
                        "{flip:?}: open inside the part"
                    );
                    continue;
                };
                assert_approx_eq!(top_mm, T, 0.0);
                if under_mm > 0.0 {
                    assert_approx_eq!(under_mm, T - 2.0, 1e-9);
                    tab_cells += 1;
                }
            }
        }
        assert!(tab_cells > 4 * 100, "{flip:?}: {tab_cells} cells of tabs");
        // The part is held by its tabs: one piece.
        assert_eq!(solid.pieces().len(), 1, "{flip:?}");
        // The bottom face against its design: the tabs are asked for.
        let asked = design_on(&project, &cut.board, &cut.generated, cut.grid, Face::Bottom);
        let found = compare(&cut.bottom, &asked, UNCUT_MM, GOUGE_MM);
        assert!(found.places.is_empty(), "{flip:?}: {:?}", found.places);

        // No tabs: the part is loose, a piece of its own, the smaller.
        through.tabs = None;
        let loose = Cut::of(&with(plaque(flip), vec![Operation::Profile(through)]));
        let pieces = loose.solid().pieces();
        let [frame, part] = pieces.as_slice() else {
            panic!("{flip:?}: {pieces:?}");
        };
        assert!(frame.cells > part.cells);
        let cells = |mm: f64| (mm / CELL_MM).round() as u32;
        assert_eq!(
            (
                part.bounds.i0,
                part.bounds.i1,
                part.bounds.j0,
                part.bounds.j1
            ),
            (cells(PART.0), cells(PART.2), cells(PART.1), cells(PART.3)),
            "{flip:?}: the loose piece is the part, where the project draws it"
        );
        assert_eq!(part.cells, cells(50.0) * cells(30.0));
    }
}

/// Simulating the turned project, the bottom as its top, gives the
/// mirrored solid: each face's field is the other's of the project as
/// drawn, and what is left at a cell is what was left at the cell under
/// it, upside down. The project is of whole numbers, so the turn is
/// exact and so are the fields.
#[test]
fn the_turned_project_simulates_to_the_mirrored_solid() {
    for flip in FLIPS {
        let project = with(
            plaque(flip),
            vec![
                pocket("o1", 5.0, Face::Top),
                drill("o2", 7.0, Face::Top),
                drill("o3", 9.0, Face::Bottom),
                Operation::Profile(profile("o4", Face::Bottom)),
            ],
        );
        let turned = project.turned().expect("two sides");
        assert_eq!(turned.turned().expect("two sides"), project, "{flip:?}");
        let (cut, back) = (Cut::of(&project), Cut::of(&turned));
        assert_eq!(back.top.heights(), cut.bottom.heights(), "{flip:?}");
        assert_eq!(back.bottom.heights(), cut.top.heights(), "{flip:?}");
        let (solid, mirrored) = (cut.solid(), back.solid());
        let mut cells = 0;
        for j in 0..cut.grid.ny() {
            for i in 0..cut.grid.nx() {
                let (ui, uj) = solid.under(i, j).expect("a whole number of cells");
                assert_eq!(mirrored.under(ui, uj), Some((i, j)));
                let upside_down = solid
                    .span_mm(i, j)
                    .map(|(top_mm, under_mm)| (T - under_mm, T - top_mm));
                assert_eq!(mirrored.span_mm(ui, uj), upside_down, "{flip:?}: {i}, {j}");
                assert_eq!(mirrored.is_open(ui, uj), solid.is_open(i, j));
                cells += 1;
            }
        }
        assert_eq!(cells, cut.grid.len());
        let (a, b) = (solid.facts(), mirrored.facts());
        assert_approx_eq!(a.open_mm2, b.open_mm2, 1e-9);
        assert_approx_eq!(a.thinnest_mm, b.thinnest_mm, 0.0);
        assert_approx_eq!(a.removed_mm3, b.removed_mm3, 1e-6);
        assert!(a.open_mm2 > 100.0 && a.removed_mm3 > 1000.0);
    }
}

/// Acceptance 203: playback through the turn ends where the build ends.
/// One clock over the two sides: before the top's total the top plays
/// and the bottom is uncut, so the solid is the top's field alone; from
/// then on the top is finished and the bottom plays; at the end both
/// faces are the build's, field for field.
#[test]
fn playback_through_the_turn_ends_where_the_build_ends() {
    let project = with(
        plaque(Flip::LeftToRight),
        vec![
            pocket("o1", 5.0, Face::Top),
            drill("o2", 7.0, Face::Top),
            pocket("o3", 6.0, Face::Bottom),
            drill("o4", 9.0, Face::Bottom),
        ],
    );
    let cut = Cut::of(&project);
    let mut plays = Vec::new();
    for face in [Face::Top, Face::Bottom] {
        let runs: Arc<[SimRun]> = cut.board.face_runs(face).into();
        let mut checkpoints = Checkpoints::default();
        let stock = Heightfield::uncut(cut.grid, T).unwrap();
        let finished = match build(
            stock,
            &runs,
            0,
            &mut |cut, field| checkpoints.keep(cut, field),
            &mut |_| true,
        )
        .unwrap()
        {
            Outcome::Finished(field) => Arc::new(field),
            Outcome::Stopped => panic!("not told to stop"),
        };
        assert!(&*finished == cut.field(face), "{face:?}");
        let total_s = Timeline::of(&runs).total_s();
        assert!(total_s > 1.0, "{face:?}: {total_s}");
        plays.push((Playback::at_end(runs, checkpoints, finished), total_s));
    }
    let [(top, top_s), (bottom, bottom_s)] = plays.as_mut_slice() else {
        panic!("two faces");
    };
    // The clock at `t`: the top until its total, then the bottom.
    let mut at = |t_s: f64| {
        top.seek(t_s.min(*top_s), u64::MAX);
        bottom.seek((t_s - *top_s).max(0.0), u64::MAX);
        (top.field().clone(), bottom.field().clone())
    };
    let uncut = Heightfield::uncut(cut.grid, T).unwrap();
    let (first, under) = at(0.0);
    assert_eq!(first.heights(), uncut.heights());
    assert_eq!(under.heights(), uncut.heights());
    // Part-way through the top: the bottom is still uncut.
    let (part, under) = at(*top_s * 0.5);
    assert_ne!(part.heights(), uncut.heights());
    assert_ne!(part.heights(), cut.top.heights());
    assert_eq!(under.heights(), uncut.heights());
    // At the turn: the top is finished, the bottom not begun, and the
    // solid is the top's field alone.
    let (done, under) = at(*top_s);
    assert!(done == cut.top, "the top is finished at the turn");
    assert_eq!(under.heights(), uncut.heights());
    let at_turn = Solid::new(&done, &under, &cut.turn).unwrap().facts();
    let own = facts(&cut.top, &cut.board.face_runs(Face::Top));
    assert_eq!(at_turn.removed_mm3.to_bits(), own.removed_mm3.to_bits());
    // Part-way through the bottom: the top stays finished.
    let (done, part) = at(*top_s + *bottom_s * 0.5);
    assert!(done == cut.top, "the top stays finished");
    assert_ne!(part.heights(), uncut.heights());
    assert_ne!(part.heights(), cut.bottom.heights());
    // The end of playback is the end of the build, field for field
    // (a second past the two totals, so no rounding of their sum stops
    // the bottom short of its last move).
    let (done, under) = at(*top_s + *bottom_s + 1.0);
    assert!(done == cut.top, "the top at the end");
    assert!(under == cut.bottom, "the bottom at the end");
}

/// Acceptance 203: a gouge made on the bottom face is listed as the
/// bottom's. A cube stands from 3 to 13 mm in an 18 mm stock. A top
/// Pocket 4 mm deep over part of it stops a millimetre above it; a
/// bottom Pocket 6 mm deep over the same place goes 3 mm into its
/// underside. Each face is compared with the model as that face sees
/// it: the top keeps 13 mm and has no gouge; the bottom keeps 15 mm
/// (the underside, 3 mm from the face that is up) and has one, 3 mm
/// deep, by the bottom's Pocket, under the cube as the project draws
/// it.
#[test]
fn a_gouge_on_the_bottom_is_the_bottoms() {
    let bytes = std::fs::read(repo_root().join("tests/fixtures/models/cube.stl")).unwrap();
    let file = dc_import::model::read_mesh(&bytes, dc_import::model::ModelFormat::Stl).unwrap();
    // The cube's corner in plan: over the pocket's lower right.
    let corner = Point::new(40.0, 20.0);
    for flip in FLIPS {
        let choice = dc_job::model::MeshChoice {
            name: "cube".into(),
            units: Some(dc_project::MeshUnits::Mm),
            up: dc_project::UpAxis::Z,
            flipped: false,
        };
        let base = plaque(flip);
        let placed = dc_job::model::place_mesh(&base, &file, &choice, None).expect("placed");
        let id = placed.instances[0].id.clone();
        let mut project = dc_job::model::add(&base, &placed).expect("added");
        let instance = project.instances.iter_mut().find(|i| i.id == id).unwrap();
        instance.transform = Transform::translate(corner.x, corner.y);
        instance.z_top_mm = Some(13.0);
        instance.z_bottom_mm = Some(3.0);
        project.operations = vec![
            pocket("o1", 4.0, Face::Top),
            pocket("o2", 6.0, Face::Bottom),
        ];
        let findings = dc_job::validation(&project);
        assert!(!findings.has_errors(), "{findings:?}");
        let mut runs = Vec::new();
        for op in &project.operations {
            let made = dc_job::generate_operation(&project, op.id());
            assert!(!made.findings.has_errors(), "{:?}", made.findings);
            runs.extend(made.runs);
        }
        let cut = Cut::from_runs(&project, runs);
        // Where the cube and the pocket overlap, as the project draws
        // it: x 40 to 50, y 26 to 30.
        let over = (40.0, 26.0, 50.0, 30.0);
        let inside = Point::new(45.0, 28.0);

        let above = design_on(&project, &cut.board, &cut.generated, cut.grid, Face::Top);
        let (i, j) = cut.cell(inside);
        assert_approx_eq!(above.kept_mm(i, j).unwrap(), 13.0, 1e-6);
        let found = compare(&cut.top, &above, UNCUT_MM, GOUGE_MM);
        assert!(found.gouges.is_empty(), "{flip:?}: {:?}", found.gouges);

        let below = design_on(&project, &cut.board, &cut.generated, cut.grid, Face::Bottom);
        let (i, j) = cut.cell(by_hand(flip, inside));
        assert_approx_eq!(below.kept_mm(i, j).unwrap(), 15.0, 1e-6);
        let found = compare(&cut.bottom, &below, UNCUT_MM, GOUGE_MM);
        let [gouge] = found.gouges.as_slice() else {
            panic!("{flip:?}: {:?}", found.gouges);
        };
        assert_approx_eq!(gouge.height_mm, 3.0, 1e-6);
        // It names the bottom's run, which is the bottom's Pocket.
        let on_bottom = cut.board.on_face(Face::Bottom);
        let groups = dc_job::simulate::gouges_by_operation(&on_bottom, &found);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].op_index, Some(1), "{flip:?}");
        let said = dc_job::simulate::describe_gouges(&project, &on_bottom, &found, GOUGE_MM);
        assert!(
            said[1].starts_with("  `Pocket o2` (o2): 1 place, "),
            "{said:?}"
        );
        // Turned back, it is under the cube.
        let back = bounds_turned(&cut.turn, gouge.bounds);
        assert!(
            within(over, CELL_MM, back.min) && within(over, CELL_MM, back.max),
            "{flip:?}: {back:?}"
        );
        assert_approx_eq!(gouge.area_mm2, 40.0, 2.0 * 28.0 * CELL_MM);
        // The solid: under the cube's corner of the pocket the web is
        // from 6 to 14 mm, cut into from below.
        let (i, j) = cut.cell(inside);
        let (top_mm, under_mm) = cut.solid().span_mm(i, j).unwrap();
        assert_approx_eq!(top_mm, 14.0, 1e-9);
        assert_approx_eq!(under_mm, 6.0, 1e-9);
    }
}

/// The moves of `program`, written for `project`, back in the frame
/// they were written from, as the simulation reads them: work zero is
/// the same point of the table for both sides, so the one transform
/// reads a bottom program into the bottom's frame.
fn written(project: &Project, program: &Program) -> Vec<SimMove> {
    let post = project.post_processor.resolve().expect("a bundled post");
    let transform = MachineTransform::new(project, &post).expect("a transform");
    let model = dc_gcode::CycleModel::of(&post);
    let moves: Vec<MachineMove> =
        dc_gcode::parse_motion_with(&program.text, &model).expect("the program parses");
    let mut out = Vec::new();
    let mut from: Option<Point3> = None;
    for mv in moves {
        let at = |p: dc_gcode::parse::MachinePosition| {
            Some(transform.to_project(Point3::new(p.x?, p.y?, p.z?), mv.units))
        };
        let Some(to) = at(mv.to) else {
            continue;
        };
        let start = from.unwrap_or(to);
        let centre = |mv: &MachineMove| {
            at(dc_gcode::parse::MachinePosition {
                x: Some(mv.from.x? + mv.arc.i.unwrap_or(0.0)),
                y: Some(mv.from.y? + mv.arc.j.unwrap_or(0.0)),
                z: mv.from.z,
            })
            .map(|c| c.xy())
        };
        out.push(match (mv.kind, from) {
            (MotionKind::Rapid, _) | (_, None) => SimMove::travel(start, to, 0.0),
            (MotionKind::Linear, _) => SimMove::cut(start, to, 0.0),
            (MotionKind::ArcCw, _) => {
                SimMove::cut(start, to, 0.0).along(centre(&mv).unwrap(), dc_job::sim::Turn::Cw)
            }
            (MotionKind::ArcCcw, _) => {
                SimMove::cut(start, to, 0.0).along(centre(&mv).unwrap(), dc_job::sim::Turn::Ccw)
            }
        });
        from = Some(to);
    }
    out
}

/// Acceptance 204, for the 2.5D operations: the written bottom
/// programs, read back and cut into stock turned over, cut what the
/// plan's bottom side cuts, and nothing of the top's. On three
/// post-processors and both flips, the stock a bottom program leaves is
/// the bottom face's field to within the programs' digits: no cell
/// differs by more than 0.01 mm but on the rims, where a thousandth of
/// a millimetre in X or Y moves a cell's centre in or out of the cut.
#[test]
fn the_bottom_programs_cut_the_underside_of_turned_stock() {
    for flip in FLIPS {
        for post in ["grbl", "linuxcnc", "mach3"] {
            let mut project = with(
                plaque(flip),
                vec![
                    Operation::Profile(profile("o1", Face::Top)),
                    pocket("o2", 5.0, Face::Bottom),
                    drill("o3", 7.0, Face::Bottom),
                ],
            );
            project.post_processor = PostProcessorRef::latest(post).expect("bundled");
            let what = format!("{post}, {flip:?}");
            let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
            assert!(!built.findings.has_errors(), "{what}: {:?}", built.findings);
            let cut = Cut::from_runs(&project, built.generated.clone().unwrap());
            let cutter = cut.board.planned_on(Face::Bottom)[0].sim.cutter;
            let runs: Vec<SimRun> = built
                .programs
                .iter()
                .filter(|program| program.face == Some(Face::Bottom))
                .map(|program| SimRun {
                    cutter,
                    moves: written(&project, program),
                })
                .collect();
            assert_eq!(runs.len(), 1, "{what}");
            let from_programs = cut_runs(cut.grid, &runs);
            let (mut cut_cells, mut differ) = (0_usize, 0_usize);
            for (a, b) in from_programs.heights().iter().zip(cut.bottom.heights()) {
                cut_cells += usize::from(*b < T);
                differ += usize::from((a - b).abs() > 0.01);
            }
            assert!(cut_cells > 4000, "{what}: {cut_cells}");
            // The rims: the pocket's and the hole's, a cell wide.
            let rim_cells =
                ((pocket_area_and_rim().1 + 2.0 * std::f64::consts::PI * TOOL_RADIUS_MM) / CELL_MM)
                    .ceil() as usize;
            assert!(
                differ <= rim_cells / 4,
                "{what}: {differ} of {cut_cells} cells differ"
            );
            let (a, b) = (
                facts(&from_programs, &runs).removed_mm3,
                facts(&cut.bottom, &cut.board.face_runs(Face::Bottom)).removed_mm3,
            );
            assert_approx_eq!(a, b, b * 0.002);
            // It is the underside that is cut: in project space the
            // pocket is open from the bed up to 5 mm, under where the
            // project draws it.
            let solid = Solid::new(&cut.top, &from_programs, &cut.turn).unwrap();
            let centre = Point::new((POCKET.0 + POCKET.2) / 2.0, (POCKET.1 + POCKET.3) / 2.0);
            let (i, j) = cut.cell(centre);
            let (top_mm, under_mm) = solid.span_mm(i, j).unwrap();
            assert_approx_eq!(top_mm, T, 0.0);
            assert_approx_eq!(under_mm, 5.0, 0.002);
        }
    }
    // The ball and the spoon, cut by surface operations from below.
    let (ball, _) = shapes::ball_in_block();
    let spoon = shapes::two_sided_spoon();
    let origin = (0.0, 0.0, 3.0);
    let measured = [
        surface_programs_cut_the_underside(
            &ball_in_block(Flip::LeftToRight, 1.0),
            &ball,
            origin,
            "grbl",
            0.25,
        ),
        surface_programs_cut_the_underside(
            &ball_in_block(Flip::FrontToBack, 0.0),
            &ball,
            origin,
            "linuxcnc",
            0.25,
        ),
        surface_programs_cut_the_underside(
            &spoon_in_block(Flip::LeftToRight, 1.0),
            &spoon,
            SPOON_AT,
            "mach3",
            0.5,
        ),
    ];
    println!("measured: {measured:?}");
}

/// What [`surface_programs_cut_the_underside`] measured.
#[derive(Debug)]
#[allow(dead_code, reason = "printed, for the worklog")]
struct Underside {
    what: String,
    /// The bottom side's programs.
    programs: usize,
    /// Cells of the bottom face the plan cuts, and those where the
    /// written programs leave another height by more than 0.01 mm.
    cut_cells: usize,
    differ: usize,
    /// The most the two differ at any cell, mm.
    most_mm: f64,
    /// Under the model, how far the stock's underside is left below the
    /// model's own (stock still to come off), at most, and how far
    /// above it (cut into the model), at most, mm.
    proud_mm: f64,
    into_mm: f64,
}

/// Acceptance 204 for a model cut from both sides: the written bottom
/// programs of `project`, on post-processor `post`, read back and cut
/// into stock turned over, leave the bottom face the plan's bottom runs
/// leave, to within the programs' digits; and what they cut is the
/// model's underside: under `shape`, standing `at` (x, y and its lowest
/// point's z) in the project, the stock's underside in project space is
/// the shape's own within the simulation's tolerance.
fn surface_programs_cut_the_underside(
    project: &Project,
    shape: &TwoFaced,
    at: (f64, f64, f64),
    post: &str,
    cell_mm: f64,
) -> Underside {
    let mut project = project.clone();
    project.post_processor = PostProcessorRef::latest(post).expect("bundled");
    let flip = project.stock.sides.flip().expect("two sides");
    let what = format!("{}, {post}, {flip:?}", shape.name());
    // A program a tool, so each program is one run's.
    let built = dc_job::build(&project, ProgramSplit::ProgramPerTool, DATE);
    assert!(!built.findings.has_errors(), "{what}: {:?}", built.findings);
    let cut = Cut::on_cells(&project, built.generated.clone().unwrap(), cell_mm);
    let thickness_mm = project.stock.thickness_mm.unwrap();
    let planned = cut.board.planned_on(Face::Bottom);
    let programs: Vec<&Program> = built
        .programs
        .iter()
        .filter(|program| program.face == Some(Face::Bottom))
        .collect();
    assert_eq!(programs.len(), planned.len(), "{what}: a program a run");
    assert!(programs.len() >= 2, "{what}: a rough and a finish");
    let runs: Vec<SimRun> = programs
        .iter()
        .zip(planned)
        .map(|(program, run)| SimRun {
            cutter: run.sim.cutter,
            moves: written(&project, program),
        })
        .collect();
    let from_programs = cut_stock(cut.grid, thickness_mm, &runs);
    let (mut cut_cells, mut differ, mut most_mm) = (0_usize, 0_usize, 0.0_f64);
    for (a, b) in from_programs.heights().iter().zip(cut.bottom.heights()) {
        cut_cells += usize::from(*b < thickness_mm);
        differ += usize::from((a - b).abs() > 0.01);
        most_mm = most_mm.max((a - b).abs());
    }
    assert!(cut_cells > 4000, "{what}: {cut_cells}");
    // A thousandth of a millimetre in X or Y moves a cell's centre in
    // or out of a cut on a wall: one cell in a hundred may differ.
    assert!(
        differ * 100 <= cut_cells,
        "{what}: {differ} of {cut_cells} cells differ, by up to {most_mm} mm"
    );
    let (a, b) = (
        facts(&from_programs, &runs).removed_mm3,
        facts(&cut.bottom, &cut.board.face_runs(Face::Bottom)).removed_mm3,
    );
    assert_approx_eq!(a, b, b * 0.002);

    // It is the underside that is cut. In project space, under the
    // model: the top face is the plan's, and the stock's underside is
    // the model's own underside.
    let solid = Solid::new(&cut.top, &from_programs, &cut.turn).unwrap();
    // The shape stands with its lowest point `at.2` above the bed.
    let lowest_mm = shape
        .mesh()
        .positions()
        .iter()
        .map(|p| p.z)
        .fold(f64::INFINITY, f64::min);
    let lift_mm = at.2 - lowest_mm;
    // A model tab raises the floor within the cutter's radius of its bar
    // (slice 29), inside the outline too, so beside a tab the underside
    // is left proud of the model by up to the tab's own half thickness:
    // stock the tab leaves on purpose, cut off by hand. Measured on the
    // spoon's four tabs: 1.6 mm. Those cells are left out of the uncut
    // check below, and only of it: no cell is left out of the gouge
    // check. A cell is beside a tab within half the tab's width, a
    // cutter's diameter and the cell's reach of the tab's point.
    let tabs: Vec<(Point, f64)> = project
        .model_tabs
        .iter()
        .map(|tab| {
            let instance = project
                .instances
                .iter()
                .find(|i| i.id == tab.instance)
                .expect("the tab's model");
            (
                instance.transform.apply(Point::new(tab.x_mm, tab.y_mm)),
                tab.width_mm / 2.0 + 2.0 * BALL_NOSE_RADIUS_MM + 1.5 * cell_mm,
            )
        })
        .collect();
    let beside_a_tab = |p: Point| {
        tabs.iter()
            .any(|(at, near_mm)| at.distance_to(p) <= *near_mm)
    };
    let (mut proud_mm, mut into_mm, mut under) = (0.0_f64, 0.0_f64, 0_usize);
    for j in 0..cut.grid.ny() {
        for i in 0..cut.grid.nx() {
            let centre = cut.grid.centre(i, j);
            let own = Point::new(centre.x - at.0, centre.y - at.1);
            // Well inside the outline: every corner of the cell, a
            // cell out, is over the model.
            let reach_mm = 1.5 * cell_mm;
            let span = |dx: f64, dy: f64| shape.span_mm(Point::new(own.x + dx, own.y + dy));
            let corners = [
                span(-reach_mm, -reach_mm),
                span(reach_mm, -reach_mm),
                span(-reach_mm, reach_mm),
                span(reach_mm, reach_mm),
            ];
            let (Some((low_mm, _)), true) = (span(0.0, 0.0), corners.iter().all(Option::is_some))
            else {
                continue;
            };
            // The lowest and the highest the model's underside is
            // within the cell's reach.
            let lows = corners.iter().flatten().map(|(low_mm, _)| *low_mm);
            let (least_mm, most_low_mm) =
                lows.fold((low_mm, low_mm), |(a, b), z| (a.min(z), b.max(z)));
            let Some((_, under_mm)) = solid.span_mm(i, j) else {
                panic!("{what}: open under the model at {centre:?}");
            };
            under += 1;
            if !beside_a_tab(centre) {
                proud_mm = proud_mm.max(lift_mm + least_mm - under_mm);
            }
            into_mm = into_mm.max(under_mm - (lift_mm + most_low_mm));
        }
    }
    assert!(under > 1000, "{what}: {under} cells under the model");
    assert!(
        into_mm <= GOUGE_MM,
        "{what}: the bottom programs cut {into_mm} mm into the model's underside"
    );
    assert!(
        proud_mm <= UNCUT_MM,
        "{what}: the bottom programs leave {proud_mm} mm under the model"
    );
    Underside {
        what,
        programs: programs.len(),
        cut_cells,
        differ,
        most_mm,
        proud_mm,
        into_mm,
    }
}

/// The ball of [`ball_in_block`]: its centre and its radius, mm.
const BALL: (Point3, f64) = (
    Point3 {
        x: 30.0,
        y: 30.0,
        z: 13.0,
    },
    10.0,
);

/// The radius of the fixture's ball nose (`t2`), mm.
const BALL_NOSE_RADIUS_MM: f64 = 3.175 / 2.0;

/// How far the faceted ball is inside the true one, mm, at most: its
/// facets' sag round and over, at 7.5° a facet (`tests/sides/
/// surfaces.rs`).
const SAG_MM: f64 = 0.045;

/// The ball in its block, cut: the project, and its stock in cells of
/// [`CELL_MM`].
fn ball_cut(flip: Flip, past_edge_mm: f64) -> (Project, Cut) {
    let project = ball_in_block(flip, past_edge_mm);
    let findings = dc_job::validation(&project);
    assert!(!findings.has_errors(), "{findings:?}");
    let cut = Cut::on_cells(&project, generated(&project), CELL_MM);
    (project, cut)
}

/// Acceptance 203: after both sides the simulated ball stands within
/// the simulation's tolerance of the exact ball on both faces. Each
/// face is held twice. By the check itself: compared with its design,
/// the model as that face sees it, it has no gouge, and no uncut
/// material over the ball. And by the closed form: over the ball, less
/// its last millimetre, where its face is too steep for a cell to have
/// one height, each cell stands no more than [`UNCUT_MM`] above the
/// sphere through its centre and no more than [`GOUGE_MM`] and the
/// facets' sag below it. Both faces are read in their own frames: the
/// ball is in the middle of the stock, so its centre is where it was
/// after either flip. Between the two faces the ball is whole: 20 mm
/// through its middle, from 3 to 23 mm.
#[test]
fn the_ball_stands_within_tolerance_on_both_faces() {
    let (centre, radius_mm) = BALL;
    for flip in FLIPS {
        let (project, cut) = ball_cut(flip, 1.0);
        for face in [Face::Top, Face::Bottom] {
            let what = format!("{flip:?}, the {} face", face.as_str());
            let field = cut.field(face);
            let asked = design_on(&project, &cut.board, &cut.generated, cut.grid, face);
            let found = compare(field, &asked, UNCUT_MM, GOUGE_MM);
            assert!(found.gouges.is_empty(), "{what}: {:?}", found.gouges);
            let (mut above_mm, mut below_mm, mut cells) = (0.0_f64, 0.0_f64, 0_usize);
            for j in 0..cut.grid.ny() {
                for i in 0..cut.grid.nx() {
                    let at = cut.grid.centre(i, j);
                    let r_mm = at.distance_to(centre.xy());
                    if r_mm > radius_mm - 1.0 {
                        continue;
                    }
                    // 13 mm from either face to the ball's middle.
                    let exact_mm = centre.z + (radius_mm * radius_mm - r_mm * r_mm).sqrt();
                    let z_mm = field.z_mm(i, j).unwrap();
                    above_mm = above_mm.max(z_mm - exact_mm);
                    below_mm = below_mm.max(exact_mm - z_mm);
                    cells += 1;
                }
            }
            println!("measured: {what}: {above_mm} above, {below_mm} below, {cells} cells");
            assert!(cells > 3500, "{what}: {cells}");
            assert!(above_mm <= UNCUT_MM, "{what}: {above_mm} mm above the ball");
            assert!(
                below_mm <= GOUGE_MM + SAG_MM,
                "{what}: {below_mm} mm into the ball"
            );
            // No uncut material over the ball itself.
            for place in &found.places {
                let back = match face {
                    Face::Top => place.bounds,
                    Face::Bottom => bounds_turned(&cut.turn, place.bounds),
                };
                let middle = Point::new(
                    f64::midpoint(back.min.x, back.max.x),
                    f64::midpoint(back.min.y, back.max.y),
                );
                let wide = (back.max.x - back.min.x).max(back.max.y - back.min.y);
                assert!(
                    middle.distance_to(centre.xy()) + wide / 2.0 > radius_mm - 1.0,
                    "{what}: uncut material on the ball: {place:?}"
                );
            }
        }
        // The ball between its faces.
        let solid = cut.solid();
        let (i, j) = cut.cell(centre.xy());
        let (top_mm, under_mm) = solid.span_mm(i, j).expect("the ball stands");
        assert_approx_eq!(top_mm, centre.z + radius_mm, UNCUT_MM);
        assert_approx_eq!(under_mm, centre.z - radius_mm, UNCUT_MM);
    }
}

/// Acceptance 199: with −1 mm past the edge line each side stops a
/// millimetre short of the ball's equator, a band of 2 mm is left round
/// it, and it is reported as uncut on both faces.
///
/// The band: nowhere is the stock open, and the thinnest left between
/// the faces is the band, 2 mm, to within the reading of the edge line.
///
/// Uncut on both faces: each face's design asks its finish for what it
/// would cut with *Past the edge line* no less than 0
/// (`dc_job::simulate::design_on`), so the design of the project
/// stopped short is the design of the project cut to the line, cell
/// for cell, and beside the ball it asks the equator, 13 mm from the
/// face that is up, where the stock stands at 14. The comparison lists
/// that millimetre on each face, by that face's own finish, as one
/// place all round the ball, with the fillet the ball nose's side
/// leaves against the ball; cut to the line, the fillet is what is
/// left. A positive value is not held: 1 mm past asks a millimetre
/// lower.
#[test]
fn a_band_left_is_uncut_on_both_faces() {
    let (centre, radius_mm) = BALL;
    for flip in FLIPS {
        let (short, cut) = ball_cut(flip, -1.0);
        let solid = cut.solid().facts();
        assert_approx_eq!(solid.open_mm2, 0.0, 0.0);
        println!("measured: {flip:?}: thinnest {} mm", solid.thinnest_mm);
        assert_approx_eq!(solid.thinnest_mm, 2.0, 0.05);

        // The same project, tab-less as it is, with the sides meeting
        // and passing: the designs are compared, and only *Past the edge
        // line* may differ between them. (`ball_in_block` gives a project
        // whose sides meet its four model tabs, which a design asks to
        // stand; nothing here is exported, so the never-loose check,
        // which is the export's, is not asked.)
        let with_past = |mm: f64| {
            let mut project = short.clone();
            for op in &mut project.operations {
                match op {
                    Operation::SurfaceRough(rough) => rough.past_edge_mm = mm,
                    Operation::SurfaceFinish(finish) => finish.past_edge_mm = mm,
                    _ => {}
                }
            }
            project
        };
        let level = with_past(0.0);
        let past = with_past(1.0);
        // A cell 1.25 mm outside the equator, off both centre lines:
        // where the ball nose's centre runs round the ball, a radius
        // and a little out, and so where its tip comes lowest.
        let out_mm = radius_mm + 1.25;
        let beside = Point::new(centre.x + 0.8 * out_mm, centre.y + 0.6 * out_mm);
        for (face, finish) in [(Face::Top, 1_u16), (Face::Bottom, 3)] {
            let what = format!("{flip:?}, the {} face", face.as_str());
            let asked = design_on(&short, &cut.board, &cut.generated, cut.grid, face);
            // The clamp: stopped short asks what cut to the line asks.
            let to_line = design_on(&level, &cut.board, &cut.generated, cut.grid, face);
            assert!(
                asked.heights() == to_line.heights(),
                "{what}: a side stopped short asks less"
            );
            let in_view = match face {
                Face::Top => beside,
                Face::Bottom => by_hand_on(&short, beside),
            };
            let (i, j) = cut.cell(in_view);
            assert_approx_eq!(asked.z_mm(i, j).unwrap(), centre.z, 0.05);
            assert_eq!(asked.asked_by(i, j), Some(finish), "{what}");
            assert_approx_eq!(cut.field(face).z_mm(i, j).unwrap(), centre.z + 1.0, 0.05);
            // Past the line is asked as it is set.
            let lower = design_on(&past, &cut.board, &cut.generated, cut.grid, face);
            assert_approx_eq!(lower.z_mm(i, j).unwrap(), centre.z - 1.0, 0.05);

            let found = compare(cut.field(face), &asked, UNCUT_MM, GOUGE_MM);
            assert!(found.gouges.is_empty(), "{what}: {:?}", found.gouges);
            let band: Vec<_> = found
                .places
                .iter()
                .filter(|place| place.op == Some(finish))
                .collect();
            assert!(!band.is_empty(), "{what}: {:?}", found.places);
            let (mut height_mm, mut area_mm2) = (0.0_f64, 0.0);
            let (mut min, mut max) = (
                Point::new(f64::INFINITY, f64::INFINITY),
                Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
            );
            for place in &band {
                height_mm = height_mm.max(place.height_mm);
                area_mm2 += place.area_mm2;
                let back = match face {
                    Face::Top => place.bounds,
                    Face::Bottom => bounds_turned(&cut.turn, place.bounds),
                };
                min = Point::new(min.x.min(back.min.x), min.y.min(back.min.y));
                max = Point::new(max.x.max(back.max.x), max.y.max(back.max.y));
            }
            println!(
                "measured: {what}: {} places, {area_mm2} mm2, up to {height_mm} mm",
                band.len()
            );
            // The millimetre left above the line, and where the ball
            // nose's side comes up to the ball no more than its radius
            // over that; a ring of it all round the ball, wider than
            // the ball both ways.
            assert!(
                (1.0 - 0.05..=1.0 + BALL_NOSE_RADIUS_MM).contains(&height_mm),
                "{what}: {height_mm} mm is left above the edge line"
            );
            assert!(
                min.x < centre.x - radius_mm
                    && min.y < centre.y - radius_mm
                    && max.x > centre.x + radius_mm
                    && max.y > centre.y + radius_mm,
                "{what}: the band is round the ball: {min:?} to {max:?}"
            );
            assert!(area_mm2 > 40.0, "{what}: {area_mm2}");
            // Cut to the line, what is reported is the fillet alone,
            // in pieces and under the millimetre. Of the ball as stopped
            // short, tab-less, with the sides meeting: generated an
            // operation at a time (`generate_operation`), below the
            // export and its never-loose check, which would refuse it,
            // since only the cut is measured here. (`ball_cut(flip, 0.0)`
            // has its four model tabs, and a tab is uncut material
            // asked to stand: 1.19 mm beside a tab, measured.)
            let level = with_past(0.0);
            let runs: Vec<EmitOp> = [Face::Top, Face::Bottom]
                .into_iter()
                .flat_map(|side| {
                    level
                        .operations
                        .iter()
                        .filter(move |op| op.face() == side)
                        .flat_map(|op| {
                            let made = dc_job::generate_operation(&level, op.id());
                            assert!(!made.findings.has_errors(), "{:?}", made.findings);
                            made.runs
                        })
                        .collect::<Vec<_>>()
                })
                .collect();
            let cut = Cut::on_cells(&level, runs, CELL_MM);
            let asked = design_on(&level, &cut.board, &cut.generated, cut.grid, face);
            let found = compare(cut.field(face), &asked, UNCUT_MM, GOUGE_MM);
            let most_mm = found
                .places
                .iter()
                .map(|place| place.height_mm)
                .fold(0.0, f64::max);
            println!(
                "measured: {what}, cut to the line: {} places, up to {most_mm} mm",
                found.places.len()
            );
            assert!(
                most_mm < 1.0 - 0.05,
                "{what}: {most_mm} mm left cut to the line, {height_mm} mm stopped short"
            );
        }
    }
}

/// The mirror of `project`'s bottom side, written out here.
fn by_hand_on(project: &Project, p: Point) -> Point {
    match project.stock.sides.flip().expect("two sides") {
        Flip::LeftToRight => Point::new(project.stock.width_mm - p.x, p.y),
        Flip::FrontToBack => Point::new(p.x, project.stock.height_mm - p.y),
    }
}

/// The four model tabs of [`tabbed_ball`]: where each meets the ball's
/// outline, and the unit vector it runs outward along.
const BALL_TABS: [(Point, Point); 4] = [
    (Point { x: 40.0, y: 30.0 }, Point { x: 1.0, y: 0.0 }),
    (Point { x: 30.0, y: 40.0 }, Point { x: 0.0, y: 1.0 }),
    (Point { x: 20.0, y: 30.0 }, Point { x: -1.0, y: 0.0 }),
    (Point { x: 30.0, y: 20.0 }, Point { x: 0.0, y: -1.0 }),
];

/// The width and the thickness of each of [`BALL_TABS`], mm.
const BALL_TAB_MM: (f64, f64) = (6.0, 6.0);

/// [`ball_in_block`] with *Past the edge line* 1 mm on every operation,
/// so the two sides pass each other by 2 mm round the ball, and the
/// four [`BALL_TABS`] on its outline: bridges 6 mm wide and 6 mm thick
/// about the equator, from 10 to 16 mm of project space.
fn tabbed_ball(flip: Flip) -> (Project, Cut) {
    let mut project = ball_in_block(flip, 1.0);
    let instance = project.instances[0].id.clone();
    project.model_tabs = BALL_TABS
        .iter()
        .enumerate()
        .map(|(k, (at, _))| ModelTab {
            id: TabId::new(format!("tab{}", k + 1)),
            instance: instance.clone(),
            profile: 0,
            x_mm: at.x,
            y_mm: at.y,
            width_mm: BALL_TAB_MM.0,
            thickness_mm: BALL_TAB_MM.1,
            shape: dc_project::TabShape::Rect,
        })
        .collect();
    let findings = dc_job::validation(&project);
    assert!(!findings.has_errors(), "{findings:?}");
    let cut = Cut::on_cells(&project, generated(&project), CELL_MM);
    (project, cut)
}

/// How far `p` is out from the ball's outline along tab `k`, and how
/// far to the side of the tab's middle line, mm.
fn in_tab(k: usize, p: Point) -> (f64, f64) {
    let (at, out) = BALL_TABS[k];
    let (dx, dy) = (p.x - at.x, p.y - at.y);
    (dx * out.x + dy * out.y, (dx * out.y - dy * out.x).abs())
}

/// The top face of `cut` with the tabs `which` taken away by hand:
/// every cell outside the ball, no farther out than `reach_mm` from its
/// centre and within `beside_mm` of a tab's middle line, cut down to
/// the bed.
fn without_tabs(cut: &Cut, which: &[usize], reach_mm: f64, beside_mm: f64) -> Heightfield {
    let (centre, radius_mm) = BALL;
    let mut heights = cut.top.heights().to_vec();
    for j in 0..cut.grid.ny() {
        for i in 0..cut.grid.nx() {
            let at = cut.grid.centre(i, j);
            let r_mm = at.distance_to(centre.xy());
            if r_mm <= radius_mm || r_mm > reach_mm {
                continue;
            }
            let on_a_tab = which.iter().any(|k| {
                let (out_mm, beside) = in_tab(*k, at);
                out_mm > -radius_mm && beside <= beside_mm
            });
            if on_a_tab {
                heights[cut.grid.index(i, j).unwrap()] = 0.0;
            }
        }
    }
    Heightfield::standing(cut.grid, cut.top.top_z_mm(), &heights).unwrap()
}

/// What [`tabbed_ball`]'s cut leaves round the ball: the farthest from
/// the ball's centre that the stock is open, mm, and the cells open
/// and standing in the ring between the outline and that, away from
/// every tab (farther to the side of each than `beside_mm`).
fn ring(cut: &Cut, solid: &Solid<'_>, beside_mm: f64) -> (f64, usize, usize) {
    let (centre, radius_mm) = BALL;
    let mut reach_mm = 0.0_f64;
    for j in 0..cut.grid.ny() {
        for i in 0..cut.grid.nx() {
            if solid.is_open(i, j) {
                reach_mm = reach_mm.max(cut.grid.centre(i, j).distance_to(centre.xy()));
            }
        }
    }
    let (mut open, mut standing) = (0, 0);
    for j in 0..cut.grid.ny() {
        for i in 0..cut.grid.nx() {
            let at = cut.grid.centre(i, j);
            let r_mm = at.distance_to(centre.xy());
            // Half a millimetre clear of the ball and of the ring's
            // outer wall: a cell on either is part cut.
            if r_mm < radius_mm + 0.5 || r_mm > reach_mm - 0.5 {
                continue;
            }
            let by_a_tab = (0..BALL_TABS.len()).any(|k| {
                let (out_mm, beside) = in_tab(k, at);
                out_mm > -radius_mm && beside <= beside_mm
            });
            if by_a_tab {
                continue;
            }
            if solid.is_open(i, j) {
                open += 1;
            } else {
                standing += 1;
            }
        }
    }
    (reach_mm, open, standing)
}

/// Acceptance 200 and 203: after both sides the cut round the ball is
/// open through the stock everywhere but at its tabs, and the ball is
/// still one piece with the stock round it. With the tabs taken out of
/// the fields by hand, nothing else holds it: the ball is a piece of
/// its own, where the project draws it.
///
/// A tab is left as wide as it was asked and a cutter's radius more on
/// each side (slice 29's measurement), so "at its tabs" is within half
/// the width, the ball nose's diameter and two cells of a tab's middle
/// line.
#[test]
fn the_cut_round_the_ball_is_open_except_at_its_tabs() {
    let (centre, radius_mm) = BALL;
    let beside_mm = BALL_TAB_MM.0 / 2.0 + 2.0 * BALL_NOSE_RADIUS_MM + 2.0 * CELL_MM;
    for flip in FLIPS {
        let (_, cut) = tabbed_ball(flip);
        let solid = cut.solid();
        let (reach_mm, open, standing) = ring(&cut, &solid, beside_mm);
        println!("measured: {flip:?}: open out to {reach_mm} mm, {open} open, {standing} standing");
        // Measured: open out to 12.68 mm from the centre, a ring 2.7 mm
        // wide where both sides pass the edge line, 344 cells of it
        // away from the tabs.
        assert!(reach_mm > radius_mm + 2.0, "{flip:?}: {reach_mm}");
        assert!(open > 200, "{flip:?}: {open} cells open round the ball");
        assert_eq!(standing, 0, "{flip:?}: stock left away from the tabs");
        // Held by its tabs: one piece.
        let pieces = solid.pieces();
        assert_eq!(pieces.len(), 1, "{flip:?}: {pieces:?}");

        // The tabs taken away by hand: the ball is loose.
        let top = without_tabs(&cut, &[0, 1, 2, 3], reach_mm, beside_mm);
        let loose = Solid::new(&top, &cut.bottom, &cut.turn).unwrap();
        let pieces = loose.pieces();
        let [frame, ball] = pieces.as_slice() else {
            panic!("{flip:?}: {pieces:?}");
        };
        assert!(frame.cells > ball.cells);
        // The piece is the ball: its box is the ball's, to the cells a
        // ball nose's fillet at the equator stands on (under 0.5 mm).
        let (i, j) = cut.cell(centre.xy());
        let cells = |mm: f64| (mm / CELL_MM).round() as u32;
        let (least, most) = (cells(radius_mm), cells(radius_mm + 0.5));
        for (what, got) in [
            ("left", i - ball.bounds.i0),
            ("right", ball.bounds.i1 - i),
            ("front", j - ball.bounds.j0),
            ("back", ball.bounds.j1 - j),
        ] {
            assert!(
                (least..=most).contains(&got),
                "{flip:?}: the loose piece reaches {got} cells to the {what}: {ball:?}"
            );
        }
    }
}

/// A model tab's body stands between the two faces and is what joins
/// the ball to the stock (slice 29's body, in `Solid`): over each tab,
/// clear of its sides and of the ball, the stock is left from half the
/// tab's thickness under the edge line to half above it, 10 to 16 mm,
/// and never less; any one of the four tabs alone keeps the ball and
/// the stock one piece.
#[test]
fn a_model_tabs_body_stands_between_the_faces_and_joins_the_pieces() {
    let (centre, _) = BALL;
    let beside_mm = BALL_TAB_MM.0 / 2.0 + 2.0 * BALL_NOSE_RADIUS_MM + 2.0 * CELL_MM;
    let (under_mm, top_mm) = (
        centre.z - BALL_TAB_MM.1 / 2.0,
        centre.z + BALL_TAB_MM.1 / 2.0,
    );
    for flip in FLIPS {
        let (_, cut) = tabbed_ball(flip);
        let solid = cut.solid();
        let (reach_mm, _, _) = ring(&cut, &solid, beside_mm);
        for k in 0..BALL_TABS.len() {
            let (mut thinnest_mm, mut thickest_mm, mut cells) = (f64::INFINITY, 0.0_f64, 0);
            for j in 0..cut.grid.ny() {
                for i in 0..cut.grid.nx() {
                    let at = cut.grid.centre(i, j);
                    let r_mm = at.distance_to(centre.xy());
                    let (out_mm, beside) = in_tab(k, at);
                    // The body's core: a cell inside its sides, a
                    // millimetre clear of the ball, inside the ring.
                    if out_mm < 1.0
                        || beside > BALL_TAB_MM.0 / 2.0 - CELL_MM
                        || r_mm > reach_mm - 0.5
                    {
                        continue;
                    }
                    let (top, under) = solid
                        .span_mm(i, j)
                        .unwrap_or_else(|| panic!("{flip:?}: tab {k} is open at {at:?}"));
                    assert!(top >= top_mm - 1e-6, "{flip:?}: tab {k}: top at {top}");
                    assert!(
                        under <= under_mm + 1e-6,
                        "{flip:?}: tab {k}: under at {under}"
                    );
                    thinnest_mm = thinnest_mm.min(top - under);
                    thickest_mm = thickest_mm.max(top - under);
                    cells += 1;
                }
            }
            println!(
                "measured: {flip:?}: tab {k}: {thinnest_mm} to {thickest_mm} mm, {cells} cells"
            );
            // Measured: 96 cells, the core of the body between the ball
            // and the ring's outer wall.
            assert!(cells > 50, "{flip:?}: tab {k}: {cells} cells");
            assert!(
                thinnest_mm >= BALL_TAB_MM.1 - 1e-6,
                "{flip:?}: tab {k}: {thinnest_mm}"
            );
            assert!(
                thickest_mm <= BALL_TAB_MM.1 + 0.1,
                "{flip:?}: tab {k}: {thickest_mm}"
            );

            // This tab alone holds the ball.
            let others: Vec<usize> = (0..BALL_TABS.len()).filter(|other| *other != k).collect();
            let top = without_tabs(&cut, &others, reach_mm, beside_mm);
            let held = Solid::new(&top, &cut.bottom, &cut.turn).unwrap();
            assert_eq!(held.pieces().len(), 1, "{flip:?}: tab {k} alone");
        }
    }
}
