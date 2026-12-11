// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A carve on the model's surface (both-ways and carved-inlay addendum,
//! capabilities 205–208) meeting the rest of v0.7.1 on the joined line:
//! twins and depths from the stock (`twins-and-through.md`) and the
//! contour heightmap (`contour-heightmap.md`). A carve on the surface
//! cannot have a twin; an Inlay on a contour heightmap's terraces is
//! cut from the terrace it stands on, or refused by name where it meets
//! a step; the never-loose check finds the same with and without a
//! carve on the surface.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use common::DATE;
use dc_cam::test_support::relief::{MIDDLE, lens, place, star};
use dc_geometry::{Point, Transform};
use dc_import::contour::pond::{self, Habit, PageUnits, Pond};
use dc_import::contour::read_regions;
use dc_job::ProgramSplit;
use dc_job::model::{ContourChoice, ContourFile, add, place_contour};
use dc_job::twins::{TwinError, copy_to_other_side};
use dc_project::test_support::{
    sample_inlay, sample_project, sample_surface_finish, sample_surface_rough, sample_v_carve,
};
use dc_project::twin::TwinRefusal;
use dc_project::{
    Board, Boundary, ClearanceStrategy, ClearingPass, CutDirection, Entry, Flip, InlayOp,
    InlaySurface, InstanceId, Operation, OperationId, Project, Sides, SurfaceFinishOp,
    SurfaceRoughOp, ToolId, VCarveOp,
};

/// The Inlay's depth, mm.
const D_MM: f64 = 3.0;

/// A clearing pass of the 3.175 mm end mill `t5`.
fn clearing() -> Vec<ClearingPass> {
    vec![ClearingPass {
        tool: ToolId::new("t5"),
        strategy: ClearanceStrategy::Offset,
        direction: CutDirection::Climb,
        entry: Entry::Plunge,
    }]
}

/// An Inlay `inlay` of `star` on the surface of `models`, `D` deep, glue
/// gap 0.5 mm, with the 30° V-bit `t3` and the clearing pass.
fn inlay_on(models: Vec<InstanceId>) -> InlayOp {
    InlayOp {
        id: OperationId::new("inlay"),
        targets: vec![InstanceId::new("star")],
        tool: ToolId::new("t3"),
        depth_mm: Some(D_MM),
        glue_gap_mm: Some(0.5),
        plug_depth_mm: Some(3.0),
        margin_mm: Some(5.0),
        clearing: clearing(),
        step_over_fraction: Some(0.4),
        safe_z_mm: 5.0,
        surface: Some(InlaySurface {
            models,
            raise_mm: InlaySurface::RAISE_MM,
            margin_mm: None,
            clean_up_mm: None,
            flush_up: true,
        }),
        ..sample_inlay()
    }
}

/// The lens with the star on it, two-sided when `two`, and `carve`: a
/// V-Carve on the surface (`carve`) or an Inlay (`inlay`).
fn lens_star(two: bool, inlay: bool) -> Project {
    let mut project = lens();
    if two {
        project.stock.sides = Sides::Two {
            flip: Flip::LeftToRight,
        };
    }
    place(
        &mut project,
        "star",
        None,
        vec![star(Point::new(0.0, 0.0), 30.0)],
        Transform::translate(MIDDLE.x, MIDDLE.y),
        None,
    );
    let surface = vec![InstanceId::new("relief")];
    project.operations.push(if inlay {
        Operation::Inlay(inlay_on(surface))
    } else {
        Operation::VCarve(VCarveOp {
            id: OperationId::new("carve"),
            targets: vec![InstanceId::new("star")],
            tool: ToolId::new("t3"),
            flat_depth_mm: Some(D_MM),
            start_depth_mm: 0.0,
            surface_models: surface,
            clearing: clearing(),
            step_over_fraction: Some(0.4),
            safe_z_mm: 5.0,
            ..sample_v_carve()
        })
    });
    project
}

