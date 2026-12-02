// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tests of [`Refined`]: the two bounds its notes prove, on the exact
//! shapes with the four cutters.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "small counts of samples, made from bounded sizes"
)]

use super::*;
use crate::surface::tests::{Stood, finish_of, stood, wedge};
use crate::surface::{asked_cell_mm, drop_tip_mm};
use dc_geometry::assert_approx_eq;
use dc_geometry::mesh::shapes;
use dc_project::SurfaceFinishOp;
use std::f64::consts::SQRT_2;

/// The dome, the cone and the wedge of acceptance 178, each standing
/// from 5 mm up on a 100 × 80 × 24 mm stock.
fn three_shapes() -> Vec<Stood> {
    let at = Point::new(50.0, 40.0);
    vec![
        stood(shapes::hemisphere(12.0, 24, 8), at, 5.0, 24.0),
        stood(shapes::cone(12.0, 10.0, 24), at, 5.0, 24.0),
        stood(wedge(), Point::new(35.0, 30.0), 5.0, 24.0),
    ]
}

/// True when `p` is in `area`.
fn within(area: Rect, p: Point) -> bool {
    p.x >= area.min.x && p.x <= area.max.x && p.y >= area.min.y && p.y <= area.max.y
}

/// A finish of the shape with `tool`, its passes 40 % of it apart.
fn finish(tool: &str) -> SurfaceFinishOp {
    SurfaceFinishOp {
        step_over_fraction: Some(0.4),
        ..finish_of(&["s"], tool)
    }
}

/// The cell a finish of `surface` asks for.
fn asked(surface: &Surface) -> f64 {
    let radius_mm = surface.tip().radius_mm();
    asked_cell_mm(radius_mm, 0.8 * radius_mm)
}

/// The module's two bounds, on the three shapes with the four cutters,
/// at 40 places each over and beside the shape, against the shape's
/// closed form and the floor beside it, sampled every 0.05 mm.
///
/// *Never below*: at every sample under the cutter its underside is at
/// or above the ground, within a millionth of a millimetre.
///
/// *Not far above*: the tip is no higher than the contact height of
/// the cutter made a fine cell's diagonal wider. That height is
/// reckoned from the samples, so the cutter is made three steps wider
/// still and the ground allowed to rise by the shape's steepest slope
/// over three steps, as the drop's own tests do.
#[test]
fn the_drop_is_between_its_two_bounds() {
    let step_mm = 0.05;
    for stood in three_shapes() {
        for tool in ["t1", "t2", "t3", "t4"] {
            let op = finish(tool);
            let surface = Surface::of_finish(&stood.project, &op).unwrap();
            let tip = *surface.tip();
            let (mut fine, warning) = surface.refined(asked(&surface)).unwrap();
            assert!(warning.is_none());
            assert!(fine.fine_cell_mm() <= FINE_CELL_MM + 1e-12);
            let floor_mm = surface.floor_z_mm();
            let ground = |q: Point| stood.top_mm(q).map_or(floor_mm, |z| z.max(floor_mm));
            let radius_mm = tip.radius_mm();
            let wider_mm = fine.fine_cell_mm() * SQRT_2 + 3.0 * step_mm;
            let reach_mm = radius_mm + wider_mm;
            let steps = (reach_mm / step_mm).ceil() as i32;
            let mut highest_gain = 0.0_f64;
            for k in 0..40_u32 {
                // Places over and beside the shape, none on a grid's
                // line: a turn of the golden angle each.
                let (turn, out) = (f64::from(k) * 2.399_963, 0.35 * f64::from(k) + 0.013);
                let p = Point::new(stood.at.x + out * turn.cos(), stood.at.y + out * turn.sin());
                // Where the cutter's centre may be: the area holds
                // everything under a cutter there.
                let area = surface.area();
                let centres = Rect {
                    min: Point::new(area.min.x + radius_mm, area.min.y + radius_mm),
                    max: Point::new(area.max.x - radius_mm, area.max.y - radius_mm),
                };
                if !within(centres, p) {
                    continue;
                }
                let dropped = fine.drop_mm(&tip, p).unwrap().unwrap();
                let mut allowed = f64::NEG_INFINITY;
                let mut contact = f64::NEG_INFINITY;
                for a in -steps..=steps {
                    for b in -steps..=steps {
                        let q =
                            Point::new(p.x + f64::from(a) * step_mm, p.y + f64::from(b) * step_mm);
                        let d_mm = p.distance_to(q);
                        if d_mm > reach_mm {
                            continue;
                        }
                        let top_mm = ground(q);
                        if let Some(under_mm) = tip.height_mm(d_mm) {
                            assert!(
                                dropped + under_mm >= top_mm - 1e-6,
                                "{} {tool}: at {p:?} the cutter is {} under the ground at {q:?}",
                                stood.shape.name(),
                                top_mm - dropped - under_mm
                            );
                            contact = contact.max(top_mm - under_mm);
                        }
                        let narrowed_mm = (d_mm - wider_mm).max(0.0).min(radius_mm);
                        allowed = allowed.max(top_mm - tip.height_mm(narrowed_mm).unwrap());
                    }
                }
                let slack_mm = stood.shape.steepest_slope() * 3.0 * step_mm + 1e-6;
                assert!(
                    dropped <= allowed + slack_mm,
                    "{} {tool}: at {p:?} the tip is at {dropped}, above {allowed} + {slack_mm}",
                    stood.shape.name()
                );
                highest_gain = highest_gain.max(dropped - contact);
            }
            eprintln!(
                "refined {} {tool}: at most {highest_gain:.4} mm above the sampled contact height",
                stood.shape.name()
            );
        }
    }
}

