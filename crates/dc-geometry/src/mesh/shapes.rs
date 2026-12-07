// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Exact shapes for tests, in this crate and, with the `test-support`
//! feature, in the crates above it (`docs/specs/phase-7/design.md`, "Test
//! plan"): a cube, a cone, a hemisphere, a wedge, a stepped mesa and a
//! mushroom with an overhanging cap; and a ball and a toothed bar, apart
//! from those; and, in [`two_faced`], the shapes of two-sided machining,
//! with both faces as closed forms. Each is a closed mesh wound
//! counter-clockwise seen from outside, with the height of its top
//! surface as a closed form, so a test can say what a grid or a toolpath
//! should hold without a second sampler to trust.
//!
//! The closed form is of the mesh and not of the smooth solid it stands
//! for: a round shape is turned in flat faces, and its height is given
//! over those faces. So the two agree to rounding, however coarse the
//! turning.

#![allow(
    clippy::expect_used,
    reason = "a fixture that cannot be built is a broken test, reported by panicking"
)]

pub mod two_faced;

pub use two_faced::{TwoFaced, ball_at, ball_in_block, lens, span_over, spoon, two_sided_spoon};

use super::TriMesh;
use crate::point::{Point, Point3, Rect};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// How far past a shape's edge a point still counts as over it, as a
/// fraction of the shape's size: rounding in the caller's own arithmetic.
const EDGE_SLACK: f64 = 1e-12;

/// A closed mesh and the height of its top surface as a closed form.
#[derive(Debug, Clone)]
pub struct ExactShape {
    name: &'static str,
    mesh: TriMesh,
    top: Top,
}

/// What a shape's top surface is, for [`ExactShape::top_mm`].
#[derive(Debug, Clone)]
enum Top {
    /// Flat at `z_mm` over `plan`.
    Flat { plan: Rect, z_mm: f64 },
    /// Rising along X from 0 at `plan`'s lowest X to `height_mm` at its
    /// highest.
    Ramp { plan: Rect, height_mm: f64 },
    /// A toothed bar's: `height_mm` over the first `end_mm` of `plan`
    /// along X, then teeth `pitch_mm` long, each rising from
    /// `height_mm − rise_mm` to `height_mm`.
    Teeth {
        plan: Rect,
        end_mm: f64,
        pitch_mm: f64,
        rise_mm: f64,
        height_mm: f64,
    },
    /// A profile turned about the vertical through `centre` in
    /// `segments` flat sectors; `profile` is (radius, height) pairs from
    /// the foot of the axis round the outside to its top.
    Turned {
        centre: Point,
        profile: Vec<(f64, f64)>,
        segments: u32,
    },
}

impl ExactShape {
    /// What the shape is, for a failing test's message.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The mesh, millimetres, standing on Z = 0.
    #[must_use]
    pub fn mesh(&self) -> &TriMesh {
        &self.mesh
    }

    /// The height of the top surface over `p`, millimetres: the highest
    /// the mesh reaches there. `None` where the mesh is not over `p`. On
    /// a wall it is the wall's top.
    #[must_use]
    pub fn top_mm(&self, p: Point) -> Option<f64> {
        match &self.top {
            Top::Flat { plan, z_mm } => within(*plan, p).then_some(*z_mm),
            Top::Ramp { plan, height_mm } => within(*plan, p).then(|| {
                let along = (p.x - plan.min.x) / plan.width_mm();
                height_mm * along.clamp(0.0, 1.0)
            }),
            Top::Teeth {
                plan,
                end_mm,
                pitch_mm,
                rise_mm,
                height_mm,
            } => within(*plan, p).then(|| {
                let along_mm = p.x - plan.min.x - end_mm;
                let up = (along_mm / pitch_mm).rem_euclid(1.0);
                // On a tooth's wall, and on the block, it is the top.
                if along_mm <= 0.0 || up <= EDGE_SLACK || up >= 1.0 - EDGE_SLACK {
                    *height_mm
                } else {
                    height_mm - rise_mm * (1.0 - up)
                }
            }),
            Top::Turned {
                centre,
                profile,
                segments,
            } => turned_top_mm(profile, *segments, *centre, p),
        }
    }

