// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use super::*;
use crate::{Affine3, assert_approx_eq};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use std::collections::HashMap;
use std::sync::LazyLock;

/// The lens of the two-sided tests: a rim of 20 mm, 4 mm above it and
/// 9 mm below.
fn test_lens() -> TwoFaced {
    lens(20.0, 4.0, 9.0, 48, 8)
}

/// The three shapes at the sizes the two-sided tests use.
static SHAPES: LazyLock<Vec<TwoFaced>> =
    LazyLock::new(|| vec![test_lens(), ball_in_block().0, two_sided_spoon()]);

/// The volume a closed mesh encloses, by the divergence theorem:
/// positive when every face is counter-clockwise from outside.
fn volume_mm3(mesh: &TriMesh) -> f64 {
    mesh.corners()
        .map(|[a, b, c]| {
            a.x * (b.y * c.z - b.z * c.y) - a.y * (b.x * c.z - b.z * c.x)
                + a.z * (b.x * c.y - b.y * c.x)
        })
        .sum::<f64>()
        / 6.0
}

/// The volume of a profile turned in `segments` flat sectors: each band
/// is a frustum over a polygon.
fn turned_volume_mm3(profile: &[(f64, f64)], segments: u32) -> f64 {
    let n = f64::from(segments);
    let polygon = 0.5 * n * (TAU / n).sin();
    profile
        .windows(2)
        .map(|pair| {
            let [(r0, z0), (r1, z1)] = pair else {
                return 0.0;
            };
            polygon * (z1 - z0) / 3.0 * (r0 * r0 + r0 * r1 + r1 * r1)
        })
        .sum()
}

fn profile_of(shape: &TwoFaced) -> &[(f64, f64)] {
    match &shape.faces {
        Faces::Turned { profile, .. } => profile,
        Faces::Lattice { .. } => panic!("{} is not turned", shape.name()),
    }
}

/// The volume of a cap of a ball, `cap_mm` high on a circle of `rim_mm`.
fn cap_mm3(rim_mm: f64, cap_mm: f64) -> f64 {
    PI * cap_mm * (3.0 * rim_mm * rim_mm + cap_mm * cap_mm) / 6.0
}

/// How far `p` is from the outline of `shape`, in plan.
fn from_outline_mm(shape: &TwoFaced, p: Point) -> f64 {
    let outline = shape.outline();
    outline
        .iter()
        .zip(outline.iter().cycle().skip(1))
        .map(|(a, b)| {
            let (ax, ay) = (b.x - a.x, b.y - a.y);
            let along =
                (((p.x - a.x) * ax + (p.y - a.y) * ay) / (ax * ax + ay * ay)).clamp(0.0, 1.0);
            Point::new(a.x + ax * along, a.y + ay * along).distance_to(p)
        })
        .fold(f64::INFINITY, f64::min)
}

/// Every shape is one closed mesh wound outwards: each edge is shared
/// by two faces that run along it opposite ways, and its volume by its
/// faces is positive.
#[test]
fn every_two_faced_shape_is_closed_and_wound_outwards() {
    for shape in SHAPES.iter() {
        let mut edges = HashMap::new();
        for [a, b, c] in shape.mesh().triangles() {
            for (from, to) in [(a, b), (b, c), (c, a)] {
                *edges.entry((*from, *to)).or_insert(0_u32) += 1;
            }
        }
        for ((from, to), count) in &edges {
            assert_eq!(*count, 1, "{}: edge {from} to {to}", shape.name());
            assert_eq!(
                edges.get(&(*to, *from)),
                Some(&1),
                "{}: edge {to} to {from}",
                shape.name()
            );
        }
        assert_eq!(shape.mesh().body_count(), 1, "{}", shape.name());
        assert!(
            volume_mm3(shape.mesh()) > 0.0,
            "{} is inside out",
            shape.name()
        );
    }
}

