// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Updating a contour heightmap from its file or files (contour
//! heightmap addendum, slice 42; capability 179, acceptance 216): the
//! regions matched by key keep every setting; a region added is placed
//! by the file's order, spaced with the rest when even and at the height
//! of the one beneath when custom; a region gone is listed, its custom
//! height named; one file of several updates its own paths and its own
//! fingerprint; following takes only an update whose keys match.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_import::contour::pond::{self, Habit, PageUnits, Pond};
use dc_import::contour::read_regions;
use dc_job::model::{
    ContourChoice, ContourEdit, ContourFile, ModelEdit, Reread, SourceFile, SourceStamp, Span, add,
    apply_update, edit, place_contour, region_table, update,
};
use dc_project::test_support::sample_project;
use dc_project::{ContourModel, ModelShape, Project};

fn stock() -> Project {
    let mut project = sample_project();
    project.operations.clear();
    project.instances.clear();
    project.definitions.clear();
    project.tabs.clear();
    project.stock.width_mm = 200.0;
    project.stock.height_mm = 140.0;
    project.stock.thickness_mm = Some(18.0);
    project
}

fn nested() -> String {
    pond::pond_svg(&Pond {
        habit: Habit::Nested,
        units: PageUnits::Mm,
    })
}

fn file(name: &str, text: &str, k: u32) -> ContourFile {
    ContourFile {
        name: name.into(),
        read: read_regions(text.as_bytes(), k).unwrap().0,
        source: Some(SourceFile {
            path: name.into(),
            stamp: SourceStamp::of(text.as_bytes()),
        }),
    }
}

fn placed(files: &[ContourFile]) -> Project {
    let project = stock();
    let placed = place_contour(
        &project,
        files,
        &ContourChoice {
            name: "Pond".into(),
            group_by: None,
            top_mm: 0.0,
            depth_mm: 7.5,
            inverted: true,
            margin_mm: 0.0,
            rest: None,
            width_mm: None,
        },
    )
    .unwrap();
    add(&project, &placed).unwrap()
}

fn contour(project: &Project) -> &ContourModel {
    match &project.models.last().unwrap().shape {
        ModelShape::Contour(contour) => contour,
        _ => panic!("not a contour heightmap"),
    }
}

/// `project` with custom heights: the third region 1 mm deeper.
fn customised(project: &Project) -> Project {
    let model = project.models.last().unwrap().id.clone();
    let instance = project.instances.last().unwrap().id.clone();
    let key = contour(project).rows[2].key.clone();
    edit(
        project,
        &model,
        &ModelEdit::Contour {
            instance,
            change: ContourEdit::BelowTop {
                key: Some(key),
                below_top_mm: 4.0,
            },
        },
    )
    .unwrap()
}

fn reread(project: &Project, path: &str, text: &str) -> dc_job::model::Update {
    let read = read_regions(text.as_bytes(), 0).unwrap().0;
    update(
        project,
        path,
        &Reread::Contour(read),
        SourceStamp::of(text.as_bytes()),
    )
    .unwrap()
}

fn below(project: &Project) -> Vec<Option<f64>> {
    let inst = project.instances.last().unwrap();
    let (top, bottom) = (inst.z_top_mm.unwrap(), inst.z_bottom_mm.unwrap());
    region_table(
        contour(project),
        Span {
            top_mm: 18.0 - top,
            depth_mm: top - bottom,
        },
    )
    .unwrap()
    .rows
    .iter()
    .map(|r| r.below_top_mm.map(|v| (v * 1e6).round() / 1e6))
    .collect()
}

