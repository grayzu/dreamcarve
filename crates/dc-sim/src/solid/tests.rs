// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The stock from both faces (`docs/specs/phase-7/two-sided-design.md`,
//! "Test plan → The stock from both faces (slice 31)"): where it is
//! open, which cell is under which, what is one piece, and that a
//! volume is counted once.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]

use super::*;
use crate::build::{Outcome, SimRun, build};
use crate::cut::SimMove;
use crate::cutter::{Cutter, CutterShape};
use crate::facts::facts;
use crate::grid::CellSpec;
use dc_geometry::{Point3, assert_approx_eq};
use dc_project::{Flip, Sides, Stock};

const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];

fn turn_of(width_mm: f64, height_mm: f64, thickness_mm: f64, flip: Flip) -> Turn {
    Turn::of_stock(&Stock {
        width_mm,
        height_mm,
        thickness_mm: Some(thickness_mm),
        sides: Sides::Two { flip },
    })
    .unwrap()
}

/// Uncut stock `width_mm` × `height_mm` × `thickness_mm` in cells of
/// `cell_mm`.
fn uncut(width_mm: f64, height_mm: f64, thickness_mm: f64, cell_mm: f64) -> Heightfield {
    let grid = Grid::of(width_mm, height_mm, CellSpec::CellMm(cell_mm)).unwrap();
    Heightfield::uncut(grid, thickness_mm).unwrap()
}

/// Lowers cell `(i, j)` of `field` to `z_mm`.
fn lower(field: &mut Heightfield, i: u32, j: u32, z_mm: f64) {
    let index = field.grid().index(i, j).unwrap();
    field.lower(index, z_mm, 0);
}

/// The mirror written out here by hand and nowhere taken from the
/// engine: left to right `(x, y) → (W − x, y)`, front to back `(x, y) →
/// (x, H − y)`.
fn by_hand(flip: Flip, width_mm: f64, height_mm: f64, p: Point) -> Point {
    match flip {
        Flip::LeftToRight => Point::new(width_mm - p.x, p.y),
        Flip::FrontToBack => Point::new(p.x, height_mm - p.y),
    }
}

/// On a board that is a whole number of cells, the cell under `(i, j)`
/// is the mirrored one, by hand: `(nx − 1 − i, j)` left to right, `(i,
/// ny − 1 − j)` front to back. It is its own inverse, and every cell
/// has one cell under it and is under one.
#[test]
fn under_is_the_mirrored_cell() {
    for flip in FLIPS {
        let (top, bottom) = (uncut(8.0, 6.0, 10.0, 1.0), uncut(8.0, 6.0, 10.0, 1.0));
        let solid = Solid::new(&top, &bottom, &turn_of(8.0, 6.0, 10.0, flip)).unwrap();
        let mut met = std::collections::BTreeSet::new();
        for j in 0..6 {
            for i in 0..8 {
                let want = match flip {
                    Flip::LeftToRight => (7 - i, j),
                    Flip::FrontToBack => (i, 5 - j),
                };
                assert_eq!(solid.under(i, j), Some(want), "{flip:?}: {i}, {j}");
                assert_eq!(solid.under(want.0, want.1), Some((i, j)), "{flip:?}");
                assert!(met.insert(want), "{flip:?}: {want:?} is under two cells");
            }
        }
        assert_eq!(solid.under(8, 0), None, "{flip:?}");
        assert_eq!(solid.under(0, 6), None, "{flip:?}");
    }
}

/// On a board that is not a whole number of cells the two faces' cells
/// are out of step by part of a cell (design, open question 12). The
/// cell under a cell still holds the mirror image of its centre, so a
/// place of the stock and the cell said to be under it are never more
/// than a cell apart; a cell whose centre is off the board has nothing
/// under it; and no bottom cell is under two top cells.
#[test]
fn under_is_within_a_cell_on_a_board_of_part_cells() {
    for flip in FLIPS {
        for (width_mm, height_mm) in [(7.3, 5.6), (7.8, 5.2), (7.5, 5.5)] {
            let (top, bottom) = (
                uncut(width_mm, height_mm, 10.0, 1.0),
                uncut(width_mm, height_mm, 10.0, 1.0),
            );
            let solid = Solid::new(&top, &bottom, &turn_of(width_mm, height_mm, 10.0, flip));
            let solid = solid.unwrap();
            let grid = *top.grid();
            let what = format!("{flip:?}, {width_mm} × {height_mm}");
            let mut met = std::collections::BTreeSet::new();
            for j in 0..grid.ny() {
                for i in 0..grid.nx() {
                    let centre = grid.centre(i, j);
                    let Some((bi, bj)) = solid.under(i, j) else {
                        assert!(!grid.on_board(i, j), "{what}: {i}, {j} is on the board");
                        continue;
                    };
                    assert!(met.insert((bi, bj)), "{what}: {bi}, {bj} under two cells");
                    let mirrored = by_hand(flip, width_mm, height_mm, centre);
                    let under = grid.centre(bi, bj);
                    assert!(
                        (under.x - mirrored.x).abs() <= 0.5 + 1e-9
                            && (under.y - mirrored.y).abs() <= 0.5 + 1e-9,
                        "{what}: {i}, {j} has {under:?} under it, not {mirrored:?}"
                    );
                }
            }
        }
    }
}

