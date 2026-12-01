// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tests of the drop against closed forms and the exact shapes
//! (`docs/specs/phase-7/design.md`, "Test plan → The surface and the
//! drop"). No upstream test is ported here: upstream tests its kernel
//! through whole toolpaths, which slices 10 and 11 port.
//!
//! Two bounds are held everywhere, the ones the module's notes prove:
//! the tip is never below the cutter's contact height on the shape, and
//! never above the contact height of the same cutter made a cell's
//! diagonal wider.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]
#![allow(
    clippy::cast_possible_truncation,
    reason = "small counts of samples, made from bounded sizes"
)]

use super::*;
use crate::surface::tests::{finish_of, rough_of, wedge, wedge_at_20_30};
use crate::surface::{Surface, test_tips};
use crate::warning::{Warning, WarningCode};
use dc_geometry::assert_approx_eq;
use dc_geometry::mesh::shapes::{self, ExactShape};
use dc_project::Boundary;
use proptest::prelude::*;
use std::f64::consts::{PI, SQRT_2};

/// The grid of `shape` in cells of `cell_mm`, over its plan and a
/// margin, its lowest corner moved by `shift` so that the shape's edges
/// fall anywhere among the cells.
fn grid_of(shape: &ExactShape, cell_mm: f64, shift: (f64, f64)) -> HeightGrid {
    let plan = shape.mesh().bounds().plan();
    let area = Rect {
        min: Point::new(plan.min.x - 1.0 - shift.0, plan.min.y - 1.0 - shift.1),
        max: Point::new(plan.max.x + 1.0, plan.max.y + 1.0),
    };
    HeightGrid::of_mesh(shape.mesh(), area, cell_mm).unwrap()
}

/// How much higher than the surface under its axis a cutter's tip rides
/// on a ramp of slope `slope`: the greatest of `slope · r − h(r)` over
/// the cutter, found in 20 000 steps, so within `slope · R / 20 000`
/// below the true figure.
fn ramp_gain_mm(tip: &Tip, slope: f64) -> f64 {
    let radius_mm = tip.radius_mm();
    (0..=20_000)
        .map(|step| radius_mm * f64::from(step) / 20_000.0)
        .map(|r| slope * r - tip.height_mm(r).unwrap())
        .fold(0.0, f64::max)
}

/// Holds the drop of `tip` at `p` on `grid`, made from `shape`, to the
/// two bounds, against the shape's closed form sampled every `step_mm`.
///
/// *Never below*: at every sample under the cutter, the cutter's
/// underside is at or above the shape, within a millionth of a
/// millimetre.
///
/// *Not far above*: the tip is no higher than the contact height of the
/// cutter made wider by a cell's diagonal. That height is reckoned from
/// the samples, so the cutter is made three steps wider still, and the
/// shape allowed to rise by its steepest slope over three steps: the
/// point of the shape that holds the tip up has a sample that near it
/// on its own face, since no face of these shapes has a corner sharper
/// than a right angle.
fn assert_drop_bounds(shape: &ExactShape, grid: &HeightGrid, tip: &Tip, p: Point, step_mm: f64) {
    let radius_mm = tip.radius_mm();
    let wider_mm = grid.cell_mm() * SQRT_2 + 3.0 * step_mm;
    let reach_mm = radius_mm + wider_mm;
    let dropped = drop_tip_mm(grid, tip, p);
    let steps = (reach_mm / step_mm).ceil() as i32;
    let mut allowed: Option<f64> = None;
    for a in -steps..=steps {
        for b in -steps..=steps {
            let q = Point::new(p.x + f64::from(a) * step_mm, p.y + f64::from(b) * step_mm);
            let d_mm = p.distance_to(q);
            if d_mm > reach_mm {
                continue;
            }
            let Some(top_mm) = shape.top_mm(q) else {
                continue;
            };
            if let Some(under_mm) = tip.height_mm(d_mm) {
                let tip_mm = dropped.unwrap_or_else(|| {
                    panic!(
                        "{}: no drop at {p:?} though the shape is under the cutter at {q:?}",
                        shape.name()
                    )
                });
                assert!(
                    tip_mm + under_mm >= top_mm - 1e-6,
                    "{}: at {p:?} the cutter is {} below the shape at {q:?} (tip {tip_mm}, shape {top_mm})",
                    shape.name(),
                    top_mm - tip_mm - under_mm
                );
            }
            let narrowed_mm = (d_mm - wider_mm).max(0.0).min(radius_mm);
            let holds_mm = top_mm - tip.height_mm(narrowed_mm).unwrap();
            allowed = Some(allowed.map_or(holds_mm, |h: f64| h.max(holds_mm)));
        }
    }
    if let (Some(tip_mm), Some(allowed_mm)) = (dropped, allowed) {
        let slack_mm = shape.steepest_slope() * 3.0 * step_mm + 1e-6;
        assert!(
            tip_mm <= allowed_mm + slack_mm,
            "{}: at {p:?} the tip is at {tip_mm}, above {allowed_mm} + {slack_mm}, the most a cell's width allows",
            shape.name()
        );
    }
}