/// A wall is stood off by a fine cell's diagonal at most, where the
/// surface's own grid stands a 6.35 mm end mill off by up to 0.56 mm.
/// The wedge's high end is a wall 10 mm high at X = 65; the cutter
/// beside it at Y = 40 is on the floor until its edge is within 0.06 mm
/// of the wall, and on the wall's top once its edge is over it.
#[test]
fn a_wall_is_stood_off_by_a_fine_cell() {
    let stood = &three_shapes()[2];
    let surface = Surface::of_finish(&stood.project, &finish("t1")).unwrap();
    let tip = *surface.tip();
    let (mut fine, _) = surface.refined(asked(&surface)).unwrap();
    let radius_mm = tip.radius_mm();
    let beside = |fine: &mut Refined<'_>, gap_mm: f64| {
        fine.drop_mm(&tip, Point::new(65.0 + radius_mm + gap_mm, 40.0))
            .unwrap()
            .unwrap()
    };
    assert_approx_eq!(beside(&mut fine, 0.06), 5.0, 1e-9);
    assert_approx_eq!(beside(&mut fine, -1e-6), 15.0, 1e-9);
    // On the surface's own grid the cutter is still on the wall there.
    let (grid, _) = surface.grid(asked(&surface)).unwrap();
    let coarse = drop_tip_mm(&grid, &tip, Point::new(65.0 + radius_mm + 0.06, 40.0)).unwrap();
    assert_approx_eq!(coarse, 15.0, 1e-9);
}

/// A stretch asks at least what every point of it asks, and no more
/// than the highest of its points asks with a cutter as much wider as
/// the points are apart: the heights a pass is followed by.
#[test]
fn a_stretch_holds_every_point_of_it() {
    for stood in three_shapes() {
        for tool in ["t1", "t2", "t3", "t4"] {
            let surface = Surface::of_finish(&stood.project, &finish(tool)).unwrap();
            let tip = *surface.tip();
            let (mut fine, _) = surface.refined(asked(&surface)).unwrap();
            for k in 0..30_u32 {
                let turn = f64::from(k) * 2.399_963;
                let a = Point::new(
                    stood.at.x + 0.35 * f64::from(k) * turn.cos(),
                    stood.at.y + 0.35 * f64::from(k) * turn.sin(),
                );
                let b = Point::new(
                    a.x + 0.7 * (turn * 3.0).cos(),
                    a.y + 0.7 * (turn * 3.0).sin(),
                );
                if !(within(surface.area(), a) && within(surface.area(), b)) {
                    continue;
                }
                let over = fine.drop_over_mm(&tip, a, b).unwrap().unwrap();
                let mut highest = f64::NEG_INFINITY;
                for step in 0..=70 {
                    let t = f64::from(step) / 70.0;
                    let p = Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
                    let at = fine.drop_mm(&tip, p).unwrap().unwrap();
                    assert!(over >= at - 1e-9, "{tool}: {over} under {at} at {p:?}");
                    highest = highest.max(at);
                }
                // The points are 0.01 mm apart: a cell is at most that
                // much nearer the stretch than its nearest point.
                let rise_mm = match stood.shape.name() {
                    "wedge" | "hemisphere" => 10.0,
                    _ => stood.shape.steepest_slope() * 0.01,
                };
                assert!(
                    over <= highest + rise_mm + 1e-9,
                    "{} {tool}: {over} over {highest}",
                    stood.shape.name()
                );
            }
        }
    }
}

