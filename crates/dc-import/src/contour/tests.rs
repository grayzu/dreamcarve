// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The regions reader (slice 38; acceptance 208, 215's refusals of a
//! file; capability 183's DOCTYPE).

use super::pond::{self, Habit, PageUnits, Pond};
use super::*;
use crate::{ImportError, ImportWarning, SvgImportOptions, import_svg};
use dc_geometry::Rect;
use dc_project::{GroupBy, PathFillRule, group_paths};

fn read(text: &str) -> (ReadRegions, Vec<ImportWarning>) {
    read_regions(text.as_bytes(), 0).unwrap()
}

fn svg(body: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" \
         xmlns:inkscape=\"http://www.inkscape.org/namespaces/inkscape\" \
         width=\"100mm\" height=\"100mm\" viewBox=\"0 0 100 100\">{body}</svg>"
    )
}

fn bounds(path: &dc_project::ContourPath) -> Rect {
    let mut all = path.loops.iter().filter_map(dc_geometry::Polyline::bounds);
    let first = all.next().unwrap();
    all.fold(first, |acc, b| acc.including(b.min).including(b.max))
}

fn near(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

#[test]
fn the_pond_reads_as_its_regions_in_paint_order() {
    for habit in [Habit::Stacked, Habit::Nested] {
        let text = pond::pond_svg(&Pond {
            habit,
            units: PageUnits::Mm,
        });
        let (read, warnings) = read(&text);
        assert_eq!(warnings, vec![]);
        assert!(near(read.page_width_mm, 200.0, 1e-4));
        assert!(near(read.page_height_mm, 140.0, 1e-4));
        let ids: Vec<&str> = read.paths.iter().map(|p| p.id.as_str()).collect();
        let rules: Vec<PathFillRule> = read.paths.iter().map(|p| p.fill_rule).collect();
        match habit {
            Habit::Stacked => {
                assert_eq!(
                    ids,
                    ["band-5", "band-4", "band-3", "band-2", "band-1", "band-0"]
                );
                assert!(rules.iter().all(|r| *r == PathFillRule::Evenodd));
            }
            Habit::Nested => {
                assert_eq!(
                    ids,
                    ["band-0", "band-1", "band-2", "band-3", "band-4", "band-5"]
                );
                for (path, rule) in read.paths.iter().zip(&rules) {
                    let want = if path.id == "band-2" {
                        PathFillRule::Evenodd
                    } else {
                        PathFillRule::Nonzero
                    };
                    assert_eq!(*rule, want, "{}", path.id);
                }
            }
        }
        // Six colours, one a band, from the style block.
        let regions = group_paths(&read.paths, &["pond.svg".to_owned()], GroupBy::Colour);
        assert_eq!(regions.len(), 6);
        let band_0 = read.paths.iter().find(|p| p.id == "band-0").unwrap();
        assert_eq!(band_0.colour, "#e8dcc0");
        let band_5 = read.paths.iter().find(|p| p.id == "band-5").unwrap();
        assert_eq!(band_5.colour, "#1f5f8f");
        // Every path is in the one group, `pond`.
        assert!(read.paths.iter().all(|p| p.layer == "pond"));
        assert_eq!(
            GroupBy::default_for(&read.paths, 1),
            GroupBy::Colour,
            "{habit:?}"
        );
    }
}

#[test]
fn a_group_transform_is_applied_and_y_is_flipped() {
    let (read, _) = read(&pond::pond_svg(&Pond {
        habit: Habit::Nested,
        units: PageUnits::Mm,
    }));
    // The page rectangle, written shifted by the group's transform.
    let page = bounds(&read.paths[0]);
    for (got, want) in [
        (page.min.x, 0.0),
        (page.min.y, 0.0),
        (page.max.x, 200.0),
        (page.max.y, 140.0),
    ] {
        assert!(near(got, want, 1e-3), "{page:?}");
    }
    // The innermost curve: θ = 0 at x = 100 + 15 × 1.15, y = 70 (Y-up).
    let inner = bounds(&read.paths[5]);
    assert!(near(inner.max.x, 117.25, 0.01), "{inner:?}");
    // The island (in curve 2's path) is near the top of the page, Y-up.
    let curve_2 = &read.paths[2];
    assert_eq!(curve_2.loops.len(), 2);
    let island = curve_2.loops[1].bounds().unwrap();
    assert!(near(island.max.y, 120.25, 0.01), "{island:?}");
}

#[test]
fn the_inch_page_is_the_mm_page() {
    for habit in [Habit::Stacked, Habit::Nested] {
        let (mm, _) = read(&pond::pond_svg(&Pond {
            habit,
            units: PageUnits::Mm,
        }));
        let (inch, _) = read(&pond::pond_svg(&Pond {
            habit,
            units: PageUnits::Inch,
        }));
        assert!(near(inch.page_width_mm, 200.0, 1e-3));
        assert_eq!(inch.units, crate::RootUnits::Inches);
        for (a, b) in mm.paths.iter().zip(&inch.paths) {
            let (ba, bb) = (bounds(a), bounds(b));
            assert!(near(ba.min.x, bb.min.x, 1e-3) && near(ba.max.y, bb.max.y, 1e-3));
        }
    }
}

#[test]
fn a_style_block_a_comment_and_a_plain_doctype_are_read_by_both_readers() {
    let text = pond::pond_svg(&Pond {
        habit: Habit::Stacked,
        units: PageUnits::Mm,
    });
    assert!(text.contains("<!DOCTYPE svg PUBLIC"));
    let (imported, _) = import_svg(text.as_bytes(), &SvgImportOptions::new()).unwrap();
    assert_eq!(imported.definitions.len(), 6);
    let (read, _) = read(&text);
    assert_eq!(read.paths.len(), 6);
}

#[test]
fn the_2d_import_reads_the_pond_as_before() {
    let text = pond::pond_svg(&Pond {
        habit: Habit::Nested,
        units: PageUnits::Mm,
    });
    let (imported, warnings) = import_svg(text.as_bytes(), &SvgImportOptions::new()).unwrap();
    assert_eq!(warnings, vec![]);
    let names: Vec<&str> = imported
        .definitions
        .iter()
        .map(|d| d.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["band-0", "band-1", "band-2", "band-3", "band-4", "band-5"]
    );
    assert!(imported.instances.iter().all(|i| i.z_top_mm.is_none()));
}

#[test]
fn an_unfilled_shape_is_noted_and_not_a_region() {
    let (read, warnings) = read(&svg(
        "<rect id=\"edge\" x=\"5\" y=\"5\" width=\"90\" height=\"90\" fill=\"none\" stroke=\"black\"/>\
         <rect id=\"lake\" x=\"10\" y=\"10\" width=\"20\" height=\"20\" fill=\"#0000ff\"/>",
    ));
    assert_eq!(read.paths.len(), 1);
    assert_eq!(read.paths[0].id, "lake");
    assert_eq!(read.paths[0].colour, "#0000ff");
    assert_eq!(
        warnings,
        vec![ImportWarning::UnfilledShapes {
            count: 1,
            first: "edge".into()
        }]
    );
}

#[test]
fn an_open_filled_path_is_refused_naming_its_gap() {
    let error = read_regions(
        svg("<path id=\"shore\" d=\"M0 0 L10 0 L10 10\" fill=\"#123456\"/>").as_bytes(),
        0,
    )
    .unwrap_err();
    match error {
        ImportError::ContourRegionOpen { path, gap_mm } => {
            assert_eq!(path, "shore");
            assert!(near(gap_mm, 200.0_f64.sqrt(), 1e-6), "{gap_mm}");
        }
        other => panic!("{other}"),
    }
}

#[test]
fn a_path_within_the_join_tolerance_is_closed() {
    let (read, _) = read(&svg(
        "<path id=\"shore\" d=\"M0 0 L10 0 L10 10 L0.0 0.005\" fill=\"#123456\"/>",
    ));
    assert_eq!(read.paths.len(), 1);
    assert!(
        read.paths[0]
            .loops
            .iter()
            .all(dc_geometry::Polyline::is_closed)
    );
}

#[test]
fn a_gradient_is_read_as_its_first_stop() {
    let (read, warnings) = read(&svg(
        "<defs><linearGradient id=\"g\"><stop offset=\"0\" stop-color=\"#123456\"/>\
         <stop offset=\"1\" stop-color=\"#ffffff\"/></linearGradient></defs>\
         <rect id=\"lake\" x=\"10\" y=\"10\" width=\"20\" height=\"20\" fill=\"url(#g)\"/>",
    ));
    assert_eq!(read.paths[0].colour, "#123456");
    assert_eq!(
        warnings,
        vec![ImportWarning::PaintServerIgnored {
            path: "lake".into()
        }]
    );
}

#[test]
fn layers_are_the_top_level_groups() {
    let (read, _) = read(&svg(
        "<g id=\"a\" inkscape:label=\"Lake\"><g><rect id=\"r1\" x=\"1\" y=\"1\" width=\"5\" height=\"5\"/></g></g>\
         <g><rect id=\"r2\" x=\"10\" y=\"1\" width=\"5\" height=\"5\"/></g>\
         <rect id=\"r3\" x=\"20\" y=\"1\" width=\"5\" height=\"5\"/>",
    ));
    let layers: Vec<(&str, &str)> = read
        .paths
        .iter()
        .map(|p| (p.layer.as_str(), p.layer_name.as_str()))
        .collect();
    assert_eq!(layers, [("a", "Lake"), ("layer-2", "layer-2"), ("", "")]);
    assert_eq!(GroupBy::default_for(&read.paths, 1), GroupBy::Layer);
}

#[test]
fn an_unnamed_path_is_numbered() {
    let (read, _) = read(&svg(
        "<rect x=\"1\" y=\"1\" width=\"5\" height=\"5\"/><rect x=\"10\" y=\"1\" width=\"5\" height=\"5\"/>",
    ));
    let ids: Vec<&str> = read.paths.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["path-1", "path-2"]);
    // Black, SVG's default fill.
    assert_eq!(read.paths[0].colour, "#000000");
}