/// "The drop": the distance is to a cell's nearest point, where
/// upstream measures to its centre. One cell stands 10 mm high from
/// (5, 5) to (6, 6). A flat cutter of radius 2 with its axis 1.8 mm
/// from the cell's side is over it, and must clear it, though the
/// cell's centre is 2.3 mm away; 2.1 mm from its side it is beside it.
/// A ball there rides `R − √(R² − d²)` lower.
#[test]
fn a_cell_is_measured_to_its_nearest_point() {
    let area = Rect {
        min: Point::new(0.0, 0.0),
        max: Point::new(10.0, 10.0),
    };
    let grid = HeightGrid::from_fn(area, 1.0, |cell| {
        let high = cell.min.x > 4.5 && cell.min.x < 5.5 && cell.min.y > 4.5 && cell.min.y < 5.5;
        Some(if high { 10.0 } else { 0.0 })
    })
    .unwrap();
    let flat = Tip::flat(2.0);
    assert_approx_eq!(
        drop_tip_mm(&grid, &flat, Point::new(3.2, 5.5)).unwrap(),
        10.0,
        1e-12
    );
    assert_approx_eq!(
        drop_tip_mm(&grid, &flat, Point::new(2.9, 5.5)).unwrap(),
        0.0,
        1e-12
    );
    // Exactly at the radius the cutter's side touches the cell's.
    assert_approx_eq!(
        drop_tip_mm(&grid, &flat, Point::new(3.0, 5.5)).unwrap(),
        10.0,
        1e-12
    );
    // Past a corner the distance is to the corner.
    let past_corner = Point::new(5.0 - 1.5, 5.0 - 1.5);
    assert_approx_eq!(drop_tip_mm(&grid, &flat, past_corner).unwrap(), 0.0, 1e-12);
    let by_corner = Point::new(5.0 - 1.4, 5.0 - 1.4);
    assert_approx_eq!(drop_tip_mm(&grid, &flat, by_corner).unwrap(), 10.0, 1e-12);

    let ball = Tip::Ball { radius_mm: 2.0 };
    let expected = 10.0 - (2.0 - (4.0_f64 - 1.8 * 1.8).sqrt());
    assert_approx_eq!(
        drop_tip_mm(&grid, &ball, Point::new(3.2, 5.5)).unwrap(),
        expected,
        1e-8
    );
    // Over the cell itself every cutter's tip is on it.
    for (name, tip) in test_tips() {
        let on = drop_tip_mm(&grid, &tip, Point::new(5.5, 5.5)).unwrap();
        assert_approx_eq!(on, 10.0, 1e-12);
        assert!(
            drop_tip_mm(&grid, &tip, Point::new(40.0, 5.0)).is_none(),
            "{name}"
        );
    }
}

