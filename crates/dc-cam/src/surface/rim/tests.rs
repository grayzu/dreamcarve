// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The boundary *To the model's edge* (the maintainer's decision of
//! 2026-12-06; phase 7 functional spec, capability 145): outside the
//! models' outline the surface continues at the height of their rim, so
//! nothing is cut round a model below its widest line.
//!
//! The shapes are DreamCarve's own exact ones, standing on the stock's
//! bottom, which is where a cut round a model's foot would go through:
//!
//! - a **block** with upright sides, lower than the stock and as thick
//!   as it: its rim is its top, so nothing is cut round it below that;
//! - a **ball**, widest half way up: its rim is its equator, so it is
//!   cut round down to there and no lower;
//! - the relief's **heightmap**, which already continued at its edge
//!   (2026-12-02) and is cut the same with either boundary.
//!
//! Every claim is made of the moves a generator emits: the rough, the
//! three finish strategies and the cleanup after roughing.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]

use crate::heightfield::{Cutter, Heightfield};
use crate::run::{RunLabel, ToolRun};
use crate::surface::parallel::tests::{NEVER_UNDER_MM, cuts, swept};
use crate::surface::tests::{Stood, finish_of, rough_of, stood, within};
use crate::surface::{ROUGH_SECTION_BUDGET, Surface};
use crate::toolpath::Toolpath;
use crate::{generate_surface_finish, generate_surface_rough};
use dc_geometry::mesh::shapes;
use dc_geometry::{Point, Point3, Rect};
use dc_project::test_support::relief_project;
use dc_project::{
    Board, Boundary, Cleanup, FinishStrategy, Operation, Project, SurfaceFinishOp, SurfaceRoughOp,
    ToolId,
};

/// The ball's radius, mm: it stands on the stock's bottom, so its
/// equator, its widest line, is this high.
const BALL_MM: f64 = 10.0;

/// Where the ball's axis is.
const BALL_AT: Point = Point::new(50.0, 40.0);

/// The low block's side, mm: it stands on the stock's bottom in 20 mm
/// stock, so its top is this high.
const BLOCK_MM: f64 = 12.0;

/// The low block's corner.
const BLOCK_AT: Point = Point::new(44.0, 34.0);

/// How far above the true rim a mesh's facets may put the continued
/// surface, mm: the rim is read from the faces at the outline, and the
/// ball's first band above its equator leans.
const RIM_RISE_MM: f64 = 0.05;

/// A ball of radius 10 mm on the bottom of 20 mm stock: its equator at
/// 10 mm, its top at the stock top.
fn ball() -> Stood {
    stood(shapes::ball(BALL_MM, 48, 12), BALL_AT, 0.0, 20.0)
}

/// A 12 mm cube on the bottom of 20 mm stock.
fn low_block() -> Stood {
    stood(shapes::cube(BLOCK_MM), BLOCK_AT, 0.0, 20.0)
}

/// A 20 mm cube in 20 mm stock: as thick as its stock.
fn full_block() -> Stood {
    stood(shapes::cube(20.0), Point::new(40.0, 30.0), 0.0, 20.0)
}

/// How far `p` is outside the ball's outline, mm; below 0 inside.
fn beyond_ball(p: Point) -> f64 {
    p.distance_to(BALL_AT) - BALL_MM
}

/// How far `p` is outside the square of `side_mm` at `at`, mm; 0 or
/// less inside.
fn beyond_square(p: Point, at: Point, side_mm: f64) -> f64 {
    let dx = (at.x - p.x).max(p.x - at.x - side_mm);
    let dy = (at.y - p.y).max(p.y - at.y - side_mm);
    if dx > 0.0 && dy > 0.0 {
        dx.hypot(dy)
    } else {
        dx.max(dy)
    }
}

/// `op` to the model's edge.
fn rough_to_edge(op: SurfaceRoughOp) -> SurfaceRoughOp {
    SurfaceRoughOp {
        boundary: Boundary::ToModelEdge,
        ..op
    }
}