/// The drop is the same whatever was asked before it: the tiles held
/// are a cache, and what is left out of a drop weighs no more than
/// what is found.
#[test]
fn what_is_held_does_not_change_a_drop() {
    let stood = &three_shapes()[0];
    let surface = Surface::of_finish(&stood.project, &finish("t2")).unwrap();
    let tip = *surface.tip();
    let places: Vec<Point> = (0..60_u32)
        .map(|k| {
            let turn = f64::from(k) * 2.399_963;
            Point::new(
                stood.at.x + 0.2 * f64::from(k) * turn.cos(),
                stood.at.y + 0.2 * f64::from(k) * turn.sin(),
            )
        })
        .collect();
    let (mut forwards, _) = surface.refined(asked(&surface)).unwrap();
    let first: Vec<f64> = places
        .iter()
        .map(|p| forwards.drop_mm(&tip, *p).unwrap().unwrap())
        .collect();
    let (mut backwards, _) = surface.refined(asked(&surface)).unwrap();
    // Holding three tiles, most are let go and made again.
    let mut few = surface.refined(asked(&surface)).unwrap().0.holding(3);
    for (p, expected) in places.iter().zip(&first) {
        let made_again = few.drop_mm(&tip, *p).unwrap().unwrap();
        assert_eq!(made_again.to_bits(), expected.to_bits());
        assert!(few.held.len() <= 3, "{} tiles held", few.held.len());
    }
    for (p, expected) in places.iter().zip(&first).rev() {
        let alone = surface
            .refined(asked(&surface))
            .unwrap()
            .0
            .drop_mm(&tip, *p);
        assert_eq!(alone.unwrap().unwrap().to_bits(), expected.to_bits());
        let again = backwards.drop_mm(&tip, *p).unwrap().unwrap();
        assert_eq!(again.to_bits(), expected.to_bits());
    }
    // Off the surface's area there is nothing under the cutter.
    assert!(
        forwards
            .drop_mm(&tip, Point::new(-500.0, 40.0))
            .unwrap()
            .is_none()
    );
    assert!(forwards.weighed() > 0);
}

/// What the safety pass holds a written point to (slice 12): with a
/// slack, the drop is no higher than the drop at any point that near,
/// on the three shapes with the four cutters, and with no slack it is
/// the drop itself. The slacks are a program's rounding, in millimetres
/// and in inches, and one a cell wide.
#[test]
fn a_drop_with_slack_is_under_every_drop_that_near() {
    for stood in three_shapes() {
        for tool in ["t1", "t2", "t3", "t4"] {
            let surface = Surface::of_finish(&stood.project, &finish(tool)).unwrap();
            let tip = *surface.tip();
            let (mut fine, _) = surface.refined(asked(&surface)).unwrap();
            for k in 0..40_u32 {
                let turn = f64::from(k) * 2.399_963;
                let p = Point::new(
                    stood.at.x + 0.3 * f64::from(k) * turn.cos(),
                    stood.at.y + 0.3 * f64::from(k) * turn.sin(),
                );
                if !within(surface.area(), p) {
                    continue;
                }
                let exact = fine.drop_mm(&tip, p).unwrap().unwrap();
                let none = fine.drop_within_mm(&tip, p, 0.0).unwrap().unwrap();
                assert_eq!(none.to_bits(), exact.to_bits());
                for slack_mm in [0.000_708, 0.001_797, 0.04] {
                    let held = fine.drop_within_mm(&tip, p, slack_mm).unwrap();
                    // The cell under the axis is always under the cutter.
                    let held = held.unwrap();
                    assert!(held <= exact + 1e-12, "{tool}: {held} over {exact}");
                    for step in 0..16_u32 {
                        let angle = f64::from(step) * std::f64::consts::TAU / 16.0;
                        for part in [0.5, 1.0] {
                            let q = Point::new(
                                p.x + part * slack_mm * angle.cos(),
                                p.y + part * slack_mm * angle.sin(),
                            );
                            let near = fine.drop_mm(&tip, q).unwrap().unwrap();
                            assert!(
                                held <= near + 1e-12,
                                "{} {tool}: {held} with {slack_mm} of slack is over {near} at {q:?}",
                                stood.shape.name()
                            );
                        }
                    }
                }
            }
        }
    }
}