/// A cutter over nothing the grid knows has no drop: cells with no
/// height take no part, and a point off the grid has none under it.
#[test]
fn a_cutter_over_nothing_has_no_drop() {
    let cone = shapes::cone(15.0, 20.0, 48);
    let grid = grid_of(&cone, 0.5, (0.0, 0.0));
    let ball = Tip::Ball { radius_mm: 1.0 };
    // Inside the grid, beyond the cone's foot by more than the ball.
    assert!(drop_tip_mm(&grid, &ball, Point::new(15.8, 15.8)).is_none());
    assert!(drop_tip_mm(&grid, &ball, Point::new(500.0, 0.0)).is_none());
    assert!(drop_tip_mm(&grid, &ball, Point::new(f64::NAN, 0.0)).is_none());
    assert!(drop_tip_mm(&grid, &ball, Point::new(0.0, 0.0)).is_some());
}

/// Design, "The drop", by closed forms, for a ball: on a plane the tip
/// is on the plane; on a ramp of slope `m` it rides `R · (√(1 + m²) −
/// 1)` above the ramp under its axis; on a dome of radius `ρ`, a
/// distance `a` from its axis, its tip is at `√((ρ + R)² − a²) − R`.
/// In each the tip is never below the closed form, and above it by no
/// more than the surface rises across a cell's diagonal.
#[test]
fn a_ball_on_a_plane_a_wedge_and_a_sphere() {
    let ball = Tip::Ball { radius_mm: 3.0 };
    let cell_mm = 0.25;
    let diagonal_mm = cell_mm * SQRT_2;

    // A plane: the top of the cube.
    let cube = shapes::cube(20.0);
    let grid = grid_of(&cube, cell_mm, (0.13, 0.07));
    for step in 0..40 {
        let p = Point::new(4.0 + 0.3 * f64::from(step), 16.0 - 0.3 * f64::from(step));
        assert_approx_eq!(drop_tip_mm(&grid, &ball, p).unwrap(), 20.0, 1e-12);
    }

    // The wedge: a ramp of 1 in 3.
    let wedge = wedge();
    let grid = grid_of(&wedge, cell_mm, (0.13, 0.07));
    let slope: f64 = 1.0 / 3.0;
    let gain_mm = 3.0 * ((1.0 + slope * slope).sqrt() - 1.0);
    assert_approx_eq!(ramp_gain_mm(&ball, slope), gain_mm, 1e-6);
    for step in 0..50 {
        // The whole ball over the ramp, clear of its ends and sides.
        let p = Point::new(3.5 + 0.44 * f64::from(step), 3.5 + 0.26 * f64::from(step));
        let contact_mm = slope * p.x + gain_mm;
        let got = drop_tip_mm(&grid, &ball, p).unwrap();
        assert!(
            got >= contact_mm - 1e-9,
            "at {p:?}: {got} below {contact_mm}"
        );
        assert!(
            got <= contact_mm + slope * diagonal_mm + 1e-9,
            "at {p:?}: {got} more than a cell's rise above {contact_mm}"
        );
    }

    // The dome, turned in 48 sectors and 12 bands: it holds a ball of a
    // little under its radius and is held by the ball of its radius.
    let (rho, segments, rings) = (15.0, 48, 12);
    let dome = shapes::hemisphere(rho, segments, rings);
    let grid = grid_of(&dome, cell_mm, (0.13, 0.07));
    let chord =
        (PI / f64::from(segments)).sin().powi(2) + (PI / f64::from(4 * rings)).sin().powi(2);
    let inner = rho * (1.0 - chord).sqrt() * 0.999;
    let tip_on = |sphere: f64, a: f64| ((sphere + 3.0).powi(2) - a * a).sqrt() - 3.0;
    for step in 0..60 {
        let at_rad = 0.7 * f64::from(step);
        let a = 0.15 * f64::from(step);
        let p = Point::new(a * at_rad.cos(), a * at_rad.sin());
        let got = drop_tip_mm(&grid, &ball, p).unwrap();
        assert!(
            got >= tip_on(inner, a) - 1e-9,
            "at {p:?}: {got} below the dome"
        );
        assert!(
            got <= tip_on(rho + diagonal_mm, a) + 1e-9,
            "at {p:?}: {got} above a dome a cell wider"
        );
        assert_drop_bounds(&dome, &grid, &ball, p, 0.1);
    }
}