/// The finishes every claim is made of, by name, each to the model's
/// edge: Parallel, Waterline and Constant scallop with the ball nose,
/// and Parallel with the end mill after a cleanup of walls and floors.
fn finishes() -> Vec<(&'static str, SurfaceFinishOp)> {
    let to_edge = |tool: &str| SurfaceFinishOp {
        boundary: Boundary::ToModelEdge,
        step_over_fraction: Some(0.4),
        ..finish_of(&["s"], tool)
    };
    vec![
        ("parallel", to_edge("t2")),
        (
            "waterline",
            SurfaceFinishOp {
                strategy: FinishStrategy::Waterline,
                step_down_mm: Some(1.0),
                adaptive: true,
                ..to_edge("t2")
            },
        ),
        (
            "constant scallop",
            SurfaceFinishOp {
                strategy: FinishStrategy::ConstantScallop,
                ..to_edge("t2")
            },
        ),
        (
            "cleanup",
            SurfaceFinishOp {
                cleanup: Some(Cleanup {
                    walls: true,
                    floors: true,
                }),
                ..to_edge("t1")
            },
        ),
    ]
}

/// `project` with a rough to the model's edge and `finish` after it,
/// which is what a cleanup reads its terraces from.
fn with_ops(project: &Project, finish: &SurfaceFinishOp) -> Project {
    let mut project = project.clone();
    project.operations = vec![
        Operation::SurfaceRough(rough_to_edge(rough_of(&["s"]))),
        Operation::SurfaceFinish(finish.clone()),
    ];
    project
}

/// Every point a cutting move of `toolpath` starts from or ends at.
fn cut_points(toolpath: &Toolpath) -> Vec<Point3> {
    cuts(toolpath)
        .into_iter()
        .flat_map(|(a, b, _)| [a, b])
        .collect()
}

/// The lowest cutting point of `toolpath` more than `by_mm` outside the
/// outline `beyond` measures from; `None` when none is.
fn lowest_outside(toolpath: &Toolpath, beyond: &dyn Fn(Point) -> f64, by_mm: f64) -> Option<f64> {
    cut_points(toolpath)
        .into_iter()
        .filter(|p| beyond(p.xy()) > by_mm)
        .map(|p| p.z)
        .reduce(f64::min)
}

