// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A stock cut from both faces (two-sided functional spec, capability
//! 166; `docs/specs/phase-7/two-sided-design.md`, "Algorithms → The
//! stock from both faces"; ADR-0003: a two-sided stock is two
//! heightfields, one a face, and no solid model).
//!
//! Each face is an ordinary [`Heightfield`] cut from above in its own
//! side's frame: the top face's in project space, the bottom face's with
//! the stock turned over, so its heights are measured from the bed the
//! stock then lies on, which is the top face. Nothing here cuts: a
//! [`Solid`] reads the two fields and says what is left between them.
//!
//! **The mirror.** The cell of the bottom field under a cell of the top
//! is the one that holds [`Turn::point`] of the top cell's centre. That
//! is the one mirror every side's geometry goes through (S30); no
//! formula of it is written here.
//!
//! **A column.** With `T` the thickness, `H_t` the top field's height
//! at a cell and `H_b` the bottom field's at the cell under it, the
//! stock left there is the one span from `T − H_b` up to `H_t`, in
//! project Z, and the **web** is its height, `H_t − (T − H_b)`. A
//! heightfield holds no undercut, so there is never more than one span.
//!
//! **Open.** Where the web is under [`OPEN_MM`] the two faces have met
//! and the cell is open: nothing is left in it, whether the cuts stop
//! at each other or pass each other.
//!
//! **Volume, counted once.** A cell gives the volume removed `T − web`
//! times its area where it stands and `T` times its area where it is
//! open, so no cell ever gives more than its own column, however far
//! the two faces' cuts pass each other: `0 ≤ removed ≤ T × the board's
//! area`. The sum of the two faces' own removed volumes
//! ([`crate::Facts::removed_mm3`]) counts the overlap twice;
//! [`SolidFacts::removed_mm3`] does not. With the bottom face uncut it
//! is the top face's own figure, to the bit.
//!
//! **One cell.** A grid's last column or row may reach past the board,
//! so the two faces' cells can be out of step by part of a cell: the
//! solid is exact to one cell in plan, the simulation's own tolerance.
//! A cell whose centre is off the board is neither open nor standing.

use dc_geometry::Point;
use dc_project::Turn;

use crate::SimError;
use crate::field::Heightfield;
use crate::grid::{CellRect, Grid};

/// The web under which a cell is open, mm: the two faces have met.
pub const OPEN_MM: f64 = 0.01;

/// The cell of a bottom face's grid `bottom` under cell `(i, j)` of the
/// top face's grid `top`, for a stock turned over by `turn`: the one
/// that holds [`Turn::point`] of the top cell's centre (module docs,
/// "The mirror"). `None` for a cell `top` does not have and for one
/// whose centre is off the board. It is [`Solid::under`], for what
/// reads the two faces cell for cell without a [`Solid`] in hand (the
/// window's renderer).
#[must_use]
pub fn cell_under(top: &Grid, bottom: &Grid, turn: &Turn, i: u32, j: u32) -> Option<(u32, u32)> {
    if !top.on_board(i, j) {
        return None;
    }
    bottom.cell_at(turn.point(top.centre(i, j)))
}

/// A stock cut from both faces: the top face's field in project space,
/// the bottom face's in the bottom side's own frame, and the turn
/// between them.
#[derive(Debug, Clone, Copy)]
pub struct Solid<'a> {
    top: &'a Heightfield,
    bottom: &'a Heightfield,
    turn: Turn,
}

/// What only both faces can say of a stock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolidFacts {
    /// The area where the faces meet and the stock is open, mm².
    pub open_mm2: f64,
    /// The volume removed from both faces together, mm³, each cell
    /// counted once (module docs, "Volume, counted once").
    pub removed_mm3: f64,
    /// The thinnest web that is not open, mm: the whole thickness for
    /// uncut stock, and 0 when nothing is left standing.
    pub thinnest_mm: f64,
}

