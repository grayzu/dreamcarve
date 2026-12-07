// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Shapes with a closed form for each face, for two-sided machining
//! (`docs/specs/phase-7/two-sided-design.md`, "The generated shapes"): a
//! lens, a ball at a centre, and a spoon. Each is a closed mesh wound
//! counter-clockwise seen from outside, with the highest and the lowest
//! it reaches over a point as closed forms, and its edge line: its
//! outline, with the height at which it is widest there.
//!
//! All three are DreamCarve's own, made here from formulas. Nothing is
//! taken from a model file.
//!
//! As the shapes beside them, the closed forms are of the mesh and not
//! of the smooth solid it stands for. A turned shape's are its profile
//! over the ring through the point; the spoon's are its lattice's flat
//! triangles, found by the point's place in the lattice and not by a
//! search of the mesh. [`span_over`] is that search, over the triangles
//! of any mesh, for a test to hold the closed forms to: it is a
//! reference for tests, and nothing to do with
//! [`crate::HeightGrid`]'s sampling.
//!
//! The meshes are the same numbers in every build and on every platform
//! (`docs/rust-guidelines.md`, determinism): made of additions,
//! multiplications, divisions and square roots, which IEEE 754 rounds
//! one way, with the sines and cosines summed as series here and not
//! taken from the platform's library, whose last bit is its own.

use crate::mesh::{Box3, TriMesh};
use crate::point::{Point, Point3};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// How far outside a flat face's edge a point still counts as over it,
/// as a fraction of the face: rounding in the caller's own arithmetic.
const FACE_SLACK: f64 = 1e-9;

/// How far past a turned shape's rim a point still counts as over it, as
/// a fraction of its radius.
const RIM_SLACK: f64 = 1e-12;

/// Twice the area in plan, mm², below which a face is on edge and has
/// no height over a point.
const ON_EDGE_MM2: f64 = 1e-18;

/// A closed mesh with the height of each of its faces as a closed form,
/// and its edge line.
#[derive(Debug, Clone)]
pub struct TwoFaced {
    name: &'static str,
    mesh: TriMesh,
    faces: Faces,
    edge: Vec<Point3>,
}

/// What a shape's two faces are, for [`TwoFaced::span_mm`].
#[derive(Debug, Clone)]
enum Faces {
    /// A profile turned about the vertical through `centre`; `profile`
    /// is (radius, height) pairs from the foot of the axis round the
    /// outside to its top, and `sectors` is, a flat sector, the vector
    /// whose product with a point's offset from the axis is the radius
    /// of the ring through the point.
    Turned {
        centre: Point,
        profile: Vec<(f64, f64)>,
        sectors: Vec<(f64, f64)>,
    },
    /// Two sheets over one lattice in plan: `rows[i]` is the nodes at
    /// `xs_mm[i]`, from the lowest Y to the highest.
    Lattice {
        xs_mm: Vec<f64>,
        rows: Vec<Vec<Node>>,
    },
}

/// A point of a lattice: where it is across, and the two sheets' heights.
#[derive(Debug, Clone, Copy)]
struct Node {
    y_mm: f64,
    top_mm: f64,
    under_mm: f64,
}

impl TwoFaced {
    /// What the shape is, for a failing test's message.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The mesh, millimetres.
    #[must_use]
    pub fn mesh(&self) -> &TriMesh {
        &self.mesh
    }

    /// The lowest and the highest the mesh reaches over `p`,
    /// millimetres, in that order. `None` where the mesh is not over
    /// `p`.
    #[must_use]
    pub fn span_mm(&self, p: Point) -> Option<(f64, f64)> {
        match &self.faces {
            Faces::Turned {
                centre,
                profile,
                sectors,
            } => turned_span_mm(profile, sectors, *centre, p),
            Faces::Lattice { xs_mm, rows } => lattice_span_mm(xs_mm, rows, p),
        }
    }

