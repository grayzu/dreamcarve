// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/meshSlicing.ts

//! A mesh cut by a level plane: the outlines where it crosses the level
//! (`docs/specs/phase-7/design.md`, "PureCutCNC sources", row
//! `dc-cam::surface::slice`, and "Sections").
//!
//! As upstream: triangles are filed in equal bands of Z so a slice reads
//! only those near its level; a triangle is cut only when it has a corner
//! strictly above the level and one strictly below, so a face lying in
//! the plane gives nothing and callers slice a hair above the level they
//! mean; the pieces are joined into chains by their ends, each chain
//! walked both ways from where it was entered; ends that a file's
//! rounding left a hair apart are stitched; and a chain that still does
//! not close is counted and never closed.
//!
//! Nothing here depends on Y-up or Y-down: a piece's direction is not
//! taken from its face, and a chain's winding is whatever the walk gave,
//! which every reader settles for itself ([`dc_geometry::resolve_fill`]).
//!
//! Three things differ from upstream:
//!
//! - *A corner on the plane.* Upstream takes the first two of a
//!   triangle's three edge crossings. When one corner is on the plane
//!   and the others are either side of it, the first two are that corner
//!   twice, the piece has no length, and the outline loses it. Here the
//!   two crossings are the first two that differ.
//! - *No cache.* Upstream keeps every slice it has made on the mesh, for
//!   ever. A caller here keeps what it asks for.
//! - *A bound on the stitching*, which costs the cube of the number of
//!   open chains: over [`MAX_STITCHED_CHAINS`] of them nothing is
//!   stitched and they stay open, which every reader takes the careful
//!   way.

use dc_geometry::{Point, Point3, TriMesh};
use std::collections::HashMap;

/// How near the level a corner must be to be on it, millimetres;
/// upstream's `Z_EPS`.
const Z_EPS_MM: f64 = 1e-8;

/// Ends nearer than this are one point, millimetres; upstream's
/// `PT_EPS`, and the grid chain ends are told apart on.
const POINT_EPS_MM: f64 = 1e-6;

/// The stitching tolerance as a fraction of the slice's diagonal;
/// upstream's `STITCH_TOLERANCE_SCALE`.
const STITCH_TOLERANCE_SCALE: f64 = 1e-5;

/// The most open chains that are stitched. Finding the nearest pair of
/// ends costs the square of their number and is repeated for each join.
pub const MAX_STITCHED_CHAINS: usize = 2_000;

/// The fewest and the most bands of Z a mesh's triangles are filed in.
const BUCKETS: (usize, usize) = (16, 256);

/// A triangle with the span of Z it covers.
#[derive(Debug, Clone, Copy)]
struct Triangle {
    corners: [Point3; 3],
    min_z_mm: f64,
    max_z_mm: f64,
}

/// A mesh's triangles filed by height, for slicing at many levels.
#[derive(Debug, Clone)]
pub struct SliceIndex {
    triangles: Vec<Triangle>,
    min_z_mm: f64,
    max_z_mm: f64,
    /// The height of a band, millimetres; 0 when the mesh is flat and
    /// has none.
    bucket_step_mm: f64,
    /// The triangles that reach into each band.
    buckets: Vec<Vec<usize>>,
    /// The triangles that span more than half the bands, read at every
    /// level; all of them when there are no bands.
    wide: Vec<usize>,
}

/// One slice of a mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct Slice {
    /// The closed outlines, millimetres, each of three points or more
    /// with its last point joined to its first. Their winding is not
    /// settled.
    pub polygons: Vec<Vec<Point>>,
    /// How many triangles the level cut.
    pub segments: usize,
    /// How many chains did not close. They are in no outline.
    pub open_chains: usize,
}