/// The decision itself, on the surface every reader makes: outside the
/// outline the surface is the rim. For the ball, whose rim is its
/// equator at 10 mm, and the low block, whose rim is its top at 12 mm:
/// `floor_at` is the rim there; the grid a strategy drops its cutter on
/// holds it, never lower; a section under the rim takes in the margin
/// and one above it does not. *Around the model, down to its base* is as
/// it was: the floor, the models' own bottom.
#[test]
fn outside_the_outline_the_surface_is_the_rim() {
    type Beyond = fn(Point) -> f64;
    let beyond_block: Beyond = |p| beyond_square(p, BLOCK_AT, BLOCK_MM);
    for (stood, rim_mm, rise_mm, beyond) in [
        (ball(), BALL_MM, RIM_RISE_MM, beyond_ball as Beyond),
        (low_block(), BLOCK_MM, 1e-9, beyond_block),
    ] {
        let name = stood.shape.name();
        let op = SurfaceFinishOp {
            boundary: Boundary::ToModelEdge,
            ..finish_of(&["s"], "t2")
        };
        let surface = Surface::of_finish(&stood.project, &op).unwrap();
        let old = Surface::of_finish(&stood.project, &finish_of(&["s"], "t2")).unwrap();
        // The plan is the old boundary's: the same margin for the tool.
        assert_eq!(surface.domain(), old.domain(), "{name}");
        let cell_mm = 0.2;
        let (seen, _) = surface.grid(cell_mm).unwrap();
        let area = surface.area();
        let mut outside = 0;
        for a in 0..=80 {
            for b in 0..=80 {
                let p = Point::new(
                    area.min.x + (area.max.x - area.min.x) * f64::from(a) / 80.0,
                    area.min.y + (area.max.y - area.min.y) * f64::from(b) / 80.0,
                );
                if beyond(p) < 0.05 {
                    continue;
                }
                outside += 1;
                let floor_mm = surface.floor_at(p);
                assert!(
                    floor_mm >= rim_mm - 1e-9 && floor_mm <= rim_mm + rise_mm,
                    "{name}: floor_at {p:?} is {floor_mm}, the rim {rim_mm}"
                );
                let (i, j) = seen.cell_at(p).unwrap();
                let z_mm = seen.z_mm(i, j).unwrap();
                assert!(
                    z_mm >= floor_mm - 1e-9,
                    "{name}: the grid at {p:?} is {z_mm}, under the rim {floor_mm}"
                );
                if beyond(p) > 2.0 * cell_mm {
                    assert!(
                        z_mm <= rim_mm + rise_mm,
                        "{name}: the grid at {p:?} is {z_mm}, over the rim {rim_mm}"
                    );
                }
                assert!(old.floor_at(p).abs() < 1e-12, "{name}: the old floor");
            }
        }
        assert!(outside > 500, "{name}: {outside} points outside");
        // A level under the rim is all material outside the outline; one
        // over it is the model alone.
        let (sections, _) = surface.sections(cell_mm).unwrap();
        let under = sections
            .at(rim_mm - 0.5, 0.01, ROUGH_SECTION_BUDGET)
            .unwrap();
        let over = sections
            .at(rim_mm + 0.5, 0.01, ROUGH_SECTION_BUDGET)
            .unwrap();
        let (old_sections, _) = old.sections(cell_mm).unwrap();
        let old_under = old_sections
            .at(rim_mm - 0.5, 0.01, ROUGH_SECTION_BUDGET)
            .unwrap();
        let middle = stood.shape.mesh().bounds().centre();
        let middle = Point::new(stood.at.x + middle.x, stood.at.y + middle.y);
        for (dx, dy) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.7, -0.7)] {
            // A point 1.5 mm outside the outline, on a ray from the middle.
            let reach_mm = (0..4000)
                .map(|k| f64::from(k) * 0.01)
                .find(|t| beyond(Point::new(middle.x + dx * t, middle.y + dy * t)) > 1.5)
                .unwrap();
            let p = Point::new(middle.x + dx * reach_mm, middle.y + dy * reach_mm);
            assert!(within(&under.regions, p), "{name}: under the rim, {p:?}");
            assert!(!within(&over.regions, p), "{name}: over the rim, {p:?}");
            assert!(!within(&old_under.regions, p), "{name}: the old, {p:?}");
        }
    }
}

