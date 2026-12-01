// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceParallel.ts (safeToolTipZAt,
//   chooseHeightMapCellSize)

//! The drop: how low a cutter's tip may come over a height grid, and how
//! fine the grid is (`docs/specs/phase-7/design.md`, "Sampling: the
//! height grid" and "The drop").
//!
//! Upstream's kernel is kept: the cells under the cutter, and for each
//! the tip height at which the cutter's underside just clears it, the
//! highest of them all. Two things differ, both towards never cutting
//! the model.
//!
//! - *The distance is to a cell's nearest point*, where upstream
//!   measures to its centre, and a cell is under the cutter when any of
//!   it is. A grid's cell is the highest the model reaches anywhere over
//!   it ([`HeightGrid`]), so the model's highest point may be at the
//!   corner nearest the cutter's axis.
//! - *The tapered ball nose has its own shape* ([`Tip`]), where upstream
//!   cuts with it as with a flat.
//!
//! # What the drop holds
//!
//! Write `S(q)` for the highest the model reaches over a point `q`,
//! `h(d)` for the height of the cutter's underside above its tip at a
//! distance `d` from its axis ([`Tip::height_mm`], which never falls as
//! `d` grows), `R` for the cutter's radius and `c` for the grid's cell.
//! The cutter with its tip at height `T` over `p` clears the model when
//! `T + h(|q − p|) ≥ S(q)` for every `q` within `R` of `p`; the least
//! such `T` is the **contact height** `T*(p) = max over |q − p| ≤ R of
//! S(q) − h(|q − p|)`.
//!
//! **Never below.** `drop_tip_mm(p) ≥ T*(p)`. Every `q` within `R` of
//! `p` is in the closed rectangle of a cell whose height is at least
//! `S(q)`, or within a billionth of a cell of it (the grid's own rule
//! for a triangle that barely reaches into a cell); each cell is taken
//! two billionths of a cell nearer `p` than it measures, so that cell's
//! distance is no more than `q`'s, the cell is under the cutter, and it
//! gives at least `S(q) − h(|q − p|)`.
//!
//! **Not far above.** A cell's height is the model's at some point `q′`
//! of the cell, which is within a cell's diagonal, `√2·c`, of the cell's
//! nearest point. So `drop_tip_mm(p) ≤ max over |q − p| ≤ R + √2·c of
//! S(q) − h(max(0, |q − p| − √2·c))`: the contact height of the same
//! cutter made `√2·c` wider in plan. Over a surface of slope `m` that is
//! `m·√2·c` above the contact height, one cell's rise across its
//! diagonal; beside a wall the cutter stands off by up to a cell's
//! diagonal more than it must.
//!
//! Nothing here depends on Y-up or Y-down.

use super::tip::Tip;
use dc_geometry::{HeightGrid, Point, Rect};

/// The most cells the grid of a surface operation may have (32 MB of
/// heights). A grid that would have more is made of larger cells, and
/// the operation warns `surface_sampling_reduced`. Upstream's limit is a
/// million.
pub const MAX_SURFACE_CELLS: usize = 4_000_000;

/// The finest cell an operation asks for, mm, whatever its tool.
pub const MIN_SURFACE_CELL_MM: f64 = 0.02;

/// How much nearer the cutter's axis a cell is taken to be than it
/// measures, as a fraction of a cell. [`HeightGrid`] puts a triangle
/// over a cell only when it reaches more than a billionth of a cell
/// into it, so a point of the model may lie that far outside the
/// rectangle of the cell that holds its height; twice that covers it
/// and the rounding of the distance. It makes the drop at most as much
/// higher as a cutter that much wider would be.
const NEARER_BY_CELLS: f64 = 2e-9;

/// The cell an operation asks for, mm: an eighth of the tool's radius or
/// a quarter of the spacing between its passes, whichever is finer, and
/// never under [`MIN_SURFACE_CELL_MM`]. (Upstream asks a third of the
/// radius; the finer cell is what holds the cut to tolerance once
/// sampling is conservative.)
#[must_use]
pub fn asked_cell_mm(radius_mm: f64, spacing_mm: f64) -> f64 {
    (radius_mm / 8.0)
        .min(spacing_mm / 4.0)
        .max(MIN_SURFACE_CELL_MM)
}

