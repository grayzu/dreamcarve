// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Two-sided projects from the command line (phase 7 two-sided functional
//! spec, capability 168; acceptance 204; S28): `export` writes one set of
//! programs a side, named after the side, and `--side` one side's alone;
//! `check` lists them with the turn between. `simulate` of a two-sided
//! project is in `simulate.rs`.

use super::*;
use dc_project::test_support::{sample_pocket, sample_project};
use dc_project::{Face, Flip, Sides};

/// The sample project as a two-sided file in `dir`: its Profile on the
/// top, and a Pocket of the same rectangle on the bottom, 3 mm deep.
pub(super) fn two_sided(dir: &Path) -> PathBuf {
    let mut project = sample_project();
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    let mut pocket = sample_pocket();
    pocket.face = Face::Bottom;
    project.operations.push(Operation::Pocket(pocket));
    let path = dir.join("plaque.dcv");
    std::fs::write(&path, dc_project::save(&project).expect("saves")).expect("written");
    path
}

/// The `.nc` files in `dir`, sorted.
fn programs_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("readable")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".nc"))
        .collect();
    names.sort();
    names
}

/// Acceptance 204: `export` writes a file a side, each naming its side
/// in its header, and says when to turn the stock over; `--side top` and
/// `--side bottom` write that side's file only, with the bytes the whole
/// export writes; a side of a one-sided project is refused and nothing
/// is written.
#[test]
fn export_side_writes_one_sides_files() {
    let dir = work_dir("sides_export");
    let dcv = two_sided(&dir);
    let out = run(&dir, &["export", "plaque.dcv", "--date", "2026-10-15"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        programs_in(&dir),
        ["plaque-bottom-1-T1.nc", "plaque-top-1-T1.nc"]
    );
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).expect("a program");
    let (top, bottom) = (read("plaque-top-1-T1.nc"), read("plaque-bottom-1-T1.nc"));
    assert!(top.contains("; Side 1 of 2: top\n; Stock as set up, top face up\n"));
    assert!(bottom.contains("; Side 2 of 2: bottom\n; Stock turned over left to right\n"));
    assert!(top.contains("Cut out") && !top.contains("Pocket"));
    assert!(bottom.contains("Pocket") && !bottom.contains("Cut out"));
    let report = stdout(&out);
    let lines: Vec<&str> = report.lines().collect();
    assert_eq!(
        lines[..6],
        [
            "Wrote 2 programs; run them in this order:",
            "Top side, the stock as set up, 100.000 mm × 100.000 mm × 6.000 mm:",
            "  1. plaque-top-1-T1.nc  Before you start: fit T1 6.35 mm upcut and set work zero (X, Y and Z) with it.",
            "Turn the stock over, left to right, and put it back in the same place. Keep X and Y zero; set Z zero again.",
            "Bottom side, the stock turned over left to right, 100.000 mm × 100.000 mm × 6.000 mm:",
            "  1. plaque-bottom-1-T1.nc  Before you start: fit T1 6.35 mm upcut and set Z zero with it. Keep X and Y zero.",
        ],
        "{report}"
    );

    for (side, name, other) in [
        ("top", "plaque-top-1-T1.nc", &bottom),
        ("bottom", "plaque-bottom-1-T1.nc", &top),
    ] {
        let dir = work_dir(&format!("sides_export_{side}"));
        std::fs::copy(&dcv, dir.join("plaque.dcv")).expect("copied");
        let out = run(
            &dir,
            &[
                "export",
                "plaque.dcv",
                "--side",
                side,
                "--date",
                "2026-10-15",
            ],
        );
        assert_eq!(out.status.code(), Some(0), "{side}: {}", stderr(&out));
        assert_eq!(programs_in(&dir), [name], "{side}");
        let written = std::fs::read_to_string(dir.join(name)).expect("a program");
        assert_eq!(written, read(name), "{side}: the bytes of the whole export");
        assert_ne!(&written, other);
        let report = stdout(&out);
        assert!(report.contains(name), "{report}");
    }

    // `check` lists both sides and the turn.
    let out = run(&dir, &["check", "plaque.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let listed = stdout(&out);
    let at = |text: &str| {
        listed
            .find(text)
            .unwrap_or_else(|| panic!("`{text}` in {listed}"))
    };
    assert!(
        at("Top side, the stock as set up") < at("Program plaque-top-1-T1.nc (T1):")
            && at("Program plaque-top-1-T1.nc (T1):") < at("Turn the stock over, left to right")
            && at("Turn the stock over, left to right")
                < at("Bottom side, the stock turned over left to right")
            && at("Bottom side, the stock turned over left to right")
                < at("Program plaque-bottom-1-T1.nc (T1):"),
        "{listed}"
    );

    // A project with one side has no side to choose.
    let dir = work_dir("sides_export_one_sided");
    let one = dir.join("one.dcv");
    std::fs::write(&one, dc_project::save(&sample_project()).expect("saves")).expect("written");
    let out = run(&dir, &["export", "one.dcv", "--side", "bottom"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("the project is cut from one side, so there is no side to choose"),
        "{}",
        stderr(&out)
    );
    assert!(programs_in(&dir).is_empty());
}

/// The committed two-sided fixture as a file in `dir`, with `tabs` of
/// its four tabs, written for `post`.
fn ball_file(dir: &Path, tabs: usize, post: &str) -> PathBuf {
    let mut project = dc_project::test_support::two_sided_project();
    project.model_tabs.truncate(tabs);
    project.post_processor = dc_project::PostProcessorRef::latest(post).expect("a bundled post");
    let path = dir.join("ball.dcv");
    std::fs::write(&path, dc_project::save(&project).expect("saves")).expect("written");
    path
}

/// Acceptance 201 and S29 from the command line. The two-sided fixture
/// with its tabs taken away: `export` fails on each of six
/// post-processors, says which cut would leave the part loose in the
/// functional spec's words, and writes no file; so does `export --side`
/// for either side, though a top side's programs alone free nothing;
/// and `check` reports the same error. With its four tabs it exports
/// both sides. With one it exports, and warns that the part is held in
/// one place.
#[test]
fn a_loose_part_is_not_exported() {
    const LOOSE: &str = "this cut would leave `Ball 1` loose: add tabs round it, or leave a skin";
    for post in ["grblhal", "grbl", "linuxcnc", "mach3", "uccnc", "generic"] {
        let dir = work_dir(&format!("sides_loose_{post}"));
        ball_file(&dir, 0, post);
        for args in [
            &["export", "ball.dcv", "--date", "2026-10-15"][..],
            &[
                "export",
                "ball.dcv",
                "--side",
                "top",
                "--date",
                "2026-10-15",
            ][..],
            &[
                "export",
                "ball.dcv",
                "--side",
                "bottom",
                "--date",
                "2026-10-15",
            ][..],
        ] {
            let out = run(&dir, args);
            assert_eq!(out.status.code(), Some(1), "{post} {args:?}");
            let said = stderr(&out);
            assert!(
                said.contains(LOOSE) && said.contains("`o4`"),
                "{post}: {said}"
            );
            let written: Vec<String> = std::fs::read_dir(&dir)
                .expect("readable")
                .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
                .filter(|name| name != "ball.dcv" && !name.starts_with('.') && name != "config")
                .collect();
            assert_eq!(written, [] as [String; 0], "{post} {args:?}");
        }
    }
    let dir = work_dir("sides_loose_check");
    ball_file(&dir, 0, "grbl");
    let out = run(&dir, &["check", "ball.dcv"]);
    // `check` prints its findings on stdout.
    let said = format!("{}{}", stdout(&out), stderr(&out));
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains(LOOSE) && said.contains("`o4`"), "{said}");

    let dir = work_dir("sides_held");
    ball_file(&dir, 4, "grbl");
    let out = run(&dir, &["export", "ball.dcv", "--date", "2026-10-15"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let names = programs_in(&dir);
    assert!(
        names.iter().any(|n| n.starts_with("ball-top-"))
            && names.iter().any(|n| n.starts_with("ball-bottom-")),
        "{names:?}"
    );
    assert!(
        !stderr(&out).contains("part_on_one_tab"),
        "{}",
        stderr(&out)
    );

    let dir = work_dir("sides_one_tab");
    ball_file(&dir, 1, "grbl");
    let out = run(&dir, &["export", "ball.dcv", "--date", "2026-10-15"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let said = format!("{}{}", stdout(&out), stderr(&out));
    assert!(
        said.contains("part_on_one_tab") && said.contains("is held in one place only"),
        "{said}"
    );
    assert!(!programs_in(&dir).is_empty());
}

/// S29 from the command line, for a cut that names no model (open
/// question 8): the two-sided fixture with its four tabs and a drawn
/// rectangle round the ball, profiled through from the top with no tab.
/// The ball's tabs hold it to the island the Profile cuts free, so
/// `export` and `export --side` refuse on that Profile, `o6`, and write
/// nothing.
#[test]
fn a_frame_cut_out_round_the_part_is_not_exported() {
    let mut project = dc_project::test_support::two_sided_project();
    let definition = dc_project::FeatureDefinition {
        id: dc_project::DefinitionId::new("frame"),
        name: "Frame".into(),
        shape: None,
        profiles: vec![dc_geometry::Polyline::rect(
            dc_geometry::Point::new(14.0, 14.0),
            32.0,
            32.0,
        )],
        model: None,
    };
    let mut frame = project.instances[0].clone();
    frame.id = dc_project::InstanceId::new("frame");
    frame.definition = definition.id.clone();
    frame.name = "Frame".into();
    frame.transform = dc_geometry::Transform::IDENTITY;
    frame.z_top_mm = None;
    frame.z_bottom_mm = None;
    project.instances.push(frame);
    project
        .definitions
        .insert(definition.id.clone(), definition);
    let Some(Operation::Profile(sample)) = sample_project().operations.first().cloned() else {
        panic!("the sample's first operation is a Profile");
    };
    project
        .operations
        .push(Operation::Profile(dc_project::ProfileOp {
            id: dc_project::OperationId::new("o6"),
            name: "Cut out".into(),
            targets: vec![dc_project::InstanceId::new("frame")],
            side: dc_project::Side::Outside,
            depth_mm: Some(26.0),
            tabs: None,
            face: Face::Top,
            ..sample
        }));
    let dir = work_dir("sides_frame");
    std::fs::write(
        dir.join("ball.dcv"),
        dc_project::save(&project).expect("saves"),
    )
    .expect("written");
    for args in [
        &["export", "ball.dcv", "--date", "2026-10-15"][..],
        &[
            "export",
            "ball.dcv",
            "--side",
            "bottom",
            "--date",
            "2026-10-15",
        ][..],
    ] {
        let out = run(&dir, args);
        let said = format!("{}{}", stdout(&out), stderr(&out));
        assert_eq!(out.status.code(), Some(1), "{args:?}: {said}");
        assert!(
            said.contains("this cut would leave `Ball 1` loose") && said.contains("`o6`"),
            "{args:?}: {said}"
        );
        assert!(programs_in(&dir).is_empty(), "{args:?}");
    }
}
