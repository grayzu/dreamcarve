// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Terraces (slice 40; acceptance 211's exactness on hand-made stacks;
//! the pond's are `dc_import`'s `tests/contour_heights.rs`).

use super::*;

fn square(x: f64, y: f64, side: f64) -> Vec<Region> {
    let polyline = Polyline::new(
        vec![
            Vertex::line(x, y),
            Vertex::line(x + side, y),
            Vertex::line(x + side, y + side),
            Vertex::line(x, y + side),
        ],
        true,
    );
    resolve_fill(&[polyline], FillRule::NonZero, TERRACE_TOLERANCE_MM)
}

fn page() -> Rect {
    Rect {
        min: Point::new(0.0, 0.0),
        max: Point::new(100.0, 100.0),
    }
}

/// Three nested squares: 80, 40 and 10 mm, about (50, 50).
fn nested() -> Vec<Vec<Region>> {
    vec![
        square(10.0, 10.0, 80.0),
        square(30.0, 30.0, 40.0),
        square(45.0, 45.0, 10.0),
    ]
}

fn terraces_of(stack: &[Vec<Region>], margin_mm: f64, beyond: f64) -> (Parts, Terraces) {
    let parts = visible_parts(&Stack {
        page: page(),
        regions: stack,
        margin_mm,
    });
    let mut flat: Vec<(Vec<Region>, f64)> = parts
        .visible
        .iter()
        .enumerate()
        .map(|(k, v)| (v.clone(), (k + 1) as f64))
        .collect();
    flat.push((parts.band.clone(), 0.5));
    let terraces = Terraces::new(&flat, &parts.footprint, beyond).unwrap();
    (parts, terraces)
}

/// The closed form for [`nested`]: 3, 2, 1 in the squares, else `beyond`.
fn oracle(p: Point, beyond: f64) -> f64 {
    let inside = |lo: f64, side: f64| p.x > lo && p.x < lo + side && p.y > lo && p.y < lo + side;
    if inside(45.0, 10.0) {
        3.0
    } else if inside(30.0, 40.0) {
        2.0
    } else if inside(10.0, 80.0) {
        1.0
    } else {
        beyond
    }
}

/// A deterministic stream of numbers in [0, 1).
fn units(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 11) as f64 / (1_u64 << 53) as f64
    }
}