impl SliceIndex {
    /// The index of `mesh`, in whatever frame the mesh is in.
    #[must_use]
    pub fn new(mesh: &TriMesh) -> Self {
        let triangles: Vec<Triangle> = mesh
            .corners()
            .map(|corners| {
                let [a, b, c] = corners;
                Triangle {
                    corners,
                    min_z_mm: a.z.min(b.z).min(c.z),
                    max_z_mm: a.z.max(b.z).max(c.z),
                }
            })
            .collect();
        let bounds = mesh.bounds();
        let (min_z_mm, max_z_mm) = (bounds.min.z, bounds.max.z);
        let everything = || (0..triangles.len()).collect();
        if max_z_mm - min_z_mm <= Z_EPS_MM {
            let wide = everything();
            return Self {
                triangles,
                min_z_mm,
                max_z_mm,
                bucket_step_mm: 0.0,
                buckets: Vec::new(),
                wide,
            };
        }
        let bucket_count = isqrt_ceil(triangles.len()).clamp(BUCKETS.0, BUCKETS.1);
        let bucket_step_mm = (max_z_mm - min_z_mm) / to_f64(bucket_count);
        let mut buckets = vec![Vec::new(); bucket_count];
        let mut wide = Vec::new();
        for (index, triangle) in triangles.iter().enumerate() {
            let band = |z_mm: f64| band_of((z_mm - min_z_mm) / bucket_step_mm, bucket_count);
            let (start, end) = (band(triangle.min_z_mm), band(triangle.max_z_mm));
            // A tall triangle is cheaper read at every level than filed
            // in most bands.
            if 2 * (end.saturating_sub(start)) > bucket_count {
                wide.push(index);
                continue;
            }
            for bucket in buckets.iter_mut().take(end + 1).skip(start) {
                bucket.push(index);
            }
        }
        Self {
            triangles,
            min_z_mm,
            max_z_mm,
            bucket_step_mm,
            buckets,
            wide,
        }
    }

    /// The mesh's lowest Z, millimetres.
    #[must_use]
    pub fn min_z_mm(&self) -> f64 {
        self.min_z_mm
    }

    /// The mesh's highest Z, millimetres.
    #[must_use]
    pub fn max_z_mm(&self) -> f64 {
        self.max_z_mm
    }

    /// The mesh cut at `z_mm`: every triangle with a corner more than
    /// 10⁻⁸ mm above the level and one as far below gives the piece of
    /// the level inside it, and the pieces are chained. A triangle that
    /// lies in the level, or touches it from one side, gives nothing.
    #[must_use]
    pub fn slice(&self, z_mm: f64) -> Slice {
        let mut segments = Vec::new();
        if self.buckets.is_empty() {
            self.cut(&self.wide, z_mm, &mut segments);
        } else {
            let band = band_of(
                (z_mm - self.min_z_mm) / self.bucket_step_mm,
                self.buckets.len(),
            );
            if let Some(bucket) = self.buckets.get(band) {
                self.cut(bucket, z_mm, &mut segments);
            }
            self.cut(&self.wide, z_mm, &mut segments);
        }
        chain(&segments)
    }

    /// Adds to `segments` the piece of the level `z_mm` inside each of
    /// `candidates` that it cuts.
    fn cut(&self, candidates: &[usize], z_mm: f64, segments: &mut Vec<(Point3, Point3)>) {
        for triangle in candidates.iter().filter_map(|&i| self.triangles.get(i)) {
            if z_mm < triangle.min_z_mm - Z_EPS_MM || z_mm > triangle.max_z_mm + Z_EPS_MM {
                continue;
            }
            let [p0, p1, p2] = triangle.corners;
            let above = [p0, p1, p2].iter().any(|p| p.z - z_mm > Z_EPS_MM);
            let below = [p0, p1, p2].iter().any(|p| p.z - z_mm < -Z_EPS_MM);
            if !(above && below) {
                continue;
            }
            let mut crossings = [(p0, p1), (p1, p2), (p2, p0)]
                .into_iter()
                .filter_map(|(a, b)| edge_cross_z(a, b, z_mm));
            let Some(first) = crossings.next() else {
                continue;
            };
            // Upstream takes the next crossing whatever it is. A corner
            // on the plane is crossed by both its edges, so the next
            // can be the same point and the true far end the third.
            if let Some(second) = crossings.find(|p| *p != first) {
                segments.push((first, second));
            }
        }
    }
}

/// Where the edge from `a` to `b` meets the level `z_mm`: an end within
/// 10⁻⁸ mm of it as it is, else the point between them; `None` when
/// both ends are on one side.
fn edge_cross_z(a: Point3, b: Point3, z_mm: f64) -> Option<Point3> {
    let (dz_a, dz_b) = (a.z - z_mm, b.z - z_mm);
    if dz_a.abs() < Z_EPS_MM {
        return Some(a);
    }
    if dz_b.abs() < Z_EPS_MM {
        return Some(b);
    }
    if dz_a * dz_b > 0.0 {
        return None;
    }
    let t = -dz_a / (dz_b - dz_a);
    Some(Point3::new(
        a.x + (b.x - a.x) * t,
        a.y + (b.y - a.y) * t,
        a.z + (b.z - a.z) * t,
    ))
}

