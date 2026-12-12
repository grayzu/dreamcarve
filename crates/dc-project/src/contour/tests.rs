// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

use super::*;
use dc_geometry::Vertex;

fn square(x: f64, y: f64, side: f64) -> Polyline {
    let v = Vertex::line;
    Polyline::new(
        vec![
            v(x, y),
            v(x + side, y),
            v(x + side, y + side),
            v(x, y + side),
        ],
        true,
    )
}

fn path(file: u32, id: &str, colour: &str, layer: &str) -> ContourPath {
    ContourPath {
        file,
        id: id.to_owned(),
        colour: colour.to_owned(),
        layer: layer.to_owned(),
        layer_name: if layer.is_empty() {
            String::new()
        } else {
            format!("Layer {layer}")
        },
        fill_rule: PathFillRule::Nonzero,
        loops: vec![square(0.0, 0.0, 10.0)],
    }
}

fn keys(groups: &[RegionGroup]) -> Vec<(&str, Vec<usize>)> {
    groups
        .iter()
        .map(|g| (g.key.as_str(), g.paths.clone()))
        .collect()
}

#[test]
fn group_by_colour_layer_path_and_file() {
    let paths = vec![
        path(0, "a", "#ff0000", "l1"),
        path(0, "b", "#00ff00", "l1"),
        path(0, "c", "#ff0000", "l2"),
        path(0, "d", "#0000ff", ""),
    ];
    let files = vec!["map.svg".to_owned()];
    assert_eq!(
        keys(&group_paths(&paths, &files, GroupBy::Colour)),
        vec![
            ("#ff0000", vec![0, 2]),
            ("#00ff00", vec![1]),
            ("#0000ff", vec![3])
        ]
    );
    let layers = group_paths(&paths, &files, GroupBy::Layer);
    assert_eq!(
        keys(&layers),
        vec![("l1", vec![0, 1]), ("l2", vec![2]), ("", vec![3])]
    );
    assert_eq!(layers[0].name, "Layer l1");
    assert_eq!(layers[2].name, NO_LAYER_NAME);
    assert_eq!(
        keys(&group_paths(&paths, &files, GroupBy::Path)),
        vec![
            ("a", vec![0]),
            ("b", vec![1]),
            ("c", vec![2]),
            ("d", vec![3])
        ]
    );
    assert_eq!(
        keys(&group_paths(&paths, &files, GroupBy::File)),
        vec![("map.svg", vec![0, 1, 2, 3])]
    );
    // The swatch is the first path's colour.
    assert_eq!(layers[0].colour, "#ff0000");
}

#[test]
fn a_paths_key_names_its_file_when_there_are_several() {
    let paths = vec![
        path(0, "band", "#ff0000", ""),
        path(1, "band", "#ff0000", ""),
    ];
    let files = vec!["L1.svg".to_owned(), "L2.svg".to_owned()];
    assert_eq!(
        keys(&group_paths(&paths, &files, GroupBy::Path)),
        vec![("L1.svg#band", vec![0]), ("L2.svg#band", vec![1])]
    );
    assert_eq!(
        keys(&group_paths(&paths, &files, GroupBy::File)),
        vec![("L1.svg", vec![0]), ("L2.svg", vec![1])]
    );
}

#[test]
fn the_default_group_follows_172() {
    let two_colours = vec![path(0, "a", "#ff0000", "l1"), path(0, "b", "#00ff00", "l1")];
    assert_eq!(GroupBy::default_for(&two_colours, 1), GroupBy::Colour);
    assert_eq!(GroupBy::default_for(&two_colours, 2), GroupBy::File);
    let two_layers = vec![path(0, "a", "#ff0000", "l1"), path(0, "b", "#ff0000", "l2")];
    assert_eq!(GroupBy::default_for(&two_layers, 1), GroupBy::Layer);
    let one_of_each = vec![path(0, "a", "#ff0000", "l1"), path(0, "b", "#ff0000", "l1")];
    assert_eq!(GroupBy::default_for(&one_of_each, 1), GroupBy::Path);
}

#[test]
fn a_path_round_trips_through_json() {
    let p = path(0, "a", "#ff0000", "l1");
    let text = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<ContourPath>(&text).unwrap(), p);
    assert_eq!(
        serde_json::to_string(&GroupBy::Colour).unwrap(),
        "\"color\""
    );
    assert_eq!(
        serde_json::to_string(&PathFillRule::Evenodd).unwrap(),
        "\"evenodd\""
    );
}

/// US spelling (2026-12-12): Group by Color and a path's fill are
/// written `"color"`, and a file that says `"colour"` for either reads
/// the same; the command line's tag is the US one.
#[test]
fn color_is_written_and_colour_is_read() {
    let p = path(0, "a", "#ff0000", "l1");
    let text = serde_json::to_string(&p).unwrap();
    assert!(text.contains("\"color\":\"#ff0000\""), "{text}");
    assert!(!text.contains("colour"), "{text}");
    let old = text.replace("\"color\"", "\"colour\"");
    assert_ne!(old, text);
    assert_eq!(serde_json::from_str::<ContourPath>(&old).unwrap(), p);
    assert_eq!(
        serde_json::from_str::<GroupBy>("\"colour\"").unwrap(),
        GroupBy::Colour
    );
    assert_eq!(
        serde_json::from_str::<GroupBy>("\"color\"").unwrap(),
        GroupBy::Colour
    );
    assert_eq!(GroupBy::Colour.tag(), "color");
}

