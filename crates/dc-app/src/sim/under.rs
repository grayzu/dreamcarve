// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The underside of a stock cut from both faces, as the renderer is
//! given it (two-sided functional spec, capability 166;
//! `docs/specs/phase-7/two-sided-design.md`, "The renderer").
//!
//! The bottom face is a heightfield in the bottom side's own frame: the
//! stock turned over, heights from the bed it then lies on. The picture
//! stays in project space, so the renderer wants the bottom face cell
//! for cell under the top's: for each cell of the top face's grid, the
//! height, the run and the check's flag of the bottom face's cell under
//! it, the height as project Z (the thickness less the bottom face's
//! own height).
//!
//! **One mirror (S30).** The cell under a cell is
//! [`dc_job::sim::cell_under`]'s, which is [`dc_project::Turn::point`]
//! of the cell's centre and what [`dc_job::sim::Solid::under`] is. It
//! is asked once a cell when an [`Underside`] is made and kept as a
//! table; no formula of the turn is written here or in the shader, which
//! reads the two faces at one and the same cell.
//!
//! **Shading.** The underside is lit as the top is
//! ([`super::shade::Shading`]): steps and slopes are told on the bottom
//! face's heights laid out on the top's cells, which is a heightfield
//! seen in a mirror. A gradient there is the rise of the bottom face's
//! own height along project +X and +Y; the underside's project Z falls
//! as that rises, which the shader knows.

#![allow(
    clippy::indexing_slicing,
    reason = "every index is of a table made with the grid's own counts"
)]

use dc_job::sim::{CellRect, Grid, Heightfield, cell_under};
use dc_project::Turn;

use super::shade::Shading;

/// No cell: a top cell off the board has nothing under it.
const NONE: u32 = u32::MAX;
/// The run of a cell no run has cut ([`Heightfield::owners`]).
const UNCUT: u16 = u16::MAX;

/// The bottom face of a stock, laid out on the top face's cells.
#[derive(Debug, Clone, PartialEq)]
pub struct Underside {
    grid: Grid,
    thickness_mm: f64,
    /// For each top cell, the bottom face's cell under it, as its place
    /// in that field's rows; [`NONE`] where there is none.
    under: Vec<u32>,
    /// For each bottom cell, the top cell over it; [`NONE`] where there
    /// is none.
    over: Vec<u32>,
    /// The bottom face's cells in a row.
    bottom_nx: u32,
    z_mm: Vec<f64>,
    owners: Vec<u16>,
    /// The bottom face's own heights, on the top's cells: what the
    /// shading is told on.
    seen_mm: Vec<f64>,
    shading: Shading,
}