/// The joined v0.7.1: a V-Carve or an Inlay on the model's surface is
/// still a carve, and a carve cannot have a twin (twins addendum,
/// capability 191): *Copy to the other side* refuses it by name, and a
/// file that names a twin on one is `twin_kind_refused`.
#[test]
fn a_carve_on_the_surface_cannot_have_a_twin() {
    for (inlay, id) in [(false, "carve"), (true, "inlay")] {
        let project = lens_star(true, inlay);
        let err = copy_to_other_side(&project, &OperationId::new(id), true).unwrap_err();
        assert!(
            matches!(err, TwinError::Refused(TwinRefusal::MirrorImage { .. })),
            "{id}: {err:?}"
        );
        let mut named = project.clone();
        let rough = OperationId::new("rough");
        for op in &mut named.operations {
            match op {
                Operation::VCarve(carve) if carve.id.as_str() == id => {
                    carve.twin = Some(rough.clone());
                }
                Operation::Inlay(carve) if carve.id.as_str() == id => {
                    carve.twin = Some(rough.clone());
                }
                _ => {}
            }
        }
        let codes: Vec<&str> = dc_project::validate(&named)
            .iter()
            .map(dc_project::Problem::code)
            .collect();
        assert!(codes.contains(&"twin_kind_refused"), "{id}: {codes:?}");
    }
}

/// The joined v0.7.1: the never-loose checks (S29 for models, S36 for
/// drawn parts) find the same in a two-sided lens with the star carved
/// into its surface as without it: the carve is a pocket in the model's
/// face and frees nothing.
#[test]
fn a_carve_on_the_surface_leaves_the_never_loose_checks_as_they_were() {
    for inlay in [false, true] {
        let with_carve = lens_star(true, inlay);
        let mut without = with_carve.clone();
        without.operations.pop();
        let errors = |project: &Project| {
            let built = dc_job::build_board(
                project,
                ProgramSplit::ProjectDefault,
                DATE,
                Some(Board::Female),
            );
            let mut errors: Vec<String> = built
                .findings
                .errors
                .iter()
                .filter(|f| !f.message.contains("inlay") && !f.message.contains("carve"))
                .map(|f| f.message.clone())
                .collect();
            errors.sort();
            (errors, built.findings.errors.len())
        };
        let (with_errors, all) = errors(&with_carve);
        let (without_errors, _) = errors(&without);
        assert_eq!(with_errors, without_errors, "inlay {inlay}");
        assert_eq!(all, with_errors.len(), "inlay {inlay}: the carve adds none");
    }
}

/// The stocked pond (contour heightmap addendum's generated fixture),
/// stacked sheets going up on a 200 × 140 × 18 mm stock, roughed with
/// the 1/4 in end mill and finished Parallel with a 1/8 in ball nose,
/// with the lens fixture's tools; and its placed terraces.
fn terraced() -> (Project, dc_geometry::terrace::Terraces) {
    let text = pond::pond_svg(&Pond {
        habit: Habit::Stacked,
        units: PageUnits::Mm,
    });
    let (read, _) = read_regions(text.as_bytes(), 0).unwrap();
    let mut project = sample_project();
    project.operations.clear();
    project.instances.clear();
    project.definitions.clear();
    project.tabs.clear();
    project.stock.width_mm = 200.0;
    project.stock.height_mm = 140.0;
    project.stock.thickness_mm = Some(18.0);
    project.tools = lens().tools;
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
            inverted: false,
            margin_mm: 0.0,
            rest: None,
            width_mm: None,
        },
    )
    .unwrap();
    let mut project = add(&project, &placed).unwrap();
    let target = project.instances.last().unwrap().id.clone();
    project
        .operations
        .push(Operation::SurfaceRough(SurfaceRoughOp {
            id: OperationId::new("rough"),
            targets: vec![target.clone()],
            tool: ToolId::new("t1"),
            boundary: Boundary::ToModelEdge,
            ..sample_surface_rough()
        }));
    project
        .operations
        .push(Operation::SurfaceFinish(SurfaceFinishOp {
            id: OperationId::new("finish"),
            targets: vec![target],
            tool: ToolId::new("t2"),
            step_over_fraction: Some(0.1),
            boundary: Boundary::ToModelEdge,
            ..sample_surface_finish()
        }));
    let model = project.models.last().unwrap();
    let inst = project.instances.last().unwrap();
    let (top, bottom) = (inst.z_top_mm.unwrap(), inst.z_bottom_mm.unwrap());
    let terraces = model
        .local_terraces()
        .unwrap()
        .unwrap()
        .placed(inst.transform, |f| bottom + f * (top - bottom))
        .unwrap();
    (project, terraces)
}

