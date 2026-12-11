// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The male of an Inlay on the model's surface: its board and its place
//! (`docs/specs/phase-7/both-ways-and-carved-inlay.md`, capability 209;
//! design addendum, "The male"). The generator, the safety pass, the
//! simulation and the window all cut or show the male on one board, so
//! the board's computed size and the one move `W` takes the design by
//! are worked out here, from the project alone, as [`super::male_band`]
//! is.
//!
//! - **The area** `Am` is the male's band grown by the Surface margin
//!   `m` (`surface.margin_mm`, else the diameter of the relief finish's
//!   cutter). Its box is the band's box grown by `m`: a computed band is
//!   the design grown by `M`, whose box is the design's grown by `M`; a
//!   drawn band is the boundary's.
//! - **The board**: an unset width or height is the area's box grown by
//!   the cut-out tool's diameter (or the finish cutter's) and
//!   [`MALE_HOLD_MM`] a side, rounded up to the millimetre.
//! - **`W`** is the male's mirror about the design's centre line, then
//!   the move that puts the area's middle at the board's. It is applied
//!   as a move of every instance before the mirror ([`SurfaceMale::shift_mm`]),
//!   so the male's own mirror ([`crate::Project::on_male_board`], then
//!   the generator's) makes the rest. The move is rounded so that the
//!   carved surface's cells, on a lattice of [`FACE_CELL_MM`] from the
//!   origin, fall on the same lattice on the male board: the plug's face
//!   is read cell for cell.

use super::{BandSource, male_band};
use crate::model::{InlayOp, Operation, Project, Stock, SurfaceFinishOp};
use crate::project::closed_outlines;
use crate::side::Sides;
use dc_geometry::{EPS_MM, Point, Rect};

/// The cell of the lattice the carved surface and the plug's face are
/// read on, mm: `dc-cam`'s `FINE_CELL_MM`, which a test there holds to
/// this.
pub const FACE_CELL_MM: f64 = 0.04;

/// The room left round the area on each side of a computed male board
/// for holding it, beyond the cut-out tool, mm (capability 209).
pub const MALE_HOLD_MM: f64 = 5.0;

/// The male board and the move of an Inlay on the model's surface.
#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceMale {
    /// The area's box, on the stock (before `W`), mm.
    pub area_box: Rect,
    /// The Surface margin `m`, mm.
    pub surface_margin_mm: f64,
    /// The board's width the area needs, mm.
    pub needed_width_mm: f64,
    /// The board's height the area needs, mm.
    pub needed_height_mm: f64,
    /// The male board as stock: its set sizes, else the needed ones; its
    /// thickness; one side.
    pub board: Stock,
    /// The X of the male's mirror line on the stock, mm: the middle of
    /// the design's box.
    pub axis_x_mm: f64,
    /// The move every instance takes before the male's mirror, mm.
    pub shift_mm: (f64, f64),
}

impl SurfaceMale {
    /// `W` at `p`, a point on the stock: where it is on the male board.
    #[must_use]
    pub fn w(&self, p: Point) -> Point {
        Point::new(
            2.0 * self.axis_x_mm + self.shift_mm.0 - p.x,
            p.y + self.shift_mm.1,
        )
    }

    /// `W⁻¹` at `q`, a point on the male board: where it is on the stock.
    #[must_use]
    pub fn w_inverse(&self, q: Point) -> Point {
        Point::new(
            2.0 * self.axis_x_mm + self.shift_mm.0 - q.x,
            q.y - self.shift_mm.1,
        )
    }
}

/// The last enabled Surface Finish before Inlay `op` in the list, on its
/// face, whose targets include every model its surface names: the
/// finish whose cut is the carved surface (capability 208). `None` for
/// an Inlay that is not on a surface, or with no such finish.
#[must_use]
pub fn relief_finish<'p>(project: &'p Project, op: &InlayOp) -> Option<&'p SurfaceFinishOp> {
    let surface = op.surface.as_ref()?;
    let index = project.operations.iter().position(|o| o.id() == &op.id)?;
    project
        .operations
        .iter()
        .take(index)
        .rev()
        .find_map(|o| match o {
            Operation::SurfaceFinish(f)
                if f.enabled
                    && f.face == op.face
                    && surface.models.iter().all(|m| f.targets.contains(m)) =>
            {
                Some(f)
            }
            _ => None,
        })
}