fn distance_to_edges(p: Point) -> f64 {
    [(10.0, 80.0), (30.0, 40.0), (45.0, 10.0)]
        .iter()
        .map(|&(lo, side)| {
            let hi = lo + side;
            let dx = if p.x < lo {
                lo - p.x
            } else if p.x > hi {
                p.x - hi
            } else {
                0.0
            };
            let dy = if p.y < lo {
                lo - p.y
            } else if p.y > hi {
                p.y - hi
            } else {
                0.0
            };
            if dx > 0.0 || dy > 0.0 {
                dx.hypot(dy)
            } else {
                (p.x - lo).min(hi - p.x).min(p.y - lo).min(hi - p.y)
            }
        })
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn a_point_is_the_topmost_regions_height() {
    let (_, terraces) = terraces_of(&nested(), 0.0, -1.0);
    let mut next = units(1);
    let mut asked = 0;
    while asked < 10_000 {
        let p = Point::new(next() * 120.0 - 10.0, next() * 120.0 - 10.0);
        if distance_to_edges(p) < 0.01 {
            continue;
        }
        asked += 1;
        assert_eq!(terraces.height_at(p), oracle(p, -1.0), "{p:?}");
    }
}

#[test]
fn a_drawn_line_takes_the_higher_side() {
    let (_, terraces) = terraces_of(&nested(), 0.0, -1.0);
    assert_eq!(terraces.height_at(Point::new(30.0, 50.0)), 2.0);
    assert_eq!(terraces.height_at(Point::new(50.0, 55.0)), 3.0);
    assert_eq!(terraces.height_at(Point::new(10.0, 10.0)), 1.0);
}

#[test]
fn highest_over_a_cell_is_exact() {
    let (_, terraces) = terraces_of(&nested(), 0.0, -1.0);
    let mut next = units(2);
    for _ in 0..10_000 {
        let size = 0.04 + next() * 1.96;
        let min = Point::new(next() * 110.0 - 5.0, next() * 110.0 - 5.0);
        let cell = Rect {
            min,
            max: Point::new(min.x + size, min.y + size),
        };
        let got = terraces.highest_over(cell);
        // The oracle: the highest band the cell reaches into, by its
        // overlap with each square.
        let reaches = |lo: f64, side: f64| {
            let hi = lo + side;
            cell.min.x < hi && cell.max.x > lo && cell.min.y < hi && cell.max.y > lo
        };
        let inside = |lo: f64, side: f64| {
            cell.min.x >= lo
                && cell.max.x <= lo + side
                && cell.min.y >= lo
                && cell.max.y <= lo + side
        };
        let want = if reaches(45.0, 10.0) {
            3.0
        } else if reaches(30.0, 40.0) {
            2.0
        } else if inside(10.0, 80.0) {
            1.0
        } else {
            // Off or across the outer square: the beyond is -1, lower.
            if reaches(10.0, 80.0) { 1.0 } else { -1.0 }
        };
        assert_eq!(got, want, "{cell:?}");
        let mut point = units(3);
        for _ in 0..20 {
            let p = Point::new(cell.min.x + point() * size, cell.min.y + point() * size);
            assert!(got >= terraces.height_at(p) - 1e-12);
        }
    }
}

#[test]
fn a_row_answers_the_same_with_and_without_its_memo() {
    let (_, terraces) = terraces_of(&nested(), 0.0, -1.0);
    let fresh = terraces.clone();
    for i in 0..200 {
        let p = Point::new(f64::from(i) * 0.5 + 0.25, 47.3);
        // `fresh` is asked once a line; `terraces` along the row.
        let q = Point::new(p.x, 47.3 + f64::from(i) * 1e-7);
        assert_eq!(
            terraces.height_at(p),
            fresh.height_at(q).max(terraces.height_at(p))
        );
        assert_eq!(terraces.height_at(p), oracle(p, -1.0).max(oracle(p, -1.0)));
    }
}

#[test]
fn the_band_reaches_the_margin_with_round_corners() {
    for margin in [0.5, 3.0, 20.0] {
        let stack = vec![square(30.0, 30.0, 40.0)];
        let (parts, terraces) = terraces_of(&stack, margin, -1.0);
        assert!(parts.band_shows);
        // Beside a side, the band; past it, the beyond.
        assert_eq!(
            terraces.height_at(Point::new(70.0 + margin * 0.9, 50.0)),
            0.5
        );
        assert_eq!(
            terraces.height_at(Point::new(70.0 + margin * 1.1, 50.0)),
            -1.0
        );
        // Diagonally off a corner: round, so at 0.9 × margin along the
        // diagonal it is in, and at 1.1 × it is out.
        let d = margin / std::f64::consts::SQRT_2;
        assert_eq!(
            terraces.height_at(Point::new(70.0 + 0.9 * d, 70.0 + 0.9 * d)),
            0.5
        );
        assert_eq!(
            terraces.height_at(Point::new(70.0 + 1.1 * d, 70.0 + 1.1 * d)),
            -1.0
        );
    }
}

#[test]
fn an_enclosed_undrawn_area_is_in_the_band() {
    // A ring: a square with a hole, nothing drawn in the hole.
    let ring = difference(
        &square(20.0, 20.0, 60.0),
        &square(40.0, 40.0, 20.0),
        TERRACE_TOLERANCE_MM,
    );
    let (parts, terraces) = terraces_of(&[ring], 0.0, -1.0);
    assert!(parts.band_shows);
    assert_eq!(terraces.height_at(Point::new(50.0, 50.0)), 0.5);
    assert!(terraces.on_footprint(Point::new(50.0, 50.0)));
    assert!(!terraces.on_footprint(Point::new(5.0, 50.0)));
}

#[test]
fn the_page_is_covered_or_not() {
    let (parts, _) = terraces_of(&nested(), 0.0, -1.0);
    assert!(parts.page_uncovered);
    assert!(!parts.band_shows);
    let (parts, _) = terraces_of(&[square(0.0, 0.0, 100.0)], 0.0, -1.0);
    assert!(!parts.page_uncovered);
}

#[test]
fn a_region_painted_later_covers_one_before() {
    // The big square painted last hides the small ones.
    let stack = vec![square(45.0, 45.0, 10.0), square(10.0, 10.0, 80.0)];
    let (parts, terraces) = terraces_of(&stack, 0.0, -1.0);
    assert!(parts.visible[0].is_empty());
    assert_eq!(terraces.height_at(Point::new(50.0, 50.0)), 2.0);
}

#[test]
fn the_section_is_the_union_above() {
    let (_, terraces) = terraces_of(&nested(), 0.0, -1.0);
    let area = page();
    let above = |z: f64| dc_geometry_area(&terraces.section_above(z, area));
    assert!((above(2.5) - 100.0).abs() < 1e-6);
    assert!((above(1.5) - 1600.0).abs() < 1e-6);
    assert!((above(0.5) - 6400.0).abs() < 1e-6);
    // The beyond higher than the level: the rest of the area too.
    let (_, high) = terraces_of(&nested(), 0.0, 9.0);
    assert!(
        (dc_geometry_area(&high.section_above(1.5, area)) - (1600.0 + 10_000.0 - 6400.0)).abs()
            < 1e-6
    );
}

fn dc_geometry_area(regions: &[Region]) -> f64 {
    regions.iter().map(Region::area_mm2).sum()
}

#[test]
fn the_levels_are_the_parts_heights_with_their_areas() {
    let (_, terraces) = terraces_of(&nested(), 0.0, -1.0);
    let levels = terraces.levels(1e-6);
    assert_eq!(levels.len(), 3);
    assert_eq!(levels[0].0, 3.0);
    assert!((levels[0].1 - 100.0).abs() < 1e-6);
    assert!((levels[1].1 - 1500.0).abs() < 1e-6);
    assert!((levels[2].1 - 4800.0).abs() < 1e-6);
}

#[test]
fn placing_maps_every_answer() {
    let (_, terraces) = terraces_of(&nested(), 0.0, -1.0);
    let plan = Transform::rotate(0.3)
        .then(Transform::mirror_x_about(7.0))
        .then(Transform::translate(5.0, -2.0));
    let placed = terraces.placed(plan, |h| 10.0 + 2.0 * h).unwrap();
    let mut next = units(4);
    let mut asked = 0;
    while asked < 2_000 {
        let p = Point::new(next() * 120.0 - 10.0, next() * 120.0 - 10.0);
        if distance_to_edges(p) < 0.01 {
            continue;
        }
        asked += 1;
        assert!((placed.height_at(plan.apply(p)) - (10.0 + 2.0 * oracle(p, -1.0))).abs() < 1e-12);
    }
}

#[test]
fn a_flat_terrace_is_one_height_everywhere() {
    let (_, terraces) = terraces_of(&nested(), 0.0, -1.0);
    let flat = terraces.flat(1.0);
    assert_eq!(flat.height_at(Point::new(50.0, 50.0)), 1.0);
    assert_eq!(flat.height_at(Point::new(-50.0, 50.0)), 1.0);
}

/// The signed volume a closed mesh encloses, faces counter-clockwise
/// from outside: the divergence theorem over its triangles.
fn enclosed(mesh: &crate::TriMesh) -> f64 {
    let p = mesh.positions();
    mesh.triangles()
        .iter()
        .map(|[a, b, c]| {
            let (a, b, c) = (p[*a as usize], p[*b as usize], p[*c as usize]);
            (a.x * (b.y * c.z - b.z * c.y) - a.y * (b.x * c.z - b.z * c.x)
                + a.z * (b.x * c.y - b.y * c.x))
                / 6.0
        })
        .sum()
}

/// Capability 180 (slice 41): the drawn solid of three nested squares
/// with a holed band round them. Every top is level at its part's
/// height and over that part; every wall stands on a drawn edge; the
/// underside is at the bottom; the solid is closed and outward, its
/// volume each part's area times its height; nothing reaches past the
/// footprint.
#[test]
fn the_solid_is_the_terraces_tops_walls_and_base() {
    let (parts, terraces) = terraces_of(&nested(), 2.0, 0.0);
    let solid = terraces.solid(0.0).expect("a solid");
    let p = solid.positions();
    let foot = parts
        .footprint
        .iter()
        .map(|r| r.outer().polyline().bounds().unwrap())
        .reduce(|a, b| a.including(b.min).including(b.max))
        .unwrap();
    let mut tops = 0;
    for [a, b, c] in solid.triangles() {
        let (a, b, c) = (p[*a as usize], p[*b as usize], p[*c as usize]);
        for v in [a, b, c] {
            assert!(
                v.x >= foot.min.x - 1e-9
                    && v.x <= foot.max.x + 1e-9
                    && v.y >= foot.min.y - 1e-9
                    && v.y <= foot.max.y + 1e-9,
                "{v:?} past the footprint {foot:?}"
            );
        }
        let level = (a.z - b.z).abs() < 1e-12 && (a.z - c.z).abs() < 1e-12;
        if level && a.z > 0.0 {
            // A top: over its own part, at its height.
            let middle = Point::new((a.x + b.x + c.x) / 3.0, (a.y + b.y + c.y) / 3.0);
            assert!(
                (terraces.height_at(middle) - a.z).abs() < 1e-12,
                "a top at {} over {middle:?}",
                a.z
            );
            tops += 1;
        } else if !level {
            // A wall: upright, on a drawn edge.
            for v in [a, b, c] {
                let d = distance_to_edges(Point::new(v.x, v.y))
                    .min(band_distance(&parts, Point::new(v.x, v.y)));
                assert!(d < 1e-6, "a wall's corner {v:?} is {d} mm off every edge");
            }
        }
    }
    assert!(tops >= 8, "{tops}");
    // Volume: each part's area times its height (band 0.5, then 1, 2, 3).
    let area = |regions: &[Region]| regions.iter().map(Region::area_mm2).sum::<f64>();
    let want = area(&parts.band) * 0.5
        + parts
            .visible
            .iter()
            .enumerate()
            .map(|(k, v)| area(v) * (k + 1) as f64)
            .sum::<f64>();
    let got = enclosed(&solid);
    assert!((got - want).abs() < 1e-6 * want, "{got} for {want}");
}

/// How far `p` is from the band's and the footprint's edges, mm.
fn band_distance(parts: &Parts, p: Point) -> f64 {
    parts
        .band
        .iter()
        .chain(&parts.footprint)
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .flat_map(|c| {
            let v: Vec<Point> = c
                .polyline()
                .with_arcs_flattened(TERRACE_TOLERANCE_MM)
                .vertices()
                .iter()
                .map(|v| v.point())
                .collect();
            let n = v.len();
            (0..n).map(move |k| {
                let (a, b) = (v[k], v[(k + 1) % n]);
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy).max(1e-300))
                    .clamp(0.0, 1.0);
                (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy)
            })
        })
        .fold(f64::INFINITY, f64::min)
}
