// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What a Surface Rough could not reach, in the window
//! (`docs/specs/phase-7/rest-rough.md`, capabilities 244 to 246,
//! acceptance 275), driven through the accessibility tree on egui's CPU
//! harness: a rough of a map with two coves off a basin, 2.54 and 5.7 mm
//! wide, which a 1/4 in end mill cannot enter. Its panel says
//! what it left unreached; *Add rest rough* lists each smaller bit with
//! the share of that its rest rough would reach, and a bit chosen there
//! makes the rest rough.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use std::path::PathBuf;

use common::{QueuedDialogs, fixture, harness, open_operation, options, scratch, settle};
use dc_app::editor::Group;
use dc_app::operations::Kind;
use dc_app::reach::Shown;
use dc_project::{
    Boundary, ClearanceStrategy, CutDirection, Entry, Face, Operation, OperationId, SurfaceOrder,
    SurfaceRoughOp, Tool, ToolId,
};
use dreamcarve_app::Shell;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

type H = Harness<'static, Shell>;

/// A map 60 × 40 mm, going down 4 mm from the stock's top: a basin
/// with two coves off its upper shore, 2.54 and 5.7 mm wide (0.4 and 0.9
/// times the 1/4 end mill), which that mill cannot enter.
fn map_svg() -> String {
    let h = 40.0;
    let rect = |(x0, y0, x1, y1): (f64, f64, f64, f64)| {
        format!(
            "M{x0} {} L{x1} {} L{x1} {} L{x0} {} Z",
            h - y0,
            h - y0,
            h - y1,
            h - y1
        )
    };
    let d = [
        (5.0, 5.0, 55.0, 25.0),
        (15.0, 23.0, 17.54, 33.0),
        (35.0, 23.0, 40.7, 33.0),
    ]
    .map(rect)
    .join(" ");
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"60mm\" height=\"40mm\" viewBox=\"0 0 60 40\">\n<rect x=\"0\" y=\"0\" width=\"60\" height=\"40\" fill=\"#808080\"/>\n<path fill=\"#103070\" fill-rule=\"nonzero\" d=\"{d}\"/>\n</svg>\n"
    )
}

/// The plaque's stock, 18 mm thick, with the map on it, roughed by `o1`
/// *Rough* with the plaque's 1/4 end mill to the model's edge, 0.3 mm
/// left each way; with its 1/8 end mill and a 1/16 one, `t6`.
fn slotted(dir: &std::path::Path) -> PathBuf {
    let bytes = std::fs::read(fixture("plaque.dcv")).unwrap();
    let mut project = dc_project::load(&bytes).unwrap().project;
    project.operations.clear();
    project.tabs.clear();
    project.instances.clear();
    project.definitions.clear();
    project.stock.thickness_mm = Some(18.0);
    let (read, _) = dc_import::contour::read_regions(map_svg().as_bytes(), 0).unwrap();
    let placed = dc_job::model::place_contour(
        &project,
        &[dc_job::model::ContourFile {
            name: "map.svg".into(),
            read,
            source: None,
        }],
        &dc_job::model::ContourChoice {
            name: "Map".into(),
            group_by: None,
            top_mm: 0.0,
            depth_mm: 4.0,
            inverted: true,
            margin_mm: 0.0,
            rest: None,
            width_mm: None,
        },
    )
    .unwrap();
    let mut project = dc_job::model::add(&project, &placed).unwrap();
    let instance = project.instances.last_mut().expect("the map");
    instance.transform = instance
        .transform
        .then(dc_geometry::Transform::translate(20.0, 20.0));
    let target = instance.id.clone();
    let mill = project
        .tools
        .iter()
        .find(|t| t.name == "1/4 end mill")
        .expect("the plaque's 1/4 end mill")
        .clone();
    project.tools.push(Tool {
        id: ToolId::new("t6"),
        name: "1/16 end mill".into(),
        number: None,
        diameter_mm: 1.5875,
        ..mill.clone()
    });
    project
        .operations
        .push(Operation::SurfaceRough(SurfaceRoughOp {
            twin: None,
            id: OperationId::new("o1"),
            name: "Rough".into(),
            enabled: true,
            targets: vec![target],
            tool: mill.id.clone(),
            step_down_mm: Some(6.0),
            step_over_fraction: Some(0.4),
            clearance: ClearanceStrategy::Offset,
            direction: CutDirection::Conventional,
            order: SurfaceOrder::ByArea,
            leave_radial_mm: 0.3,
            leave_axial_mm: 0.3,
            entry: Entry::Plunge,
            boundary: Boundary::ToModelEdge,
            safe_z_mm: 5.0,
            face: Face::Top,
            past_edge_mm: 0.0,
            rest_of: None,
            stop_after: None,
        }));
    let path = dir.join("slotted.dcv");
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    path
}

/// [`slotted`] with the rough's end mill 200 mm wide, which fits
/// nowhere on the map: the rough cuts nothing.
fn too_wide(dir: &std::path::Path) -> PathBuf {
    let bytes = std::fs::read(slotted(dir)).unwrap();
    let mut project = dc_project::load(&bytes).unwrap().project;
    let tool = project
        .tools
        .iter_mut()
        .find(|t| t.name == "1/4 end mill")
        .expect("the rough's end mill");
    tool.diameter_mm = 200.0;
    let path = dir.join("too_wide.dcv");
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    path
}