/// The diameter of tool `id` of `project`, mm, when it is a usable one.
fn diameter_mm(project: &Project, id: &crate::ToolId) -> Option<f64> {
    project
        .tools
        .iter()
        .find(|t| &t.id == id)
        .map(|t| t.diameter_mm)
        .filter(|d| d.is_finite() && *d > 0.0)
}

/// `rect` grown by `by_mm` on every side.
fn grown(rect: Rect, by_mm: f64) -> Rect {
    Rect {
        min: Point::new(rect.min.x - by_mm, rect.min.y - by_mm),
        max: Point::new(rect.max.x + by_mm, rect.max.y + by_mm),
    }
}

/// Inlay `op`'s male on the model's surface (module docs). `None` for an
/// Inlay that is not on a surface, or when what it needs is unusable:
/// the design (no closed outline), the band ([`male_band`]), a set
/// Surface margin that is not above 0, or, with none set, no relief
/// finish to take it from.
#[must_use]
pub fn surface_male(project: &Project, op: &InlayOp) -> Option<SurfaceMale> {
    let surface = op.surface.as_ref()?;
    let design = closed_outlines(project, &op.targets)?
        .iter()
        .filter_map(|c| c.polyline().bounds())
        .reduce(|all, b| all.including(b.min).including(b.max))?;
    let band = male_band(project, op)?;
    let band_box = match band.source {
        BandSource::Computed { margin_mm, .. } => grown(design, margin_mm),
        BandSource::Drawn { .. } => super::drawn_boundary(project, op)
            .ok()??
            .band
            .iter()
            .filter_map(|r| r.outer().polyline().bounds())
            .reduce(|all, b| all.including(b.min).including(b.max))?,
    };
    let finish_mm = relief_finish(project, op).and_then(|f| diameter_mm(project, &f.tool));
    let surface_margin_mm = match surface.margin_mm {
        Some(m) if m.is_finite() && m > 0.0 => m,
        Some(_) => return None,
        None => finish_mm?,
    };
    let hold_mm = op
        .cut_out
        .as_ref()
        .and_then(|c| diameter_mm(project, &c.tool))
        .or(finish_mm)
        .unwrap_or(0.0);
    let area_box = grown(band_box, surface_margin_mm);
    let side_mm = hold_mm + MALE_HOLD_MM;
    let needed = |extent_mm: f64| (extent_mm + 2.0 * side_mm - EPS_MM).ceil();
    let needed_width_mm = needed(area_box.width_mm());
    let needed_height_mm = needed(area_box.height_mm());
    let board = Stock {
        width_mm: op.male_board.width_mm.unwrap_or(needed_width_mm),
        height_mm: op.male_board.height_mm.unwrap_or(needed_height_mm),
        thickness_mm: op.male_board.thickness_mm,
        sides: Sides::One,
    };
    let axis_x_mm = (design.min.x + design.max.x) / 2.0;
    let middle = Point::new(
        (area_box.min.x + area_box.max.x) / 2.0,
        (area_box.min.y + area_box.max.y) / 2.0,
    );
    let on_lattice = |v: f64| (v / FACE_CELL_MM).round() * FACE_CELL_MM;
    // W(middle) is the board's middle, to the lattice: 2·cx + sx is on
    // it, and so is sy.
    let shift_mm = (
        on_lattice(board.width_mm / 2.0 + middle.x) - 2.0 * axis_x_mm,
        on_lattice(board.height_mm / 2.0 - middle.y),
    );
    Some(SurfaceMale {
        area_box,
        surface_margin_mm,
        needed_width_mm,
        needed_height_mm,
        board,
        axis_x_mm,
        shift_mm,
    })
}