/// The lens: its volume is its bands', 1.0 % under the two smooth
/// caps' at this turning (within 1.5 %); it stands on Z = 0 and is 13 mm high and
/// 40 mm across; its two faces are different curves, each with a
/// closed form, and they meet at the rim, 9 mm up all round.
#[test]
fn a_lens_encloses_its_volume_and_has_two_closed_forms() {
    let lens = test_lens();
    let volume_mm3 = volume_mm3(lens.mesh());
    let bands_mm3 = turned_volume_mm3(profile_of(&lens), 48);
    assert_approx_eq!(volume_mm3, bands_mm3, 1e-9 * bands_mm3);
    let smooth_mm3 = cap_mm3(20.0, 4.0) + cap_mm3(20.0, 9.0);
    assert!(
        volume_mm3 < smooth_mm3 && volume_mm3 > 0.985 * smooth_mm3,
        "{volume_mm3} of {smooth_mm3}"
    );
    let bounds = lens.mesh().bounds();
    assert_approx_eq!(bounds.min.x, -20.0, 1e-12);
    assert_approx_eq!(bounds.max.x, 20.0, 1e-12);
    assert_approx_eq!(bounds.min.y, -20.0, 1e-12);
    assert_approx_eq!(bounds.max.y, 20.0, 1e-12);
    assert_approx_eq!(bounds.min.z, 0.0, 1e-12);
    assert_approx_eq!(bounds.max.z, 13.0, 1e-12);

    let middle = Point::new(0.0, 0.0);
    assert_approx_eq!(lens.top_mm(middle).unwrap(), 13.0, 1e-12);
    assert_approx_eq!(lens.under_mm(middle).unwrap(), 0.0, 1e-12);
    // Half way out the upper cap has fallen less than the lower has
    // risen: two curves, not one mirrored.
    let half = Point::new(10.0, 0.0);
    let (under_mm, top_mm) = lens.span_mm(half).unwrap();
    assert!(top_mm > 9.0 && top_mm < 13.0, "{top_mm}");
    assert!(under_mm > 0.0 && under_mm < 9.0, "{under_mm}");
    assert!((13.0 - top_mm) < 0.5 * under_mm, "{top_mm} {under_mm}");
    // The smooth caps are within the turning's sag of the faces.
    let smooth_top_mm = 13.0 - (52.0 - (52.0_f64 * 52.0 - 100.0).sqrt());
    assert_approx_eq!(top_mm, smooth_top_mm, 0.05);

    assert!(lens.top_mm(Point::new(20.1, 0.0)).is_none());
    assert!(lens.under_mm(Point::new(0.0, -20.1)).is_none());
    assert_eq!(lens.edge_line().len(), 48);
    for corner in lens.edge_line() {
        assert_approx_eq!(corner.z, 9.0, 1e-12);
        assert_approx_eq!(corner.xy().distance_to(middle), 20.0, 1e-12);
    }
}

