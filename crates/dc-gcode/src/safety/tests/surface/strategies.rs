// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The safety pass on what the later strategies of Surface Finish
//! write (phase 7, slices 15 and 16; `docs/specs/phase-7/design.md`,
//! "The safety pass"): a Parallel finish with a slope range, and a
//! Waterline. The pass knows no strategy. It holds any finish to the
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
