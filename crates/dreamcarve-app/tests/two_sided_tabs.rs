// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tabs on drawn shapes in a two-sided project, in the window
//! (`docs/specs/phase-7/twins-and-through.md`, capabilities 235 and 237,
//! acceptance 263; slice 66), through the accessibility tree on egui's
//! CPU harness: a drawn shape's Properties have **Tabs** with *Add
//! evenly*; a tab's Properties have Width, Shape and Thickness, the
//! bridge both sides leave, and no Height; the Profile editor has no tab
//! request, only the line that says tabs are the shape's. The model under
//! it is `dc-app`'s `tests/two_sided_tabs.rs`.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use std::path::{Path, PathBuf};

use common::{
    QueuedDialogs, copy_fixture, go_to, harness, options, run_or_settle, scratch, settle,
};
use dc_app::Selection;
use dc_project::{Depth, Flip, InstanceId, Operation, OperationId, Sides};
use dreamcarve_app::Shell;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

type H = Harness<'static, Shell>;

/// The plaque in 12 mm stock cut from two sides, its outline `i1` cut
/// out by twin Profiles *To the middle* (`op4` and its twin) with no tab
/// request, written in `dir`.
fn twins(dir: &Path) -> PathBuf {
    let path = copy_fixture("plaque.dcv", dir);
    let mut project = dc_project::load(&std::fs::read(&path).unwrap())
        .unwrap()
        .project;
    project.stock.thickness_mm = Some(12.0);
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    for op in &mut project.operations {
        if let Operation::Profile(p) = op {
            p.tabs = None;
            p.depth = Some(Depth::Middle);
            p.through_cut_allowance_mm = 0.15;
        }
    }
    let project = dc_job::twins::copy_to_other_side(&project, &OperationId::new("op4"), true)
        .unwrap()
        .0;
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    path
}

/// The window on `project`, settled, on the Design step.
fn window(dir: &Path, project: PathBuf) -> H {
    let dialogs = QueuedDialogs::default();
    let mut h = harness(
        options(&dir.join("config"), Some(project), &dialogs),
        1440.0,
        1000.0,
    );
    settle(&mut h);
    go_to(&mut h, "Design");
    settle(&mut h);
    h
}

fn says(h: &H, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

/// The outline's Properties have **Tabs**; *Add evenly* adds four tabs
/// of the shape, one undo step; one selected, its Properties show Width,
/// Shape and Thickness, *Leaves a bridge of 3.00 mm* with the twins that
/// leave it, and no Height.
#[test]
fn a_drawn_shapes_tabs_in_the_window() {
    let dir = scratch("two-sided-drawn-tabs");
    let mut h = window(&dir, twins(&dir));
    h.state_mut()
        .app_mut()
        .select(Selection::Instances(vec![InstanceId::new("i1")]));
    settle(&mut h);
    assert!(says(&h, "No tabs yet"), "the shape's Tabs group");
    h.get_by_role_and_label(Role::Button, "Add evenly").click();
    run_or_settle(&mut h);
    settle(&mut h);
    let tabs: Vec<_> = h
        .state()
        .app()
        .project()
        .model_tabs
        .iter()
        .map(|t| t.id.clone())
        .collect();
    assert_eq!(tabs.len(), 4);
    assert!(says(&h, "4 tabs"));

    h.state_mut()
        .app_mut()
        .select(Selection::Tabs(vec![tabs[0].clone()]));
    settle(&mut h);
    for label in ["Width", "Shape", "Thickness"] {
        assert!(
            h.query_all_by_label(label).next().is_some(),
            "no {label} in the tab's Properties"
        );
    }
    assert!(
        h.query_all_by_label("Height").next().is_none(),
        "a two-sided tab has no Height"
    );
    assert!(
        says(
            &h,
            "Leaves a bridge of 3.00 mm: Cut out (top), Cut out (bottom)."
        ),
        "the bridge both sides leave"
    );

    // The Profile's editor: no tab request, the line and Place tabs.
    go_to(&mut h, "Operations");
    h.state_mut().app_mut().edit(Some(OperationId::new("op4")));
    settle(&mut h);
    assert!(says(&h, "In a two-sided project, tabs belong to the shape"));
    assert!(h.query_all_by_label("Tab request").next().is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}