/// Design, "The drop", for the other three cutters. On a plane each
/// tip is on the plane. On a ramp of slope `m` a flat rides `m · R`
/// high, its far edge on the ramp; a 90° V rides on its point, since
/// the ramp is shallower than its flank; and the tapered ball nose
/// rides where `m · r − h(r)` is greatest, on its ball. On a dome a
/// flat stands on the dome's height under its inner edge.
#[test]
fn a_v_a_flat_and_a_tapered_ball_likewise() {
    let cell_mm = 0.25;
    let diagonal_mm = cell_mm * SQRT_2;
    let cube = shapes::cube(20.0);
    let plane = grid_of(&cube, cell_mm, (0.21, 0.02));
    let wedge = wedge();
    let ramp = grid_of(&wedge, cell_mm, (0.21, 0.02));
    let slope: f64 = 1.0 / 3.0;
    for (name, tip) in test_tips() {
        let radius_mm = tip.radius_mm();
        for step in 0..40 {
            let p = Point::new(4.0 + 0.3 * f64::from(step), 16.0 - 0.3 * f64::from(step));
            assert_approx_eq!(drop_tip_mm(&plane, &tip, p).unwrap(), 20.0, 1e-12);
        }
        let gain_mm = ramp_gain_mm(&tip, slope);
        match name {
            "flat" => assert_approx_eq!(gain_mm, slope * radius_mm, 1e-12),
            "v" => assert_approx_eq!(gain_mm, 0.0, 1e-12),
            // On its ball of 1.143 mm, as a ball nose of that radius.
            "tapered" => {
                assert_approx_eq!(gain_mm, 1.143 * ((1.0 + slope * slope).sqrt() - 1.0), 1e-6)
            }
            _ => {}
        }
        for step in 0..50 {
            let p = Point::new(3.7 + 0.44 * f64::from(step), 3.7 + 0.25 * f64::from(step));
            let contact_mm = slope * p.x + gain_mm;
            let got = drop_tip_mm(&ramp, &tip, p).unwrap();
            assert!(
                got >= contact_mm - 1e-9,
                "{name} at {p:?}: {got} below {contact_mm}"
            );
            // The sampled gain is under the true one by a hair.
            assert!(
                got <= contact_mm + slope * diagonal_mm + 1e-4,
                "{name} at {p:?}: {got} more than a cell's rise above {contact_mm}"
            );
        }
    }

    let (rho, radius_mm) = (15.0_f64, 3.0);
    let dome = shapes::hemisphere(rho, 48, 12);
    let grid = grid_of(&dome, cell_mm, (0.21, 0.02));
    let flat = Tip::flat(radius_mm);
    for step in 0..40 {
        let a = 3.5 + 0.2 * f64::from(step);
        let p = Point::new(a * 0.6, a * 0.8);
        let got = drop_tip_mm(&grid, &flat, p).unwrap();
        // The smooth dome's height under the flat's inner edge, and a
        // cell's diagonal nearer the axis.
        let under = |nearer_mm: f64| (rho * rho - (a - radius_mm - nearer_mm).powi(2)).sqrt();
        assert!(got <= under(diagonal_mm) + 1e-9, "at {a}: {got}");
        assert!(got >= under(0.0) * 0.995 - 1e-9, "at {a}: {got}");
        assert_drop_bounds(&dome, &grid, &flat, p, 0.1);
    }
}