/// A block with upright sides has nothing cut round it: its rim is its
/// top. The rough of the low block clears the stock over it and round
/// it down to its top, 12 mm, and no cutting point anywhere is lower;
/// with the old boundary it rings the block down to the stock's bottom.
/// Each finish and the cleanup stay at or above the top outside the
/// outline. A block as thick as its stock leaves a rough nothing at
/// all, which it says, and a finish no point below the stock top.
#[test]
fn a_block_with_upright_sides_has_nothing_cut_round_it() {
    let low = low_block();
    let beyond = |p: Point| beyond_square(p, BLOCK_AT, BLOCK_MM);
    let rough = rough_to_edge(rough_of(&["s"]));
    let (toolpath, _) = generate_surface_rough(&low.project, &rough).unwrap();
    let lowest = cut_points(&toolpath)
        .into_iter()
        .map(|p| p.z)
        .fold(f64::INFINITY, f64::min);
    assert!(
        (lowest - BLOCK_MM).abs() < 1e-6,
        "the rough's lowest cut is at {lowest}, the block's top is {BLOCK_MM}"
    );
    // It does clear the ring round the block, down to the top.
    let ring = lowest_outside(&toolpath, &beyond, 1.0).expect("cuts round the block");
    assert!((ring - BLOCK_MM).abs() < 1e-6, "the ring is at {ring}");
    // The old boundary, kept: the ring goes to the block's base.
    let (old, _) = generate_surface_rough(&low.project, &rough_of(&["s"])).unwrap();
    let old_ring = lowest_outside(&old, &beyond, 1.0).unwrap();
    assert!(old_ring.abs() < 1e-6, "the old ring is at {old_ring}");

    for (name, finish) in finishes() {
        let project = with_ops(&low.project, &finish);
        let (toolpath, _) =
            generate_surface_finish(&project, &finish).unwrap_or_else(|e| panic!("{name}: {e}"));
        if let Some(z_mm) = lowest_outside(&toolpath, &beyond, 0.0) {
            assert!(
                z_mm >= BLOCK_MM - 1e-9,
                "{name}: {z_mm} outside the block, under its top"
            );
        }
        let lowest = cut_points(&toolpath)
            .into_iter()
            .map(|p| p.z)
            .fold(f64::INFINITY, f64::min);
        assert!(lowest >= BLOCK_MM - 1e-9, "{name}: lowest at {lowest}");
    }

    // As thick as its stock: nothing for a rough, nothing below the
    // stock top for a finish.
    let full = full_block();
    let (nothing, said) = generate_surface_rough(&full.project, &rough).unwrap();
    assert!(nothing.moves.is_empty(), "nothing to rough");
    assert!(
        said.iter().any(|w| w.code().as_str() == "surface_no_room"),
        "{said:?}"
    );
    for (name, finish) in finishes().into_iter().take(3) {
        let (toolpath, _) = generate_surface_finish(&full.project, &finish)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        for p in cut_points(&toolpath) {
            assert!(p.z >= 20.0 - 1e-9, "{name}: a cut at {p:?} in the stock");
        }
    }
}

/// A rounded edge is cut round down to its widest line and no lower.
/// The ball's is its equator, 10 mm up. The rough has no cutting point
/// below it anywhere (above it, it clears the ring: within a step-down
/// of the equator); each finish and the cleanup have none below it
/// outside the outline, and do come down to it there; and no point of
/// the cutter's true shape is under the ball, or under the equator's
/// height outside it, anywhere along any move.
#[test]
fn a_rounded_edge_is_cut_round_down_to_its_widest_line() {
    let ball = ball();
    let rough = rough_to_edge(rough_of(&["s"]));
    let (toolpath, _) = generate_surface_rough(&ball.project, &rough).unwrap();
    let lowest = cut_points(&toolpath)
        .into_iter()
        .map(|p| p.z)
        .fold(f64::INFINITY, f64::min);
    assert!(lowest >= BALL_MM - 1e-6, "the rough cuts at {lowest}");
    let ring = lowest_outside(&toolpath, &beyond_ball, 1.0).expect("cuts round the ball");
    // The end mill steps down 2 mm.
    assert!(
        ring <= BALL_MM + 2.0 + 1e-6,
        "the rough's ring stops at {ring}"
    );

    for (name, finish) in finishes() {
        let project = with_ops(&ball.project, &finish);
        let (toolpath, _) =
            generate_surface_finish(&project, &finish).unwrap_or_else(|e| panic!("{name}: {e}"));
        let outside = lowest_outside(&toolpath, &beyond_ball, 0.0)
            .unwrap_or_else(|| panic!("{name}: nothing outside the outline"));
        assert!(
            outside >= BALL_MM - 1e-9,
            "{name}: {outside} outside the ball, under its equator"
        );
        assert!(
            outside <= BALL_MM + RIM_RISE_MM + 0.1,
            "{name}: comes down only to {outside} outside the ball"
        );
        let surface = Surface::of_finish(&project, &finish).unwrap();
        let ground = |q: Point| ball.top_mm(q).unwrap_or(BALL_MM);
        let found = swept(&toolpath, surface.tip(), &ground);
        assert!(
            found.deepest_mm <= NEVER_UNDER_MM,
            "{name}: {} mm under the ball or its rim at {:?}",
            found.deepest_mm,
            found.at
        );
    }

    // *Around the model, down to its base* still goes under the
    // equator, as far as its ball fits beside the ball's own.
    let old = SurfaceFinishOp {
        step_over_fraction: Some(0.4),
        ..finish_of(&["s"], "t2")
    };
    let (toolpath, _) = generate_surface_finish(&ball.project, &old).unwrap();
    let outside = lowest_outside(&toolpath, &beyond_ball, 0.0).unwrap();
    assert!(
        outside < BALL_MM - 0.5,
        "the old boundary stops at {outside}"
    );
}

