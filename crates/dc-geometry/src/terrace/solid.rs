// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The drawn solid of a terraced surface (contour heightmap addendum,
//! capability 180; design addendum, "The drawn solid"): each part's top
//! at its height, a wall down from each of its edges to the lower of its
//! two sides, and the footprint's underside. Tops and the underside are
//! cut into trapezoids between the vertices' heights in Y, which is exact
//! for polygons and needs no triangulation library.

use super::{BEYOND, Terraces};
use crate::mesh::TriMesh;
use crate::point::{Point, Point3};

/// How far beside an edge its two sides are asked, mm.
const SIDE_MM: f64 = 1e-6;

/// `rings` (each closed, read by parity) cut into trapezoids between
/// consecutive vertex heights: each `(y0, y1, [left at y0, right at y0,
/// left at y1, right at y1])`.
fn trapezoids(rings: &[Vec<Point>]) -> Vec<(f64, f64, [f64; 4])> {
    // Every edge that is not level, lower end first.
    let mut edges: Vec<(Point, Point)> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    for ring in rings {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            ys.push(a.y);
            if a.y < b.y {
                edges.push((*a, *b));
            } else if b.y < a.y {
                edges.push((*b, *a));
            }
        }
    }
    ys.sort_by(f64::total_cmp);
    ys.dedup();
    edges.sort_by(|p, q| p.0.y.total_cmp(&q.0.y));
    let x_at = |(a, b): &(Point, Point), y: f64| {
        // Every edge kept rises: `b.y > a.y`.
        a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y)
    };
    let mut out = Vec::new();
    let mut active: Vec<(Point, Point)> = Vec::new();
    let mut next = 0;
    for (&y0, &y1) in ys.iter().zip(ys.iter().skip(1)) {
        active.retain(|e| e.1.y > y0);
        while let Some(edge) = edges.get(next) {
            if edge.0.y > y0 {
                break;
            }
            if edge.1.y > y0 {
                active.push(*edge);
            }
            next += 1;
        }
        let mid = f64::midpoint(y0, y1);
        let mut crossing: Vec<(f64, f64, f64)> = active
            .iter()
            .map(|e| (x_at(e, mid), x_at(e, y0), x_at(e, y1)))
            .collect();
        crossing.sort_by(|p, q| p.0.total_cmp(&q.0));
        for [(_, l0, l1), (_, r0, r1)] in crossing.as_chunks::<2>().0 {
            let (l0, l1, r0, r1) = (*l0, *l1, *r0, *r1);
            out.push((y0, y1, [l0, r0, l1, r1]));
        }
    }
    out
}

/// The triangles of a mesh being built, three corners each.
#[derive(Default)]
struct Builder {
    positions: Vec<Point3>,
    triangles: Vec<[u32; 3]>,
}

impl Builder {
    /// A triangle `a`, `b`, `c` (counter-clockwise seen from outside);
    /// one of no area is left out.
    fn triangle(&mut self, a: Point3, b: Point3, c: Point3) {
        let (u, v) = (
            [b.x - a.x, b.y - a.y, b.z - a.z],
            [c.x - a.x, c.y - a.y, c.z - a.z],
        );
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        if n.iter().all(|c| c.abs() <= f64::EPSILON) {
            return;
        }
        let Ok(first) = u32::try_from(self.positions.len()) else {
            return;
        };
        self.positions.extend([a, b, c]);
        self.triangles.push([first, first + 1, first + 2]);
    }

    /// The trapezoids of `rings` at `z`, facing up or down.
    fn flat(&mut self, rings: &[Vec<Point>], z: f64, up: bool) {
        for (y0, y1, [l0, r0, l1, r1]) in trapezoids(rings) {
            let p = |x: f64, y: f64| Point3::new(x, y, z);
            let (a, b, c, d) = (p(l0, y0), p(r0, y0), p(r1, y1), p(l1, y1));
            if up {
                self.triangle(a, b, c);
                self.triangle(a, c, d);
            } else {
                self.triangle(a, c, b);
                self.triangle(a, d, c);
            }
        }
    }
}

impl Terraces {
    /// The solid under the surface down to `bottom` (capability 180):
    /// each part's top at its height; from each of its edges a wall down
    /// to the lower of its two sides, the footprint's edge to `bottom`;
    /// and the footprint's underside at `bottom`. Faces are
    /// counter-clockwise seen from outside. Nothing beyond the footprint
    /// is drawn. `None` for a surface with no part, or one too large for
    /// a mesh.
    #[must_use]
    pub fn solid(&self, bottom: f64) -> Option<TriMesh> {
        let mut built = Builder::default();
        for (k, part) in self.parts.iter().enumerate() {
            let id = u32::try_from(k).ok()?;
            built.flat(&part.rings, part.height, true);
            for ring in &part.rings {
                for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    let (dx, dy) = (b.x - a.x, b.y - a.y);
                    let length = dx.hypot(dy);
                    if length <= 0.0 {
                        continue;
                    }
                    // The right of a → b, and the left.
                    let n = Point::new(dy / length * SIDE_MM, -dx / length * SIDE_MM);
                    let m = Point::new(f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y));
                    let right = self.owner_at(Point::new(m.x + n.x, m.y + n.y));
                    let left = self.owner_at(Point::new(m.x - n.x, m.y - n.y));
                    // Which side is outside this part, and what is there.
                    let (outward_right, other) = if left == id {
                        (true, right)
                    } else if right == id {
                        (false, left)
                    } else {
                        (true, right)
                    };
                    let low = if other == BEYOND || other == id {
                        bottom
                    } else {
                        let there = self.height_of(other);
                        if there >= part.height {
                            continue;
                        }
                        there.max(bottom)
                    };
                    if low >= part.height {
                        continue;
                    }
                    let (a, b) = if outward_right { (*a, *b) } else { (*b, *a) };
                    let at = |p: Point, z: f64| Point3::new(p.x, p.y, z);
                    built.triangle(at(a, low), at(b, low), at(b, part.height));
                    built.triangle(at(a, low), at(b, part.height), at(a, part.height));
                }
            }
        }
        if built.triangles.is_empty() {
            return None;
        }
        built.flat(&self.footprint, bottom, false);
        TriMesh::new(built.positions, built.triangles).ok()
    }
}