/// One piece of what is left: cells that stand, joined edge to edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    /// How many cells it has.
    pub cells: u32,
    /// The box of its cells, on the top face's grid.
    pub bounds: CellRect,
}

impl<'a> Solid<'a> {
    /// The stock whose top face is `top` and whose bottom face, cut
    /// with the stock turned over by `turn`, is `bottom`.
    ///
    /// # Errors
    ///
    /// [`SimError::FacesDiffer`] when the two fields are not on one grid
    /// with one thickness, or `turn` is the turn of a stock of another
    /// size.
    pub fn new(
        top: &'a Heightfield,
        bottom: &'a Heightfield,
        turn: &Turn,
    ) -> Result<Self, SimError> {
        let grid = top.grid();
        let thickness_mm = top.top_z_mm();
        // The turn says its stock's size only through what it does: the
        // bed goes to the top, and the corner at the origin to the far
        // end of the side the flip line crosses.
        let corner = turn.point(Point::new(0.0, 0.0));
        let same_stock = same(turn.z_mm(0.0), thickness_mm)
            && (same(corner.x, 0.0) || same(corner.x, grid.width_mm()))
            && (same(corner.y, 0.0) || same(corner.y, grid.height_mm()));
        if grid != bottom.grid() || !same(bottom.top_z_mm(), thickness_mm) || !same_stock {
            return Err(SimError::FacesDiffer);
        }
        Ok(Self {
            top,
            bottom,
            turn: *turn,
        })
    }

