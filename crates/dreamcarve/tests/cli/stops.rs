// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Stop after an operation from the command line
//! (`docs/specs/phase-7/stop-after.md`, capabilities 238–243): `export`
//! writes every program, the stop ending one and the note in the header
//! of the next, and says the stop before it; `check` lists it the same
//! way and names a stop that ends nothing.

use super::*;
use dc_project::test_support::{sample_engrave, sample_project};
use dc_project::{PostProcessorRef, StopAfter};

/// The sample project in `dir` on GRBL: its Profile, then an Engrave of
/// the same rectangle, the Profile marked Stop after with a note.
fn stopped(dir: &Path) -> PathBuf {
    let mut project = sample_project();
    project.post_processor = PostProcessorRef::latest("grbl").expect("bundled");
    project
        .operations
        .push(Operation::Engrave(sample_engrave()));
    if let Some(first) = project.operations.first_mut() {
        *first = first.clone().with_stop_after(Some(StopAfter {
            note: "Flip the clamps".into(),
        }));
    }
    let path = dir.join("stop.dcv");
    std::fs::write(&path, dc_project::save(&project).expect("saves")).expect("written");
    path
}

#[test]
fn export_ends_a_program_at_the_stop() {
    let dir = work_dir("stop_export");
    stopped(&dir);
    let out = run(&dir, &["export", "stop.dcv", "--date", "2026-10-15"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).expect("a program");
    let (first, second) = (read("stop-1-T1.nc"), read("stop-2-T1.nc"));
    assert!(
        first.contains("Cut out") && !first.contains("Engrave"),
        "{first}"
    );
    assert!(second.contains("Engrave") && !second.contains("Operation 1: Cut out"));
    assert!(
        second.contains("\n; Stopped after o1 Cut out: Flip the clamps\n"),
        "{second}"
    );
    let report = stdout(&out);
    let lines: Vec<&str> = report.lines().collect();
    assert_eq!(
        lines[..4],
        [
            "Wrote 2 programs; run them in this order:",
            "  1. stop-1-T1.nc  Before you start: fit T1 6.35 mm upcut and set work zero (X, Y and Z) with it.",
            "  Stop after o1 `Cut out`: Flip the clamps. Leave the stock where it is.",
            "  2. stop-2-T1.nc  Before you start: keep T1 6.35 mm upcut fitted and keep work zero (X, Y and Z).",
        ],
        "{report}"
    );
    let out = run(&dir, &["check", "stop.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let listed = stdout(&out);
    let at = |text: &str| {
        listed
            .find(text)
            .unwrap_or_else(|| panic!("`{text}` in {listed}"))
    };
    assert!(
        at("Program 1 (T1):") < at("Stop after o1 `Cut out`: Flip the clamps.")
            && at("Stop after o1 `Cut out`") < at("Program 2 (T1):"),
        "{listed}"
    );
}
