// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceParallel.ts (HeightMap,
//   buildHeightMap, queryHeightMapTopZ)
//   src/engine/toolpaths/constantScallopField.ts (the marching squares of
//   extractConstantDistanceContours)

//! Height grids: a model seen from above, as the highest it reaches over
//! each square cell of a rectangle (`docs/specs/phase-7/design.md`, "Data
//! model → dc-geometry" and "Sampling: the height grid").
//!
//! The layout is upstream's: row-major square cells from the rectangle's
//! lowest corner, the highest surface a cell, and nothing where no
//! triangle is. Row 0 is at the lowest Y, which in this Y-up frame is the
//! edge nearest the operator; upstream's row 0 is its numerically lowest
//! Y too, and nothing here depends on which edge that is.
//!
//! Three things differ, all one way: **a grid is never below the model,
//! and an outline taken from it is never inside the model.**
//!
//! - *Sampling.* Upstream gives a cell the triangle's height at the
//!   cell's centre, so it can sit half a cell's rise low on a slope and
//!   misses a triangle that covers no centre. Here a cell holds the
//!   highest any triangle reaches anywhere over it, found by clipping the
//!   triangle to the cell. It is therefore exactly the model's highest
//!   point over the cell: at or above the model everywhere in the cell,
//!   and above it by no more than the model rises across the cell.
//! - *Walls on a cell line.* A triangle is over a cell when it reaches
//!   more than a billionth of a cell into it. A wall standing exactly on
//!   the line between two cells then belongs to the cells on its high
//!   side alone, and does not make the cells beyond it as high; their
//!   closed rectangles still hold every point of the model.
//! - *Contours.* Upstream's marching squares runs between cell centres.
//!   [`HeightGrid::contours`] runs between cell corners, a corner as high
//!   as the highest cell at it, so the outline it draws contains every
//!   cell that reaches the level.
//!
//! Winding is settled by [`Contour`] and [`nest`](crate::nest) as
//! everywhere in this crate (ADR-0001): nothing is copied from upstream's
//! Y-down tables, whose segment directions its own joining throws away.

use crate::GeometryError;
use crate::contour::Contour;
use crate::mesh::TriMesh;
use crate::point::{Point, Rect};
use crate::region::Region;

/// The most cells a grid may have (2²⁴: 128 MB of heights). The callers
/// that choose a cell size keep well under it with limits of their own
/// and a warning; this one only stops a slip in a cell size from asking
/// for memory that is not there.
pub const MAX_GRID_CELLS: usize = 1 << 24;

/// Heights over a rectangle. Cell (i, j) covers
/// [x₀ + i·c, x₀ + (i+1)·c) × [y₀ + j·c, y₀ + (j+1)·c), with (x₀, y₀) the
/// rectangle's lowest corner and `c` the cell; row 0 is at the lowest Y.
/// A cell has no height where the model has no surface over it.
#[derive(Debug, Clone)]
pub struct HeightGrid {
    origin: Point,
    cell_mm: f64,
    nx: u32,
    ny: u32,
    /// Row-major, `j * nx + i`; NaN where there is no surface.
    z_mm: Vec<f64>,
}

impl HeightGrid {
    /// The grid of `mesh` over `area` in cells of `cell_mm`: each cell
    /// the highest the mesh reaches anywhere over it, millimetres, and
    /// none where it reaches more than a billionth of a cell into the
    /// cell nowhere. The last column and row reach past `area` when its
    /// size is not a whole number of cells.
    ///
    /// Fails with [`GeometryError::GridCell`] for a cell that is not a
    /// positive finite number, [`GeometryError::GridArea`] for an area
    /// that is not finite or is inside out, and
    /// [`GeometryError::GridTooLarge`] over [`MAX_GRID_CELLS`].
    pub fn of_mesh(mesh: &TriMesh, area: Rect, cell_mm: f64) -> Result<Self, GeometryError> {
        let _ = (mesh, area, cell_mm);
        Err(GeometryError::Internal {
            what: "height grids are not built yet",
        })
    }