    /// The steepest the top surface climbs away from its walls,
    /// millimetres of height a millimetre across: what bounds how far a
    /// height one cell away can differ.
    #[must_use]
    pub fn steepest_slope(&self) -> f64 {
        match &self.top {
            Top::Flat { .. } => 0.0,
            Top::Ramp { plan, height_mm } => height_mm / plan.width_mm(),
            Top::Teeth {
                pitch_mm, rise_mm, ..
            } => rise_mm / pitch_mm,
            Top::Turned {
                profile, segments, ..
            } => {
                let across = (PI / f64::from(*segments)).cos();
                profile
                    .windows(2)
                    .filter_map(|pair| match pair {
                        [(r0, z0), (r1, z1)] if (r1 - r0).abs() > EDGE_SLACK => {
                            Some(((z1 - z0) / (r1 - r0)).abs() / across)
                        }
                        _ => None,
                    })
                    .fold(0.0, f64::max)
            }
        }
    }
}

/// True when `p` is over `plan`, its edges included.
fn within(plan: Rect, p: Point) -> bool {
    let slack_mm = EDGE_SLACK * (plan.width_mm() + plan.height_mm());
    p.x >= plan.min.x - slack_mm
        && p.x <= plan.max.x + slack_mm
        && p.y >= plan.min.y - slack_mm
        && p.y <= plan.max.y + slack_mm
}

/// The height over `p` of `profile` turned in `segments` flat sectors.
///
/// Every face of a sector lies between two horizontal chords, so its
/// height depends only on how far `p` is along the sector's middle
/// direction: the ring through `p` is the `segments`-gon whose corners
/// are at radius `ring_mm`, and the height is the profile's at that
/// radius, the highest where the profile passes it more than once.
fn turned_top_mm(profile: &[(f64, f64)], segments: u32, centre: Point, p: Point) -> Option<f64> {
    let sector_rad = TAU / f64::from(segments);
    let (dx, dy) = (p.x - centre.x, p.y - centre.y);
    let along_mm = (0..segments)
        .map(|k| {
            let middle_rad = (f64::from(k) + 0.5) * sector_rad;
            dx * middle_rad.cos() + dy * middle_rad.sin()
        })
        .fold(0.0, f64::max);
    let ring_mm = along_mm / (sector_rad / 2.0).cos();
    let widest_mm = profile.iter().map(|&(r, _)| r).fold(0.0, f64::max);
    let slack_mm = EDGE_SLACK * widest_mm;
    profile
        .windows(2)
        .filter_map(|pair| {
            let [(r0, z0), (r1, z1)] = pair else {
                return None;
            };
            let (near_mm, far_mm) = (r0.min(*r1), r0.max(*r1));
            if ring_mm < near_mm - slack_mm || ring_mm > far_mm + slack_mm {
                return None;
            }
            if far_mm - near_mm <= slack_mm {
                return Some(z0.max(*z1));
            }
            let t = ((ring_mm - r0) / (r1 - r0)).clamp(0.0, 1.0);
            Some(z0 + (z1 - z0) * t)
        })
        .reduce(f64::max)
}

/// The six shapes at sizes that suit a test: tens of millimetres, a few
/// hundred faces at most.
#[must_use]
pub fn all() -> Vec<ExactShape> {
    vec![
        cube(20.0),
        cone(15.0, 20.0, 48),
        hemisphere(15.0, 48, 12),
        wedge(30.0, 20.0, 10.0),
        stepped_mesa(&[(20.0, 4.0), (13.0, 9.0), (6.0, 15.0)], 32),
        mushroom(5.0, 10.0, 14.0, 3.0, 4.0, 32),
    ]
}

/// A cube of `side_mm` with a corner at the origin, in the positive
/// octant.
#[must_use]
pub fn cube(side_mm: f64) -> ExactShape {
    let max = Point3::new(side_mm, side_mm, side_mm);
    ExactShape {
        name: "cube",
        mesh: block(Point3::default(), max),
        top: Top::Flat {
            plan: Rect {
                min: Point::default(),
                max: max.xy(),
            },
            z_mm: side_mm,
        },
    }
}

/// The box from `min` to `max`, millimetres: eight corners and twelve
/// faces, as PureCutCNC's tests build theirs.
#[must_use]
pub fn block(min: Point3, max: Point3) -> TriMesh {
    let positions = vec![
        Point3::new(min.x, min.y, min.z),
        Point3::new(max.x, min.y, min.z),
        Point3::new(max.x, max.y, min.z),
        Point3::new(min.x, max.y, min.z),
        Point3::new(min.x, min.y, max.z),
        Point3::new(max.x, min.y, max.z),
        Point3::new(max.x, max.y, max.z),
        Point3::new(min.x, max.y, max.z),
    ];
    let triangles = vec![
        // Bottom, top.
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        // Lowest Y, highest Y.
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 7],
        [2, 7, 6],
        // Highest X, lowest X.
        [1, 2, 6],
        [1, 6, 5],
        [0, 4, 7],
        [0, 7, 3],
    ];
    TriMesh::new(positions, triangles).expect("a box is a mesh")
}

