// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The surface under a cutter, as finely as a finish is held to it
//! (`docs/specs/phase-7/design.md`, "Sampling: the height grid" and
//! "The drop").
//!
//! [`drop_tip_mm`](super::drop_tip_mm) on the grid of a surface puts a
//! cutter up to a cell's diagonal of rise above where it could be, and
//! stands it off a wall by as much: 0.56 mm for a 6.35 mm tool. A grid
//! fine enough everywhere to hold a cut to a tenth of a millimetre would
//! be tens of millions of cells for a large part, and a drop would read
//! thousands of them. [`Refined`] is that fine grid made only where a
//! cutter comes near touching, and read only where it matters:
//!
//! - *Tiles.* The area is laid out in square tiles of 64 × 64 fine cells,
//!   each at most [`FINE_CELL_MM`] across. A tile's cells are made the
//!   first time a cutter may touch something in it, exactly as the
//!   cells of [`Surface::grid`] are (the highest the models reach over
//!   the cell, the floor, the stock top), from the triangles that reach
//!   the tile alone. At most [`MAX_TILES_HELD`] are held; the ones
//!   least lately read are let go and made again if they are asked for.
//! - *The highest of every four.* Over a tile's cells are six more
//!   levels, each cell the highest of the four under it, and over the
//!   tiles the highest of the coarse grid's cells on and round each.
//! - *The drop*, over a point or along a straight stretch, is the
//!   highest of `z − h(d)` over the fine cells, `d` the distance from
//!   the stretch to the cell: found by going down from the tiles,
//!   highest first, and leaving out whatever cannot be higher than what
//!   is already found.
//!
//! # What the drop holds
//!
//! Write `S(q)` for the highest the models, the floor and the tabs
//! reach over `q`, capped at the stock top; `h(d)` for the height of the
//! cutter's underside `d` from its axis, which never falls as `d` grows
//! ([`Tip::height_mm`]); `R` for the cutter's radius; `f` for the fine
//! cell. For a stretch `ab` of the plan the **contact height** is the
//! least tip height at which the cutter, with its axis anywhere on the
//! stretch, has no point under the surface:
//! `T*(ab) = max over q of S(q) − h(dist(q, ab))`, over the `q` within
//! `R` of the stretch.
//!
//! **Never below.** [`Refined::drop_over_mm`] is at least `T*(ab)`. Take
//! the `q` that gives it. A fine cell holds `q`, or holds its height
//! from within a billionth of a cell, and is at least `S(q)` high (the
//! grid's own property). The cell is weighed as a disc about its middle
//! through its corners, taken nearer by more than that billionth, so it
//! is weighed no farther from the stretch than `q` is, and gives at
//! least `S(q) − h(dist(q, ab))`. A cell of a higher level is at least
//! as high as every cell under it, and its disc holds theirs, so it
//! weighs at least what they do; a tile is weighed by the coarse cells
//! on it and one round it, which are at least as high as its fine cells.
//! So whatever is left out weighs no more than what was found, and what
//! was found is the highest of all the fine cells.
//!
//! **Not far above.** A fine cell's height is the surface's at a point
//! of the cell, which is within the disc's diameter, `√2·f`, of the
//! disc's nearest point. So the drop is at most the contact height of
//! the same cutter made `√2·f` wider in plan: `m·√2·f` above `T*` over a
//! slope of `m`, at most 0.057 mm at 45°, and a stand-off of `√2·f`
//! beside a wall.
//!
//! Nothing here depends on Y-up or Y-down.

use super::{Surface, Tip};
use crate::error::CamError;
use dc_geometry::{HeightGrid, Point, Point3, Rect, TriMesh};
use std::collections::HashMap;

/// The widest a fine cell is, mm. With the step a Parallel finish's
/// pass is followed at, 0.03 mm, it is what holds a finish within a
/// tenth of a millimetre of its model.
pub const FINE_CELL_MM: f64 = 0.04;