/// Acceptance 216: the SVG regenerated with one curve moved keeps Invert,
/// Top, Depth and every custom height, and says *regions changed: 1 of
/// 6*; its keys match, so following may take it.
#[test]
fn a_moved_curve_keeps_every_setting() {
    let text = nested();
    let project = customised(&placed(&[file("pond.svg", &text, 0)]));
    assert!(reread(&project, "pond.svg", &text).changes.is_empty());
    let moved = text.replace(
        "<path id=\"band-3\"",
        "<path transform=\"translate(0.5 0)\" id=\"band-3\"",
    );
    let found = reread(&project, "pond.svg", &moved);
    assert_eq!(found.changes.len(), 1);
    assert!(found.keys_match());
    let line = found.changes[0].line();
    assert!(line.contains("regions changed: 1 of 6"), "{line}");
    let after = apply_update(&project, &found).unwrap();
    assert_eq!(below(&after), below(&project));
    assert!(contour(&after).custom && contour(&after).inverted);
    assert_eq!(
        after
            .models
            .last()
            .unwrap()
            .source
            .as_ref()
            .unwrap()
            .fnv1a_64,
        SourceStamp::of(moved.as_bytes()).hex()
    );
}

/// Acceptance 216: a region added is placed by the file's order: spaced
/// with the rest while the spacing is even; with custom heights, at the
/// height of the region beneath it, said in the line. The keys no longer
/// match: following offers it, never takes it.
#[test]
fn an_added_region_is_placed_by_the_files_order() {
    let text = nested();
    let added = text.replace(
        "</g>",
        "<path id=\"isle\" style=\"fill:#ff0000\" d=\"M95 60 L105 60 L105 70 L95 70 Z\"/>\n</g>",
    );
    let even = placed(&[file("pond.svg", &text, 0)]);
    let found = reread(&even, "pond.svg", &added);
    assert!(!found.keys_match());
    let line = found.changes[0].line();
    assert!(line.contains("added: #ff0000"), "{line}");
    let after = apply_update(&even, &found).unwrap();
    assert_eq!(contour(&after).rows.len(), 7);
    assert_eq!(contour(&after).rows[6].key, "#ff0000");
    assert_eq!(
        below(&after),
        [0.0, 1.25, 2.5, 3.75, 5.0, 6.25, 7.5].map(Some)
    );
    let custom = customised(&even);
    let after = apply_update(&custom, &reread(&custom, "pond.svg", &added)).unwrap();
    let rows = below(&after);
    assert_eq!(rows[6], rows[5], "{rows:?}");
}

/// Acceptance 216: a region removed is listed, its custom height named;
/// the regions left keep theirs.
#[test]
fn a_removed_region_is_listed() {
    let text = nested();
    let removed: String = text
        .lines()
        .filter(|l| !l.contains("id=\"band-2\""))
        .map(|l| format!("{l}\n"))
        .collect();
    let custom = customised(&placed(&[file("pond.svg", &text, 0)]));
    let gone_key = contour(&custom).rows[2].key.clone();
    let found = reread(&custom, "pond.svg", &removed);
    assert!(!found.keys_match());
    let line = found.changes[0].line();
    assert!(
        line.contains(&format!("gone: {gone_key} (its custom height)")),
        "{line}"
    );
    let after = apply_update(&custom, &found).unwrap();
    assert_eq!(contour(&after).rows.len(), 5);
    let mut before = below(&custom);
    before.remove(2);
    assert_eq!(below(&after), before);
}

/// Capability 173: one file of several is read again alone; its own
/// paths and its own fingerprint change, the others' stay.
#[test]
fn one_file_of_several_updates_its_own_paths() {
    let layers = pond::pond_layer_svgs(&Pond {
        habit: Habit::Stacked,
        units: PageUnits::Mm,
    });
    let files: Vec<ContourFile> = layers
        .iter()
        .enumerate()
        .map(|(k, (name, text))| file(name, text, u32::try_from(k).unwrap()))
        .collect();
    let project = placed(&files);
    let (name, text) = &layers[2];
    let moved = text.replacen("<path ", "<path transform=\"translate(0.5 0)\" ", 1);
    let found = reread(&project, name, &moved);
    assert_eq!(found.changes.len(), 1);
    assert!(found.keys_match());
    let after = apply_update(&project, &found).unwrap();
    let more = &contour(&after).more_sources;
    assert_eq!(more[1].path, *name);
    assert_eq!(more[1].fnv1a_64, SourceStamp::of(moved.as_bytes()).hex());
    assert_eq!(more[0], contour(&project).more_sources[0]);
    assert_eq!(
        after.models.last().unwrap().source,
        project.models.last().unwrap().source
    );
}
