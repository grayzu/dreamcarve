// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tests of [`Undersides`]: which faces are taken, and what they hold
//! between two levels (`docs/specs/phase-7/design.md`, "Surface Rough",
//! step 2). The shapes stand on Z = 0 at the origin. Areas are joined
//! by the booleans, which keep a corner to about 10⁻⁸ mm.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]

use super::*;
use dc_geometry::area_mm2;
use dc_geometry::mesh::shapes;
use std::f64::consts::PI;

fn triangles(shape: &shapes::ExactShape) -> Vec<[Point3; 3]> {
    shape.mesh().corners().collect()
}

/// The farthest any corner of `regions` is from the origin, mm.
fn reach_mm(regions: &[Region]) -> f64 {
    regions
        .iter()
        .flat_map(|r| r.outer().polyline().vertices().iter().map(|v| v.point()))
        .map(|p| p.x.hypot(p.y))
        .fold(0.0, f64::max)
}

/// A shape with nothing under anything has no underside but its foot,
/// and its foot holds nothing above any level: the cube, the cone, the
/// dome, the wedge and the mesa give no area at any height.
#[test]
fn a_shape_with_no_overhang_holds_nothing() {
    for shape in shapes::all() {
        if shape.mesh().has_overhang() {
            continue;
        }
        let undersides = Undersides::of(&triangles(&shape));
        assert!(undersides.len() > 0, "{}: its foot", shape.name());
        let mut walk = undersides.walk();
        let top_mm = shape.mesh().bounds().max.z;
        for k in (0..=20).rev() {
            let z_mm = top_mm * f64::from(k) / 20.0;
            assert_eq!(walk.down_to(z_mm), [], "{} at {z_mm}", shape.name());
        }
    }
}

/// A ball of radius 10 with levels at 12 and 8, about its equator at
/// 10. Nothing looks down above 12. Between 12 and 8 the faces under
/// the equator do, out to the equator itself, 10 mm from the axis:
/// 0.2 mm past the ball's section at 8, which is √96 = 9.798 mm.
#[test]
fn a_ball_holds_its_equator_between_two_levels() {
    let ball = shapes::ball(10.0, 48, 12);
    let undersides = Undersides::of(&triangles(&ball));
    // The lower half: twelve bands of 48 sectors, two faces each but
    // one at the pole.
    assert_eq!(undersides.len(), 48 * 23);
    let mut walk = undersides.walk();
    assert_eq!(walk.down_to(12.0), []);
    let band = walk.down_to(8.0);
    assert!((reach_mm(&band) - 10.0).abs() < 1e-6, "{}", reach_mm(&band));
    // A ring from the section at 8 out to the equator, both 48-gons.
    let gon_mm2 = |r_mm: f64| 24.0 * r_mm * r_mm * (PI / 24.0).sin();
    let at_8_mm = {
        // The skin at 8 mm is on the band from 15° to 7.5° under the
        // equator: a straight line between those two rings.
        let ring = |under_rad: f64| (10.0 * under_rad.cos(), 10.0 - 10.0 * under_rad.sin());
        let ((low_r, low_z), (high_r, high_z)) = (ring(PI / 12.0), ring(PI / 24.0));
        assert!(low_z < 8.0 && high_z > 8.0);
        low_r + (high_r - low_r) * (8.0 - low_z) / (high_z - low_z)
    };
    assert!((at_8_mm - 96.0_f64.sqrt()).abs() < 0.03, "{at_8_mm}");
    let expected_mm2 = gon_mm2(10.0) - gon_mm2(at_8_mm);
    assert!(
        (area_mm2(&band) - expected_mm2).abs() < 1e-4,
        "{} mm², not {expected_mm2}",
        area_mm2(&band)
    );
    // Asked again, or higher, there is nothing new; lower, the next
    // band, which is inside the last.
    assert_eq!(walk.down_to(8.0), []);
    assert_eq!(walk.down_to(9.0), []);
    let lower = walk.down_to(4.0);
    assert!(reach_mm(&lower) < at_8_mm + 1e-6 && reach_mm(&lower) > 8.0);
}

/// A file's winding is not trusted blind. The ball inside out (every
/// face turned), and the ball with a face missing, give every face that
/// is not a wall, and so the same band about the equator.
#[test]
fn an_inside_out_or_open_mesh_gives_every_face() {
    let ball = shapes::ball(10.0, 48, 12);
    let sound = Undersides::of(&triangles(&ball)).walk().down_to(8.0);
    let turned: Vec<[Point3; 3]> = triangles(&ball)
        .into_iter()
        .map(|[a, b, c]| [a, c, b])
        .collect();
    let mut open = triangles(&ball);
    open.pop();
    for (name, faces) in [("inside out", turned), ("open", open)] {
        let undersides = Undersides::of(&faces);
        assert!(
            undersides.len() >= 48 * 46 - 1,
            "{name}: {}",
            undersides.len()
        );
        let band = undersides.walk().down_to(8.0);
        assert!((reach_mm(&band) - 10.0).abs() < 1e-6, "{name}");
        // The upper half's faces above 8 are over the same ground.
        assert!(
            area_mm2(&band) >= area_mm2(&sound) - 1e-4,
            "{name}: {} mm²",
            area_mm2(&band)
        );
    }
    // Two parts, one sound and one inside out, are judged apart: the
    // sound one keeps to its undersides.
    let beside: Vec<[Point3; 3]> = triangles(&ball)
        .into_iter()
        .map(|face| face.map(|p| Point3::new(p.x + 50.0, p.y, p.z)))
        .map(|[a, b, c]| [a, c, b])
        .collect();
    let mut both = triangles(&ball);
    both.extend(beside);
    assert_eq!(Undersides::of(&both).len(), 48 * 23 + 48 * 46);
}

/// A face that touches a level from below holds nothing above it: the
/// mushroom's cap, whose flat underside is at 10 mm, gives nothing down
/// to 10, and the whole underside just below.
#[test]
fn a_face_at_a_level_is_only_touched() {
    let mushroom = shapes::mushroom(5.0, 10.0, 14.0, 3.0, 4.0, 32);
    let undersides = Undersides::of(&triangles(&mushroom));
    let mut walk = undersides.walk();
    assert_eq!(walk.down_to(10.0), []);
    let under = walk.down_to(9.9);
    let gon_mm2 = |r_mm: f64| 16.0 * r_mm * r_mm * (PI / 16.0).sin();
    assert!(
        (area_mm2(&under) - (gon_mm2(14.0) - gon_mm2(5.0))).abs() < 1e-4,
        "{}",
        area_mm2(&under)
    );
}

/// An edge is cut at the same point whichever face asks.
#[test]
fn an_edge_is_cut_the_same_from_either_end() {
    let (a, b) = (Point3::new(0.1, 0.7, 0.3), Point3::new(9.3, -2.2, 7.9));
    for k in 1..40 {
        let z_mm = 0.3 + 7.6 * f64::from(k) / 40.0;
        assert_eq!(at_height(a, b, z_mm), at_height(b, a, z_mm));
    }
}