#[test]
fn part_of_a_path_off_the_page_is_noted() {
    let (read, warnings) = read(&svg(
        "<rect id=\"over\" x=\"90\" y=\"10\" width=\"20\" height=\"20\" fill=\"#0000ff\"/>",
    ));
    assert_eq!(read.paths.len(), 1);
    assert_eq!(
        warnings,
        vec![ImportWarning::ContourOffPage {
            path: "over".into()
        }]
    );
}

#[test]
fn an_internal_subset_and_a_compressed_file_are_refused_as_before() {
    let subset = "<?xml version=\"1.0\"?><!DOCTYPE svg [<!ENTITY x \"y\">]>\
                  <svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10mm\" height=\"10mm\"/>";
    assert!(matches!(
        read_regions(subset.as_bytes(), 0),
        Err(ImportError::SvgDeclarations)
    ));
    assert!(matches!(
        read_regions(&[0x1f, 0x8b, 0, 0], 0),
        Err(ImportError::SvgCompressed)
    ));
}

#[test]
fn the_file_index_is_kept_on_every_path() {
    let text = pond::pond_svg(&Pond {
        habit: Habit::Nested,
        units: PageUnits::Mm,
    });
    let (read, _) = read_regions(text.as_bytes(), 3).unwrap();
    assert!(read.paths.iter().all(|p| p.file == 3));
}