/// How many fine cells a tile has along a side: two to the power of the
/// levels over them.
const TILE_CELLS: u32 = 64;

/// Where each level of a tile starts among its heights, the fine cells
/// first: 64², 32², … 1.
const LEVEL_START: [usize; 7] = [0, 4096, 5120, 5376, 5440, 5456, 5460];

/// The level of a tile's one highest cell.
const TOP_LEVEL: usize = 6;

/// Most tiles held at once (44 kB each: 90 MB). A pass reads the tiles
/// along its line, a few rows of them, so this is many passes' worth.
pub const MAX_TILES_HELD: usize = 2048;

/// Most entries the list of triangles by tile may have (64 MB). A mesh
/// whose triangles would need more has its widest triangles listed
/// once, for every tile.
const MAX_INDEX_ENTRIES: usize = 16_000_000;

/// How many tiles a triangle may reach and still be listed by tile, at
/// first; halved while the list would be over [`MAX_INDEX_ENTRIES`].
const WIDE_TILES: usize = 64;

/// How much nearer a cell is taken to be than it measures, as a
/// fraction of a tile: over the billionth of a fine cell a triangle may
/// reach into a cell without being over it ([`HeightGrid`]), and the
/// rounding of the distance.
const NEARER_BY_TILES: f64 = 2e-9;

/// The tiles a triangle reaches: the first and last column, and the
/// first and last row.
type Reach = ((u32, u32), (u32, u32));

/// The triangles of a mesh by the tile they reach.
#[derive(Debug, Clone)]
struct TriangleIndex {
    /// Where each tile's triangles start in `ids`; one more than tiles.
    starts: Vec<u32>,
    ids: Vec<u32>,
    /// The triangles that reach too many tiles to be listed by tile.
    wide: Vec<u32>,
}

/// One tile's heights: its fine cells, then each level over them.
#[derive(Debug, Clone)]
struct Tile {
    heights: Vec<f64>,
    /// When it was last read.
    read: u64,
}

/// A stretch of the plan a cutter is dropped along, and the cutter.
struct Stretch<'t> {
    tip: &'t Tip,
    from: Point,
    /// From `from` to the other end.
    along: Point,
    length_sq: f64,
    nearer_mm: f64,
}

impl Stretch<'_> {
    /// What a cell `z_mm` high weighs: `z − h(d)`, `d` the distance
    /// from the stretch to the disc of `radius_mm` about `middle`.
    /// Nothing a number is greater than, when the disc is out of the
    /// cutter's reach or the cell has no height.
    fn weigh(&self, middle: Point, radius_mm: f64, z_mm: f64) -> f64 {
        let (wx, wy) = (middle.x - self.from.x, middle.y - self.from.y);
        let t = if self.length_sq > 0.0 {
            ((wx * self.along.x + wy * self.along.y) / self.length_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (ax, ay) = (wx - self.along.x * t, wy - self.along.y * t);
        // Sizes of a stock: the plain root is exact enough, and quick.
        let apart_mm = (ax * ax + ay * ay).sqrt();
        let d_mm = (apart_mm - radius_mm - self.nearer_mm).max(0.0);
        match self.tip.height_mm(d_mm) {
            Some(under_mm) => z_mm - under_mm,
            None => f64::NAN,
        }
    }
}

/// A surface as a finish's cutter is dropped on it; see the module's
/// notes.
#[derive(Debug, Clone)]
pub struct Refined<'s> {
    surface: &'s Surface,
    origin: Point,
    tile_mm: f64,
    tiles_x: u32,
    tiles_y: u32,
    /// For each tile, the highest of the coarse grid's cells on it and
    /// one round it.
    tops: Vec<f64>,
    index: Option<TriangleIndex>,
    held: HashMap<u32, Tile>,
    /// How many tiles may be held: [`MAX_TILES_HELD`].
    most_held: usize,
    clock: u64,
    /// How many cells have been weighed.
    weighed: u64,
    /// The tiles in reach of a drop, with what each weighs; kept
    /// between drops so that none allocates.
    reach: Vec<(f64, u32)>,
}