/// No through cut: a model whose bottom is the stock's bottom is not cut
/// free. For the ball (rim at 10 mm) and the block as thick as its
/// stock (rim at 20 mm), a rough and a finish to the model's edge have
/// no cutting point within 9.9 mm of the stock's bottom outside the
/// outline, and what they leave of the stock, cut with each tool's own
/// shape, is at least the rim's height everywhere outside the outline:
/// the part is held all round.
#[test]
fn nothing_is_cut_through_and_the_stock_holds_the_part() {
    /// The least any point outside the outline is from the stock's
    /// bottom, mm.
    const MARGIN_MM: f64 = 9.9;
    type Beyond = Box<dyn Fn(Point) -> f64>;
    let full_at = Point::new(40.0, 30.0);
    let cases: Vec<(Stood, f64, Beyond)> = vec![
        (ball(), BALL_MM, Box::new(beyond_ball)),
        (
            full_block(),
            20.0,
            Box::new(move |p| beyond_square(p, full_at, 20.0)),
        ),
    ];
    for (stood, rim_mm, beyond) in cases {
        let name = stood.shape.name();
        let rough = rough_to_edge(rough_of(&["s"]));
        let finish = finishes().remove(0).1;
        let project = with_ops(&stood.project, &finish);
        let mut runs = Vec::new();
        // (Nothing to rough round a block as thick as its stock: no
        // move, and a warning.)
        let (toolpath, _) =
            generate_surface_rough(&project, &rough).unwrap_or_else(|e| panic!("{name}: {e}"));
        runs.push((toolpath, "t1"));
        runs.push((generate_surface_finish(&project, &finish).unwrap().0, "t2"));
        for (toolpath, tool) in &runs {
            if let Some(z_mm) = lowest_outside(toolpath, beyond.as_ref(), 0.0) {
                assert!(
                    z_mm >= MARGIN_MM,
                    "{name}, {tool}: a cut {z_mm} mm from the stock's bottom outside the outline"
                );
            }
        }
        let bounds = Rect {
            min: Point::new(20.0, 10.0),
            max: Point::new(80.0, 70.0),
        };
        let mut field = Heightfield::new(bounds, 0.25, 20.0, None);
        let tool_runs: Vec<ToolRun> = runs
            .iter()
            .map(|(toolpath, tool)| ToolRun {
                label: RunLabel::Main,
                tool: ToolId::new(*tool),
                toolpath: toolpath.clone(),
                board: Board::Female,
            })
            .collect();
        field.cut_runs(&tool_runs, |run| {
            if run.tool.as_str() == "t1" {
                Cutter::Flat { radius_mm: 3.175 }
            } else {
                // A ball nose: a ball with upright sides above it.
                Cutter::TaperedBall {
                    tip_radius_mm: 1.5875,
                    slope: 0.0,
                    cap_radius_mm: 1.5875,
                }
            }
        });
        let (nx, ny) = field.size();
        let mut outside = 0;
        for j in 0..ny {
            for i in 0..nx {
                if beyond(field.cell(i, j)) <= 0.0 {
                    continue;
                }
                outside += 1;
                let z_mm = field.z_mm(i, j);
                assert!(
                    z_mm >= rim_mm - 1e-6,
                    "{name}: the stock at {:?} is cut to {z_mm}, under the rim {rim_mm}",
                    field.cell(i, j)
                );
            }
        }
        assert!(outside > 10_000, "{name}: {outside} cells outside");
    }
}