    /// The height of the top face over `p`, millimetres: the highest
    /// the mesh reaches there. `None` outside the outline.
    #[must_use]
    pub fn top_mm(&self, p: Point) -> Option<f64> {
        self.span_mm(p).map(|(_, top_mm)| top_mm)
    }

    /// The height of the underside over `p`, millimetres: the lowest
    /// the mesh reaches there. `None` outside the outline.
    #[must_use]
    pub fn under_mm(&self, p: Point) -> Option<f64> {
        self.span_mm(p).map(|(under_mm, _)| under_mm)
    }

    /// The edge line: the corners of the outline, counter-clockwise
    /// seen from above, each at the height at which the shape is widest
    /// there. It is closed: the last corner joins the first. The two
    /// faces meet along it.
    #[must_use]
    pub fn edge_line(&self) -> &[Point3] {
        &self.edge
    }

    /// The outline in plan: [`TwoFaced::edge_line`] without its heights.
    #[must_use]
    pub fn outline(&self) -> Vec<Point> {
        self.edge.iter().map(|p| p.xy()).collect()
    }

    /// The height of the edge line at `p_on_outline`, millimetres: at
    /// the point of the outline nearest to it, between the two corners
    /// that point lies between.
    #[must_use]
    pub fn edge_mm(&self, p_on_outline: Point) -> f64 {
        let mut nearest = (f64::INFINITY, 0.0);
        for (from, to) in self.edge.iter().zip(self.edge.iter().cycle().skip(1)) {
            let (ax, ay) = (to.x - from.x, to.y - from.y);
            let length2_mm2 = ax * ax + ay * ay;
            let along = if length2_mm2 > 0.0 {
                let dot = (p_on_outline.x - from.x) * ax + (p_on_outline.y - from.y) * ay;
                (dot / length2_mm2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (dx, dy) = (
                from.x + ax * along - p_on_outline.x,
                from.y + ay * along - p_on_outline.y,
            );
            let away2_mm2 = dx * dx + dy * dy;
            if away2_mm2 < nearest.0 {
                nearest = (away2_mm2, from.z + (to.z - from.z) * along);
            }
        }
        nearest.1
    }
}

/// The sine and the cosine of `x`, radians, to about 1e-16: `x` brought
/// within a half turn of 0, then each series summed to its 27th power,
/// as the test parts of `dc-job` sum theirs. Additions and
/// multiplications in a fixed order, the same on every build.
fn sin_cos(x: f64) -> (f64, f64) {
    let turns = (x / TAU).round();
    let x = (x - turns * TAU).clamp(-PI, PI);
    let square = x * x;
    let (mut sin, mut cos) = (0.0, 0.0);
    let (mut sin_term, mut cos_term) = (x, 1.0);
    for n in 1..=14_u32 {
        sin += sin_term;
        cos += cos_term;
        let n = f64::from(n);
        sin_term *= -square / ((2.0 * n) * (2.0 * n + 1.0));
        cos_term *= -square / ((2.0 * n - 1.0) * (2.0 * n));
    }
    (sin, cos)
}

/// The weights of the corners `a`, `b` and `c` of a face at `p`, in
/// plan: they sum to 1, and each is at least nothing when `p` is over
/// the face. `None` when it is not, or when the face is on edge.
fn weights(a: Point, b: Point, c: Point, p: Point) -> Option<[f64; 3]> {
    let cross =
        |u: Point, v: Point, w: Point| (v.x - u.x) * (w.y - u.y) - (v.y - u.y) * (w.x - u.x);
    let area2_mm2 = cross(a, b, c);
    if area2_mm2.abs() <= ON_EDGE_MM2 {
        return None;
    }
    let wa = cross(p, b, c) / area2_mm2;
    let wb = cross(p, c, a) / area2_mm2;
    let wc = 1.0 - wa - wb;
    (wa >= -FACE_SLACK && wb >= -FACE_SLACK && wc >= -FACE_SLACK).then_some([wa, wb, wc])
}

/// The lowest and the highest `mesh` reaches over `p`, millimetres, by
/// its own triangles: every face is tried, and the height of each one
/// over `p` is taken at `p`'s weights in it. `None` where no face is
/// over `p`. A face on edge in plan (a wall) is passed over: the faces
/// that share its edges give its ends.
///
/// It is the reference a test holds a closed form to, as slow as the
/// mesh is large, and separate from [`crate::HeightGrid`], which samples
/// a mesh for the toolpaths.
#[must_use]
pub fn span_over(mesh: &TriMesh, p: Point) -> Option<(f64, f64)> {
    mesh.corners()
        .filter_map(|[a, b, c]| {
            let [wa, wb, wc] = weights(a.xy(), b.xy(), c.xy(), p)?;
            let z_mm = wa * a.z + wb * b.z + wc * c.z;
            Some((z_mm, z_mm))
        })
        .reduce(|(low, high), (a, b)| (low.min(a), high.max(b)))
}

/// The span over `p` of `profile` turned in flat sectors.
///
/// Every face of a sector lies between two horizontal chords, so its
/// height depends only on the radius of the ring through `p`: the
/// polygon through `p` whose corners are on the sectors' edges. A
/// sector's vector gives that radius for a point in it, and less for a
/// point in another, so the ring is the greatest of them. The span is
/// the profile's lowest and highest at that radius.
fn turned_span_mm(
    profile: &[(f64, f64)],
    sectors: &[(f64, f64)],
    centre: Point,
    p: Point,
) -> Option<(f64, f64)> {
    let (dx, dy) = (p.x - centre.x, p.y - centre.y);
    let ring_mm = sectors
        .iter()
        .map(|&(gx, gy)| dx * gx + dy * gy)
        .fold(0.0, f64::max);
    let widest_mm = profile.iter().map(|&(r, _)| r).fold(0.0, f64::max);
    let slack_mm = RIM_SLACK * widest_mm;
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
                return Some((z0.min(*z1), z0.max(*z1)));
            }
            let t = ((ring_mm - r0) / (r1 - r0)).clamp(0.0, 1.0);
            let z_mm = z0 + (z1 - z0) * t;
            Some((z_mm, z_mm))
        })
        .reduce(|(low, high), (a, b)| (low.min(a), high.max(b)))
}