/// The ball in its block: a ball of 10 mm about (30, 30, 13), inside
/// the stock with 3 mm over and under it, widest at its equator, where
/// its two faces meet; its volume is its bands', 0.7 % under the round
/// ball's at this turning (within 1 %).
#[test]
fn the_ball_in_a_block_is_widest_at_its_equator_from_both_faces() {
    let (ball, stock) = ball_in_block();
    let volume_mm3 = volume_mm3(ball.mesh());
    let bands_mm3 = turned_volume_mm3(profile_of(&ball), 48);
    assert_approx_eq!(volume_mm3, bands_mm3, 1e-9 * bands_mm3);
    let round_mm3 = 4.0 / 3.0 * PI * 1000.0;
    assert!(
        volume_mm3 < round_mm3 && volume_mm3 > 0.99 * round_mm3,
        "{volume_mm3} of {round_mm3}"
    );
    let bounds = ball.mesh().bounds();
    for (low, high, centre) in [
        (bounds.min.x, bounds.max.x, 30.0),
        (bounds.min.y, bounds.max.y, 30.0),
        (bounds.min.z, bounds.max.z, 13.0),
    ] {
        assert_approx_eq!(low, centre - 10.0, 1e-12);
        assert_approx_eq!(high, centre + 10.0, 1e-12);
    }
    assert_approx_eq!(stock.max.z - bounds.max.z, 3.0, 1e-12);
    assert_approx_eq!(bounds.min.z - stock.min.z, 3.0, 1e-12);

    let middle = Point::new(30.0, 30.0);
    assert_approx_eq!(ball.top_mm(middle).unwrap(), 23.0, 1e-12);
    assert_approx_eq!(ball.under_mm(middle).unwrap(), 3.0, 1e-12);
    // The two halves are each other's image in the equator's plane.
    let off = Point::new(33.0, 26.0);
    let (under_mm, top_mm) = ball.span_mm(off).unwrap();
    assert_approx_eq!(top_mm - 13.0, 13.0 - under_mm, 1e-12);
    assert_approx_eq!(top_mm, 13.0 + 75.0_f64.sqrt(), 0.05);
    assert!(ball.top_mm(Point::new(40.1, 30.0)).is_none());
    assert_eq!(ball.edge_line().len(), 48);
    for corner in ball.edge_line() {
        assert_approx_eq!(corner.z, 13.0, 1e-12);
        assert_approx_eq!(corner.xy().distance_to(middle), 10.0, 1e-12);
    }
    // A ball elsewhere is this one moved.
    let moved = ball_at(Point3::new(-4.0, 7.5, 2.0), 3.0, 16, 4);
    let bounds = moved.mesh().bounds();
    assert_approx_eq!(bounds.min.z, -1.0, 1e-12);
    assert_approx_eq!(bounds.max.x, -1.0, 1e-12);
    assert_approx_eq!(moved.edge_mm(Point::new(-1.0, 7.5)), 2.0, 1e-12);
}

/// The volume of a lattice's two sheets: each triangle's area in plan
/// by the mean of the thickness at its corners.
fn lattice_volume_mm3(shape: &TwoFaced) -> f64 {
    let Faces::Lattice { xs_mm, rows } = &shape.faces else {
        panic!("{} is not a lattice", shape.name());
    };
    let mut volume_mm3 = 0.0;
    for i in 0..xs_mm.len() - 1 {
        for j in 0..rows[i].len() - 1 {
            for face in cell_faces(i, j, rows[i].len() - 1) {
                let [a, b, c] = face.map(|(i, j)| (xs_mm[i], rows[i][j]));
                let area_mm2 = 0.5
                    * ((b.0 - a.0) * (c.1.y_mm - a.1.y_mm) - (b.1.y_mm - a.1.y_mm) * (c.0 - a.0));
                let thick = |n: Node| n.top_mm - n.under_mm;
                volume_mm3 += area_mm2 * (thick(a.1) + thick(b.1) + thick(c.1)) / 3.0;
            }
        }
    }
    volume_mm3
}

/// The volume of the smooth spoon: its section's area, summed along it.
/// Across a section the two faces are `c` and `c²` of the cosine of an
/// angle, whose integrals over the width are π/2 and 4/3 of the half
/// width.
fn smooth_spoon_mm3(plan: &SpoonPlan) -> f64 {
    const STEPS: u32 = 400_000;
    let step_mm = plan.length_mm / f64::from(STEPS);
    (0..STEPS)
        .map(|k| {
            let s = plan.section((f64::from(k) + 0.5) * step_mm);
            let area_mm2 =
                s.half_width_mm * ((s.crown_mm + s.belly_mm) * FRAC_PI_2 + s.hollow_mm * 4.0 / 3.0);
            area_mm2 * step_mm
        })
        .sum()
}