/// A hollow in a model as thick as its stock is still roughed out. A
/// tray 40 × 30 × 12 mm in 12 mm stock, its pocket 24 × 14 mm down to
/// 3 mm: to the model's edge the rough cuts nothing outside the tray's
/// outline, and clears the pocket level by level down to its floor at
/// 3 mm, as *Around the model, down to its base* does inside it. (The
/// margin round the tray is in every level's section; counted as part
/// of the model, it made the first level's section "the whole outline"
/// and nothing below it was cut: found on the book's tray, 2026-12-06.)
#[test]
fn a_hollow_in_a_model_as_thick_as_its_stock_is_roughed_out() {
    use crate::surface::tests::{bare_project, mesh_model, place, rect};
    use dc_geometry::{Transform, TriMesh};
    let block = |x: (f64, f64), y: (f64, f64), top_mm: f64| {
        shapes::block(Point3::new(x.0, y.0, 0.0), Point3::new(x.1, y.1, top_mm))
    };
    // Four walls and the pocket's floor, side by side.
    let tray = TriMesh::concat(&[
        block((0.0, 8.0), (0.0, 30.0), 12.0),
        block((32.0, 40.0), (0.0, 30.0), 12.0),
        block((8.0, 32.0), (0.0, 8.0), 12.0),
        block((8.0, 32.0), (22.0, 30.0), 12.0),
        block((8.0, 32.0), (8.0, 22.0), 3.0),
    ])
    .unwrap();
    let mut project = bare_project(100.0, 80.0, 12.0);
    project.models.push(mesh_model("m1", &tray));
    place(
        &mut project,
        "s",
        Some("m1"),
        vec![rect(40.0, 30.0)],
        Transform::translate(30.0, 25.0),
        Some((0.0, 12.0)),
    );
    let at = Point::new(30.0, 25.0);
    let beyond = |p: Point| {
        let dx = (at.x - p.x).max(p.x - at.x - 40.0);
        let dy = (at.y - p.y).max(p.y - at.y - 30.0);
        dx.max(dy)
    };
    let in_pocket = |p: Point| p.x > 38.0 && p.x < 62.0 && p.y > 33.0 && p.y < 47.0;
    let lowest_in_pocket = |toolpath: &Toolpath| {
        cut_points(toolpath)
            .into_iter()
            .filter(|p| in_pocket(p.xy()))
            .map(|p| p.z)
            .fold(f64::INFINITY, f64::min)
    };
    let (old, _) = generate_surface_rough(&project, &rough_of(&["s"])).unwrap();
    assert!(
        (lowest_in_pocket(&old) - 3.0).abs() < 1e-6,
        "the old boundary"
    );
    let (new, _) = generate_surface_rough(&project, &rough_to_edge(rough_of(&["s"]))).unwrap();
    let floor = lowest_in_pocket(&new);
    assert!(
        (floor - 3.0).abs() < 1e-6,
        "the pocket is cut down to {floor}, its floor is at 3"
    );
    for p in cut_points(&new) {
        assert!(
            beyond(p.xy()) < -3.0,
            "a cut at {p:?}, not in the pocket: nothing else is to be cut"
        );
    }
    // The pocket's levels are the old boundary's, move for move inside it.
    let levels = |toolpath: &Toolpath| {
        let mut z: Vec<f64> = cut_points(toolpath)
            .into_iter()
            .filter(|p| in_pocket(p.xy()))
            .map(|p| (p.z * 1e6).round() / 1e6)
            .collect();
        z.sort_by(f64::total_cmp);
        z.dedup();
        z
    };
    assert_eq!(levels(&new), levels(&old));
}

