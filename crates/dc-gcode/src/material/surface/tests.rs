// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! S37's areas of one rest level, from its tool centers: two centers'
//! regions nearer each other than twice [`S37_MARGIN_MM`], as a level's
//! tool-center inset leaves either side of a pinch.

use super::*;
use dc_geometry::{Contour, Polyline};

/// A rectangle from `(x0, y0)`, `w` × `h` mm, as one region.
fn rect(x0: f64, y0: f64, w: f64, h: f64) -> Region {
    let contour = Contour::new(Polyline::rect(Point::new(x0, y0), w, h)).unwrap();
    nest(vec![contour]).unwrap().0.remove(0)
}

/// Whether a straight move from `a` to `b` is held by `level`, as
/// [`Rough::check_rest`] holds a move at a level.
fn holds(level: &Level, a: (f64, f64), b: (f64, f64)) -> bool {
    let path = Segment {
        start: Point::new(a.0, a.1),
        end: Point::new(b.0, b.1),
        bulge: 0.0,
    };
    in_regions(&level.areas, path, S37_WALL_MM, None, &mut None)
}

/// The two centers: `A` 10 mm square from the origin, and `B` 0.03 mm
/// to its right, 10 wide and 20 tall: their grown areas overlap.
fn pinched() -> Level {
    rest_level(RestCentres {
        z_mm: 11.65,
        centres: vec![rect(0.0, 0.0, 10.0, 10.0), rect(10.03, 0.0, 10.0, 20.0)],
    })
}

/// A move along `B`'s edge that starts beside `A`, in `A`'s grown
/// area too, and runs past `A`'s top is in `B`'s tool centers the whole
/// way, and is held. It was refused: the check took the first grown
/// area holding the move's start, `A`'s, and the move left it (the
/// dense shore at Leave across 0, 2026-12-12, two regions 0.0375 mm
/// apart).
#[test]
fn s37_holds_a_move_along_one_center_beside_another_grown_into_it() {
    let level = pinched();
    assert!(holds(&level, (10.03, 5.0), (10.03, 15.0)));
    assert!(holds(&level, (10.03, 15.0), (10.03, 5.0)));
}

/// Sabotage: a move that leaves the centers by more than the margin is
/// still refused, out of `A`'s top, out of `B`'s, and across the top
/// of the stock `A` does not reach.
#[test]
fn s37_still_refuses_a_move_out_of_the_pinched_centers() {
    let level = pinched();
    assert!(!holds(&level, (5.0, 5.0), (5.0, 10.5)));
    assert!(!holds(&level, (15.0, 15.0), (15.0, 20.2)));
    assert!(!holds(&level, (5.0, 9.9), (5.0, 10.2)));
    assert!(!holds(&level, (2.0, 11.0), (15.0, 11.0)));
}
