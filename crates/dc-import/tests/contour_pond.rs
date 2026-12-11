// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The generated layered pond (contour heightmap addendum, "Test part";
//! design, "The generated pond", slice 37): the committed SVG files are
//! the generator's bytes, the curves are their formula, and the oracle
//! is the formula's answer.
//!
//! Regenerate the files after changing the generator:
//!
//! ```sh
//! DC_BLESS=1 cargo test -p dc-import --test contour_pond
//! ```

use dc_geometry::Point;
use dc_import::contour::pond::{
    self, CENTRE_MM, Habit, ISLAND_CENTRE_MM, ISLAND_RADIUS_MM, PAGE_MM, PageUnits, Pond, RADII_MM,
};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/contour")
}

/// Every file the generator writes, by name.
fn generated() -> Vec<(String, String)> {
    let mut files = Vec::new();
    for habit in [Habit::Stacked, Habit::Nested] {
        for units in [PageUnits::Mm, PageUnits::Inch] {
            let pond = Pond { habit, units };
            files.push((pond.file_name(), pond::pond_svg(&pond)));
        }
        let pond = Pond {
            habit,
            units: PageUnits::Mm,
        };
        files.extend(pond::pond_layer_svgs(&pond));
    }
    files
}

#[test]
fn the_committed_pond_files_are_the_generators_bytes() {
    let files = generated();
    assert_eq!(files.len(), 4 + 2 * 6);
    if std::env::var_os("DC_BLESS").is_some() {
        std::fs::create_dir_all(fixtures()).unwrap();
        for (name, text) in &files {
            std::fs::write(fixtures().join(name), text).unwrap();
        }
    }
    for (name, text) in &files {
        let committed = std::fs::read_to_string(fixtures().join(name))
            .unwrap_or_else(|_| panic!("{name} is not committed; run with DC_BLESS=1"));
        assert_eq!(
            &committed, text,
            "{name} is not the generator's; run with DC_BLESS=1"
        );
    }
}

#[test]
fn the_pond_is_made_the_same_twice() {
    assert_eq!(generated(), generated());
}

#[test]
fn every_curve_is_within_a_micrometre_of_its_formula() {
    for k in 0..RADII_MM.len() {
        let segments = pond::curve_beziers(k);
        assert_eq!(segments.len(), pond::SEGMENTS);
        for [p0, p1, p2, p3] in segments {
            for step in 0..=20 {
                let t = f64::from(step) / 20.0;
                let u = 1.0 - t;
                let x = u * u * u * p0.x
                    + 3.0 * u * u * t * p1.x
                    + 3.0 * u * t * t * p2.x
                    + t * t * t * p3.x;
                let y = u * u * u * p0.y
                    + 3.0 * u * u * t * p1.y
                    + 3.0 * u * t * t * p2.y
                    + t * t * t * p3.y;
                let (dx, dy) = (x - CENTRE_MM.x, y - CENTRE_MM.y);
                let theta = dy.atan2(dx);
                let off = (dx.hypot(dy) - pond::curve_radius_mm(k, theta)).abs();
                assert!(off < 0.001, "curve {k} is {off} mm off at θ {theta}");
            }
        }
    }
}

#[test]
fn every_curve_is_on_the_page() {
    for k in 0..RADII_MM.len() {
        for step in 0..3600 {
            let theta = f64::from(step) / 3600.0 * std::f64::consts::TAU;
            let r = pond::curve_radius_mm(k, theta);
            let (x, y) = (CENTRE_MM.x + r * theta.cos(), CENTRE_MM.y + r * theta.sin());
            assert!(x > 0.5 && x < PAGE_MM.0 - 0.5 && y > 0.5 && y < PAGE_MM.1 - 0.5);
        }
    }
}

#[test]
fn the_oracle_counts_the_curves_round_a_point() {
    assert_eq!(pond::band_at(Point::new(1.0, 1.0)), 0);
    assert_eq!(pond::band_at(CENTRE_MM), 5);
    // Along θ = 0, where r = 1.15 R: between curves 1 and 2.
    assert_eq!(
        pond::band_at(Point::new(CENTRE_MM.x + 1.15 * 60.0, CENTRE_MM.y)),
        1
    );
    assert_eq!(
        pond::band_at(Point::new(CENTRE_MM.x + 1.15 * 30.0, CENTRE_MM.y)),
        3
    );
    // The island stands at band 1 inside band 2.
    assert_eq!(pond::band_at(ISLAND_CENTRE_MM), 1);
    let beside = Point::new(
        ISLAND_CENTRE_MM.x + ISLAND_RADIUS_MM + 1.0,
        ISLAND_CENTRE_MM.y,
    );
    assert_eq!(pond::band_at(beside), 2);
}

#[test]
fn the_island_is_clear_of_curves_two_and_three() {
    for step in 0..360 {
        let a = f64::from(step).to_radians();
        let p = Point::new(
            ISLAND_CENTRE_MM.x + ISLAND_RADIUS_MM * a.cos(),
            ISLAND_CENTRE_MM.y + ISLAND_RADIUS_MM * a.sin(),
        );
        let (dx, dy) = (p.x - CENTRE_MM.x, p.y - CENTRE_MM.y);
        let (r, theta) = (dx.hypot(dy), dy.atan2(dx));
        assert!(r < pond::curve_radius_mm(1, theta) - 1.0);
        assert!(r > pond::curve_radius_mm(2, theta) + 1.0);
    }
}

#[test]
fn a_layer_file_has_the_whole_files_page() {
    for habit in [Habit::Stacked, Habit::Nested] {
        let pond = Pond {
            habit,
            units: PageUnits::Mm,
        };
        let whole = pond::pond_svg(&pond);
        let root = |text: &str| {
            text.lines()
                .find(|l| l.starts_with("<svg"))
                .map(str::to_owned)
        };
        let layers = pond::pond_layer_svgs(&pond);
        assert_eq!(layers.len(), 6);
        for (name, text) in &layers {
            assert_eq!(root(text), root(&whole), "{name}");
        }
    }
}

#[test]
fn the_pond_files_are_plain_svg_with_a_doctype_and_a_style_block() {
    for (name, text) in generated() {
        assert!(
            text.contains("<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\""),
            "{name}"
        );
        assert!(
            text.contains("<style type=\"text/css\"><![CDATA["),
            "{name}"
        );
        assert!(text.contains("fill-rule"), "{name}");
    }
}

#[test]
fn the_large_map_is_the_size_what_it_costs_names() {
    let map = pond::large_map();
    assert_eq!(map.regions, 300);
    assert_eq!(map.loops, 3_000);
    assert_eq!(map.edges, 300_000);
    assert!(map.svg.contains("width=\"297mm\" height=\"420mm\""));
}