/// The six shapes and the four cutters at fixed points, the walls of
/// the mesa and the mushroom's cap among them: both bounds hold beside
/// a wall as on a slope.
#[test]
fn each_cutter_clears_each_shape() {
    for shape in shapes::all() {
        let grid = grid_of(&shape, 0.3, (0.11, 0.23));
        let plan = shape.mesh().bounds().plan();
        for (_, tip) in test_tips() {
            for step in 0..24 {
                let t = f64::from(step) / 23.0;
                // Across the shape corner to corner and a little past.
                let p = Point::new(
                    plan.min.x - 2.0 + (plan.width_mm() + 4.0) * t,
                    plan.min.y - 2.0 + (plan.height_mm() + 4.0) * (0.5 + 0.45 * (7.0 * t).sin()),
                );
                assert_drop_bounds(&shape, &grid, &tip, p, 0.12);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40))]

    /// The safety property of the drop, on each exact shape with each
    /// of the four cutters, at any point and any cell: no point of the
    /// cutter is below the shape's closed form by more than 10⁻⁶ mm,
    /// and the tip is no higher than a cutter a cell's diagonal wider
    /// would stand.
    #[test]
    fn no_cutter_is_ever_in_a_shape_or_far_above_it(
        shape in 0..6_usize,
        tip in 0..4_usize,
        cell_mm in 0.12..0.7_f64,
        shift in (0.0..1.0_f64, 0.0..1.0_f64),
        points in proptest::collection::vec((0.0..1.0_f64, 0.0..1.0_f64), 3),
    ) {
        let shape = &shapes::all()[shape];
        let (_, tip) = test_tips()[tip];
        let grid = grid_of(shape, cell_mm, shift);
        let plan = shape.mesh().bounds().plan();
        for (u, v) in points {
            let p = Point::new(
                plan.min.x - 3.0 + (plan.width_mm() + 6.0) * u,
                plan.min.y - 3.0 + (plan.height_mm() + 6.0) * v,
            );
            assert_drop_bounds(shape, &grid, &tip, p, 0.1);
        }
    }
}

/// "Sampling": the cell asked for is an eighth of the radius or a
/// quarter of the spacing, whichever is finer, and never under 0.02 mm.
#[test]
fn the_cell_is_an_eighth_of_the_radius_or_a_quarter_of_the_spacing() {
    assert_approx_eq!(asked_cell_mm(3.175, 100.0), 3.175 / 8.0, 1e-15);
    assert_approx_eq!(asked_cell_mm(3.175, 0.4), 0.1, 1e-15);
    assert_approx_eq!(asked_cell_mm(0.1, 0.5), MIN_SURFACE_CELL_MM, 1e-15);
    assert_approx_eq!(asked_cell_mm(3.0, 0.01), MIN_SURFACE_CELL_MM, 1e-15);
}

/// "Sampling": a grid that would have more than four million cells is
/// made of cells larger by the square root of how many times over it
/// is, so it has as many as the limit allows and no more; one within
/// the limit keeps the cell asked for.
#[test]
fn over_the_limit_the_cell_grows() {
    let area = |width_mm: f64, height_mm: f64| Rect {
        min: Point::new(-3.0, 7.0),
        max: Point::new(width_mm - 3.0, height_mm + 7.0),
    };
    assert_approx_eq!(limited_cell_mm(area(100.0, 80.0), 0.1), 0.1, 1e-15);
    // 2000 × 2000 cells exactly: at the limit, not over it.
    assert_approx_eq!(limited_cell_mm(area(200.0, 200.0), 0.1), 0.1, 1e-15);
    for (width_mm, height_mm, asked_mm) in [
        (600.0, 600.0, 0.02),
        (300.0, 300.0, 0.1),
        (1200.0, 35.0, 0.05),
        (431.7, 277.3, 0.0397),
    ] {
        let cell_mm = limited_cell_mm(area(width_mm, height_mm), asked_mm);
        assert!(cell_mm > asked_mm, "{width_mm} × {height_mm}");
        let cells = (width_mm / cell_mm).ceil() * (height_mm / cell_mm).ceil();
        assert!(
            cells <= 4_000_000.0 && cells > 3_950_000.0,
            "{width_mm} × {height_mm} at {cell_mm}: {cells} cells"
        );
    }
    // 600 mm square at 0.02 mm is 225 times over: 15 times the cell.
    assert_approx_eq!(limited_cell_mm(area(600.0, 600.0), 0.02), 0.3, 1e-3);
    // What cannot be a grid is left for the grid to refuse.
    assert!(limited_cell_mm(area(100.0, 80.0), f64::NAN).is_nan());
    assert_approx_eq!(limited_cell_mm(area(100.0, 80.0), 0.0), 0.0, 1e-15);
}