/// A cell is open where the two faces' cuts leave less than `OPEN_MM`
/// between them, whether they stop short of each other by a hair, meet,
/// or pass each other; a cell with more left has its span, in project
/// Z. The facts count each: the open area, and the thinnest web that is
/// not open.
#[test]
fn a_cell_is_open_where_the_faces_meet() {
    for flip in FLIPS {
        let (mut top, mut bottom) = (uncut(8.0, 6.0, 10.0, 1.0), uncut(8.0, 6.0, 10.0, 1.0));
        let turn = turn_of(8.0, 6.0, 10.0, flip);
        // The top cut to project Z `top_z`, the bottom up to project Z
        // `under_z`, at four cells of row 2 and one cell cut from the
        // top alone.
        let cases = [
            (1_u32, 6.0, 4.0, Some((6.0, 4.0))), // a web of 2 mm
            (2, 5.0, 5.0, None),                 // they meet
            (3, 3.0, 7.0, None),                 // they pass each other
            (4, 5.0, 4.995, None),               // 0.005 mm: under OPEN_MM
            (5, 5.0, 4.5, Some((5.0, 4.5))),     // a web of 0.5 mm
        ];
        let under_of = |i: u32| {
            let uncut = uncut(8.0, 6.0, 10.0, 1.0);
            Solid::new(&uncut, &uncut, &turn).unwrap().under(i, 2)
        };
        for (i, top_z, under_z, _) in cases {
            lower(&mut top, i, 2, top_z);
            let (bi, bj) = under_of(i).unwrap();
            // The bottom's own height is from the bed it lies on.
            lower(&mut bottom, bi, bj, 10.0 - under_z);
        }
        lower(&mut top, 6, 4, 0.0);
        let solid = Solid::new(&top, &bottom, &turn).unwrap();
        for (i, _, _, want) in cases {
            assert_eq!(solid.is_open(i, 2), want.is_none(), "{flip:?}: cell {i}");
            match (solid.span_mm(i, 2), want) {
                (Some((top_mm, under_mm)), Some((want_top, want_under))) => {
                    assert_approx_eq!(top_mm, want_top, 1e-12);
                    assert_approx_eq!(under_mm, want_under, 1e-12);
                }
                (None, None) => {}
                (got, want) => panic!("{flip:?}: cell {i}: {got:?}, not {want:?}"),
            }
        }
        // Cut through from the top alone is open too.
        assert!(solid.is_open(6, 4) && solid.span_mm(6, 4).is_none());
        // Uncut: the whole thickness.
        assert_eq!(solid.span_mm(0, 0), Some((10.0, 0.0)));
        assert!(!solid.is_open(0, 0));
        // A cell the grid does not have is neither.
        assert!(!solid.is_open(8, 0) && solid.span_mm(8, 0).is_none());

        let found = solid.facts();
        assert_approx_eq!(found.open_mm2, 4.0, 1e-12);
        assert_approx_eq!(found.thinnest_mm, 0.5, 1e-12);
        // Removed: 10 − 2 and 10 − 0.5 where a web stands, the whole 10
        // at each of the four open cells, however far the cuts pass.
        assert_approx_eq!(found.removed_mm3, 8.0 + 9.5 + 4.0 * 10.0, 1e-9);
    }
}

