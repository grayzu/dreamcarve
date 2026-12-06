// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The design surface (phase 6 functional spec, capability 119;
//! `docs/specs/phase-6/design.md`, "Algorithms → The design surface"):
//! what the stock would look like if every operation cut exactly its
//! shapes to its depth with a perfectly sharp tool. It exists to be
//! compared with the simulated stock ([`crate::compare()`]).
//!
//! It starts as the uncut stock, and each operation lowers it over its
//! shapes; a cell keeps the lowest asked of it and the operation that
//! asked. It is never above the board's top, and where no operation asks
//! for a cut it is the top, so nothing is ever reported there. This
//! module knows shapes and heights; which shapes and heights an
//! operation asks for is `dc-job`'s to say.
//!
//! Beside what is asked to be cut it holds what is asked to **stay**
//! (phase 7 functional spec, capabilities 133 and 151;
//! `docs/specs/phase-7/design.md`, "Gouges" and "Seeing a model"): the
//! heights of the project's models, a second surface that nothing
//! lowers ([`Design::keep`], [`Design::keep_regions`],
//! [`Design::kept`]). It is what the Simulate step's Model layer draws,
//! and what [`crate::compare()`] finds a gouge against. A Surface Finish
//! asks for its models' own surface, a height a cell
//! ([`Design::lower_to`]).

#![allow(
    clippy::indexing_slicing,
    reason = "every index comes from `Grid::index` or a range the grid's own counts bound"
)]

use dc_geometry::{HeightGrid, Point, Polyline, Region};

use crate::edt::distances_cells;
use crate::grid::Grid;

/// The owner of a cell no operation asks to cut.
const NO_OP: u16 = u16::MAX;

/// The owner of kept material that is no model's ([`Design::kept_by`]):
/// a shape a surface operation keeps out of, which stays at the stock's
/// top. No project has this many models.
pub const KEPT_SHAPE: u16 = u16::MAX - 1;

/// Arcs are flattened to within this part of a cell before a shape is
/// laid on the grid: far inside the cell tolerance.
const FLATTEN_CELLS: f64 = 0.125;

/// How far under a continued surface an operation must ask a cell
/// before [`Design::keep_unless_asked_lower`] keeps nothing there, mm:
/// rounding, so that an ask of the surface itself still keeps it.
const ASKED_LOWER_MM: f64 = 1e-6;

/// Which side of a shape's edge a trench runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandSide {
    /// In the shape, along its edge and round its islands: an Inside
    /// Profile's.
    Inside,
    /// Out of the shape, round its edge and in its holes: an Outside
    /// Profile's.
    Outside,
}

/// What the operations' shapes ask for: a height a cell, mm from the
/// board's bottom, and the operation that asked for it; and what the
/// project's models ask to stay.
#[derive(Debug, Clone)]
pub struct Design {
    grid: Grid,
    top_z_mm: f64,
    z_mm: Vec<f64>,
    asked_by: Vec<u16>,
    /// The material that must stay, a height a cell, NaN where nothing
    /// is asked to stay. Empty until the first [`Design::keep`], so a
    /// project with no model costs nothing here.
    kept_mm: Vec<f64>,
    /// The model that asks for each kept cell; as long as `kept_mm`.
    kept_by: Vec<u16>,
    /// The cells an operation asked lower and then raised to a tab's
    /// top ([`Design::raise_near`]): cut on purpose, whatever height is
    /// asked of them now. Empty until the first tab.
    tabbed: Vec<bool>,
}

impl PartialEq for Design {
    /// Two designs are one when every cell asks the same of both. A cell
    /// where nothing is kept is NaN, which is equal to itself here.
    fn eq(&self, other: &Self) -> bool {
        self.grid == other.grid
            && self.top_z_mm == other.top_z_mm
            && self.z_mm == other.z_mm
            && self.asked_by == other.asked_by
            && self.kept_by == other.kept_by
            && self.tabbed == other.tabbed
            && self.kept_mm.len() == other.kept_mm.len()
            && self
                .kept_mm
                .iter()
                .zip(&other.kept_mm)
                .all(|(a, b)| a.to_bits() == b.to_bits() || a == b)
    }
}

impl Design {
    /// The uncut stock: nothing is asked.
    #[must_use]
    pub fn uncut(grid: Grid, top_z_mm: f64) -> Self {
        Self {
            grid,
            top_z_mm,
            z_mm: vec![top_z_mm; grid.len()],
            asked_by: vec![NO_OP; grid.len()],
            kept_mm: Vec::new(),
            kept_by: Vec::new(),
            tabbed: Vec::new(),
        }
    }

    /// The cells.
    #[must_use]
    pub const fn grid(&self) -> &Grid {
        &self.grid
    }

    /// The height asked of cell `(i, j)`, mm; `None` for a cell the grid
    /// does not have.
    #[must_use]
    pub fn z_mm(&self, i: u32, j: u32) -> Option<f64> {
        self.grid.index(i, j).map(|k| self.z_mm[k])
    }

    /// The operation that asks for cell `(i, j)`'s height, as the number
    /// its caller gave it; `None` where nothing is asked.
    #[must_use]
    pub fn asked_by(&self, i: u32, j: u32) -> Option<u16> {
        let op = self.asked_by[self.grid.index(i, j)?];
        (op != NO_OP).then_some(op)
    }

    /// Every height, row by row from the lowest Y, mm.
    #[must_use]
    pub fn heights(&self) -> &[f64] {
        &self.z_mm
    }

    /// Material that must stay (phase 7, capability 151): each cell of
    /// this design whose centre is over a cell of `heights` that has a
    /// surface keeps that height, for the model `owner`. `heights` is a
    /// model where the project puts it, millimetres from the board's
    /// bottom, in the board's own plan; its cells need not be this
    /// design's.
    ///
    /// Never lowered: where two models overlap the higher stays, with
    /// its owner, and nothing else in this type touches what is kept. A
    /// height is held to the board, from its bottom to its top: what a
    /// model has above the stock is air and what it has below is not
    /// there to keep.
    pub fn keep(&mut self, heights: &HeightGrid, owner: u16) {
        self.keep_cells(heights, owner, false);
    }