/// The heights of `terraces` within `radius_mm` of `at`, sampled every
/// 0.5 mm: the lowest and the highest.
fn heights_near(
    terraces: &dc_geometry::terrace::Terraces,
    at: Point,
    radius_mm: f64,
) -> (f64, f64) {
    let mut range = (f64::INFINITY, f64::NEG_INFINITY);
    #[allow(clippy::cast_possible_truncation, reason = "a few dozen steps")]
    let steps = (2.0 * radius_mm / 0.5).ceil() as i32;
    for i in 0..=steps {
        for j in 0..=steps {
            let p = Point::new(
                at.x - radius_mm + f64::from(i) * 0.5,
                at.y - radius_mm + f64::from(j) * 0.5,
            );
            if p.distance_to(at) > radius_mm {
                continue;
            }
            let z = terraces.height_at(p);
            range = (range.0.min(z), range.1.max(z));
        }
    }
    range
}

/// The joined v0.7.1: an Inlay on a contour heightmap (allowed: it is a
/// heightmap). A 10 mm star wholly on one terrace is cut from that
/// terrace, as the flat carve from a stock top at its height: its
/// deepest move is `D` below the terrace. A star that meets a step is
/// refused by name: the step is steeper than the bit's flank
/// (`inlay_surface_too_steep`, capability 206).
#[test]
fn an_inlay_on_a_contour_heightmaps_terraces() {
    let (base, terraces) = terraced();
    let bounds = terraces.bounds().unwrap();
    let candidates = || {
        let mut out = Vec::new();
        let mut y = bounds.min.y + 12.0;
        while y < bounds.max.y - 12.0 {
            let mut x = bounds.min.x + 12.0;
            while x < bounds.max.x - 12.0 {
                out.push(Point::new(x, y));
                x += 4.0;
            }
            y += 4.0;
        }
        out
    };
    let top_z = base.stock.thickness_mm.unwrap();
    // Wholly on a terrace below the stock top, with room round it.
    let flat = candidates()
        .into_iter()
        .find(|&p| {
            let (lo, hi) = heights_near(&terraces, p, 10.0);
            hi - lo < 1e-9 && hi < top_z - 1.0
        })
        .expect("a terrace 20 mm across");
    // Across a step.
    let stepped = candidates()
        .into_iter()
        .find(|&p| {
            let (lo, hi) = heights_near(&terraces, p, 4.0);
            hi - lo > 1.0 && terraces.on_footprint(p)
        })
        .expect("a step");
    let target = base.instances.last().unwrap().id.clone();
    let with_star = |at: Point| {
        let mut project = base.clone();
        place(
            &mut project,
            "star",
            None,
            vec![star(Point::new(0.0, 0.0), 10.0)],
            Transform::translate(at.x, at.y),
            None,
        );
        let op = inlay_on(vec![target.clone()]);
        project.operations.push(Operation::Inlay(op.clone()));
        (project, op)
    };
    let (project, op) = with_star(flat);
    let terrace_mm = terraces.height_at(flat);
    let (runs, _) = dc_cam::inlay::generate_inlay_board(&project, &op, Board::Female).expect("cut");
    let deepest = runs
        .iter()
        .flat_map(|r| r.toolpath.moves.iter())
        .filter(|m| m.feed_mm_min.is_some())
        .map(|m| m.to.z)
        .fold(f64::INFINITY, f64::min);
    assert!(
        (deepest - (terrace_mm - D_MM)).abs() < 1e-6,
        "the deepest cut at {deepest}, the terrace at {terrace_mm}"
    );
    let (project, op) = with_star(stepped);
    let err = dc_cam::inlay::generate_inlay_board(&project, &op, Board::Female).unwrap_err();
    assert!(
        matches!(err, dc_cam::CamError::InlaySurfaceTooSteep { .. }),
        "{err:?}"
    );
}