/// The window on [`slotted`], every group of a Surface Rough's panel
/// open, settled.
fn window(name: &str) -> H {
    window_on(name, slotted)
}

/// The window on the project `make` writes, every group of a Surface
/// Rough's panel open, settled.
fn window_on(name: &str, make: fn(&std::path::Path) -> PathBuf) -> H {
    let dir = scratch(name);
    let dialogs = QueuedDialogs::default();
    let mut h = harness(
        options(&dir.join("config"), Some(make(&dir)), &dialogs),
        1280.0,
        1400.0,
    );
    for group in Group::ALL {
        h.state_mut()
            .app_mut()
            .prefs_mut()
            .sections
            .insert(group.section(Kind::SurfaceRough), true);
    }
    settle(&mut h);
    h
}

/// Draws frames until nothing of what the rough could not reach is
/// being worked out.
fn reached(h: &mut H) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    h.step();
    while h.state().reach_busy() {
        assert!(std::time::Instant::now() < deadline, "the reach settles");
        std::thread::sleep(std::time::Duration::from_millis(10));
        h.step();
    }
    h.run();
}

/// Whether something's label is `label`.
fn has(h: &H, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

/// The read-out the app keeps for the rough.
fn read_out(h: &H) -> String {
    let app = h.state().app();
    let shown = app.reach_unreached(&OperationId::new("o1"));
    assert!(matches!(shown, Shown::Ready(_)), "{shown:?}");
    dc_app::reach::unreached_line(
        app.strings(),
        app.project().display_units,
        &Boundary::ToModelEdge,
        &shown,
    )
    .unwrap()
}

/// Acceptance 275 (capability 244): the rough's panel says, under Rest
/// of, what its bit left unreached: the coves and the corners.
#[test]
fn a_roughs_panel_says_what_it_left_unreached() {
    let mut h = window("reach_panel");
    open_operation(&mut h, "Rough");
    reached(&mut h);
    let line = read_out(&h);
    assert!(
        line.starts_with("Left unreached: ") && line.contains(" mm² in "),
        "{line}"
    );
    assert!(has(&h, &line), "the panel shows {line}");
}

/// Acceptance 281 (capability 280): the panel of a rough that cuts
/// nothing, *To the model's edge*, says so, and suggests *Around the
/// model*, not "Nothing left unreached".
#[test]
fn a_rough_that_cuts_nothing_says_so_in_its_panel() {
    let mut h = window_on("reach_nothing", too_wide);
    open_operation(&mut h, "Rough");
    reached(&mut h);
    let line = read_out(&h);
    assert_eq!(
        line,
        "This rough cuts nothing. Set Boundary to Around the model to cut round and between the models"
    );
    assert!(has(&h, &line), "the panel shows {line}");
    assert!(!has(&h, "Nothing left unreached"));
}

/// Acceptance 275 (capability 245): *Add rest rough* says what the rough
/// left, then lists the 1/8 and the 1/16 end mills, each with its share
/// of that, worked out while the list is open; choosing the 1/16 makes
/// the rest rough after the rough, one undo step.
#[test]
fn add_rest_rough_lists_each_smaller_bit_with_its_share() {
    let mut h = window("reach_menu");
    common::go_to(&mut h, "Operations");
    h.get_by_role_and_label(Role::ListItem, "Rough")
        .click_secondary();
    h.run();
    h.get_by_label("Add rest rough").click();
    h.run();
    reached(&mut h);
    let line = read_out(&h);
    assert!(has(&h, &line), "the list says {line}");
    let project = h.state().app().project().clone();
    let rough = OperationId::new("o1");
    let mut labels = Vec::new();
    for name in ["1/8 end mill", "1/16 end mill"] {
        let tool = project.tools.iter().find(|t| t.name == name).unwrap();
        let rest = dc_app::reach::rest_for(&project, &rough, &tool.id).unwrap();
        let Shown::Ready(percent) = h.state().app().reach_share(&rest, tool) else {
            panic!("{name}: {:?}", h.state().app().reach_share(&rest, tool));
        };
        let label = format!("{name}: {percent} % of what is left");
        assert!(has(&h, &label), "the list has {label}");
        labels.push((name, percent));
    }
    // The 1/8 fits the 5.7 mm cove and not the 2.54 mm one; the 1/16
    // both.
    assert!(labels[0].1 > 0 && labels[0].1 < labels[1].1, "{labels:?}");
    assert!(labels[1].1 >= 90, "{labels:?}");
    h.get_by_label(&format!("1/16 end mill: {} % of what is left", labels[1].1))
        .click();
    common::run_or_settle(&mut h);
    settle(&mut h);
    let app = h.state().app();
    assert_eq!(app.undo_label(), Some("Add rest rough of “Rough”"));
    let Some(Operation::SurfaceRough(rest)) = app.project().operations.get(1) else {
        panic!("the rest rough follows the rough");
    };
    assert_eq!(rest.rest_of, Some(rough));
    assert_eq!(rest.tool, ToolId::new("t6"));
}