/// A heightmap already continued at its edge's height (2026-12-02), for
/// every boundary: the relief's terrain is cut the same to the model's
/// edge as around the model, move for move, by a rough and a finish.
#[test]
fn a_heightmap_is_cut_as_it_was() {
    let project = relief_project();
    let rough = SurfaceRoughOp {
        targets: vec![dc_project::InstanceId::new("i3")],
        ..rough_of(&["i3"])
    };
    let (old, _) = generate_surface_rough(&project, &rough).unwrap();
    let (new, _) = generate_surface_rough(&project, &rough_to_edge(rough)).unwrap();
    assert!(!old.moves.is_empty());
    assert_eq!(old, new, "the rough");
    let finish = finish_of(&["i3"], "t2");
    let (old, _) = generate_surface_finish(&project, &finish).unwrap();
    let (new, _) = generate_surface_finish(
        &project,
        &SurfaceFinishOp {
            boundary: Boundary::ToModelEdge,
            ..finish
        },
    )
    .unwrap();
    assert!(!old.moves.is_empty());
    assert_eq!(old, new, "the finish");
}

/// A cone 10 mm high on a base of radius 12 mm, its foot `lift_mm`
/// above the bottom of 12 mm stock: widest at its very foot, so its
/// rim is there.
fn cone(lift_mm: f64) -> Stood {
    stood(shapes::cone(12.0, 10.0, 48), BALL_AT, lift_mm, 12.0)
}

/// The models a surface operation's warnings say it cuts free
/// (`surface_frees_model`), by instance.
fn freed(warnings: &[crate::Warning]) -> Vec<String> {
    warnings
        .iter()
        .filter(|w| w.code().as_str() == "surface_frees_model")
        .map(ToString::to_string)
        .collect()
}

/// What the rough and the Parallel finish of `stood` say they cut free,
/// each with `boundary` and leaving nothing.
fn freed_by(stood: &Stood, boundary: &Boundary) -> (Vec<String>, Vec<String>) {
    let rough = SurfaceRoughOp {
        boundary: boundary.clone(),
        ..rough_of(&["s"])
    };
    let finish = SurfaceFinishOp {
        boundary: boundary.clone(),
        step_over_fraction: Some(0.4),
        ..finish_of(&["s"], "t2")
    };
    let mut project = stood.project.clone();
    project.operations = vec![
        Operation::SurfaceRough(rough.clone()),
        Operation::SurfaceFinish(finish.clone()),
    ];
    let (_, by_rough) = generate_surface_rough(&project, &rough).unwrap();
    let (_, by_finish) = generate_surface_finish(&project, &finish).unwrap();
    (freed(&by_rough), freed(&by_finish))
}

/// A surface operation that cuts round a model down to the stock's
/// bottom, all the way round, frees it with nothing holding it, and
/// says so (`surface_frees_model`; the maintainer's complaint of
/// 2026-12-06, worked out from the surface and not from a simulation).
/// To the model's edge that is a model widest at its very foot: the
/// cone standing on the stock's bottom, whose rim is the bottom. The
/// warning names the model and says what to do.
#[test]
fn a_cone_on_the_stock_bottom_is_cut_free_and_said_so() {
    let (by_rough, by_finish) = freed_by(&cone(0.0), &Boundary::ToModelEdge);
    for (name, said) in [("rough", by_rough), ("finish", by_finish)] {
        assert_eq!(said.len(), 1, "{name}: {said:?}");
        let text = &said[0];
        assert!(
            text.contains("`s`") && text.contains("nothing holding it"),
            "{name}: {text}"
        );
        assert!(
            text.contains("Top") && text.contains("Profile") && text.contains("tabs"),
            "{name} says what to do: {text}"
        );
    }
}

/// The same cone raised 1 mm has a skin of stock under its foot and
/// under the cut round it: it is held, and nothing is said.
#[test]
fn a_cone_raised_off_the_stock_bottom_is_held() {
    let (by_rough, by_finish) = freed_by(&cone(1.0), &Boundary::ToModelEdge);
    assert!(by_rough.is_empty(), "{by_rough:?}");
    assert!(by_finish.is_empty(), "{by_finish:?}");
}