/// A ramp `length_mm` along X and `width_mm` along Y from the origin,
/// rising from nothing at X = 0 to `height_mm` at X = `length_mm`, where
/// it ends in a wall.
#[must_use]
pub fn wedge(length_mm: f64, width_mm: f64, height_mm: f64) -> ExactShape {
    let positions = vec![
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(length_mm, 0.0, 0.0),
        Point3::new(length_mm, width_mm, 0.0),
        Point3::new(0.0, width_mm, 0.0),
        Point3::new(length_mm, 0.0, height_mm),
        Point3::new(length_mm, width_mm, height_mm),
    ];
    let triangles = vec![
        // Bottom.
        [0, 3, 2],
        [0, 2, 1],
        // The ramp.
        [0, 4, 5],
        [0, 5, 3],
        // The wall at the high end.
        [1, 2, 5],
        [1, 5, 4],
        // The two sides.
        [0, 1, 4],
        [3, 5, 2],
    ];
    ExactShape {
        name: "wedge",
        mesh: TriMesh::new(positions, triangles).expect("a wedge is a mesh"),
        top: Top::Ramp {
            plan: Rect {
                min: Point::default(),
                max: Point::new(length_mm, width_mm),
            },
            height_mm,
        },
    }
}

/// A cone on the origin: a base of `radius_mm` at Z = 0 turned in
/// `segments` flat faces, its point `height_mm` up the Z axis.
#[must_use]
pub fn cone(radius_mm: f64, height_mm: f64, segments: u32) -> ExactShape {
    turned(
        "cone",
        vec![(0.0, 0.0), (radius_mm, 0.0), (0.0, height_mm)],
        segments,
    )
}

/// A dome on the origin: the upper half of a ball of `radius_mm`, in
/// `segments` sectors and `rings` bands from its rim to its pole.
#[must_use]
pub fn hemisphere(radius_mm: f64, segments: u32, rings: u32) -> ExactShape {
    let mut profile = vec![(0.0, 0.0)];
    profile.extend((0..rings).map(|k| {
        let up_rad = FRAC_PI_2 * f64::from(k) / f64::from(rings);
        (radius_mm * up_rad.cos(), radius_mm * up_rad.sin())
    }));
    profile.push((0.0, radius_mm));
    turned("hemisphere", profile, segments)
}

/// A whole ball standing on the origin, its lowest point at Z = 0 and
/// its middle at `radius_mm`: `segments` sectors and `2 · rings` bands
/// from pole to pole, one ring of corners on its equator. It is widest
/// half way up, where no shape of [`all`] is: below its equator every
/// face looks down, and what it has between two heights can be wider
/// than it is at either. It is not one of [`all`].
#[must_use]
pub fn ball(radius_mm: f64, segments: u32, rings: u32) -> ExactShape {
    let mut profile = vec![(0.0, 0.0)];
    profile.extend((1..2 * rings).map(|k| {
        let up_rad = FRAC_PI_2 * (f64::from(k) / f64::from(rings) - 1.0);
        // The equator's ring is at the radius itself, not a rounding
        // of its cosine.
        if k == rings {
            (radius_mm, radius_mm)
        } else {
            (
                radius_mm * up_rad.cos(),
                radius_mm + radius_mm * up_rad.sin(),
            )
        }
    }));
    profile.push((0.0, 2.0 * radius_mm));
    turned("ball", profile, segments)
}

/// Round terraces on the origin: `steps` are (radius, height of its
/// flat) from the widest and lowest inwards, each with a vertical wall
/// down to the one before, the first down to Z = 0.
#[must_use]
pub fn stepped_mesa(steps: &[(f64, f64)], segments: u32) -> ExactShape {
    let mut profile = vec![(0.0, 0.0)];
    let mut below_mm = 0.0;
    for &(radius_mm, flat_mm) in steps {
        profile.push((radius_mm, below_mm));
        profile.push((radius_mm, flat_mm));
        below_mm = flat_mm;
    }
    profile.push((0.0, below_mm));
    turned("stepped mesa", profile, segments)
}