    /// The grid over `area` in cells of `cell_mm` whose cell is what `f`
    /// gives for the cell's rectangle, asked row by row from the lowest
    /// corner: a height in millimetres, or `None` for no surface.
    ///
    /// Fails as [`HeightGrid::of_mesh`] does, and with
    /// [`GeometryError::GridHeightNotFinite`] when `f` gives a height
    /// that is not a finite number.
    pub fn from_fn(
        area: Rect,
        cell_mm: f64,
        f: impl Fn(Rect) -> Option<f64>,
    ) -> Result<Self, GeometryError> {
        let _ = (area, cell_mm, f);
        Err(GeometryError::Internal {
            what: "height grids are not built yet",
        })
    }

    /// The lowest corner of cell (0, 0), millimetres.
    #[must_use]
    pub fn origin(&self) -> Point {
        self.origin
    }

    /// The side of a cell, millimetres.
    #[must_use]
    pub fn cell_mm(&self) -> f64 {
        self.cell_mm
    }

    /// How many cells there are along X.
    #[must_use]
    pub fn nx(&self) -> u32 {
        self.nx
    }

    /// How many cells there are along Y.
    #[must_use]
    pub fn ny(&self) -> u32 {
        self.ny
    }

    /// The rectangle cell (`i`, `j`) covers, millimetres, whether or not
    /// the grid has such a cell.
    #[must_use]
    pub fn cell_rect(&self, i: u32, j: u32) -> Rect {
        let _ = (i, j);
        Rect::from_point(self.origin)
    }

    /// The cell `p` is over, or `None` when it is off the grid.
    #[must_use]
    pub fn cell_at(&self, p: Point) -> Option<(u32, u32)> {
        let _ = p;
        None
    }

    /// The height of cell (`i`, `j`), millimetres: the highest the model
    /// reaches over it. `None` where the model has no surface, and off
    /// the grid.
    #[must_use]
    pub fn z_mm(&self, i: u32, j: u32) -> Option<f64> {
        let _ = (i, j, &self.z_mm);
        None
    }

    /// The height at `p`, millimetres, blended between the four cells
    /// whose centres surround it, a cell's height standing at its centre
    /// (upstream's `queryHeightMapTopZ`). Cells with no surface, and
    /// cells off the grid, take no part and the rest share their weight,
    /// so beside the model's edge it is the height of the cells that are
    /// there. `None` when none of the four has a surface.
    ///
    /// A picture of the surface for the eye and for estimates, not a
    /// bound: it can be below the model. What must clear the model reads
    /// [`HeightGrid::z_mm`]. Not taken from upstream: its search of the
    /// cells two away when the four have no surface.
    #[must_use]
    pub fn top_at(&self, p: Point) -> Option<f64> {
        let _ = p;
        None
    }

    /// The cells that have a surface, as outlines along the cell edges:
    /// each region an outer outline and its holes, nested even-odd.
    /// Cells that meet only at a corner are separate outlines there. An
    /// outline can touch itself at such a corner (a ring of cells closed
    /// by a diagonal step), which [`Contour::new`] would refuse; these
    /// are built without that test.
    ///
    /// Fails with [`GeometryError::Internal`] alone.
    pub fn mask(&self) -> Result<Vec<Region>, GeometryError> {
        Err(GeometryError::Internal {
            what: "height grids are not built yet",
        })
    }

