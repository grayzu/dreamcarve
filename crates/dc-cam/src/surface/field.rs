// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/constantScallopField.ts
//   (buildGeodesicDistanceField, extractConstantDistanceContours: the
//   seeds, the 16 neighbours, the heap and its ties, the marching
//   squares, the saddle rule, the levels a square holds)

//! The constant scallop field (`docs/specs/phase-7/design.md`, "Surface
//! Finish: Waterline and Constant scallop"): how far each cell of a
//! cutter-location grid is from the edge of where the cutter may cut,
//! measured along the surface the cutter's tip rides, and the curves at
//! every multiple of a spacing from it. A Constant scallop finish cuts
//! those curves, so its passes are a spacing apart along the surface
//! however steep it is.
//!
//! # The field
//!
//! A cell of the grid ([`ClGrid`]) is its middle, with the height of
//! the cutter's tip there and whether the cutter may cut there. A cell
//! that may, beside one that may not or beside the grid's edge (of its
//! eight neighbours), is a **seed**, at distance 0. From the seeds,
//! Dijkstra's walk over the cells that may be cut ([`distance_field`]):
//! from a cell to each of sixteen others, the eight round it and the
//! eight a knight's move away, at the length of the straight line
//! between their two points in space, `√(d² + dz²)` with `d` the step
//! in plan. A cell is relaxed only when the new distance is shorter by
//! more than 10⁻¹² mm. The heap takes the nearest first and, of two as
//! near, the lower cell index, so the field is the same every time.
//!
//! A knight's move does not look at the cells it passes over (upstream):
//! both its ends then have a neighbour that may not be cut, so both are
//! seeds, and the move carries nothing.
//!
//! # The curves
//!
//! Marching squares over the squares whose four corners are cells that
//! may be cut ([`level_sets`]), at each multiple `k · spacing`,
//! `k ≥ 1`, that a square's distances span: a corner is above a level
//! when its distance is at least the level, and a side is crossed where
//! the distance interpolates to it along the side (at its middle where
//! the two ends are equal within 10⁻¹²). A square with two opposite
//! corners above is a **saddle**: the mean of its four distances
//! decides it, as upstream's does. At or above the level, the two
//! corners above are joined through the middle; below it, they are kept
//! apart.
//!
//! Each piece is directed: the side of it farther from the seeds is on
//! its left. Pieces are joined by the side of the square they share,
//! not by their points' coordinates: a crossing is worked out from the
//! side's own two corners, the same for the two squares that share it.
//! Chains that start at a side of the grid's valid cells' edge are open
//! and are walked first, from their start; the rest close. The curves
//! come out by level, then by their lowest point in Y and in X, closed
//! before open, then by their count of points.
//!
//! # Changed from upstream
//!
//! - *Directed pieces, joined by side*, where upstream joins undirected
//!   segments by their points rounded to a hash's tolerance: no two
//!   points that are one are ever told apart, and the direction of a
//!   curve is known, not inferred from its winding.
//! - *Bounded*: [`MAX_FIELD_CELLS`] cells take part, and the curves have
//!   at most [`MAX_CONTOUR_POINTS`] points between them; over either is
//!   [`TooMany`]. Upstream has no limit of its own.
//!
//! # Y-up
//!
//! Row 0 is at the lowest Y, as upstream's is at its numerically lowest.
//! The walk round a square is counter-clockwise seen from above with Y
//! up, so a piece's left, the side farther from the seeds, is
//! re-derived here, not taken from upstream's table, whose directions
//! its joining throws away. The distances themselves have no hand.

use dc_geometry::Point;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap, HashMap};

/// Most cells a distance field may have that take part, the cells the
/// cutter may cut (the grid's own limit,
/// [`super::MAX_SURFACE_CELLS`]). The heap and its distances are 25
/// bytes a cell.
pub(super) const MAX_FIELD_CELLS: u64 = 4_000_000;

/// Most points the curves of one field may have between them: each is
/// a crossing of a side of a square at one level.
pub(super) const MAX_CONTOUR_POINTS: u64 = 10_000_000;

/// A cell is relaxed only when a new distance is shorter than its own
/// by more than this, mm (upstream).
const RELAX_MM: f64 = 1e-12;

/// The two ends of a side nearer than this in distance are as one, and
/// the side is crossed at its middle (upstream).
const FLAT_MM: f64 = 1e-12;