    /// [`Design::keep`] for the surface a heightmap continues with
    /// beyond its rectangle (phase 7; the maintainer's decision of
    /// 2026-12-02): kept as a model's height is, except in a cell this
    /// design asks lower than it, where an operation cuts the margin on
    /// purpose (a cut-out, a Pocket) and nothing is kept; nor in a cell
    /// of a trench that was raised to a tab's top, which is as much cut
    /// on purpose as the trench beside it (what is raised reaches past
    /// the tab the cutter leaves, and a continued surface kept there,
    /// lower than the tab, made the trench at the tab's ends a gouge).
    /// Call it after every operation's ask.
    pub fn keep_unless_asked_lower(&mut self, heights: &HeightGrid, owner: u16) {
        self.keep_cells(heights, owner, true);
    }

    /// [`Design::keep`], and with `unless_asked_lower` only where the
    /// design asks at least the height kept.
    fn keep_cells(&mut self, heights: &HeightGrid, owner: u16, unless_asked_lower: bool) {
        let grid = self.grid;
        if self.kept_mm.is_empty() {
            self.kept_mm = vec![f64::NAN; grid.len()];
            self.kept_by = vec![NO_OP; grid.len()];
        }
        // The cells of this design that the grid of heights reaches.
        let origin = heights.origin();
        let (reach_x, reach_y) = (
            f64::from(heights.nx()) * heights.cell_mm(),
            f64::from(heights.ny()) * heights.cell_mm(),
        );
        let (i0, i1) = grid.span(origin.x, origin.x + reach_x, grid.nx());
        let (j0, j1) = grid.span(origin.y, origin.y + reach_y, grid.ny());
        for j in j0..j1 {
            for i in i0..i1 {
                let Some(z_mm) = heights
                    .cell_at(grid.centre(i, j))
                    .and_then(|(a, b)| heights.z_mm(a, b))
                else {
                    continue;
                };
                let Some(k) = grid.index(i, j) else {
                    continue;
                };
                let z_mm = z_mm.clamp(0.0, self.top_z_mm);
                if unless_asked_lower
                    && (self.tabbed.get(k).copied().unwrap_or(false)
                        || self
                            .z_mm
                            .get(k)
                            .is_some_and(|asked| *asked < z_mm - ASKED_LOWER_MM))
                {
                    continue;
                }
                // A cell nothing has kept yet takes any height.
                if self.kept_mm[k].is_nan() || self.kept_mm[k] < z_mm {
                    self.kept_mm[k] = z_mm;
                    self.kept_by[k] = owner;
                }
            }
        }
    }

    /// What must stay, row by row from the lowest Y, mm from the board's
    /// bottom: NaN where nothing is asked to stay. Empty when nothing
    /// was ever kept, which is every project with no model.
    #[must_use]
    pub fn kept(&self) -> &[f64] {
        &self.kept_mm
    }

    /// The height cell `(i, j)` must keep, mm; `None` where nothing is
    /// asked to stay and for a cell the grid does not have.
    #[must_use]
    pub fn kept_mm(&self, i: u32, j: u32) -> Option<f64> {
        let z_mm = *self.kept_mm.get(self.grid.index(i, j)?)?;
        (!z_mm.is_nan()).then_some(z_mm)
    }

    /// The model that asks cell `(i, j)` to stay, as the number its
    /// caller gave it; `None` where nothing is asked to stay.
    #[must_use]
    pub fn kept_by(&self, i: u32, j: u32) -> Option<u16> {
        let owner = *self.kept_by.get(self.grid.index(i, j)?)?;
        (owner != NO_OP).then_some(owner)
    }

    /// Material that must stay over `regions`, up to `z_mm`, for
    /// `owner`: the shapes a surface operation keeps out of, which stay
    /// at the stock's top ([`KEPT_SHAPE`]). A cell is in a region when
    /// its centre is. As [`Design::keep`]: the higher stays, and the
    /// height is held to the board.
    pub fn keep_regions(&mut self, regions: &[Region], z_mm: f64, owner: u16) {
        if z_mm.is_nan() {
            return;
        }
        let mask = self.mask(regions);
        if !mask.contains(&true) {
            return;
        }
        if self.kept_mm.is_empty() {
            self.kept_mm = vec![f64::NAN; self.grid.len()];
            self.kept_by = vec![NO_OP; self.grid.len()];
        }
        let z_mm = z_mm.clamp(0.0, self.top_z_mm);
        for (k, inside) in mask.into_iter().enumerate() {
            if inside && (self.kept_mm[k].is_nan() || self.kept_mm[k] < z_mm) {
                self.kept_mm[k] = z_mm;
                self.kept_by[k] = owner;
            }
        }
    }