/// A mushroom on the origin: a stem of `stem_radius_mm` and
/// `stem_height_mm`, and on it a cap of `cap_radius_mm` whose flat
/// underside overhangs the stem, with a rim `rim_mm` high and a crown
/// rising `crown_mm` more to the axis.
#[must_use]
pub fn mushroom(
    stem_radius_mm: f64,
    stem_height_mm: f64,
    cap_radius_mm: f64,
    rim_mm: f64,
    crown_mm: f64,
    segments: u32,
) -> ExactShape {
    let rim_top_mm = stem_height_mm + rim_mm;
    turned(
        "mushroom",
        vec![
            (0.0, 0.0),
            (stem_radius_mm, 0.0),
            (stem_radius_mm, stem_height_mm),
            (cap_radius_mm, stem_height_mm),
            (cap_radius_mm, rim_top_mm),
            (0.0, rim_top_mm + crown_mm),
        ],
        segments,
    )
}

/// A flat bar with a row of shallow teeth along its top, as a ratchet's
/// rack has: from the origin, a block `end_mm` long and `base_mm +
/// rise_mm` high, then `teeth` teeth along X, each `pitch_mm` long,
/// rising from `base_mm` to the bar's full height and ending in a wall;
/// `width_mm` along Y, the teeth running its whole width. One closed
/// mesh, no face inside it. The valleys between the teeth are as wide
/// at a height as the height is above `base_mm`, by `pitch_mm /
/// rise_mm`: what a tool wider than that cannot enter. It is not one of
/// [`all`].
#[must_use]
pub fn toothed_bar(
    teeth: u32,
    pitch_mm: f64,
    width_mm: f64,
    base_mm: f64,
    rise_mm: f64,
    end_mm: f64,
) -> ExactShape {
    let height_mm = base_mm + rise_mm;
    let mut positions: Vec<Point3> = Vec::new();
    let mut at = |x: f64, y: f64, z: f64| {
        let p = Point3::new(x, y, z);
        let found = positions.iter().position(|q| *q == p);
        let index = found.unwrap_or_else(|| {
            positions.push(p);
            positions.len() - 1
        });
        u32::try_from(index).expect("a fixture is small")
    };
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    // A column is the block, then each tooth: from `left` to `right`
    // along X, its top `left_top` high at its left and the bar's full
    // height at its right, where a wall drops to the next one's left.
    let mut columns = vec![(0.0, end_mm, height_mm)];
    columns.extend((0..teeth).map(|k| {
        let left = end_mm + f64::from(k) * pitch_mm;
        (left, left + pitch_mm, base_mm)
    }));
    let last = columns.len() - 1;
    for (index, (left, right, left_top)) in columns.into_iter().enumerate() {
        // The five corners of the column's side, at each side of the bar.
        let side = |at: &mut dyn FnMut(f64, f64, f64) -> u32, y: f64| {
            [
                at(left, y, 0.0),
                at(right, y, 0.0),
                at(right, y, base_mm),
                at(right, y, height_mm),
                at(left, y, left_top),
            ]
        };
        let [bl0, br0, mr0, tr0, tl0] = side(&mut at, 0.0);
        let [bl1, br1, mr1, tr1, tl1] = side(&mut at, width_mm);
        // The side at the lowest Y, seen from −Y, and at the highest.
        triangles.push([bl0, br0, mr0]);
        triangles.push([bl0, mr0, tr0]);
        triangles.push([bl0, tr0, tl0]);
        triangles.push([bl1, mr1, br1]);
        triangles.push([bl1, tr1, mr1]);
        triangles.push([bl1, tl1, tr1]);
        let mut quad = |a: u32, b: u32, c: u32, d: u32| {
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        };
        // Bottom, top, and the wall at the right from the next
        // column's top up.
        quad(bl0, bl1, br1, br0);
        quad(tl0, tr0, tr1, tl1);
        quad(mr0, mr1, tr1, tr0);
        if index == 0 {
            quad(bl0, tl0, tl1, bl1);
        }
        if index == last {
            quad(br0, br1, mr1, mr0);
        }
    }
    let length_mm = end_mm + f64::from(teeth) * pitch_mm;
    let plan = Rect {
        min: Point::default(),
        max: Point::new(length_mm, width_mm),
    };
    ExactShape {
        name: "toothed bar",
        mesh: TriMesh::new(positions, triangles).expect("a toothed bar is a mesh"),
        top: Top::Teeth {
            plan,
            end_mm,
            pitch_mm,
            rise_mm,
            height_mm,
        },
    }
}