/// The spoon: 250 × 60 × 22 mm, one closed mesh whose volume is its
/// lattice's, 0.7 % under the smooth spoon's at 16 cells (within 1 %); hollow above
/// and round below in the bowl, with its wall between; crowned both
/// ways on the handle; and its two faces meet along an edge line that
/// is not at one height.
#[test]
fn the_spoon_is_closed_and_its_faces_meet_at_the_edge() {
    let spoon = two_sided_spoon();
    let bounds = spoon.mesh().bounds();
    assert_approx_eq!(bounds.min.x, 0.0, 1e-12);
    assert_approx_eq!(bounds.max.x, 250.0, 1e-12);
    assert_approx_eq!(bounds.min.y, -30.0, 1e-12);
    assert_approx_eq!(bounds.max.y, 30.0, 1e-12);
    assert_approx_eq!(bounds.min.z, 0.0, 1e-12);
    assert_approx_eq!(bounds.max.z, 22.0, 1e-9);

    let volume_mm3 = volume_mm3(spoon.mesh());
    let lattice_mm3 = lattice_volume_mm3(&spoon);
    assert_approx_eq!(volume_mm3, lattice_mm3, 1e-9 * lattice_mm3);
    let smooth_mm3 = smooth_spoon_mm3(&SpoonPlan::new(250.0, 60.0, 22.0, 2.5));
    assert!(
        volume_mm3 < smooth_mm3 && volume_mm3 > 0.99 * smooth_mm3,
        "{volume_mm3} of {smooth_mm3}"
    );

    // The bowl: its middle is 42.5 mm along. The underside stands on
    // Z = 0 there, the hollow's floor is the wall above it, and the rim
    // beside it is 11 mm up: hollow on top, round underneath.
    let bowl = Point::new(42.5, 0.0);
    let (under_mm, top_mm) = spoon.span_mm(bowl).unwrap();
    assert_approx_eq!(under_mm, 0.0, 1e-12);
    assert_approx_eq!(top_mm, 2.5, 1e-12);
    let rim_mm = spoon.edge_mm(Point::new(42.5, -30.0));
    assert_approx_eq!(rim_mm, 11.0, 1e-12);
    // Away from the middle the wall is thicker, measured upright, until
    // the faces close on the rim.
    let (under_mm, top_mm) = spoon.span_mm(Point::new(42.5, 20.0)).unwrap();
    assert!(top_mm < rim_mm && under_mm < top_mm, "{under_mm} {top_mm}");
    assert!(top_mm - under_mm > 2.5, "{}", top_mm - under_mm);

    // The handle: crowned above its edge line and round below it.
    let handle = Point::new(200.0, 0.0);
    let (under_mm, top_mm) = spoon.span_mm(handle).unwrap();
    let beside_mm = spoon.edge_mm(Point::new(200.0, 30.0));
    assert!(top_mm > beside_mm + 1.0, "{top_mm} over {beside_mm}");
    assert!(under_mm < beside_mm - 1.0, "{under_mm} under {beside_mm}");
    assert!(spoon.top_mm(Point::new(200.0, 12.0)).is_none());
    assert!(spoon.top_mm(Point::new(-0.1, 0.0)).is_none());
    assert!(spoon.top_mm(Point::new(250.1, 0.0)).is_none());

    // The edge line: the faces meet at every corner of the outline and
    // between the corners, at the edge line's height; nowhere inside.
    let edge = spoon.edge_line();
    for (at, next) in edge.iter().zip(edge.iter().cycle().skip(1)) {
        let between = Point3::new(
            (at.x + next.x) / 2.0,
            (at.y + next.y) / 2.0,
            (at.z + next.z) / 2.0,
        );
        for corner in [*at, between] {
            let (under_mm, top_mm) = spoon
                .span_mm(corner.xy())
                .unwrap_or_else(|| panic!("{corner:?} is off the spoon"));
            assert_approx_eq!(top_mm, corner.z, 1e-9);
            assert_approx_eq!(under_mm, corner.z, 1e-9);
            assert_approx_eq!(spoon.edge_mm(corner.xy()), corner.z, 1e-9);
        }
    }
    let lowest_mm = edge.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
    let highest_mm = edge.iter().map(|p| p.z).fold(0.0, f64::max);
    assert_approx_eq!(lowest_mm, 11.0, 1e-12);
    assert!(highest_mm > 19.0 && highest_mm < 22.0, "{highest_mm}");
    // The tip of the bowl is a tenth of the thickness above its rim.
    assert_approx_eq!(spoon.edge_mm(Point::new(0.0, 0.0)), 13.2, 1e-12);

    // Another size is another spoon, as closed.
    let small = super::spoon(120.0, 30.0, 12.0, 1.5, 8);
    let bounds = small.mesh().bounds();
    assert_approx_eq!(bounds.max.x, 120.0, 1e-12);
    assert_approx_eq!(bounds.max.y, 15.0, 1e-12);
    assert_approx_eq!(bounds.max.z, 12.0, 1e-9);
    assert_approx_eq!(small.top_mm(Point::new(20.4, 0.0)).unwrap(), 1.5, 1e-12);
    let lattice_mm3 = lattice_volume_mm3(&small);
    assert_approx_eq!(volume_mm3_of(&small), lattice_mm3, 1e-9 * lattice_mm3);
}

