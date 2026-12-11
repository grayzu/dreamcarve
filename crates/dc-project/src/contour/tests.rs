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
        "\"colour\""
    );
    assert_eq!(
        serde_json::to_string(&PathFillRule::Evenodd).unwrap(),
        "\"evenodd\""
    );
}