/// The volume removed is counted once (the module's invariant): it is
/// the two faces' own volumes less what both removed, never more than
/// the stock, and no more for cuts that pass each other than for cuts
/// that just meet.
#[test]
fn the_volume_where_the_faces_pass_each_other_is_counted_once() {
    let turn = turn_of(8.0, 6.0, 10.0, Flip::LeftToRight);
    let removed = |top_depth_mm: f64, bottom_depth_mm: f64| {
        let (mut top, mut bottom) = (uncut(8.0, 6.0, 10.0, 1.0), uncut(8.0, 6.0, 10.0, 1.0));
        for j in 0..6 {
            for i in 0..8 {
                lower(&mut top, i, j, 10.0 - top_depth_mm);
                lower(&mut bottom, i, j, 10.0 - bottom_depth_mm);
            }
        }
        let own = facts(&top, &[]).removed_mm3 + facts(&bottom, &[]).removed_mm3;
        (Solid::new(&top, &bottom, &turn).unwrap().facts(), own)
    };
    // They do not meet: the sum of the two.
    let (found, own) = removed(3.0, 4.0);
    assert_approx_eq!(found.removed_mm3, 48.0 * 7.0, 1e-9);
    assert_approx_eq!(found.removed_mm3, own, 1e-9);
    assert_approx_eq!(found.thinnest_mm, 3.0, 1e-12);
    assert_approx_eq!(found.open_mm2, 0.0, 0.0);
    // They pass each other by 4 mm: the whole stock, once; the faces'
    // own figures together say 14 mm of a 10 mm board.
    let (found, own) = removed(7.0, 7.0);
    assert_approx_eq!(found.removed_mm3, 48.0 * 10.0, 1e-9);
    assert_approx_eq!(own, 48.0 * 14.0, 1e-9);
    assert_approx_eq!(found.open_mm2, 48.0, 1e-12);
    assert_approx_eq!(found.thinnest_mm, 0.0, 0.0);
    // Each through the whole board: still the stock, once.
    let (found, _) = removed(10.0, 10.0);
    assert_approx_eq!(found.removed_mm3, 48.0 * 10.0, 1e-9);
}

/// With the bottom face uncut the solid is the top face's field,
/// exactly: every span is the field's height down to the bed, a cell is
/// open where the field is cut through, and the volume removed is the
/// field's own figure to the bit.
#[test]
fn a_solid_cut_from_the_top_alone_is_the_heightfield() {
    let grid = Grid::of(40.0, 30.0, CellSpec::CellMm(0.25)).unwrap();
    // A ball's groove, and a flat cutter through the board: its cells
    // are at the bed exactly, so none is a hair above it.
    let run = |cutter: Cutter, z_mm: f64, y: f64| SimRun {
        cutter: CutterShape {
            cutter,
            plain: false,
        },
        moves: vec![SimMove::cut(
            Point3::new(8.0, y, z_mm),
            Point3::new(31.0, y + 3.0, z_mm),
            1.0,
        )],
    };
    let runs = [
        run(Cutter::Ball { radius_mm: 3.0 }, 7.3, 9.0),
        run(Cutter::Flat { radius_mm: 2.0 }, -0.4, 19.0),
    ];
    let stock = Heightfield::uncut(grid, 12.0).unwrap();
    let Outcome::Finished(top) = build(stock, &runs, 0, &mut |_, _| {}, &mut |_| true).unwrap()
    else {
        panic!("not told to stop");
    };
    let bottom = Heightfield::uncut(grid, 12.0).unwrap();
    for flip in FLIPS {
        let solid = Solid::new(&top, &bottom, &turn_of(40.0, 30.0, 12.0, flip)).unwrap();
        let (mut cut, mut through) = (0, 0);
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                let z_mm = top.z_mm(i, j).unwrap();
                if z_mm < OPEN_MM {
                    assert!(solid.is_open(i, j) && solid.span_mm(i, j).is_none());
                    through += 1;
                } else {
                    // Bit for bit: the field's height, down to the bed.
                    assert_eq!(solid.span_mm(i, j), Some((z_mm, 0.0)), "{i}, {j}");
                    cut += usize::from(z_mm < 12.0);
                }
            }
        }
        assert!(cut > 1000 && through > 100, "{cut}, {through}");
        let (own, found) = (facts(&top, &runs), solid.facts());
        assert_eq!(found.removed_mm3.to_bits(), own.removed_mm3.to_bits());
        assert_approx_eq!(found.open_mm2, own.through_mm2, 0.0);
        assert_eq!(solid.pieces().len(), 1, "{flip:?}");
    }
}