impl<'s> Refined<'s> {
    /// `surface` over `grid`, its own grid ([`Surface::grid`]).
    pub(super) fn new(surface: &'s Surface, grid: &HeightGrid) -> Self {
        let cell_mm = grid.cell_mm();
        // How many coarse cells a tile is across: as many as leave its
        // 64 fine cells no wider than asked, and no finer than the
        // coarse ones.
        let across = (f64::from(TILE_CELLS) * FINE_CELL_MM / cell_mm)
            .floor()
            .clamp(1.0, f64::from(TILE_CELLS));
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a whole number from 1 to 64"
        )]
        let across = across as u32;
        let tiles_x = grid.nx().div_ceil(across);
        let tiles_y = grid.ny().div_ceil(across);
        let mut tops = Vec::with_capacity(tiles_x as usize * tiles_y as usize);
        for ty in 0..tiles_y {
            for tx in 0..tiles_x {
                let mut top = f64::NAN;
                let (i0, j0) = (
                    (tx * across).saturating_sub(1),
                    (ty * across).saturating_sub(1),
                );
                for j in j0..=((ty + 1) * across).min(grid.ny().saturating_sub(1)) {
                    for i in i0..=((tx + 1) * across).min(grid.nx().saturating_sub(1)) {
                        if let Some(z_mm) = grid.z_mm(i, j) {
                            top = top.max(z_mm);
                        }
                    }
                }
                tops.push(top);
            }
        }
        let tile_mm = cell_mm * f64::from(across);
        let origin = grid.origin();
        Self {
            surface,
            origin,
            tile_mm,
            tiles_x,
            tiles_y,
            tops,
            index: surface
                .mesh
                .as_ref()
                .map(|mesh| TriangleIndex::of(mesh, origin, tile_mm, tiles_x, tiles_y)),
            held: HashMap::new(),
            most_held: MAX_TILES_HELD,
            clock: 0,
            weighed: 0,
            reach: Vec::new(),
        }
    }

    /// The same surface holding at most `most` tiles at once, to try
    /// what is let go and made again.
    #[cfg(test)]
    fn holding(mut self, most: usize) -> Self {
        self.most_held = most;
        self
    }

    /// The side of a fine cell, mm: [`FINE_CELL_MM`] or less, unless
    /// the surface's own grid is coarser than 64 of them.
    #[must_use]
    pub fn fine_cell_mm(&self) -> f64 {
        self.tile_mm / f64::from(TILE_CELLS)
    }

    /// How many cells have been weighed since the surface was made:
    /// what its drops have cost.
    #[must_use]
    pub fn weighed(&self) -> u64 {
        self.weighed
    }

    /// The highest tip height at `p`, mm, at which no part of `tip` is
    /// below the surface: [`Refined::drop_over_mm`] over the one point.
    ///
    /// # Errors
    ///
    /// As [`Refined::drop_over_mm`].
    pub fn drop_mm(&mut self, tip: &Tip, p: Point) -> Result<Option<f64>, CamError> {
        self.drop_over_mm(tip, p, p)
    }

    /// The highest tip height, mm, at which no part of `tip` is below
    /// the surface with its axis anywhere on the straight stretch from
    /// `a` to `b`: never below the contact height of the cutter there,
    /// and above it by no more than a cutter a fine cell's diagonal
    /// wider would be (the module's notes prove both). `None` when the
    /// cutter is over nothing of the surface's area.
    ///
    /// # Errors
    ///
    /// [`CamError::Geometry`] when a tile cannot be made, which is a
    /// defect.
    pub fn drop_over_mm(&mut self, tip: &Tip, a: Point, b: Point) -> Result<Option<f64>, CamError> {
        self.drop_shifted_mm(tip, a, b, 0.0)
    }

    /// A height no drop within `slack_mm` of `p` is below, mm: for every
    /// `q` no farther than `slack_mm` from `p` in plan,
    /// `drop_within_mm(p) ≤ drop_mm(q)`; with no slack it is
    /// [`Refined::drop_mm`]. Every cell is weighed `slack_mm` farther
    /// from `p` than it measures, and a cutter's underside never falls
    /// going out ([`Tip::height_mm`]), so each cell weighs no more than
    /// it does from any such `q`.
    ///
    /// It is what a tip written at `p` is held to when the point it was
    /// written for may be `slack_mm` away: `dc-gcode`'s safety pass
    /// reads a program's points rounded to its last decimal place, and a
    /// point moved by a thousandth of a millimetre brings a cell under a
    /// flat cutter's edge that was not under it. `None` when the cutter
    /// is over nothing, as [`Refined::drop_mm`]; a `slack_mm` that is
    /// not a number or is below 0 is none.
    ///
    /// # Errors
    ///
    /// As [`Refined::drop_over_mm`].
    pub fn drop_within_mm(
        &mut self,
        tip: &Tip,
        p: Point,
        slack_mm: f64,
    ) -> Result<Option<f64>, CamError> {
        let farther_mm = if slack_mm.is_finite() {
            slack_mm.max(0.0)
        } else {
            0.0
        };
        self.drop_shifted_mm(tip, p, p, farther_mm)
    }

    /// [`Refined::drop_over_mm`] with every cell taken `farther_mm`
    /// farther from the stretch than it measures.
    fn drop_shifted_mm(
        &mut self,
        tip: &Tip,
        a: Point,
        b: Point,
        farther_mm: f64,
    ) -> Result<Option<f64>, CamError> {
        let stretch = Stretch {
            tip,
            from: a,
            along: Point::new(b.x - a.x, b.y - a.y),
            length_sq: (b.x - a.x).powi(2) + (b.y - a.y).powi(2),
            nearer_mm: self.tile_mm * NEARER_BY_TILES - farther_mm,
        };
        // A hair more each way than the cutter reaches: rounding cannot
        // then leave a tile out, and a tile out of reach weighs nothing.
        // Less what the cells are taken farther by: a cell is weighed as
        // a disc that reaches a little past its own square, so a tile
        // that is out of reach from somewhere within the slack must be
        // out of reach here, or a cell of it would weigh here and not
        // there.
        let pad_mm = tip.radius_mm() + self.tile_mm * 1e-6 - farther_mm;
        let columns = tiles_between(
            (a.x.min(b.x) - pad_mm - self.origin.x) / self.tile_mm,
            (a.x.max(b.x) + pad_mm - self.origin.x) / self.tile_mm,
            self.tiles_x,
        );
        let rows = tiles_between(
            (a.y.min(b.y) - pad_mm - self.origin.y) / self.tile_mm,
            (a.y.max(b.y) + pad_mm - self.origin.y) / self.tile_mm,
            self.tiles_y,
        );
        let (Some((x0, x1)), Some((y0, y1))) = (columns, rows) else {
            return Ok(None);
        };
        let half_diagonal_mm = self.tile_mm * std::f64::consts::FRAC_1_SQRT_2;
        let mut reach = std::mem::take(&mut self.reach);
        reach.clear();
        for ty in y0..=y1 {
            for tx in x0..=x1 {
                let id = ty * self.tiles_x + tx;
                let Some(&top_mm) = self.tops.get(id as usize) else {
                    continue;
                };
                let corner = self.tile_corner(tx, ty);
                let middle =
                    Point::new(corner.x + self.tile_mm / 2.0, corner.y + self.tile_mm / 2.0);
                let weight = stretch.weigh(middle, half_diagonal_mm, top_mm);
                self.weighed += 1;
                if !weight.is_nan() {
                    reach.push((weight, id));
                }
            }
        }
        reach.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut best = f64::NEG_INFINITY;
        let mut result = Ok(());
        for &(weight, id) in &reach {
            // Highest first: no tile after this one can add anything.
            if weight <= best {
                break;
            }
            if let Err(e) = self.hold(id) {
                result = Err(e);
                break;
            }
            self.clock += 1;
            let corner = self.tile_corner(id % self.tiles_x, id / self.tiles_x);
            if let Some(tile) = self.held.get_mut(&id) {
                tile.read = self.clock;
                let mut down = Descent {
                    tile,
                    stretch: &stretch,
                    corner,
                    fine_mm: self.tile_mm / f64::from(TILE_CELLS),
                    best,
                    weighed: 0,
                };
                down.under(TOP_LEVEL, 0, 0);
                best = down.best;
                self.weighed += down.weighed;
            }
        }
        self.reach = reach;
        result?;
        Ok(best.is_finite().then_some(best))
    }

    /// The lowest corner of tile (`tx`, `ty`).
    fn tile_corner(&self, tx: u32, ty: u32) -> Point {
        Point::new(
            self.origin.x + f64::from(tx) * self.tile_mm,
            self.origin.y + f64::from(ty) * self.tile_mm,
        )
    }

    /// Makes tile `id` if it is not held, letting the half least lately
    /// read go first when [`MAX_TILES_HELD`] are.
    fn hold(&mut self, id: u32) -> Result<(), CamError> {
        if self.held.contains_key(&id) {
            return Ok(());
        }
        if self.held.len() >= self.most_held.max(1) {
            let mut reads: Vec<u64> = self.held.values().map(|tile| tile.read).collect();
            reads.sort_unstable();
            let keep_after = reads.get(reads.len() / 2).copied().unwrap_or(u64::MAX);
            self.held.retain(|_, tile| tile.read > keep_after);
        }
        let corner = self.tile_corner(id % self.tiles_x, id / self.tiles_x);
        let area = Rect {
            min: corner,
            max: Point::new(corner.x + self.tile_mm, corner.y + self.tile_mm),
        };
        let part = match (&self.index, &self.surface.mesh) {
            (Some(index), Some(mesh)) => index.part(mesh, id)?,
            _ => None,
        };
        let fine = self
            .surface
            .seen_over(area, self.fine_cell_mm(), part.as_ref())?;
        let side = TILE_CELLS as usize;
        let mut heights = Vec::with_capacity(LEVEL_START[TOP_LEVEL] + 1);
        for j in 0..TILE_CELLS {
            for i in 0..TILE_CELLS {
                heights.push(fine.z_mm(i, j).unwrap_or(f64::NAN));
            }
        }
        // Each level the highest of the four under it; a cell with no
        // height takes no part.
        let mut under = (0, side);
        for _ in 0..TOP_LEVEL {
            let (start, across) = under;
            let half = across / 2;
            for j in 0..half {
                for i in 0..half {
                    let at = |di: usize, dj: usize| {
                        heights
                            .get(start + (2 * j + dj) * across + 2 * i + di)
                            .copied()
                            .unwrap_or(f64::NAN)
                    };
                    let highest = at(0, 0).max(at(1, 0)).max(at(0, 1)).max(at(1, 1));
                    heights.push(highest);
                }
            }
            under = (start + across * across, half);
        }
        self.held.insert(id, Tile { heights, read: 0 });
        Ok(())
    }
}

