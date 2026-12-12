// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Two-sided projects from the command line (phase 7 two-sided functional
//! spec, capability 168; acceptance 204; S28): `export` writes one set of
//! programs a side, named after the side, and `--side` one side's alone;
//! `check` lists them with the turn between. `simulate` of a two-sided
//! project is in `simulate.rs`.

use super::*;
use dc_project::Depth;
use dc_project::test_support::{sample_pocket, sample_project};
use dc_project::{Face, Flip, Sides};

/// The sample project as a two-sided file in `dir`: its Profile on the
/// top, its tabs 4 mm high, and a Pocket of the same rectangle on the
/// bottom, 3 mm deep: the tabs stand 1 mm above the Pocket, so the part
/// stays held (twins-and-through S36; the sample's 2 mm tabs would be
/// cut away from the part).
pub(super) fn two_sided(dir: &Path) -> PathBuf {
    let mut project = sample_project();
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    let mut pocket = sample_pocket();
    pocket.face = Face::Bottom;
    if let Some(Operation::Profile(profile)) = project.operations.first_mut()
        && let Some(tabs) = &mut profile.tabs
    {
        tabs.height_mm = 4.0;
    }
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
            depth: Some(Depth::Mm(26.0)),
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

// ── Commands for a two-sided job (the maintainer's decision of
// 2026-12-07): `sides set`, `sides move`, `sides holes`, `model set
// --centre` and a model's tabs with `tabs add`, `tabs list` and `tabs
// clear --tab`. Each saves what the window's command saves, made by the
// same library function, and is refused in the window's words. ──

/// `project` written as `name` in `dir`.
fn write_project(dir: &Path, name: &str, project: &Project) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, dc_project::save(project).expect("saves")).expect("written");
    path
}

/// The project at `path`, as saved.
fn saved(path: &Path) -> Project {
    load_file(path).project
}

/// `project` as the file holds it: saved and loaded again.
fn as_saved(project: &Project) -> Project {
    load(dc_project::save(project).expect("saves").as_bytes())
        .expect("loads")
        .project
}

/// The sample project with its Profile's tab request placed, as every
/// command that saves leaves a project (`tabs`, `model`, `sides`).
fn placed_sample() -> Project {
    dc_cam::placed_tabs::place_requests(&sample_project())
        .expect("the requests place")
        .0
}

/// The two-sided fixture without its alignment holes and their Drill:
/// the ball, its four tabs, a rough and a finish a side.
fn ball_without_holes() -> Project {
    let mut project = dc_project::test_support::two_sided_project();
    project.instances.truncate(1);
    project.definitions.retain(|id, _| id.as_str() == "d1");
    project.operations.retain(|op| op.id().as_str() != "o1");
    project
}