/// `profile` turned about the Z axis in `segments` flat sectors, the
/// first corner of each ring on +X. The profile runs from the foot of
/// the axis round the outside to its top, the solid on its left, so
/// every face comes out counter-clockwise seen from outside.
fn turned(name: &'static str, profile: Vec<(f64, f64)>, segments: u32) -> ExactShape {
    let mut positions = Vec::new();
    // Where each profile point's ring starts, and whether it is a ring or
    // the one point a radius of nothing gives.
    let rings: Vec<(u32, bool)> = profile
        .iter()
        .map(|&(radius_mm, z_mm)| {
            let first = u32::try_from(positions.len()).expect("a fixture is small");
            let on_axis = radius_mm <= 0.0;
            if on_axis {
                positions.push(Point3::new(0.0, 0.0, z_mm));
            } else {
                positions.extend((0..segments).map(|k| {
                    let at_rad = TAU * f64::from(k) / f64::from(segments);
                    Point3::new(radius_mm * at_rad.cos(), radius_mm * at_rad.sin(), z_mm)
                }));
            }
            (first, on_axis)
        })
        .collect();
    let corner = |(first, on_axis): (u32, bool), k: u32| {
        if on_axis { first } else { first + k % segments }
    };
    let mut triangles = Vec::new();
    for pair in rings.windows(2) {
        let [a, b] = pair else { continue };
        for k in 0..segments {
            let (a0, a1) = (corner(*a, k), corner(*a, k + 1));
            let (b0, b1) = (corner(*b, k), corner(*b, k + 1));
            if a0 != a1 {
                triangles.push([a0, a1, b1]);
            }
            if b0 != b1 {
                triangles.push([a0, b1, b0]);
            }
        }
    }
    ExactShape {
        name,
        mesh: TriMesh::new(positions, triangles).expect("a turned shape is a mesh"),
        top: Top::Turned {
            centre: Point::default(),
            profile,
            segments,
        },
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "test code reports failure by panicking"
    )]

    use super::*;
    use crate::assert_approx_eq;

    /// Six times the volume a closed mesh encloses, by the divergence
    /// theorem: positive when every face is counter-clockwise from
    /// outside.
    fn six_volumes_mm3(mesh: &TriMesh) -> f64 {
        mesh.corners()
            .map(|[a, b, c]| {
                a.x * (b.y * c.z - b.z * c.y) - a.y * (b.x * c.z - b.z * c.x)
                    + a.z * (b.x * c.y - b.y * c.x)
            })
            .sum()
    }

    /// Every shape is wound outwards: its volume by its faces is the
    /// volume its sizes give.
    #[test]
    fn each_shape_encloses_its_volume() {
        assert_approx_eq!(six_volumes_mm3(cube(20.0).mesh()), 6.0 * 8000.0, 1e-6);
        assert_approx_eq!(
            six_volumes_mm3(wedge(30.0, 20.0, 10.0).mesh()),
            6.0 * 3000.0,
            1e-6
        );
        // A cone over a 48-gon: a third of the base's area times the height.
        let base_mm2 = 0.5 * 48.0 * 15.0 * 15.0 * (TAU / 48.0).sin();
        assert_approx_eq!(
            six_volumes_mm3(cone(15.0, 20.0, 48).mesh()),
            6.0 * base_mm2 * 20.0 / 3.0,
            1e-6
        );
        for shape in all() {
            assert!(
                six_volumes_mm3(shape.mesh()) > 0.0,
                "{} is inside out",
                shape.name()
            );
        }
    }

    /// The closed form is of the mesh: at every corner of a shape the
    /// top is at or above the corner, and at a corner on the top surface
    /// it is the corner.
    #[test]
    fn the_closed_form_passes_through_the_corners() {
        for shape in all() {
            for (index, p) in shape.mesh().positions().iter().enumerate() {
                let top_mm = shape
                    .top_mm(p.xy())
                    .unwrap_or_else(|| panic!("{}: corner {index} is off the shape", shape.name()));
                assert!(
                    top_mm >= p.z - 1e-9,
                    "{}: corner {index} at {} is above the top {top_mm}",
                    shape.name(),
                    p.z
                );
            }
        }
        let cone = cone(15.0, 20.0, 48);
        assert_approx_eq!(cone.top_mm(Point::new(0.0, 0.0)).unwrap(), 20.0, 1e-12);
        assert_approx_eq!(cone.top_mm(Point::new(15.0, 0.0)).unwrap(), 0.0, 1e-9);
        assert!(cone.top_mm(Point::new(15.1, 0.0)).is_none());
        let mushroom = mushroom(5.0, 10.0, 14.0, 3.0, 4.0, 32);
        // Under the cap and beside the stem, the top is the cap's.
        let on_cap = mushroom.top_mm(Point::new(10.0, 0.0)).unwrap();
        assert!(on_cap > 13.0 && on_cap < 17.0, "{on_cap}");
    }

    /// The ball is closed and wound outwards, stands on Z = 0, is
    /// widest at its equator, and its top is its upper half: over its
    /// rim the top is the equator's height, not the foot's.
    #[test]
    fn the_ball_is_widest_half_way_up() {
        let ball = ball(10.0, 48, 12);
        let volume_mm3 = six_volumes_mm3(ball.mesh()) / 6.0;
        let round_mm3 = 4.0 / 3.0 * PI * 1000.0;
        assert!(
            volume_mm3 > 0.97 * round_mm3 && volume_mm3 < round_mm3,
            "{volume_mm3}"
        );
        let bounds = ball.mesh().bounds();
        assert_approx_eq!(bounds.min.z, 0.0, 1e-12);
        assert_approx_eq!(bounds.max.z, 20.0, 1e-12);
        assert_approx_eq!(bounds.max.x, 10.0, 1e-12);
        let widest = ball
            .mesh()
            .positions()
            .iter()
            .filter(|p| p.xy().distance_to(Point::new(0.0, 0.0)) > 10.0 - 1e-9)
            .map(|p| p.z)
            .collect::<Vec<_>>();
        assert_eq!(widest.len(), 48);
        assert!(widest.iter().all(|z| (*z - 10.0).abs() < 1e-12));
        assert_approx_eq!(ball.top_mm(Point::new(0.0, 0.0)).unwrap(), 20.0, 1e-12);
        assert_approx_eq!(ball.top_mm(Point::new(10.0, 0.0)).unwrap(), 10.0, 1e-9);
        assert!(ball.top_mm(Point::new(10.1, 0.0)).is_none());
        assert!(ball.mesh().has_overhang());
    }

    /// The toothed bar is one closed mesh wound outwards: its volume is
    /// the block's and the teeth's, every edge is shared by two faces
    /// that run along it opposite ways, and its top is the closed form.
    #[test]
    fn the_toothed_bar_is_closed_and_its_top_is_its_teeth() {
        let bar = toothed_bar(5, 12.0, 12.0, 3.0, 3.0, 6.0);
        let block_mm3 = 6.0 * 12.0 * 6.0;
        let teeth_mm3 = 5.0 * 12.0 * 12.0 * (3.0 + 1.5);
        assert_approx_eq!(
            six_volumes_mm3(bar.mesh()),
            6.0 * (block_mm3 + teeth_mm3),
            1e-6
        );
        let mut edges = std::collections::HashMap::new();
        for [a, b, c] in bar.mesh().triangles() {
            for (from, to) in [(a, b), (b, c), (c, a)] {
                *edges.entry((*from, *to)).or_insert(0_u32) += 1;
            }
        }
        for ((from, to), count) in &edges {
            assert_eq!(*count, 1, "edge {from} to {to}");
            assert_eq!(edges.get(&(*to, *from)), Some(&1), "edge {to} to {from}");
        }
        let bounds = bar.mesh().bounds();
        assert_approx_eq!(bounds.max.x, 66.0, 1e-12);
        assert_approx_eq!(bounds.max.y, 12.0, 1e-12);
        assert_approx_eq!(bounds.max.z, 6.0, 1e-12);
        assert!(!bar.mesh().has_overhang());
        // The block, a valley's foot, half way up a tooth, a wall.
        assert_approx_eq!(bar.top_mm(Point::new(3.0, 6.0)).unwrap(), 6.0, 1e-12);
        assert_approx_eq!(bar.top_mm(Point::new(6.0 + 1e-6, 6.0)).unwrap(), 3.0, 1e-6);
        assert_approx_eq!(bar.top_mm(Point::new(12.0, 6.0)).unwrap(), 4.5, 1e-12);
        assert_approx_eq!(bar.top_mm(Point::new(18.0, 6.0)).unwrap(), 6.0, 1e-12);
        assert!(bar.top_mm(Point::new(66.1, 6.0)).is_none());
        for p in bar.mesh().positions() {
            assert!(bar.top_mm(p.xy()).unwrap() >= p.z - 1e-9, "{p:?}");
        }
    }
}