/// The band a height `bands` bands up from the lowest is in, of `count`.
fn band_of(bands: f64, count: usize) -> usize {
    let last = count.saturating_sub(1);
    if bands.is_nan() || bands <= 0.0 {
        return 0;
    }
    // Clamped to the bands there are, at most 256, so the cast is exact.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=last, at most 255"
    )]
    let band = bands.floor().min(to_f64(last)) as usize;
    band.min(last)
}

/// `n` as a float. A count of triangles or bands is far below 2⁵³.
#[allow(
    clippy::cast_precision_loss,
    reason = "a count of triangles, at most two million"
)]
fn to_f64(n: usize) -> f64 {
    n as f64
}

/// The least whole number whose square is at least `n`.
fn isqrt_ceil(n: usize) -> usize {
    let mut root = 1_usize;
    while root.saturating_mul(root) < n {
        root += 1;
    }
    root
}

/// A point of the chaining graph: where pieces meet.
#[derive(Debug, Clone)]
struct Node {
    point: Point3,
    edges: Vec<usize>,
}

/// A piece of the level, between two nodes.
#[derive(Debug, Clone, Copy)]
struct Edge {
    a: usize,
    b: usize,
    visited: bool,
}

impl Edge {
    /// The end that is not `node`.
    fn other(self, node: usize) -> usize {
        if self.a == node { self.b } else { self.a }
    }
}

/// A run of joined pieces.
#[derive(Debug, Clone)]
struct Chain {
    points: Vec<Point3>,
    closed: bool,
}

/// The pieces as a graph: nodes where their ends agree to 10⁻⁶ mm.
struct Graph {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    /// The most points a walk may gather: twice the pieces, upstream's
    /// guard against a walk that does not end.
    limit: usize,
}

/// Which node a point is, by the 10⁻⁶ mm lattice cell it rounds to
/// (upstream's `ptKey`, `toFixed(6)` of each coordinate).
fn node_key(p: Point3) -> [i64; 3] {
    // A coordinate is bounded where a file is read, to metres; a
    // millionth of a millimetre of it is far inside an `i64`.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "millionths of a bounded coordinate; the cast saturates"
    )]
    let cell = |v: f64| (v * 1e6).round() as i64;
    [cell(p.x), cell(p.y), cell(p.z)]
}

impl Graph {
    fn new(segments: &[(Point3, Point3)]) -> Self {
        // A private lookup, never iterated.
        let mut index: HashMap<[i64; 3], usize> = HashMap::new();
        let mut nodes: Vec<Node> = Vec::new();
        let mut edges = Vec::new();
        for &(a, b) in segments {
            let mut node_of = |p: Point3| {
                *index.entry(node_key(p)).or_insert_with(|| {
                    nodes.push(Node {
                        point: p,
                        edges: Vec::new(),
                    });
                    nodes.len() - 1
                })
            };
            let (a, b) = (node_of(a), node_of(b));
            if a == b {
                continue;
            }
            let edge = edges.len();
            edges.push(Edge {
                a,
                b,
                visited: false,
            });
            for end in [a, b] {
                if let Some(node) = nodes.get_mut(end) {
                    node.edges.push(edge);
                }
            }
        }
        Self {
            nodes,
            edges,
            limit: segments.len().saturating_mul(2),
        }
    }

    /// How many pieces end at `node`.
    fn degree(&self, node: usize) -> usize {
        self.nodes.get(node).map_or(0, |n| n.edges.len())
    }

    /// Where to start the chain `edge` is in: an end that is not a plain
    /// pass-through, if it has one.
    fn start_of(&self, edge: Edge) -> usize {
        if self.degree(edge.a) != 2 {
            edge.a
        } else if self.degree(edge.b) != 2 {
            edge.b
        } else {
            edge.a
        }
    }

