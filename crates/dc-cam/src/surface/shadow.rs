// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What a mesh has above a level that its sections at the levels do not
//! show (`docs/specs/phase-7/design.md`, "Surface Rough", step 2).
//!
//! A flat cutter is a cylinder from its tip up. With its tip at `z` it
//! is in the model when any point of the model at or above `z` is
//! nearer its axis than its radius, so what a level must keep out of is
//! the plan of everything the model has at or above the level: its
//! shadow from there up. The model's section at the level is part of
//! that, and so are its sections at the levels above; but a model that
//! is wider between two levels than at either (a ball about its
//! equator, a leaning post, a flange) has a part in neither.
//!
//! That part is found exactly. Take a point of the shadow that is in no
//! section: over it the model has something between two levels, and
//! nothing at the lower one. Going down from there the model is left
//! through a face that looks down, at a height between the two. So the
//! shadow of a band is the two sections and the plan of every
//! down-looking face in the band, cut to the band, and nothing else;
//! and each of those is plainly in the shadow, so the rule adds nothing
//! it should not. A model with no face that looks down above its foot
//! (anything a three-axis machine can cut whole) has none, and its
//! levels are what they were.
//!
//! Which way a face looks is its winding, and a file's winding is not
//! trusted blind ([`Undersides::of`]): a part of the mesh that is not
//! closed, or not wound one way throughout, or is inside out, gives
//! every face it has that is not a wall.
//!
//! This is DreamCarve's own. PureCutCNC protects the sections of its
//! levels and no more (`surfaceStepdown3d.ts`, `protectedAbove`), and
//! cuts into such a model by up to `step² / (8 r)` where it is round.
//!
//! Y-up: a face's plan is turned counter-clockwise here whichever way
//! it was wound, and the rest is areas and heights.

use super::boundary::BOUNDARY_TOLERANCE_MM;
use dc_geometry::{FillRule, Point, Point3, Polyline, Region, Vertex, resolve_fill};
use std::collections::HashMap;

/// A face whose plan is smaller than this, mm², is passed over: a wall
/// that rounding has tipped, or a face cut to a sliver by a level. What
/// that can hide is narrower than 10⁻⁶ mm.
const MIN_PLAN_MM2: f64 = 1e-14;

/// A face reaches above a level when it is this far above it, mm (the
/// slicer's own measure of a corner on a level).
const Z_EPS_MM: f64 = 1e-8;

/// A face whose plan a level may need.
#[derive(Debug, Clone, Copy)]
struct Face {
    corners: [Point3; 3],
    min_z_mm: f64,
    max_z_mm: f64,
}

/// The faces of a set of meshes that can hold something over a place
/// the sections do not show: those that look down, and every face of a
/// part whose winding cannot be trusted. Highest first.
#[derive(Debug, Clone, Default)]
pub(crate) struct Undersides {
    faces: Vec<Face>,
}

/// A corner as the bits of its three numbers, so that two faces share a
/// corner when a file gave them the same one. Negative zero is zero.
fn corner_key(p: Point3) -> [u64; 3] {
    [
        (p.x + 0.0).to_bits(),
        (p.y + 0.0).to_bits(),
        (p.z + 0.0).to_bits(),
    ]
}

/// Twice the area of a face seen from above, mm²: positive when its
/// corners run counter-clockwise from above, so that it looks up, and
/// negative when it looks down.
fn doubled_plan_mm2([a, b, c]: [Point3; 3]) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Six times the volume between a face and `from`, mm³, positive when
/// the face is wound counter-clockwise seen from the far side of it.
fn six_volumes_mm3([a, b, c]: [Point3; 3], from: Point3) -> f64 {
    let (ax, ay, az) = (a.x - from.x, a.y - from.y, a.z - from.z);
    let (bx, by, bz) = (b.x - from.x, b.y - from.y, b.z - from.z);
    let (cx, cy, cz) = (c.x - from.x, c.y - from.y, c.z - from.z);
    ax * (by * cz - bz * cy) - ay * (bx * cz - bz * cx) + az * (bx * cy - by * cx)
}

/// Disjoint sets of the numbers below a length, by union-find.
struct Sets {
    parent: Vec<usize>,
}

impl Sets {
    fn new(len: usize) -> Self {
        Self {
            parent: (0..len).collect(),
        }
    }

