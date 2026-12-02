// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Uncut material and gouges (phase 6 functional spec, capability 120;
//! `docs/specs/phase-6/design.md`, "Algorithms → Compare"; phase 7
//! functional spec, capabilities 151 and 152;
//! `docs/specs/phase-7/design.md`, "Gouges"): where the finished stock
//! stands above the design surface by more than a threshold, and where
//! it is lower than what the design asks to stay by more than another.
//!
//! A cell is compared with the highest the design asks in its 3 × 3
//! neighbourhood, so a wall that the two grids place a cell apart is not
//! reported: that is the grid's own tolerance. Flagged cells are grouped
//! into places, and a place of fewer than [`MIN_PLACE_CELLS`] cells is
//! dropped.
//!
//! A gouge is the mirror: a cell is compared with the lowest the design
//! asks to stay in its 3 × 3 neighbourhood, and a neighbour where
//! nothing is asked to stay keeps the cell from being a gouge at all, so
//! a wall one cell out of place is not one, at a step in a model or at
//! its edge. Only cells where something is kept are checked. A flag is
//! one bit a check: [`UNCUT_FLAG`] and [`GOUGE_FLAG`].

#![allow(
    clippy::indexing_slicing,
    reason = "every index comes from `Grid::index` or a range the grid's own counts bound"
)]

use dc_geometry::{Point, Rect};

use crate::design::Design;
use crate::field::Heightfield;
use crate::grid::Grid;

/// How far above the design the stock stands before it is uncut, unless
/// the user changes it, mm. Phase 3 chose ridges of 0.25 mm as
/// acceptable on its sign, so the threshold passes them.
pub const UNCUT_MM: f64 = 0.3;

/// The least and the most the threshold may be, mm.
pub const UNCUT_RANGE_MM: (f64, f64) = (0.05, 5.0);

/// The flag of a cell of uncut material, in [`Comparison::flags`].
pub const UNCUT_FLAG: u8 = 1;

/// How far below what must stay the stock is before it is gouged,
/// unless the user changes it, mm (phase 7, capability 152).
pub const GOUGE_MM: f64 = 0.1;

/// The least and the most the gouge threshold may be, mm.
pub const GOUGE_RANGE_MM: (f64, f64) = (0.02, 2.0);

/// The flag of a gouged cell, in [`Comparison::flags`].
pub const GOUGE_FLAG: u8 = 2;

/// A place of fewer cells than this is not reported.
pub const MIN_PLACE_CELLS: u32 = 4;

/// One place where material is left, or where it is gouged: a patch of
/// touching cells.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// For uncut material, the operation whose shape asks for the cut,
    /// as the number the design was given for it. For a gouge, the tool
    /// run that last cut its deepest cell, as its place in the runs the
    /// stock was cut by ([`Heightfield::cut_by`]).
    pub op: Option<u16>,
    /// How many cells it has.
    pub cells: u32,
    /// Its area, mm².
    pub area_mm2: f64,
    /// The most the stock stands above the design in it, mm; for a
    /// gouge, the most it is below what must stay.
    pub height_mm: f64,
    /// The box of its cells, mm, on the board.
    pub bounds: Rect,
}

/// The stock against the design.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Comparison {
    /// A flag a cell, row by row from the lowest Y: [`UNCUT_FLAG`] where
    /// the cell is part of a place of uncut material, [`GOUGE_FLAG`]
    /// where it is part of a gouge, both where it is both, else 0.
    pub flags: Vec<u8>,
    /// The places of uncut material, by operation and then from the
    /// largest.
    pub places: Vec<Place>,
    /// The gouges, by tool run and then from the largest.
    pub gouges: Vec<Place>,
}

/// `mm` held to `range`, or `default` when it is no number.
fn threshold(mm: f64, default: f64, range: (f64, f64)) -> f64 {
    if mm.is_nan() {
        default
    } else {
        mm.clamp(range.0, range.1)
    }
}

