// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What the window says under an Inlay's *On the model's surface*
//! (carved-inlay addendum, capability 213; slice 58), found where the
//! Inlay is generated: how deep its pocket's floor lies, the steepest
//! slope under its design against what its bit can follow, the male
//! board it needs and how far the plug's back stands above the stock top
//! once seated. Read from the same carved surface the generator cuts to
//! ([`dc_cam::carved`]); nothing here is cut or written.

use dc_cam::carved::{OnSurface, male, slope_limit_deg};
use dc_geometry::Point;
use dc_project::{Operation, OperationId, Project};

/// The male board an Inlay on the model's surface needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaleFacts {
    /// Its width, mm: the board's set width, else the one worked out.
    pub width_mm: f64,
    /// Its height, mm.
    pub height_mm: f64,
    /// The least thickness, mm: `Raise + (D − G) + P` and the carved
    /// surface's rise over the male's area.
    pub thickness_mm: f64,
    /// Whether the board's set thickness is under it.
    pub too_thin: bool,
    /// How far the plug's back stands above the stock top once seated,
    /// mm: `min C + T_male − (D − G) − T` (capability 211); `None` while
    /// the board has no thickness.
    pub back_above_mm: Option<f64>,
}

/// The facts of an Inlay on the model's surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceFacts {
    /// How far below the stock top the pocket's floor lies under the
    /// design, mm: its shallowest and its deepest.
    pub floor_mm: (f64, f64),
    /// The steepest slope of the carved surface under the design,
    /// degrees.
    pub steepest_deg: f64,
    /// The steepest its bit may follow, degrees
    /// ([`dc_cam::carved::slope_limit_deg`]).
    pub limit_deg: f64,
    /// The male board, when it can be worked out.
    pub male: Option<MaleFacts>,
}

/// The facts of operation `op` of `project` when it is an enabled Inlay
/// on the model's surface whose carved surface can be made; `None`
/// otherwise (generation then says why). Read on its side's view.
#[must_use]
pub fn surface_facts(project: &Project, op: &OperationId) -> Option<SurfaceFacts> {
    let operation = project.operations.iter().find(|o| o.id() == op)?;
    let Operation::Inlay(inlay) = operation else {
        return None;
    };
    inlay.surface.as_ref()?;
    let view = project.on_side(inlay.face).ok()?;
    let operation = view.operations.iter().find(|o| o.id() == op)?;
    let Operation::Inlay(inlay) = operation else {
        return None;
    };
    let on = OnSurface::of(&view, operation).ok()??;
    let top_mm = on.carved.top_z_mm();
    let grid = on.carved.grid();
    let mut range = (f64::INFINITY, f64::NEG_INFINITY);
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            let cell = grid.cell_rect(i, j);
            let middle = Point::new(
                (cell.min.x + cell.max.x) / 2.0,
                (cell.min.y + cell.max.y) / 2.0,
            );
            if !on.design.iter().any(|r| r.contains_point(middle)) {
                continue;
            }
            if let Some(z) = grid.z_mm(i, j) {
                let below = top_mm - (z + on.carved.leave_mm() - on.depth_mm);
                range = (range.0.min(below), range.1.max(below));
            }
        }
    }
    if !(range.0.is_finite() && range.1.is_finite()) {
        return None;
    }
    let steepest_deg = on.carved.steepest(&on.design).map_or(0.0, |(_, s)| s);
    let male = male::needs_of(&view, inlay).ok().map(|needs| {
        let set_mm = inlay.male_board.thickness_mm;
        let gap_mm = inlay.depth_mm.unwrap_or(0.0) - inlay.glue_gap_mm.unwrap_or(0.0);
        MaleFacts {
            width_mm: needs.board.board.width_mm,
            height_mm: needs.board.board.height_mm,
            thickness_mm: needs.needed_thickness_mm,
            too_thin: set_mm.is_some_and(|t| t + dc_geometry::EPS_MM < needs.needed_thickness_mm),
            back_above_mm: set_mm.map(|t| needs.c_range_mm.0 + t - gap_mm - top_mm),
        }
    });
    Some(SurfaceFacts {
        floor_mm: range,
        steepest_deg,
        limit_deg: slope_limit_deg(&on.profile),
        male,
    })
}