    /// Lowers the surface to `heights`, each raised by `lift_mm`, where
    /// that is below what is asked already, inside `within`, for
    /// operation `op` (phase 7, capability 151): what a Surface Finish
    /// asks for, its models' surface inside where it cuts, raised by
    /// what it leaves. `heights` is in the board's own plan, millimetres
    /// from the board's bottom; its cells need not be this design's. A
    /// cell of this design takes the height of the cell of `heights` its
    /// centre is over, and is left alone where `heights` has no surface,
    /// where its centre is in none of `within`, and where the height is
    /// not below what is asked of it. What is kept is never touched.
    pub fn lower_to(&mut self, heights: &HeightGrid, lift_mm: f64, within: &[Region], op: u16) {
        if lift_mm.is_nan() {
            return;
        }
        let grid = self.grid;
        let mask = self.mask(within);
        // The cells of this design that the grid of heights reaches.
        let origin = heights.origin();
        let (reach_x, reach_y) = (
            f64::from(heights.nx()) * heights.cell_mm(),
            f64::from(heights.ny()) * heights.cell_mm(),
        );
        let (i0, i1) = grid.span(origin.x, origin.x + reach_x, grid.nx());
        let (j0, j1) = grid.span(origin.y, origin.y + reach_y, grid.ny());
        for j in j0..j1 {
            for i in i0..i1 {
                let Some(k) = grid.index(i, j) else {
                    continue;
                };
                if !mask[k] {
                    continue;
                }
                if let Some(z_mm) = heights
                    .cell_at(grid.centre(i, j))
                    .and_then(|(a, b)| heights.z_mm(a, b))
                    && !z_mm.is_nan()
                {
                    self.lower(k, z_mm + lift_mm, op);
                }
            }
        }
    }

    /// Lowers the surface to `z_mm` over `regions`, for operation `op`:
    /// a Pocket's floor, a Bore's hole, a Profile's trench. A cell is in
    /// a region when its centre is.
    pub fn lower_regions(&mut self, regions: &[Region], z_mm: f64, op: u16) {
        let mask = self.mask(regions);
        for (k, inside) in mask.into_iter().enumerate() {
            if inside {
                self.lower(k, z_mm, op);
            }
        }
    }

    /// Lowers the surface to `z_mm` in a band `width_mm` wide beside the
    /// edges of `regions`, on `side` of them, for operation `op`: the
    /// trench of an Inside or an Outside Profile, as wide as its tool,
    /// with the shape's own corners kept sharp. A cell is in the band
    /// when its centre is within the width of the edge, the edge taken
    /// as half a cell from the nearest centre on its other side.
    pub fn lower_band(
        &mut self,
        regions: &[Region],
        width_mm: f64,
        side: BandSide,
        z_mm: f64,
        op: u16,
    ) {
        let mut mask = self.mask(regions);
        if side == BandSide::Outside {
            for inside in &mut mask {
                *inside = !*inside;
            }
        }
        let (nx, ny) = (self.grid.nx() as usize, self.grid.ny() as usize);
        let cells = distances_cells(&mask, nx, ny);
        let cell_mm = self.grid.cell_mm();
        for (k, on_side) in mask.into_iter().enumerate() {
            if on_side && (cells[k] - 0.5) * cell_mm <= width_mm {
                self.lower(k, z_mm, op);
            }
        }
    }

    /// Lowers the surface to `z_mm` within `reach_mm` of `paths`, for
    /// operation `op`: the trench of a Profile that runs on its line, or
    /// beside an open path, as its tool sweeps it.
    pub fn lower_near(&mut self, paths: &[Polyline], reach_mm: f64, z_mm: f64, op: u16) {
        for k in self.cells_near(paths, reach_mm) {
            self.lower(k, z_mm, op);
        }
    }

    /// Raises to `z_mm` the cells within `reach_mm` of `paths` that
    /// operation `op` asked lower: the tabs in a Profile's trench, each
    /// under the stretch of the tool's path that rides over it.
    pub fn raise_near(&mut self, paths: &[Polyline], reach_mm: f64, z_mm: f64, op: u16) {
        let z_mm = z_mm.min(self.top_z_mm);
        for k in self.cells_near(paths, reach_mm) {
            if self.asked_by[k] == op && self.z_mm[k] < z_mm {
                self.z_mm[k] = z_mm;
                if self.tabbed.is_empty() {
                    self.tabbed = vec![false; self.grid.len()];
                }
                if let Some(tabbed) = self.tabbed.get_mut(k) {
                    *tabbed = true;
                }
            }
        }
    }

