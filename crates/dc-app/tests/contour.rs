// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A contour heightmap in the model flow (contour heightmap addendum,
//! slice 41; capability 180, acceptance 219): the model entry points
//! read an SVG as one, a dropped SVG stays a drawing; the sheet's
//! choices, its Problems and *Add*; Properties' rows, each edit one undo
//! step; and the solid the window draws, from the regions.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use common::{fixture, read};
use dc_app::import::{DrawingFormat, FileKind, ModelImport, Purpose};
use dc_app::test_support::Harness;
use dc_app::{Command, Selection, Strings};
use dc_geometry::Point;
use dc_import::model::ModelFormat;
use dc_job::model::{ContourEdit, ModelEdit};
use dc_project::test_support::sample_project;
use dc_project::{GroupBy, InstanceId, ModelShape, Project, RestLevel};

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

fn pond_sheet() -> ModelImport {
    let name = "pond-nested-mm.svg";
    let bytes = read(&fixture(&format!("contour/{name}")));
    let format = FileKind::as_model(name).expect("an SVG is a model to the model entry points");
    assert_eq!(format, ModelFormat::Svg);
    ModelImport::open(format, name, &bytes, None, Purpose::Import)
}

/// Capability 180: the model entry points read an SVG as a contour
/// heightmap, Top 0, Depth 6, going up, every region included and spaced
/// evenly; the drop and the drawing entry points keep reading it as a
/// drawing.
#[test]
fn an_svg_given_as_a_model_opens_as_a_contour_heightmap() {
    assert_eq!(
        FileKind::of("pond.svg"),
        Some(FileKind::Drawing(DrawingFormat::Svg))
    );
    let strings = Strings::english();
    let sheet = pond_sheet();
    assert!(sheet.is_contour() && sheet.is_read());
    assert_eq!(sheet.top_mm(), Some(0.0));
    assert_eq!(sheet.depth_mm(), Some(6.0));
    assert!(!sheet.inverted());
    assert_eq!(sheet.contour_group_by(), Some(GroupBy::Colour));
    assert_eq!(sheet.contour_rest(), Some(RestLevel::Bottom));
    let facts = sheet.facts(&strings, dc_project::Units::Mm);
    assert!(
        facts.starts_with("SVG · 1 file · 200 × 140 mm · 6 regions"),
        "{facts}"
    );
    let project = stock();
    let shown = sheet
        .contour_shown(&strings, dc_project::Units::Mm, &project)
        .expect("rows");
    assert_eq!(shown.regions.len(), 6);
    assert!(!shown.custom);
    assert_eq!(shown.summary, "6 regions, spaced evenly");
    assert_eq!(sheet.blocked(&strings, &project), None);
    let placed = sheet.placed(&project).expect("placed");
    assert!(matches!(placed.models[0].shape, ModelShape::Contour(_)));
    // Its preview is the solid from the regions.
    assert!(sheet.preview_mesh().is_some());
    assert!(sheet.preview().is_some());
}

/// Acceptance 215 and S31: a Depth through the stock's bottom is the
/// sheet's error, *Add* disabled with it as the reason, never clamped;
/// a negative margin is refused at its field and changes nothing.
#[test]
fn the_sheet_shows_problems_and_refusals() {
    let strings = Strings::english();
    let project = stock();
    let mut sheet = pond_sheet();
    sheet.set_depth_mm(Some(20.0));
    let blocked = sheet.blocked(&strings, &project).expect("blocked");
    assert!(
        blocked.reason.contains("outside the stock"),
        "{}",
        blocked.reason
    );
    let shown = sheet
        .contour_shown(&strings, dc_project::Units::Mm, &project)
        .expect("rows");
    assert!(
        shown.regions.iter().any(|r| !r.problems.is_empty()),
        "the level past the stock is at its row"
    );
    sheet.set_depth_mm(Some(7.5));
    assert_eq!(sheet.blocked(&strings, &project), None);
    let before = sheet.clone();
    assert!(sheet.change_contour(&ContourEdit::Margin(-1.0)).is_err());
    assert_eq!(sheet, before);
}

