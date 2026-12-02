// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The safety pass on what the later strategies of Surface Finish
//! write (phase 7, slices 15 to 17; `docs/specs/phase-7/design.md`,
//! "The safety pass"): a Parallel finish with a slope range, a
//! Waterline and a Constant scallop. The pass knows no strategy. It holds any finish to the
//! surface its generator dropped its cutter on, to
//! [`Surface::domain`](dc_cam::surface::Surface::domain) and to the
//! kept material, so a slope range, which only ever takes cuts away
//! inside that domain, needs nothing of it: the slope domain is a part
//! of the domain the pass already holds a program to.

use super::*;

/// The dome fixture with its finish cut only where the cutter's path
/// is from `from_deg` to `to_deg` steep.
fn dome_sloped(from_deg: f64, to_deg: f64) -> Project {
    let mut project = dome_project();
    for op in &mut project.operations {
        if let Operation::SurfaceFinish(finish) = op {
            finish.slope_min_deg = Some(from_deg);
            finish.slope_max_deg = Some(to_deg);
        }
    }
    project
}

/// The fixtures of this module, by name.
fn fixtures() -> Vec<(&'static str, Project)> {
    vec![
        ("dome, 0 to 45 degrees", dome_sloped(0.0, 45.0)),
        ("dome, 45 to 90 degrees", dome_sloped(45.0, 90.0)),
    ]
}

/// The fixtures with their toolpaths, generated once.
fn cut_fixtures() -> &'static [(&'static str, Project, Vec<EmitOp>)] {
    static CUT: OnceLock<Vec<(&'static str, Project, Vec<EmitOp>)>> = OnceLock::new();
    CUT.get_or_init(|| {
        fixtures()
            .into_iter()
            .map(|(name, project)| {
                let ops = generated(&project);
                (name, project, ops)
            })
            .collect()
    })
}

/// Slice 15's programs: a Parallel finish with a slope range is written
/// by all six post-processors, in millimetres and in inches, in every
/// split, and each program has passed the whole safety pass. The range
/// takes passes away and adds none, so the finish cuts less than the
/// whole dome's does and still cuts.
#[test]
fn a_slope_limited_finish_passes_on_six_posts() {
    let whole = cut_fixture("dome")
        .1
        .iter()
        .find(|o| o.op.id().as_str() == "finish")
        .map(|o| o.toolpath.moves.len())
        .unwrap();
    for (name, project, ops) in cut_fixtures() {
        let finish = ops.iter().find(|o| o.op.id().as_str() == "finish").unwrap();
        let moves = finish.toolpath.moves.len();
        assert!(moves > 50 && moves < whole, "{name}: {moves} of {whole}");
        for post in POSTS {
            for units in [Units::Mm, Units::Inch] {
                let project = on_post(project, post, units);
                for split in splits(&project) {
                    let (programs, _) =
                        emit_programs(&project, ops, split, DATE).unwrap_or_else(|e| {
                            panic!("{name} on {post} in {units:?}, {split:?}: {e}")
                        });
                    assert!(!programs.is_empty());
                }
            }
        }
    }
}

/// `project` with its Surface Finish a Waterline: levels 1 mm apart,
/// rings added where the surface is shallow. The parent module's
/// fixtures hold one of each shape so, and every test there that goes
/// through every fixture, the six post-processors among them, holds it.
pub(super) fn waterline(mut project: Project) -> Project {
    for op in &mut project.operations {
        if let Operation::SurfaceFinish(finish) = op {
            finish.strategy = dc_project::FinishStrategy::Waterline;
            finish.step_down_mm = Some(1.0);
            finish.adaptive = true;
        }
    }
    project
}

/// S24 on a Waterline's program: a point of a ring on the wedge's
/// slope lowered 0.05 mm is in the model, and is refused as inside the
/// model with the operation and the line; raised by as much it passes.
/// The ring was written at or above the drop, so the pass holds it to
/// the surface the generator used, with no slack but the rounding.
#[test]
fn a_waterline_point_lowered_into_the_slope_is_refused() {
    for units in [Units::Mm, Units::Inch] {
        let written = Written::of("wedge waterline", "finish", "grblhal", units);
        // A ring's move across the slope, at one height from one side
        // of the wedge to the other, half way up; its end is over the
        // wedge's top, inside its side.
        let (line, _, to) = written.pick(|from, to| {
            ((from.y - to.y).abs() > 15.0
                && (from.z - to.z).abs() < 0.01
                && to.x > 25.0
                && to.x < 45.0
                && to.y > 20.0
                && to.y < 40.0)
                .then(|| (to.z - 7.0).abs())
        });
        let low = Point3::new(to.x, to.y, to.z - 0.05);
        let result = written.held(&written.with_end(line, low));
        assert!(
            matches!(
                &result,
                Err(ExportError::InsideModel { op, line: at, by_mm: Some(by), .. })
                    if op.as_str() == "finish" && *at == line && *by > 0.0005 && *by < 0.051
            ),
            "in {units:?}, line {line} at {to:?}: {result:?}"
        );
        let high = Point3::new(to.x, to.y, to.z + 0.05);
        written.held(&written.with_end(line, high)).unwrap();
    }
}

/// `project` with its Surface Finish a Constant scallop. The parent
/// module's fixtures hold one of each shape so, and every test there
/// that goes through every fixture, the six post-processors among them,
/// holds it.
pub(super) fn constant_scallop(mut project: Project) -> Project {
    for op in &mut project.operations {
        if let Operation::SurfaceFinish(finish) = op {
            finish.strategy = dc_project::FinishStrategy::ConstantScallop;
        }
    }
    project
}

/// S24 on a Constant scallop's program: a point of a pass on the
/// wedge's slope lowered 0.05 mm is in the model, and is refused as
/// inside the model with the operation and the line; raised by as much
/// it passes. The move picked ends inside the wedge's slope, half way
/// up, and moves at least half a millimetre.
#[test]
fn a_constant_scallop_point_lowered_into_the_slope_is_refused() {
    for units in [Units::Mm, Units::Inch] {
        let written = Written::of("wedge constant scallop", "finish", "grblhal", units);
        let (line, _, to) = written.pick(|from, to| {
            (from.xy().distance_to(to.xy()) > 0.5
                && to.x > 25.0
                && to.x < 45.0
                && to.y > 23.0
                && to.y < 37.0)
                .then(|| (to.z - 7.0).abs())
        });
        let low = Point3::new(to.x, to.y, to.z - 0.05);
        let result = written.held(&written.with_end(line, low));
        assert!(
            matches!(
                &result,
                Err(ExportError::InsideModel { op, line: at, by_mm: Some(by), .. })
                    if op.as_str() == "finish" && *at == line && *by > 0.0005 && *by < 0.051
            ),
            "in {units:?}, line {line} at {to:?}: {result:?}"
        );
        let high = Point3::new(to.x, to.y, to.z + 0.05);
        written.held(&written.with_end(line, high)).unwrap();
    }
}