    /// The number that stands for `x`'s set.
    fn root(&mut self, x: usize) -> usize {
        let mut root = x;
        while let Some(&up) = self.parent.get(root) {
            if up == root {
                break;
            }
            root = up;
        }
        let mut at = x;
        while let Some(slot) = self.parent.get_mut(at) {
            if *slot == root {
                break;
            }
            at = std::mem::replace(slot, root);
        }
        root
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        if let Some(slot) = self.parent.get_mut(a) {
            *slot = b;
        }
    }
}

/// How an edge between two corners is used by the faces round it.
struct EdgeUse {
    /// Faces that run along it from its lower-numbered corner.
    forward: u32,
    /// Faces that run along it the other way.
    backward: u32,
    /// The first face that used it.
    first: usize,
}

impl Undersides {
    /// The undersides of `triangles`, the faces of any number of meshes
    /// in one frame.
    ///
    /// The faces fall into parts, each joined edge to edge. A part is
    /// **trusted** when every edge of it is shared by exactly two
    /// faces that run along it opposite ways (it is closed, and wound
    /// one way throughout) and the volume its faces enclose is
    /// positive (that way is outwards). Of a trusted part the faces
    /// that look down are taken; of any other, every face that is not
    /// a wall, which holds the faces that look down whichever those
    /// are. A hollow inside a model is a part of its own, wound
    /// inwards as it should be, with a negative volume: all of its
    /// faces are taken, its ceiling among them. Taking a face that
    /// need not have been costs time and never safety: its plan is
    /// under the model at its own height.
    pub(crate) fn of(triangles: &[[Point3; 3]]) -> Self {
        let mut ids: HashMap<[u64; 3], usize> = HashMap::new();
        let mut edges: HashMap<(usize, usize), EdgeUse> = HashMap::new();
        let mut parts = Sets::new(triangles.len());
        // A face with two corners in one place has no area and no plan.
        let mut flat = vec![false; triangles.len()];
        for (index, corners) in triangles.iter().enumerate() {
            let [a, b, c] = corners.map(|p| {
                let next = ids.len();
                *ids.entry(corner_key(p)).or_insert(next)
            });
            if a == b || b == c || c == a {
                if let Some(slot) = flat.get_mut(index) {
                    *slot = true;
                }
                continue;
            }
            for (from, to) in [(a, b), (b, c), (c, a)] {
                let used = edges
                    .entry((from.min(to), from.max(to)))
                    .or_insert(EdgeUse {
                        forward: 0,
                        backward: 0,
                        first: index,
                    });
                if from < to {
                    used.forward += 1;
                } else {
                    used.backward += 1;
                }
                let first = used.first;
                parts.join(index, first);
            }
        }
        let mut open = vec![false; triangles.len()];
        for used in edges.values() {
            if (used.forward, used.backward) != (1, 1) {
                let root = parts.root(used.first);
                if let Some(slot) = open.get_mut(root) {
                    *slot = true;
                }
            }
        }
        let from = triangles
            .first()
            .map_or(Point3::new(0.0, 0.0, 0.0), |[a, ..]| *a);
        let mut volumes = vec![0.0_f64; triangles.len()];
        for (index, corners) in triangles.iter().enumerate() {
            let root = parts.root(index);
            if let Some(slot) = volumes.get_mut(root) {
                *slot += six_volumes_mm3(*corners, from);
            }
        }
        let mut faces = Vec::new();
        for (index, corners) in triangles.iter().enumerate() {
            if flat.get(index).copied().unwrap_or(true) {
                continue;
            }
            let root = parts.root(index);
            let trusted = !open.get(root).copied().unwrap_or(true)
                && volumes.get(root).copied().unwrap_or(0.0) > 0.0;
            let plan_mm2 = doubled_plan_mm2(*corners) / 2.0;
            let taken = if trusted {
                plan_mm2 <= -MIN_PLAN_MM2
            } else {
                plan_mm2.abs() >= MIN_PLAN_MM2
            };
            if taken {
                let [a, b, c] = *corners;
                faces.push(Face {
                    corners: *corners,
                    min_z_mm: a.z.min(b.z).min(c.z),
                    max_z_mm: a.z.max(b.z).max(c.z),
                });
            }
        }
        faces.sort_by(|a, b| b.max_z_mm.total_cmp(&a.max_z_mm));
        Self { faces }
    }

