// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 6, acceptance 158a's safety part (capability 127a, after the
//! maintainer's request of 2026-12-01): copies of a shape cut by a
//! Profile, made in the app by an array and by a kept mirror, linked or
//! each with an outline of its own, are cut in the program `export`
//! writes, every one of them, each within the emitted-motion rules
//! (`assert_safe`: nothing below the floor, every move at depth fed, the
//! operation starting and ending at or above safe Z, plunges at the
//! plunge rate).

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_app::array::{self, Array, Grid, GridSpacing};
use dc_app::mirror::{self, Line};
use dc_app::test_support::Harness;
use dc_app::{CopyLink, Strings};
use dc_cam::test_support::assert_safe;
use dc_geometry::{Point, Rect};
use dc_job::{MoveKind, ProgramSplit};
use dc_project::test_support::{profile_mut, sample_project, sample_tab};
use dc_project::{InstanceId, Operation, Project};

/// The sample's 50 × 30 rectangle `i1` at (10, 10) on a 300 × 200 stock,
/// cut out by its Profile with two tabs placed on it.
fn square() -> Project {
    let mut project = sample_project();
    project.stock.width_mm = 300.0;
    project.stock.height_mm = 200.0;
    profile_mut(&mut project).tabs = None;
    project.tabs = vec![
        sample_tab("tab1", 25.0, 0.0),
        sample_tab("tab2", 25.0, 30.0),
    ];
    project
}

/// Where `instance` lies, project space.
fn bounds_of(project: &Project, instance: &InstanceId) -> Rect {
    let placed = project
        .instances
        .iter()
        .find(|i| i.id == *instance)
        .unwrap_or_else(|| panic!("no instance {instance}"));
    placed
        .transform
        .apply_polyline(&project.definitions[&placed.definition].profiles[0])
        .unwrap()
        .bounds()
        .unwrap()
}

/// `project` exports with no error; every generated toolpath passes
/// `assert_safe`; and the Profile, which targets `copies` instances,
/// cuts round each of them: its moves at depth near each reach a tool
/// radius past each side of its box.
fn assert_every_copy_is_cut(project: &Project, copies: usize, case: &str) {
    let profile = match &project.operations[0] {
        Operation::Profile(op) => op.clone(),
        other => panic!("{case}: the first operation is the Profile: {other:?}"),
    };
    assert_eq!(
        profile.targets.len(),
        copies,
        "{case}: {:?}",
        profile.targets
    );
    assert_eq!(
        project.tabs.len(),
        2 * copies,
        "{case}: every copy has its tabs"
    );
    let built = dc_job::build(project, ProgramSplit::ProjectDefault, "2026-12-01");
    assert!(!built.findings.has_errors(), "{case}: {:?}", built.findings);
    assert!(!built.programs.is_empty(), "{case}: a program is written");
    let generated = built.generated.expect("every operation generated");
    for emitted in &generated {
        assert_safe(&emitted.toolpath, project, &emitted.op);
    }
    let cut = generated
        .iter()
        .find(|e| matches!(e.op, Operation::Profile(_)))
        .expect("the Profile is cut");
    let radius_mm = 6.35 / 2.0;
    let top_mm = project.stock.thickness_mm.unwrap();
    for target in &profile.targets {
        let b = bounds_of(project, target);
        let near = |p: Point| {
            p.x >= b.min.x - radius_mm - 0.05
                && p.x <= b.max.x + radius_mm + 0.05
                && p.y >= b.min.y - radius_mm - 0.05
                && p.y <= b.max.y + radius_mm + 0.05
        };
        let at_depth: Vec<Point> = cut
            .toolpath
            .moves
            .iter()
            .filter(|m| !matches!(m.kind, MoveKind::Rapid) && m.to.z < top_mm - 1e-6)
            .map(|m| Point::new(m.to.x, m.to.y))
            .filter(|p| near(*p))
            .collect();
        assert!(!at_depth.is_empty(), "{case}: {target} is cut");
        let reach = |of: fn(&Point) -> f64| {
            at_depth
                .iter()
                .map(of)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                    (lo.min(v), hi.max(v))
                })
        };
        let (min_x, max_x) = reach(|p| p.x);
        let (min_y, max_y) = reach(|p| p.y);
        for (got, want, side) in [
            (min_x, b.min.x - radius_mm, "left"),
            (max_x, b.max.x + radius_mm, "right"),
            (min_y, b.min.y - radius_mm, "bottom"),
            (max_y, b.max.y + radius_mm, "top"),
        ] {
            assert!(
                (got - want).abs() < 0.01,
                "{case}: {target}'s {side} side cut at {got}, not {want}"
            );
        }
    }
}

/// An array of three, linked and not: the Profile cuts all three, safely.
#[test]
fn an_arrayed_square_is_cut_at_every_copy() {
    for link in [CopyLink::Linked, CopyLink::Own] {
        let mut harness = Harness::from_project(square());
        let grid = Array::Grid(Grid {
            columns: 3,
            rows: 1,
            x_mm: 70.0,
            y_mm: 0.0,
            spacing: GridSpacing::Pitch,
        });
        let command = array::command(
            harness.app.project(),
            &Strings::english(),
            &[InstanceId::new("i1")],
            &grid,
            link,
        )
        .unwrap();
        harness.run(command).unwrap();
        assert_every_copy_is_cut(harness.app.project(), 3, &format!("array, {link:?}"));
    }
}

/// A kept mirror, linked and not: the Profile cuts the square and its
/// mirror image, safely.
#[test]
fn a_mirrored_square_is_cut_at_both() {
    for link in [CopyLink::Linked, CopyLink::Own] {
        let mut harness = Harness::from_project(square());
        let line = Line::new(Point::new(70.0, 0.0), Point::new(70.0, 10.0)).unwrap();
        let arranged = mirror::mirror(
            harness.app.project(),
            &[InstanceId::new("i1")],
            0,
            line,
            true,
            link,
        )
        .unwrap();
        harness.run(arranged.command).unwrap();
        assert_every_copy_is_cut(harness.app.project(), 2, &format!("mirror, {link:?}"));
    }
}
