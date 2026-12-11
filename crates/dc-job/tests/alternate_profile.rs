// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Acceptance 233 on written programs (both-ways addendum, capability
//! 203): an open-path Profile with *Alternate direction*, exported
//! through the safety pass on three post-processors, cuts its passes
//! back and forth with no retract between them, the last in the
//! Direction, at the depths and feeds the same Profile writes without
//! it; and without it the program is the one it always was.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_geometry::{Polyline, Transform, Vertex};
use dc_job::ProgramSplit;
use dc_project::test_support::sample_project;
use dc_project::{CutDirection, DefinitionId, Operation, PostProcessorRef, Project, Side};

const DATE: &str = "2026-12-10";

/// The sample project with its rectangle replaced by an open line 100 mm
/// along X at Y 20 (from X 20 to 120 is off a 100 mm stock: the line is
/// placed at X 0..100 from the origin, so X 0 to 100), cut `side` with
/// `direction` in three 2 mm passes, with or without Alternate direction.
fn line_project(post: &str, side: Side, direction: CutDirection, alternate: bool) -> Project {
    let mut project = sample_project();
    project.stock.width_mm = 140.0;
    project.stock.height_mm = 60.0;
    let definition = project
        .definitions
        .get_mut(&DefinitionId::new("d1"))
        .expect("the sample's rectangle");
    definition.profiles = vec![Polyline::new(
        vec![Vertex::line(0.0, 0.0), Vertex::line(100.0, 0.0)],
        false,
    )];
    project.instances[0].transform = Transform::translate(20.0, 30.0);
    let Operation::Profile(profile) = &mut project.operations[0] else {
        panic!("the sample's Profile")
    };
    profile.side = side;
    profile.direction = direction;
    profile.alternate_direction = alternate;
    profile.tabs = None;
    profile.step_down_mm = Some(2.0);
    profile.through_cut_allowance_mm = 0.0;
    project.post_processor = PostProcessorRef::latest(post).unwrap();
    project
}

/// The motion lines of `text`: each `G0`/`G1` with the X, Z and F it
/// sets or keeps (modal), in order.
fn motions(text: &str) -> Vec<(bool, f64, f64, Option<f64>)> {
    let (mut x, mut z, mut f, mut g0) = (f64::NAN, f64::NAN, None, true);
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.split(['(', ';']).next().unwrap_or("").trim();
        let mut moved = false;
        for word in line.split_whitespace() {
            let (letter, value) = word.split_at(1);
            let Ok(v) = value.parse::<f64>() else {
                continue;
            };
            match letter {
                "G" if v.abs() < 1e-9 => g0 = true,
                "G" if (v - 1.0).abs() < 1e-9 => g0 = false,
                "X" => {
                    x = v;
                    moved = true;
                }
                "Z" => {
                    z = v;
                    moved = true;
                }
                "Y" => moved = true,
                "F" => f = Some(v),
                _ => {}
            }
        }
        if moved {
            out.push((g0, x, z, if g0 { None } else { f }));
        }
    }
    out
}

/// The passes of `moves` below the stock top: each level run along X,
/// its Z and the sense it runs (+1 toward +X).
fn passes(moves: &[(bool, f64, f64, Option<f64>)]) -> Vec<(f64, i32)> {
    let mut out: Vec<(f64, i32)> = Vec::new();
    for pair in moves.windows(2) {
        let ((_, x0, z0, _), (g0, x1, z1, _)) = (pair[0], pair[1]);
        if !g0 && (z1 - z0).abs() < 1e-9 && (x1 - x0).abs() > 50.0 && z1 < -1e-9 {
            out.push((z1, if x1 > x0 { 1 } else { -1 }));
        }
    }
    out
}

/// Acceptance 233 on three post-processors: On line, Left and Right,
/// both Directions.
#[test]
fn alternate_profile_emitted_on_three_posts() {
    for post in ["grblhal", "linuxcnc", "mach3"] {
        for side in [Side::OnLine, Side::Left, Side::Right] {
            for direction in [CutDirection::Conventional, CutDirection::Climb] {
                let case = format!("{post} {side:?} {direction:?}");
                let program = |alternate: bool| {
                    let built = dc_job::build(
                        &line_project(post, side, direction, alternate),
                        ProgramSplit::ProjectDefault,
                        DATE,
                    );
                    assert!(
                        built.findings.errors.is_empty(),
                        "{case}: {:?}",
                        built.findings.errors
                    );
                    assert_eq!(built.programs.len(), 1, "{case}");
                    built.programs[0].text.clone()
                };
                let (off, on) = (motions(&program(false)), motions(&program(true)));
                let (off_passes, on_passes) = (passes(&off), passes(&on));
                assert_eq!(off_passes.len(), 3, "{case}: {off_passes:?}");
                assert_eq!(on_passes.len(), 3, "{case}: {on_passes:?}");
                let way = off_passes[0].1;
                for (k, ((z, sense), (z_off, _))) in on_passes.iter().zip(&off_passes).enumerate() {
                    assert!(
                        (z - z_off).abs() < 1e-9,
                        "{case}: pass {k} at {z}, not {z_off}"
                    );
                    let want = if (2 - k) % 2 == 0 { way } else { -way };
                    assert_eq!(*sense, want, "{case}: pass {k} of {on_passes:?}");
                }
                // No rapid from the first cut below the top to the last.
                let below: Vec<usize> = on
                    .iter()
                    .enumerate()
                    .filter(|(_, (g0, _, z, _))| !g0 && *z < -1e-9)
                    .map(|(i, _)| i)
                    .collect();
                let (first, last) = (below[0], below[below.len() - 1]);
                assert!(
                    on[first..=last].iter().all(|(g0, ..)| !g0),
                    "{case}: a rapid between passes"
                );
                // The same feeds, and never below the floor.
                let feeds = |m: &[(bool, f64, f64, Option<f64>)]| {
                    let mut f: Vec<u64> = m
                        .iter()
                        .filter_map(|(_, _, _, f)| f.map(f64::to_bits))
                        .collect();
                    f.sort_unstable();
                    f.dedup();
                    f
                };
                assert_eq!(feeds(&on), feeds(&off), "{case}");
                let lowest = on
                    .iter()
                    .map(|(_, _, z, _)| *z)
                    .fold(f64::INFINITY, f64::min);
                assert!(lowest >= -6.0 - 1e-9, "{case}: {lowest}");
            }
        }
    }
}