    /// The top face's field.
    #[must_use]
    pub const fn top(&self) -> &'a Heightfield {
        self.top
    }

    /// The bottom face's field, in the bottom side's own frame.
    #[must_use]
    pub const fn bottom(&self) -> &'a Heightfield {
        self.bottom
    }

    /// The turn between the faces.
    #[must_use]
    pub const fn turn(&self) -> &Turn {
        &self.turn
    }

    /// The cells, as the top face has them.
    #[must_use]
    pub const fn grid(&self) -> &'a Grid {
        self.top.grid()
    }

    /// The stock's thickness, mm.
    #[must_use]
    pub const fn thickness_mm(&self) -> f64 {
        self.top.top_z_mm()
    }

    /// The cell of the bottom field under cell `(i, j)` of the top: the
    /// one that holds [`Turn::point`] of its centre. `None` for a cell
    /// the grid does not have and for one whose centre is off the
    /// board.
    #[must_use]
    pub fn under(&self, i: u32, j: u32) -> Option<(u32, u32)> {
        cell_under(self.grid(), self.bottom.grid(), &self.turn, i, j)
    }

    /// The top and the underside of the column at cell `(i, j)`, project
    /// Z, whether or not anything is left between them: the underside
    /// is above the top where the two faces' cuts pass each other.
    fn column(&self, i: u32, j: u32) -> Option<(f64, f64)> {
        let (bi, bj) = self.under(i, j)?;
        let top_mm = self.top.z_mm(i, j)?;
        let under_mm = self.thickness_mm() - self.bottom.z_mm(bi, bj)?;
        Some((top_mm, under_mm))
    }

    /// What is left at cell `(i, j)`: its top and its underside, project
    /// Z, mm above the bed the stock lies on with its top face up.
    /// `None` where the faces meet (the web is under [`OPEN_MM`]), and
    /// for a cell with no column of its own ([`Solid::under`]).
    #[must_use]
    pub fn span_mm(&self, i: u32, j: u32) -> Option<(f64, f64)> {
        self.column(i, j)
            .filter(|(top_mm, under_mm)| top_mm - under_mm >= OPEN_MM)
    }

    /// Whether the stock is open at cell `(i, j)`: the cell is on the
    /// board and the faces meet there.
    #[must_use]
    pub fn is_open(&self, i: u32, j: u32) -> bool {
        self.column(i, j)
            .is_some_and(|(top_mm, under_mm)| top_mm - under_mm < OPEN_MM)
    }

    /// The open area, the volume removed and the thinnest web.
    #[must_use]
    pub fn facts(&self) -> SolidFacts {
        let grid = self.grid();
        let (thickness_mm, cell_mm2) = (self.thickness_mm(), grid.cell_mm() * grid.cell_mm());
        let (mut removed_mm, mut open_cells) = (0.0, 0_u32);
        let mut thinnest_mm: Option<f64> = None;
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                let Some((top_mm, under_mm)) = self.column(i, j) else {
                    continue;
                };
                let web_mm = top_mm - under_mm;
                if web_mm < OPEN_MM {
                    open_cells += 1;
                    removed_mm += thickness_mm;
                } else {
                    removed_mm += thickness_mm - web_mm;
                    thinnest_mm = Some(thinnest_mm.map_or(web_mm, |least| least.min(web_mm)));
                }
            }
        }
        SolidFacts {
            open_mm2: f64::from(open_cells) * cell_mm2,
            removed_mm3: removed_mm * cell_mm2,
            thinnest_mm: thinnest_mm.unwrap_or(0.0),
        }
    }

    /// The pieces of what is left, largest first (of equal pieces, the
    /// one whose first cell is lower and then further left): each as
    /// its cell count and box. Two cells are of one piece when they
    /// share an edge and their spans share at least [`OPEN_MM`] of
    /// height; cells that touch at a corner, or stand beside each other
    /// with one wholly above the other, are not joined. A stock that is
    /// open nowhere is one piece.
    #[must_use]
    pub fn pieces(&self) -> Vec<Piece> {
        let grid = self.grid();
        let (nx, ny) = (grid.nx(), grid.ny());
        let mut seen = vec![false; grid.len()];
        let mut pieces = Vec::new();
        let mut stack: Vec<(u32, u32)> = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                if !mark(grid, &mut seen, i, j) || self.span_mm(i, j).is_none() {
                    continue;
                }
                let mut piece = Piece {
                    cells: 0,
                    bounds: CellRect {
                        i0: i,
                        i1: i + 1,
                        j0: j,
                        j1: j + 1,
                    },
                };
                stack.push((i, j));
                while let Some((ci, cj)) = stack.pop() {
                    let Some((top_mm, under_mm)) = self.span_mm(ci, cj) else {
                        continue;
                    };
                    piece.cells += 1;
                    piece.bounds = piece.bounds.union(CellRect {
                        i0: ci,
                        i1: ci + 1,
                        j0: cj,
                        j1: cj + 1,
                    });
                    let beside = [
                        ci.checked_sub(1).map(|i| (i, cj)),
                        (ci + 1 < nx).then_some((ci + 1, cj)),
                        cj.checked_sub(1).map(|j| (ci, j)),
                        (cj + 1 < ny).then_some((ci, cj + 1)),
                    ];
                    for (ni, nj) in beside.into_iter().flatten() {
                        let joined = self.span_mm(ni, nj).is_some_and(|(top, under)| {
                            top.min(top_mm) - under.max(under_mm) >= OPEN_MM
                        });
                        if joined && mark(grid, &mut seen, ni, nj) {
                            stack.push((ni, nj));
                        }
                    }
                }
                pieces.push(piece);
            }
        }
        // Stable: equal pieces stay in the order their first cells were
        // met, row by row.
        pieces.sort_by_key(|piece| std::cmp::Reverse(piece.cells));
        pieces
    }
}

/// Marks cell `(i, j)` as met; false when it was met before or the grid
/// has no such cell.
fn mark(grid: &Grid, seen: &mut [bool], i: u32, j: u32) -> bool {
    match grid.index(i, j).and_then(|index| seen.get_mut(index)) {
        Some(met) if !*met => {
            *met = true;
            true
        }
        _ => false,
    }
}

/// Whether two sizes of one stock are the same size, mm: equal but for
/// the rounding of a size read back through a subtraction.
fn same(a_mm: f64, b_mm: f64) -> bool {
    (a_mm - b_mm).abs() <= 1e-9
}

#[cfg(test)]
mod tests;