/// Capability 174: the sheet's choices are the edits Properties makes.
/// Invert turns the levels over, a custom height turns custom spacing
/// on, Space evenly turns it off.
#[test]
fn the_sheets_choices_are_the_models_edits() {
    let strings = Strings::english();
    let project = stock();
    let mut sheet = pond_sheet();
    sheet.set_depth_mm(Some(7.5));
    let below = |sheet: &ModelImport| -> Vec<String> {
        sheet
            .contour_shown(&strings, dc_project::Units::Mm, &project)
            .unwrap()
            .regions
            .iter()
            .map(|r| r.below_top.clone())
            .collect()
    };
    assert_eq!(below(&sheet), ["7.5", "6", "4.5", "3", "1.5", "0"]);
    sheet.set_inverted(true);
    assert_eq!(below(&sheet), ["0", "1.5", "3", "4.5", "6", "7.5"]);
    let key = sheet.contour_table().unwrap().rows[2].key.clone();
    sheet
        .change_contour(&ContourEdit::BelowTop {
            key: Some(key),
            below_top_mm: 2.0,
        })
        .unwrap();
    assert_eq!(below(&sheet), ["0", "1.5", "2", "4.5", "6", "7.5"]);
    assert!(sheet.contour_table().unwrap().custom);
    sheet.change_contour(&ContourEdit::SpaceEvenly).unwrap();
    assert!(!sheet.contour_table().unwrap().custom);
}

/// Acceptance 219: once added, Properties show a contour heightmap's
/// rows; each change is one undo step with a name.
#[test]
fn properties_show_the_rows_and_each_edit_is_one_undo_step() {
    let project = stock();
    let mut sheet = pond_sheet();
    sheet.set_depth_mm(Some(7.5));
    let placed = sheet.placed(&project).unwrap();
    let mut harness = Harness::from_project(project);
    harness.run(Command::AddModels(placed)).expect("added");
    let instance = harness.app.project().instances.last().unwrap().id.clone();
    let model = harness.app.project().models.last().unwrap().id.clone();
    harness
        .app
        .select(Selection::Instances(vec![instance.clone()]));
    let section = dc_app::models::section(&harness.app, &instance).expect("a section");
    assert_eq!(section.title, "Contour heightmap");
    let rows = section.contour.as_ref().expect("contour rows");
    assert_eq!(rows.depth.text, "7.5");
    assert_eq!(rows.shown.regions.len(), 6);
    for (change, label) in [
        (
            ContourEdit::GroupBy(GroupBy::Path),
            "Set Group by of “pond-nested-mm”",
        ),
        (
            ContourEdit::Margin(2.0),
            "Set band margin of “pond-nested-mm”",
        ),
        (
            ContourEdit::Rest(RestLevel::Top),
            "Set the rest of “pond-nested-mm”",
        ),
        (
            ContourEdit::ReverseOrder,
            "Reorder the regions of “pond-nested-mm”",
        ),
    ] {
        let before = harness.app.project().clone();
        harness
            .run(Command::SetModel {
                id: model.clone(),
                edit: ModelEdit::Contour {
                    instance: instance.clone(),
                    change,
                },
            })
            .expect("changed");
        assert_eq!(harness.app.undo_label(), Some(label));
        harness.app.undo();
        assert_eq!(harness.app.project(), &before);
    }
    // Typed in Properties: the margin, through its field.
    let command = dc_app::models::typed(
        &harness.app,
        &section,
        dc_app::models::ModelField::Margin,
        "3",
        false,
    )
    .expect("a command");
    harness.run(command).expect("a margin");
    let ModelShape::Contour(contour) = &harness.app.project().models.last().unwrap().shape else {
        panic!("a contour heightmap");
    };
    assert!((contour.margin_mm - 3.0).abs() < 1e-12);
}

/// Capability 180: the solid the Viewport and Simulate draw is the
/// regions': its tops at the levels' heights (fractions of the model's
/// height), every wall upright.
#[test]
fn the_drawn_solid_is_the_regions() {
    let project = stock();
    let mut sheet = pond_sheet();
    sheet.set_depth_mm(Some(7.5));
    let placed = sheet.placed(&project).unwrap();
    let model = &placed.models[0];
    let solid = dc_app::sim::model_surface(model).expect("a solid");
    let terraces = model.local_terraces().unwrap().unwrap();
    let p = solid.positions();
    let mut tops = 0;
    for [a, b, c] in solid.triangles() {
        let (a, b, c) = (p[*a as usize], p[*b as usize], p[*c as usize]);
        if (a.z - b.z).abs() < 1e-12 && (a.z - c.z).abs() < 1e-12 && a.z > 0.0 {
            let middle = Point::new((a.x + b.x + c.x) / 3.0, (a.y + b.y + c.y) / 3.0);
            assert!((terraces.height_at(middle) - a.z).abs() < 1e-9);
            tops += 1;
        }
    }
    assert!(tops > 100, "{tops}");
    let _ = InstanceId::new("unused");
}