/// `sides set` saves what the window's **Sides** and **Turned over**
/// save (`Command::SetSides`): two sides from one, turned left to right
/// unless `--flip` says front to back; the flip changed on a two-sided
/// project; one side again when nothing needs two. Back to one while
/// the bottom side has an operation is refused in the window's words,
/// and so is a project that is so already; nothing is written either
/// time.
#[test]
fn sides_set_saves_what_the_windows_set_sides_saves() {
    let dir = work_dir("sides_cli_set");
    let one = placed_sample();
    for (args, sides) in [
        (
            &["sides", "set", "p.dcv", "two"][..],
            Sides::Two {
                flip: Flip::LeftToRight,
            },
        ),
        (
            &["sides", "set", "p.dcv", "two", "--flip", "front-to-back"][..],
            Sides::Two {
                flip: Flip::FrontToBack,
            },
        ),
    ] {
        let path = write_project(&dir, "p.dcv", &one);
        let out = run(&dir, args);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", stderr(&out));
        let window = dc_app::Command::SetSides(sides).apply(&one).unwrap();
        assert_eq!(saved(&path), as_saved(&window), "{args:?}");
    }
    // The flip changed, and back to one.
    let two = dc_app::Command::SetSides(Sides::Two {
        flip: Flip::LeftToRight,
    })
    .apply(&one)
    .unwrap();
    let path = write_project(&dir, "p.dcv", &two);
    let out = run(
        &dir,
        &["sides", "set", "p.dcv", "two", "--flip", "front-to-back"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let window = dc_app::Command::SetSides(Sides::Two {
        flip: Flip::FrontToBack,
    })
    .apply(&two)
    .unwrap();
    assert_eq!(saved(&path), as_saved(&window));
    let path = write_project(&dir, "p.dcv", &two);
    let out = run(&dir, &["sides", "set", "p.dcv", "one"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(saved(&path), as_saved(&one));

    // Refused, in the window's words, with nothing written.
    let plaque = two_sided(&dir);
    let before = std::fs::read(&plaque).unwrap();
    let out = run(&dir, &["sides", "set", "plaque.dcv", "one"]);
    let said = dc_app::Command::SetSides(Sides::One)
        .apply(&saved(&plaque))
        .unwrap_err()
        .to_string();
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains(&said), "{said}: {}", stderr(&out));
    assert!(said.contains("is on the bottom side"), "{said}");
    let out = run(&dir, &["sides", "set", "plaque.dcv", "two"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("nothing to change"),
        "{}",
        stderr(&out)
    );
    assert_eq!(std::fs::read(&plaque).unwrap(), before);
}

/// `sides move` saves what the window's *Move to the bottom side* (or
/// *top*) saves (`Command::MoveOperationToSide`): the operation on the
/// other side with every setting kept, a Profile taking the tabs it
/// alone cuts round. An operation the project has not, and one on that
/// side already, are refused in the window's words.
#[test]
fn sides_move_saves_what_the_windows_move_saves() {
    let dir = work_dir("sides_cli_move");
    let mut project = placed_sample();
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    let profile = project.operations[0].id().clone();
    for (side, face) in [("bottom", Face::Bottom), ("top", Face::Top)] {
        let start = if face == Face::Top {
            dc_app::Command::MoveOperationToSide {
                id: profile.clone(),
                side: Face::Bottom,
            }
            .apply(&project)
            .unwrap()
        } else {
            project.clone()
        };
        let path = write_project(&dir, "p.dcv", &start);
        let out = run(&dir, &["sides", "move", "p.dcv", profile.as_str(), side]);
        assert_eq!(out.status.code(), Some(0), "{side}: {}", stderr(&out));
        let window = dc_app::Command::MoveOperationToSide {
            id: profile.clone(),
            side: face,
        }
        .apply(&start)
        .unwrap();
        assert_eq!(saved(&path), as_saved(&window), "{side}");
    }
    let path = write_project(&dir, "p.dcv", &project);
    for (args, command) in [
        (
            ["sides", "move", "p.dcv", "nowhere", "bottom"],
            dc_app::Command::MoveOperationToSide {
                id: OperationId::new("nowhere"),
                side: Face::Bottom,
            },
        ),
        (
            ["sides", "move", "p.dcv", profile.as_str(), "top"],
            dc_app::Command::MoveOperationToSide {
                id: profile.clone(),
                side: Face::Top,
            },
        ),
    ] {
        let out = run(&dir, &args);
        let said = command.apply(&project).unwrap_err().to_string();
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(stderr(&out).contains(&said), "{said}: {}", stderr(&out));
    }
    assert_eq!(saved(&path), as_saved(&project));
}

/// `sides holes` saves what the Stock step's **Add alignment holes**
/// saves (`Command::AddAlignmentHoles`, as `dc_app::sides::
/// add_alignment_holes` makes it from the Diameter field): the pairs of
/// circles in their group and one Drill on the top side through the
/// stock. With no diameter given, the one the field offers; `--tool` and
/// `--allowance` are the Drill's, as its editor would then set them. No
/// room is refused in the window's words.
#[test]
fn sides_holes_saves_what_the_windows_add_alignment_holes_saves() {
    let dir = work_dir("sides_cli_holes");
    let project = ball_without_holes();
    let strings = dc_app::Strings::english();
    let window_with = |typed: &str| {
        dc_app::sides::add_alignment_holes(&project, &strings, typed)
            .unwrap()
            .apply(&project)
            .unwrap()
    };
    let path = write_project(&dir, "ball.dcv", &project);
    let out = run(&dir, &["sides", "holes", "ball.dcv", "--diameter", "6"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(saved(&path), as_saved(&window_with("6")));
    assert!(stdout(&out).contains("alignment holes"), "{}", stdout(&out));

    let path = write_project(&dir, "ball.dcv", &project);
    let out = run(&dir, &["sides", "holes", "ball.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let offered = format!("{}", dc_app::sides::hole_diameter_mm(&project));
    assert_eq!(saved(&path), as_saved(&window_with(&offered)));

    let path = write_project(&dir, "ball.dcv", &project);
    let out = run(
        &dir,
        &[
            "sides",
            "holes",
            "ball.dcv",
            "--diameter",
            "6",
            "--tool",
            "t2",
            "--allowance",
            "0.5",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let mut window = window_with("6");
    for op in &mut window.operations {
        if let Operation::Drill(drill) = op {
            drill.tool = ToolId::new("t2");
            drill.through_cut_allowance_mm = 0.5;
        }
    }
    assert_eq!(saved(&path), as_saved(&window));

    let path = write_project(&dir, "ball.dcv", &project);
    let out = run(&dir, &["sides", "holes", "ball.dcv", "--diameter", "40"]);
    let said = dc_job::sides::alignment_holes(&project, 40.0)
        .unwrap_err()
        .to_string();
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains(&said), "{said}: {}", stderr(&out));
    let out = run(&dir, &["sides", "holes", "ball.dcv", "--tool", "t9"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("the project has no tool `t9`"),
        "{}",
        stderr(&out)
    );
    assert_eq!(saved(&path), as_saved(&project));
}

/// `model set --center` saves what *Center in thickness* in the model's
/// Properties saves (`Command::SetModel` with `ModelEdit::
/// CentreInThickness`), for every instance of the model: as much stock
/// above it as below. It cannot go with `--top`.
#[test]
fn model_set_centre_saves_what_the_windows_centre_saves() {
    let dir = work_dir("sides_cli_centre");
    let mut project = ball_without_holes();
    project.instances[0].z_top_mm = Some(25.0);
    project.instances[0].z_bottom_mm = Some(5.0);
    let path = write_project(&dir, "ball.dcv", &project);
    let out = run(&dir, &["model", "set", "ball.dcv", "m1", "--center"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let window = dc_app::Command::SetModel {
        id: dc_project::ModelId::new("m1"),
        edit: dc_job::model::ModelEdit::CentreInThickness {
            instance: InstanceId::new("i1"),
        },
    }
    .apply(&project)
    .unwrap();
    assert_eq!(saved(&path), as_saved(&window));
    assert_eq!(saved(&path).instances[0].z_bottom_mm, Some(3.0));
    assert!(
        stdout(&out).contains("top 3.000 mm below the stock top"),
        "{}",
        stdout(&out)
    );
    let out = run(
        &dir,
        &["model", "set", "ball.dcv", "m1", "--center", "--top", "1"],
    );
    assert_eq!(out.status.code(), Some(2));
}

/// US spelling (2026-12-12): `--centre`, the flag's name before, still
/// does what `--center` does, and the help names only `--center`.
#[test]
fn model_set_centre_is_still_read_as_center() {
    let dir = work_dir("sides_cli_centre_alias");
    let mut project = ball_without_holes();
    project.instances[0].z_top_mm = Some(25.0);
    project.instances[0].z_bottom_mm = Some(5.0);
    let path = write_project(&dir, "ball.dcv", &project);
    let out = run(&dir, &["model", "set", "ball.dcv", "m1", "--centre"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(saved(&path).instances[0].z_bottom_mm, Some(3.0));
    let help = stdout(&run(&dir, &["model", "set", "--help"]));
    assert!(help.contains("--center"), "{help}");
    assert!(!help.contains("--centre"), "{help}");
}

/// A model's tabs from the command line: `tabs add` saves what the Tab
/// tool on a model saves (`Command::AddModelTab`, the next free id, the
/// default width and thickness unless given); `tabs list` lists it with
/// its place as the file has it, its width and its thickness; `tabs
/// clear --tab` removes it as Delete does (`Command::DeleteTabs`). A tab
/// on a drawn shape, on an outline the model has not and on the edge of
/// a hole are refused in the window's words.
#[test]
fn tabs_add_list_and_clear_a_model_tab_as_the_window_does() {
    let dir = work_dir("sides_cli_model_tabs");
    let project = ball_without_holes();
    let path = write_project(&dir, "ball.dcv", &project);
    let out = run(&dir, &["tabs", "add", "ball.dcv", "i1", "--at", "10,0"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let tab = dc_project::ModelTab {
        id: dc_project::TabId::new("tab5"),
        instance: InstanceId::new("i1"),
        profile: 0,
        x_mm: 10.0,
        y_mm: 0.0,
        width_mm: dc_project::MODEL_TAB_WIDTH_MM,
        thickness_mm: dc_project::MODEL_TAB_THICKNESS_MM,
        shape: dc_project::TabShape::Rect,
    };
    let added = dc_app::Command::AddModelTab(tab.clone())
        .apply(&project)
        .unwrap();
    assert_eq!(saved(&path), as_saved(&added));
    assert_eq!(
        dc_app::viewport::tabs::next_tab_id(&project),
        tab.id,
        "the window's next id"
    );

    // By the instance's name, with a width and a thickness.
    let path = write_project(&dir, "ball.dcv", &project);
    let out = run(
        &dir,
        &[
            "tabs",
            "add",
            "ball.dcv",
            "Ball 1",
            "--at",
            "-10,0",
            "--width",
            "8",
            "--thickness",
            "5",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let sized = dc_app::Command::AddModelTab(dc_project::ModelTab {
        x_mm: -10.0,
        width_mm: 8.0,
        thickness_mm: 5.0,
        ..tab.clone()
    })
    .apply(&project)
    .unwrap();
    assert_eq!(saved(&path), as_saved(&sized));

    let out = run(&dir, &["tabs", "list", "ball.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let listed = stdout(&out);
    assert!(listed.contains("THICKNESS_MM"), "{listed}");
    let row = listed
        .lines()
        .find(|line| line.starts_with("tab5 "))
        .unwrap_or_else(|| panic!("{listed}"));
    let cells: Vec<&str> = row.split_whitespace().collect();
    assert_eq!(cells, ["tab5", "i1", "0", "-10", "0", "8", "5"], "{listed}");

    let out = run(&dir, &["tabs", "clear", "ball.dcv", "--tab", "tab5"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let deleted = dc_app::Command::DeleteTabs(vec![tab.id.clone()])
        .apply(&sized)
        .unwrap();
    assert_eq!(saved(&path), as_saved(&deleted));

    // Refused in the window's words.
    let mut with_shape = project.clone();
    let mut shape = with_shape.instances[0].clone();
    shape.id = InstanceId::new("frame");
    shape.definition = dc_project::DefinitionId::new("frame");
    with_shape.instances.push(shape);
    with_shape.definitions.insert(
        dc_project::DefinitionId::new("frame"),
        dc_project::FeatureDefinition {
            id: dc_project::DefinitionId::new("frame"),
            name: "Frame".into(),
            shape: None,
            profiles: vec![Polyline::rect(Point::new(0.0, 0.0), 5.0, 5.0)],
            model: None,
        },
    );
    let path = write_project(&dir, "ball.dcv", &with_shape);
    // A drawn shape takes one now (twins-and-through capability 232), on
    // an outline it has: see `tabs_on_a_drawn_shape_in_a_two_sided_project`.
    for (args, tab) in [
        (
            &[
                "tabs",
                "add",
                "ball.dcv",
                "frame",
                "--at",
                "0,0",
                "--profile",
                "1",
            ][..],
            dc_project::ModelTab {
                instance: InstanceId::new("frame"),
                profile: 1,
                x_mm: 0.0,
                ..tab.clone()
            },
        ),
        (
            &[
                "tabs",
                "add",
                "ball.dcv",
                "i1",
                "--at",
                "10,0",
                "--profile",
                "3",
            ][..],
            dc_project::ModelTab {
                profile: 3,
                ..tab.clone()
            },
        ),
    ] {
        let out = run(&dir, args);
        let said = dc_app::Command::AddModelTab(tab)
            .apply(&with_shape)
            .unwrap_err()
            .to_string();
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(stderr(&out).contains(&said), "{said}: {}", stderr(&out));
    }
    assert_eq!(saved(&path), as_saved(&with_shape));
}

/// Each of the commands on a project cut from one side is refused, in
/// the window's words where the window has the command, and nothing is
/// written: an operation moved to a side, alignment holes, a model
/// centred in the thickness and a model's tab.
#[test]
fn the_two_sided_commands_refuse_a_one_sided_project() {
    let dir = work_dir("sides_cli_one_sided");
    let mut one = ball_without_holes();
    one.stock.sides = Sides::One;
    one.model_tabs.clear();
    for op in &mut one.operations {
        *op = op.clone().with_face(Face::Top);
        match op {
            Operation::SurfaceRough(rough) => rough.past_edge_mm = 0.0,
            Operation::SurfaceFinish(finish) => finish.past_edge_mm = 0.0,
            _ => {}
        }
    }
    let path = write_project(&dir, "one.dcv", &one);
    let before = std::fs::read(&path).unwrap();
    let said_move = dc_app::Command::MoveOperationToSide {
        id: OperationId::new("o2"),
        side: Face::Bottom,
    }
    .apply(&one)
    .unwrap_err()
    .to_string();
    let said_holes = dc_job::sides::alignment_holes(&one, 6.0)
        .unwrap_err()
        .to_string();
    let said_centre = dc_job::model::edit(
        &one,
        &dc_project::ModelId::new("m1"),
        &dc_job::model::ModelEdit::CentreInThickness {
            instance: InstanceId::new("i1"),
        },
    )
    .unwrap_err()
    .to_string();
    let said_tab = dc_app::Command::AddModelTab(dc_project::ModelTab {
        id: dc_project::TabId::new("tab9"),
        instance: InstanceId::new("i1"),
        profile: 0,
        x_mm: 10.0,
        y_mm: 0.0,
        width_mm: 10.0,
        thickness_mm: 6.0,
        shape: dc_project::TabShape::Rect,
    })
    .apply(&one)
    .unwrap_err()
    .to_string();
    for (args, said) in [
        (&["sides", "move", "one.dcv", "o2", "bottom"][..], said_move),
        (
            &["sides", "holes", "one.dcv", "--diameter", "6"][..],
            said_holes,
        ),
        (
            &["model", "set", "one.dcv", "m1", "--center"][..],
            said_centre,
        ),
        (
            &["tabs", "add", "one.dcv", "i1", "--at", "10,0"][..],
            said_tab,
        ),
    ] {
        let out = run(&dir, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", stderr(&out));
        assert!(
            stderr(&out).contains(&said),
            "{args:?}: {said}: {}",
            stderr(&out)
        );
    }
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

/// A two-sided job from the command line alone: `init` on a lens (the
/// generated two-faced shape, written as an STL), the stock made thicker
/// and its operations added as a hand edit of the file does it (no
/// command adds an operation), then `sides set`, `model set --centre`,
/// `tools add`, `sides holes`, `sides move` for the bottom side's two,
/// four `tabs add`; `check` is clean, `export` writes the top side's and
/// the bottom side's programs, and `simulate` reports both sides.
#[test]
fn a_two_sided_lens_from_init_to_programs_and_a_simulation() {
    let dir = work_dir("sides_cli_lens");
    let lens = dc_geometry::mesh::shapes::lens(14.0, 6.0, 3.0, 32, 6);
    let mut stl = vec![0_u8; 80];
    stl.extend_from_slice(
        &u32::try_from(lens.mesh().triangles().len())
            .unwrap()
            .to_le_bytes(),
    );
    for corners in lens.mesh().corners() {
        stl.extend_from_slice(&[0_u8; 12]);
        for corner in corners {
            for value in [corner.x, corner.y, corner.z] {
                #[allow(clippy::cast_possible_truncation, reason = "an STL's f32")]
                stl.extend_from_slice(&(value as f32).to_le_bytes());
            }
        }
        stl.extend_from_slice(&[0_u8; 2]);
    }
    std::fs::write(dir.join("lens.stl"), stl).unwrap();
    let step = |args: &[&str]| {
        let out = run(&dir, args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {}{}",
            stdout(&out),
            stderr(&out)
        );
        out
    };
    step(&["init", "lens.stl", "--units", "mm"]);
    let path = dir.join("lens.dcv");
    // The hand edit: a thicker, wider stock, and a rough and a finish of
    // the lens, to the model's edge, a little past the edge line.
    let mut project = saved(&path);
    project.stock.thickness_mm = Some(12.0);
    project.stock.width_mm += 30.0;
    project.stock.height_mm += 30.0;
    let lens_id = project.instances[0].id.clone();
    let rough = |id: &str, name: &str| {
        Operation::SurfaceRough(dc_project::SurfaceRoughOp {
            id: OperationId::new(id),
            name: name.into(),
            targets: vec![lens_id.clone()],
            boundary: dc_project::Boundary::ToModelEdge,
            ..dc_project::test_support::sample_surface_rough()
        })
    };
    let finish = |id: &str, name: &str| {
        Operation::SurfaceFinish(dc_project::SurfaceFinishOp {
            id: OperationId::new(id),
            name: name.into(),
            targets: vec![lens_id.clone()],
            boundary: dc_project::Boundary::ToModelEdge,
            step_over_fraction: Some(0.4),
            ..dc_project::test_support::sample_surface_finish()
        })
    };
    project.operations = vec![
        rough("op1", "Rough the top"),
        finish("op2", "Finish the top"),
        rough("op3", "Rough the bottom"),
        finish("op4", "Finish the bottom"),
    ];
    write_project(&dir, "lens.dcv", &project);
    write_library_file(
        &dir,
        "my-tools.json",
        &[
            (dc_project::test_support::tool_6_35_upcut(), None),
            (dc_project::test_support::tool_ball_3_175(), None),
        ],
    );
    step(&["tools", "import", "my-tools.json"]);
    step(&["tools", "add", "lens.dcv", "lt1"]);
    step(&["tools", "add", "lens.dcv", "lt2"]);
    step(&["sides", "set", "lens.dcv", "two"]);
    step(&["model", "set", "lens.dcv", "m1", "--center"]);
    step(&["sides", "holes", "lens.dcv", "--diameter", "6"]);
    step(&["sides", "move", "lens.dcv", "op3", "bottom"]);
    step(&["sides", "move", "lens.dcv", "op4", "bottom"]);
    // Four tabs, a quarter of the way round the lens apart, at the
    // points of its outline in the model's own numbers.
    let outline =
        saved(&path).definitions[&saved(&path).instances[0].definition].profiles[0].clone();
    let bounds = outline.bounds().unwrap();
    let (cx, cy) = (
        f64::midpoint(bounds.min.x, bounds.max.x),
        f64::midpoint(bounds.min.y, bounds.max.y),
    );
    for (x, y) in [
        (bounds.max.x, cy),
        (cx, bounds.max.y),
        (bounds.min.x, cy),
        (cx, bounds.min.y),
    ] {
        step(&[
            "tabs",
            "add",
            "lens.dcv",
            lens_id.as_str(),
            "--at",
            &format!("{x},{y}"),
        ]);
    }
    let after = saved(&path);
    assert_eq!(after.model_tabs.len(), 4);
    assert_eq!(
        after
            .operations
            .iter()
            .filter(|op| op.face() == Face::Bottom)
            .count(),
        2
    );
    let i = &after.instances[0];
    let thickness_mm = after.stock.thickness_mm.unwrap();
    assert!(
        ((thickness_mm - i.z_top_mm.unwrap()) - i.z_bottom_mm.unwrap()).abs() <= 1e-9,
        "{i:?}"
    );
    let checked = step(&["check", "lens.dcv"]);
    assert!(
        stdout(&checked).contains("0 error(s)"),
        "{}",
        stdout(&checked)
    );
    step(&["export", "lens.dcv", "--date", FIXED_DATE]);
    let names = programs_in(&dir);
    assert!(
        names.iter().any(|n| n.starts_with("lens-top-"))
            && names.iter().any(|n| n.starts_with("lens-bottom-")),
        "{names:?}"
    );
    let simulated = step(&["simulate", "lens.dcv", "--quality", "draft"]);
    let report = stdout(&simulated);
    assert!(
        report.contains("Bottom side, the stock turned over left to right:")
            && report.contains("Both sides together:"),
        "{report}"
    );
}

/// Twins-and-through capability 199, acceptance 229: `sides copy`,
/// `--unlinked`, `sides link` and `sides unlink` save what
/// `dc_job::twins`, the window's functions, make, and `sides move`
/// refuses a twin with the window's words.
#[test]
fn sides_copy_link_and_unlink_save_what_the_window_saves() {
    let dir = work_dir("sides_cli_twins");
    let mut project = placed_sample();
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    project.stock.thickness_mm = Some(18.0);
    let profile = project.operations[0].id().clone();
    // Copy, linked.
    let path = write_project(&dir, "p.dcv", &project);
    let out = run(&dir, &["sides", "copy", "p.dcv", profile.as_str()]);
    assert_eq!(out.status.code(), Some(0), "copy: {}", stderr(&out));
    let (window, new) = dc_job::twins::copy_to_other_side(&project, &profile, true).unwrap();
    assert_eq!(saved(&path), as_saved(&window));
    assert!(stdout(&out).contains(new.as_str()), "{}", stdout(&out));
    // Copied again: one twin each, refused, exit 1, the file unchanged.
    let out = run(&dir, &["sides", "copy", "p.dcv", profile.as_str()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("unlink it first"), "{}", stderr(&out));
    // Move refused.
    let out = run(
        &dir,
        &["sides", "move", "p.dcv", profile.as_str(), "bottom"],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("unlink it first"), "{}", stderr(&out));
    // Unlink.
    let out = run(&dir, &["sides", "unlink", "p.dcv", profile.as_str()]);
    assert_eq!(out.status.code(), Some(0), "unlink: {}", stderr(&out));
    let apart = dc_job::twins::unlink(&window, &profile).unwrap();
    assert_eq!(saved(&path), as_saved(&apart));
    // Link again.
    let out = run(
        &dir,
        &["sides", "link", "p.dcv", profile.as_str(), new.as_str()],
    );
    assert_eq!(out.status.code(), Some(0), "link: {}", stderr(&out));
    let linked = dc_job::twins::link(&apart, &profile, &new).unwrap();
    assert_eq!(saved(&path), as_saved(&linked));
    // Unlinked copy.
    let path = write_project(&dir, "q.dcv", &project);
    let out = run(
        &dir,
        &["sides", "copy", "q.dcv", profile.as_str(), "--unlinked"],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "copy --unlinked: {}",
        stderr(&out)
    );
    let (plain, _) = dc_job::twins::copy_to_other_side(&project, &profile, false).unwrap();
    assert_eq!(saved(&path), as_saved(&plain));
    // Usage error: exit 2.
    let out = run(&dir, &["sides", "link", "q.dcv", profile.as_str()]);
    assert_eq!(out.status.code(), Some(2));
}

/// The project of the maintainer's test of 2026-12-13 made from a
/// generated shape: the sample's rectangle in 12 mm stock cut from two
/// sides, cut out by twin Profiles *To the middle* (allowance 0.15 mm),
/// no tab.
fn drawn_twins() -> Project {
    let mut project = sample_project();
    project.stock.thickness_mm = Some(12.0);
    project.stock.sides = Sides::Two {
        flip: Flip::FrontToBack,
    };
    if let Some(Operation::Profile(p)) = project.operations.first_mut() {
        p.tabs = None;
        p.depth = Some(Depth::Middle);
        p.through_cut_allowance_mm = 0.15;
    }
    dc_job::twins::copy_to_other_side(&project, &OperationId::new("o1"), true)
        .expect("a twin")
        .0
}

/// Twins-and-through capabilities 232 and 236, acceptance 259 and 262:
/// in a two-sided project `tabs add` puts a tab on a drawn shape as on a
/// model, 8 mm wide and as thick as the stock's default by default, with
/// a shape; `tabs place --count` places the shape's tabs on the outlines
/// the Profile cuts, as *Add evenly* does, and refuses `--height`; `tabs
/// list` says the bridge each leaves; and `check` then finds the part
/// held, with no tab that nothing crosses.
#[test]
fn tabs_on_a_drawn_shape_in_a_two_sided_project() {
    let dir = work_dir("sides_cli_drawn_tabs");
    let project = drawn_twins();
    let path = write_project(&dir, "plate.dcv", &project);
    let out = run(&dir, &["tabs", "add", "plate.dcv", "i1", "--at", "25,0"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let tab = dc_project::ModelTab {
        id: dc_project::TabId::new("tab1"),
        instance: InstanceId::new("i1"),
        profile: 0,
        x_mm: 25.0,
        y_mm: 0.0,
        width_mm: dc_project::SHAPE_TAB_WIDTH_MM,
        thickness_mm: 3.0,
        shape: dc_project::TabShape::Rect,
    };
    let added = dc_job::sides::add_model_tab(&project, &tab).unwrap();
    assert_eq!(saved(&path), as_saved(&added));

    let out = run(
        &dir,
        &[
            "tabs",
            "add",
            "plate.dcv",
            "Rectangle 1",
            "--at",
            "25,30",
            "--width",
            "6",
            "--thickness",
            "2",
            "--shape",
            "smooth",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let more = dc_job::sides::add_model_tab(
        &added,
        &dc_project::ModelTab {
            id: dc_project::TabId::new("tab2"),
            y_mm: 30.0,
            width_mm: 6.0,
            thickness_mm: 2.0,
            shape: dc_project::TabShape::Smooth,
            ..tab.clone()
        },
    )
    .unwrap();
    assert_eq!(saved(&path), as_saved(&more));

    // `--height` is a one-sided tab's; here it is refused.
    let out = run(
        &dir,
        &[
            "tabs",
            "place",
            "plate.dcv",
            "o1",
            "--count",
            "2",
            "--height",
            "3",
        ],
    );
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert!(stderr(&out).contains("--thickness"), "{}", stderr(&out));
    assert_eq!(saved(&path), as_saved(&more), "nothing is written");

    let path = write_project(&dir, "plate.dcv", &project);
    let out = run(&dir, &["tabs", "place", "plate.dcv", "o1", "--count", "4"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let placed = saved(&path);
    assert!(placed.tabs.is_empty(), "{:?}", placed.tabs);
    let evenly = dc_job::sides::model_tabs_evenly(
        &project,
        &InstanceId::new("i1"),
        4,
        dc_project::SHAPE_TAB_WIDTH_MM,
        3.0,
    )
    .unwrap();
    assert_eq!(placed.model_tabs, evenly, "as Add evenly places them");

    let out = run(&dir, &["tabs", "list", "plate.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let listed = stdout(&out);
    assert!(listed.contains("BRIDGE_MM"), "{listed}");
    let row = listed
        .lines()
        .find(|line| line.starts_with(&format!("{} ", evenly[0].id)))
        .unwrap_or_else(|| panic!("{listed}"));
    assert!(row.split_whitespace().any(|cell| cell == "3"), "{row}");

    let out = run(&dir, &["check", "plate.dcv"]);
    let said = stderr(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    for code in ["shape_loose", "tab_not_crossed", "would leave"] {
        assert!(!said.contains(code), "{code}: {said}");
    }
}