fn volume_mm3_of(shape: &TwoFaced) -> f64 {
    volume_mm3(shape.mesh())
}

/// The spoon is its own image in the plane through its length, to the
/// bit: the lattice's two halves are made from one.
#[test]
fn the_spoon_is_the_same_on_both_hands() {
    let spoon = two_sided_spoon();
    for (index, p) in [(40.0, 11.0), (75.0, 6.5), (130.0, 2.0), (240.0, 5.0)]
        .into_iter()
        .enumerate()
    {
        let left = spoon.span_mm(Point::new(p.0, p.1)).unwrap();
        let right = spoon.span_mm(Point::new(p.0, -p.1)).unwrap();
        assert_approx_eq!(left.0, right.0, 1e-12);
        assert_approx_eq!(left.1, right.1, 1e-12);
        assert!(left.0 < left.1, "point {index}");
    }
}

/// The shapes are the same numbers in every build: the series are the
/// sine and the cosine within the last places, and each mesh's key is
/// this one. A key that differs between a plain build and the tests'
/// is the fault the benchmark's parts had (worklog, "the benchmark's
/// two builds").
#[test]
fn the_spoon_is_made_the_same_in_every_build() {
    for k in -2000..=2000 {
        let x = f64::from(k) * 0.01;
        let (sin, cos) = sin_cos(x);
        assert_approx_eq!(sin, x.sin(), 4e-15);
        assert_approx_eq!(cos, x.cos(), 4e-15);
    }
    assert_eq!(sin_cos(0.0), (0.0, 1.0));
    let keys: Vec<(&str, u64)> = SHAPES.iter().map(|s| (s.name(), s.mesh().key())).collect();
    assert_eq!(
        keys,
        [
            ("lens", 0x8097_f836_6e67_92ab),
            ("ball", 0x8146_b3a8_6ef7_a11f),
            ("spoon", 0x0494_1ab3_9dab_226b),
        ],
        "{keys:#x?}"
    );
}