/// The cell a grid over `area` is made with when `asked_mm` is asked
/// for, mm: `asked_mm` when the grid then has at most
/// [`MAX_SURFACE_CELLS`] cells, else larger by the square root of how
/// many times over it would be (upstream's `chooseHeightMapCellSize`),
/// and a hair more until the count, rounded up to whole cells each way,
/// is within the limit. A cell or an area that is not a positive finite
/// size comes back as asked, for the grid's constructor to refuse.
#[must_use]
pub fn limited_cell_mm(area: Rect, asked_mm: f64) -> f64 {
    let (width_mm, height_mm) = (area.width_mm(), area.height_mm());
    let sound = asked_mm.is_finite()
        && asked_mm > 0.0
        && width_mm.is_finite()
        && height_mm.is_finite()
        && width_mm >= 0.0
        && height_mm >= 0.0;
    if !sound {
        return asked_mm;
    }
    let cells =
        |cell_mm: f64| (width_mm / cell_mm).ceil().max(1.0) * (height_mm / cell_mm).ceil().max(1.0);
    #[allow(
        clippy::cast_precision_loss,
        reason = "four million is exact in an f64"
    )]
    let limit = MAX_SURFACE_CELLS as f64;
    let asked_cells = cells(asked_mm);
    if asked_cells <= limit {
        return asked_mm;
    }
    let mut cell_mm = asked_mm * (asked_cells / limit).sqrt();
    // Rounding each side up to whole cells can leave the count a row or
    // a column over. Each turn widens the cell by a thousandth, so a
    // few bring it under.
    for _ in 0..10_000 {
        if cells(cell_mm) <= limit {
            break;
        }
        cell_mm *= 1.001;
    }
    cell_mm
}

/// The highest tip height at `p`, mm, at which no part of `tip` is below
/// `grid`: over the cells any of which is within the cutter's radius of
/// `p`, the highest of `z_cell − tip.height_mm(d)`, with `d` the
/// distance from `p` to the cell's nearest point. Cells with no height
/// take no part. `None` when no cell with a height is under the cutter:
/// the cutter is over nothing the grid knows, which for a grid that
/// holds a floor ([`super::Surface::grid`]) means `p` is off its area.
///
/// It is never below the contact height of the cutter on what the grid
/// was made from, and above it by no more than the cutter's contact
/// height made a cell's diagonal wider (the module's notes prove both).
/// The cutter-location height is this plus the stock to leave.
#[must_use]
pub fn drop_tip_mm(grid: &HeightGrid, tip: &Tip, p: Point) -> Option<f64> {
    let radius_mm = tip.radius_mm();
    let cell_mm = grid.cell_mm();
    let origin = grid.origin();
    // One cell more each way than the radius reaches: rounding in the
    // division cannot then leave a cell out, and a cell that is not in
    // reach fails the distance test below.
    let reach_mm = radius_mm + cell_mm;
    let columns = cells_between(
        (p.x - reach_mm - origin.x) / cell_mm,
        (p.x + reach_mm - origin.x) / cell_mm,
        grid.nx(),
    )?;
    let rows = cells_between(
        (p.y - reach_mm - origin.y) / cell_mm,
        (p.y + reach_mm - origin.y) / cell_mm,
        grid.ny(),
    )?;
    let mut highest: Option<f64> = None;
    for j in rows.0..=rows.1 {
        for i in columns.0..=columns.1 {
            let Some(z_mm) = grid.z_mm(i, j) else {
                continue;
            };
            let cell = grid.cell_rect(i, j);
            let dx = (cell.min.x - p.x).max(p.x - cell.max.x).max(0.0);
            let dy = (cell.min.y - p.y).max(p.y - cell.max.y).max(0.0);
            let d_mm = (dx.hypot(dy) - cell_mm * NEARER_BY_CELLS).max(0.0);
            // `None` past the radius: the cell is not under the cutter.
            let Some(under_mm) = tip.height_mm(d_mm) else {
                continue;
            };
            let tip_mm = z_mm - under_mm;
            if highest.is_none_or(|h| tip_mm > h) {
                highest = Some(tip_mm);
            }
        }
    }
    highest
}

/// The cells from `low` to `high`, counted in cells from the grid's
/// lowest, that are among `count`: the first and the last. `None` when
/// none is, or an end is not a number.
fn cells_between(low: f64, high: f64, count: u32) -> Option<(u32, u32)> {
    if low.is_nan() || high.is_nan() || count == 0 {
        return None;
    }
    let last = f64::from(count - 1);
    let (first, end) = (low.floor().max(0.0), high.floor().min(last));
    if end < first {
        return None;
    }
    // Both are whole numbers within `0..=count − 1`.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to the grid's cells above"
    )]
    Some((first as u32, end as u32))
}

#[cfg(test)]
mod tests;