/// Where `field` stands above `design` by more than `uncut_mm`, and
/// where it is below what `design` asks to stay by more than
/// `gouge_mm`. A threshold outside its range ([`UNCUT_RANGE_MM`],
/// [`GOUGE_RANGE_MM`]) is held to it. A design on another grid compares
/// with nothing.
#[must_use]
pub fn compare(field: &Heightfield, design: &Design, uncut_mm: f64, gouge_mm: f64) -> Comparison {
    let grid = *field.grid();
    if *design.grid() != grid {
        return Comparison::default();
    }
    let uncut_mm = threshold(uncut_mm, UNCUT_MM, UNCUT_RANGE_MM);
    let gouge_mm = threshold(gouge_mm, GOUGE_MM, GOUGE_RANGE_MM);
    let (nx, ny) = (grid.nx() as usize, grid.ny() as usize);
    let (stock, asked, kept) = (field.heights(), design.heights(), design.kept());
    // Nothing kept, nothing to gouge: a project with no model.
    // Slice 19's stub: its tests are written first.
    let check_gouges = kept.len() == nx * ny && gouge_mm < 0.0;
    // How far each cell stands above the highest asked around it, and
    // how far it is below the lowest kept around it.
    let mut over = vec![0.0_f64; nx * ny];
    let mut under = vec![0.0_f64; if check_gouges { nx * ny } else { 0 }];
    let mut flags = vec![0_u8; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            // Cell counts are at most 2¹²·2¹²; indices fit a `u32`.
            #[expect(clippy::cast_possible_truncation, reason = "grid indices fit a u32")]
            if !grid.on_board(i as u32, j as u32) {
                continue;
            }
            let k = j * nx + i;
            let checked = check_gouges && !kept[k].is_nan();
            let (mut highest, mut lowest) = (f64::NEG_INFINITY, f64::INFINITY);
            for b in j.saturating_sub(1)..(j + 2).min(ny) {
                for a in i.saturating_sub(1)..(i + 2).min(nx) {
                    let n = b * nx + a;
                    highest = highest.max(asked[n]);
                    if checked {
                        // Nothing kept beside it: the model's edge may
                        // be this cell's, by the grid's tolerance.
                        lowest = if kept[n].is_nan() {
                            f64::NEG_INFINITY
                        } else {
                            lowest.min(kept[n])
                        };
                    }
                }
            }
            over[k] = stock[k] - highest;
            if over[k] > uncut_mm {
                flags[k] |= UNCUT_FLAG;
            }
            if checked {
                under[k] = lowest - stock[k];
                if under[k] > gouge_mm {
                    flags[k] |= GOUGE_FLAG;
                }
            }
        }
    }

    #[expect(clippy::cast_possible_truncation, reason = "grid indices fit a u32")]
    let places = places_of(&grid, &mut flags, UNCUT_FLAG, &over, |k| {
        design.asked_by((k % nx) as u32, (k / nx) as u32)
    });
    #[expect(clippy::cast_possible_truncation, reason = "grid indices fit a u32")]
    let gouges = if check_gouges {
        places_of(&grid, &mut flags, GOUGE_FLAG, &under, |k| {
            field.cut_by((k % nx) as u32, (k / nx) as u32)
        })
    } else {
        Vec::new()
    };
    Comparison {
        flags,
        places,
        gouges,
    }
}