    /// The unvisited edge to leave `current` by, having come from
    /// `previous`: the first that does not go straight back, or the one
    /// that does when it is the only one left.
    fn next_edge(&self, current: usize, previous: Option<usize>) -> Option<usize> {
        let node = self.nodes.get(current)?;
        let unvisited = |e: &usize| self.edges.get(*e).is_some_and(|edge| !edge.visited);
        node.edges.iter().copied().filter(unvisited).find(|&e| {
            let back = self
                .edges
                .get(e)
                .is_some_and(|edge| Some(edge.other(current)) == previous);
            !back || node.edges.iter().filter(|o| unvisited(o)).all(|&o| o == e)
        })
    }

    /// Walks one chain out of `start`, marking the edges it crosses. The
    /// walk leaves `start` one way only: on a closed ring it comes back
    /// to it, and on an open one the caller walks again for the other
    /// half.
    fn walk_from(&mut self, start: usize) -> Chain {
        let mut points: Vec<Point3> = self.nodes.get(start).map(|n| n.point).into_iter().collect();
        let (mut current, mut previous) = (start, None);
        while let Some(index) = self.next_edge(current, previous) {
            let Some(edge) = self.edges.get_mut(index) else {
                break;
            };
            edge.visited = true;
            let next = edge.other(current);
            if next == start {
                return Chain {
                    points,
                    closed: true,
                };
            }
            if let Some(node) = self.nodes.get(next) {
                points.push(node.point);
            }
            (previous, current) = (Some(current), next);
            if points.len() > self.limit {
                break;
            }
        }
        Chain {
            points,
            closed: false,
        }
    }
}

/// Joins `segments` into chains and stitches the open ones.
fn chain(segments: &[(Point3, Point3)]) -> Slice {
    if segments.is_empty() {
        return Slice {
            polygons: Vec::new(),
            segments: 0,
            open_chains: 0,
        };
    }
    let mut graph = Graph::new(segments);
    let mut chains = Vec::new();
    for index in 0..graph.edges.len() {
        let Some(&first) = graph.edges.get(index) else {
            continue;
        };
        if first.visited {
            continue;
        }
        let start = graph.start_of(first);
        let forward = graph.walk_from(start);
        if forward.closed {
            chains.push(forward);
            continue;
        }
        // An open chain was almost surely entered at its middle, and its
        // other half is unvisited: a second walk from the same point
        // takes the edge the first left behind. Without it the rest
        // comes out two edges at a time (upstream's issue #689).
        let backward = graph.walk_from(start);
        if backward.closed {
            // A lasso: the second half came round through the start.
            // There is no sound join, so both are kept as they came.
            chains.push(forward);
            chains.push(backward);
            continue;
        }
        let mut points: Vec<Point3> = backward.points.into_iter().skip(1).rev().collect();
        points.extend(forward.points);
        chains.push(Chain {
            points,
            closed: false,
        });
    }
    let stitched = stitch(chains, stitch_tolerance_mm(segments));
    let open_chains = stitched.iter().filter(|c| !c.closed).count();
    let polygons = stitched.iter().filter_map(polygon_of).collect();
    Slice {
        polygons,
        segments: segments.len(),
        open_chains,
    }
}

/// How near two ends must be to be stitched, millimetres: a
/// hundred-thousandth of the diagonal of the box round the pieces, and
/// 2 × 10⁻⁶ mm at least.
fn stitch_tolerance_mm(segments: &[(Point3, Point3)]) -> f64 {
    let ends = || segments.iter().flat_map(|&(a, b)| [a, b]);
    let span = |of: fn(Point3) -> f64| {
        let (low, high) = ends().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| {
            (l.min(of(p)), h.max(of(p)))
        });
        high - low
    };
    let diagonal_mm =
        (span(|p| p.x).powi(2) + span(|p| p.y).powi(2) + span(|p| p.z).powi(2)).sqrt();
    (diagonal_mm * STITCH_TOLERANCE_SCALE).max(POINT_EPS_MM * 2.0)
}

/// The distance between two points, millimetres.
fn distance_mm(a: Point3, b: Point3) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt()
}

/// `points` as a ring: without its last point when that is its first
/// again.
fn ring_of(mut points: Vec<Point3>) -> Vec<Point3> {
    if let (Some(&first), Some(&last)) = (points.first(), points.last())
        && points.len() > 1
        && distance_mm(first, last) <= POINT_EPS_MM
    {
        points.pop();
    }
    points
}

/// A closed chain of three points or more as an outline.
fn polygon_of(chain: &Chain) -> Option<Vec<Point>> {
    if !chain.closed || chain.points.len() < 3 {
        return None;
    }
    Some(
        ring_of(chain.points.clone())
            .into_iter()
            .map(Point3::xy)
            .collect(),
    )
}

