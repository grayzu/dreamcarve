// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Acceptance 235 on written programs (carved-inlay addendum, slice 55,
//! S35): the star carved into the generated lens, as a V-Carve and as an
//! Inlay's female on the model's surface, exports through the safety
//! pass on six post-processors, never below the lens's floor; and a
//! program sabotaged one move under the surface outside the star is
//! refused by S35 by name.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_cam::test_support::relief::{LENS_HEIGHT_MM, LENS_STOCK_MM, MIDDLE, lens, place, star};
use dc_gcode::ExportError;
use dc_geometry::{Point, Point3, Transform};
use dc_job::{Move, ProgramSplit};
use dc_project::test_support::{sample_inlay, sample_v_carve};
use dc_project::{
    ClearanceStrategy, ClearingPass, CutDirection, Entry, InlayOp, InlaySurface, InstanceId,
    Operation, OperationId, PostProcessorRef, Project, ToolId, VCarveOp,
};

const DATE: &str = "2026-12-10";
const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

/// The lens with the star on it and `carve`: a V-Carve on the surface 3
/// mm deep with the 30° V-bit and a 3.175 mm end mill clearing pass, or
/// the same as an Inlay's female (glue gap 0.5 mm), after the finish.
fn lens_star(inlay: bool) -> Project {
    let mut project = lens();
    place(
        &mut project,
        "star",
        None,
        vec![star(Point::new(0.0, 0.0), 30.0)],
        Transform::translate(MIDDLE.x, MIDDLE.y),
        None,
    );
    let clearing = vec![ClearingPass {
        tool: ToolId::new("t5"),
        strategy: ClearanceStrategy::Offset,
        direction: CutDirection::Climb,
        entry: Entry::Plunge,
    }];
    let targets = vec![InstanceId::new("star")];
    let surface = vec![InstanceId::new("relief")];
    project.operations.push(if inlay {
        Operation::Inlay(InlayOp {
            id: OperationId::new("inlay"),
            targets,
            tool: ToolId::new("t3"),
            depth_mm: Some(3.0),
            glue_gap_mm: Some(0.5),
            plug_depth_mm: Some(3.0),
            margin_mm: Some(5.0),
            clearing,
            step_over_fraction: Some(0.4),
            safe_z_mm: 5.0,
            surface: Some(InlaySurface {
                models: surface,
                raise_mm: InlaySurface::RAISE_MM,
                margin_mm: None,
                clean_up_mm: None,
                flush_up: true,
            }),
            ..sample_inlay()
        })
    } else {
        Operation::VCarve(VCarveOp {
            id: OperationId::new("carve"),
            targets,
            tool: ToolId::new("t3"),
            flat_depth_mm: Some(3.0),
            start_depth_mm: 0.0,
            surface_models: surface,
            clearing,
            step_over_fraction: Some(0.4),
            safe_z_mm: 5.0,
            ..sample_v_carve()
        })
    });
    project
}

/// The Z words of `text`, in the program's units.
fn z_words(text: &str) -> Vec<f64> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with(['(', ';']))
        .flat_map(|l| l.split_whitespace())
        .filter_map(|w| w.strip_prefix('Z'))
        .filter_map(|n| n.parse::<f64>().ok())
        .collect()
}

/// Acceptance 235 and S35 on six post-processors: the V-Carve on the
/// surface and the Inlay's female export, every program through the
/// safety pass, none below the deepest the lens and the carve allow
/// (work zero at the stock top: the lens's rim is 8 mm down and the
/// carve 3 mm below the surface).
#[test]
fn lens_female_emitted_on_six_posts() {
    for inlay in [false, true] {
        for post in POSTS {
            let mut project = lens_star(inlay);
            project.post_processor = PostProcessorRef::latest(post).unwrap();
            let built = if inlay {
                dc_job::build_board(
                    &project,
                    ProgramSplit::ProjectDefault,
                    DATE,
                    Some(dc_project::Board::Female),
                )
            } else {
                dc_job::build(&project, ProgramSplit::ProjectDefault, DATE)
            };
            assert!(
                built.findings.errors.is_empty(),
                "{post} inlay {inlay}: {:?}",
                built.findings.errors
            );
            assert!(!built.programs.is_empty(), "{post}");
            for program in &built.programs {
                let lowest = z_words(&program.text)
                    .into_iter()
                    .fold(f64::INFINITY, f64::min);
                assert!(lowest >= -(LENS_HEIGHT_MM + 3.0) - 1e-6, "{post}: {lowest}");
            }
        }
    }
}

/// S35 sabotaged on a written program: the V-Carve's own run with one
/// cutting move taken 0.05 mm under the carved surface beside the star,
/// outside it, is refused by the export safety pass as S35, naming the
/// line.
#[test]
fn s35_refuses_a_written_move_outside_the_star() {
    let project = lens_star(false);
    let generated = dc_job::generate_operation(&project, &OperationId::new("carve"));
    assert!(
        generated.findings.errors.is_empty(),
        "{:?}",
        generated.findings.errors
    );
    // The V-bit's run alone: one tool, one program.
    let sound_runs: Vec<dc_job::EmitOp> = generated
        .runs
        .iter()
        .filter(|r| r.label == dc_job::RunLabel::Main)
        .cloned()
        .collect();
    assert_eq!(sound_runs.len(), 1);
    let mut runs = sound_runs.clone();
    let main = &mut runs[0];
    // The lens's surface 17 mm up from the middle, outside the star.
    let p = Point::new(MIDDLE.x, MIDDLE.y + 17.0);
    let carve = project.operations.last().unwrap().clone();
    let z = dc_cam::carved::OnSurface::of(&project, &carve)
        .unwrap()
        .expect("a carve on the surface")
        .carved
        .at_mm(p)
        .unwrap();
    let last = main.toolpath.moves.len() - 1;
    let tail = main.toolpath.moves.split_off(last);
    main.toolpath.moves.extend([
        Move::rapid(Point3::new(p.x, p.y, LENS_STOCK_MM + 5.0)),
        Move::linear(Point3::new(p.x, p.y, z - 0.05), 300.0),
        Move::rapid(Point3::new(p.x, p.y, LENS_STOCK_MM + 5.0)),
    ]);
    main.toolpath.moves.extend(tail);
    let sound = dc_gcode_emit(&project, &sound_runs);
    assert!(sound.is_ok(), "{sound:?}");
    let err = dc_gcode_emit(&project, &runs).unwrap_err();
    assert!(
        matches!(&err, ExportError::OutsideCarve { op, below_mm, .. } if op.as_str() == "carve" && *below_mm > 0.03),
        "{err:?}"
    );
}

/// The program of `runs`, through the safety pass.
fn dc_gcode_emit(project: &Project, runs: &[dc_job::EmitOp]) -> Result<(), ExportError> {
    dc_gcode::emit(project, runs, DATE).map(|_| ())
}