/// A drop going down through one tile.
struct Descent<'a> {
    tile: &'a Tile,
    stretch: &'a Stretch<'a>,
    /// The tile's lowest corner.
    corner: Point,
    fine_mm: f64,
    /// The highest a fine cell has weighed so far.
    best: f64,
    weighed: u64,
}

impl Descent<'_> {
    /// Weighs the four cells under cell (`i`, `j`) of `level`, and goes
    /// into each that weighs more than the best so far, the heaviest
    /// first. At most [`TOP_LEVEL`] deep.
    fn under(&mut self, level: usize, i: usize, j: usize) {
        let Some(under) = level.checked_sub(1) else {
            return;
        };
        let across = (TILE_CELLS as usize) >> under;
        #[allow(clippy::cast_precision_loss, reason = "at most 64")]
        let side_mm = self.fine_mm * (1_usize << under) as f64;
        let radius_mm = side_mm * std::f64::consts::FRAC_1_SQRT_2;
        let start = LEVEL_START.get(under).copied().unwrap_or(0);
        // A cell that takes no part weighs less than any that does.
        let mut cells = [(f64::NEG_INFINITY, 0_usize, 0_usize); 4];
        for (slot, (di, dj)) in cells.iter_mut().zip([(0, 0), (1, 0), (0, 1), (1, 1)]) {
            let (ci, cj) = (2 * i + di, 2 * j + dj);
            let z_mm = self
                .tile
                .heights
                .get(start + cj * across + ci)
                .copied()
                .unwrap_or(f64::NAN);
            // A cell no higher than the best weighs no more than it,
            // wherever it is; and one with no height takes no part.
            if z_mm.is_nan() || z_mm <= self.best {
                continue;
            }
            #[allow(clippy::cast_precision_loss, reason = "at most 64")]
            let middle = Point::new(
                self.corner.x + (ci as f64 + 0.5) * side_mm,
                self.corner.y + (cj as f64 + 0.5) * side_mm,
            );
            let weight = self.stretch.weigh(middle, radius_mm, z_mm);
            if !weight.is_nan() {
                *slot = (weight, ci, cj);
            }
        }
        self.weighed += 4;
        // Heaviest first: most often it leaves the others out. In the
        // order a stable sort leaves them, by inserting each in turn: a
        // general sort of four cost a tenth of a finish (slice 21).
        for k in 1..cells.len() {
            let mut m = k;
            while m > 0 {
                let (Some(before), Some(here)) = (cells.get(m - 1), cells.get(m)) else {
                    break;
                };
                if before.0.total_cmp(&here.0) != std::cmp::Ordering::Less {
                    break;
                }
                cells.swap(m - 1, m);
                m -= 1;
            }
        }
        for (weight, ci, cj) in cells {
            // False for a cell out of reach or with no height, too.
            if weight > self.best {
                if under == 0 {
                    self.best = weight;
                } else {
                    self.under(under, ci, cj);
                }
            }
        }
    }
}