/// The sixteen steps from a cell (upstream's `DIJKSTRA_NEIGHBORS`): the
/// eight round it and the eight a knight's move away.
const NEIGHBOURS: [(i32, i32); 16] = [
    (-1, 0),
    (1, 0),
    (0, -1),
    (0, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
    (-2, -1),
    (-2, 1),
    (2, -1),
    (2, 1),
    (-1, -2),
    (1, -2),
    (-1, 2),
    (1, 2),
];

/// A cutter-location grid: square cells from `origin`, row by row from
/// the lowest Y, each its middle with the height of the cutter's tip
/// there, mm, and whether the cutter may cut there.
#[derive(Debug, Clone)]
pub(super) struct ClGrid {
    /// The lowest corner of cell (0, 0).
    pub origin: Point,
    pub cell_mm: f64,
    pub nx: u32,
    pub ny: u32,
    /// The tip's height at each cell's middle, mm; anything where the
    /// cell is not valid.
    pub z_mm: Vec<f64>,
    /// Whether the cutter may cut at each cell's middle.
    pub valid: Vec<bool>,
}

impl ClGrid {
    /// The middle of cell (`i`, `j`).
    pub(super) fn middle(&self, i: u32, j: u32) -> Point {
        Point::new(
            self.origin.x + (f64::from(i) + 0.5) * self.cell_mm,
            self.origin.y + (f64::from(j) + 0.5) * self.cell_mm,
        )
    }

    /// The index of cell (`i`, `j`), row by row.
    fn index(&self, i: u32, j: u32) -> usize {
        j as usize * self.nx as usize + i as usize
    }

    /// Whether cell (`i`, `j`) is on the grid and may be cut.
    fn is_valid(&self, i: i64, j: i64) -> bool {
        match (u32::try_from(i), u32::try_from(j)) {
            (Ok(i), Ok(j)) if i < self.nx && j < self.ny => {
                self.valid.get(self.index(i, j)).copied().unwrap_or(false)
            }
            _ => false,
        }
    }
}

/// A [`ClGrid`] with each valid cell's distance from the seeds, mm:
/// infinite where none reaches, and for a cell that is not valid.
#[derive(Debug, Clone)]
pub(super) struct Field {
    grid: ClGrid,
    distance_mm: Vec<f64>,
}

impl Field {
    /// The distance of cell (`i`, `j`) from the seeds, mm; infinite for
    /// a cell no walk reaches and off the grid.
    pub(super) fn distance_mm(&self, i: u32, j: u32) -> f64 {
        if i >= self.grid.nx || j >= self.grid.ny {
            return f64::INFINITY;
        }
        self.distance_mm
            .get(self.grid.index(i, j))
            .copied()
            .unwrap_or(f64::INFINITY)
    }

    /// A field given its distances, to try the curves on one made by
    /// hand.
    #[cfg(test)]
    pub(super) fn of_distances(grid: ClGrid, distance_mm: Vec<f64>) -> Self {
        Self { grid, distance_mm }
    }
}

/// Too much of something for one field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TooMany {
    /// What there would be too many of.
    pub what: &'static str,
    /// How many there would be, at least.
    pub count: u64,
    /// The most allowed.
    pub limit: u64,
}

/// A cell in the heap: nearer is greater, and of two as near, the lower
/// index.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Queued {
    distance_mm: f64,
    at: usize,
}

impl Eq for Queued {}

impl Ord for Queued {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .distance_mm
            .total_cmp(&self.distance_mm)
            .then_with(|| other.at.cmp(&self.at))
    }
}

impl PartialOrd for Queued {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The geodesic distance of every valid cell of `grid` from its seeds
/// (upstream's `buildGeodesicDistanceField`; the module's notes say
/// how). `None` when no cell is valid, so none is a seed.
///
/// # Errors
///
/// [`TooMany`] when more than `most_cells` cells are valid.
pub(super) fn distance_field(grid: ClGrid, most_cells: u64) -> Result<Option<Field>, TooMany> {
    let count = grid.nx as usize * grid.ny as usize;
    if grid.valid.len() != count || grid.z_mm.len() != count {
        return Ok(None);
    }
    let valid_cells = u64::try_from(grid.valid.iter().filter(|v| **v).count()).unwrap_or(u64::MAX);
    if valid_cells > most_cells {
        return Err(TooMany {
            what: "distance field cells",
            count: valid_cells,
            limit: most_cells,
        });
    }
    let mut distance_mm = vec![f64::INFINITY; count];
    let mut heap: BinaryHeap<Queued> = BinaryHeap::new();
    for j in 0..grid.ny {
        for i in 0..grid.nx {
            let at = grid.index(i, j);
            if !grid.valid.get(at).copied().unwrap_or(false) {
                continue;
            }
            let (ci, cj) = (i64::from(i), i64::from(j));
            let seed = (-1..=1_i64).any(|dy| {
                (-1..=1_i64).any(|dx| (dx, dy) != (0, 0) && !grid.is_valid(ci + dx, cj + dy))
            });
            if seed && let Some(d) = distance_mm.get_mut(at) {
                *d = 0.0;
                heap.push(Queued {
                    distance_mm: 0.0,
                    at,
                });
            }
        }
    }
    if heap.is_empty() {
        return Ok(None);
    }
    let nx = grid.nx as usize;
    while let Some(Queued {
        distance_mm: from_mm,
        at,
    }) = heap.pop()
    {
        if distance_mm.get(at).is_none_or(|d| from_mm > *d) {
            // Reached nearer since it was queued.
            continue;
        }
        let (i, j) = (
            i64::try_from(at % nx).unwrap_or(0),
            i64::try_from(at / nx).unwrap_or(0),
        );
        let from_z = grid.z_mm.get(at).copied().unwrap_or(f64::NAN);
        for (dx, dy) in NEIGHBOURS {
            let (ti, tj) = (i + i64::from(dx), j + i64::from(dy));
            if !grid.is_valid(ti, tj) {
                continue;
            }
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "on the grid: checked by is_valid"
            )]
            let to = grid.index(ti as u32, tj as u32);
            let dz = grid.z_mm.get(to).copied().unwrap_or(f64::NAN) - from_z;
            let across_mm = grid.cell_mm * f64::from(dx).hypot(f64::from(dy));
            let candidate = from_mm + across_mm.hypot(dz);
            if let Some(d) = distance_mm.get_mut(to)
                && candidate + RELAX_MM < *d
            {
                *d = candidate;
                heap.push(Queued {
                    distance_mm: candidate,
                    at: to,
                });
            }
        }
    }
    Ok(Some(Field { grid, distance_mm }))
}

