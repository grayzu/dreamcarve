// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/constantScallopField.ts

//! The constant scallop field: not built yet (phase 7, slice 17). The
//! types its tests are written against, with no field and no curves.

use dc_geometry::Point;

/// Most cells a distance field may have that take part.
pub(super) const MAX_FIELD_CELLS: u64 = 4_000_000;

/// Most points the curves of one field may have between them.
pub(super) const MAX_CONTOUR_POINTS: u64 = 10_000_000;

/// A cutter-location grid.
#[derive(Debug, Clone)]
pub(super) struct ClGrid {
    pub origin: Point,
    pub cell_mm: f64,
    pub nx: u32,
    pub ny: u32,
    pub z_mm: Vec<f64>,
    pub valid: Vec<bool>,
}

/// A [`ClGrid`] with each cell's distance from the seeds.
#[derive(Debug, Clone)]
pub(super) struct Field {
    grid: ClGrid,
    distance_mm: Vec<f64>,
}

impl Field {
    /// The distance of cell (`i`, `j`): none yet.
    pub(super) fn distance_mm(&self, i: u32, j: u32) -> f64 {
        let _ = (&self.grid, &self.distance_mm, i, j);
        f64::INFINITY
    }

    #[cfg(test)]
    pub(super) fn of_distances(grid: ClGrid, distance_mm: Vec<f64>) -> Self {
        Self { grid, distance_mm }
    }
}

/// Too much of something for one field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TooMany {
    pub what: &'static str,
    pub count: u64,
    pub limit: u64,
}

/// Not built: no field.
pub(super) fn distance_field(grid: ClGrid, most_cells: u64) -> Result<Option<Field>, TooMany> {
    let _ = (grid, most_cells);
    Ok(None)
}

/// One curve of a field at one level.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LevelSet {
    pub level: u32,
    pub points: Vec<Point>,
    pub closed: bool,
}

/// Not built: no curves.
pub(super) fn level_sets(
    field: &Field,
    spacing_mm: f64,
    most_points: u64,
) -> Result<Vec<LevelSet>, TooMany> {
    let _ = (field, spacing_mm, most_points);
    Ok(Vec::new())
}

#[cfg(test)]
mod tests;