    /// The cells whose centres are within `reach_mm` of any of `paths`,
    /// arcs flattened to a part of a cell; a cell near two segments is
    /// given twice.
    fn cells_near(&self, paths: &[Polyline], reach_mm: f64) -> Vec<usize> {
        let grid = self.grid;
        let mut cells = Vec::new();
        for path in paths {
            let flat = path.with_arcs_flattened(grid.cell_mm() * FLATTEN_CELLS);
            for segment in flat.segments() {
                let (a, b) = (segment.start, segment.end);
                let (i0, i1) =
                    grid.span(a.x.min(b.x) - reach_mm, a.x.max(b.x) + reach_mm, grid.nx());
                let (j0, j1) =
                    grid.span(a.y.min(b.y) - reach_mm, a.y.max(b.y) + reach_mm, grid.ny());
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let length2 = dx * dx + dy * dy;
                for j in j0..j1 {
                    for i in i0..i1 {
                        let q = grid.centre(i, j);
                        let t = if length2 > 0.0 {
                            (((q.x - a.x) * dx + (q.y - a.y) * dy) / length2).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let near = Point::new(a.x + dx * t, a.y + dy * t);
                        if q.distance_to(near) <= reach_mm
                            && let Some(k) = grid.index(i, j)
                        {
                            cells.push(k);
                        }
                    }
                }
            }
        }
        cells
    }

    /// Lowers the surface over `regions` to what a perfectly sharp V of
    /// `slope` (`tan(α/2)`) carves from `start_z_mm`: at each cell, as
    /// deep as its distance from the regions' edge over the slope, and no
    /// deeper than `flat_mm` when a flat depth is set. The distance is
    /// from the cell's centre to the nearest cell centre outside the
    /// regions, less half a cell: within a cell of the true distance.
    pub fn lower_cone(
        &mut self,
        regions: &[Region],
        start_z_mm: f64,
        slope: f64,
        flat_mm: Option<f64>,
        op: u16,
    ) {
        // A slope that is no slope carves nothing.
        if slope.is_nan() || slope <= 0.0 {
            return;
        }
        let mask = self.mask(regions);
        let (nx, ny) = (self.grid.nx() as usize, self.grid.ny() as usize);
        let cells = distances_cells(&mask, nx, ny);
        let cell_mm = self.grid.cell_mm();
        for (k, inside) in mask.into_iter().enumerate() {
            if !inside {
                continue;
            }
            let from_edge_mm = ((cells[k] - 0.5) * cell_mm).max(0.0);
            let depth_mm =
                flat_mm.map_or(from_edge_mm / slope, |flat| flat.min(from_edge_mm / slope));
            self.lower(k, start_z_mm - depth_mm, op);
        }
    }

    /// Lowers cell `k` to `z_mm` for `op` if that is lower than is asked
    /// of it already; never below the bottom, never above the top.
    fn lower(&mut self, k: usize, z_mm: f64, op: u16) {
        let z_mm = z_mm.clamp(0.0, self.top_z_mm);
        if z_mm < self.z_mm[k] {
            self.z_mm[k] = z_mm;
            self.asked_by[k] = op;
        }
    }

    /// The cells whose centres are in any of `regions`, by scan lines:
    /// along each row of centres, the stretches between the crossings of
    /// each region's outline, its holes left out.
    fn mask(&self, regions: &[Region]) -> Vec<bool> {
        let grid = &self.grid;
        let (nx, ny, cell_mm) = (grid.nx(), grid.ny(), grid.cell_mm());
        let mut mask = vec![false; grid.len()];
        let mut crossings: Vec<f64> = Vec::new();
        for region in regions {
            // Each outline as straight edges, arcs within a part of a
            // cell.
            let mut edges: Vec<(Point, Point)> = Vec::new();
            for contour in std::iter::once(region.outer()).chain(region.holes()) {
                let flat = contour
                    .polyline()
                    .with_arcs_flattened(cell_mm * FLATTEN_CELLS);
                edges.extend(flat.segments().map(|s| (s.start, s.end)));
            }
            let Some((lo, hi)) = edges
                .iter()
                .fold(None, |range: Option<(f64, f64)>, (a, b)| {
                    let (lo, hi) = (a.y.min(b.y), a.y.max(b.y));
                    Some(range.map_or((lo, hi), |(l, h)| (l.min(lo), h.max(hi))))
                })
            else {
                continue;
            };
            let (j0, j1) = grid.span(lo, hi, ny);
            for j in j0..j1 {
                let y = grid.centre(0, j).y;
                crossings.clear();
                for &(a, b) in &edges {
                    // An edge crosses the row when one end is below it
                    // and the other at or above: each vertex counts once.
                    if (a.y < y) != (b.y < y) {
                        crossings.push(a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x));
                    }
                }
                crossings.sort_by(f64::total_cmp);
                // The outer winds one way and its holes the other, and
                // none cross: between each pair of crossings is inside.
                let (pairs, _) = crossings.as_chunks::<2>();
                for &[enter, leave] in pairs {
                    let (i0, i1) = grid.span(enter, leave, nx);
                    for i in i0..i1 {
                        if let Some(k) = grid.index(i, j) {
                            mask[k] = true;
                        }
                    }
                }
            }
        }
        mask
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "test code reports failure by panicking"
    )]

    use super::*;
    use crate::grid::CellSpec;
    use dc_geometry::{Contour, Polyline, assert_approx_eq, nest};

    const TOP_MM: f64 = 12.0;

    fn design(width_mm: f64, height_mm: f64, cell_mm: f64) -> Design {
        let grid = Grid::of(width_mm, height_mm, CellSpec::CellMm(cell_mm)).unwrap();
        Design::uncut(grid, TOP_MM)
    }

    fn regions(outlines: Vec<Polyline>) -> Vec<Region> {
        let contours = outlines
            .into_iter()
            .map(|p| Contour::new(p).unwrap())
            .collect();
        nest(contours).unwrap().0
    }

    fn at(design: &Design, x: f64, y: f64) -> (f64, Option<u16>) {
        let (i, j) = design.grid().cell_at(Point::new(x, y)).unwrap();
        (design.z_mm(i, j).unwrap(), design.asked_by(i, j))
    }

    fn kept_at(design: &Design, x: f64, y: f64) -> (Option<f64>, Option<u16>) {
        let (i, j) = design.grid().cell_at(Point::new(x, y)).unwrap();
        (design.kept_mm(i, j), design.kept_by(i, j))
    }

    /// A grid of heights over the rectangle from `min`, `nx` by `ny`
    /// cells of `cell_mm`, every cell at `z_mm`.
    fn slab(min: Point, nx: u32, ny: u32, cell_mm: f64, z_mm: f64) -> HeightGrid {
        let area = dc_geometry::Rect {
            min,
            max: Point::new(
                min.x + f64::from(nx) * cell_mm,
                min.y + f64::from(ny) * cell_mm,
            ),
        };
        HeightGrid::from_fn(area, cell_mm, |_| Some(z_mm)).unwrap()
    }

    /// Phase 7, design "Gouges": what must stay is a second surface that
    /// nothing lowers. A lower model over a kept cell leaves it, a
    /// higher one raises it and takes it, and the operations' own
    /// lowering never touches it.
    #[test]
    fn keep_is_never_lowered() {
        let mut design = design(40.0, 40.0, 0.5);
        design.keep(&slab(Point::new(10.0, 10.0), 20, 20, 1.0, 8.0), 1);
        assert_eq!(kept_at(&design, 15.0, 15.0), (Some(8.0), Some(1)));
        // A lower model over the same cells changes nothing there.
        design.keep(&slab(Point::new(10.0, 10.0), 20, 20, 1.0, 5.0), 2);
        assert_eq!(kept_at(&design, 15.0, 15.0), (Some(8.0), Some(1)));
        // A higher one is kept, and is the owner.
        design.keep(&slab(Point::new(20.0, 20.0), 20, 20, 1.0, 10.0), 3);
        assert_eq!(kept_at(&design, 25.0, 25.0), (Some(10.0), Some(3)));
        assert_eq!(kept_at(&design, 15.0, 15.0), (Some(8.0), Some(1)));
        // A Pocket through the model lowers what is asked to be cut and
        // not what is asked to stay.
        let pocket = regions(vec![Polyline::rect(Point::new(5.0, 5.0), 30.0, 30.0)]);
        design.lower_regions(&pocket, 2.0, 0);
        assert_eq!(at(&design, 15.0, 15.0), (2.0, Some(0)));
        assert_eq!(kept_at(&design, 15.0, 15.0), (Some(8.0), Some(1)));
        // Above the stock is air, and below it there is nothing to keep.
        design.keep(&slab(Point::new(0.0, 0.0), 4, 4, 1.0, TOP_MM + 3.0), 4);
        assert_eq!(kept_at(&design, 1.0, 1.0), (Some(TOP_MM), Some(4)));
        design.keep(&slab(Point::new(36.0, 0.0), 4, 4, 1.0, -2.0), 5);
        assert_eq!(kept_at(&design, 38.0, 1.0), (Some(0.0), Some(5)));
        // A Surface Finish's own surface, lower than the model, lowers
        // what is asked to be cut and not what is asked to stay.
        let everywhere = regions(vec![Polyline::rect(Point::new(0.0, 0.0), 40.0, 40.0)]);
        let before = design.kept().to_vec();
        design.lower_to(
            &slab(Point::new(0.0, 0.0), 40, 40, 1.0, 1.0),
            0.0,
            &everywhere,
            6,
        );
        assert_eq!(at(&design, 15.0, 15.0), (1.0, Some(6)));
        assert_eq!(kept_at(&design, 15.0, 15.0), (Some(8.0), Some(1)));
        let bits = |kept: &[f64]| -> Vec<u64> { kept.iter().map(|z| z.to_bits()).collect() };
        assert_eq!(bits(design.kept()), bits(&before));
        // A shape kept out of stays at the height it is given, where it
        // is higher than what is kept already, and names no model.
        let shape = regions(vec![Polyline::rect(Point::new(12.0, 12.0), 10.0, 10.0)]);
        design.keep_regions(&shape, TOP_MM + 5.0, KEPT_SHAPE);
        assert_eq!(
            kept_at(&design, 15.0, 15.0),
            (Some(TOP_MM), Some(KEPT_SHAPE))
        );
        assert_eq!(kept_at(&design, 11.0, 11.0), (Some(8.0), Some(1)));
        design.keep_regions(&shape, 3.0, 9);
        assert_eq!(
            kept_at(&design, 15.0, 15.0),
            (Some(TOP_MM), Some(KEPT_SHAPE))
        );
        // Kept shapes alone make the kept surface, NaN off them.
        let mut alone = super::tests::design(40.0, 40.0, 0.5);
        alone.keep_regions(&shape, TOP_MM, KEPT_SHAPE);
        assert_eq!(alone.kept().len(), alone.grid().len());
        assert_eq!(
            kept_at(&alone, 15.0, 15.0),
            (Some(TOP_MM), Some(KEPT_SHAPE))
        );
        assert_eq!(kept_at(&alone, 30.0, 30.0), (None, None));
    }

    /// Phase 7, capability 151: a Surface Finish asks for its models'
    /// surface. `lower_to` lowers a cell to the height over its centre,
    /// raised by the lift, only where that is lower than is asked
    /// already, only inside the regions and only where the heights have
    /// a surface; it names its operation, and stays in the board.
    #[test]
    fn lower_to_only_lowers() {
        let mut design = design(40.0, 40.0, 0.5);
        // A Pocket asked first, to 4 mm, over the left half.
        let pocket = regions(vec![Polyline::rect(Point::new(0.0, 0.0), 20.0, 40.0)]);
        design.lower_regions(&pocket, 4.0, 0);
        // A ramp along X from 2 mm at X = 5 to 9 mm at X = 35, in cells
        // of 1 mm, with no surface in a strip from Y = 30 up.
        let area = dc_geometry::Rect {
            min: Point::new(5.0, 5.0),
            max: Point::new(35.0, 35.0),
        };
        let ramp_at = |x: f64| 2.0 + (x - 5.0) / 30.0 * 7.0;
        let ramp = HeightGrid::from_fn(area, 1.0, |cell| {
            (cell.max.y <= 30.0).then(|| ramp_at(f64::midpoint(cell.min.x, cell.max.x)))
        })
        .unwrap();
        // Where it cuts: a rectangle from (8, 8) to (32, 32).
        let within = regions(vec![Polyline::rect(Point::new(8.0, 8.0), 24.0, 24.0)]);
        let before = design.clone();
        design.lower_to(&ramp, 0.5, &within, 3);
        let grid = *design.grid();
        let (mut lowered, mut left) = (0_u32, 0_u32);
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                let c = grid.centre(i, j);
                let was = before.z_mm(i, j).unwrap();
                let now = design.z_mm(i, j).unwrap();
                assert!(now <= was, "cell {i}, {j} was raised from {was} to {now}");
                let inside = c.x > 8.0 && c.x < 32.0 && c.y > 8.0 && c.y < 30.0;
                // The height of the 1 mm cell the centre is over.
                let asked = ramp_at(c.x.floor() + 0.5) + 0.5;
                if inside && asked < was {
                    assert_approx_eq!(now, asked, 1e-12);
                    assert_eq!(design.asked_by(i, j), Some(3));
                    lowered += 1;
                } else {
                    assert_eq!(now.to_bits(), was.to_bits(), "cell {i}, {j} at {c:?}");
                    assert_eq!(design.asked_by(i, j), before.asked_by(i, j));
                    left += 1;
                }
            }
        }
        assert!(
            lowered > 500 && left > 500,
            "{lowered} lowered, {left} left"
        );
        // In the Pocket the ramp is lower up to X = 11.4 (2 + 0.5 +
        // 7·(x − 5)/30 < 4), and the Pocket's floor stays beyond.
        assert_eq!(at(&design, 9.75, 20.0).1, Some(3));
        assert_eq!(at(&design, 15.25, 20.0), (4.0, Some(0)));
        // Never below the board, never above its top; nothing is kept.
        let deep = slab(Point::new(0.0, 0.0), 40, 40, 1.0, -3.0);
        design.lower_to(&deep, 0.0, &within, 5);
        assert_eq!(at(&design, 20.25, 20.25), (0.0, Some(5)));
        let mut high = super::tests::design(40.0, 40.0, 0.5);
        high.lower_to(
            &slab(Point::new(0.0, 0.0), 40, 40, 1.0, TOP_MM),
            2.0,
            &within,
            5,
        );
        assert_eq!(at(&high, 20.25, 20.25), (TOP_MM, None));
        assert!(design.kept().is_empty() && high.kept().is_empty());
        // No region, nothing asked.
        let mut nowhere = super::tests::design(40.0, 40.0, 0.5);
        nowhere.lower_to(&deep, 0.0, &[], 5);
        assert_eq!(nowhere, super::tests::design(40.0, 40.0, 0.5));
    }

    /// Where no model stands nothing is asked to stay: NaN, cell for
    /// cell, and no surface where the model's own grid has none. A
    /// design nothing was kept in holds no kept surface at all.
    #[test]
    fn kept_is_nan_off_the_model() {
        let mut design = design(40.0, 30.0, 0.5);
        assert!(design.kept().is_empty(), "no model, nothing held");
        assert_eq!(kept_at(&design, 15.0, 15.0), (None, None));
        // A model with a hole in its middle: no surface over it.
        let area = dc_geometry::Rect {
            min: Point::new(10.0, 10.0),
            max: Point::new(30.0, 20.0),
        };
        let ring = HeightGrid::from_fn(area, 1.0, |cell| {
            let hole = cell.min.x >= 18.0 && cell.max.x <= 22.0;
            (!hole).then_some(6.0)
        })
        .unwrap();
        design.keep(&ring, 7);
        let grid = *design.grid();
        assert_eq!(design.kept().len(), grid.len());
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                let c = grid.centre(i, j);
                let on_model = c.x > 10.0
                    && c.x < 30.0
                    && c.y > 10.0
                    && c.y < 20.0
                    && !(c.x > 18.0 && c.x < 22.0);
                let k = grid.index(i, j).unwrap();
                let kept = design.kept()[k];
                assert_eq!(!kept.is_nan(), on_model, "cell {i}, {j} at {c:?}");
                assert_eq!(design.kept_mm(i, j), on_model.then_some(6.0));
                assert_eq!(design.kept_by(i, j), on_model.then_some(7));
            }
        }
        // The cut surface is untouched by what is kept.
        assert!(design.heights().iter().all(|z| *z == TOP_MM));
        // And a design is still equal to itself, NaN and all.
        assert_eq!(design, design.clone());
    }

    /// Acceptance 146: a Pocket asks for its floor inside its region and
    /// the top on its island; a cell is in the region when its centre is,
    /// along straight sides and round ones.
    #[test]
    fn a_region_is_lowered_and_its_island_left() {
        let mut design = design(60.0, 40.0, 0.25);
        let pocket = regions(vec![
            Polyline::rect(Point::new(10.0, 10.0), 40.0, 20.0),
            Polyline::circle(Point::new(30.0, 20.0), 5.0),
        ]);
        assert_eq!(pocket.len(), 1, "a rectangle with a hole");
        design.lower_regions(&pocket, TOP_MM - 4.0, 3);
        assert_eq!(at(&design, 12.0, 12.0), (8.0, Some(3)));
        assert_eq!(at(&design, 30.0, 20.0), (TOP_MM, None), "the island");
        assert_eq!(at(&design, 5.0, 20.0), (TOP_MM, None), "outside");
        // Every cell by its centre: inside the rectangle and outside the
        // circle, a few microns of arc flattening aside.
        let grid = *design.grid();
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                let c = grid.centre(i, j);
                let in_rect = c.x > 10.0 && c.x < 50.0 && c.y > 10.0 && c.y < 30.0;
                let from_centre = c.distance_to(Point::new(30.0, 20.0));
                if (from_centre - 5.0).abs() < 0.05 {
                    continue;
                }
                let want = in_rect && from_centre > 5.0;
                assert_eq!(
                    design.asked_by(i, j).is_some(),
                    want,
                    "cell {i}, {j} at {c:?}"
                );
            }
        }
    }

    /// A cell keeps the lowest asked of it and the operation that asked;
    /// nothing is asked below the bottom or above the top.
    #[test]
    fn the_lowest_asked_wins_and_stays_in_the_board() {
        let mut design = design(40.0, 30.0, 0.5);
        let wide = regions(vec![Polyline::rect(Point::new(5.0, 5.0), 30.0, 20.0)]);
        let narrow = regions(vec![Polyline::rect(Point::new(15.0, 10.0), 10.0, 10.0)]);
        design.lower_regions(&wide, 9.0, 0);
        design.lower_regions(&narrow, 6.0, 1);
        design.lower_regions(&wide, 10.0, 2);
        assert_eq!(at(&design, 8.0, 8.0), (9.0, Some(0)));
        assert_eq!(at(&design, 20.0, 15.0), (6.0, Some(1)));
        // A through cut asks for the bottom, and no lower.
        design.lower_regions(&narrow, -0.2, 4);
        assert_eq!(at(&design, 20.0, 15.0), (0.0, Some(4)));
        // Asking above the top asks nothing.
        design.lower_regions(&wide, TOP_MM + 3.0, 5);
        assert!(
            design
                .heights()
                .iter()
                .all(|&z| (0.0..=TOP_MM).contains(&z))
        );
        assert_eq!(at(&design, 8.0, 8.0), (9.0, Some(0)));
    }

    /// Acceptance 146: an Outside Profile asks for a trench its tool's
    /// width wide round its shape, and an Inside Profile for one inside
    /// it; the shape's own corners stay sharp, so the corner a round bit
    /// cannot reach is in the trench.
    #[test]
    fn a_band_is_the_tools_width_beside_the_edge() {
        let cell_mm = 0.25;
        let square = regions(vec![Polyline::rect(Point::new(20.0, 10.0), 20.0, 20.0)]);
        let mut outside = design(60.0, 40.0, cell_mm);
        outside.lower_band(&square, 6.0, BandSide::Outside, 0.0, 1);
        let mut inside = design(60.0, 40.0, cell_mm);
        inside.lower_band(&square, 6.0, BandSide::Inside, 0.0, 2);
        let grid = *outside.grid();
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                let c = grid.centre(i, j);
                // Signed distance to the square: negative inside.
                let (dx, dy) = ((c.x - 30.0).abs() - 10.0, (c.y - 20.0).abs() - 10.0);
                let signed = if dx > 0.0 || dy > 0.0 {
                    dx.max(0.0).hypot(dy.max(0.0))
                } else {
                    dx.max(dy)
                };
                // Within a cell of either edge of a band the grid may
                // say either.
                let clear = |edge: f64| (signed - edge).abs() > cell_mm;
                if clear(0.0) && clear(6.0) {
                    assert_eq!(
                        outside.asked_by(i, j).is_some(),
                        signed > 0.0 && signed < 6.0,
                        "outside, cell {i}, {j}, {signed} mm out"
                    );
                }
                if clear(0.0) && clear(-6.0) {
                    assert_eq!(
                        inside.asked_by(i, j).is_some(),
                        signed < 0.0 && signed > -6.0,
                        "inside, cell {i}, {j}, {signed} mm out"
                    );
                }
            }
        }
        // The inside corner itself is asked for.
        assert_eq!(at(&inside, 20.3, 10.3), (0.0, Some(2)));
        // An island's edge has a trench too: outside a ring is in its hole.
        let ring = regions(vec![
            Polyline::circle(Point::new(30.0, 20.0), 15.0),
            Polyline::circle(Point::new(30.0, 20.0), 8.0),
        ]);
        let mut round = design(60.0, 40.0, cell_mm);
        round.lower_band(&ring, 3.0, BandSide::Outside, 0.0, 0);
        assert_eq!(
            at(&round, 30.0 + 6.5, 20.0).1,
            Some(0),
            "in the hole, by its edge"
        );
        assert_eq!(at(&round, 30.0, 20.0).1, None, "the hole's middle");
        assert_eq!(at(&round, 30.0 + 11.0, 20.0).1, None, "the ring itself");
        assert_eq!(at(&round, 30.0 + 16.5, 20.0).1, Some(0), "outside the ring");
    }

    /// A Profile on its line asks for what its tool sweeps: within the
    /// tool's radius of the path, arcs and all.
    #[test]
    fn a_path_is_lowered_within_reach() {
        let mut design = design(60.0, 40.0, 0.25);
        let path = Polyline::new(
            vec![
                dc_geometry::Vertex::new(10.0, 10.0, 0.0),
                dc_geometry::Vertex::new(40.0, 10.0, 1.0),
                dc_geometry::Vertex::new(40.0, 30.0, 0.0),
            ],
            false,
        );
        design.lower_near(&[path], 2.0, 7.0, 5);
        assert_eq!(at(&design, 25.0, 11.5), (7.0, Some(5)), "beside the line");
        assert_eq!(at(&design, 25.0, 12.5), (TOP_MM, None), "past its reach");
        assert_eq!(at(&design, 8.6, 10.0), (7.0, Some(5)), "round its end");
        // The arc bulges to +X: a half circle of radius 10 about (40, 20).
        assert_eq!(at(&design, 49.0, 20.0), (7.0, Some(5)), "on the arc");
        assert_eq!(at(&design, 40.0, 20.0), (TOP_MM, None), "the arc's centre");
    }

    /// A tab stands in its Profile's trench: the cells that Profile asked
    /// lower are raised to the tab's top round the tab's centre, and
    /// nothing else is.
    #[test]
    fn a_tab_is_raised_in_its_own_trench() {
        let mut design = design(40.0, 30.0, 0.5);
        let trench = regions(vec![Polyline::rect(Point::new(5.0, 10.0), 30.0, 6.0)]);
        let pocket = regions(vec![Polyline::rect(Point::new(5.0, 20.0), 30.0, 6.0)]);
        design.lower_regions(&trench, 0.0, 7);
        design.lower_regions(&pocket, 8.0, 2);
        // The tool, 6 mm wide, rides over the tab from x 15 to x 29 along
        // the trench's middle: 8 mm of tab and the tool's width. Its
        // reach is given a margin that takes in the pocket's edge too.
        let ride = Polyline::new(
            vec![
                dc_geometry::Vertex::new(15.0, 13.0, 0.0),
                dc_geometry::Vertex::new(29.0, 13.0, 0.0),
            ],
            false,
        );
        design.raise_near(&[ride], 7.5, 3.0, 7);
        assert_eq!(at(&design, 22.0, 13.0), (3.0, Some(7)), "the tab");
        assert_eq!(at(&design, 30.0, 15.5), (3.0, Some(7)), "its far corner");
        assert_eq!(
            at(&design, 6.0, 13.0),
            (0.0, Some(7)),
            "the trench beside it"
        );
        assert_eq!(
            at(&design, 22.0, 20.4),
            (8.0, Some(2)),
            "another operation's floor"
        );
        assert_eq!(at(&design, 22.0, 9.0), (TOP_MM, None), "outside the trench");
    }

    /// A continued surface is not kept under a tab in a trench. A
    /// Profile's trench through the margin a surface continues in is cut
    /// on purpose, tabs and all: the cells its tabs stand in were asked
    /// lower first and raised after, and the round ends of what is
    /// raised reach past the tab the cutter leaves. Kept there, at a
    /// continued surface lower than the tab's top, the trench at each
    /// end of each tab was a gouge as deep as the surface is high (the
    /// relief quick start, 2026-12-06: 8 places, 2 mm). Beside the
    /// trench the surface is kept as before.
    #[test]
    fn a_continued_surface_is_not_kept_under_a_tab() {
        let mut design = design(40.0, 30.0, 0.5);
        let trench = regions(vec![Polyline::rect(Point::new(5.0, 10.0), 30.0, 6.0)]);
        design.lower_regions(&trench, 0.0, 7);
        let ride = Polyline::new(
            vec![
                dc_geometry::Vertex::new(15.0, 13.0, 0.0),
                dc_geometry::Vertex::new(29.0, 13.0, 0.0),
            ],
            false,
        );
        design.raise_near(&[ride], 3.5, 3.0, 7);
        assert_eq!(at(&design, 22.0, 13.0), (3.0, Some(7)), "the tab");
        // A surface that continues 2 mm high over the whole board.
        design.keep_unless_asked_lower(&slab(Point::new(0.0, 0.0), 80, 60, 0.5, 2.0), 0);
        assert_eq!(kept_at(&design, 22.0, 13.0).0, None, "under the tab");
        assert_eq!(kept_at(&design, 14.0, 13.0).0, None, "at the tab's end");
        assert_eq!(kept_at(&design, 8.0, 13.0).0, None, "in the trench");
        assert_eq!(kept_at(&design, 22.0, 20.0).0, Some(2.0), "beside it");
        // A model's own height is kept whatever was asked.
        design.keep(&slab(Point::new(0.0, 0.0), 80, 60, 0.5, 1.0), 1);
        assert_eq!(kept_at(&design, 22.0, 13.0).0, Some(1.0));
    }

    /// Acceptance 146: a V-Carve asks for `depth = distance ÷ tan(α/2)`
    /// from the nearest edge, no deeper than the flat depth. On a bar
    /// 12 mm wide with a 90° bit: a cell `d` from the nearer long edge is
    /// `d` deep, to within a cell, 6 mm at the middle; with a 2 mm flat
    /// depth the floor is flat from 2 mm in.
    #[test]
    fn lower_cone_is_distance_over_slope_capped() {
        let cell_mm = 0.25;
        let bar = regions(vec![Polyline::rect(Point::new(10.0, 9.0), 60.0, 12.0)]);
        let mut sharp = design(80.0, 30.0, cell_mm);
        sharp.lower_cone(&bar, TOP_MM, 1.0, None, 0);
        let mut flat = design(80.0, 30.0, cell_mm);
        flat.lower_cone(&bar, TOP_MM, 1.0, Some(2.0), 0);
        let grid = *sharp.grid();
        for j in 0..grid.ny() {
            // Along the bar's middle, far from its ends.
            let c = grid.centre(160, j);
            let from_edge = (c.y - 9.0).min(21.0 - c.y);
            let (deep, capped) = (sharp.z_mm(160, j).unwrap(), flat.z_mm(160, j).unwrap());
            if from_edge <= 0.0 {
                assert_approx_eq!(deep, TOP_MM, 0.0);
                assert_approx_eq!(capped, TOP_MM, 0.0);
            } else {
                assert_approx_eq!(TOP_MM - deep, from_edge, cell_mm);
                assert_approx_eq!(TOP_MM - capped, from_edge.min(2.0), cell_mm);
            }
        }
        let (middle, op) = at(&sharp, 40.0, 15.0);
        assert_approx_eq!(TOP_MM - middle, 6.0, cell_mm);
        assert_eq!(op, Some(0));
        // A narrower angle carves deeper for the same width: 60° is
        // 1 / tan 30° = 1.73 times as deep.
        let mut steep = design(80.0, 30.0, cell_mm);
        steep.lower_cone(&bar, TOP_MM, 30.0_f64.to_radians().tan(), None, 0);
        let (z, _) = at(&steep, 40.0, 13.0);
        assert_approx_eq!(TOP_MM - z, 4.0 / 30.0_f64.to_radians().tan(), 2.0 * cell_mm);
        // A start plane below the top carves from there.
        let mut started = design(80.0, 30.0, cell_mm);
        started.lower_cone(&bar, TOP_MM - 3.0, 1.0, Some(2.0), 0);
        assert_approx_eq!(at(&started, 40.0, 15.0).0, TOP_MM - 5.0, 1e-9);
    }

    /// The design is only ever at or below the uncut top, whatever is
    /// asked: the reason uncut material needs no notion of part and
    /// waste.
    #[test]
    fn the_design_is_never_above_the_top() {
        let mut design = design(40.0, 30.0, 0.5);
        let shape = regions(vec![Polyline::circle(Point::new(20.0, 15.0), 9.0)]);
        design.lower_cone(&shape, TOP_MM + 5.0, 0.5, None, 0);
        design.lower_regions(&shape, 20.0, 1);
        design.lower_band(&shape, 4.0, BandSide::Outside, -3.0, 1);
        design.raise_near(
            &[Polyline::circle(Point::new(20.0, 15.0), 6.0)],
            30.0,
            99.0,
            1,
        );
        design.lower_cone(&shape, TOP_MM, f64::NAN, None, 2);
        design.lower_cone(&shape, TOP_MM, 0.0, None, 2);
        assert!(
            design
                .heights()
                .iter()
                .all(|&z| (0.0..=TOP_MM).contains(&z))
        );
    }
}