/// A side of a marching square: the line between the middles of cell
/// (`i`, `j`) and the next along X (`up` false) or up Y (`up` true).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Side {
    i: u32,
    j: u32,
    up: bool,
}

/// One curve of a field at one level.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LevelSet {
    /// Which multiple of the spacing it is at, from 1.
    pub level: u32,
    /// Its points, with the side farther from the seeds on the left;
    /// a closed curve's last point is joined to its first.
    pub points: Vec<Point>,
    pub closed: bool,
}

/// The curves of `field` at every multiple of `spacing_mm` from 1 up
/// (upstream's `extractConstantDistanceContours`; the module's notes
/// say how), in their order. None for a spacing that is not above 0.
///
/// # Errors
///
/// [`TooMany`] when the curves would have more than `most_points`
/// points between them.
pub(super) fn level_sets(
    field: &Field,
    spacing_mm: f64,
    most_points: u64,
) -> Result<Vec<LevelSet>, TooMany> {
    if !(spacing_mm.is_finite() && spacing_mm > 0.0) {
        return Ok(Vec::new());
    }
    let grid = &field.grid;
    // Each level's pieces, from the side each comes in by to the side it
    // goes out by.
    let mut by_level: BTreeMap<u32, Vec<(Side, Side)>> = BTreeMap::new();
    let mut pieces = 0_u64;
    for j in 0..grid.ny.saturating_sub(1) {
        for i in 0..grid.nx.saturating_sub(1) {
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let mut values = [0.0_f64; 4];
            let mut usable = true;
            for (value, &(ci, cj)) in values.iter_mut().zip(&corners) {
                let d = field.distance_mm(ci, cj);
                usable = usable && d.is_finite() && grid.is_valid(i64::from(ci), i64::from(cj));
                *value = d;
            }
            if !usable {
                continue;
            }
            let least = values.iter().copied().fold(f64::INFINITY, f64::min);
            let most = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let first = (least / spacing_mm).ceil().max(1.0);
            let last = (most / spacing_mm).floor();
            if last < first {
                continue;
            }
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a count of spacings over a field bounded by its cells"
            )]
            let (first, last) = (
                first.min(f64::from(u32::MAX)) as u32,
                last.min(f64::from(u32::MAX)) as u32,
            );
            let sides = [
                Side { i, j, up: false },
                Side {
                    i: i + 1,
                    j,
                    up: true,
                },
                Side {
                    i,
                    j: j + 1,
                    up: false,
                },
                Side { i, j, up: true },
            ];
            let mean = values.iter().sum::<f64>() / 4.0;
            for k in first..=last {
                let level_mm = f64::from(k) * spacing_mm;
                let above = values.map(|v| v >= level_mm);
                let found = square_pieces(above, mean >= level_mm);
                if found.is_empty() {
                    continue;
                }
                pieces = pieces.saturating_add(found.len() as u64);
                if pieces > most_points {
                    return Err(TooMany {
                        what: "contour points",
                        count: pieces,
                        limit: most_points,
                    });
                }
                let level = by_level.entry(k).or_default();
                for (from, to) in found {
                    if let (Some(&from), Some(&to)) = (sides.get(from), sides.get(to)) {
                        level.push((from, to));
                    }
                }
            }
        }
    }
    let mut out: Vec<LevelSet> = Vec::new();
    for (k, level) in by_level {
        let level_mm = f64::from(k) * spacing_mm;
        let crossing = |side: Side| crossing_of(field, side, level_mm);
        for (sides, closed) in joined(&level) {
            let points: Vec<Point> = sides.into_iter().map(crossing).collect();
            if points.len() >= if closed { 3 } else { 2 } {
                out.push(LevelSet {
                    level: k,
                    points,
                    closed,
                });
            }
        }
    }
    out.sort_by(|a, b| {
        let (pa, pb) = (lowest(&a.points), lowest(&b.points));
        a.level
            .cmp(&b.level)
            .then(pa.y.total_cmp(&pb.y))
            .then(pa.x.total_cmp(&pb.x))
            .then(b.closed.cmp(&a.closed))
            .then(a.points.len().cmp(&b.points.len()))
    });
    Ok(out)
}