    /// How many faces are held.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.faces.len()
    }

    /// A walk down through the faces, level by level.
    pub(crate) fn walk(&self) -> Walk<'_> {
        Walk {
            faces: &self.faces,
            next: 0,
            reaching: Vec::new(),
            above_mm: f64::INFINITY,
        }
    }
}

/// A walk down through [`Undersides`]: each level asks for what the
/// faces hold between it and the level asked before.
#[derive(Debug, Clone)]
pub(crate) struct Walk<'u> {
    faces: &'u [Face],
    /// The first face not yet reached.
    next: usize,
    /// The faces that reach below the last level asked.
    reaching: Vec<usize>,
    /// The last level asked, mm; nothing yet when it is infinite.
    above_mm: f64,
}

impl Walk<'_> {
    /// The plan of the faces between `z_mm` and the level asked before
    /// (everything above `z_mm` the first time), as one area: what the
    /// model has at or above `z_mm` that neither level's section need
    /// show. Levels are asked highest first; one at or above the last
    /// gives nothing new.
    ///
    /// A face that only touches the level from below gives nothing: a
    /// cutter at the level touches it and is not in it, as with a flat
    /// of the model at a level ([`super::Sections::at`]).
    pub(crate) fn down_to(&mut self, z_mm: f64) -> Vec<Region> {
        if z_mm >= self.above_mm {
            return Vec::new();
        }
        while let Some(face) = self.faces.get(self.next) {
            if face.max_z_mm <= z_mm + Z_EPS_MM {
                break;
            }
            self.reaching.push(self.next);
            self.next += 1;
        }
        let outlines: Vec<Polyline> = self
            .reaching
            .iter()
            .filter_map(|&index| self.faces.get(index))
            .filter_map(|face| plan_between(face.corners, z_mm, self.above_mm))
            .collect();
        let faces = self.faces;
        self.reaching
            .retain(|&index| faces.get(index).is_some_and(|face| face.min_z_mm < z_mm));
        self.above_mm = z_mm;
        if outlines.is_empty() {
            return Vec::new();
        }
        resolve_fill(&outlines, FillRule::NonZero, BOUNDARY_TOLERANCE_MM)
    }
}

/// Where the edge from `a` to `b` is at height `z_mm`. Worked out from
/// its lower end whichever way the edge is given, so that the two faces
/// an edge joins are cut at the same point, to the last bit.
fn at_height(a: Point3, b: Point3, z_mm: f64) -> Point3 {
    let (low, high) = if (a.z, a.x, a.y) <= (b.z, b.x, b.y) {
        (a, b)
    } else {
        (b, a)
    };
    let along = (z_mm - low.z) / (high.z - low.z);
    Point3::new(
        low.x + (high.x - low.x) * along,
        low.y + (high.y - low.y) * along,
        z_mm,
    )
}

/// `polygon` less what is on the far side of the level `z_mm`: what is
/// at or above it when `keep_above`, at or below it otherwise.
fn cut_at(polygon: &[Point3], z_mm: f64, keep_above: bool) -> Vec<Point3> {
    let kept = |p: Point3| {
        if keep_above { p.z >= z_mm } else { p.z <= z_mm }
    };
    let mut out = Vec::with_capacity(polygon.len() + 1);
    let mut previous = polygon.last().copied();
    for &p in polygon {
        if let Some(q) = previous
            && kept(q) != kept(p)
        {
            out.push(at_height(q, p, z_mm));
        }
        if kept(p) {
            out.push(p);
        }
        previous = Some(p);
    }
    out
}

/// The plan of the part of a face from `low_mm` up to `high_mm`,
/// counter-clockwise; `None` when it is no area.
fn plan_between(corners: [Point3; 3], low_mm: f64, high_mm: f64) -> Option<Polyline> {
    let mut part = cut_at(&corners, low_mm, true);
    if high_mm.is_finite() {
        part = cut_at(&part, high_mm, false);
    }
    let mut points: Vec<Point> = part.iter().map(|p| p.xy()).collect();
    points.dedup();
    if points.len() < 3 {
        return None;
    }
    let doubled_mm2: f64 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(p, q)| p.x * q.y - q.x * p.y)
        .sum();
    if doubled_mm2.abs() < 2.0 * MIN_PLAN_MM2 {
        return None;
    }
    if doubled_mm2 < 0.0 {
        points.reverse();
    }
    Some(Polyline::new(
        points.iter().map(|p| Vertex::line(p.x, p.y)).collect(),
        true,
    ))
}

#[cfg(test)]
mod tests;