/// A shape mirrored twice in a plane through the origin is the same
/// mesh, position for position to the bit and face for face; mirrored
/// once it is still wound outwards, with the volume it had. Mirrored
/// twice in the plane through its middle it is itself within rounding.
#[test]
fn a_shape_mirrored_twice_is_the_same_mesh() {
    for shape in SHAPES.iter() {
        let mesh = shape.mesh();
        let volume_mm3 = volume_mm3(mesh);
        let centre = mesh.bounds().centre();
        for (sx, sy, sz) in [(-1.0, 1.0, 1.0), (1.0, -1.0, 1.0), (1.0, 1.0, -1.0)] {
            let mirror = Affine3::scale(sx, sy, sz);
            assert!(mirror.mirrors());
            let once = mesh.map(&mirror).unwrap();
            assert_approx_eq!(self::volume_mm3(&once), volume_mm3, 1e-9 * volume_mm3);
            let twice = once.map(&mirror).unwrap();
            assert_eq!(twice.triangles(), mesh.triangles(), "{}", shape.name());
            assert_eq!(twice.key(), mesh.key(), "{}", shape.name());
            for (a, b) in twice.positions().iter().zip(mesh.positions()) {
                assert_eq!(
                    (a.x.to_bits(), a.y.to_bits(), a.z.to_bits()),
                    (b.x.to_bits(), b.y.to_bits(), b.z.to_bits()),
                    "{}",
                    shape.name()
                );
            }
            let about = mirror.about(centre);
            let turned_back = mesh.map(&about).unwrap().map(&about).unwrap();
            assert_eq!(turned_back.triangles(), mesh.triangles());
            for (a, b) in turned_back.positions().iter().zip(mesh.positions()) {
                let away_mm = (a.x - b.x).abs() + (a.y - b.y).abs() + (a.z - b.z).abs();
                assert!(away_mm < 1e-12, "{}: {away_mm}", shape.name());
            }
        }
        // Turned over about X, as a stock is flipped front to back: the
        // top of the turned mesh is the underside of the mesh, mirrored.
        let over = Affine3::scale(1.0, -1.0, -1.0);
        assert!(!over.mirrors());
        let turned = mesh.map(&over).unwrap();
        for corner in shape.edge_line().iter().step_by(7) {
            // Half way from the outline to the middle line.
            let inside = Point::new(corner.x, centre.y + 0.5 * (corner.y - centre.y));
            let (under_mm, _) = shape.span_mm(inside).unwrap();
            let (_, turned_top_mm) = span_over(&turned, Point::new(inside.x, -inside.y)).unwrap();
            assert_approx_eq!(turned_top_mm, -under_mm, 1e-9);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 2000,
        rng_seed: RngSeed::Fixed(0x0724_0724),
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// The closed forms are of the mesh: at any point of a shape's box
    /// in plan, grown a little, the lowest and the highest the closed
    /// form gives are the lowest and the highest of the mesh's own
    /// triangles over the point, and where one says the shape is not
    /// there so does the other, but within a millionth of a millimetre
    /// of the outline. The underside is never above the top.
    #[test]
    fn the_closed_forms_are_the_meshes_own_triangles(
        (u, v) in (-0.02..1.02f64, -0.02..1.02f64),
    ) {
        for shape in SHAPES.iter() {
            let bounds = shape.mesh().bounds();
            let p = Point::new(
                bounds.min.x + u * (bounds.max.x - bounds.min.x),
                bounds.min.y + v * (bounds.max.y - bounds.min.y),
            );
            match (shape.span_mm(p), span_over(shape.mesh(), p)) {
                (Some((under_mm, top_mm)), Some((lowest_mm, highest_mm))) => {
                    prop_assert!((top_mm - highest_mm).abs() < 1e-9,
                        "{} at {p:?}: top {top_mm}, the mesh's {highest_mm}", shape.name());
                    prop_assert!((under_mm - lowest_mm).abs() < 1e-9,
                        "{} at {p:?}: under {under_mm}, the mesh's {lowest_mm}", shape.name());
                    prop_assert!(under_mm <= top_mm, "{} at {p:?}", shape.name());
                    prop_assert_eq!(shape.top_mm(p), Some(top_mm));
                    prop_assert_eq!(shape.under_mm(p), Some(under_mm));
                }
                (None, None) => {}
                (closed, mesh) => prop_assert!(from_outline_mm(shape, p) < 1e-6,
                    "{} at {p:?}: {closed:?}, the mesh's {mesh:?}", shape.name()),
            }
        }
    }
}

/// A point of the plan is over the shape exactly when it is inside the
/// outline, away from the outline itself.
#[test]
fn the_outline_bounds_the_faces() {
    for shape in SHAPES.iter() {
        let outline = shape.outline();
        let bounds = shape.mesh().bounds();
        let inside = |p: Point| {
            // Crossings of a ray along +X.
            outline
                .iter()
                .zip(outline.iter().cycle().skip(1))
                .filter(|(a, b)| {
                    (a.y > p.y) != (b.y > p.y)
                        && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
                })
                .count()
                % 2
                == 1
        };
        let mut over = 0;
        for a in 0..=60_u32 {
            for b in 0..=40_u32 {
                let p = Point::new(
                    bounds.min.x + (bounds.max.x - bounds.min.x) * (f64::from(a) + 0.37) / 61.0,
                    bounds.min.y + (bounds.max.y - bounds.min.y) * (f64::from(b) + 0.61) / 41.0,
                );
                if from_outline_mm(shape, p) < 1e-6 {
                    continue;
                }
                assert_eq!(
                    shape.span_mm(p).is_some(),
                    inside(p),
                    "{} at {p:?}",
                    shape.name()
                );
                over += u32::from(inside(p));
            }
        }
        assert!(over > 500, "{}: {over}", shape.name());
    }
}