/// `profile` turned about the vertical through `centre` in `segments`
/// flat sectors, the first corner of each ring on +X. The profile runs
/// from the foot of the axis round the outside to its top, the solid on
/// its left, so every face comes out counter-clockwise seen from
/// outside. `edge_mm` is the height of its widest ring.
fn turned(
    name: &'static str,
    centre: Point,
    profile: Vec<(f64, f64)>,
    segments: u32,
    edge_mm: f64,
) -> TwoFaced {
    // The corners' directions: (cosine, sine) of each sector's start.
    let units: Vec<(f64, f64)> = (0..segments)
        .map(|k| {
            let (sin, cos) = sin_cos(TAU * f64::from(k) / f64::from(segments));
            (cos, sin)
        })
        .collect();
    let mut positions = Vec::new();
    // Where each profile point's ring starts, and whether it is a ring or
    // the one point a radius of nothing gives.
    let rings: Vec<(u32, bool)> = profile
        .iter()
        .map(|&(radius_mm, z_mm)| {
            let first = u32::try_from(positions.len()).expect("a fixture is small");
            let on_axis = radius_mm <= 0.0;
            if on_axis {
                positions.push(Point3::new(centre.x, centre.y, z_mm));
            } else {
                positions.extend(units.iter().map(|&(cos, sin)| {
                    Point3::new(centre.x + radius_mm * cos, centre.y + radius_mm * sin, z_mm)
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
    // A sector's vector: the middle of its chord over that middle's
    // length squared. Its product with either corner's direction is 1.
    let sectors = units
        .iter()
        .zip(units.iter().cycle().skip(1))
        .map(|(&(c0, s0), &(c1, s1))| {
            let (mx, my) = ((c0 + c1) / 2.0, (s0 + s1) / 2.0);
            let length2 = mx * mx + my * my;
            (mx / length2, my / length2)
        })
        .collect();
    let widest_mm = profile.iter().map(|&(r, _)| r).fold(0.0, f64::max);
    let edge = units
        .iter()
        .map(|&(cos, sin)| {
            Point3::new(
                centre.x + widest_mm * cos,
                centre.y + widest_mm * sin,
                edge_mm,
            )
        })
        .collect();
    TwoFaced {
        name,
        mesh: TriMesh::new(positions, triangles).expect("a turned shape is a mesh"),
        faces: Faces::Turned {
            centre,
            profile,
            sectors,
        },
        edge,
    }
}

/// A lens on the origin: two caps of a ball on one rim, a circle of
/// `rim_mm` at Z = `under_mm`, the upper cap `over_mm` high and the
/// lower `under_mm` deep, so it stands on Z = 0 and is widest at its
/// rim all round. Each cap is a different curve when the two heights
/// differ. `segments` sectors, and `rings` bands a cap from its rim to
/// its pole, closer together towards the rim. Neither cap may be higher
/// than the rim is wide: the lens would be widest elsewhere.
#[must_use]
pub fn lens(rim_mm: f64, over_mm: f64, under_mm: f64, segments: u32, rings: u32) -> TwoFaced {
    assert!(
        over_mm > 0.0 && under_mm > 0.0 && over_mm <= rim_mm && under_mm <= rim_mm,
        "a lens's caps are no more than half a ball each"
    );
    let ball_mm = |cap_mm: f64| (rim_mm * rim_mm + cap_mm * cap_mm) / (2.0 * cap_mm);
    // A cap's rings from its pole outwards, short of the rim: (radius,
    // how far the ring is below the pole's tangent plane).
    let cap = |cap_mm: f64| -> Vec<(f64, f64)> {
        let ball_mm = ball_mm(cap_mm);
        (1..rings)
            .map(|k| {
                let (sin, _) = sin_cos(FRAC_PI_2 * f64::from(k) / f64::from(rings));
                let radius_mm = rim_mm * sin;
                let sag_mm = ball_mm - (ball_mm * ball_mm - radius_mm * radius_mm).sqrt();
                (radius_mm, sag_mm)
            })
            .collect()
    };
    let top_mm = under_mm + over_mm;
    let mut profile = vec![(0.0, 0.0)];
    profile.extend(cap(under_mm));
    profile.push((rim_mm, under_mm));
    profile.extend(
        cap(over_mm)
            .into_iter()
            .rev()
            .map(|(r, sag)| (r, top_mm - sag)),
    );
    profile.push((0.0, top_mm));
    turned("lens", Point::default(), profile, segments, under_mm)
}

/// A ball of `radius_mm` about `centre`: `segments` sectors and `2 ·
/// rings` bands from pole to pole, one ring of corners on its equator,
/// where it is widest. Its upper half is its top face and its lower
/// half its underside. [`super::ball`] is the same solid standing on
/// the origin with its top alone; this one is made the same in every
/// build.
#[must_use]
pub fn ball_at(centre: Point3, radius_mm: f64, segments: u32, rings: u32) -> TwoFaced {
    let mut profile = vec![(0.0, centre.z - radius_mm)];
    profile.extend((1..2 * rings).map(|k| {
        let (sin, cos) = sin_cos(FRAC_PI_2 * (f64::from(k) / f64::from(rings) - 1.0));
        // The equator's ring is at the radius itself, not a rounding
        // of its cosine.
        if k == rings {
            (radius_mm, centre.z)
        } else {
            (radius_mm * cos, centre.z + radius_mm * sin)
        }
    }));
    profile.push((0.0, centre.z + radius_mm));
    turned("ball", centre.xy(), profile, segments, centre.z)
}

/// The ball in a block of the two-sided tests: a ball of 10 mm in the
/// middle of a stock 60 × 60 × 26 mm whose lowest corner is the origin,
/// and that stock.
#[must_use]
pub fn ball_in_block() -> (TwoFaced, Box3) {
    let stock = Box3 {
        min: Point3::default(),
        max: Point3::new(60.0, 60.0, 26.0),
    };
    (ball_at(Point3::new(30.0, 30.0, 13.0), 10.0, 48, 12), stock)
}

/// The spoon at the size the two-sided tests use: 250 × 60 × 22 mm, the
/// bowl's wall 2.5 mm, 16 cells across.
#[must_use]
pub fn two_sided_spoon() -> TwoFaced {
    spoon(250.0, 60.0, 22.0, 2.5, 16)
}

/// A spoon: a bowl and a handle, curved on both faces, one closed mesh
/// with no overhang from either side. It lies along X from 0 (the
/// bowl's tip) to `length_mm`, `width_mm` across about Y = 0, from Z = 0
/// (under the bowl's middle) to `thickness_mm` (the handle's crown near
/// its end).
///
/// The outline is an ellipse, the bowl, 0.34 of the length long and
/// `width_mm` wide, joined by a cubic neck to a bar, the handle, that
/// widens from 0.18 to 0.30 of the width and ends in half an ellipse.
/// The edge line is half the thickness up round the bowl, a tenth more
/// at its tip, and climbs along the handle: it is not at one height.
/// The bowl's top is hollow, a paraboloid below its rim; its underside
/// is half an ellipsoid; between them, under the middle of the bowl,
/// is `wall_mm`, measured upright, and the wall is thicker than that
/// towards the rim until the two faces meet at the edge line. The
/// handle is a bar of elliptical section, crowned above and fuller
/// below. `cells` is the lattice's count across, a multiple of 4; along
/// it has 4.25 times as many.
///
/// The mesh is two sheets over one lattice in plan, sharing the corners
/// of the outline, so its faces' heights are the lattice's triangles'.
#[must_use]
pub fn spoon(
    length_mm: f64,
    width_mm: f64,
    thickness_mm: f64,
    wall_mm: f64,
    cells: u32,
) -> TwoFaced {
    assert!(
        cells >= 4 && cells.is_multiple_of(4),
        "a spoon's lattice is a multiple of 4 across"
    );
    let plan = SpoonPlan::new(length_mm, width_mm, thickness_mm, wall_mm);
    let xs_mm = plan.stations_mm(cells);
    // Across, from −1 to 1 and closer together towards the edges: the
    // sine and the cosine of the same angle, one half mirrored on the
    // other so the two halves are each other's image to the bit.
    let half = cells / 2;
    let across: Vec<(f64, f64)> = (0..=cells)
        .map(|j| {
            let from_middle = j.abs_diff(half);
            let (sin, cos) = if from_middle == half {
                (1.0, 0.0)
            } else {
                sin_cos(FRAC_PI_2 * f64::from(from_middle) / f64::from(half))
            };
            (if j < half { -sin } else { sin }, cos)
        })
        .collect();
    let last = xs_mm.len() - 1;
    let rows: Vec<Vec<Node>> = xs_mm
        .iter()
        .enumerate()
        .map(|(i, &x_mm)| {
            let section = plan.section(x_mm);
            across
                .iter()
                .map(|&(s, c)| {
                    if i == 0 || i == last {
                        Node {
                            y_mm: 0.0,
                            top_mm: section.edge_mm,
                            under_mm: section.edge_mm,
                        }
                    } else {
                        Node {
                            y_mm: section.half_width_mm * s,
                            top_mm: section.top_mm(c),
                            under_mm: section.under_mm(c),
                        }
                    }
                })
                .collect()
        })
        .collect();
    // The edge line: along the lowest Y from the bowl's tip to the
    // handle's end, and back along the highest.
    let side = |j: usize| {
        xs_mm
            .iter()
            .zip(&rows)
            .filter_map(move |(&x_mm, row)| {
                let node = row.get(j)?;
                Some(Point3::new(x_mm, node.y_mm, node.top_mm))
            })
            .collect::<Vec<_>>()
    };
    let mut edge = side(0);
    let back = side(cells as usize);
    edge.extend(back.into_iter().rev().skip(1).take(last.saturating_sub(1)));
    TwoFaced {
        name: "spoon",
        mesh: lattice_mesh(&xs_mm, &rows),
        faces: Faces::Lattice { xs_mm, rows },
        edge,
    }
}

/// The spoon's sizes, each a share of its length, width or thickness.
#[derive(Debug, Clone, Copy)]
struct SpoonPlan {
    length_mm: f64,
    /// Half the bowl's length, and where its middle is along X.
    bowl_mm: f64,
    /// Half the bowl's width.
    half_width_mm: f64,
    /// Where the neck starts: the bowl's outline gives way to the
    /// handle's from here to the bowl's far end.
    neck_mm: f64,
    /// Where the edge line stops climbing.
    level_mm: f64,
    /// Where the handle's rounded end starts, and how long it is.
    end_mm: f64,
    end_length_mm: f64,
    /// The handle's half width at the neck and at its rounded end.
    handle_near_mm: f64,
    handle_far_mm: f64,
    /// The edge line's height round the bowl, how much higher the tip
    /// is, and how far it climbs along the handle.
    rim_mm: f64,
    tip_mm: f64,
    climb_mm: f64,
    /// How deep the hollow is below the rim, and the underside.
    hollow_mm: f64,
    belly_mm: f64,
}

/// The handle's crown above its edge line and its depth below, as
/// shares of its half width.
const HANDLE_CROWN: f64 = 0.3;
const HANDLE_BELLY: f64 = 0.45;

/// A section of the spoon across X: its half width, its edge line's
/// height, and its two faces as sums of powers of `c`, which is 1 on
/// the middle line and 0 at the edges (the cosine of the angle whose
/// sine is the place across, −1 to 1).
#[derive(Debug, Clone, Copy)]
struct Section {
    half_width_mm: f64,
    edge_mm: f64,
    /// The top is `edge + crown · c + hollow · c²`.
    crown_mm: f64,
    hollow_mm: f64,
    /// The underside is `edge − belly · c`.
    belly_mm: f64,
}

impl Section {
    fn top_mm(self, c: f64) -> f64 {
        self.edge_mm + self.crown_mm * c + self.hollow_mm * (c * c)
    }

    fn under_mm(self, c: f64) -> f64 {
        self.edge_mm - self.belly_mm * c
    }
}

/// 0 below 0, 1 above 1, and the cubic `3t² − 2t³` between: level at
/// both ends.
fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl SpoonPlan {
    fn new(length_mm: f64, width_mm: f64, thickness_mm: f64, wall_mm: f64) -> Self {
        let bowl_mm = 0.17 * length_mm;
        let end_length_mm = 0.05 * length_mm;
        let handle_far_mm = 0.15 * width_mm;
        let rim_mm = 0.5 * thickness_mm;
        assert!(
            wall_mm > 0.0 && wall_mm < rim_mm,
            "a spoon's wall is thinner than its bowl is deep"
        );
        Self {
            length_mm,
            bowl_mm,
            half_width_mm: 0.5 * width_mm,
            neck_mm: 1.5 * bowl_mm,
            level_mm: 0.6 * length_mm,
            end_mm: length_mm - end_length_mm,
            end_length_mm,
            handle_near_mm: 0.09 * width_mm,
            handle_far_mm,
            rim_mm,
            tip_mm: 0.1 * thickness_mm,
            // The crown where the handle is widest is the top of all.
            climb_mm: thickness_mm - rim_mm - HANDLE_CROWN * handle_far_mm,
            hollow_mm: rim_mm - wall_mm,
            // The underside of the bowl's middle is Z = 0.
            belly_mm: rim_mm,
        }
    }

    /// The section at `x_mm`.
    fn section(&self, x_mm: f64) -> Section {
        // The bowl: 1 at its middle, 0 at its ends, and its root, which
        // is the ellipse.
        let from_middle = (x_mm - self.bowl_mm) / self.bowl_mm;
        let bowl = (1.0 - from_middle * from_middle).max(0.0);
        let bowl_root = bowl.sqrt();
        // The handle's half width: a taper, then half an ellipse.
        let handle_mm = if x_mm <= self.end_mm {
            let along = ((x_mm - self.neck_mm) / (self.end_mm - self.neck_mm)).clamp(0.0, 1.0);
            self.handle_near_mm + (self.handle_far_mm - self.handle_near_mm) * along
        } else {
            let past = (x_mm - self.end_mm) / self.end_length_mm;
            self.handle_far_mm * (1.0 - past * past).max(0.0).sqrt()
        };
        // The neck: how much of the section is the handle's.
        let handle = ease((x_mm - self.neck_mm) / (2.0 * self.bowl_mm - self.neck_mm));
        let of_bowl = 1.0 - handle;
        let to_tip = (1.0 - x_mm / self.bowl_mm).max(0.0);
        let climbed = ease((x_mm - self.neck_mm) / (self.level_mm - self.neck_mm));
        Section {
            half_width_mm: of_bowl * (self.half_width_mm * bowl_root) + handle * handle_mm,
            edge_mm: self.rim_mm + self.tip_mm * (to_tip * to_tip) + self.climb_mm * climbed,
            crown_mm: handle * (HANDLE_CROWN * handle_mm),
            hollow_mm: -(of_bowl * (self.hollow_mm * bowl)),
            belly_mm: of_bowl * (self.belly_mm * bowl_root) + handle * (HANDLE_BELLY * handle_mm),
        }
    }

    /// Where the lattice's rows are along X: closer together towards
    /// the two ends, where the outline turns, with a row at each place
    /// the plan changes.
    fn stations_mm(&self, cells: u32) -> Vec<f64> {
        let mut xs_mm = vec![0.0];
        // The bowl's first half, by the angle round its ellipse.
        for k in 1..cells {
            let (_, cos) = sin_cos(FRAC_PI_2 * f64::from(k) / f64::from(cells));
            xs_mm.push(self.bowl_mm * (1.0 - cos));
        }
        let mut even = |from_mm: f64, to_mm: f64, count: u32| {
            for k in 0..count {
                xs_mm.push(from_mm + (to_mm - from_mm) * (f64::from(k) / f64::from(count)));
            }
        };
        even(self.bowl_mm, self.neck_mm, cells / 4);
        even(self.neck_mm, 2.0 * self.bowl_mm, cells / 2);
        even(2.0 * self.bowl_mm, self.level_mm, cells);
        even(self.level_mm, self.end_mm, cells);
        // The handle's end, by the angle round it.
        let end = cells / 2;
        for k in 0..end {
            let (sin, _) = sin_cos(FRAC_PI_2 * f64::from(k) / f64::from(end));
            xs_mm.push(self.end_mm + self.end_length_mm * sin);
        }
        xs_mm.push(self.length_mm);
        xs_mm
    }
}

/// The two triangles of each cell of a lattice, as the rows and the
/// places across of their corners: the cell between rows `i` and `i +
/// 1` and places `j` and `j + 1` of `across`. A cell in the half of the
/// lowest Y is cut from its lowest corner to its highest, and one in
/// the other half the other way, so the two halves are each other's
/// image. Both sheets are cut alike.
fn cell_faces(i: usize, j: usize, across: usize) -> [[(usize, usize); 3]; 2] {
    if 2 * j < across {
        [
            [(i, j), (i + 1, j), (i + 1, j + 1)],
            [(i, j), (i + 1, j + 1), (i, j + 1)],
        ]
    } else {
        [
            [(i, j), (i + 1, j), (i, j + 1)],
            [(i + 1, j), (i + 1, j + 1), (i, j + 1)],
        ]
    }
}

/// The span over `p` of the two sheets of a lattice: the cells of the
/// rows `p` is between, each triangle's heights at `p`'s weights in it.
fn lattice_span_mm(xs_mm: &[f64], rows: &[Vec<Node>], p: Point) -> Option<(f64, f64)> {
    let length_mm = xs_mm.last().copied().unwrap_or(0.0) - xs_mm.first().copied().unwrap_or(0.0);
    let slack_mm = FACE_SLACK * length_mm;
    let corner = |(i, j): (usize, usize)| -> Option<(Point, Node)> {
        let node = *rows.get(i)?.get(j)?;
        Some((Point::new(*xs_mm.get(i)?, node.y_mm), node))
    };
    let mut span: Option<(f64, f64)> = None;
    for (i, pair) in xs_mm.windows(2).enumerate() {
        let [from_mm, to_mm] = pair else { continue };
        if p.x < from_mm - slack_mm || p.x > to_mm + slack_mm {
            continue;
        }
        let cells = rows.get(i).map_or(0, |row| row.len().saturating_sub(1));
        for face in (0..cells).flat_map(|j| cell_faces(i, j, cells)) {
            let [Some(a), Some(b), Some(c)] = face.map(corner) else {
                continue;
            };
            let Some([wa, wb, wc]) = weights(a.0, b.0, c.0, p) else {
                continue;
            };
            let top_mm = wa * a.1.top_mm + wb * b.1.top_mm + wc * c.1.top_mm;
            let under_mm = wa * a.1.under_mm + wb * b.1.under_mm + wc * c.1.under_mm;
            span = Some(span.map_or((under_mm, top_mm), |(low, high)| {
                (low.min(under_mm), high.max(top_mm))
            }));
        }
    }
    span
}

/// The closed mesh of a lattice's two sheets. The first and the last
/// row are one corner each, and the two sheets share every corner of
/// the outline, so each edge has two faces.
fn lattice_mesh(xs_mm: &[f64], rows: &[Vec<Node>]) -> TriMesh {
    let mut positions: Vec<Point3> = Vec::new();
    let mut put = |x_mm: f64, y_mm: f64, z_mm: f64| {
        positions.push(Point3::new(x_mm, y_mm, z_mm));
        u32::try_from(positions.len() - 1).expect("a fixture is small")
    };
    let last = rows.len().saturating_sub(1);
    // Each row's corners in the top sheet and in the underside.
    let mut sheets: Vec<(Vec<u32>, Vec<u32>)> = Vec::with_capacity(rows.len());
    for (i, (row, &x_mm)) in rows.iter().zip(xs_mm).enumerate() {
        let across = row.len().saturating_sub(1);
        if i == 0 || i == last {
            let tip = row.first().map_or(0, |n| put(x_mm, n.y_mm, n.top_mm));
            sheets.push((vec![tip; row.len()], vec![tip; row.len()]));
            continue;
        }
        let top: Vec<u32> = row.iter().map(|n| put(x_mm, n.y_mm, n.top_mm)).collect();
        let under: Vec<u32> = row
            .iter()
            .zip(&top)
            .enumerate()
            .map(|(j, (n, &shared))| {
                if j == 0 || j == across {
                    shared
                } else {
                    put(x_mm, n.y_mm, n.under_mm)
                }
            })
            .collect();
        sheets.push((top, under));
    }
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    for i in 0..last {
        let cells = rows.get(i).map_or(0, |row| row.len().saturating_sub(1));
        for face in (0..cells).flat_map(|j| cell_faces(i, j, cells)) {
            let index = |under: bool, (i, j): (usize, usize)| {
                sheets
                    .get(i)
                    .and_then(|(top, below)| if under { below.get(j) } else { top.get(j) })
                    .copied()
            };
            let [Some(a), Some(b), Some(c)] = face.map(|at| index(false, at)) else {
                continue;
            };
            if a == b || b == c || a == c {
                continue;
            }
            triangles.push([a, b, c]);
            let [Some(a), Some(b), Some(c)] = face.map(|at| index(true, at)) else {
                continue;
            };
            triangles.push([a, c, b]);
        }
    }
    TriMesh::new(positions, triangles).expect("a lattice is a mesh")
}

#[cfg(test)]
mod tests;