impl TriangleIndex {
    /// The triangles of `mesh` by the tiles their boxes in plan reach,
    /// for `tiles_x` × `tiles_y` tiles of `tile_mm` from `origin`.
    fn of(mesh: &TriMesh, origin: Point, tile_mm: f64, tiles_x: u32, tiles_y: u32) -> Self {
        // The tiles a triangle's box reaches, a hair more each way.
        let reach = |corners: &[Point3; 3]| {
            let [a, b, c] = corners;
            let hair_mm = tile_mm * 1e-6;
            let columns = tiles_between(
                (a.x.min(b.x).min(c.x) - hair_mm - origin.x) / tile_mm,
                (a.x.max(b.x).max(c.x) + hair_mm - origin.x) / tile_mm,
                tiles_x,
            )?;
            let rows = tiles_between(
                (a.y.min(b.y).min(c.y) - hair_mm - origin.y) / tile_mm,
                (a.y.max(b.y).max(c.y) + hair_mm - origin.y) / tile_mm,
                tiles_y,
            )?;
            Some((columns, rows))
        };
        let count = |((x0, x1), (y0, y1)): Reach| (x1 - x0 + 1) as usize * (y1 - y0 + 1) as usize;
        let reaches: Vec<Option<Reach>> = mesh.corners().map(|corners| reach(&corners)).collect();
        // How many tiles a triangle may be listed in: as many as keep
        // the list within its limit. At none, every triangle is wide.
        let mut most = WIDE_TILES;
        loop {
            let entries: usize = reaches
                .iter()
                .flatten()
                .map(|&r| count(r))
                .filter(|&n| n <= most)
                .sum();
            if entries <= MAX_INDEX_ENTRIES || most == 0 {
                break;
            }
            most /= 2;
        }
        let tiles = tiles_x as usize * tiles_y as usize;
        let mut starts = vec![0_u32; tiles + 1];
        let mut wide = Vec::new();
        let listed = |r: Reach| count(r) <= most;
        for (id, reached) in reaches.iter().enumerate() {
            let Some(r) = *reached else { continue };
            #[allow(
                clippy::cast_possible_truncation,
                reason = "a mesh has at most 2 million"
            )]
            let id = id as u32;
            if !listed(r) {
                wide.push(id);
                continue;
            }
            let ((x0, x1), (y0, y1)) = r;
            for ty in y0..=y1 {
                for tx in x0..=x1 {
                    if let Some(slot) = starts.get_mut((ty * tiles_x + tx) as usize + 1) {
                        *slot += 1;
                    }
                }
            }
        }
        for tile in 0..tiles {
            let before = starts.get(tile).copied().unwrap_or(0);
            if let Some(slot) = starts.get_mut(tile + 1) {
                *slot += before;
            }
        }
        let mut ids = vec![0_u32; starts.last().copied().unwrap_or(0) as usize];
        let mut next = starts.clone();
        for (id, reached) in reaches.iter().enumerate() {
            let Some(r) = *reached else { continue };
            if !listed(r) {
                continue;
            }
            #[allow(
                clippy::cast_possible_truncation,
                reason = "a mesh has at most 2 million"
            )]
            let id = id as u32;
            let ((x0, x1), (y0, y1)) = r;
            for ty in y0..=y1 {
                for tx in x0..=x1 {
                    if let Some(at) = next.get_mut((ty * tiles_x + tx) as usize) {
                        if let Some(slot) = ids.get_mut(*at as usize) {
                            *slot = id;
                        }
                        *at += 1;
                    }
                }
            }
        }
        Self { starts, ids, wide }
    }

    /// The triangles of `mesh` that reach tile `id`, as a mesh; `None`
    /// when none does.
    fn part(&self, mesh: &TriMesh, id: u32) -> Result<Option<TriMesh>, CamError> {
        let from = self.starts.get(id as usize).copied().unwrap_or(0) as usize;
        let to = self.starts.get(id as usize + 1).copied().unwrap_or(0) as usize;
        let listed = self.ids.get(from..to).unwrap_or(&[]);
        if listed.is_empty() && self.wide.is_empty() {
            return Ok(None);
        }
        let (all, positions) = (mesh.triangles(), mesh.positions());
        let mut corners = Vec::with_capacity((listed.len() + self.wide.len()) * 3);
        let mut triangles = Vec::with_capacity(listed.len() + self.wide.len());
        for &triangle in listed.iter().chain(&self.wide) {
            let Some(named) = all.get(triangle as usize) else {
                continue;
            };
            #[allow(
                clippy::cast_possible_truncation,
                reason = "three a triangle of 2 million"
            )]
            let first = corners.len() as u32;
            for &corner in named {
                if let Some(&p) = positions.get(corner as usize) {
                    corners.push(p);
                }
            }
            triangles.push([first, first + 1, first + 2]);
        }
        Ok(Some(TriMesh::new(corners, triangles)?))
    }
}

/// The tiles from `low` to `high`, counted in tiles from the first,
/// that are among `count`: the first and the last. `None` when none is,
/// or an end is not a number.
fn tiles_between(low: f64, high: f64, count: u32) -> Option<(u32, u32)> {
    if low.is_nan() || high.is_nan() || count == 0 {
        return None;
    }
    let last = f64::from(count - 1);
    let (first, end) = (low.floor().max(0.0), high.floor().min(last));
    if end < first {
        return None;
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to the tiles above"
    )]
    Some((first as u32, end as u32))
}

#[cfg(test)]
mod tests;
