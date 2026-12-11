// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A contour heightmap's settings after it is read (contour heightmap
//! addendum, slice 41; capability 174, acceptance 212 and 215): Invert,
//! Top, Depth, the order, Include, Group by, Band margin, Rest and custom
//! heights, each one `ModelEdit` the window and `model set` make alike;
//! and EPS and DXF given as a model, refused by name (capability 187).

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::float_cmp,
    reason = "test code reports failure by panicking"
)]

use dc_geometry::Point;
use dc_import::contour::pond::{self, Habit, PageUnits, Pond};
use dc_import::contour::read_regions;
use dc_job::JobError;
use dc_job::model::{
    ContourChoice, ContourEdit, ContourFile, ModelEdit, Span, add, edit, model_format_refused,
    natural_order, place_contour, region_table,
};
use dc_project::test_support::sample_project;
use dc_project::{ContourModel, GroupBy, InstanceId, ModelId, ModelShape, Project, RestLevel};

const THICKNESS_MM: f64 = 18.0;

fn stock() -> Project {
    let mut project = sample_project();
    project.operations.clear();
    project.instances.clear();
    project.definitions.clear();
    project.tabs.clear();
    project.stock.width_mm = 200.0;
    project.stock.height_mm = 140.0;
    project.stock.thickness_mm = Some(THICKNESS_MM);
    project
}

/// The nested pond (page, five curves) going up, Top 0 and Depth 7.5.
fn pond(habit: Habit, inverted: bool) -> Project {
    let text = pond::pond_svg(&Pond {
        habit,
        units: PageUnits::Mm,
    });
    let (read, _) = read_regions(text.as_bytes(), 0).unwrap();
    let project = stock();
    let placed = place_contour(
        &project,
        &[ContourFile {
            name: "pond.svg".into(),
            read,
            source: None,
        }],
        &ContourChoice {
            name: "Pond".into(),
            group_by: None,
            top_mm: 0.0,
            depth_mm: 7.5,
            inverted,
            margin_mm: 0.0,
            rest: None,
            width_mm: None,
        },
    )
    .unwrap();
    add(&project, &placed).unwrap()
}

fn ids(project: &Project) -> (ModelId, InstanceId) {
    (
        project.models.last().unwrap().id.clone(),
        project.instances.last().unwrap().id.clone(),
    )
}

fn contour(project: &Project) -> &ContourModel {
    match &project.models.last().unwrap().shape {
        ModelShape::Contour(contour) => contour,
        _ => panic!("not a contour heightmap"),
    }
}

/// The instance's Top and Depth.
fn span(project: &Project) -> Span {
    let inst = project.instances.last().unwrap();
    let (top, bottom) = (inst.z_top_mm.unwrap(), inst.z_bottom_mm.unwrap());
    Span {
        top_mm: THICKNESS_MM - top,
        depth_mm: top - bottom,
    }
}

/// Each region's height below the stock top, `None` left out, and the
/// Rest's.
fn below(project: &Project) -> (Vec<Option<f64>>, f64) {
    let table = region_table(contour(project), span(project)).unwrap();
    (
        table.rows.iter().map(|r| r.below_top_mm).collect(),
        table.rest_below_top_mm,
    )
}

fn change(project: &Project, change: ContourEdit) -> Result<Project, JobError> {
    let (model, instance) = ids(project);
    edit(project, &model, &ModelEdit::Contour { instance, change })
}

fn near(a: &[Option<f64>], b: &[Option<f64>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| match (x, y) {
            (Some(x), Some(y)) => (x - y).abs() < 1e-6,
            (None, None) => true,
            _ => false,
        })
}

fn levels(values: &[f64]) -> Vec<Option<f64>> {
    values.iter().copied().map(Some).collect()
}