/// "Sampling", through the surface (acceptance 188's warning): over a
/// large stock a small tool's cell would be more than the limit, so
/// the surface is sampled more coarsely and says so with both figures;
/// a small area is sampled as finely as asked.
#[test]
fn a_surface_too_large_is_sampled_more_coarsely_and_says_so() {
    let mut project = wedge_at_20_30();
    project.stock.width_mm = 500.0;
    project.stock.height_mm = 400.0;
    let mut op = finish_of(&["w"], "t2");
    let small = Surface::of_finish(&project, &op).unwrap();
    let (grid, warning) = small.grid(0.1).unwrap();
    assert!(warning.is_none());
    assert_approx_eq!(grid.cell_mm(), 0.1, 1e-15);

    op.boundary = Boundary::WholeStock;
    let large = Surface::of_finish(&project, &op).unwrap();
    let (grid, warning) = large.grid(0.1).unwrap();
    let cells = u64::from(grid.nx()) * u64::from(grid.ny());
    assert!(cells <= 4_000_000 && cells > 3_900_000, "{cells}");
    let warning = warning.expect("a reduced sampling is warned of");
    assert_eq!(warning.code(), WarningCode::SurfaceSamplingReduced);
    let Warning::SurfaceSamplingReduced {
        asked_mm, used_mm, ..
    } = &warning
    else {
        panic!("{warning:?}");
    };
    assert_approx_eq!(*asked_mm, 0.1, 1e-15);
    assert_approx_eq!(*used_mm, grid.cell_mm(), 1e-15);
    assert!(
        warning
            .to_string()
            .contains("where its tool asks for 0.1 mm"),
        "{warning}"
    );
    // Coarser, and still never below the model: a cell on the ramp near
    // its high end holds the ramp there or more, and no more than the
    // wall's top.
    let (i, j) = grid.cell_at(Point::new(49.9, 40.0)).unwrap();
    let z_mm = grid.z_mm(i, j).unwrap();
    assert!((5.0 + 29.9 / 3.0..=15.0).contains(&z_mm), "{z_mm}");
}