/// An end of a chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Start,
    Finish,
}

impl End {
    fn of(self, points: &[Point3]) -> Option<Point3> {
        match self {
            Self::Start => points.first().copied(),
            Self::Finish => points.last().copied(),
        }
    }
}

/// Two chain ends near enough to join.
#[derive(Debug, Clone, Copy)]
struct Candidate {
    a: usize,
    b: usize,
    a_end: End,
    b_end: End,
    distance_mm: f64,
}

/// The nearest two ends of open chains within `tolerance_mm`, a chain's
/// own two among them; the first found of equals.
fn best_candidate(chains: &[Chain], tolerance_mm: f64) -> Option<Candidate> {
    let mut best: Option<Candidate> = None;
    let mut consider = |candidate: Candidate| {
        if candidate.distance_mm <= tolerance_mm
            && best.is_none_or(|b| candidate.distance_mm < b.distance_mm)
        {
            best = Some(candidate);
        }
    };
    let open = |chain: &Chain| !chain.closed && chain.points.len() >= 2;
    for (i, first) in chains.iter().enumerate().filter(|(_, c)| open(c)) {
        let a = &first.points;
        if let (Some(start), Some(finish)) = (End::Start.of(a), End::Finish.of(a)) {
            consider(Candidate {
                a: i,
                b: i,
                a_end: End::Start,
                b_end: End::Finish,
                distance_mm: distance_mm(start, finish),
            });
        }
        for (j, second) in chains
            .iter()
            .enumerate()
            .skip(i + 1)
            .filter(|(_, c)| open(c))
        {
            for a_end in [End::Start, End::Finish] {
                for b_end in [End::Start, End::Finish] {
                    if let (Some(p), Some(q)) = (a_end.of(a), b_end.of(&second.points)) {
                        consider(Candidate {
                            a: i,
                            b: j,
                            a_end,
                            b_end,
                            distance_mm: distance_mm(p, q),
                        });
                    }
                }
            }
        }
    }
    best
}

/// Chains `a` and `b` as one, joined at the ends named.
fn merged(a: &[Point3], b: &[Point3], a_end: End, b_end: End) -> Vec<Point3> {
    let forward = |points: &[Point3]| points.to_vec();
    let backward = |points: &[Point3]| points.iter().rev().copied().collect::<Vec<_>>();
    let (mut head, tail) = match (a_end, b_end) {
        (End::Finish, End::Start) => (forward(a), forward(b)),
        (End::Finish, End::Finish) => (forward(a), backward(b)),
        (End::Start, End::Start) => (backward(a), forward(b)),
        (End::Start, End::Finish) => (forward(b), forward(a)),
    };
    head.extend(tail);
    head
}

/// Joins open chains whose ends are within `tolerance_mm`, nearest
/// first: a chain's own ends close it, two chains' ends make them one,
/// which closes too when its ends then meet. More open chains than
/// [`MAX_STITCHED_CHAINS`] are left as they are.
fn stitch(mut chains: Vec<Chain>, tolerance_mm: f64) -> Vec<Chain> {
    if chains.iter().filter(|c| !c.closed).count() > MAX_STITCHED_CHAINS {
        return chains;
    }
    // Each turn closes a chain or makes one of two, so it ends.
    while let Some(candidate) = best_candidate(&chains, tolerance_mm) {
        if candidate.a == candidate.b {
            if let Some(chain) = chains.get_mut(candidate.a) {
                chain.closed = true;
                chain.points = ring_of(std::mem::take(&mut chain.points));
            }
            continue;
        }
        let (Some(a), Some(b)) = (chains.get(candidate.a), chains.get(candidate.b)) else {
            break;
        };
        let points = merged(&a.points, &b.points, candidate.a_end, candidate.b_end);
        let closed = matches!(
            (points.first(), points.last()),
            (Some(&first), Some(&last)) if distance_mm(first, last) <= tolerance_mm
        );
        let joined = Chain {
            points: if closed { ring_of(points) } else { points },
            closed,
        };
        if let Some(slot) = chains.get_mut(candidate.a) {
            *slot = joined;
        }
        chains.remove(candidate.b);
    }
    chains
}

#[cfg(test)]
mod tests;