/// Acceptance 212: six nested regions going up, the page lowest at 7.5
/// mm below the top, the innermost at the Top; Invert keeps Top and
/// Depth and turns the levels over; the order is kept.
#[test]
fn invert_turns_the_levels_over_and_keeps_top_and_depth() {
    let project = pond(Habit::Nested, false);
    let (rows, _) = below(&project);
    assert!(
        near(&rows, &levels(&[7.5, 6.0, 4.5, 3.0, 1.5, 0.0])),
        "{rows:?}"
    );
    let (model, _) = ids(&project);
    let inverted = edit(&project, &model, &ModelEdit::Invert).unwrap();
    assert_eq!(span(&inverted), span(&project));
    let (rows, rest) = below(&inverted);
    assert!(
        near(&rows, &levels(&[0.0, 1.5, 3.0, 4.5, 6.0, 7.5])),
        "{rows:?}"
    );
    // The Rest followed Invert: left at the Top.
    assert_eq!(contour(&inverted).rest_level(), RestLevel::Top);
    assert!(rest.abs() < 1e-9);
    let keys = |p: &Project| {
        contour(p)
            .rows
            .iter()
            .map(|r| r.key.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(&inverted), keys(&project));
}

/// Acceptance 212: with custom heights, Top moves all by one amount,
/// Depth 7.5 → 15 scales every one by 2 about the Top, and Invert maps
/// each place `p` to `1 − p`.
#[test]
fn custom_heights_follow_top_depth_and_invert() {
    let project = pond(Habit::Nested, false);
    let (model, instance) = ids(&project);
    // Region 3 (the second curve) 1 mm lower than its even 4.5.
    let key = contour(&project).rows[2].key.clone();
    let custom = change(
        &project,
        ContourEdit::BelowTop {
            key: Some(key),
            below_top_mm: 5.5,
        },
    )
    .unwrap();
    assert!(contour(&custom).custom);
    let (rows, _) = below(&custom);
    assert!(
        near(&rows, &levels(&[7.5, 6.0, 5.5, 3.0, 1.5, 0.0])),
        "{rows:?}"
    );
    let topped = edit(
        &custom,
        &model,
        &ModelEdit::Top {
            instance: instance.clone(),
            top_mm: 1.0,
        },
    )
    .unwrap();
    let (rows, _) = below(&topped);
    assert!(
        near(&rows, &levels(&[8.5, 7.0, 6.5, 4.0, 2.5, 1.0])),
        "{rows:?}"
    );
    let deeper = edit(
        &custom,
        &model,
        &ModelEdit::Depth {
            instance,
            depth_mm: 15.0,
        },
    )
    .unwrap();
    let (rows, _) = below(&deeper);
    assert!(
        near(&rows, &levels(&[15.0, 12.0, 11.0, 6.0, 3.0, 0.0])),
        "{rows:?}"
    );
    let inverted = edit(&custom, &model, &ModelEdit::Invert).unwrap();
    let (rows, _) = below(&inverted);
    assert!(
        near(&rows, &levels(&[0.0, 1.5, 2.0, 4.5, 6.0, 7.5])),
        "{rows:?}"
    );
}

/// Acceptance 212: a height typed past the bottom extends Depth, the
/// others keeping their heights; past the Top, it moves the Top.
#[test]
fn a_custom_height_past_an_end_extends_the_range() {
    let project = pond(Habit::Nested, false);
    let key = contour(&project).rows[0].key.clone();
    let deeper = change(
        &project,
        ContourEdit::BelowTop {
            key: Some(key),
            below_top_mm: 9.0,
        },
    )
    .unwrap();
    assert!((span(&deeper).depth_mm - 9.0).abs() < 1e-9);
    assert!(span(&deeper).top_mm.abs() < 1e-9);
    let (rows, _) = below(&deeper);
    assert!(
        near(&rows, &levels(&[9.0, 6.0, 4.5, 3.0, 1.5, 0.0])),
        "{rows:?}"
    );
    let key = contour(&project).rows[5].key.clone();
    let higher = change(
        &project,
        ContourEdit::BelowTop {
            key: Some(key),
            below_top_mm: -1.0,
        },
    )
    .unwrap();
    assert!((span(&higher).top_mm + 1.0).abs() < 1e-9);
    let (rows, _) = below(&higher);
    assert!(
        near(&rows, &levels(&[7.5, 6.0, 4.5, 3.0, 1.5, -1.0])),
        "{rows:?}"
    );
}

/// Acceptance 212: a custom height follows its region through a reorder,
/// and back through leave-out and include; Space evenly restores the
/// even spacing.
#[test]
fn a_custom_height_belongs_to_its_region() {
    let project = pond(Habit::Nested, false);
    let key = contour(&project).rows[2].key.clone();
    let custom = change(
        &project,
        ContourEdit::BelowTop {
            key: Some(key.clone()),
            below_top_mm: 5.5,
        },
    )
    .unwrap();
    let at = |p: &Project| {
        let k = contour(p).rows.iter().position(|r| r.key == key).unwrap();
        below(p).0[k]
    };
    let reversed = change(&custom, ContourEdit::ReverseOrder).unwrap();
    assert_eq!(at(&reversed).map(|v| (v * 1e6).round()), Some(5.5e6));
    let out = change(
        &custom,
        ContourEdit::Include {
            key: key.clone(),
            include: false,
        },
    )
    .unwrap();
    assert_eq!(at(&out), None);
    let back = change(
        &out,
        ContourEdit::Include {
            key: key.clone(),
            include: true,
        },
    )
    .unwrap();
    assert_eq!(at(&back).map(|v| (v * 1e6).round()), Some(5.5e6));
    let even = change(&back, ContourEdit::SpaceEvenly).unwrap();
    assert!(!contour(&even).custom);
    assert!(near(&below(&even).0, &below(&project).0));
}

/// Acceptance 212: leaving one out shows the one beneath and spaces the
/// rest; Reverse order changes which region covers which, and Invert
/// does not. The last region cannot be left out.
#[test]
fn leaving_out_and_reversing() {
    let project = pond(Habit::Nested, false);
    // The innermost curve left out: the one beneath shows there, and
    // five levels share the Depth.
    let key = contour(&project).rows[5].key.clone();
    let out = change(
        &project,
        ContourEdit::Include {
            key,
            include: false,
        },
    )
    .unwrap();
    let (rows, _) = below(&out);
    assert!(near(
        &rows,
        &[
            Some(7.5),
            Some(5.625),
            Some(3.75),
            Some(1.875),
            Some(0.0),
            None
        ]
    ));
    let middle = |p: &Project| {
        let model = p.models.last().unwrap();
        let inst = p.instances.last().unwrap();
        let (top, bottom) = (inst.z_top_mm.unwrap(), inst.z_bottom_mm.unwrap());
        model
            .local_terraces()
            .unwrap()
            .unwrap()
            .placed(inst.transform, |f| bottom + f * (top - bottom))
            .unwrap()
            .height_at(Point::new(100.0, 70.0))
    };
    assert!((middle(&out) - THICKNESS_MM).abs() < 1e-9);
    // Reversed, the page is painted last and covers the whole drawing.
    let reversed = change(&project, ContourEdit::ReverseOrder).unwrap();
    assert!((middle(&project) - 18.0).abs() < 1e-9);
    assert!((middle(&reversed) - 18.0).abs() < 1e-9);
    let edge = |p: &Project| {
        let model = p.models.last().unwrap();
        let inst = p.instances.last().unwrap();
        let (top, bottom) = (inst.z_top_mm.unwrap(), inst.z_bottom_mm.unwrap());
        model
            .local_terraces()
            .unwrap()
            .unwrap()
            .placed(inst.transform, |f| bottom + f * (top - bottom))
            .unwrap()
            .height_at(Point::new(30.0, 70.0))
    };
    assert!((edge(&project) - 10.5).abs() < 1e-9);
    assert!((edge(&reversed) - 18.0).abs() < 1e-9, "{}", edge(&reversed));
    // Every region but one left out, then that one: refused.
    let mut only = project.clone();
    let keys: Vec<String> = contour(&project)
        .rows
        .iter()
        .map(|r| r.key.clone())
        .collect();
    for key in &keys[1..] {
        only = change(
            &only,
            ContourEdit::Include {
                key: key.clone(),
                include: false,
            },
        )
        .unwrap();
    }
    assert!(matches!(
        change(
            &only,
            ContourEdit::Include {
                key: keys[0].clone(),
                include: false,
            },
        ),
        Err(JobError::ContourRegion { .. })
    ));
}

/// Capability 174: Group by stays changeable; a negative Band margin is
/// refused; a margin remakes the outline; the Rest follows Invert until
/// set, and once set stays.
#[test]
fn group_by_margin_and_rest_are_edits() {
    let project = pond(Habit::Nested, false);
    let by_path = change(&project, ContourEdit::GroupBy(GroupBy::Path)).unwrap();
    assert_eq!(contour(&by_path).group_by, GroupBy::Path);
    assert_eq!(contour(&by_path).rows.len(), 6);
    let back = change(&by_path, ContourEdit::GroupBy(GroupBy::Colour)).unwrap();
    assert_eq!(contour(&back).rows, contour(&project).rows);
    assert!(matches!(
        change(&project, ContourEdit::Margin(-1.0)),
        Err(JobError::ModelSetting { .. })
    ));
    // The pond's page covers its drawing: a margin reaches past it.
    let banded = change(&project, ContourEdit::Margin(3.0)).unwrap();
    let outline = |p: &Project| {
        p.definitions
            .values()
            .find(|d| d.model.is_some())
            .unwrap()
            .profiles
            .iter()
            .filter_map(dc_geometry::Polyline::bounds)
            .reduce(|a, b| a.including(b.min).including(b.max))
            .unwrap()
    };
    assert!(
        (outline(&banded).min.x + 3.0).abs() < 1e-3,
        "{:?}",
        outline(&banded)
    );
    assert!((outline(&project).min.x).abs() < 1e-3);
    let set = change(&project, ContourEdit::Rest(RestLevel::Bottom)).unwrap();
    let (model, _) = ids(&set);
    let inverted = edit(&set, &model, &ModelEdit::Invert).unwrap();
    assert_eq!(contour(&inverted).rest_level(), RestLevel::Bottom);
}

/// Capability 187: an `.eps`, `.ps` or `.dxf` given as a model is
/// refused by its name, the message naming SVG and the route; anything
/// else is not.
#[test]
fn eps_and_dxf_are_refused_by_name() {
    for name in ["lake.eps", "LAKE.EPS", "lake.ps", "lake.dxf"] {
        let refused = model_format_refused(name).expect(name).to_string();
        assert!(refused.contains(name), "{refused}");
        assert!(refused.contains("SVG"), "{refused}");
        assert!(refused.contains("Inkscape"), "{refused}");
    }
    assert!(
        model_format_refused("lake.dxf")
            .unwrap()
            .to_string()
            .contains("Add Drawing")
    );
    for name in ["lake.svg", "lake.stl", "lake.png", "eps", ".dxf"] {
        assert!(model_format_refused(name).is_none(), "{name}");
    }
}

/// Capability 173: files sort by their names naturally.
#[test]
fn files_sort_naturally() {
    let names: Vec<String> = ["L10.svg", "L2.svg", "l1.svg", "L9.svg"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let order: Vec<&str> = natural_order(&names)
        .into_iter()
        .map(|k| names[k].as_str())
        .collect();
    assert_eq!(order, ["l1.svg", "L2.svg", "L9.svg", "L10.svg"]);
}

/// A two-sided project holds a contour heightmap as a picture
/// heightmap: from below it is its flat base.
#[test]
fn from_below_a_contour_heightmap_is_its_flat_base() {
    let project = pond(Habit::Nested, false);
    let mut model = project.models.last().unwrap().clone();
    model.seen_from = dc_project::Face::Bottom;
    let terraces = model.local_terraces().unwrap().unwrap();
    for p in [
        Point::new(100.0, 70.0),
        Point::new(30.0, 70.0),
        Point::new(5.0, 5.0),
    ] {
        assert!((terraces.height_at(p) - 1.0).abs() < 1e-12, "{p:?}");
    }
}