    /// Outlines of where the surface is at or above `z_mm`, by marching
    /// squares: every loop, outer outlines and the outlines of holes
    /// alike, each counter-clockwise as a [`Contour`] is;
    /// [`nest`](crate::nest) makes regions of them.
    ///
    /// The squares are the cells and the samples their corners, a corner
    /// being as high as the highest cell at it. So the outlines contain
    /// every cell whose height is at or above `z_mm`, and with it every
    /// point where the model is: the outline is never inside the model.
    /// They pass beyond those cells by less than one cell, where the
    /// corner heights say the level is crossed.
    ///
    /// A cell with no surface is below every level, and so is everything
    /// off the grid. An outline next to either runs along the edge of the
    /// cells that have a surface, cutting no corner off them; a corner
    /// with no cell that has a surface draws nothing towards itself. A
    /// cell below the level whose opposite corners alone are above it
    /// keeps them apart. A loop may touch itself at a corner, as
    /// [`HeightGrid::mask`]'s may.
    ///
    /// Fails with [`GeometryError::Internal`] alone.
    pub fn contours(&self, z_mm: f64) -> Result<Vec<Contour>, GeometryError> {
        let _ = z_mm;
        Err(GeometryError::Internal {
            what: "height grids are not built yet",
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "test code reports failure by panicking"
    )]

    use super::*;
    use crate::assert_approx_eq;
    use crate::mesh::shapes::{self, ExactShape};
    use crate::point::Point3;
    use crate::region::area_mm2;
    use proptest::prelude::*;
    use proptest::test_runner::RngSeed;
    use std::f64::consts::{PI, TAU};

    /// A grid of `shape` in cells of `cell_mm` over its box grown by a
    /// cell and a half, the lowest corner moved back by `shift` of a
    /// cell on each axis so that the model's edges fall anywhere in a
    /// cell.
    fn grid_of(shape: &ExactShape, cell_mm: f64, shift: (f64, f64)) -> HeightGrid {
        let plan = shape.mesh().bounds().plan();
        let margin_mm = 1.5 * cell_mm;
        let area = Rect {
            min: Point::new(
                plan.min.x - margin_mm - shift.0 * cell_mm,
                plan.min.y - margin_mm - shift.1 * cell_mm,
            ),
            max: Point::new(plan.max.x + margin_mm, plan.max.y + margin_mm),
        };
        HeightGrid::of_mesh(shape.mesh(), area, cell_mm).unwrap()
    }

    /// The point `at` of the way across the grid on each axis.
    fn point_in(grid: &HeightGrid, at: (f64, f64)) -> Point {
        Point::new(
            grid.origin().x + at.0 * f64::from(grid.nx()) * grid.cell_mm(),
            grid.origin().y + at.1 * f64::from(grid.ny()) * grid.cell_mm(),
        )
    }

    /// The highest of `shape`'s closed form over a lattice of points on
    /// `rect` grown by an eighth of a cell: a stand-in for the highest
    /// the shape reaches over the cell, fine enough that any part of the
    /// shape that enters the cell holds a point of the lattice.
    fn highest_near(shape: &ExactShape, rect: Rect, cell_mm: f64) -> Option<f64> {
        const STEPS: u32 = 16;
        let grow_mm = cell_mm / 8.0;
        let step_mm = (cell_mm + 2.0 * grow_mm) / f64::from(STEPS);
        (0..=STEPS)
            .flat_map(|a| (0..=STEPS).map(move |b| (a, b)))
            .filter_map(|(a, b)| {
                shape.top_mm(Point::new(
                    rect.min.x - grow_mm + f64::from(a) * step_mm,
                    rect.min.y - grow_mm + f64::from(b) * step_mm,
                ))
            })
            .reduce(f64::max)
    }

    fn unit() -> impl Strategy<Value = (f64, f64)> {
        (0.0..1.0f64, 0.0..1.0f64)
    }

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 48,
            rng_seed: RngSeed::Fixed(0x0701_0701),
            failure_persistence: None,
            ..ProptestConfig::default()
        })]

        /// The design's rule ("Sampling: the height grid"): a grid is
        /// never below the model. For each exact shape, at any cell size
        /// and any placing of the cells, the cell a point is over is at
        /// least as high as the shape's closed form at the point.
        #[test]
        fn a_grid_is_never_below_the_shape(
            which in 0..6usize,
            cell_mm in 0.25..2.5f64,
            shift in unit(),
            points in proptest::collection::vec(unit(), 64),
        ) {
            let shape = &shapes::all()[which];
            let grid = grid_of(shape, cell_mm, shift);
            for at in points {
                let p = point_in(&grid, at);
                let Some(top_mm) = shape.top_mm(p) else { continue };
                let (i, j) = grid.cell_at(p).unwrap();
                let z_mm = grid.z_mm(i, j);
                prop_assert!(
                    z_mm.is_some_and(|z| z >= top_mm - 1e-9),
                    "{}: cell ({i}, {j}) holds {z_mm:?} under ({}, {}), where the shape is at {top_mm}",
                    shape.name(), p.x, p.y
                );
            }
        }

        /// The other half of the rule: a cell is above the model by no
        /// more than the model rises across a cell. Every cell that has
        /// a height has the shape in or at it, and holds no more than
        /// the shape's highest there plus its steepest slope times a
        /// cell; for the flat-topped shapes that is the flat's height
        /// and nothing more.
        #[test]
        fn a_grid_is_within_a_cells_rise_of_the_shape(
            which in 0..6usize,
            cell_mm in 0.25..2.5f64,
            shift in unit(),
            cells in proptest::collection::vec(unit(), 24),
        ) {
            let shape = &shapes::all()[which];
            let grid = grid_of(shape, cell_mm, shift);
            let rise_mm = shape.steepest_slope() * cell_mm;
            for at in cells {
                let (i, j) = grid.cell_at(point_in(&grid, at)).unwrap();
                let Some(z_mm) = grid.z_mm(i, j) else { continue };
                let near_mm = highest_near(shape, grid.cell_rect(i, j), cell_mm);
                prop_assert!(
                    near_mm.is_some_and(|near| z_mm <= near + rise_mm + 1e-9),
                    "{}: cell ({i}, {j}) holds {z_mm}, and the shape reaches {near_mm:?} there",
                    shape.name()
                );
            }
        }
    }

    /// Upstream samples a triangle at cell centres and so misses one
    /// that covers none (the survey's C). Here the cell it lies in holds
    /// its highest corner.
    #[test]
    fn a_triangle_smaller_than_a_cell_is_not_missed() {
        let mesh = TriMesh::new(
            vec![
                Point3::new(0.1, 0.1, 1.0),
                Point3::new(0.2, 0.1, 3.0),
                Point3::new(0.1, 0.2, 2.0),
            ],
            vec![[0, 1, 2]],
        )
        .unwrap();
        let area = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(2.0, 2.0),
        };
        let grid = HeightGrid::of_mesh(&mesh, area, 1.0).unwrap();
        assert_eq!((grid.nx(), grid.ny()), (2, 2));
        assert_approx_eq!(grid.z_mm(0, 0).unwrap(), 3.0, 1e-12);
        assert_eq!(grid.z_mm(1, 0), None);
        assert_eq!(grid.z_mm(0, 1), None);
        assert_eq!(grid.z_mm(1, 1), None);
    }

    /// A cell holds the highest the triangle reaches over the cell, not
    /// the triangle's highest corner: a ramp across four cells gives
    /// each cell the ramp's height at its high edge.
    #[test]
    fn a_cell_holds_the_highest_over_itself_alone() {
        let ramp = shapes::wedge(4.0, 1.0, 8.0);
        let area = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(4.0, 1.0),
        };
        let grid = HeightGrid::of_mesh(ramp.mesh(), area, 1.0).unwrap();
        assert_eq!((grid.nx(), grid.ny()), (4, 1));
        for i in 0..4 {
            assert_approx_eq!(grid.z_mm(i, 0).unwrap(), 2.0 * f64::from(i + 1), 1e-12);
        }
    }

    /// Where no triangle is there is no height, on the grid and off it;
    /// and a wall standing exactly on a line between cells does not make
    /// the cell beyond it as high.
    #[test]
    fn cells_off_the_model_have_no_height() {
        let cone = shapes::cone(15.0, 20.0, 48);
        let cell_mm = 0.5;
        let grid = grid_of(&cone, cell_mm, (0.3, 0.7));
        assert_eq!(grid.z_mm(0, 0), None);
        assert_eq!(grid.z_mm(grid.nx() - 1, grid.ny() - 1), None);
        assert_eq!(grid.z_mm(grid.nx(), 0), None, "off the grid");
        assert_eq!(grid.z_mm(0, grid.ny()), None, "off the grid");
        assert_eq!(grid.cell_at(Point::new(1000.0, 0.0)), None);
        let (mut with, mut without) = (0, 0);
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                let rect = grid.cell_rect(i, j);
                // The cell's nearest point to the cone's axis.
                let near = Point::new(
                    0f64.clamp(rect.min.x, rect.max.x),
                    0f64.clamp(rect.min.y, rect.max.y),
                );
                let centre = Point::new(
                    f64::midpoint(rect.min.x, rect.max.x),
                    f64::midpoint(rect.min.y, rect.max.y),
                );
                if near.x.hypot(near.y) > 15.0 {
                    assert_eq!(grid.z_mm(i, j), None, "cell ({i}, {j}) is off the cone");
                    without += 1;
                }
                if cone.top_mm(centre).is_some() {
                    assert!(grid.z_mm(i, j).is_some(), "cell ({i}, {j}) is on the cone");
                    with += 1;
                }
            }
        }
        assert!(with > 2000 && without > 500, "{with} on, {without} off");

        // A cube from 0 to 20 on a grid whose lines fall on its walls.
        let cube = shapes::cube(20.0);
        let area = Rect {
            min: Point::new(-2.0, -2.0),
            max: Point::new(22.0, 22.0),
        };
        let grid = HeightGrid::of_mesh(cube.mesh(), area, 0.5).unwrap();
        assert_eq!((grid.nx(), grid.ny()), (48, 48));
        assert_eq!(grid.z_mm(3, 10), None, "the cell before the wall at X = 0");
        assert_approx_eq!(grid.z_mm(4, 10).unwrap(), 20.0, 1e-12);
        assert_approx_eq!(grid.z_mm(43, 10).unwrap(), 20.0, 1e-12);
        assert_eq!(grid.z_mm(44, 10), None, "the cell past the wall at X = 20");
        assert_eq!(grid.z_mm(10, 3), None);
        assert_eq!(grid.z_mm(10, 44), None);
        let cells = (0..48)
            .flat_map(|j| (0..48).map(move |i| (i, j)))
            .filter(|&(i, j)| grid.z_mm(i, j).is_some())
            .count();
        assert_eq!(cells, 40 * 40);
    }

    /// Three cells in a row, 2 mm each, holding 1, 3 and nothing: at a
    /// cell's centre the height is the cell's, between two centres their
    /// blend, and beside a cell with no surface the height of the one
    /// that has (upstream's `queryHeightMapTopZ`).
    #[test]
    fn top_at_blends_between_cells() {
        let area = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(6.0, 2.0),
        };
        let grid = HeightGrid::from_fn(area, 2.0, |rect| {
            if rect.min.x < 1.0 {
                Some(1.0)
            } else if rect.min.x < 3.0 {
                Some(3.0)
            } else {
                None
            }
        })
        .unwrap();
        assert_eq!((grid.nx(), grid.ny()), (3, 1));
        assert_eq!(grid.z_mm(0, 0), Some(1.0));
        assert_eq!(grid.z_mm(2, 0), None);
        assert_approx_eq!(grid.top_at(Point::new(1.0, 1.0)).unwrap(), 1.0, 1e-12);
        assert_approx_eq!(grid.top_at(Point::new(2.0, 1.0)).unwrap(), 2.0, 1e-12);
        assert_approx_eq!(grid.top_at(Point::new(1.5, 0.2)).unwrap(), 1.5, 1e-12);
        assert_approx_eq!(grid.top_at(Point::new(3.0, 1.0)).unwrap(), 3.0, 1e-12);
        assert_approx_eq!(grid.top_at(Point::new(4.5, 1.0)).unwrap(), 3.0, 1e-12);
        assert_approx_eq!(grid.top_at(Point::new(0.2, 1.7)).unwrap(), 1.0, 1e-12);
        assert_eq!(grid.top_at(Point::new(5.0, 1.0)), None);
        assert_eq!(grid.top_at(Point::new(50.0, 1.0)), None);
    }

    #[test]
    fn a_grid_refuses_a_cell_or_an_area_it_cannot_lay_out() {
        let area = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(10.0, 10.0),
        };
        let flat = |_: Rect| Some(1.0);
        for cell_mm in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(
                matches!(
                    HeightGrid::from_fn(area, cell_mm, flat),
                    Err(GeometryError::GridCell { .. })
                ),
                "{cell_mm}"
            );
        }
        let inside_out = Rect {
            min: area.max,
            max: area.min,
        };
        assert_eq!(
            HeightGrid::from_fn(inside_out, 1.0, flat).err(),
            Some(GeometryError::GridArea)
        );
        let endless = Rect {
            min: area.min,
            max: Point::new(f64::INFINITY, 10.0),
        };
        assert_eq!(
            HeightGrid::from_fn(endless, 1.0, flat).err(),
            Some(GeometryError::GridArea)
        );
        assert!(matches!(
            HeightGrid::from_fn(area, 0.001, flat),
            Err(GeometryError::GridTooLarge {
                limit: MAX_GRID_CELLS,
                ..
            })
        ));
        assert_eq!(
            HeightGrid::from_fn(area, 5.0, |rect| (rect.min.x > 1.0).then_some(f64::NAN)).err(),
            Some(GeometryError::GridHeightNotFinite { i: 1, j: 0 })
        );
        // An area with no width is one column: a mesh can be a wall.
        let line = Rect {
            min: area.min,
            max: Point::new(0.0, 10.0),
        };
        let grid = HeightGrid::from_fn(line, 4.0, flat).unwrap();
        assert_eq!((grid.nx(), grid.ny()), (1, 3));
    }

    /// The sections of a cone are its circles: at each level one loop,
    /// which contains the cone's own section there (a 48-gon, whose
    /// sides are nearer the axis than its corners) and passes it by
    /// under two cells. Above the point there is nothing; below the base
    /// there is the base.
    #[test]
    fn contours_of_a_cone_are_its_circles() {
        let cone = shapes::cone(15.0, 20.0, 48);
        let cell_mm = 0.25;
        let grid = grid_of(&cone, cell_mm, (0.4, 0.1));
        for level_mm in [2.0, 10.0, 16.0] {
            let loops = grid.contours(level_mm).unwrap();
            assert_eq!(loops.len(), 1, "at {level_mm}");
            let radius_mm = 15.0 * (1.0 - level_mm / 20.0);
            let inner_mm = radius_mm * (PI / 48.0).cos();
            for v in loops[0].polyline().vertices() {
                let from_axis_mm = v.x.hypot(v.y);
                assert!(
                    from_axis_mm >= inner_mm - 1e-9 && from_axis_mm <= radius_mm + 2.0 * cell_mm,
                    "at {level_mm} a vertex is {from_axis_mm} from the axis, the circle {radius_mm}"
                );
            }
            let section_mm2 = 0.5 * 48.0 * radius_mm * radius_mm * (TAU / 48.0).sin();
            assert!(loops[0].signed_area_mm2() >= section_mm2);
        }
        assert!(grid.contours(20.5).unwrap().is_empty());
        let base = grid.contours(-1.0).unwrap();
        assert_eq!(base.len(), 1);
        let mask_mm2 = area_mm2(&grid.mask().unwrap());
        assert!(base[0].signed_area_mm2() >= mask_mm2 - 1e-9);
        assert!(base[0].signed_area_mm2() <= mask_mm2 * 1.05);
    }

    /// "At or above": a flat exactly at the level is inside its outline,
    /// whole. A cube's top at its own height is the cube's square, and a
    /// hair above it nothing; a mesa's terraces at their own heights are
    /// their own discs, never less.
    #[test]
    fn a_flat_at_the_level_is_inside_its_contour() {
        let cube = shapes::cube(20.0);
        let area = Rect {
            min: Point::new(-2.0, -2.0),
            max: Point::new(22.0, 22.0),
        };
        let grid = HeightGrid::of_mesh(cube.mesh(), area, 0.5).unwrap();
        let top = grid.contours(20.0).unwrap();
        assert_eq!(top.len(), 1);
        assert_approx_eq!(top[0].signed_area_mm2(), 400.0, 1e-9);
        assert_eq!(top[0].polyline().vertices().len(), 4, "collinear points are merged");
        assert!(grid.contours(20.0 + 1e-9).unwrap().is_empty());

        let mesa = shapes::stepped_mesa(&[(20.0, 4.0), (13.0, 9.0), (6.0, 15.0)], 32);
        let grid = grid_of(&mesa, 0.5, (0.2, 0.6));
        for (radius_mm, flat_mm) in [(20.0, 4.0), (13.0, 9.0), (6.0, 15.0)] {
            let loops = grid.contours(flat_mm).unwrap();
            assert_eq!(loops.len(), 1, "at {flat_mm}");
            let disc_mm2 = 0.5 * 32.0 * radius_mm * radius_mm * (TAU / 32.0).sin();
            let area_mm2 = loops[0].signed_area_mm2();
            assert!(area_mm2 >= disc_mm2, "at {flat_mm}: {area_mm2} < {disc_mm2}");
            let grown_mm2 = PI * (radius_mm + 1.5) * (radius_mm + 1.5);
            assert!(area_mm2 <= grown_mm2, "at {flat_mm}: {area_mm2} > {grown_mm2}");
        }
    }

    /// A ring of cells with one cell standing in its hole, every height
    /// 5: at a level they reach, the ring's outline, the hole's and the
    /// island's; nested, a region with a hole and a region inside it.
    /// Cells with no surface are below every level.
    #[test]
    fn contours_keep_holes_and_islands() {
        let grid = ring_and_island();
        let loops = grid.contours(5.0).unwrap();
        assert_eq!(loops.len(), 3);
        let (regions, warnings) = crate::nest(loops).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(regions.len(), 2);
        let ring = regions.iter().find(|r| r.depth() == 0).unwrap();
        assert_eq!(ring.holes().len(), 1);
        // 56 cells of the ring and the island's one, and no corner cut
        // off any of them: the outline is at least their area.
        assert!(area_mm2(&regions) >= 57.0 - 1e-9);
        assert!(area_mm2(&regions) <= 57.0 + 4.0);
        assert!(grid.contours(5.1).unwrap().is_empty());
    }

    /// Eleven cells by eleven of 1 mm, by how many cells in from the
    /// edge each is: the outermost has no surface, the next two are a
    /// ring at 5 (56 cells), the two inside them have none (a hole of 25
    /// cells with the centre), and the centre cell is at 5.
    fn ring_and_island() -> HeightGrid {
        let area = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(11.0, 11.0),
        };
        HeightGrid::from_fn(area, 1.0, |rect| {
            let from_edge = |v: f64| v.min(10.0 - v);
            let depth = from_edge(rect.min.x).min(from_edge(rect.min.y));
            let on_ring = (0.5..2.5).contains(&depth);
            let centre = depth > 4.5;
            (on_ring || centre).then_some(5.0)
        })
        .unwrap()
    }

    /// The outline of a cone's grid is its base: one region with no
    /// hole, containing every corner of the base, and larger than the
    /// base by no more than a ring a cell and a half wide.
    #[test]
    fn the_mask_of_a_cone_is_its_base() {
        let cone = shapes::cone(15.0, 20.0, 48);
        let cell_mm = 0.25;
        let grid = grid_of(&cone, cell_mm, (0.4, 0.1));
        let mask = grid.mask().unwrap();
        assert_eq!(mask.len(), 1);
        assert!(mask[0].holes().is_empty());
        for p in cone.mesh().positions() {
            assert!(mask[0].contains_point(p.xy()), "({}, {}) is outside", p.x, p.y);
        }
        let base_mm2 = 0.5 * 48.0 * 15.0 * 15.0 * (TAU / 48.0).sin();
        let grown_mm2 = PI * (15.0 + 1.5 * cell_mm) * (15.0 + 1.5 * cell_mm);
        let area_mm2 = mask[0].area_mm2();
        assert!(area_mm2 >= base_mm2 && area_mm2 <= grown_mm2, "{area_mm2}");
        // Every corner of the outline is a corner of a cell.
        for v in mask[0].outer().polyline().vertices() {
            let cells = (v.x - grid.origin().x) / cell_mm;
            assert_approx_eq!(cells, cells.round(), 1e-9);
        }
    }

    /// The mask is of the cells: a ring is a region with a hole, the
    /// cell in the hole a region of its own; and two cells that meet
    /// only at a corner are two outlines.
    #[test]
    fn a_mask_keeps_holes_and_islands_and_parts_cells_at_a_corner() {
        let mask = ring_and_island().mask().unwrap();
        assert_eq!(mask.len(), 2);
        let ring = mask.iter().find(|r| r.depth() == 0).unwrap();
        let island = mask.iter().find(|r| r.depth() == 2).unwrap();
        assert_eq!(ring.holes().len(), 1);
        assert_approx_eq!(ring.area_mm2(), 56.0, 1e-9);
        assert_approx_eq!(island.area_mm2(), 1.0, 1e-9);
        assert_eq!(ring.outer().polyline().vertices().len(), 4);

        let area = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(2.0, 2.0),
        };
        let diagonal = HeightGrid::from_fn(area, 1.0, |rect| {
            ((rect.min.x < 0.5) == (rect.min.y < 0.5)).then_some(1.0)
        })
        .unwrap();
        let mask = diagonal.mask().unwrap();
        assert_eq!(mask.len(), 2);
        for region in &mask {
            assert_approx_eq!(region.area_mm2(), 1.0, 1e-9);
        }
        let none = HeightGrid::from_fn(area, 1.0, |_| None).unwrap();
        assert!(none.mask().unwrap().is_empty());
        assert!(none.contours(0.0).unwrap().is_empty());
    }
}