/// Cells are of one piece when they share an edge and some height:
/// cells that touch at a corner are two pieces, and so are a cell left
/// at the top and its neighbour left at the bottom. The pieces come
/// largest first, each with its box.
#[test]
fn pieces_are_joined_edge_to_edge() {
    let turn = turn_of(8.0, 6.0, 10.0, Flip::LeftToRight);
    let bottom = uncut(8.0, 6.0, 10.0, 1.0);
    // Uncut: one piece, the whole board.
    let top = uncut(8.0, 6.0, 10.0, 1.0);
    let whole = Solid::new(&top, &bottom, &turn).unwrap().pieces();
    assert_eq!(
        whole,
        [Piece {
            cells: 48,
            bounds: CellRect {
                i0: 0,
                i1: 8,
                j0: 0,
                j1: 6
            }
        }]
    );

    // Everything cut through but an L of four cells, a cell that
    // touches it at a corner only, and a far pair.
    let standing = [(1, 1), (2, 1), (3, 1), (3, 2), (4, 3), (6, 5), (7, 5)];
    let mut top = uncut(8.0, 6.0, 10.0, 1.0);
    for j in 0..6 {
        for i in 0..8 {
            if !standing.contains(&(i, j)) {
                lower(&mut top, i, j, 0.0);
            }
        }
    }
    let pieces = Solid::new(&top, &bottom, &turn).unwrap().pieces();
    let rect = |i0, i1, j0, j1| CellRect { i0, i1, j0, j1 };
    assert_eq!(
        pieces,
        [
            Piece {
                cells: 4,
                bounds: rect(1, 4, 1, 3)
            },
            Piece {
                cells: 2,
                bounds: rect(6, 8, 5, 6)
            },
            Piece {
                cells: 1,
                bounds: rect(4, 5, 3, 4)
            },
        ]
    );

    // A cell left as a skin at the top beside one left as a skin at the
    // bottom: side by side, and not joined. Raise the lower one's top
    // into the other's span and they are one piece.
    let (mut top, mut bottom) = (uncut(8.0, 6.0, 10.0, 1.0), uncut(8.0, 6.0, 10.0, 1.0));
    let solid_of = |top: &Heightfield, bottom: &Heightfield| {
        Solid::new(top, bottom, &turn)
            .unwrap()
            .pieces()
            .iter()
            .map(|piece| piece.cells)
            .collect::<Vec<u32>>()
    };
    for j in 0..6 {
        for i in 0..8 {
            lower(&mut top, i, j, 0.0);
        }
    }
    let mut top_skin = uncut(8.0, 6.0, 10.0, 1.0);
    for j in 0..6 {
        for i in 0..8 {
            if (i, j) != (2, 2) {
                // Everything but (2, 2) is cut through from the top,
                // but for (3, 2), cut to 2 mm above the bed.
                lower(
                    &mut top_skin,
                    i,
                    j,
                    if (i, j) == (3, 2) { 2.0 } else { 0.0 },
                );
            }
        }
    }
    // (2, 2) keeps its top and is cut from below up to 8 mm: a skin
    // from 8 to 10. (3, 2) stands from the bed to 2.
    let (bi, bj) = Solid::new(&top_skin, &bottom, &turn)
        .unwrap()
        .under(2, 2)
        .unwrap();
    lower(&mut bottom, bi, bj, 2.0);
    assert_eq!(solid_of(&top_skin, &bottom), [1, 1]);
    // The same two cells with (3, 2) left up to 9 mm share a millimetre.
    let mut joined = uncut(8.0, 6.0, 10.0, 1.0);
    for j in 0..6 {
        for i in 0..8 {
            if (i, j) != (2, 2) {
                lower(&mut joined, i, j, if (i, j) == (3, 2) { 9.0 } else { 0.0 });
            }
        }
    }
    assert_eq!(solid_of(&joined, &bottom), [2]);
    assert!(solid_of(&top, &bottom).is_empty(), "nothing is left");
}

/// Two fields that are not the faces of one stock, and a turn of
/// another stock, are refused.
#[test]
fn faces_of_different_stocks_are_refused() {
    let top = uncut(8.0, 6.0, 10.0, 1.0);
    let turn = turn_of(8.0, 6.0, 10.0, Flip::LeftToRight);
    assert!(Solid::new(&top, &top, &turn).is_ok());
    for other in [
        uncut(8.0, 6.0, 10.0, 0.5),
        uncut(8.0, 7.0, 10.0, 1.0),
        uncut(8.0, 6.0, 9.0, 1.0),
    ] {
        assert_eq!(
            Solid::new(&top, &other, &turn).err(),
            Some(SimError::FacesDiffer)
        );
        assert_eq!(
            Solid::new(&other, &top, &turn).err(),
            Some(SimError::FacesDiffer)
        );
    }
    for flip in FLIPS {
        for other in [
            turn_of(9.0, 6.0, 10.0, flip),
            turn_of(8.0, 7.0, 10.0, flip),
            turn_of(8.0, 6.0, 11.0, flip),
        ] {
            let refused = Solid::new(&top, &top, &other).err();
            // A turn says only the size of the side its flip line
            // crosses: the other side's is the grid's own.
            let told = match flip {
                Flip::LeftToRight => other != turn_of(8.0, 7.0, 10.0, flip),
                Flip::FrontToBack => other != turn_of(9.0, 6.0, 10.0, flip),
            };
            assert_eq!(refused.is_some(), told, "{flip:?}: {other:?}");
        }
    }
}