/// The pieces in one square with its corners `above` the level or not,
/// in counter-clockwise order from its lowest corner, as the sides
/// (0 bottom, 1 right, 2 top, 3 left) each comes in by and goes out by,
/// with what is above the level on its left. `centre_high` decides a
/// saddle: the two corners above are joined through the middle.
fn square_pieces(above: [bool; 4], centre_high: bool) -> Vec<(usize, usize)> {
    let [a, b, c, d] = above;
    // Side `s` runs from corner `s` to the next, counter-clockwise: a
    // piece comes in where it runs from a corner above to one below, and
    // goes out where it runs from below to above.
    let starts = [a && !b, b && !c, c && !d, d && !a];
    let ends = [!a && b, !b && c, !c && d, !d && a];
    let count = starts.iter().filter(|s| **s).count();
    if count == 2 {
        // A saddle: round each corner above (the middle low), or round
        // each corner below (the middle high).
        return (0..4)
            .filter(|&s| starts.get(s).copied().unwrap_or(false))
            .map(|s| {
                if centre_high {
                    (s, (s + 1) % 4)
                } else {
                    (s, (s + 3) % 4)
                }
            })
            .collect();
    }
    let from = starts.iter().position(|s| *s);
    let to = ends.iter().position(|e| *e);
    match (from, to) {
        (Some(from), Some(to)) => vec![(from, to)],
        _ => Vec::new(),
    }
}

/// Where the curve at `level_mm` crosses `side`: between its two cells'
/// middles in proportion to their distances, at the middle where they
/// are as one (upstream's `interpolatePoint`), always from the side's
/// lower cell.
fn crossing_of(field: &Field, side: Side, level_mm: f64) -> Point {
    let (p, q) = if side.up {
        ((side.i, side.j), (side.i, side.j + 1))
    } else {
        ((side.i, side.j), (side.i + 1, side.j))
    };
    let (vp, vq) = (field.distance_mm(p.0, p.1), field.distance_mm(q.0, q.1));
    let range = vq - vp;
    let t = if range.abs() <= FLAT_MM {
        0.5
    } else {
        ((level_mm - vp) / range).clamp(0.0, 1.0)
    };
    let (a, b) = (field.grid.middle(p.0, p.1), field.grid.middle(q.0, q.1));
    Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

/// The pieces of one level joined end to end, each chain as its sides in
/// order and whether it closes: open chains first, each from the piece
/// nothing comes into, then the loops, each from its earliest piece.
fn joined(pieces: &[(Side, Side)]) -> Vec<(Vec<Side>, bool)> {
    let starting: HashMap<Side, usize> = pieces
        .iter()
        .enumerate()
        .map(|(index, (from, _))| (*from, index))
        .collect();
    let ending: HashMap<Side, usize> = pieces
        .iter()
        .enumerate()
        .map(|(index, (_, to))| (*to, index))
        .collect();
    let mut used = vec![false; pieces.len()];
    let mut out = Vec::new();
    for open in [true, false] {
        for start in 0..pieces.len() {
            if used.get(start).copied().unwrap_or(true) {
                continue;
            }
            let Some(&(from, _)) = pieces.get(start) else {
                continue;
            };
            if open == ending.contains_key(&from) {
                continue;
            }
            let mut sides = vec![from];
            let mut closed = false;
            let mut at = start;
            // Each turn takes one piece: at most every piece of the level.
            loop {
                if let Some(u) = used.get_mut(at) {
                    *u = true;
                }
                let Some(&(_, to)) = pieces.get(at) else {
                    break;
                };
                if to == from {
                    closed = true;
                    break;
                }
                sides.push(to);
                match starting.get(&to) {
                    Some(&next) if !used.get(next).copied().unwrap_or(true) => at = next,
                    _ => break,
                }
            }
            out.push((sides, closed));
        }
    }
    out
}

/// The lowest of `points` in Y, and of those the lowest in X.
fn lowest(points: &[Point]) -> Point {
    points
        .iter()
        .copied()
        .min_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