mod levels {
    use super::super::*;
    use super::{path, square};
    use std::sync::Arc;

    /// Five nested squares on a 100 mm page, the largest first, each a
    /// colour of its own: a region each.
    fn nested(with_page: bool) -> ContourModel {
        let mut paths = Vec::new();
        if with_page {
            let mut page = path(0, "page", "#ffffff", "");
            page.loops = vec![square(0.0, 0.0, 100.0)];
            paths.push(page);
        }
        for k in 0..5 {
            let side = 80.0 - 15.0 * f64::from(k);
            let at = (100.0 - side) / 2.0;
            let mut p = path(0, &format!("s{k}"), &format!("#00000{k}"), "");
            p.loops = vec![square(at, at, side)];
            paths.push(p);
        }
        let drawing = Arc::new(ContourDrawing::new(
            100.0,
            100.0,
            vec!["map.svg".into()],
            paths,
        ));
        let mut model = ContourModel {
            width_mm: 100.0,
            height_mm: 100.0,
            group_by: GroupBy::Colour,
            inverted: false,
            margin_mm: 0.0,
            rest: None,
            custom: false,
            rows: Vec::new(),
            rest_place: None,
            more_sources: Vec::new(),
            drawing,
        };
        model.rows = ContourModel::fresh_rows(&model.groups());
        model
    }

    fn levels_of(model: &ContourModel) -> Levels {
        model.levels(&model.parts().unwrap())
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    #[test]
    fn five_nested_regions_going_up_get_six_levels_the_rest_lowest() {
        let model = nested(false);
        let levels = levels_of(&model);
        assert!(levels.start_shows);
        let rows: Vec<f64> = levels.rows.iter().map(|l| l.unwrap()).collect();
        for (k, level) in rows.iter().enumerate() {
            assert!(close(*level, (k as f64 + 1.0) / 5.0), "{rows:?}");
        }
        assert!(close(levels.rest, 0.0));
        // The outermost contour is a step of one level.
        assert!(close(rows[0] - levels.rest, 0.2));
        assert!(close(levels.band, rows[0]));
    }

    #[test]
    fn five_nested_regions_going_down_get_six_levels_the_land_at_the_top() {
        let mut model = nested(false);
        model.inverted = true;
        let levels = levels_of(&model);
        assert!(levels.start_shows);
        let rows: Vec<f64> = levels.rows.iter().map(|l| l.unwrap()).collect();
        for (k, level) in rows.iter().enumerate() {
            assert!(close(*level, 1.0 - (k as f64 + 1.0) / 5.0), "{rows:?}");
        }
        // Rest follows Invert: left at the Top.
        assert_eq!(model.rest_level(), RestLevel::Top);
        assert!(close(levels.rest, 1.0));
    }

    #[test]
    fn regions_covering_the_page_get_no_rest_level() {
        let model = nested(true);
        let levels = levels_of(&model);
        assert!(!levels.start_shows);
        let rows: Vec<f64> = levels.rows.iter().map(|l| l.unwrap()).collect();
        assert_eq!(rows.len(), 6);
        assert!(close(rows[0], 0.0) && close(rows[5], 1.0));
    }

    #[test]
    fn leaving_one_out_spaces_the_rest() {
        let mut model = nested(false);
        model.rows[2].include = false;
        let levels = levels_of(&model);
        assert_eq!(levels.rows[2], None);
        let rows: Vec<f64> = levels.rows.iter().flatten().copied().collect();
        assert_eq!(rows.len(), 4);
        assert!(close(rows[0], 0.25) && close(rows[3], 1.0));
    }

    #[test]
    fn custom_places_are_read_as_one_less_the_place() {
        let mut model = nested(false);
        model.custom = true;
        for (k, row) in model.rows.iter_mut().enumerate() {
            row.place = Some(0.1 * k as f64);
        }
        model.rest_place = Some(0.75);
        let levels = levels_of(&model);
        assert!(close(levels.rows[3].unwrap(), 0.7));
        assert!(close(levels.rest, 0.25));
        assert!(close(levels.band, 0.6));
    }

    #[test]
    fn the_band_and_the_terraces_stand_where_the_levels_say() {
        let mut model = nested(false);
        model.margin_mm = 3.0;
        let terraces = model.local_terraces().unwrap();
        let levels = levels_of(&model);
        // Inside the smallest square; in the band beside the largest; beyond it.
        assert!(close(
            terraces.height_at(dc_geometry::Point::new(50.0, 50.0)),
            1.0
        ));
        assert!(close(
            terraces.height_at(dc_geometry::Point::new(91.5, 50.0)),
            levels.band
        ));
        assert!(close(
            terraces.height_at(dc_geometry::Point::new(95.0, 50.0)),
            levels.rest
        ));
    }

    #[test]
    fn the_parts_are_made_once_for_a_grouping() {
        let model = nested(false);
        let a = model.parts().unwrap();
        let mut moved = model.clone();
        moved.inverted = true;
        // A change of height only: the same parts.
        assert!(Arc::ptr_eq(&a, &moved.parts().unwrap()));
        let mut regrouped = model.clone();
        regrouped.margin_mm = 1.0;
        assert!(!Arc::ptr_eq(&a, &regrouped.parts().unwrap()));
    }

    #[test]
    fn a_contour_model_round_trips_through_json() {
        let model = nested(false);
        let text = serde_json::to_string(&model).unwrap();
        let back: ContourModel = serde_json::from_str(&text).unwrap();
        assert_eq!(back, model);
    }
}