impl Underside {
    /// The underside of the stock whose top face has the cells `grid`
    /// and whose bottom face, cut with the stock turned over by `turn`,
    /// is `bottom`.
    #[must_use]
    pub fn of(grid: &Grid, bottom: &Heightfield, turn: &Turn) -> Self {
        let below = bottom.grid();
        let thickness_mm = bottom.top_z_mm();
        let mut under = vec![NONE; grid.len()];
        let mut over = vec![NONE; below.len()];
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                let (Some(k), Some((bi, bj))) =
                    (grid.index(i, j), cell_under(grid, below, turn, i, j))
                else {
                    continue;
                };
                let Some(b) = below.index(bi, bj) else {
                    continue;
                };
                // A grid is at most 2¹² cells a side: far under 2³².
                under[k] = u32::try_from(b).unwrap_or(NONE);
                // No bottom cell is under two top cells; were one, the
                // first is kept.
                if over[b] == NONE {
                    over[b] = u32::try_from(k).unwrap_or(NONE);
                }
            }
        }
        let mut seen = Self {
            grid: *grid,
            thickness_mm,
            under,
            over,
            bottom_nx: below.nx(),
            // A cell with nothing under it reads as uncut stock: its
            // underside is the bed.
            z_mm: vec![0.0; grid.len()],
            owners: vec![UNCUT; grid.len()],
            seen_mm: vec![thickness_mm; grid.len()],
            shading: Shading::default(),
        };
        let (heights, owners) = (bottom.heights(), bottom.owners());
        for (k, b) in seen.under.iter().enumerate() {
            if let (Some(z_mm), Some(owner)) = (heights.get(*b as usize), owners.get(*b as usize)) {
                seen.seen_mm[k] = *z_mm;
                seen.z_mm[k] = thickness_mm - *z_mm;
                seen.owners[k] = *owner;
            }
        }
        seen.shading.update_heights(
            grid,
            &seen.seen_mm,
            CellRect {
                i0: 0,
                i1: grid.nx(),
                j0: 0,
                j1: grid.ny(),
            },
        );
        seen
    }

    /// Reads again the cells of `bottom` in `changed`, a rectangle of
    /// the bottom face's own cells (what its playback says changed), and
    /// returns the top face's cells it wrote, with the cells round them
    /// that were shaded again: what to send to the renderer. An empty
    /// rectangle when nothing under the board changed.
    pub fn update(&mut self, bottom: &Heightfield, changed: CellRect) -> CellRect {
        let (heights, owners) = (bottom.heights(), bottom.owners());
        let (nx, stride) = (self.grid.nx(), self.bottom_nx as usize);
        let mut wrote: Option<CellRect> = None;
        for bj in changed.j0..changed.j1 {
            for bi in changed.i0..changed.i1.min(self.bottom_nx) {
                let b = bj as usize * stride + bi as usize;
                let (Some(k), Some(z_mm), Some(owner)) =
                    (self.over.get(b), heights.get(b), owners.get(b))
                else {
                    continue;
                };
                if *k == NONE {
                    continue;
                }
                let k = *k as usize;
                self.seen_mm[k] = *z_mm;
                self.z_mm[k] = self.thickness_mm - *z_mm;
                self.owners[k] = *owner;
                let (i, j) = k_of(k, nx);
                let cell = CellRect {
                    i0: i,
                    i1: i + 1,
                    j0: j,
                    j1: j + 1,
                };
                wrote = Some(wrote.map_or(cell, |w| w.union(cell)));
            }
        }
        match wrote {
            Some(wrote) => self
                .shading
                .update_heights(&self.grid, &self.seen_mm, wrote),
            None => CellRect {
                i0: 0,
                i1: 0,
                j0: 0,
                j1: 0,
            },
        }
    }

    /// The top face's grid, whose cells these are.
    #[must_use]
    pub const fn grid(&self) -> &Grid {
        &self.grid
    }

    /// The bottom face's cell under cell `(i, j)` of the top face:
    /// [`dc_job::sim::Solid::under`]'s. `None` for a cell off the board.
    #[must_use]
    pub fn under(&self, i: u32, j: u32) -> Option<(u32, u32)> {
        let b = *self.under.get(self.grid.index(i, j)?)?;
        (b != NONE && self.bottom_nx > 0).then(|| (b % self.bottom_nx, b / self.bottom_nx))
    }

    /// The underside's height at each cell of the top face, project Z,
    /// mm above the bed the stock lies on with its top face up, row by
    /// row from the lowest Y: 0 where the bottom face is uncut.
    #[must_use]
    pub fn z_mm(&self) -> &[f64] {
        &self.z_mm
    }

    /// The bottom side's run that cut each cell, as its place among the
    /// bottom side's own runs; `u16::MAX` where none did.
    #[must_use]
    pub fn owners(&self) -> &[u16] {
        &self.owners
    }

    /// The underside's steps and slopes (module docs, "Shading").
    #[must_use]
    pub const fn shading(&self) -> &Shading {
        &self.shading
    }

    /// The bottom face's check flags ([`dc_job::sim::Comparison::flags`],
    /// a flag a cell of the bottom face) on the top face's cells.
    #[must_use]
    pub fn flags(&self, bottom: &[u8]) -> Vec<u8> {
        self.under
            .iter()
            .map(|b| bottom.get(*b as usize).copied().unwrap_or(0))
            .collect()
    }
}

/// The column and the row of the cell at place `k` of a grid `nx`
/// cells across.
fn k_of(k: usize, nx: u32) -> (u32, u32) {
    let nx = nx.max(1) as usize;
    // Both are under the grid's own counts.
    (
        u32::try_from(k % nx).unwrap_or(0),
        u32::try_from(k / nx).unwrap_or(0),
    )
}