/// "Sampling": the surface a strategy sees is the floor where there is
/// no model. Beside the wedge, on the whole stock, every cutter comes
/// down to the floor and no lower; every cell has a height; and no cell
/// and no drop is below the floor or the stock's bottom, with the
/// model's bottom above the stock's, at it and below it (S23).
#[test]
fn the_floor_is_the_surface_off_the_model() {
    for (bottom_mm, floor_mm) in [(5.0, 5.0), (0.0, 0.0), (-4.0, 0.0)] {
        let mut project = wedge_at_20_30();
        project.instances[0].z_bottom_mm = Some(bottom_mm);
        for tool in ["t1", "t2", "t3", "t4"] {
            let mut op = finish_of(&["w"], tool);
            op.boundary = Boundary::WholeStock;
            let surface = Surface::of_finish(&project, &op).unwrap();
            assert_approx_eq!(surface.floor_z_mm(), floor_mm, 1e-12);
            let (grid, _) = surface.grid(0.5).unwrap();
            for j in 0..grid.ny() {
                for i in 0..grid.nx() {
                    let z_mm = grid
                        .z_mm(i, j)
                        .unwrap_or_else(|| panic!("cell ({i}, {j}) has no height"));
                    assert!(
                        z_mm >= floor_mm,
                        "cell ({i}, {j}) at {z_mm} is below the floor"
                    );
                }
            }
            // Well clear of the model: the floor exactly.
            for p in [
                Point::new(80.0, 10.0),
                Point::new(5.0, 70.0),
                Point::new(60.0, 40.0),
            ] {
                assert_approx_eq!(
                    drop_tip_mm(&grid, surface.tip(), p).unwrap(),
                    floor_mm,
                    1e-12
                );
                assert_approx_eq!(surface.floor_at(p), floor_mm, 1e-12);
            }
            // Anywhere at all: never below it.
            for step in 0..200 {
                let p = Point::new(0.5 * f64::from(step), 79.0 - 0.39 * f64::from(step));
                let tip_mm = drop_tip_mm(&grid, surface.tip(), p).unwrap();
                assert!(
                    tip_mm >= floor_mm.max(0.0),
                    "{tool} at {p:?}: {tip_mm} is below the floor {floor_mm}"
                );
            }
        }
    }
    // A rough's floor is higher by what it leaves above the model, and
    // its grid's with it.
    let project = wedge_at_20_30();
    let mut rough = rough_of(&["w"]);
    rough.leave_axial_mm = 0.75;
    let surface = Surface::of_rough(&project, &rough).unwrap();
    assert_approx_eq!(surface.floor_z_mm(), 5.75, 1e-12);
    let (grid, _) = surface.grid(0.5).unwrap();
    let beside = Point::new(20.0 - 6.0, 40.0);
    assert_approx_eq!(
        drop_tip_mm(&grid, surface.tip(), beside).unwrap(),
        5.75,
        1e-12
    );
}

/// "Sampling": nothing above the stock top is material. The wedge
/// raised to stand from 8 to 28 mm on 20 mm stock is cut as far as the
/// stock goes: no cell is above the stock top, the cutter's tip is
/// never above it, and where the model is higher the tip is on it. A
/// model wholly above the stock is all stock top.
#[test]
fn nothing_is_above_the_stock_top() {
    let mut project = wedge_at_20_30();
    project.instances[0].z_bottom_mm = Some(8.0);
    project.instances[0].z_top_mm = Some(28.0);
    for tool in ["t1", "t2", "t3", "t4"] {
        let surface = Surface::of_finish(&project, &finish_of(&["w"], tool)).unwrap();
        assert_approx_eq!(surface.model_top_z_mm(), 28.0, 1e-12);
        let (grid, _) = surface.grid(0.25).unwrap();
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                assert!(grid.z_mm(i, j).unwrap() <= 20.0, "cell ({i}, {j})");
            }
        }
        // The ramp passes 20 mm at X = 20 + 18; well past it the model
        // is above the stock.
        for step in 0..30 {
            let p = Point::new(20.0 + f64::from(step), 40.0);
            let tip_mm = drop_tip_mm(&grid, surface.tip(), p).unwrap();
            assert!(tip_mm <= 20.0, "{tool} at {p:?}: {tip_mm}");
            if p.x > 38.0 + 0.5 {
                assert_approx_eq!(tip_mm, 20.0, 1e-12);
            }
        }
        // The model's own grid is not clamped: it is what is there.
        let (models, _) = surface.model_grid(0.25).unwrap();
        let (i, j) = models.cell_at(Point::new(49.0, 40.0)).unwrap();
        assert!(models.z_mm(i, j).unwrap() > 27.0);
    }
    project.instances[0].z_bottom_mm = Some(21.0);
    project.instances[0].z_top_mm = Some(31.0);
    let surface = Surface::of_finish(&project, &finish_of(&["w"], "t2")).unwrap();
    let (grid, _) = surface.grid(0.25).unwrap();
    let over = drop_tip_mm(&grid, surface.tip(), Point::new(35.0, 40.0)).unwrap();
    assert_approx_eq!(over, 20.0, 1e-12);
    assert_eq!(
        surface.warnings().first().map(Warning::code),
        Some(WarningCode::SurfaceNoDepth)
    );
}