/// The patches of touching cells flagged `flag`, corners included, as
/// places: each with the most `measure` is in it and the operation
/// `op_of` names for the cell where it is the most. A patch of fewer
/// than [`MIN_PLACE_CELLS`] cells is no place, and its cells lose the
/// flag. The places come by operation and then from the largest.
fn places_of(
    grid: &Grid,
    flags: &mut [u8],
    flag: u8,
    measure: &[f64],
    op_of: impl Fn(usize) -> Option<u16>,
) -> Vec<Place> {
    let (nx, ny) = (grid.nx() as usize, grid.ny() as usize);
    let mut places = Vec::new();
    let mut seen = vec![false; nx * ny];
    let mut stack = Vec::new();
    let mut patch = Vec::new();
    for start in 0..nx * ny {
        if flags[start] & flag == 0 || seen[start] {
            continue;
        }
        patch.clear();
        stack.push(start);
        seen[start] = true;
        while let Some(k) = stack.pop() {
            patch.push(k);
            let (i, j) = (k % nx, k / nx);
            for b in j.saturating_sub(1)..(j + 2).min(ny) {
                for a in i.saturating_sub(1)..(i + 2).min(nx) {
                    let n = b * nx + a;
                    if flags[n] & flag != 0 && !seen[n] {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a patch has at most 2²⁴ cells"
        )]
        let cells = patch.len() as u32;
        if cells < MIN_PLACE_CELLS {
            for &k in &patch {
                flags[k] &= !flag;
            }
            continue;
        }
        let cell_mm = grid.cell_mm();
        let (mut lo, mut hi) = ((usize::MAX, usize::MAX), (0, 0));
        let (mut height_mm, mut highest) = (0.0, start);
        for &k in &patch {
            let (i, j) = (k % nx, k / nx);
            lo = (lo.0.min(i), lo.1.min(j));
            hi = (hi.0.max(i), hi.1.max(j));
            if measure[k] > height_mm {
                height_mm = measure[k];
                highest = k;
            }
        }
        #[expect(clippy::cast_precision_loss, reason = "grid indices are far under 2³²")]
        let bounds = Rect {
            min: Point::new(lo.0 as f64 * cell_mm, lo.1 as f64 * cell_mm),
            max: Point::new((hi.0 + 1) as f64 * cell_mm, (hi.1 + 1) as f64 * cell_mm),
        };
        places.push(Place {
            op: op_of(highest),
            cells,
            area_mm2: f64::from(cells) * cell_mm * cell_mm,
            height_mm,
            bounds,
        });
    }
    places.sort_by(|a, b| {
        a.op.cmp(&b.op)
            .then(b.area_mm2.total_cmp(&a.area_mm2))
            .then(a.bounds.min.y.total_cmp(&b.bounds.min.y))
            .then(a.bounds.min.x.total_cmp(&b.bounds.min.x))
    });
    places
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
    use crate::cut::SimMove;
    use crate::cutter::Cutter;
    use crate::grid::{CellSpec, Grid};
    use dc_geometry::{Contour, HeightGrid, Point3, Polyline, Region, assert_approx_eq, nest};

    const TOP_MM: f64 = 12.0;

    fn grid(cell_mm: f64) -> Grid {
        Grid::of(60.0, 50.0, CellSpec::CellMm(cell_mm)).unwrap()
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<Region> {
        let contour = Contour::new(Polyline::rect(Point::new(x, y), w, h)).unwrap();
        nest(vec![contour]).unwrap().0
    }

    /// A square pocket `side` wide at (15, 10), `depth_mm` deep, cleared
    /// by level passes of an end mill of `radius_mm` and a pass round its
    /// wall: the stock it leaves.
    fn pocketed(grid: Grid, side: f64, depth_mm: f64, radius_mm: f64) -> Heightfield {
        let mut field = Heightfield::uncut(grid, TOP_MM).unwrap();
        let cutter = Cutter::Flat { radius_mm };
        let z = TOP_MM - depth_mm;
        let (x0, x1) = (15.0 + radius_mm, 15.0 + side - radius_mm);
        let (y0, y1) = (10.0 + radius_mm, 10.0 + side - radius_mm);
        let mut y = y0;
        loop {
            let pass = SimMove::cut(Point3::new(x0, y, z), Point3::new(x1, y, z), 1.0);
            field.cut(&pass, (0.0, 1.0), &cutter, 0);
            if y >= y1 {
                break;
            }
            y = (y + radius_mm).min(y1);
        }
        // The wall pass, round the inside.
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)];
        for pair in corners.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let wall = SimMove::cut(Point3::new(a.0, a.1, z), Point3::new(b.0, b.1, z), 1.0);
            field.cut(&wall, (0.0, 1.0), &cutter, 0);
        }
        field
    }

    /// Acceptance 147: a 30 mm square Pocket cut with a 6 mm end mill
    /// leaves the four corners its round bit cannot reach, each
    /// `(1 − π/4)·r²` in area less the cells along its two walls, which
    /// the neighbourhood keeps out; each stands the Pocket's full depth
    /// and names the Pocket.
    #[test]
    fn a_square_pocket_has_four_corners() {
        let (cell_mm, r) = (0.1, 3.0);
        let grid = grid(cell_mm);
        let field = pocketed(grid, 30.0, 6.0, r);
        let mut design = Design::uncut(grid, TOP_MM);
        design.lower_regions(&rect(15.0, 10.0, 30.0, 30.0), TOP_MM - 6.0, 4);
        let found = compare(&field, &design, UNCUT_MM, GOUGE_MM);
        assert_eq!(found.places.len(), 4, "{:?}", found.places);
        let corner_mm2 = (1.0 - std::f64::consts::FRAC_PI_4) * r * r;
        for place in &found.places {
            assert_eq!(place.op, Some(4));
            assert_approx_eq!(place.height_mm, 6.0, 1e-9);
            // The patch is the corner less a cell along each of its two
            // walls, each about 0.64 r long.
            assert!(
                place.area_mm2 < corner_mm2
                    && place.area_mm2 > corner_mm2 - 2.0 * r * cell_mm * 2.0,
                "a corner of {} mm², want about {corner_mm2}",
                place.area_mm2
            );
            assert!(place.bounds.max.x - place.bounds.min.x < r);
        }
        // The four are in the four corners.
        let corners: Vec<(bool, bool)> = found
            .places
            .iter()
            .map(|p| (p.bounds.min.x < 30.0, p.bounds.min.y < 25.0))
            .collect();
        for want in [(true, true), (true, false), (false, true), (false, false)] {
            assert!(corners.contains(&want), "{corners:?}");
        }
        let flagged = found.flags.iter().filter(|&&f| f == UNCUT_FLAG).count();
        let in_places: u32 = found.places.iter().map(|p| p.cells).sum();
        assert_eq!(flagged, in_places as usize);
    }

    /// The stock cut exactly as the design asks reports nothing, and so
    /// does stock cut deeper or wider than it asks: nothing there is
    /// asked to stay, so it is no gouge either.
    #[test]
    fn nothing_is_reported_where_no_shape_asks() {
        let grid = grid(0.25);
        let field = pocketed(grid, 30.0, 6.0, 3.0);
        // Nothing asked at all: the cut stock is below the uncut design.
        assert!(
            compare(&field, &Design::uncut(grid, TOP_MM), UNCUT_MM, GOUGE_MM)
                .places
                .is_empty()
        );
        // The uncut stock against itself.
        let uncut = Heightfield::uncut(grid, TOP_MM).unwrap();
        assert!(
            compare(&uncut, &Design::uncut(grid, TOP_MM), UNCUT_MM, GOUGE_MM)
                .places
                .is_empty()
        );
        // A shallower design than the cut.
        let mut shallow = Design::uncut(grid, TOP_MM);
        shallow.lower_regions(&rect(18.0, 13.0, 24.0, 24.0), TOP_MM - 2.0, 0);
        assert!(
            compare(&field, &shallow, UNCUT_MM, GOUGE_MM)
                .places
                .is_empty()
        );
    }

    /// The cell tolerance: a wall the stock has one cell further in than
    /// the design is not a place; two cells further in is.
    #[test]
    fn a_wall_one_cell_off_is_not_a_place() {
        let cell_mm = 0.5;
        let grid = grid(cell_mm);
        let mut design = Design::uncut(grid, TOP_MM);
        design.lower_regions(&rect(10.0, 10.0, 30.0, 20.0), 6.0, 0);
        let stock_with = |x0: f64| {
            let mut asked = Design::uncut(grid, TOP_MM);
            asked.lower_regions(&rect(x0, 10.0, 40.0 - x0, 20.0), 6.0, 0);
            // A field with the design's own heights: cut by one wide
            // pass a cell at a time.
            let mut field = Heightfield::uncut(grid, TOP_MM).unwrap();
            for j in 0..grid.ny() {
                for i in 0..grid.nx() {
                    if asked.z_mm(i, j).unwrap() < TOP_MM {
                        let c = grid.centre(i, j);
                        let dot = SimMove::cut(
                            Point3::new(c.x, c.y, 6.0),
                            Point3::new(c.x, c.y, 6.0),
                            0.0,
                        );
                        field.cut(&dot, (0.0, 1.0), &Cutter::Flat { radius_mm: 0.01 }, 0);
                    }
                }
            }
            field
        };
        assert!(
            compare(&stock_with(10.0), &design, UNCUT_MM, GOUGE_MM)
                .places
                .is_empty()
        );
        assert!(
            compare(&stock_with(10.0 + cell_mm), &design, UNCUT_MM, GOUGE_MM)
                .places
                .is_empty(),
            "a wall one cell in"
        );
        let two = compare(
            &stock_with(10.0 + 2.0 * cell_mm),
            &design,
            UNCUT_MM,
            GOUGE_MM,
        );
        assert_eq!(two.places.len(), 1, "a wall two cells in");
        // One column of cells, 20 mm long: the other is the tolerance's.
        assert_approx_eq!(
            two.places[0].area_mm2,
            20.0 * cell_mm,
            2.0 * cell_mm * cell_mm
        );
    }

    /// Ridges follow the threshold (acceptance 147): material 0.25 mm
    /// high is not reported at the 0.3 mm the app starts with, and is at
    /// 0.2 mm; a threshold out of range is held to it.
    #[test]
    fn ridges_follow_the_threshold() {
        let grid = grid(0.5);
        let mut design = Design::uncut(grid, TOP_MM);
        design.lower_regions(&rect(10.0, 10.0, 40.0, 30.0), 6.0, 0);
        // The whole floor left 0.25 mm high.
        let mut field = Heightfield::uncut(grid, TOP_MM).unwrap();
        let pass =
            |y: f64| SimMove::cut(Point3::new(10.0, y, 6.25), Point3::new(50.0, y, 6.25), 1.0);
        for k in 0..31 {
            field.cut(
                &pass(10.0 + f64::from(k)),
                (0.0, 1.0),
                &Cutter::Flat { radius_mm: 1.0 },
                0,
            );
        }
        assert!(
            compare(&field, &design, UNCUT_MM, GOUGE_MM)
                .places
                .is_empty()
        );
        let fussy = compare(&field, &design, 0.2, GOUGE_MM);
        assert_eq!(fussy.places.len(), 1);
        assert_approx_eq!(fussy.places[0].height_mm, 0.25, 1e-9);
        // Below the least threshold is the least: 0.25 mm is over 0.05.
        assert_eq!(compare(&field, &design, 0.0, GOUGE_MM).places.len(), 1);
        assert!(compare(&field, &design, 99.0, GOUGE_MM).places.is_empty());
        assert!(
            compare(&field, &design, f64::NAN, GOUGE_MM)
                .places
                .is_empty()
        );
    }

    /// A speck of fewer than four cells is not a place, and its flags go
    /// with it; places name their own operations and come by operation,
    /// then largest first.
    #[test]
    fn small_patches_are_dropped_and_places_name_their_operations() {
        let grid = grid(0.5);
        let mut design = Design::uncut(grid, TOP_MM);
        // Three shapes asked and never cut: a big one and a small one of
        // operation 2, a middling one of operation 1, and a speck.
        design.lower_regions(&rect(5.0, 5.0, 10.0, 10.0), 6.0, 2);
        design.lower_regions(&rect(30.0, 5.0, 4.0, 4.0), 6.0, 2);
        design.lower_regions(&rect(5.0, 30.0, 6.0, 6.0), 6.0, 1);
        design.lower_regions(&rect(40.0, 40.0, 2.5, 2.5), 6.0, 3);
        let uncut = Heightfield::uncut(grid, TOP_MM).unwrap();
        let found = compare(&uncut, &design, UNCUT_MM, GOUGE_MM);
        // Each shape less the ring of cells its edge's neighbourhood
        // keeps: the 2.5 mm speck is 5 × 5 cells, 3 × 3 after it, which
        // is nine and stays; shrink the grid's view of it instead.
        let ops: Vec<Option<u16>> = found.places.iter().map(|p| p.op).collect();
        assert_eq!(ops, [Some(1), Some(2), Some(2), Some(3)]);
        assert!(found.places[1].area_mm2 > found.places[2].area_mm2);
        for place in &found.places {
            assert_approx_eq!(place.height_mm, 6.0, 1e-9);
            assert!(place.cells >= MIN_PLACE_CELLS);
        }
        // A shape three cells wide is one cell after the tolerance: gone.
        let mut speck = Design::uncut(grid, TOP_MM);
        speck.lower_regions(&rect(20.0, 20.0, 1.5, 1.5), 6.0, 0);
        let none = compare(&uncut, &speck, UNCUT_MM, GOUGE_MM);
        assert!(none.places.is_empty());
        assert!(none.flags.iter().all(|&f| f == 0));
        // A design on another grid compares with nothing.
        let other = Design::uncut(Grid::of(60.0, 50.0, CellSpec::CellMm(1.0)).unwrap(), TOP_MM);
        assert_eq!(
            compare(&uncut, &other, UNCUT_MM, GOUGE_MM),
            Comparison::default()
        );
    }

    /// Lowers to `z_mm`, as run `run`, every cell of `field` whose
    /// centre `cut_here` holds: a cut with no shape of its own, so a
    /// test places a wall on the cell it means.
    fn lower_cells(field: &mut Heightfield, z_mm: f64, run: u16, cut_here: impl Fn(Point) -> bool) {
        let grid = *field.grid();
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                let c = grid.centre(i, j);
                if cut_here(c) {
                    let dot = SimMove::cut(
                        Point3::new(c.x, c.y, z_mm),
                        Point3::new(c.x, c.y, z_mm),
                        0.0,
                    );
                    field.cut(&dot, (0.0, 1.0), &Cutter::Flat { radius_mm: 0.01 }, run);
                }
            }
        }
    }

    /// Heights over the board in the simulation's own cells: `z_at` of
    /// each cell's centre, and no surface where it gives none.
    fn heights(grid: Grid, z_at: impl Fn(Point) -> Option<f64>) -> HeightGrid {
        let area = Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(grid.width_mm(), grid.height_mm()),
        };
        HeightGrid::from_fn(area, grid.cell_mm(), |cell| {
            z_at(Point::new(
                f64::midpoint(cell.min.x, cell.max.x),
                f64::midpoint(cell.min.y, cell.max.y),
            ))
        })
        .unwrap()
    }

    /// Acceptance 192, the cell tolerance: a vertical wall the stock has
    /// one cell out of place is not a gouge, at a step in what is kept
    /// and at its edge; two cells out of place is one, a column of cells
    /// wide.
    #[test]
    fn a_wall_one_cell_off_is_not_a_gouge() {
        let cell_mm = 0.5;
        let grid = grid(cell_mm);
        // A model from X = 10 to 40 and Y = 10 to 30: at the top up to
        // X = 30, and a step down to 6 mm beyond.
        let on_model = |p: Point| p.x > 10.0 && p.x < 40.0 && p.y > 10.0 && p.y < 30.0;
        let mut design = Design::uncut(grid, TOP_MM);
        design.keep(
            &heights(grid, |p| {
                on_model(p).then_some(if p.x < 30.0 { TOP_MM } else { 6.0 })
            }),
            0,
        );
        // The stock cut to the low side from `wall_x` on, and to the
        // bottom of the model's own height outside it up to `edge_x`.
        let stock_with = |wall_x: f64, edge_x: f64| {
            let mut field = Heightfield::uncut(grid, TOP_MM).unwrap();
            lower_cells(&mut field, 6.0, 0, |p| {
                p.x > wall_x && p.y > 10.0 && p.y < 30.0
            });
            lower_cells(&mut field, 2.0, 1, |p| p.x < edge_x);
            field
        };
        let found = |wall_x: f64, edge_x: f64| {
            compare(&stock_with(wall_x, edge_x), &design, UNCUT_MM, GOUGE_MM)
        };
        assert!(found(30.0, 10.0).gouges.is_empty(), "cut as the model is");
        let one = found(30.0 - cell_mm, 10.0 + cell_mm);
        assert!(one.gouges.is_empty(), "walls one cell in: {:?}", one.gouges);
        assert!(one.flags.iter().all(|&f| f & GOUGE_FLAG == 0));
        // The step two cells in: one column of cells, 20 mm long less
        // the cell at each end that the model's edge excuses.
        let step = found(30.0 - 2.0 * cell_mm, 10.0);
        assert_eq!(step.gouges.len(), 1, "{:?}", step.gouges);
        assert_approx_eq!(step.gouges[0].area_mm2, 19.0 * cell_mm, 1e-9);
        assert_approx_eq!(step.gouges[0].height_mm, TOP_MM - 6.0, 1e-9);
        assert_eq!(step.gouges[0].op, Some(0));
        assert_approx_eq!(step.gouges[0].bounds.min.x, 29.0, 1e-9);
        assert_approx_eq!(step.gouges[0].bounds.max.x, 29.5, 1e-9);
        // The edge two cells in: a column there, by the run that cut it.
        let edge = found(30.0, 10.0 + 2.0 * cell_mm);
        assert_eq!(edge.gouges.len(), 1, "{:?}", edge.gouges);
        assert_approx_eq!(edge.gouges[0].area_mm2, 19.0 * cell_mm, 1e-9);
        assert_approx_eq!(edge.gouges[0].height_mm, TOP_MM - 2.0, 1e-9);
        assert_eq!(edge.gouges[0].op, Some(1));
        let flagged = edge.flags.iter().filter(|&&f| f & GOUGE_FLAG != 0).count();
        assert_eq!(flagged, edge.gouges[0].cells as usize);
        // Nothing here is uncut material: nothing was asked to be cut.
        assert!(edge.places.is_empty() && step.places.is_empty());
    }

    /// Acceptance 192: a Pocket cut across a model is a gouge over where
    /// the two overlap, as deep as the Pocket goes under the model
    /// there, by the run that cut it; a run that cuts down to the model
    /// and no further is none, and nor is anything cut where nothing is
    /// kept. The Pocket's own corners are still its uncut material.
    #[test]
    fn a_pocket_across_a_model_is_a_gouge_by_that_pocket() {
        let cell_mm = 0.25;
        let grid = grid(cell_mm);
        // A model 8 mm high from (20, 5) to (50, 45).
        let on_model = |p: Point| p.x > 20.0 && p.x < 50.0 && p.y > 5.0 && p.y < 45.0;
        let mut design = Design::uncut(grid, TOP_MM);
        design.keep(&heights(grid, |p| on_model(p).then_some(8.0)), 0);
        // Run 1 faces the model's top, exactly. Run 3 is a Pocket 30 mm
        // square at (15, 10), 7 mm deep, to 5 mm: 3 mm under the model.
        design.lower_regions(&rect(15.0, 10.0, 30.0, 30.0), TOP_MM - 7.0, 4);
        let mut field = Heightfield::uncut(grid, TOP_MM).unwrap();
        lower_cells(&mut field, 8.0, 1, on_model);
        let pocket = pocketed(grid, 30.0, 7.0, 3.0);
        lower_cells(&mut field, TOP_MM - 7.0, 3, |p| {
            let (i, j) = grid.cell_at(p).unwrap();
            pocket.z_mm(i, j).unwrap() < TOP_MM
        });
        let found = compare(&field, &design, UNCUT_MM, GOUGE_MM);
        let [gouge] = &found.gouges[..] else {
            panic!("{:?}", found.gouges);
        };
        assert_eq!(gouge.op, Some(3), "the Pocket's run");
        assert_approx_eq!(gouge.height_mm, 3.0, 1e-9);
        // Where they overlap: X from 20 to 45, Y from 10 to 40, less the
        // cell along the model's edge and the two round corners.
        let overlap_mm2 = 25.0 * 30.0;
        let corner_mm2 = (1.0 - std::f64::consts::FRAC_PI_4) * 9.0;
        assert_approx_eq!(
            gouge.area_mm2,
            overlap_mm2 - 2.0 * corner_mm2 - 30.0 * cell_mm,
            // The rim of the two corners, in cells.
            2.0 * 3.0 * 2.0 * cell_mm
        );
        assert_approx_eq!(gouge.bounds.min.x, 20.0 + cell_mm, 1e-9);
        assert_approx_eq!(gouge.bounds.max.x, 45.0, 1e-9);
        assert_approx_eq!(gouge.bounds.min.y, 10.0, 1e-9);
        assert_approx_eq!(gouge.bounds.max.y, 40.0, 1e-9);
        let flagged = found.flags.iter().filter(|&&f| f & GOUGE_FLAG != 0).count();
        assert_eq!(flagged, gouge.cells as usize);
        // Its four corners are uncut as they were, and are the design's
        // operation's.
        assert_eq!(found.places.len(), 4);
        assert!(found.places.iter().all(|p| p.op == Some(4)));
        // With no model kept the same stock has no gouge, and the same
        // uncut material, flag for flag but for the gouge's bit.
        let mut plain = Design::uncut(grid, TOP_MM);
        plain.lower_regions(&rect(15.0, 10.0, 30.0, 30.0), TOP_MM - 7.0, 4);
        let before = compare(&field, &plain, UNCUT_MM, GOUGE_MM);
        assert!(before.gouges.is_empty());
        assert_eq!(before.places, found.places);
        let without_gouges: Vec<u8> = found.flags.iter().map(|f| f & !GOUGE_FLAG).collect();
        assert_eq!(before.flags, without_gouges);
    }

    /// Gouges follow the threshold (capability 152): 0.08 mm under the
    /// model is not reported at the 0.1 mm the app starts with, and is
    /// at 0.05 mm; a threshold out of range is held to it, and the
    /// threshold for uncut material changes nothing here.
    #[test]
    fn gouges_follow_the_threshold() {
        let grid = grid(0.5);
        let mut design = Design::uncut(grid, TOP_MM);
        design.keep(&heights(grid, |_| Some(8.0)), 0);
        let mut field = Heightfield::uncut(grid, TOP_MM).unwrap();
        lower_cells(&mut field, 8.0, 0, |_| true);
        lower_cells(&mut field, 7.92, 1, |p| {
            p.x > 10.0 && p.x < 30.0 && p.y > 10.0 && p.y < 20.0
        });
        assert!(
            compare(&field, &design, UNCUT_MM, GOUGE_MM)
                .gouges
                .is_empty()
        );
        let fussy = compare(&field, &design, UNCUT_MM, 0.05);
        assert_eq!(fussy.gouges.len(), 1);
        assert_approx_eq!(fussy.gouges[0].height_mm, 0.08, 1e-9);
        assert_approx_eq!(fussy.gouges[0].area_mm2, 200.0, 1e-9);
        assert_eq!(fussy.gouges[0].op, Some(1));
        assert_eq!(compare(&field, &design, 5.0, 0.05), fussy);
        // Below the least threshold is the least: 0.08 mm is over 0.02.
        assert_eq!(compare(&field, &design, UNCUT_MM, 0.0).gouges.len(), 1);
        assert!(compare(&field, &design, UNCUT_MM, 99.0).gouges.is_empty());
        assert!(
            compare(&field, &design, UNCUT_MM, f64::NAN)
                .gouges
                .is_empty()
        );
        // 3 mm under: found at the most the threshold may be, 2 mm.
        lower_cells(&mut field, 5.0, 2, |p| {
            p.x > 40.0 && p.x < 50.0 && p.y > 30.0
        });
        let deep = compare(&field, &design, UNCUT_MM, 99.0);
        assert_eq!(deep.gouges.len(), 1);
        assert_eq!(deep.gouges[0].op, Some(2));
        // By run, then from the largest.
        let both = compare(&field, &design, UNCUT_MM, 0.05);
        let runs: Vec<Option<u16>> = both.gouges.iter().map(|p| p.op).collect();
        assert_eq!(runs, [Some(1), Some(2)]);
    }
}