/// To the model's edge a block with upright sides has its top for a
/// rim, and a ball its equator: the stock stands round both, whether
/// or not they reach the stock's bottom, and nothing is said.
#[test]
fn upright_sides_and_a_ball_are_held_to_the_models_edge() {
    for stood in [low_block(), full_block(), ball()] {
        let name = stood.shape.name();
        let (by_rough, by_finish) = freed_by(&stood, &Boundary::ToModelEdge);
        assert!(by_rough.is_empty(), "{name}: {by_rough:?}");
        assert!(by_finish.is_empty(), "{name}: {by_finish:?}");
    }
}

/// *Around the model, down to its base* cuts the ring round a model to
/// the model's bottom: for one standing on the stock's bottom that is
/// through the stock all round, the same hazard and the original
/// complaint, and it is said of the block, the ball and the cone
/// alike. Raised 1 mm, each is held.
#[test]
fn down_to_its_base_a_model_on_the_stock_bottom_is_cut_free() {
    for stood in [low_block(), full_block(), ball(), cone(0.0)] {
        let name = stood.shape.name();
        let (by_rough, by_finish) = freed_by(&stood, &Boundary::AroundModel);
        assert_eq!(by_rough.len(), 1, "{name}, rough: {by_rough:?}");
        assert_eq!(by_finish.len(), 1, "{name}, finish: {by_finish:?}");
    }
    let raised = stood(shapes::cube(BLOCK_MM), BLOCK_AT, 1.0, 20.0);
    let (by_rough, by_finish) = freed_by(&raised, &Boundary::AroundModel);
    assert!(by_rough.is_empty(), "{by_rough:?}");
    assert!(by_finish.is_empty(), "{by_finish:?}");
}

/// A rough that leaves a skin above its floor does not cut through,
/// and says nothing; the finish after it, which does, says it.
#[test]
fn a_rough_that_leaves_a_skin_under_its_cut_frees_nothing() {
    let stood = low_block();
    let rough = SurfaceRoughOp {
        leave_axial_mm: 0.3,
        ..rough_of(&["s"])
    };
    let (_, warnings) = generate_surface_rough(&stood.project, &rough).unwrap();
    assert!(freed(&warnings).is_empty(), "{warnings:?}");
}

/// The band rule (the maintainer's decision of 2026-12-07; two-sided
/// design, open question 7), by hand: a band across the middle of the
/// stock gives the middle; one wholly above it its lowest end, one
/// wholly below it its highest; no band its one height, wherever the
/// middle is. The other face reads `T −` each of the three numbers, and
/// gets `T −` this edge to the bit. A middle that is not a number is
/// held to the band's top, and a band read upside down to its lowest,
/// with no panic.
#[test]
fn the_band_rule_is_the_middle_held_to_the_band() {
    use super::edge_of_band;
    let same = |got: f64, want: f64| assert_eq!(got.to_bits(), want.to_bits(), "{got} {want}");
    // (highest, lowest, middle, the edge line)
    for (high, low, mid, edge) in [
        (15.0, 3.0, 10.0, 10.0),
        (26.0, 14.0, 13.0, 14.0),
        (9.0, 4.0, 10.0, 9.0),
        (13.0, 13.0, 7.5, 13.0),
        (13.0, 13.0, 20.0, 13.0),
        (6.0021, 5.9993, 7.5, 6.0021),
        (19.13, 19.02, 14.0, 19.02),
    ] {
        same(edge_of_band(high, low, mid), edge);
        let t_mm = 2.0 * mid;
        same(
            edge_of_band(t_mm - low, t_mm - high, t_mm - mid),
            t_mm - edge_of_band(high, low, mid),
        );
    }
    same(edge_of_band(15.0, 3.0, f64::NAN), 15.0);
    same(edge_of_band(3.0, 15.0, 10.0), 15.0);
}
